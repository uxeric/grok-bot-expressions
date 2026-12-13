<div align="center">

<img src="assets/readme/face.gif" width="100%" alt="The face as the terminal draws it: a round lit head with two black pill eyes. It thinks, then reads, then smiles and says: the build is finished.">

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
+ [ ok ] nine moods, one motion each, eased from one to the next
+ [ ok ] the mouth says the line as it types out
+ [ ok ] a line of at most 240 characters, kept for 15 minutes
+ [ ok ] the bot drives it through a socket, or through MCP
+ [ ok ] lives on tty2, in true color, with the desktop still on tty1
+ [ ok ] asleep, it draws more slowly
+ [ ok ] the kiosk goes dark an hour after the last line
```

`expressions` keeps a face on the screen. The eyes are the whole product. A line appears under the face when there is something to say, and it stays for 15 minutes. The head is the Omarchy foreground, lit from the upper left and shaded toward the theme's muted color. The eyes are black, with a catchlight. The field is black.

<img src="assets/readme/divider.svg" width="100%" alt="">

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/uxeric/grok-bot-expressions/HEAD/install.sh | bash
```

- It builds `expressions` from source into `~/.local/bin/expressions`, no root needed, and offers to install Rust if you don't have it.
- From a checkout, `./install.sh` builds that checkout instead of downloading.
- Take tty2 for the face with the same line and `--kiosk`. This is the way to give the face a screen of its own. It installs [cage](https://github.com/cage-kiosk/cage) and [foot](https://codeberg.org/dnkl/foot) if you don't have them, so the face gets true color instead of the bare console's 16. It also enables lingering so the face can start at boot, and disables the login prompt on tty2. <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F2</kbd> is the face. <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F1</kbd> is the desktop. An hour after the last line, that face turns the panels off. The next line turns them back on. The installer offers [wlr-randr](https://sr.ht/~emersion/wlr-randr/) for that. A face in an ordinary terminal leaves the panels alone.
- When GitHub has a newer commit, the running face installs it and starts that build in place, as the foreground of the terminal it was launched on. A face started in a shell comes back in that shell. The tty2 service is what keeps it on tty2 across a reboot. `expressions --update` does the same from a shell. If the install does not finish, `status` still names the commit, and it drops that note once `installed-rev` has moved on. Running the curl line again installs it too. It rebuilds only when there's something new; `--force` rebuilds anyway.
- `./install.sh --uninstall` removes it, puts the login prompt back on tty2, and `./install.sh --help` lists the settings.

```sh
curl -fsSL https://raw.githubusercontent.com/uxeric/grok-bot-expressions/HEAD/install.sh | bash -s -- --kiosk
```

## Use

```sh
expressions                          # the face, in this terminal
expressions --kiosk                  # the same, ignoring the keyboard
expressions --skull                  # the skull instead of the round face
expressions --neon                   # a neon sign instead of the round face
expressions --listen 100.1.2.3:7878  # also open a TCP port; set EXPRESSIONS_TOKEN
expressions emote thinking           # set the mood
expressions say the build is finished
expressions clear                    # take the line down
expressions status                   # what the face is showing
expressions status --json            # the same facts, one json object
expressions ping                     # the version, if the face is up
expressions mcp                      # speak MCP on stdin and stdout
expressions quit                     # ask the face to exit
expressions --list                   # the mood names
expressions --update                 # install the latest build and restart the face
```

`emote` and `say` take `--from <name>` and `--for <seconds>`. On `emote` the name is a small label in the corner. On `say` it sits under the line, next to how long ago it was sent. A line stays for 15 minutes. Up to 5 lines from that window are shown. The newest sits nearest the face. At 15 minutes that line fades, and the ones below it move up. The line types out at a speaking pace while the mouth says it, so a short line is said in about a second. The mouth stops after 6 seconds at most, and a long line types faster to fit. `--for 3` makes that 3, and `--for` past 6 is refused. On `emote`, `--for 30` returns the mood to idle after 30 seconds.

Each `say` is kept. The face remembers the last 10, and a line that was not on screen takes a place when one leaves. `clear` takes them down. `clear --from <name>` takes down that speaker and leaves the rest. Anything past 240 characters is refused, so the bot rewrites it.

On the kiosk, an hour with no new line turns the panels off. The next `say` turns them back on. `emote`, `clear`, `status`, and `ping` leave them dark.

`emote`, `say`, `clear`, `status`, `ping`, and `quit` talk to a face that is already running. On this machine that is the unix socket. `--listen` opens a TCP port beside it, for a bot that cannot reach the socket. Every line on that port carries `"token"`. Set `EXPRESSIONS_TOKEN` to a long random string, and bind a Tailscale address. The unix socket is mode `0600`, which is its check.

`status --json` is one object: `mood`, `speech`, `from`, `mood_from`, `version`, `update`, `uptime_ms`, `since_ms`, and `waiting`. `update` is null once `installed-rev` no longer matches the commit status first reported. `ping` answers `{"ok":true,"version":"…"}`.

With nothing to say, the face sits a little above center. The newest line is said in large type built from the same pixels as the face, so it reads from across a room, with the speaker and its age under it in the terminal's own type. A line too long for three rows of large type, or with a letter the font lacks, such as an emoji, stays in the terminal's type. The lines before it step down into a quiet list, their ages hanging to the left, all on one left edge. With the skull, the large type has the skull's scanlines.

## Moods

| Mood | What it does |
|---|---|
| `idle` | Eyes open. They blink at no fixed beat, sometimes twice, and glance around the room |
| `attentive` | The head perks up and the eyes open a little. They stay on you |
| `thinking` | The eyes look up and to one side, the head tilts, and every few seconds the look moves across |
| `working` | The eyes narrow and read: along a row, a quick sweep back, the next row |
| `pleased` | The eyes become arches, a small smile, and a hop that squashes on landing |
| `surprised` | The eyes pop round, the head jumps, and the mouth makes an o |
| `concerned` | The lids slant up in the middle, the eyes drop, the head tips, and a small frown wavers |
| `alert` | A startle shake, wide eyes, a tight mouth. Red rises in from the edges, lights the rim of the head, and holds |
| `asleep` | Closed curves for eyes. The head nods to one side, dims, and breathes, and draws more slowly |

Moods ease into each other over about a fifth of a second, and most changes are covered by a blink. Setting the mood the face already has does not start it over.

When a line arrives, the face makes room for it, glances down at it, takes a breath, and says it. The mouth follows the letters: open on vowels, round on o and u, closed on m, b, and p. The line stays. The mood stays what you set.

`alert` uses a deep red of its own. The theme's red token is left alone.

### The skull

<p align="center">
<img src="assets/readme/skull.gif" width="640" alt="A red skull drawn in scanlines, with burning eyes and a third ember in its forehead. Light drips down from them, and two dark bands cut through it. It laughs, says: the build is finished, then glares.">
</p>

`expressions --skull` draws a skull instead of the round face: bone in red scanlines, two burning eyes and a third in the forehead, light dripping from them, and two dark bands down the picture that drift and jump. A change of mood tears the picture for a moment. It keeps its own reds whatever the theme. For the kiosk, add `--skull` to the install line with `--kiosk`.

It takes the same moods, read darker:

| Mood | The skull |
|---|---|
| `idle` | The eyes smoulder |
| `attentive` | The eyes shrink to points and burn hotter, and it leans in |
| `thinking` | Eyes narrowed and off to one side, the third eye pulsing |
| `working` | The scanlines run like data going by, and the eyes scan and flicker |
| `pleased` | An evil laugh: the jaw chatters, the eyes bend into arches, then a smirk and a chuckle now and then |
| `surprised` | The signal tears, the eyes flare, the jaw drops |
| `concerned` | A glare: brows down, jaw shut, the head low and trembling |
| `alert` | Rage: white-hot eyes, shaking, a snarl, the signal breaking up |
| `asleep` | Embers down to coals, the bone dim, the jaw slack |

When it speaks, the jaw works with the letters.

### The neon sign

<p align="center">
<img src="assets/readme/neon.gif" width="640" alt="A face bent from neon tubes on a brick wall at night: a pink outline with a bulb on top, blue eyes and mouth. Lights run around the outline while it works, it flashes twice and grins, says: the build is finished, then frets with a wavy mouth.">
</p>

`expressions --neon` hangs a neon sign of the face on a brick wall at night: a pink tube for the outline, blue tubes for the eyes and mouth, and the light they throw on the bricks around them. A sign does not move, so a change of mood switches tubes off and the new ones stutter on as the gas catches. A blink is the eyes switched off for a moment, and now and then a stretch of the outline fails and comes back. It keeps its own colors whatever the theme. For the kiosk, add `--neon` to the install line with `--kiosk`.

| Mood | The sign |
|---|---|
| `idle` | Dot eyes and a smile, the outline failing now and then |
| `attentive` | Ring eyes, the whole sign a little brighter, the bulb on |
| `thinking` | Eyes up to one side, a flat mouth, bubbles lighting one after another off the top |
| `working` | Lights run around the outline like a marquee, and the eyes scan down |
| `pleased` | The sign flashes twice, then arched eyes, a grin, and a blush on each cheek |
| `surprised` | Overdriven: ring eyes, a round mouth, the sign rattling on its hooks |
| `concerned` | Worried brows, small eyes, a wavy mouth, the current buzzing |
| `alert` | Every tube red, angry brows, a zigzag mouth, the bulb flashing |
| `asleep` | The outline at a third, the eyes shut, the bulb off |

When it speaks, two lips part around the vowels. On the bare Linux console it draws the tubes alone: the outline in red, the features in white.

## MCP

`expressions mcp` is a stdio MCP server. It forwards the face's tools to the face that is already on the screen. `ping` reads the version.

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
| `emote` | Sets the mood. `from` names who did, and `for` is seconds until idle |
| `say` | Puts up one line. It stays for 15 minutes. `from` names who did, and `for` is seconds the mouth keeps moving |
| `clear` | Takes the line down. `from` limits that to one speaker |
| `status` | The mood, the line, who set them, uptime, and whether an update is still waiting |
| `ping` | The face is up, and this is its version |

The tools answer in a sentence. A refusal comes back as a tool error, including a line that is too long and a face that is not running.

## Grok Bot

The bot should drive the face on every task, for as long as the tools are connected. Put that rule where Grok reads it on every session: `~/.grok/rules/`. Those files load for every project, before any repo rules.

```sh
mkdir -p ~/.grok/rules
```

Save this as `~/.grok/rules/expressions.md`:

```text
With emote, say, clear, and status in your tool list, drive the face on every task. Without those tools, do the task.

emote as the work changes: thinking while you figure it out, working while you change something, attentive while you wait on the user, concerned when something is wrong, alert when it failed and needs a person, pleased when it landed, idle when you are up with nothing in hand, asleep only when you are idle and the user is away. alert stays up until you set another mood. Pass for, in seconds, when the mood should fall back to idle on its own.

say one sentence, at most 240 characters, for what you are doing, what finished, or what broke. A short answer can be that sentence. The chat keeps the full answer. Pass from as your name. Each say stays on the face. Up to 5 lines from the last 15 minutes are shown, the newest nearest the face. The mouth stops after 6 seconds. Pass for, a whole number from 1 to 6, to stop the mouth sooner. clear when that sentence is no longer true.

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
> `$XDG_RUNTIME_DIR/grok-bot-expressions/sock`, mode `0600`. The kiosk sets `XDG_RUNTIME_DIR` because a system unit does not get one. `EXPRESSIONS_SOCKET` points somewhere else. `EXPRESSIONS_LISTEN` and `EXPRESSIONS_TOKEN` open the TCP port. The tty2 unit does not inherit your shell, so a kiosk that should listen needs those two lines in a drop-in: `sudo systemctl edit grok-bot-expressions`.

> [!WARNING]
> **The rim went red.**<br>
> That's `alert`. It rises once and holds. It does not strobe. Set another mood and it goes.

> [!TIP]
> **Does it eat CPU?**<br>
> Awake, it draws about every 16 ms, and a frame takes about a millisecond at 1080p. The head holds still while awake, so only the eyes and the mouth repaint. `asleep`, once it is not talking, waits 200 ms between frames. Dark panels wait that long too.

> [!TIP]
> **It looks flat and white on a bare tty.**<br>
> Install cage and foot and run it in them: the install line with `--kiosk` does both, and `cage -s -- foot -F expressions` tries it once. Without them, the Linux console has 16 colors, so a face started from a console login (`TERM=linux`) drops the shading and glow on its own and draws in plain white, black, and red. There is no flag to pass.

> [!TIP]
> **The head looks like an egg.**<br>
> The face measures the terminal's cells from the window size in pixels, once a second, so a narrow or tall font still gets a round head. A terminal that gives no pixel size is taken to have cells twice as tall as they are wide.

> [!TIP]
> **The kiosk went dark.**<br>
> An hour passed with no new line. The next `say` turns the panels back on.

<details>
<summary><b>Development</b></summary>

Rust 1.88 or newer. ratatui 0.30 brings crossterm 0.29.

```sh
cargo run --quiet --              # the face, in this terminal
cargo run --quiet -- emote idle   # needs a face already running
cargo build --release             # target/release/expressions
cargo test
```

`.githooks/pre-commit` refuses a commit of shipped files unless `Cargo.toml`'s version went up. It stays quiet until that version is tagged `v<version>`. Turn it on with `git config core.hooksPath .githooks`.

| Path | What it is |
|---|---|
| `src/main.rs` | The terminal, the clock, the accept loop |
| `src/cli.rs` | Arguments and `--help` |
| `src/state.rs` | The mood, the lines, the clocks |
| `src/face.rs` | The head, the eyes, the mouth, as smooth shapes. Each mood's pose and motion |
| `src/skull.rs` | The skull: scanline bone, embers, drips, the glitch. Each mood, read darker |
| `src/neon.rs` | The neon sign: tubes, the light on the bricks, tubes switching with each mood |
| `src/ui.rs` | Field, face, typed lines, alert rim |
| `src/glyphs.rs` | The 5 by 9 pixel font for the newest line, with French accents |
| `src/speech.rs` | The 240 character limit and the wrap |
| `src/theme.rs` | Foreground and muted from the Omarchy theme. Alert red is fixed |
| `src/ipc.rs` | The unix socket, and the TCP port |
| `src/screen.rs` | The kiosk panels, off an hour after the last line |
| `src/mcp.rs` | MCP on stdin and stdout |
| `src/protocol.rs` | The JSON line, and the sentence the bot hears |
| `src/keys.rs` | Keys to actions |
| `src/update.rs` | The check, the install, and the restart into the new build |
| `install.sh` | Build and install, the tty2 service, uninstall |

| Variable | Does |
|---|---|
| `EXPRESSIONS_SOCKET` | Socket path, instead of the default |
| `EXPRESSIONS_LISTEN` | TCP address, for example a Tailscale IP and port |
| `EXPRESSIONS_TOKEN` | Required when that port is open. A long random string |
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
