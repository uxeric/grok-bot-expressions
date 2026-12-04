//! Arguments for `expressions`.

use crate::mood::Mood;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// The face, in this terminal. `kiosk` ignores the keyboard.
    Show {
        kiosk: bool,
    },
    Emote(String),
    /// None means read the line from stdin.
    Say(Option<String>),
    Clear,
    Status,
    Mcp,
    Quit,
    Update,
    Help,
    Version,
    Moods,
}

pub const HELP: &str = "\
expressions: a face for Grok Bot

Usage:
  expressions                 the face, in this terminal
  expressions --kiosk         the face, ignoring the keyboard
  expressions emote <mood>    set the mood
  expressions say <text>      put up one line, at most 240 characters
  expressions clear           take the line down
  expressions status          what the face is showing
  expressions mcp             speak MCP on stdin and stdout
  expressions quit            ask the face to exit
  expressions --list          the mood names
  expressions --help          show this help
  expressions --version       show the installed version
  expressions --update        download and install the latest version

Moods:
  idle, attentive, thinking, working, pleased, surprised, concerned, alert, asleep

Keys, when it is not a kiosk:
  q, esc, ctrl-c             quit
  1 to 9                     preview the moods, in the order above

A line stays up until the next one or a clear. Anything past 240 characters is
refused. The face listens on a unix socket; the commands above, and the MCP
tools, all write to it. The socket is $XDG_RUNTIME_DIR/grok-bot-expressions/sock.

When GitHub has a newer commit, the running face installs it and starts that
build in place, with the same arguments. expressions --update does this from
a shell: it installs, then asks the face to restart. A face that is not
running stays stopped until you start it.

Environment:
  EXPRESSIONS_SOCKET            socket path, instead of the default
  EXPRESSIONS_NO_UPDATE_CHECK   don't check GitHub for a newer version
  EXPRESSIONS_REPO              git URL the update check asks
  EXPRESSIONS_INSTALL_URL       installer the update runs
";

/// `args` is the process arguments without argv0.
///
/// # Errors
/// When the arguments don't match a command.
pub fn parse(args: &[String]) -> Result<Command, String> {
    match args {
        [] => Ok(Command::Show { kiosk: false }),
        [flag] if flag == "--kiosk" => Ok(Command::Show { kiosk: true }),
        [flag] if flag == "--help" || flag == "-h" => Ok(Command::Help),
        [flag] if flag == "--version" || flag == "-V" => Ok(Command::Version),
        [flag] if flag == "--update" => Ok(Command::Update),
        [flag] if flag == "--list" || flag == "-l" => Ok(Command::Moods),
        [cmd] if cmd == "mcp" => Ok(Command::Mcp),
        [cmd] if cmd == "clear" => Ok(Command::Clear),
        [cmd] if cmd == "status" => Ok(Command::Status),
        [cmd] if cmd == "quit" => Ok(Command::Quit),
        [cmd] if cmd == "emote" => Err(format!("emote needs a mood ({})", Mood::LIST)),
        [cmd] if cmd == "say" => Ok(Command::Say(None)),
        [cmd, mood] if cmd == "emote" => {
            if mood.starts_with('-') {
                Err(format!("unknown option `{mood}` (try expressions --help)"))
            } else {
                Ok(Command::Emote(mood.clone()))
            }
        }
        [cmd, rest @ ..] if cmd == "say" => Ok(Command::Say(Some(rest.join(" ")))),
        [other, ..] if other.starts_with('-') => {
            Err(format!("unknown option `{other}` (try expressions --help)"))
        }
        [other, ..] => Err(format!(
            "unknown command `{other}` (try expressions --help)"
        )),
    }
}

/// Every mood, one a line.
#[must_use]
pub fn list() -> String {
    let mut out = String::new();
    for mood in Mood::ALL {
        out.push_str(mood.name());
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|part| (*part).to_string()).collect()
    }

    #[test]
    fn the_face_the_tools_and_the_usage_errors() {
        assert_eq!(parse(&args(&[])).unwrap(), Command::Show { kiosk: false });
        assert_eq!(
            parse(&args(&["--kiosk"])).unwrap(),
            Command::Show { kiosk: true }
        );
        assert_eq!(
            parse(&args(&["emote", "alert"])).unwrap(),
            Command::Emote("alert".into())
        );
        assert_eq!(
            parse(&args(&["say", "hello", "there"])).unwrap(),
            Command::Say(Some("hello there".into()))
        );
        assert_eq!(parse(&args(&["say"])).unwrap(), Command::Say(None));
        assert_eq!(parse(&args(&["mcp"])).unwrap(), Command::Mcp);
        assert_eq!(parse(&args(&["--update"])).unwrap(), Command::Update);
        assert!(
            parse(&args(&["emote"]))
                .unwrap_err()
                .contains("needs a mood")
        );
        assert!(
            parse(&args(&["--nope"]))
                .unwrap_err()
                .contains("unknown option")
        );
        assert!(
            parse(&args(&["dance"]))
                .unwrap_err()
                .contains("unknown command")
        );
        assert_eq!(list().lines().count(), Mood::ALL.len());
    }
}
