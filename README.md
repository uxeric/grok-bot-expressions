<div align="center">

<img src="assets/readme/hero.svg" width="100%" alt="The Grok bot, a round head with two vertical eyes, and under it the line: the build is finished.">

# expressions - A Face for Grok Bot

**One face, on the screen, for as long as the machine is on.**<br>
The project is `grok-bot-expressions`. The command is `expressions`.

<a href="#install"><img alt="built with Rust" src="https://img.shields.io/badge/built_with-Rust-2d3450?style=for-the-badge&logo=rust&logoColor=ddf7ff&labelColor=000000"></a>
<a href="https://ratatui.rs"><img alt="ratatui 0.30" src="https://img.shields.io/badge/ratatui-0.30-ddf7ff?style=for-the-badge&labelColor=000000&color=2d3450"></a>
<a href="https://omarchy.org"><img alt="made for Omarchy" src="https://img.shields.io/badge/made_for-Omarchy-2d3450?style=for-the-badge&labelColor=000000&color=ddf7ff"></a>

<kbd>[install](#install)</kbd>&nbsp;
<kbd>[use](#use)</kbd>&nbsp;
<kbd>[moods](#moods)</kbd>&nbsp;
<kbd>[mcp](#mcp)</kbd>&nbsp;
<kbd>[grok bot](#grok-bot)</kbd>&nbsp;
<kbd>[keys](#keys)</kbd>&nbsp;
<kbd>[faq](#faq)</kbd>

</div>

```diff
+ [ ok ] one round head, two vertical eyes
+ [ ok ] nine moods, one motion each
+ [ ok ] a line of at most 240 characters, held until the next one or a clear
+ [ ok ] the bot drives it through a socket, or through MCP
+ [ ok ] lives on tty2, in true color, with the desktop still on tty1
+ [ ok ] asleep, it draws more slowly
```

`expressions` keeps a face on the screen. The eyes are the whole product. A line appears underneath when there is something to say, and it stays there. The head is the Omarchy foreground. The eyes are black. The field is black.

<p align="center">
<img src="assets/readme/face.png" width="640" alt="The face as the terminal draws it: a round head, two vertical eyes, and under it the line: the build is finished.">
</p>

<img src="assets/readme/divider.svg" width="100%" alt="">

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/uxeric/grok-bot-expressions/HEAD/install.sh | bash
```

- It builds `expressions` from source into `~/.local/bin/expressions`, no root needed, and offers to install Rust if you don't have it.
- From a checkout, `./install.sh` builds that checkout instead of downloading.
- Take tty2 for the face with the same line and `--kiosk`. It installs [cage](https://github.com/cage-kiosk/cage) if you don't have it, enables lingering so the face can start at boot, and disables the login prompt on tty2. <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F2</kbd> is the face. <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F1</kbd> is the desktop.
- When GitHub has a newer commit, the running face installs it and starts that build in place. `expressions --update` does the same from a shell, whether the face was started from a shell or by the tty2 service. If the install does not finish, `status` still names the commit. Running the curl line again installs it too. It rebuilds only when there's something new; `--force` rebuilds anyway.
- `./install.sh --uninstall` removes it, puts the login prompt back on tty2, and `./install.sh --help` lists the settings.

```sh
curl -fsSL https://raw.githubusercontent.com/uxeric/grok-bot-expressions/HEAD/install.sh | bash -s -- --kiosk
```

## Use

```sh
expressions                 # the face, in this terminal
expressions --kiosk         # the same, ignoring the keyboard
expressions emote thinking  # set the mood
expressions say the build is finished
expressions clear           # take the line down
expressions status          # what the face is showing
expressions mcp             # speak MCP on stdin and stdout
expressions quit            # ask the face to exit
expressions --list          # the mood names
expressions --update        # install the latest build and restart the face
```

A second `say` replaces the line. The mood stays what it was. `clear` takes the line down and leaves the mood. Anything past 240 characters is refused, so the bot rewrites it. `emote`, `say`, `clear`, `status`, and `quit` talk to a face that is already running, over a unix socket.

With nothing to say, the face sits a little above center. The line is a column about 64 characters wide, left aligned, under the face. The first one grows up from a hairline. The next one changes the words in place.

## Moods

| Mood | What it does |
|---|---|
| `idle` | Eyes open. A slow blink |
| `attentive` | The eyes open a little |
| `thinking` | The eyes drift up |
| `working` | The eyes narrow and track |
| `pleased` | The eyes become arcs |
| `surprised` | The eyes open round |
| `concerned` | The eyes tilt in |
| `alert` | The eyes open wide. The field rises once to a red rim and holds |
| `asleep` | The eyes shut. The face dims and breathes, and draws more slowly |

While a line is up, the mouth opens and closes. The mood stays what you set.

`alert` uses a deep red of its own. The theme's red token is left alone.

## MCP

`expressions mcp` is a stdio MCP server. It forwards four tools to the face that is already on the screen.

```json
{
  "mcpServers": {
    "expressions": {
      "command": "expressions",
      "args": ["mcp"]
    }
  }
}
```

| Tool | What it does |
|---|---|
| `emote` | Sets the mood |
| `say` | Puts up one line. A later call replaces it |
| `clear` | Takes the line down |
| `status` | The mood, the line, how long since the last command, and whether an update is waiting |

The tools answer in a sentence. A refusal comes back as a tool error, including a line that is too long and a face that is not running.

## Grok Bot

The bot should drive the face on every task, for as long as the tools are connected. Put that rule where Grok reads it on every session: `~/.grok/rules/`. Those files load for every project, before any repo rules.

```sh
mkdir -p ~/.grok/rules
```

Save this as `~/.grok/rules/expressions.md`:

```text
With emote, say, clear, and status in your tool list, drive the face on every task. Without those tools, do the task.

emote as the work changes: thinking while you figure it out, working while you change something, attentive while you wait on the user, concerned when something is wrong, alert when it failed and needs a person, pleased when it landed, idle when you are up with nothing in hand, asleep only when you are idle and the user is away. alert stays up until you set another mood.

say one sentence, at most 240 characters, for what you are doing, what finished, or what broke. A short answer can be that sentence. The chat keeps the full answer. A later say replaces the line. clear when that sentence is no longer true.

If a call says the face is not running, continue the task.
```

`grok inspect` lists that file as a global rule.

Connect the server once, with `expressions` on `PATH`:

```sh
grok mcp add expressions -- expressions mcp
```

The face is its own process. Start it with the kiosk, or with `expressions` in a terminal, and leave it up. `grok mcp doctor expressions` checks that the server starts. The server sends the same rule in its MCP instructions, so a client that keeps those instructions gets it whenever the server is connected.

Another client uses the config under [MCP](#mcp), and the same text in that client's custom instructions.

## Keys

These work when you run `expressions` in a terminal. The kiosk ignores the keyboard. `expressions quit` asks the process to exit. With the tty2 service, systemd starts the face again. `sudo systemctl stop grok-bot-expressions` stops the service.

| Action | Keys |
|---|---|
| Quit | <kbd>q</kbd> / <kbd>Esc</kbd> / <kbd>Ctrl</kbd>+<kbd>C</kbd> |
| Preview a mood | <kbd>1</kbd> through <kbd>9</kbd>, in the order above |

<img src="assets/readme/divider.svg" width="100%" alt="">

## FAQ

> [!NOTE]
> **Where does the socket live?**<br>
> `$XDG_RUNTIME_DIR/grok-bot-expressions/sock`, mode `0600`. The kiosk sets `XDG_RUNTIME_DIR` because a system unit does not get one. `EXPRESSIONS_SOCKET` points somewhere else.

> [!WARNING]
> **The rim went red.**<br>
> That's `alert`. It rises once and holds. It does not strobe. Set another mood and it goes.

> [!TIP]
> **Does it eat CPU?**<br>
> Awake, it draws about every 16 ms. `asleep`, with nothing on the line, it waits 200 ms between frames.

<details>
<summary><b>Development</b></summary>

Rust 1.88 or newer. ratatui 0.30 brings crossterm 0.29.

```sh
cargo run --quiet --              # the face, in this terminal
cargo run --quiet -- emote idle   # needs a face already running
cargo build --release             # target/release/expressions
cargo test
```

| Path | What it is |
|---|---|
| `src/main.rs` | The terminal, the clock, the socket accept loop |
| `src/cli.rs` | Arguments and `--help` |
| `src/state.rs` | The mood, the line, the clocks |
| `src/face.rs` | The head, the eyes, the mouth |
| `src/ui.rs` | Field, face, line, alert rim |
| `src/speech.rs` | The 240 character limit, the wrap, the hairline |
| `src/theme.rs` | Foreground and muted from the Omarchy theme. Alert red is fixed |
| `src/ipc.rs` | The unix socket |
| `src/mcp.rs` | MCP on stdin and stdout |
| `src/protocol.rs` | The JSON line, and the sentence the bot hears |
| `src/keys.rs` | Keys to actions |
| `src/update.rs` | The check, the install, and the restart into the new build |
| `install.sh` | Build and install, the tty2 service, uninstall |

| Variable | Does |
|---|---|
| `EXPRESSIONS_SOCKET` | Socket path, instead of the default |
| `EXPRESSIONS_NO_UPDATE_CHECK=1` | Skips the check for a newer version on GitHub |
| `EXPRESSIONS_REPO` | Git URL the update check asks |
| `EXPRESSIONS_INSTALL_URL` | Installer the update runs |
| `EXPRESSIONS_YES=1` | Answer yes to the installer's prompts |
| `EXPRESSIONS_PREFIX` | Install prefix. The default is `~/.local` |

| Symptom | Meaning | Fix |
|---|---|---|
| `expressions: not a terminal` | stdout is not a tty | Run the face in a terminal |
| `expressions is not running` | Nothing is listening on the socket | Start `expressions`, or the kiosk service |
| `expressions is already running` | A face already has the socket | Use the commands, or quit that face first |
| The face is the fallback ice | `colors.toml` is missing, or its foreground is too dark to read on black | The face still draws |
| No update in `status` after a push | `installed-rev` is missing: the install was built from a checkout with uncommitted changes | Install once from a clean checkout or with the curl line |
| `cargo build --locked` fails after a version bump | `Cargo.lock` is stale | Build once without `--locked` so the lockfile follows, and keep both |

</details>

<div align="center">
<br>

<img src="assets/readme/divider.svg" width="60%" alt="">

<sub><code>the face is up</code></sub>

</div>
