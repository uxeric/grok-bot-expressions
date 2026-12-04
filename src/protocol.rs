//! One JSON object per line, between the face and whoever is driving it.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::mood::Mood;

/// A command the face understands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Emote {
        mood: String,
    },
    Say {
        text: String,
    },
    Clear,
    Status,
    Quit,
    /// The binary on disk is already the new one. Exec it in this process.
    Restart,
}

/// What the face should do after it has answered a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    Stay,
    Quit,
    Restart,
}

#[derive(Deserialize)]
struct Raw {
    cmd: Option<String>,
    mood: Option<String>,
    text: Option<String>,
}

/// Parse one socket line.
///
/// # Errors
/// When the line is not a command the face knows, or a command is missing its text.
pub fn parse_request(line: &str) -> Result<Request, String> {
    let raw: Raw = serde_json::from_str(line.trim()).map_err(|_| {
        "the face expected one json line (cmd is emote, say, clear, status, or quit)".to_string()
    })?;
    match raw.cmd.as_deref().unwrap_or("") {
        "emote" => {
            let mood = raw
                .mood
                .filter(|mood| !mood.is_empty())
                .ok_or_else(|| format!("emote needs a mood ({})", Mood::LIST))?;
            Ok(Request::Emote { mood })
        }
        "say" => {
            let text = raw.text.ok_or_else(|| "say needs text".to_string())?;
            Ok(Request::Say { text })
        }
        "clear" => Ok(Request::Clear),
        "status" => Ok(Request::Status),
        "quit" => Ok(Request::Quit),
        "restart" => Ok(Request::Restart),
        "" => Err(
            "the face expected one json line (cmd is emote, say, clear, status, or quit)"
                .to_string(),
        ),
        other => Err(format!(
            "unknown command `{other}` (expected emote, say, clear, status, quit, or restart)"
        )),
    }
}

#[must_use]
pub fn failure(error: impl Into<String>) -> Value {
    json!({ "ok": false, "error": error.into() })
}

/// The sentence a person or the bot hears for a successful status.
///
/// An error object has no sentence; the caller reads `error` instead.
#[must_use]
pub fn sentence(value: &Value) -> Option<String> {
    if value.get("ok")?.as_bool()? {
        let mood = value.get("mood")?.as_str()?;
        let mut out = format!("The mood is {mood}.");
        match value.get("speech").and_then(Value::as_str) {
            Some(line) => {
                out.push_str(" The line says \"");
                out.push_str(line);
                out.push_str("\".");
            }
            None => out.push_str(" Nothing is on the line."),
        }
        if let Some(ms) = value.get("since_ms").and_then(Value::as_u64) {
            out.push_str(&format!(" Last command was {ms} ms ago."));
        }
        if let Some(rev) = value.get("update").and_then(Value::as_str) {
            out.push_str(&format!(" An update is ready ({rev})."));
        }
        Some(out)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_parse_and_the_status_sentence_names_what_is_showing() {
        assert_eq!(
            parse_request(r#"{"cmd":"emote","mood":"thinking"}"#).unwrap(),
            Request::Emote {
                mood: "thinking".into()
            }
        );
        assert!(
            parse_request(r#"{"cmd":"dance"}"#)
                .unwrap_err()
                .contains("unknown command")
        );
        assert!(
            parse_request(r#"{"cmd":"say"}"#)
                .unwrap_err()
                .contains("needs text")
        );
        assert!(parse_request("nope").unwrap_err().contains("json"));

        let said = json!({
            "ok": true,
            "mood": "alert",
            "speech": "the build failed",
            "since_ms": 40,
            "update": "abc1234"
        });
        let heard = sentence(&said).unwrap();
        assert!(heard.contains("The mood is alert."), "{heard}");
        assert!(heard.contains("the build failed"), "{heard}");
        assert!(heard.contains("40 ms"), "{heard}");
        assert!(heard.contains("abc1234"), "{heard}");
        assert!(sentence(&failure("no")).is_none());
    }
}
