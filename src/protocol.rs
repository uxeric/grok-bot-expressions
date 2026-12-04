//! One JSON object per line, between the face and whoever is driving it.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::mood::Mood;

/// A name on the face is a short label, not a sentence.
pub const FROM_LIMIT: usize = 24;
/// A mood holds for at most a day. Zero is refused; leave it off to hold.
pub const FOR_LIMIT: u64 = 24 * 60 * 60;
/// A line stays up for at most this many seconds, from the moment it is placed.
pub const SAY_FOR_LIMIT: u64 = 6;

/// A command the face understands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Emote {
        mood: String,
        from: Option<String>,
        /// Whole seconds until the mood returns to idle. Absent holds.
        for_secs: Option<u64>,
    },
    Say {
        text: String,
        from: Option<String>,
        /// Whole seconds the mouth keeps moving. Absent means [`SAY_FOR_LIMIT`].
        /// The words stay for 15 minutes either way.
        for_secs: Option<u64>,
        /// Show this line now. The line it replaces waits.
        priority: bool,
    },
    /// `from` removes that speaker's line. Absent takes the speech area down.
    Clear {
        from: Option<String>,
    },
    Status,
    /// The face is up, and this is the build it is running.
    Ping,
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
    from: Option<String>,
    #[serde(rename = "for")]
    hold: Option<Value>,
    priority: Option<Value>,
}

/// A label the face can draw. Empty and overlong names are refused.
///
/// # Errors
/// The returned string is the sentence the bot and the shell should see.
pub fn check_from(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("from needs a name".to_string());
    }
    if name.chars().any(char::is_control) {
        return Err("from cannot contain control characters".to_string());
    }
    if name.chars().count() > FROM_LIMIT {
        return Err(format!(
            "from is too long; the limit is {FROM_LIMIT} characters"
        ));
    }
    Ok(name.to_string())
}

/// # Errors
/// When `secs` is zero or longer than a day.
pub fn check_secs(secs: u64) -> Result<u64, String> {
    check_limit(secs, FOR_LIMIT)
}

/// # Errors
/// When `secs` is zero or longer than [`SAY_FOR_LIMIT`].
pub fn check_say_secs(secs: u64) -> Result<u64, String> {
    check_limit(secs, SAY_FOR_LIMIT)
}

fn check_limit(secs: u64, limit: u64) -> Result<u64, String> {
    if secs == 0 {
        return Err("for needs at least 1 second".to_string());
    }
    if secs > limit {
        return Err(format!("for is {secs} seconds; the limit is {limit}"));
    }
    Ok(secs)
}

fn optional_from(raw: Option<String>) -> Result<Option<String>, String> {
    raw.map(|name| check_from(&name)).transpose()
}

fn optional_secs(
    raw: Option<Value>,
    check: fn(u64) -> Result<u64, String>,
) -> Result<Option<u64>, String> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    if raw.is_null() {
        return Ok(None);
    }
    let Some(secs) = raw.as_u64() else {
        return Err("for needs a whole number of seconds".to_string());
    };
    Ok(Some(check(secs)?))
}

fn optional_priority(raw: Option<Value>) -> Result<bool, String> {
    match raw {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(value)) => Ok(value),
        Some(_) => Err("priority is true or false".to_string()),
    }
}

/// Parse one socket line.
///
/// # Errors
/// When the line is not a command the face knows, or a command is missing its text.
pub fn parse_request(line: &str) -> Result<Request, String> {
    let raw: Raw = serde_json::from_str(line.trim()).map_err(|_| {
        "the face expected one json line (cmd is emote, say, clear, status, ping, or quit)"
            .to_string()
    })?;
    let from = optional_from(raw.from)?;
    let priority = optional_priority(raw.priority)?;
    match raw.cmd.as_deref().unwrap_or("") {
        "emote" => {
            let mood = raw
                .mood
                .filter(|mood| !mood.is_empty())
                .ok_or_else(|| format!("emote needs a mood ({})", Mood::LIST))?;
            Ok(Request::Emote {
                mood,
                from,
                for_secs: optional_secs(raw.hold, check_secs)?,
            })
        }
        "say" => {
            let text = raw.text.ok_or_else(|| "say needs text".to_string())?;
            Ok(Request::Say {
                text,
                from,
                for_secs: optional_secs(raw.hold, check_say_secs)?,
                priority,
            })
        }
        "clear" => Ok(Request::Clear { from }),
        "status" => Ok(Request::Status),
        "ping" => Ok(Request::Ping),
        "quit" => Ok(Request::Quit),
        "restart" => Ok(Request::Restart),
        "" => Err(
            "the face expected one json line (cmd is emote, say, clear, status, ping, or quit)"
                .to_string(),
        ),
        other => Err(format!(
            "unknown command `{other}` (expected emote, say, clear, status, ping, quit, or restart)"
        )),
    }
}

#[must_use]
pub fn failure(error: impl Into<String>) -> Value {
    json!({ "ok": false, "error": error.into() })
}

/// The sentence a person or the bot hears for a successful command.
///
/// An error object has no sentence; the caller reads `error` instead.
#[must_use]
pub fn sentence(value: &Value) -> Option<String> {
    if value.get("ok")?.as_bool()? {
        let Some(mood) = value.get("mood").and_then(Value::as_str) else {
            let version = value.get("version").and_then(Value::as_str)?;
            return Some(format!("expressions {version}"));
        };
        let mut out = format!("The mood is {mood}");
        match value.get("mood_from").and_then(Value::as_str) {
            Some(name) => {
                out.push_str(" (");
                out.push_str(name);
                out.push_str(").");
            }
            None => out.push('.'),
        }
        match value.get("speech").and_then(Value::as_str) {
            Some(line) => {
                out.push_str(" The line says \"");
                out.push_str(line);
                out.push('"');
                if let Some(name) = value.get("from").and_then(Value::as_str) {
                    out.push_str(" (");
                    out.push_str(name);
                    out.push(')');
                }
                out.push('.');
            }
            None => out.push_str(" Nothing is on the line."),
        }
        if value.get("queued").and_then(Value::as_bool) == Some(true) {
            out.push_str(" This one is waiting.");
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
            parse_request(r#"{"cmd":"emote","mood":"thinking","from":"claude","for":30}"#).unwrap(),
            Request::Emote {
                mood: "thinking".into(),
                from: Some("claude".into()),
                for_secs: Some(30),
            }
        );
        assert_eq!(
            parse_request(r#"{"cmd":"say","text":"hi","priority":true}"#).unwrap(),
            Request::Say {
                text: "hi".into(),
                from: None,
                for_secs: None,
                priority: true,
            }
        );
        assert_eq!(parse_request(r#"{"cmd":"ping"}"#).unwrap(), Request::Ping);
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
        assert_eq!(
            parse_request(r#"{"cmd":"say","text":"hi","for":6}"#).unwrap(),
            Request::Say {
                text: "hi".into(),
                from: None,
                for_secs: Some(6),
                priority: false,
            }
        );
        assert!(
            parse_request(r#"{"cmd":"say","text":"hi","for":7}"#)
                .unwrap_err()
                .contains("limit is 6")
        );
        assert!(
            parse_request(r#"{"cmd":"say","text":"hi","for":1.5}"#)
                .unwrap_err()
                .contains("whole number")
        );
        assert!(
            parse_request(r#"{"cmd":"emote","mood":"idle","for":0}"#)
                .unwrap_err()
                .contains("at least 1")
        );
        assert!(parse_request("nope").unwrap_err().contains("json"));

        let said = json!({
            "ok": true,
            "mood": "alert",
            "mood_from": "claude",
            "speech": "the build failed",
            "from": "claude",
            "since_ms": 40,
            "update": "abc1234",
            "queued": true
        });
        let heard = sentence(&said).unwrap();
        assert!(heard.contains("The mood is alert (claude)."), "{heard}");
        assert!(heard.contains("the build failed"), "{heard}");
        assert!(heard.contains("(claude)."), "{heard}");
        assert!(heard.contains("waiting"), "{heard}");
        assert!(heard.contains("40 ms"), "{heard}");
        assert!(heard.contains("abc1234"), "{heard}");
        assert!(sentence(&failure("no")).is_none());
        assert_eq!(
            sentence(&json!({"ok": true, "version": "0.1.0"})).as_deref(),
            Some("expressions 0.1.0")
        );
    }
}
