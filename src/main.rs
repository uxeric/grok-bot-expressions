use std::io::{self, IsTerminal, Read, stdout};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::cursor::{Hide, Show};
use ratatui::crossterm::event;
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};

use grok_bot_expressions::cli::{self, Command};
use grok_bot_expressions::ipc::{self, SocketGuard};
use grok_bot_expressions::keys::{self, Action};
use grok_bot_expressions::mcp;
use grok_bot_expressions::protocol::{self, After, Request};
use grok_bot_expressions::state::App;
use grok_bot_expressions::theme::Watch;
use grok_bot_expressions::ui;
use grok_bot_expressions::update;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match cli::parse(&args) {
        Ok(Command::Help) => {
            println!("{}", cli::HELP);
            ExitCode::SUCCESS
        }
        Ok(Command::Version) => {
            let rev = update::installed_rev()
                .unwrap_or_else(|| "not installed by install.sh".to_string());
            println!("expressions {} ({rev})", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Command::Moods) => {
            print!("{}", cli::list());
            ExitCode::SUCCESS
        }
        Ok(Command::Mcp) => match mcp::serve() {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("expressions: could not speak mcp ({err})");
                ExitCode::from(1)
            }
        },
        Ok(Command::Update) => update_and_restart(),
        Ok(Command::Show { kiosk }) => show(&args, kiosk),
        Ok(command) => match client_request(command) {
            Ok(request) => client(request),
            Err(message) => {
                eprintln!("expressions: {message}");
                ExitCode::from(1)
            }
        },
        Err(message) => {
            eprintln!("expressions: {message}");
            ExitCode::from(2)
        }
    }
}

fn show(args: &[String], kiosk: bool) -> ExitCode {
    if !stdout().is_terminal() {
        eprintln!("expressions: not a terminal");
        return ExitCode::from(1);
    }
    let path = ipc::socket_path();
    let listener = match ipc::listen_at(&path) {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("expressions: {err}");
            return ExitCode::from(1);
        }
    };
    // Drop removes the socket file, including when entering the terminal fails.
    // Taken before an exec, so the new process can bind the same path.
    let mut socket = Some(SocketGuard::new(path));
    if let Err(err) = listener.set_nonblocking(true) {
        eprintln!("expressions: {err}");
        return ExitCode::from(1);
    }
    // Resolved now, before an installer replaces the file. Execing the path
    // afterwards opens the new binary, not the deleted inode of this one.
    let exe = std::env::current_exe().ok();
    let mut app = App::new(kiosk);
    let mut terminal = match Terminal::new(CrosstermBackend::new(stdout())) {
        Ok(terminal) => terminal,
        Err(err) => {
            eprintln!("expressions: {err}");
            return ExitCode::from(1);
        }
    };
    let mut watch = Watch::open();
    let mut auto = true;
    loop {
        let stop = {
            let session = match Session::enter() {
                Ok(session) => session,
                Err(err) => {
                    eprintln!("expressions: {err}");
                    return ExitCode::from(1);
                }
            };
            let stop = event_loop(&mut terminal, &mut app, &listener, &mut watch, auto);
            drop(session);
            stop
        };
        let stop = match stop {
            Ok(stop) => stop,
            Err(err) => {
                eprintln!("expressions: {err}");
                return ExitCode::from(1);
            }
        };
        match stop {
            Stop::Quit => return ExitCode::SUCCESS,
            Stop::Restart => return restart_face(socket.take(), exe.as_ref(), args),
            Stop::Update => {
                auto = false;
                let before = update::installed_rev();
                if let Err(message) = update::install() {
                    eprintln!("expressions: {message}");
                    continue;
                }
                // The installer can exit successfully and leave the recorded
                // commit unchanged. Restarting then would run this same binary
                // and find the same update again.
                if update::installed_rev() == before {
                    eprintln!("expressions: the installer left this build in place.");
                    continue;
                }
                return restart_face(socket.take(), exe.as_ref(), args);
            }
        }
    }
}

fn restart_face(socket: Option<SocketGuard>, exe: Option<&PathBuf>, args: &[String]) -> ExitCode {
    drop(socket);
    let Some(exe) = exe else {
        eprintln!(
            "expressions: could not find where expressions is installed; nothing was restarted."
        );
        return ExitCode::from(1);
    };
    let (message, code) = update::restart(exe, args);
    eprintln!("expressions: {message}");
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}

fn client_request(command: Command) -> Result<Request, String> {
    match command {
        Command::Emote(mood) => Ok(Request::Emote { mood }),
        Command::Say(Some(text)) => Ok(Request::Say { text }),
        Command::Say(None) => Ok(Request::Say { text: read_line()? }),
        Command::Clear => Ok(Request::Clear),
        Command::Status => Ok(Request::Status),
        Command::Quit => Ok(Request::Quit),
        Command::Show { .. }
        | Command::Mcp
        | Command::Update
        | Command::Help
        | Command::Version
        | Command::Moods => unreachable!("those commands are handled before this"),
    }
}

fn read_line() -> Result<String, String> {
    if io::stdin().is_terminal() {
        return Err("tell it what to say".to_string());
    }
    let mut text = String::new();
    io::stdin()
        .read_to_string(&mut text)
        .map_err(|err| format!("could not read the line ({err})"))?;
    Ok(text)
}

fn client(request: Request) -> ExitCode {
    match ipc::transact(&request) {
        Ok(value) if value.get("ok").and_then(serde_json::Value::as_bool) == Some(true) => {
            if let Some(sentence) = protocol::sentence(&value) {
                println!("{sentence}");
            }
            ExitCode::SUCCESS
        }
        Ok(value) => {
            let error = value
                .get("error")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("the face refused");
            eprintln!("expressions: {error}");
            ExitCode::from(1)
        }
        Err(error) => {
            eprintln!("expressions: {error}");
            ExitCode::from(1)
        }
    }
}

fn update_and_restart() -> ExitCode {
    if let Err(message) = update::install() {
        eprintln!("expressions: {message}");
        return ExitCode::from(1);
    }
    match ipc::transact(&Request::Restart) {
        Ok(value) if value.get("ok").and_then(serde_json::Value::as_bool) == Some(true) => {
            println!("updated. the face is restarting.");
            return ExitCode::SUCCESS;
        }
        Ok(_) | Err(_) => {}
    }
    // A face from before restarts were a command only knows quit. A service
    // brings that one back. A face that is not running stays stopped.
    match ipc::transact(&Request::Quit) {
        Ok(value) if value.get("ok").and_then(serde_json::Value::as_bool) == Some(true) => {
            println!(
                "updated. the face was asked to exit. the tty2 service starts it again; otherwise run expressions."
            );
        }
        _ => println!("updated. run expressions to bring the face back."),
    }
    ExitCode::SUCCESS
}

/// Why the face left the event loop.
enum Stop {
    Quit,
    /// The installer has already replaced the binary. Exec it.
    Restart,
    /// GitHub has a newer commit. Install, then exec.
    Update,
}

/// Restores the terminal on every exit path, including a panic in the loop.
struct Session {
    raw: bool,
}

impl Session {
    fn enter() -> io::Result<Self> {
        execute!(stdout(), EnterAlternateScreen, Hide)?;
        if let Err(err) = enable_raw_mode() {
            let _ = execute!(stdout(), Show, LeaveAlternateScreen);
            return Err(err);
        }
        Ok(Self { raw: true })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.raw {
            let _ = disable_raw_mode();
        }
        let _ = execute!(stdout(), Show, LeaveAlternateScreen);
    }
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
    listener: &std::os::unix::net::UnixListener,
    watch: &mut Watch,
    auto: bool,
) -> io::Result<Stop> {
    // One attempt per process. A failed install comes back here with auto false,
    // so a broken build does not retry on every frame.
    let mut check = if auto { update::spawn_check() } else { None };
    let mut last = Instant::now();
    let mut next_theme = Instant::now();
    loop {
        match ipc::drain(listener, app) {
            After::Quit => return Ok(Stop::Quit),
            After::Restart => return Ok(Stop::Restart),
            After::Stay => {}
        }
        let now = Instant::now();
        let elapsed = u64::try_from(now.duration_since(last).as_millis()).unwrap_or(0);
        let steps = (elapsed / 16).min(8);
        if steps > 0 {
            app.advance(steps);
            last += Duration::from_millis(steps * 16);
        }
        if now >= next_theme {
            watch.poll();
            next_theme = now + Duration::from_secs(1);
        }
        if let Some(receiver) = &check {
            match receiver.try_recv() {
                Ok(rev) => {
                    app.offer_update(rev);
                    return Ok(Stop::Update);
                }
                Err(TryRecvError::Disconnected) => check = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        terminal.draw(|frame| ui::render(frame, app, watch.palette()))?;
        let wait = if app.resting() {
            Duration::from_millis(200)
        } else {
            Duration::from_millis(16)
        };
        if !event::poll(wait)? {
            continue;
        }
        let event = event::read()?;
        if app.is_kiosk() {
            continue;
        }
        match keys::on_event(event) {
            Some(Action::Quit) => return Ok(Stop::Quit),
            Some(Action::Mood(mood)) => app.emote(mood),
            None => {}
        }
    }
}
