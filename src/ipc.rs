//! The unix socket the face listens on. One JSON line in, one JSON line out.

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use crate::protocol::{self, After, Request};
use crate::state::App;

/// Where the face and its clients meet.
///
/// `EXPRESSIONS_SOCKET` wins. Otherwise the socket lives under `$XDG_RUNTIME_DIR`,
/// which the kiosk sets explicitly because a system unit does not get one.
#[must_use]
pub fn socket_path() -> PathBuf {
    if let Some(path) = std::env::var_os("EXPRESSIONS_SOCKET") {
        return PathBuf::from(path);
    }
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
        return PathBuf::from(dir).join("grok-bot-expressions/sock");
    }
    if let Some(dir) = uid_runtime_dir() {
        return dir.join("grok-bot-expressions/sock");
    }
    data_dir().join("sock")
}

#[must_use]
pub fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("grok-bot-expressions")
}

/// Bind the socket, replacing a leftover file from a face that died.
///
/// # Errors
/// When another face is already listening, or the directory cannot be created.
pub fn listen_at(path: &Path) -> io::Result<UnixListener> {
    if path.exists() {
        match UnixStream::connect(path) {
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "expressions is already running",
                ));
            }
            Err(_) => {
                let _ = fs::remove_file(path);
            }
        }
    }
    if let Some(parent) = path.parent() {
        prepare_parent(parent)?;
    }
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

/// Take every connection that is waiting. A later quit or restart replaces an earlier one.
#[must_use]
pub fn drain(listener: &UnixListener, app: &mut App) -> After {
    let mut after = After::Stay;
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                let next = handle_stream(app, stream);
                if next != After::Stay {
                    after = next;
                }
            }
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    after
}

/// Read one command, write one answer, and say whether the face should exit.
pub fn handle_stream(app: &mut App, stream: UnixStream) -> After {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));
    match read_request(&stream) {
        Ok(request) => {
            let (value, after) = app.respond(&request);
            let _ = write_value(&stream, &value);
            after
        }
        Err(error) => {
            let _ = write_value(&stream, &protocol::failure(error));
            After::Stay
        }
    }
}

/// Send one command to the face at `path`.
///
/// # Errors
/// When the face is not running, or the answer is not JSON.
pub fn transact_at(path: &Path, request: &Request) -> Result<Value, String> {
    let stream = UnixStream::connect(path).map_err(|err| match err.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => {
            format!("expressions is not running (no face at {})", path.display())
        }
        _ => format!("could not reach the face ({err})"),
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    write_request(&stream, request)?;
    read_value(&stream)
}

/// Send one command to the face at [`socket_path`].
///
/// # Errors
/// When the face is not running, or the answer is not JSON.
pub fn transact(request: &Request) -> Result<Value, String> {
    transact_at(&socket_path(), request)
}

fn write_request(stream: &UnixStream, request: &Request) -> Result<(), String> {
    let line = match request {
        Request::Emote { mood } => serde_json::json!({"cmd": "emote", "mood": mood}),
        Request::Say { text } => serde_json::json!({"cmd": "say", "text": text}),
        Request::Clear => serde_json::json!({"cmd": "clear"}),
        Request::Status => serde_json::json!({"cmd": "status"}),
        Request::Quit => serde_json::json!({"cmd": "quit"}),
        Request::Restart => serde_json::json!({"cmd": "restart"}),
    };
    write_value(stream, &line)
}

fn write_value(stream: &UnixStream, value: &Value) -> Result<(), String> {
    let mut line = serde_json::to_string(value)
        .map_err(|err| format!("could not write the answer ({err})"))?;
    line.push('\n');
    let mut stream = stream;
    stream
        .write_all(line.as_bytes())
        .map_err(|err| format!("could not write the answer ({err})"))
}

fn read_request(stream: &UnixStream) -> Result<Request, String> {
    let line = read_line(stream)?;
    protocol::parse_request(&line)
}

fn read_value(stream: &UnixStream) -> Result<Value, String> {
    let line = read_line(stream)?;
    serde_json::from_str(&line)
        .map_err(|_| "the face answered with something that was not json".to_string())
}

fn read_line(stream: &UnixStream) -> Result<String, String> {
    let mut reader = BufReader::new(stream).take(8 * 1024);
    let mut buf = Vec::new();
    reader
        .read_until(b'\n', &mut buf)
        .map_err(|err| format!("could not read from the face ({err})"))?;
    if buf.is_empty() {
        return Err("the face closed the connection".to_string());
    }
    let line = String::from_utf8(buf)
        .map_err(|_| "the face sent bytes that were not utf-8".to_string())?;
    Ok(line)
}

/// Create missing parents and mark those new directories private.
///
/// An existing directory is left alone, unless it is our own `grok-bot-expressions`
/// directory. A socket path under `/tmp` must not change `/tmp`.
fn prepare_parent(parent: &Path) -> io::Result<()> {
    if parent.as_os_str().is_empty() {
        return Ok(());
    }
    let mut missing = Vec::new();
    let mut cursor = parent;
    while !cursor.exists() {
        missing.push(cursor.to_path_buf());
        match cursor.parent() {
            Some(next) if !next.as_os_str().is_empty() => cursor = next,
            _ => break,
        }
    }
    for dir in missing.iter().rev() {
        match fs::create_dir(dir) {
            Ok(()) => fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?,
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err),
        }
    }
    if parent.is_dir() && parent.ends_with("grok-bot-expressions") {
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn uid_runtime_dir() -> Option<PathBuf> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let uid = status.lines().find_map(|line| {
        let rest = line.strip_prefix("Uid:")?;
        rest.split_whitespace().next()?.parse::<u32>().ok()
    })?;
    let path = PathBuf::from(format!("/run/user/{uid}"));
    path.is_dir().then_some(path)
}

/// Removes the socket file when the face exits, including on a panic.
pub struct SocketGuard {
    path: PathBuf,
}

impl SocketGuard {
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl Drop for SocketGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_sock(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("expressions-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("sock")
    }

    #[test]
    fn a_live_socket_refuses_a_second_face_and_a_dead_one_is_replaced() {
        let path = temp_sock("listen");
        let first = listen_at(&path).unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let err = listen_at(&path).unwrap_err();
        assert!(err.to_string().contains("already running"), "{err}");
        drop(first);
        let _again = listen_at(&path).unwrap();
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_client_sets_the_mood_and_an_unknown_one_comes_back_as_an_error() {
        let path = temp_sock("roundtrip");
        let listener = listen_at(&path).unwrap();
        let server = std::thread::spawn(move || {
            let mut app = App::new(false);
            for _ in 0..2 {
                let (stream, _) = listener.accept().unwrap();
                handle_stream(&mut app, stream);
            }
            app.mood()
        });
        let ok = transact_at(
            &path,
            &Request::Emote {
                mood: "thinking".into(),
            },
        )
        .unwrap();
        assert_eq!(ok["mood"], "thinking");
        assert_eq!(ok["ok"], true);
        let err = transact_at(
            &path,
            &Request::Emote {
                mood: "happy".into(),
            },
        )
        .unwrap();
        assert!(
            err["error"].as_str().unwrap().contains("unknown mood"),
            "{err}"
        );
        assert_eq!(server.join().unwrap(), crate::mood::Mood::Thinking);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn the_socket_directory_stays_private_and_an_existing_one_keeps_its_mode() {
        let existing = temp_sock("mode");
        let parent = existing.parent().unwrap().to_path_buf();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o755)).unwrap();
        let listener = listen_at(&existing).unwrap();
        let parent_mode = fs::metadata(&parent).unwrap().permissions().mode() & 0o777;
        assert_eq!(
            parent_mode, 0o755,
            "an existing directory is not ours to chmod"
        );
        drop(listener);
        let _ = fs::remove_dir_all(&parent);

        let root = std::env::temp_dir().join(format!("expressions-new-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let path = root.join("grok-bot-expressions").join("sock");
        let listener = listen_at(&path).unwrap();
        let mode = fs::metadata(path.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o700);
        drop(listener);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_missing_face_is_told_apart_from_a_refusal() {
        let path = temp_sock("missing");
        let _ = fs::remove_dir_all(path.parent().unwrap());
        let err = transact_at(&path, &Request::Status).unwrap_err();
        assert!(err.contains("not running"), "{err}");
    }
}
