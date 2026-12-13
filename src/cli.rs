//! Arguments for `expressions`.

use crate::mood::Mood;
use crate::protocol;
use crate::ui::Face;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// The face, in this terminal. `kiosk` ignores the keyboard.
    /// `listen` is a TCP address; the token comes from `EXPRESSIONS_TOKEN`.
    Show {
        kiosk: bool,
        listen: Option<String>,
        /// The round face, or `--skull` or `--neon`.
        face: Face,
    },
    Emote {
        mood: String,
        from: Option<String>,
        for_secs: Option<u64>,
    },
    /// `text` none means read the line from stdin.
    Say {
        text: Option<String>,
        from: Option<String>,
        for_secs: Option<u64>,
        priority: bool,
    },
    Clear {
        from: Option<String>,
    },
    Status {
        json: bool,
    },
    Ping,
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
  expressions                       the face, in this terminal
  expressions --kiosk               the face, ignoring the keyboard
  expressions --skull               the skull instead of the round face
  expressions --neon                a neon sign instead of the round face
  expressions --listen ADDR         also accept TCP on ADDR (needs EXPRESSIONS_TOKEN)
  expressions emote <mood>          set the mood
  expressions say <text>            put up one line, at most 240 characters
  expressions clear                 take the line down
  expressions status                what the face is showing
  expressions status --json         the same, as one json object
  expressions ping                  the version, if the face is up
  expressions mcp                   speak MCP on stdin and stdout
  expressions quit                  ask the face to exit
  expressions --list                the mood names
  expressions --help                show this help
  expressions --version             show the installed version
  expressions --update              download and install the latest version

  emote and say take --from <name> and --for <seconds>.
  clear takes --from <name> to take down that speaker only.

Moods:
  idle, attentive, thinking, working, pleased, surprised, concerned, alert, asleep

Keys, when it is not a kiosk:
  q, esc, ctrl-c             quit
  1 to 9                     preview the moods, in the order above

A line stays for 15 minutes. The mouth stops after 6 seconds, and
--for can stop it sooner. Up to 5 lines from that window are shown,
newest nearest the face. The face remembers 10. At 15 minutes that
line fades and the others move up. Anything past 240 characters is
refused. The face listens on a unix socket; the commands
above, and the MCP tools, all write to it. The socket is
$XDG_RUNTIME_DIR/grok-bot-expressions/sock. --listen opens a TCP port
beside it. Every line on that port needs the token in EXPRESSIONS_TOKEN.

On a kiosk tty, an hour with no new line turns the panels off. The next
line turns them back on. emote, clear, status, and ping leave them dark.
A face in an ordinary terminal leaves the panels alone.

When GitHub has a newer commit, the running face installs it and starts
that build in place, with the same arguments, as the foreground of this
terminal. expressions --update does this from a shell: it installs, then
asks the face to restart. A face that is not running stays stopped until
you start it.

Environment:
  EXPRESSIONS_SOCKET            socket path, instead of the default
  EXPRESSIONS_LISTEN            TCP address, if --listen was not given
  EXPRESSIONS_TOKEN             required when the TCP port is open
  EXPRESSIONS_NO_UPDATE_CHECK   don't check GitHub for a newer version
  EXPRESSIONS_REPO              git URL the update check asks
  EXPRESSIONS_INSTALL_URL       installer the update runs
";

/// `args` is the process arguments without argv0.
///
/// # Errors
/// When the arguments don't match a command.
pub fn parse(args: &[String]) -> Result<Command, String> {
    match args.first().map(String::as_str) {
        None => Ok(Command::Show {
            kiosk: false,
            listen: None,
            face: Face::Round,
        }),
        Some("--help" | "-h") if args.len() == 1 => Ok(Command::Help),
        Some("--version" | "-V") if args.len() == 1 => Ok(Command::Version),
        Some("--update") if args.len() == 1 => Ok(Command::Update),
        Some("--list" | "-l") if args.len() == 1 => Ok(Command::Moods),
        Some("mcp") if args.len() == 1 => Ok(Command::Mcp),
        Some("ping") if args.len() == 1 => Ok(Command::Ping),
        Some("quit") if args.len() == 1 => Ok(Command::Quit),
        Some("--kiosk" | "--listen" | "--skull" | "--neon") => parse_show(args),
        Some(flag) if flag.starts_with("--listen=") => parse_show(args),
        Some("clear") => parse_clear(&args[1..]),
        Some("status") => parse_status(&args[1..]),
        Some("emote") => parse_emote(&args[1..]),
        Some("say") => parse_say(&args[1..]),
        Some(other) if other.starts_with('-') => {
            Err(format!("unknown option `{other}` (try expressions --help)"))
        }
        Some(other) => Err(format!(
            "unknown command `{other}` (try expressions --help)"
        )),
    }
}

fn parse_show(args: &[String]) -> Result<Command, String> {
    let mut kiosk = false;
    let mut listen = None;
    let mut face = Face::Round;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let (name, inline) = split_opt(arg);
        match name {
            "--kiosk" if inline.is_none() => kiosk = true,
            "--skull" | "--neon" if inline.is_none() => {
                let picked = if name == "--skull" {
                    Face::Skull
                } else {
                    Face::Neon
                };
                if face != Face::Round && face != picked {
                    return Err("--skull and --neon are two faces; pick one".into());
                }
                face = picked;
            }
            "--listen" => listen = Some(take_value("listen needs an address", inline, &mut rest)?),
            _ => {
                return Err(format!("unknown option `{arg}` (try expressions --help)"));
            }
        }
    }
    Ok(Command::Show {
        kiosk,
        listen,
        face,
    })
}

fn parse_emote(args: &[String]) -> Result<Command, String> {
    let mut mood = None;
    let mut from = None;
    let mut for_secs = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let (name, inline) = split_opt(arg);
        match name {
            "--from" => from = Some(take_value("from needs a name", inline, &mut rest)?),
            "--for" => {
                for_secs = Some(parse_secs(
                    &take_value("for needs a whole number of seconds", inline, &mut rest)?,
                    protocol::check_secs,
                )?);
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option `{arg}` (try expressions --help)"));
            }
            word => {
                if mood.is_some() {
                    return Err("emote takes one mood (try expressions --help)".to_string());
                }
                mood = Some(word.to_string());
            }
        }
    }
    let Some(mood) = mood else {
        return Err(format!("emote needs a mood ({})", Mood::LIST));
    };
    let from = from.map(|name| protocol::check_from(&name)).transpose()?;
    Ok(Command::Emote {
        mood,
        from,
        for_secs,
    })
}

fn parse_say(args: &[String]) -> Result<Command, String> {
    let mut from = None;
    let mut for_secs = None;
    let mut priority = false;
    let mut words = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let (name, inline) = split_opt(arg);
        match name {
            "--from" => from = Some(take_value("from needs a name", inline, &mut rest)?),
            "--for" => {
                for_secs = Some(parse_secs(
                    &take_value("for needs a whole number of seconds", inline, &mut rest)?,
                    protocol::check_say_secs,
                )?);
            }
            "--priority" if inline.is_none() => priority = true,
            other if other.starts_with('-') => {
                return Err(format!("unknown option `{arg}` (try expressions --help)"));
            }
            word => words.push(word),
        }
    }
    let from = from.map(|name| protocol::check_from(&name)).transpose()?;
    let text = if words.is_empty() {
        None
    } else {
        Some(words.join(" "))
    };
    Ok(Command::Say {
        text,
        from,
        for_secs,
        priority,
    })
}

fn parse_clear(args: &[String]) -> Result<Command, String> {
    let mut from = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let (name, inline) = split_opt(arg);
        match name {
            "--from" => from = Some(take_value("from needs a name", inline, &mut rest)?),
            _ => return Err(format!("unknown option `{arg}` (try expressions --help)")),
        }
    }
    let from = from.map(|name| protocol::check_from(&name)).transpose()?;
    Ok(Command::Clear { from })
}

fn parse_status(args: &[String]) -> Result<Command, String> {
    let mut json = false;
    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            _ => return Err(format!("unknown option `{arg}` (try expressions --help)")),
        }
    }
    Ok(Command::Status { json })
}

fn split_opt(arg: &str) -> (&str, Option<&str>) {
    match arg.split_once('=') {
        Some((name, value)) => (name, Some(value)),
        None => (arg, None),
    }
}

fn take_value(
    missing: &str,
    inline: Option<&str>,
    rest: &mut std::slice::Iter<String>,
) -> Result<String, String> {
    let value = match inline {
        Some(value) => value.to_string(),
        None => rest.next().ok_or_else(|| missing.to_string())?.clone(),
    };
    if value.is_empty() {
        return Err(missing.to_string());
    }
    Ok(value)
}

fn parse_secs(raw: &str, check: fn(u64) -> Result<u64, String>) -> Result<u64, String> {
    let secs = raw
        .parse::<u64>()
        .map_err(|_| "for needs a whole number of seconds".to_string())?;
    check(secs)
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
        assert_eq!(
            parse(&args(&[])).unwrap(),
            Command::Show {
                kiosk: false,
                listen: None,
                face: Face::Round
            }
        );
        assert_eq!(
            parse(&args(&["--kiosk"])).unwrap(),
            Command::Show {
                kiosk: true,
                listen: None,
                face: Face::Round
            }
        );
        assert_eq!(
            parse(&args(&["--skull", "--kiosk"])).unwrap(),
            Command::Show {
                kiosk: true,
                listen: None,
                face: Face::Skull
            }
        );
        assert_eq!(
            parse(&args(&["--kiosk", "--neon"])).unwrap(),
            Command::Show {
                kiosk: true,
                listen: None,
                face: Face::Neon
            }
        );
        assert!(parse(&args(&["--skull", "--neon"])).is_err());
        assert_eq!(
            parse(&args(&["--listen", "100.1.2.3:7878", "--kiosk"])).unwrap(),
            Command::Show {
                kiosk: true,
                listen: Some("100.1.2.3:7878".into()),
                face: Face::Round
            }
        );
        assert_eq!(
            parse(&args(&["emote", "alert"])).unwrap(),
            Command::Emote {
                mood: "alert".into(),
                from: None,
                for_secs: None
            }
        );
        assert_eq!(
            parse(&args(&[
                "emote", "working", "--from", "claude", "--for", "30"
            ]))
            .unwrap(),
            Command::Emote {
                mood: "working".into(),
                from: Some("claude".into()),
                for_secs: Some(30)
            }
        );
        assert_eq!(
            parse(&args(&["say", "hello", "there"])).unwrap(),
            Command::Say {
                text: Some("hello there".into()),
                from: None,
                for_secs: None,
                priority: false
            }
        );
        assert_eq!(
            parse(&args(&[
                "say",
                "--from",
                "codex",
                "--for",
                "6",
                "--priority",
                "hold on"
            ]))
            .unwrap(),
            Command::Say {
                text: Some("hold on".into()),
                from: Some("codex".into()),
                for_secs: Some(6),
                priority: true
            }
        );
        assert_eq!(
            parse(&args(&["say"])).unwrap(),
            Command::Say {
                text: None,
                from: None,
                for_secs: None,
                priority: false
            }
        );
        assert_eq!(
            parse(&args(&["status", "--json"])).unwrap(),
            Command::Status { json: true }
        );
        assert_eq!(parse(&args(&["ping"])).unwrap(), Command::Ping);
        assert_eq!(parse(&args(&["mcp"])).unwrap(), Command::Mcp);
        assert_eq!(parse(&args(&["--update"])).unwrap(), Command::Update);
        assert!(
            parse(&args(&["emote"]))
                .unwrap_err()
                .contains("needs a mood")
        );
        assert!(
            parse(&args(&["say", "--for", "0"]))
                .unwrap_err()
                .contains("at least 1")
        );
        assert!(
            parse(&args(&["say", "--for", "7", "no"]))
                .unwrap_err()
                .contains("limit is 6")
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
