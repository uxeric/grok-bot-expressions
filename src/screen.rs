//! The kiosk panels. Cage is the compositor on tty2 and the later kiosk ttys,
//! and `wlr-randr` is how this face asks it to cut the signal.

use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::ipc;

/// Talks to cage, and only to cage. A face on the desktop shares that
/// compositor, and the same call would turn the desktop's panels off.
pub struct Screen {
    active: bool,
    /// `Some` once the panels are known to match what the hour wants.
    on: Option<bool>,
    placed: Vec<Placed>,
    bin: PathBuf,
    layout_path: PathBuf,
    warned: bool,
    /// The desired state of the last attempt, so a line does not wait out an off-retry.
    tried: Option<bool>,
    retry_at: Option<Instant>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Placed {
    name: String,
    x: i32,
    y: i32,
}

struct Head {
    name: String,
    enabled: bool,
    x: Option<i32>,
    y: Option<i32>,
}

impl Screen {
    /// `kiosk` is `--kiosk`. The process also has to be running under cage.
    #[must_use]
    pub fn watch(kiosk: bool) -> Self {
        let mut screen = Self::inert();
        if !kiosk || !under_cage() {
            return screen;
        }
        let Some(bin) = find_bin("wlr-randr") else {
            eprintln!("expressions: wlr-randr is not installed, so the panels stay lit");
            return screen;
        };
        screen.active = true;
        screen.bin = bin;
        screen.layout_path = ipc::data_dir().join("panels");
        screen
    }

    /// The panels are off, so the loop can wait.
    #[must_use]
    pub fn is_dark(&self) -> bool {
        self.on == Some(false)
    }

    /// `quiet_hour` is [`crate::state::App::quiet_hour`].
    pub fn follow(&mut self, quiet_hour: bool) {
        if !self.active {
            return;
        }
        let want_on = !quiet_hour;
        // While dark, look again. A panel that lost the signal can come back on its own.
        if !want_on && self.on == Some(false) {
            self.keep_dark();
            return;
        }
        if self.on == Some(want_on) {
            return;
        }
        if self.tried == Some(want_on) && self.retry_at.is_some_and(|at| Instant::now() < at) {
            return;
        }
        self.tried = Some(want_on);
        match self.apply(want_on) {
            Ok(()) => {
                self.on = Some(want_on);
                self.retry_at = None;
                self.warned = false;
            }
            Err(err) => {
                if !self.warned {
                    eprintln!("expressions: {err}");
                    self.warned = true;
                }
                // A line is waiting on the way back up. An off that failed can wait.
                let pause = if want_on { 1 } else { 60 };
                self.retry_at = Some(Instant::now() + Duration::from_secs(pause));
            }
        }
    }

    fn apply(&mut self, on: bool) -> Result<(), String> {
        let heads = list(&self.bin)?;
        if on {
            self.wake(&heads)
        } else {
            self.sleep(&heads)
        }
    }

    fn keep_dark(&mut self) {
        if self.retry_at.is_some_and(|at| Instant::now() < at) {
            return;
        }
        self.retry_at = Some(Instant::now() + Duration::from_secs(30));
        if let Err(err) = self.apply(false)
            && !self.warned
        {
            eprintln!("expressions: {err}");
            self.warned = true;
        }
    }

    fn sleep(&mut self, heads: &[Head]) -> Result<(), String> {
        let enabled: Vec<Placed> = heads
            .iter()
            .filter(|head| head.enabled)
            .map(Placed::from)
            .collect();
        if enabled.is_empty() {
            return Ok(());
        }
        // Keep heads that have dropped off the bus, and refresh the ones still lit.
        // A restart while dark reads this back, so the panels do not pile up at the origin.
        if self.placed.is_empty() {
            self.placed = read_layout(&self.layout_path);
        }
        for place in &enabled {
            match self.placed.iter_mut().find(|kept| kept.name == place.name) {
                Some(kept) => *kept = place.clone(),
                None => self.placed.push(place.clone()),
            }
        }
        write_layout(&self.layout_path, &self.placed)?;
        run(&self.bin, &off_args(&enabled))?;
        Ok(())
    }

    fn wake(&mut self, heads: &[Head]) -> Result<(), String> {
        if self.placed.is_empty() {
            self.placed = read_layout(&self.layout_path);
        }
        // Only heads this face turned off. One that was already dark stays dark.
        if self.placed.is_empty() {
            return Ok(());
        }
        let dark: Vec<Placed> = self
            .placed
            .iter()
            .filter(|place| {
                heads
                    .iter()
                    .any(|head| head.name == place.name && !head.enabled)
            })
            .cloned()
            .collect();
        if !dark.is_empty() {
            run(&self.bin, &on_args(&dark))?;
        }
        self.placed.retain(
            |place| match heads.iter().find(|head| head.name == place.name) {
                Some(head) if head.enabled => false,
                Some(_) if dark.iter().any(|turned| turned.name == place.name) => false,
                Some(_) => true,
                // The monitor dropped off the bus with the signal. Try again once it returns.
                None => true,
            },
        );
        if self.placed.is_empty() {
            let _ = fs::remove_file(&self.layout_path);
            return Ok(());
        }
        let _ = write_layout(&self.layout_path, &self.placed);
        Err("the panels are not all back yet".to_string())
    }

    fn inert() -> Self {
        Self {
            active: false,
            on: None,
            placed: Vec::new(),
            bin: PathBuf::new(),
            layout_path: PathBuf::new(),
            warned: false,
            tried: None,
            retry_at: None,
        }
    }
}

impl Placed {
    fn from(head: &Head) -> Self {
        Self {
            name: head.name.clone(),
            x: head.x.unwrap_or(0),
            y: head.y.unwrap_or(0),
        }
    }
}

fn under_cage() -> bool {
    let mut pid = std::process::id();
    for _ in 0..16 {
        if read_comm(pid).as_deref() == Some("cage") {
            return true;
        }
        match read_ppid(pid) {
            Some(next) if next > 1 && next != pid => pid = next,
            _ => return false,
        }
    }
    false
}

fn read_comm(pid: u32) -> Option<String> {
    let text = fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    Some(text.trim().to_string())
}

fn read_ppid(pid: u32) -> Option<u32> {
    let text = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("PPid:") {
            return rest.trim().parse().ok();
        }
    }
    None
}

fn find_bin(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).find_map(|dir| {
        let candidate = dir.join(name);
        let mode = fs::metadata(&candidate).ok()?.permissions().mode();
        (candidate.is_file() && mode & 0o111 != 0).then_some(candidate)
    })
}

/// Names and positions of the heads cage is driving.
fn parse_listing(text: &str) -> Vec<Head> {
    let mut heads: Vec<Head> = Vec::new();
    for line in text.lines() {
        if line.starts_with(' ') || line.is_empty() {
            let Some(head) = heads.last_mut() else {
                continue;
            };
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("Enabled:") {
                head.enabled = rest.trim() == "yes";
            } else if let Some(rest) = trimmed.strip_prefix("Position:") {
                let Some((x, y)) = rest.trim().split_once(',') else {
                    continue;
                };
                if let (Ok(x), Ok(y)) = (x.parse(), y.parse()) {
                    head.x = Some(x);
                    head.y = Some(y);
                }
            }
        } else if let Some(name) = line.split_whitespace().next() {
            heads.push(Head {
                name: name.to_string(),
                enabled: false,
                x: None,
                y: None,
            });
        }
    }
    heads
}

fn off_args(placed: &[Placed]) -> Vec<String> {
    let mut args = Vec::with_capacity(placed.len() * 3);
    for place in placed {
        args.push("--output".to_string());
        args.push(place.name.clone());
        args.push("--off".to_string());
    }
    args
}

fn on_args(placed: &[Placed]) -> Vec<String> {
    let mut args = Vec::with_capacity(placed.len() * 4);
    for place in placed {
        args.push("--output".to_string());
        args.push(place.name.clone());
        args.push("--on".to_string());
        // One argument, so a negative position is not taken for a flag.
        args.push(format!("--pos={},{}", place.x, place.y));
    }
    args
}

fn layout_text(placed: &[Placed]) -> String {
    let mut text = String::new();
    for place in placed {
        text.push_str(&place.name);
        text.push(' ');
        text.push_str(&place.x.to_string());
        text.push(' ');
        text.push_str(&place.y.to_string());
        text.push('\n');
    }
    text
}

fn parse_layout(text: &str) -> Vec<Placed> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let name = parts.next()?.to_string();
            let x = parts.next()?.parse().ok()?;
            let y = parts.next()?.parse().ok()?;
            Some(Placed { name, x, y })
        })
        .collect()
}

fn write_layout(path: &Path, placed: &[Placed]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("could not store the panel layout ({err})"))?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, layout_text(placed))
        .map_err(|err| format!("could not store the panel layout ({err})"))?;
    fs::rename(&tmp, path).map_err(|err| format!("could not store the panel layout ({err})"))
}

fn read_layout(path: &Path) -> Vec<Placed> {
    fs::read_to_string(path)
        .map(|text| parse_layout(&text))
        .unwrap_or_default()
}

fn list(bin: &Path) -> Result<Vec<Head>, String> {
    let (ok, out, err) = run_capture(bin, &[])?;
    if !ok {
        return Err(format!("could not see the panels ({})", note(&err)));
    }
    Ok(parse_listing(&out))
}

fn run(bin: &Path, args: &[String]) -> Result<(), String> {
    let (ok, _, err) = run_capture(bin, args)?;
    if ok {
        Ok(())
    } else {
        Err(format!("could not change the panels ({})", note(&err)))
    }
}

/// Wait at most a few seconds. A stuck compositor must not freeze the face.
fn run_capture(bin: &Path, args: &[String]) -> Result<(bool, String, String), String> {
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("could not run wlr-randr ({err})"))?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > Duration::from_secs(3) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("wlr-randr took too long".to_string());
            }
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(err) => return Err(format!("could not run wlr-randr ({err})")),
        }
    };
    let mut out = String::new();
    let mut err = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.read_to_string(&mut out);
    }
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut err);
    }
    Ok((status.success(), out, err))
}

fn note(err: &str) -> &str {
    err.lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("it failed")
        .trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTING: &str = "\
DP-1 \"left\"
  Enabled: yes
  Modes:
    1920x1080 px, 60.000000 Hz (preferred, current)
  Position: 0,0
HDMI-A-1 \"right\"
  Enabled: yes
  Position: 1920,0
DP-2 \"shelf\"
  Enabled: no
";

    #[test]
    fn an_hour_of_quiet_cuts_every_lit_panel_and_a_line_puts_them_back() {
        let heads = parse_listing(LISTING);
        let placed: Vec<Placed> = heads
            .iter()
            .filter(|head| head.enabled)
            .map(Placed::from)
            .collect();
        assert_eq!(
            placed,
            vec![
                Placed {
                    name: "DP-1".into(),
                    x: 0,
                    y: 0
                },
                Placed {
                    name: "HDMI-A-1".into(),
                    x: 1920,
                    y: 0
                },
            ],
            "a panel that was already off is left alone"
        );
        assert_eq!(
            off_args(&placed),
            ["--output", "DP-1", "--off", "--output", "HDMI-A-1", "--off",]
        );
        assert_eq!(
            on_args(&placed),
            [
                "--output",
                "DP-1",
                "--on",
                "--pos=0,0",
                "--output",
                "HDMI-A-1",
                "--on",
                "--pos=1920,0",
            ]
        );
        assert_eq!(parse_layout(&layout_text(&placed)), placed);
    }
}
