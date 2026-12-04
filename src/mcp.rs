//! MCP over stdio. The server forwards four tools to the face and prints nothing else.

use std::io::{self, BufRead, Write};

use serde_json::{Value, json};

use crate::ipc;
use crate::mood::Mood;
use crate::protocol::{self, Request};

const PROTOCOL: &str = "2025-11-25";

/// Sent on initialize. Clients that keep server instructions show this to the bot
/// for as long as the server is connected.
const INSTRUCTIONS: &str = "\
With emote, say, clear, and status in your tool list, drive the face on every task. Without those tools, do the task.\n\
\n\
emote as the work changes: thinking while you figure it out, working while you change something, attentive while you wait on the user, concerned when something is wrong, alert when it failed and needs a person, pleased when it landed, idle when you are up with nothing in hand, asleep only when you are idle and the user is away. alert stays up until you set another mood.\n\
\n\
say one sentence, at most 240 characters, for what you are doing, what finished, or what broke. A short answer can be that sentence. The chat keeps the full answer. A later say replaces the line. clear when that sentence is no longer true.\n\
\n\
If a call says the face is not running, continue the task.\n\
";

/// Read MCP messages from stdin and write answers to stdout, one JSON line each.
///
/// # Errors
/// When stdin cannot be read.
pub fn serve() -> io::Result<()> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut input = stdin.lock();
    let mut line = String::new();
    while input.read_line(&mut line)? > 0 {
        if let Some(answer) = handle_line(&line, &mut |request| {
            ipc::transact(request).unwrap_or_else(protocol::failure)
        }) {
            stdout.write_all(answer.as_bytes())?;
            stdout.write_all(b"\n")?;
            stdout.flush()?;
        }
        line.clear();
    }
    Ok(())
}

/// Answer one MCP message. A notification returns nothing.
#[must_use]
pub fn handle_line(line: &str, face: &mut impl FnMut(&Request) -> Value) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let message: Value = match serde_json::from_str(trimmed) {
        Ok(value) => value,
        Err(_) => {
            return Some(json_line(&json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32700, "message": "parse error" }
            })));
        }
    };
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    let id = message.get("id").cloned();
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id = id?;
    let result = match method {
        "initialize" => initialize(&message),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => tools_call(message.get("params").unwrap_or(&Value::Null), face),
        _ => {
            return Some(json_line(&json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("unknown method `{method}`") }
            })));
        }
    };
    Some(json_line(&json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })))
}

fn initialize(message: &Value) -> Value {
    let requested = message
        .pointer("/params/protocolVersion")
        .and_then(Value::as_str)
        .filter(|version| looks_like_version(version))
        .unwrap_or(PROTOCOL);
    json!({
        "protocolVersion": requested,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "grok-bot-expressions", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

fn looks_like_version(version: &str) -> bool {
    let mut parts = version.split('-');
    let year = parts.next().unwrap_or("");
    let month = parts.next().unwrap_or("");
    let day = parts.next().unwrap_or("");
    parts.next().is_none()
        && year.len() == 4
        && month.len() == 2
        && day.len() == 2
        && year.chars().all(|ch| ch.is_ascii_digit())
        && month.chars().all(|ch| ch.is_ascii_digit())
        && day.chars().all(|ch| ch.is_ascii_digit())
}

fn tools() -> Vec<Value> {
    let mood = json!({
        "type": "string",
        "enum": Mood::ALL.iter().map(|mood| mood.name()).collect::<Vec<_>>(),
        "description": "The pose to hold."
    });
    vec![
        tool(
            "emote",
            &format!(
                "Set the face to a mood. Call this at the start of a task and whenever the work changes. Moods: {}.",
                Mood::LIST
            ),
            json!({
                "type": "object",
                "properties": { "mood": mood },
                "required": ["mood"],
                "additionalProperties": false
            }),
        ),
        tool(
            "say",
            "Put up one sentence of at most 240 characters: what you are doing, what finished, or what broke. A later call replaces the line. The line stays until clear.",
            json!({
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "The line to show." }
                },
                "required": ["text"],
                "additionalProperties": false
            }),
        ),
        tool(
            "clear",
            "Take the line down when that sentence is no longer true. The mood stays.",
            json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        ),
        tool(
            "status",
            "Read the mood, the line, how long since the last command, and whether an update is waiting.",
            json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        ),
    ]
}

fn tool(name: &str, description: &str, schema: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": schema
    })
}

fn tools_call(params: &Value, face: &mut impl FnMut(&Request) -> Value) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    match tool_request(name, &args) {
        Ok(request) => content(&face(&request)),
        Err(error) => error_content(error),
    }
}

fn tool_request(name: &str, args: &Value) -> Result<Request, String> {
    match name {
        "emote" => {
            let mood = args
                .get("mood")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if mood.is_empty() {
                return Err(format!("emote needs a mood ({})", Mood::LIST));
            }
            Ok(Request::Emote { mood })
        }
        "say" => match args.get("text") {
            Some(Value::String(text)) => Ok(Request::Say { text: text.clone() }),
            _ => Err("say needs text".to_string()),
        },
        "clear" => Ok(Request::Clear),
        "status" => Ok(Request::Status),
        "" => Err("tools/call needs a name".to_string()),
        other => Err(format!("unknown tool `{other}`")),
    }
}

fn content(value: &Value) -> Value {
    if value.get("ok").and_then(Value::as_bool) == Some(true) {
        let text = protocol::sentence(value).unwrap_or_else(|| "ok".to_string());
        json!({ "content": [{ "type": "text", "text": text }] })
    } else {
        let error = value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("the face refused");
        error_content(error)
    }
}

fn error_content(error: impl Into<String>) -> Value {
    json!({
        "content": [{ "type": "text", "text": error.into() }],
        "isError": true
    })
}

fn json_line(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| {
        r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32603,"message":"could not write the answer"}}"#.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialize_echoes_the_version_and_a_notification_has_no_answer() {
        let mut calls = 0;
        let answer = handle_line(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#,
            &mut |_| {
                calls += 1;
                json!({})
            },
        )
        .unwrap();
        assert_eq!(calls, 0);
        let value: Value = serde_json::from_str(&answer).unwrap();
        assert_eq!(value["result"]["protocolVersion"], "2025-03-26");
        assert!(value["result"]["capabilities"]["tools"].is_object());
        let instructions = value["result"]["instructions"].as_str().unwrap();
        assert!(
            instructions.contains("every task"),
            "the server tells the bot to drive the face on every task: {instructions}"
        );
        assert!(instructions.contains("240"), "{instructions}");
        assert!(
            handle_line(
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
                &mut |_| json!({})
            )
            .is_none()
        );
        assert!(handle_line("   \n", &mut |_| json!({})).is_none());
        let broken = handle_line("{", &mut |_| json!({})).unwrap();
        let value: Value = serde_json::from_str(&broken).unwrap();
        assert_eq!(value["error"]["code"], -32700);
    }

    #[test]
    fn tools_list_names_the_four_and_a_face_error_is_a_tool_error() {
        let list = handle_line(
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
            &mut |_| json!({}),
        )
        .unwrap();
        for name in ["emote", "say", "clear", "status"] {
            assert!(list.contains(name), "{list}");
        }
        let answer = handle_line(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"emote","arguments":{"mood":"thinking"}}}"#,
            &mut |request| {
                assert_eq!(request, &Request::Emote { mood: "thinking".into() });
                protocol::failure("expressions is not running")
            },
        )
        .unwrap();
        let value: Value = serde_json::from_str(&answer).unwrap();
        assert_eq!(value["result"]["isError"], true);
        assert!(
            value["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("not running")
        );
    }
}
