//! The mood, the lines, and how long either has been on the screen.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Instant;

use serde_json::{Value, json};

use crate::face::{Moment, Voice};
use crate::mood::Mood;
use crate::protocol::{self, After, Request};
use crate::speech;
use crate::update;

/// Lines kept in memory. The screen shows fewer of them.
const MEMORY: usize = 10;
/// Lines drawn at once, newest nearest the face.
const VISIBLE: usize = 5;
/// A line fades once it has been here this long.
const KEEP_MS: u64 = 15 * 60 * 1000;
/// How long that fade takes.
const FADE_MS: u64 = 1_000;
/// A new line eases in over this long, so it does not pop onto the face.
const ARRIVE_MS: u64 = 200;
/// The face makes room for a new line over this long.
const MAKE_ROOM_MS: u64 = 420;
/// Speaking pace, per character, and a breath before the first.
const LETTER_MS: u64 = 62;
const BREATH_MS: u64 = 240;
/// The kiosk turns the panels off after this long with no new line.
const QUIET_MS: u64 = 60 * 60 * 1000;

/// What the screen is holding.
#[derive(Debug)]
pub struct App {
    mood: Mood,
    mood_age: u64,
    /// The mood before this one, and how long it had been held.
    previous: Option<(Mood, u64)>,
    mood_from: Option<String>,
    /// Milliseconds left before the mood returns to idle. Absent holds.
    mood_hold_ms: Option<u64>,
    tick: u64,
    /// Newest first.
    messages: VecDeque<Message>,
    last_command: Option<Instant>,
    /// Milliseconds since the last accepted line, or since the face came up.
    quiet_ms: u64,
    started: Instant,
    /// Remote commit noticed at launch, plus the install record at that moment.
    seen: Option<Seen>,
    /// `installed-rev`. Status reads it again so a replaced build drops a stale note.
    rev_path: PathBuf,
    kiosk: bool,
}

#[derive(Clone, Debug)]
struct Seen {
    remote: String,
    installed_then: String,
}

#[derive(Debug)]
struct Message {
    text: String,
    from: Option<String>,
    age_ms: u64,
    /// How long the line takes to say. The mouth moves and the words type out over this.
    speak_ms: u64,
    /// Set once this line has started to leave.
    fade_ms: Option<u64>,
    arrive_ms: u64,
}

/// One line, already wrapped, plus how strongly to draw it.
pub struct ShownLine {
    pub rows: Vec<String>,
    pub age: String,
    /// 1 is the full foreground. Older lines, the entrance, and the fade sit closer to 0.
    pub strength: f32,
    /// Characters typed so far, counted across `rows`.
    pub typed: usize,
    /// Who said it, if they gave a name.
    pub from: Option<String>,
    /// How much room the line takes, from 0 while it arrives to 1, and back to 0 as it leaves.
    pub room: f32,
}

/// The lines the screen should draw, newest first.
pub struct Shown {
    pub lines: Vec<ShownLine>,
}

impl App {
    #[must_use]
    pub fn new(kiosk: bool) -> Self {
        Self {
            mood: Mood::Idle,
            mood_age: 0,
            previous: None,
            mood_from: None,
            mood_hold_ms: None,
            tick: 0,
            messages: VecDeque::new(),
            last_command: None,
            quiet_ms: 0,
            started: Instant::now(),
            seen: None,
            rev_path: crate::ipc::data_dir().join("installed-rev"),
            kiosk,
        }
    }

    #[must_use]
    pub fn mood(&self) -> Mood {
        self.mood
    }

    #[must_use]
    pub fn mood_age(&self) -> u64 {
        self.mood_age
    }

    #[must_use]
    pub fn tick(&self) -> u64 {
        self.tick
    }

    #[must_use]
    pub fn is_kiosk(&self) -> bool {
        self.kiosk
    }

    /// The small label for whoever set the newest line, or the mood when the lines are down.
    #[must_use]
    pub fn caption(&self) -> Option<&str> {
        let speaker = self
            .messages
            .iter()
            .find(|message| message.fade_ms.is_none())
            .and_then(|message| message.from.as_deref());
        speaker.or(self.mood_from.as_deref())
    }

    /// Asleep and not talking, so the loop can wait longer. Lines still on screen
    /// only age and fade, and that reads fine at a slower frame.
    #[must_use]
    pub fn resting(&self) -> bool {
        self.mood == Mood::Asleep && !self.speaking()
    }

    /// An hour has passed since the last line. The kiosk turns the panels off.
    #[must_use]
    pub fn quiet_hour(&self) -> bool {
        self.quiet_ms >= QUIET_MS
    }

    /// The mouth moves for the newest line, while it is being said.
    #[must_use]
    pub fn speaking(&self) -> bool {
        self.messages
            .front()
            .is_some_and(|message| message.fade_ms.is_none() && message.age_ms < message.speak_ms)
    }

    /// What the face needs to draw this frame.
    #[must_use]
    pub fn moment(&self) -> Moment {
        let newest = self
            .messages
            .front()
            .filter(|message| message.fade_ms.is_none());
        let voice = newest.filter(|_| self.speaking()).and_then(|message| {
            // The mouth waits out the breath, like the words do.
            let breath = BREATH_MS.min(message.speak_ms / 3);
            Voice::speaking(
                &message.text,
                message.age_ms.saturating_sub(breath),
                message.speak_ms - breath,
            )
        });
        Moment {
            mood: self.mood,
            age: self.mood_age,
            previous: self.previous,
            tick: self.tick,
            voice,
            line_ms: newest.map(|message| message.arrive_ms),
        }
    }

    /// A key on this terminal picked a mood. That clears a remote timeout.
    pub fn emote(&mut self, mood: Mood) {
        self.switch_mood(mood);
        self.mood_from = None;
        self.mood_hold_ms = None;
        self.touch();
    }

    /// Put a line up. A line from the same speaker is replaced in place.
    ///
    /// # Errors
    /// When the text is empty, contains control characters, or is past 240 characters.
    pub fn say(&mut self, text: &str) -> Result<(), String> {
        self.say_from(text, None, None, false)
    }

    /// `for_secs` is how long the mouth keeps moving. Absent means 6 seconds.
    /// The words stay for 15 minutes either way. Longer than 6 seconds is refused.
    ///
    /// # Errors
    /// When the text, the name, or the timeout is refused.
    pub fn say_from(
        &mut self,
        text: &str,
        from: Option<String>,
        for_secs: Option<u64>,
        _priority: bool,
    ) -> Result<(), String> {
        let message = prepare_message(text, from, for_secs)?;
        self.messages.push_front(message);
        self.messages.truncate(MEMORY);
        self.quiet_ms = 0;
        self.touch();
        Ok(())
    }

    pub fn clear_line(&mut self) {
        self.begin_fade(|_| true);
    }

    pub fn offer_update(&mut self, rev: String) {
        let installed_then = update::read_rev_file(&self.rev_path).unwrap_or_default();
        self.seen = Some(Seen {
            remote: rev,
            installed_then,
        });
    }

    /// Move the clocks forward by `steps` frames of 16 ms.
    ///
    /// Timeouts spend `steps` × 16 ms. The event loop also calls [`elapse`](Self::elapse)
    /// with any remainder a long frame did not turn into motion.
    pub fn advance(&mut self, steps: u64) {
        self.tick_motion(steps);
        self.elapse(steps.saturating_mul(16));
    }

    /// Animation only. Timeouts are [`elapse`](Self::elapse).
    pub fn tick_motion(&mut self, steps: u64) {
        if steps == 0 {
            return;
        }
        self.tick = self.tick.saturating_add(steps);
        self.mood_age = self.mood_age.saturating_add(steps);
    }

    /// Spend `ms` of mood and line timeouts. A line that reaches 15 minutes starts to fade.
    pub fn elapse(&mut self, ms: u64) {
        if ms == 0 {
            return;
        }
        self.quiet_ms = self.quiet_ms.saturating_add(ms);
        self.decay_mood(ms);
        self.decay_messages(ms);
    }

    /// The lines to draw at `measure` columns, newest first. None when nothing is left.
    #[must_use]
    pub fn shown(&self, measure: usize) -> Option<Shown> {
        let indexes = self.visible_indexes();
        if indexes.is_empty() {
            return None;
        }
        let lines = indexes
            .into_iter()
            .enumerate()
            .map(|(place, index)| {
                let message = &self.messages[index];
                ShownLine {
                    rows: speech::wrap(&message.text, measure),
                    age: age_label(message.age_ms),
                    strength: strength(message, place),
                    typed: typed(message),
                    from: message.from.clone(),
                    room: room(message),
                }
            })
            .collect();
        Some(Shown { lines })
    }

    /// Apply a command. `After` says whether the face should exit once it has answered.
    #[must_use]
    pub fn respond(&mut self, request: &Request) -> (Value, After) {
        match request {
            Request::Emote {
                mood,
                from,
                for_secs,
            } => match Mood::parse(mood) {
                Some(mood) => match self.set_mood(mood, from.clone(), *for_secs) {
                    Ok(()) => (self.status_value(), After::Stay),
                    Err(error) => (protocol::failure(error), After::Stay),
                },
                None => (
                    protocol::failure(format!("unknown mood `{mood}` ({})", Mood::LIST)),
                    After::Stay,
                ),
            },
            Request::Say {
                text,
                from,
                for_secs,
                priority,
            } => match self.say_from(text, from.clone(), *for_secs, *priority) {
                Ok(()) => (self.status_value(), After::Stay),
                Err(error) => (protocol::failure(error), After::Stay),
            },
            Request::Clear { from } => match from {
                Some(name) => match self.clear_from(name) {
                    Ok(()) => (self.status_value(), After::Stay),
                    Err(error) => (protocol::failure(error), After::Stay),
                },
                None => {
                    self.clear_line();
                    (self.status_value(), After::Stay)
                }
            },
            Request::Status => (self.status_value(), After::Stay),
            Request::Ping => (
                json!({ "ok": true, "version": env!("CARGO_PKG_VERSION") }),
                After::Stay,
            ),
            Request::Quit => {
                self.touch();
                (self.status_value(), After::Quit)
            }
            Request::Restart => {
                self.touch();
                (self.status_value(), After::Restart)
            }
        }
    }

    fn set_mood(
        &mut self,
        mood: Mood,
        from: Option<String>,
        for_secs: Option<u64>,
    ) -> Result<(), String> {
        let from = match from {
            Some(name) => Some(protocol::check_from(&name)?),
            None => None,
        };
        let hold_ms = hold_ms(for_secs)?;
        self.switch_mood(mood);
        self.mood_from = from;
        self.mood_hold_ms = hold_ms;
        self.touch();
        Ok(())
    }

    fn clear_from(&mut self, name: &str) -> Result<(), String> {
        let name = protocol::check_from(name)?;
        self.begin_fade(|message| message.from.as_deref() == Some(name.as_str()));
        Ok(())
    }

    fn status_value(&mut self) -> Value {
        let update = self.live_update();
        let speech = self.reported_speech().map(str::to_string);
        let from = self.current().and_then(|message| message.from.clone());
        json!({
            "ok": true,
            "mood": self.mood.name(),
            "mood_from": self.mood_from,
            "speech": speech,
            "from": from,
            "since_ms": self.since_ms(),
            "uptime_ms": self.uptime_ms(),
            "version": env!("CARGO_PKG_VERSION"),
            "update": update,
            "waiting": self.waiting_count(),
        })
    }

    /// The remote commit, unless the install record has moved on since we noticed it.
    fn live_update(&mut self) -> Option<String> {
        let seen = self.seen.clone()?;
        let keep = match update::read_rev_file(&self.rev_path) {
            Some(now) if update::same_commit(&now, &seen.remote) => false,
            Some(now) if update::same_commit(&now, &seen.installed_then) => true,
            Some(_) => false,
            None => true,
        };
        if !keep {
            self.seen = None;
            return None;
        }
        Some(seen.remote)
    }

    /// The newest line that is still staying. One that is fading is already on its way out.
    fn reported_speech(&self) -> Option<&str> {
        self.current().map(|message| message.text.as_str())
    }

    fn current(&self) -> Option<&Message> {
        self.messages
            .iter()
            .find(|message| message.fade_ms.is_none() && message.age_ms < KEEP_MS)
    }

    fn since_ms(&self) -> Option<u64> {
        self.last_command.map(|then| {
            let ms = then.elapsed().as_millis();
            u64::try_from(ms).unwrap_or(u64::MAX)
        })
    }

    fn uptime_ms(&self) -> u64 {
        let ms = self.started.elapsed().as_millis();
        u64::try_from(ms).unwrap_or(u64::MAX)
    }

    /// The same mood again keeps its clock, so a repeated `emote` does not start it over.
    fn switch_mood(&mut self, mood: Mood) {
        if mood == self.mood {
            return;
        }
        self.previous = Some((self.mood, self.mood_age));
        self.mood = mood;
        self.mood_age = 0;
    }

    fn touch(&mut self) {
        self.last_command = Some(Instant::now());
    }

    fn begin_fade(&mut self, leave: impl Fn(&Message) -> bool) {
        for message in &mut self.messages {
            if leave(message) && message.fade_ms.is_none() {
                message.fade_ms = Some(0);
            }
        }
        self.touch();
    }

    /// Newest first, at most [`VISIBLE`], including a line that is already fading.
    fn visible_indexes(&self) -> Vec<usize> {
        let mut indexes = Vec::new();
        for (index, message) in self.messages.iter().enumerate() {
            if indexes.len() == VISIBLE {
                break;
            }
            if message.age_ms < KEEP_MS || message.fade_ms.is_some() {
                indexes.push(index);
            }
        }
        indexes
    }

    fn waiting_count(&self) -> usize {
        let visible = self.visible_indexes();
        self.messages
            .iter()
            .enumerate()
            .filter(|(index, message)| {
                message.age_ms < KEEP_MS && message.fade_ms.is_none() && !visible.contains(index)
            })
            .count()
    }

    fn decay_mood(&mut self, ms: u64) {
        let Some(left) = self.mood_hold_ms else {
            return;
        };
        if left <= ms {
            self.mood_hold_ms = None;
            self.switch_mood(Mood::Idle);
            self.mood_from = None;
        } else {
            self.mood_hold_ms = Some(left - ms);
        }
    }

    fn decay_messages(&mut self, ms: u64) {
        let on_screen = self.visible_indexes();
        for (index, message) in self.messages.iter_mut().enumerate() {
            message.age_ms = message.age_ms.saturating_add(ms);
            message.arrive_ms = message.arrive_ms.saturating_add(ms);
            if let Some(fade) = message.fade_ms.as_mut() {
                *fade = fade.saturating_add(ms);
            } else if message.age_ms >= KEEP_MS && on_screen.contains(&index) {
                // Only the time past 15 minutes belongs to the fade.
                message.fade_ms = Some(message.age_ms - KEEP_MS);
            }
        }
        self.messages.retain(|message| match message.fade_ms {
            Some(fade) => fade < FADE_MS,
            None => message.age_ms < KEEP_MS,
        });
    }
}

fn prepare_message(
    text: &str,
    from: Option<String>,
    for_secs: Option<u64>,
) -> Result<Message, String> {
    speech::check(text)?;
    let from = match from {
        Some(name) => Some(protocol::check_from(&name)?),
        None => None,
    };
    let text = text.trim().to_string();
    let natural = BREATH_MS + LETTER_MS * u64::try_from(text.chars().count()).unwrap_or(u64::MAX);
    let speak_ms = natural.min(line_hold_ms(for_secs)?);
    Ok(Message {
        text,
        from,
        age_ms: 0,
        speak_ms,
        fade_ms: None,
        arrive_ms: 0,
    })
}

fn hold_ms(for_secs: Option<u64>) -> Result<Option<u64>, String> {
    for_secs
        .map(|secs| protocol::check_secs(secs).map(|secs| secs.saturating_mul(1000)))
        .transpose()
}

/// Absent means the mouth moves for [`protocol::SAY_FOR_LIMIT`] seconds.
fn line_hold_ms(for_secs: Option<u64>) -> Result<u64, String> {
    let secs = for_secs.unwrap_or(protocol::SAY_FOR_LIMIT);
    Ok(protocol::check_say_secs(secs)?.saturating_mul(1000))
}

fn age_label(ms: u64) -> String {
    let secs = ms / 1000;
    if secs == 0 {
        "now".to_string()
    } else if secs < 60 {
        format!("{secs}s")
    } else {
        format!("{}m", (secs / 60).min(15))
    }
}

/// Letters typed so far. The words keep pace with the mouth, after a breath.
fn typed(message: &Message) -> usize {
    let count = message.text.chars().count();
    if message.age_ms >= message.speak_ms {
        return count;
    }
    let spoken = message
        .speak_ms
        .saturating_sub(BREATH_MS.min(message.speak_ms / 3));
    let into = message.age_ms.saturating_sub(message.speak_ms - spoken);
    let ratio = into as f32 / spoken.max(1) as f32;
    ((count as f32 * ratio).ceil() as usize).min(count)
}

fn room(message: &Message) -> f32 {
    let t = (message.arrive_ms as f32 / MAKE_ROOM_MS as f32).clamp(0.0, 1.0);
    let arrive = t * t * (3.0 - 2.0 * t);
    let fade = match message.fade_ms {
        Some(fade) => 1.0 - (fade as f32 / FADE_MS as f32).clamp(0.0, 1.0),
        None => 1.0,
    };
    arrive * fade
}

fn strength(message: &Message, place: usize) -> f32 {
    let depth = 1.0 - (place as f32) * 0.14;
    let arrive = (message.arrive_ms as f32 / ARRIVE_MS as f32).clamp(0.0, 1.0);
    let fade = match message.fade_ms {
        Some(fade) => 1.0 - (fade as f32 / FADE_MS as f32),
        None => 1.0,
    };
    (depth * arrive * fade).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::After;

    fn say_as(app: &mut App, text: &str, from: &str) -> Value {
        app.respond(&Request::Say {
            text: text.into(),
            from: Some(from.into()),
            for_secs: None,
            priority: false,
        })
        .0
    }

    fn shown_text(app: &App) -> Vec<String> {
        app.shown(64)
            .map(|shown| {
                shown
                    .lines
                    .into_iter()
                    .map(|line| line.rows.join(" "))
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn a_line_is_reported_at_once_and_a_later_one_keeps_it() {
        let mut app = App::new(false);
        assert!(app.status_value()["speech"].is_null());
        assert!(app.status_value()["since_ms"].is_null());

        app.say("  alpha stays  ").unwrap();
        assert_eq!(app.status_value()["speech"], "alpha stays");
        assert_eq!(app.shown(64).unwrap().lines[0].age, "now");

        app.advance(20);
        app.say("beta stays too").unwrap();
        app.advance(20);
        assert_eq!(app.status_value()["speech"], "beta stays too");
        assert_eq!(
            shown_text(&app),
            vec!["beta stays too".to_string(), "alpha stays".to_string()]
        );
        assert_eq!(
            app.mood(),
            Mood::Idle,
            "saying a line leaves the mood alone"
        );
        let newer = app.shown(64).unwrap();
        assert!(
            newer.lines[0].strength > newer.lines[1].strength,
            "the older line is the quieter one"
        );

        let err = app.say(&"z".repeat(241)).unwrap_err();
        assert!(err.contains("241"), "{err}");
        assert_eq!(app.status_value()["speech"], "beta stays too");

        app.clear_line();
        assert!(app.status_value()["speech"].is_null());
        assert!(app.shown(64).is_some(), "the fade is still on screen");
        app.advance(63);
        assert!(app.shown(64).is_none());
    }

    #[test]
    fn ten_lines_are_remembered_and_five_are_shown() {
        let mut app = App::new(false);
        for n in 1..=11 {
            let value = say_as(&mut app, &format!("m{n}"), &format!("s{n}"));
            assert_eq!(value["speech"], format!("m{n}"));
        }
        assert_eq!(
            shown_text(&app),
            ["m11", "m10", "m9", "m8", "m7"]
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<_>>()
        );
        assert_eq!(app.status_value()["waiting"], 5);

        for name in ["s11", "s10", "s9", "s8", "s7"] {
            let (cleared, _) = app.respond(&Request::Clear {
                from: Some(name.into()),
            });
            assert_eq!(cleared["ok"], true);
        }
        app.advance(63);
        assert_eq!(
            shown_text(&app),
            ["m6", "m5", "m4", "m3", "m2"]
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<_>>(),
            "a remembered line takes the place of one that left"
        );
        assert!(!shown_text(&app).iter().any(|text| text == "m1"));
    }

    #[test]
    fn the_mouth_stops_after_six_seconds_and_the_line_fades_at_fifteen_minutes() {
        // One step is 16 ms. 375 steps is 6 seconds. 56250 steps is 15 minutes.
        let mut app = App::new(false);
        let (mood, _) = app.respond(&Request::Emote {
            mood: "working".into(),
            from: Some("claude".into()),
            for_secs: Some(1),
        });
        assert_eq!(mood["mood"], "working");
        let (line, _) = app.respond(&Request::Say {
            text: "still here".into(),
            from: Some("claude".into()),
            for_secs: Some(1),
            priority: false,
        });
        assert_eq!(line["speech"], "still here");
        app.advance(63);
        assert_eq!(app.status_value()["speech"], "still here");
        assert!(!app.speaking());
        assert_eq!(app.mood(), Mood::Idle);
        assert_eq!(app.caption(), Some("claude"));

        let (refused, _) = app.respond(&Request::Say {
            text: "too long".into(),
            from: None,
            for_secs: Some(7),
            priority: false,
        });
        assert!(
            refused["error"].as_str().unwrap().contains("limit is 6"),
            "{refused}"
        );
        assert_eq!(app.status_value()["speech"], "still here");

        let mut app = App::new(false);
        app.say("older").unwrap();
        app.advance(63);
        app.say("newer").unwrap();
        app.advance(56_187);
        assert_eq!(app.status_value()["speech"], "newer");
        assert_eq!(
            shown_text(&app),
            vec!["newer".to_string(), "older".to_string()]
        );
        let fading = app.shown(64).unwrap();
        assert!(
            fading.lines[1].strength < fading.lines[0].strength,
            "the line that reached 15 minutes is the one leaving"
        );
        app.advance(63);
        assert_eq!(shown_text(&app), vec!["newer".to_string()]);
        assert_eq!(app.shown(64).unwrap().lines[0].age, "15m");
    }

    #[test]
    fn status_names_the_build_and_drops_an_update_the_install_record_has_passed() {
        let dir = std::env::temp_dir().join(format!(
            "expressions-rev-{}-{}",
            std::process::id(),
            "status"
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("installed-rev");
        std::fs::write(&path, "old1111\n").unwrap();

        let mut app = App::new(false);
        app.rev_path = path.clone();
        let (said, _) = app.respond(&Request::Say {
            text: "the build is finished".into(),
            from: Some("claude".into()),
            for_secs: None,
            priority: false,
        });
        assert_eq!(said["ok"], true);
        let value = app.status_value();
        assert_eq!(value["speech"], "the build is finished");
        assert_eq!(value["from"], "claude");
        assert_eq!(value["version"], env!("CARGO_PKG_VERSION"));
        assert!(value["uptime_ms"].as_u64().is_some());
        assert!(value["update"].is_null());

        app.offer_update("new2222".to_string());
        assert_eq!(app.status_value()["update"], "new2222");
        std::fs::write(&path, "new2222\n").unwrap();
        assert!(
            app.status_value()["update"].is_null(),
            "the record now names the commit status was advertising"
        );

        std::fs::write(&path, "old1111\n").unwrap();
        app.offer_update("new2222".to_string());
        std::fs::write(&path, "other333\n").unwrap();
        assert!(
            app.status_value()["update"].is_null(),
            "a record that moved to some other commit is not the launch-time note"
        );
        let _ = std::fs::remove_dir_all(&dir);

        let (value, _) = app.respond(&Request::Ping);
        assert_eq!(value["version"], env!("CARGO_PKG_VERSION"));
        assert!(value.get("mood").is_none());
    }

    #[test]
    fn an_unknown_mood_is_refused_and_an_update_shows_up_in_status() {
        let mut app = App::new(false);
        let (value, after) = app.respond(&Request::Emote {
            mood: "happy".into(),
            from: None,
            for_secs: None,
        });
        assert_eq!(after, After::Stay);
        assert!(value["error"].as_str().unwrap().contains("unknown mood"));
        assert_eq!(app.mood(), Mood::Idle);

        let (value, _) = app.respond(&Request::Emote {
            mood: "alert".into(),
            from: None,
            for_secs: None,
        });
        assert_eq!(value["mood"], "alert");
        assert_eq!(app.mood_age(), 0);
        app.advance(30);
        assert!(app.mood_age() >= 30);

        app.offer_update("abc1234".to_string());
        let (value, after) = app.respond(&Request::Status);
        assert_eq!(after, After::Stay);
        assert_eq!(value["update"], "abc1234");
        assert!(value["since_ms"].as_u64().is_some());
        let sentence = protocol::sentence(&value).unwrap();
        assert!(sentence.contains("abc1234"), "{sentence}");

        let (value, after) = app.respond(&Request::Quit);
        assert_eq!(after, After::Quit);
        assert_eq!(value["ok"], true);
        assert_eq!(value["mood"], "alert");

        let (value, after) = app.respond(&Request::Restart);
        assert_eq!(after, After::Restart);
        assert_eq!(value["ok"], true);
    }

    #[test]
    fn the_panels_wait_an_hour_after_the_last_line() {
        // One step is 16 ms. 225000 steps is one hour.
        const HOUR: u64 = 60 * 60 * 1000 / 16;
        let mut app = App::new(true);
        assert!(!app.quiet_hour());
        app.advance(HOUR - 1);
        assert!(!app.quiet_hour());
        app.advance(1);
        assert!(app.quiet_hour(), "an hour with no line");

        app.say("back").unwrap();
        assert!(!app.quiet_hour());
        app.advance(HOUR / 2);
        app.clear_line();
        let _ = app.respond(&Request::Emote {
            mood: "asleep".into(),
            from: None,
            for_secs: None,
        });
        let _ = app.respond(&Request::Status);
        let _ = app.respond(&Request::Ping);
        let (refused, _) = app.respond(&Request::Say {
            text: "z".repeat(241),
            from: None,
            for_secs: None,
            priority: false,
        });
        assert!(refused["error"].as_str().unwrap().contains("241"));
        app.advance(HOUR / 2);
        assert!(
            app.quiet_hour(),
            "a mood, a clear, a status, and a refused line leave the hour running"
        );

        app.say("again").unwrap();
        app.advance(HOUR);
        assert!(app.quiet_hour(), "the hour starts over at the new line");
    }
}
