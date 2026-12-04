//! Finds out whether GitHub has a newer build than the one installed.
//!
//! `install.sh` records the commit it built. On launch, a background thread asks the
//! repository for its HEAD. When the two differ, `status` says an update is ready.
//! Without the record (a checkout with local changes, or `cargo run`) there is nothing
//! to compare, so no check runs.

use std::io::Read;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use crate::ipc;

const REPO: &str = "https://github.com/uxeric/grok-bot-expressions.git";
const INSTALL_URL: &str =
    "https://raw.githubusercontent.com/uxeric/grok-bot-expressions/HEAD/install.sh";
/// A slow or offline network gives up quietly after this.
const CHECK_TIMEOUT: Duration = Duration::from_secs(8);

/// The short commit `install.sh` built, if it recorded one.
#[must_use]
pub fn installed_rev() -> Option<String> {
    let rev = std::fs::read_to_string(ipc::data_dir().join("installed-rev")).ok()?;
    let rev = rev.trim();
    (!rev.is_empty()).then(|| rev.to_string())
}

/// Hashes of different lengths name the same commit when one starts with the other.
#[must_use]
pub fn is_newer(installed: &str, remote: &str) -> bool {
    !remote.starts_with(installed) && !installed.starts_with(remote)
}

/// Starts the check in the background. The receiver gets the remote short hash
/// only when there's something newer; it disconnects otherwise.
#[must_use]
pub fn spawn_check() -> Option<Receiver<String>> {
    if cfg!(test) || std::env::var_os("EXPRESSIONS_NO_UPDATE_CHECK").is_some() {
        return None;
    }
    let installed = installed_rev()?;
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        if let Some(remote) = remote_rev()
            && is_newer(&installed, &remote)
        {
            let _ = sender.send(remote);
        }
    });
    Some(receiver)
}

fn remote_rev() -> Option<String> {
    let repo = std::env::var("EXPRESSIONS_REPO").unwrap_or_else(|_| REPO.to_string());
    let mut child = Command::new("git")
        .args(["ls-remote", &repo, "HEAD"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait().ok()? {
            Some(status) if status.success() => break,
            Some(_) => return None,
            None if started.elapsed() > CHECK_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    let mut out = String::new();
    child.stdout.take()?.read_to_string(&mut out).ok()?;
    let sha = out.split_whitespace().next()?;
    (sha.len() >= 7).then(|| sha[..7].to_string())
}

/// Downloads and runs the installer, which rebuilds expressions in place.
///
/// # Errors
/// When `bash` can't be started, or the installer does not finish.
pub fn install() -> Result<(), String> {
    let url = std::env::var("EXPRESSIONS_INSTALL_URL").unwrap_or_else(|_| INSTALL_URL.to_string());
    let status = Command::new("bash")
        .arg("-c")
        .arg(format!("curl -fsSL '{url}' | bash"))
        .status()
        .map_err(|err| format!("could not run the installer ({err})"))?;
    if status.success() {
        Ok(())
    } else {
        Err(exit_message(status))
    }
}

fn exit_message(status: ExitStatus) -> String {
    let _ = status;
    "the update did not finish; the previous version is still installed".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_different_remote_commit_is_newer_but_a_prefix_match_is_not() {
        assert!(is_newer("df4f736", "6159bba"));
        assert!(!is_newer("df4f736", "df4f736"));
        assert!(
            !is_newer("df4f7361", "df4f736"),
            "a longer local hash of the same commit"
        );
        assert!(!is_newer("df4f736", "df4f736a"));
    }

    #[test]
    fn tests_never_check_the_network() {
        assert!(spawn_check().is_none());
    }
}
