use std::io::{self, IsTerminal, Read, stdout};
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
use grok_bot_expressions::protocol::{self, Request};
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
        Ok(Command::Show { kiosk }) => show(kiosk),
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

fn show(kiosk: bool) -> ExitCode {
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
    let _socket = SocketGuard::new(path);
    if let Err(err) = listener.set_nonblocking(true) {
        eprintln!("expressions: {err}");
        return ExitCode::from(1);
    }
    let mut app = App::new(kiosk);
    match launch(&mut app, &listener) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("expressions: {err}");
            ExitCode::from(1)
        }
    }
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
    match ipc::transact(&Request::Quit) {
        Ok(_) => println!("updated. the face is restarting."),
        Err(_) => println!("updated. run expressions to bring the face back."),
    }
    ExitCode::SUCCESS
}

fn launch(app: &mut App, listener: &std::os::unix::net::UnixListener) -> io::Result<()> {
    let mut watch = Watch::open();
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout()))?;
    let session = Session::enter()?;
    let result = event_loop(&mut terminal, app, listener, &mut watch);
    drop(session);
    result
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
) -> io::Result<()> {
    let mut check = update::spawn_check();
    let mut last = Instant::now();
    let mut next_theme = Instant::now();
    loop {
        if ipc::drain(listener, app) {
            break;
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
                    check = None;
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
            Some(Action::Quit) => break,
            Some(Action::Mood(mood)) => app.emote(mood),
            None => {}
        }
    }
    Ok(())
}
