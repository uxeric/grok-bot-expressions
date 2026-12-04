//! Finds a newer build, installs it, and restarts into it.
//!
//! `install.sh` records the commit it built. The face asks GitHub for HEAD in the
//! background. When that commit is newer, the face runs the installer and execs the
//! new binary in this same process, with the same arguments. `expressions --update`
//! runs the installer from a shell and then asks the face to do that exec.
//! Without an install record there is nothing to compare, so no check runs.

use std::io::Read;
use std::path::Path;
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
    read_rev_file(&ipc::data_dir().join("installed-rev"))
}

/// Hashes of different lengths name the same commit when one starts with the other.
#[must_use]
pub fn is_newer(installed: &str, remote: &str) -> bool {
    !remote.starts_with(installed) && !installed.starts_with(remote)
}

/// The install record at `path`, if it names a commit.
#[must_use]
pub fn read_rev_file(path: &Path) -> Option<String> {
    let rev = std::fs::read_to_string(path).ok()?;
    let rev = rev.trim();
    (!rev.is_empty()).then(|| rev.to_string())
}

/// Two non-empty hashes name one commit, including when one is a prefix.
#[must_use]
pub fn same_commit(left: &str, right: &str) -> bool {
    !left.is_empty() && !right.is_empty() && !is_newer(left, right)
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

/// Replace this process with the binary at `exe`, passing `args` after the program name.
///
/// `exe` has to be the path captured before the installer replaces the file. On success
/// this does not return.
pub fn restart(exe: &Path, args: &[String]) -> (String, i32) {
    use std::os::unix::process::CommandExt;
    let error = Command::new(exe).args(args).exec();
    (
        format!(
            "updated, but could not restart {} ({error}). Run expressions again.",
            exe.display()
        ),
        1,
    )
}

/// Run the installer, then exec the binary that replaced this one.
///
/// The path is resolved before the installer runs. Execing `/proc/self/exe` afterwards
/// can still be the deleted inode.
pub fn install_and_restart(args: &[String]) -> (String, i32) {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => {
            return (
                format!(
                    "could not find where expressions is installed ({error}); nothing was updated."
                ),
                1,
            );
        }
    };
    if let Err(message) = install() {
        return (message, 1);
    }
    restart(&exe, args)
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
        assert!(same_commit("df4f736", "df4f7361"));
        assert!(!same_commit("", "df4f736"));
        assert!(!same_commit("df4f736", "6159bba"));
    }

    #[test]
    fn tests_never_check_the_network() {
        assert!(spawn_check().is_none());
    }

    #[test]
    fn restarting_after_an_update_runs_the_new_binary_that_replaced_this_one() {
        if std::env::var_os("EXPRESSIONS_RESTART_CHILD").is_some() {
            let url = std::env::var("EXPRESSIONS_INSTALL_URL").unwrap();
            assert!(
                url.starts_with("file://"),
                "the child must not run the real installer ({url})"
            );
            let (message, code) = install_and_restart(&["--kiosk".to_string()]);
            eprintln!("{message}");
            std::process::exit(code);
        }
        let dir = std::env::temp_dir().join(format!("expressions-restart-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let running = dir.join("expressions");
        let marker = dir.join("restarted");
        std::fs::copy(std::env::current_exe().unwrap(), &running).unwrap();
        std::fs::write(
            dir.join("new-expressions"),
            format!("#!/bin/sh\necho \"$0 $*\" > '{}'\n", marker.display()),
        )
        .unwrap();
        std::fs::write(
            dir.join("install.sh"),
            format!(
                "install -m755 '{}' '{}'\n",
                dir.join("new-expressions").display(),
                running.display()
            ),
        )
        .unwrap();
        let out = Command::new(&running)
            .args([
                "--exact",
                "update::tests::restarting_after_an_update_runs_the_new_binary_that_replaced_this_one",
                "--nocapture",
            ])
            .env("EXPRESSIONS_RESTART_CHILD", "1")
            .env(
                "EXPRESSIONS_INSTALL_URL",
                format!("file://{}", dir.join("install.sh").display()),
            )
            .output()
            .unwrap();
        let restarted = std::fs::read_to_string(&marker).ok();
        let stderr = String::from_utf8_lossy(&out.stderr).to_string();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            restarted,
            Some(format!("{} --kiosk\n", running.display())),
            "the installed binary runs with the same arguments; stderr: {stderr}"
        );
    }
}
