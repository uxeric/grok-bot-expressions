//! MCP over stdio. The server forwards the face's tools and prints nothing else.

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
emote as the work changes: thinking while you figure it out, working while you change something, attentive while you wait on the user, concerned when something is wrong, alert when it failed and needs a person, pleased when it landed, idle when you are up with nothing in hand, asleep only when you are idle and the user is away. alert stays up until you set another mood. Pass for, in seconds, when the mood should fall back to idle on its own.\n\
\n\
say one sentence, at most 240 characters, for what you are doing, what finished, or what broke. A short answer can be that sentence. The chat keeps the full answer. Pass from as your name. Each say stays on the face. Up to 5 lines from the last 15 minutes are shown, the newest nearest the face. The mouth stops after 6 seconds. Pass for, a whole number from 1 to 6, to stop the mouth sooner. clear when that sentence is no longer true.\n\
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
    let from = json!({
        "type": "string",
        "description": "Your name. It is shown in the corner while your newest line is up."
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
                "properties": {
                    "mood": mood,
                    "from": from,
                    "for": {
                        "type": "integer",
                        "minimum": 1,
                        "description": "Seconds until the mood returns to idle."
                    }
                },
                "required": ["mood"],
                "additionalProperties": false
            }),
        ),
        tool(
            "say",
            &format!(
                "Put up one sentence of at most 240 characters: what you are doing, what finished, or what broke. It stays with the recent lines for 15 minutes. The mouth stops after {} seconds.",
                protocol::SAY_FOR_LIMIT
            ),
            json!({
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "The line to show." },
                    "from": from,
                    "for": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": protocol::SAY_FOR_LIMIT,
                        "description": format!("Seconds the mouth keeps moving, from 1 to {}. Leave it off for {}. The line stays for 15 minutes.", protocol::SAY_FOR_LIMIT, protocol::SAY_FOR_LIMIT)
                    },
                    "priority": {
                        "type": "boolean",
                        "description": "Accepted for older callers. Recent lines are shown together."
                    }
                },
                "required": ["text"],
                "additionalProperties": false
            }),
        ),
        tool(
            "clear",
            "Take the line down when that sentence is no longer true. Pass from to take down only your line. The mood stays.",
            json!({
                "type": "object",
                "properties": { "from": from },
                "additionalProperties": false
            }),
        ),
        tool(
            "status",
            "Read the mood, the line, who set them, how long the face has been up, and whether an update is still waiting.",
            json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        ),
        tool(
            "ping",
            "Check that the face is running and read its version.",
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

fn optional_from(args: &Value) -> Result<Option<String>, String> {
    match args.get("from") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(name)) => Ok(Some(protocol::check_from(name)?)),
        Some(_) => Err("from needs a name".to_string()),
    }
}

fn optional_for(
    args: &Value,
    check: fn(u64) -> Result<u64, String>,
) -> Result<Option<u64>, String> {
    match args.get("for") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => {
            let secs = number
                .as_u64()
                .ok_or_else(|| "for needs a whole number of seconds".to_string())?;
            Ok(Some(check(secs)?))
        }
        Some(_) => Err("for needs a whole number of seconds".to_string()),
    }
}

fn optional_priority(args: &Value) -> Result<bool, String> {
    match args.get("priority") {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(value)) => Ok(*value),
        Some(_) => Err("priority is true or false".to_string()),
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
            Ok(Request::Emote {
                mood,
                from: optional_from(args)?,
                for_secs: optional_for(args, protocol::check_secs)?,
            })
        }
        "say" => match args.get("text") {
            Some(Value::String(text)) => Ok(Request::Say {
                text: text.clone(),
                from: optional_from(args)?,
                for_secs: optional_for(args, protocol::check_say_secs)?,
                priority: optional_priority(args)?,
            }),
            _ => Err("say needs text".to_string()),
        },
        "clear" => Ok(Request::Clear {
            from: optional_from(args)?,
        }),
        "status" => Ok(Request::Status),
        "ping" => Ok(Request::Ping),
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
    fn tools_list_names_the_face_and_a_face_error_is_a_tool_error() {
        let list = handle_line(
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
            &mut |_| json!({}),
        )
        .unwrap();
        for name in ["emote", "say", "clear", "status", "ping"] {
            assert!(list.contains(name), "{list}");
        }
        let answer = handle_line(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"emote","arguments":{"mood":"thinking"}}}"#,
            &mut |request| {
                assert_eq!(
                    request,
                    &Request::Emote {
                        mood: "thinking".into(),
                        from: None,
                        for_secs: None
                    }
                );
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

    #[test]
    fn say_keeps_the_speaker_the_timeout_and_priority() {
        let answer = handle_line(
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"say","arguments":{"text":"hold on","from":"claude","for":6,"priority":true}}}"#,
            &mut |request| {
                assert_eq!(
                    request,
                    &Request::Say {
                        text: "hold on".into(),
                        from: Some("claude".into()),
                        for_secs: Some(6),
                        priority: true
                    }
                );
                json!({"ok": true, "mood": "idle", "speech": "hold on", "from": "claude"})
            },
        )
        .unwrap();
        let value: Value = serde_json::from_str(&answer).unwrap();
        assert!(value.get("error").is_none(), "{value}");
        assert_ne!(value["result"]["isError"], true);

        let mut reached = false;
        let refused = handle_line(
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"say","arguments":{"text":"no","for":7}}}"#,
            &mut |_| {
                reached = true;
                json!({})
            },
        )
        .unwrap();
        assert!(
            !reached,
            "a line longer than 6 seconds never reaches the face"
        );
        let value: Value = serde_json::from_str(&refused).unwrap();
        assert_eq!(value["result"]["isError"], true);
        assert!(
            value["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("limit is 6")
        );
    }
}
