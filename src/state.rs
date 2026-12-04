//! The mood, the line, and how long either has been on the screen.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Instant;

use serde_json::{Value, json};

use crate::mood::Mood;
use crate::protocol::{self, After, Request};
use crate::speech::{self, Phase, Reveal};
use crate::update;

/// Lines waiting behind the one on screen.
const QUEUE: usize = 4;

/// What the screen is holding.
#[derive(Debug)]
pub struct App {
    mood: Mood,
    mood_age: u64,
    mood_from: Option<String>,
    /// Milliseconds left before the mood returns to idle. Absent holds.
    mood_hold_ms: Option<u64>,
    tick: u64,
    line: Option<Utterance>,
    queue: VecDeque<Pending>,
    last_command: Option<Instant>,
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
struct Utterance {
    text: String,
    phase: Phase,
    anim: u64,
    from: Option<String>,
    /// Milliseconds left once the line is held. The entrance does not spend them.
    hold_ms: Option<u64>,
    priority: bool,
}

#[derive(Clone, Debug)]
struct Pending {
    text: String,
    from: Option<String>,
    hold_ms: Option<u64>,
    priority: bool,
}

/// The line, already wrapped for the width it will be drawn at.
pub struct Shown {
    pub lines: Vec<String>,
    pub reveal: Reveal,
}

impl App {
    #[must_use]
    pub fn new(kiosk: bool) -> Self {
        Self {
            mood: Mood::Idle,
            mood_age: 0,
            mood_from: None,
            mood_hold_ms: None,
            tick: 0,
            line: None,
            queue: VecDeque::new(),
            last_command: None,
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

    /// The small label for whoever set the line, or the mood when the line is down.
    #[must_use]
    pub fn caption(&self) -> Option<&str> {
        let speaker = self.line.as_ref().and_then(|line| match line.phase {
            Phase::Opening | Phase::Held => line.from.as_deref(),
            Phase::Closing => None,
        });
        speaker.or(self.mood_from.as_deref())
    }

    /// Asleep, with nothing to say, so the loop can wait longer.
    #[must_use]
    pub fn resting(&self) -> bool {
        self.mood == Mood::Asleep && self.line.is_none()
    }

    /// The mouth moves while a line is on its way up, up, or on its way out.
    #[must_use]
    pub fn speaking(&self) -> bool {
        self.line.is_some()
    }

    /// A key on this terminal picked a mood. That clears a remote timeout.
    pub fn emote(&mut self, mood: Mood) {
        self.mood = mood;
        self.mood_age = 0;
        self.mood_from = None;
        self.mood_hold_ms = None;
        self.touch();
    }

    /// Put a line up. A line from the same speaker is replaced in place.
    ///
    /// # Errors
    /// When the text is empty, contains control characters, or is past 240 characters.
    pub fn say(&mut self, text: &str) -> Result<(), String> {
        self.say_from(text, None, None, false).map(|_| ())
    }

    /// `true` when the line is waiting behind the one on screen.
    ///
    /// # Errors
    /// When the text, the name, or the timeout is refused, or the queue is full.
    pub fn say_from(
        &mut self,
        text: &str,
        from: Option<String>,
        for_secs: Option<u64>,
        priority: bool,
    ) -> Result<bool, String> {
        let incoming = prepare_line(text, from, for_secs, priority)?;
        let current = self.line.as_ref().and_then(|line| line.from.clone());
        if self.showing() && same_speaker(&current, &incoming.from) {
            self.replace_showing(incoming);
            return Ok(false);
        }
        if self.showing() && !incoming.priority {
            self.enqueue(incoming)?;
            return Ok(true);
        }
        if self.showing() {
            self.forget_queued(&incoming.from);
            self.park_current();
            self.line = Some(utterance(incoming, Phase::Opening));
            self.touch();
            return Ok(false);
        }
        // Nothing is held, or the current line is already leaving.
        if self.line.is_none() || self.queue.is_empty() || incoming.priority {
            self.forget_queued(&incoming.from);
            self.line = Some(utterance(incoming, Phase::Opening));
            self.touch();
            return Ok(false);
        }
        self.enqueue(incoming)?;
        Ok(true)
    }

    pub fn clear_line(&mut self) {
        self.queue.clear();
        self.begin_close();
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
        let outcome = {
            let Some(line) = self.line.as_mut() else {
                return;
            };
            line.anim = line.anim.saturating_add(steps);
            let n = speech::wrap(&line.text, speech::MEASURE).len();
            if line.phase == Phase::Opening && speech::opening_finished(line.anim, n) {
                line.phase = Phase::Held;
                line.anim = 0;
                None
            } else if line.phase == Phase::Closing && speech::closing_finished(line.anim, n) {
                Some(())
            } else {
                None
            }
        };
        if outcome.is_some() {
            self.promote();
        }
    }

    /// Spend `ms` of mood and line timeouts. A finished line starts its exit.
    pub fn elapse(&mut self, ms: u64) {
        if ms == 0 {
            return;
        }
        self.decay_mood(ms);
        self.decay_line(ms);
    }

    /// The line as it should be drawn at `measure` columns. None once the exit has finished.
    #[must_use]
    pub fn shown(&self, measure: usize) -> Option<Shown> {
        let line = self.line.as_ref()?;
        let lines = speech::wrap(&line.text, measure);
        let reveal = speech::reveal(line.phase, line.anim, lines.len());
        Some(Shown { lines, reveal })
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
                Ok(waiting) => {
                    let mut value = self.status_value();
                    if waiting {
                        value["queued"] = json!(true);
                    }
                    (value, After::Stay)
                }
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
        self.mood = mood;
        self.mood_age = 0;
        self.mood_from = from;
        self.mood_hold_ms = hold_ms;
        self.touch();
        Ok(())
    }

    fn clear_from(&mut self, name: &str) -> Result<(), String> {
        let name = protocol::check_from(name)?;
        self.queue
            .retain(|item| item.from.as_deref() != Some(name.as_str()));
        let mine = self
            .line
            .as_ref()
            .is_some_and(|line| line.from.as_deref() == Some(name.as_str()));
        if mine {
            self.begin_close();
        } else {
            self.touch();
        }
        Ok(())
    }

    fn status_value(&mut self) -> Value {
        let update = self.live_update();
        let speech = self.reported_speech().map(str::to_string);
        let from = self.line.as_ref().and_then(|line| match line.phase {
            Phase::Opening | Phase::Held => line.from.clone(),
            Phase::Closing => None,
        });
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
            "waiting": self.queue.len(),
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

    /// The line the bot was given, while it is coming up or held. The exit no longer reports it.
    fn reported_speech(&self) -> Option<&str> {
        self.line.as_ref().and_then(|line| match line.phase {
            Phase::Opening | Phase::Held => Some(line.text.as_str()),
            Phase::Closing => None,
        })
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

    fn touch(&mut self) {
        self.last_command = Some(Instant::now());
    }

    fn showing(&self) -> bool {
        matches!(
            self.line.as_ref().map(|line| line.phase),
            Some(Phase::Opening | Phase::Held)
        )
    }

    fn replace_showing(&mut self, incoming: Pending) {
        let phase = match self.line.as_ref().map(|line| line.phase) {
            Some(Phase::Held) => Phase::Held,
            _ => Phase::Opening,
        };
        let from = incoming.from.clone();
        self.line = Some(utterance(incoming, phase));
        self.forget_queued(&from);
        self.touch();
    }

    fn enqueue(&mut self, incoming: Pending) -> Result<(), String> {
        let replacing = self
            .queue
            .iter()
            .any(|item| same_speaker(&item.from, &incoming.from));
        if !replacing && self.queue.len() >= QUEUE {
            return Err("the queue is full".to_string());
        }
        self.forget_queued(&incoming.from);
        self.queue.push_back(incoming);
        self.touch();
        Ok(())
    }

    fn forget_queued(&mut self, from: &Option<String>) {
        self.queue.retain(|item| !same_speaker(&item.from, from));
    }

    /// The line on screen waits at the front. A full queue drops the oldest ordinary line.
    fn park_current(&mut self) {
        let Some(current) = self.line.take() else {
            return;
        };
        if current.phase == Phase::Closing {
            return;
        }
        if self.queue.len() == QUEUE {
            if let Some(index) = self.queue.iter().rposition(|item| !item.priority) {
                self.queue.remove(index);
            } else {
                self.queue.pop_back();
            }
        }
        self.queue.push_front(Pending {
            text: current.text,
            from: current.from,
            hold_ms: current.hold_ms,
            priority: current.priority,
        });
    }

    fn begin_close(&mut self) {
        if let Some(line) = self.line.as_mut()
            && line.phase != Phase::Closing
        {
            line.phase = Phase::Closing;
            line.anim = 0;
            line.hold_ms = None;
        }
        self.touch();
    }

    fn promote(&mut self) {
        self.line = self
            .queue
            .pop_front()
            .map(|next| utterance(next, Phase::Opening));
    }

    fn decay_mood(&mut self, ms: u64) {
        let Some(left) = self.mood_hold_ms else {
            return;
        };
        if left <= ms {
            self.mood_hold_ms = None;
            self.mood = Mood::Idle;
            self.mood_age = 0;
            self.mood_from = None;
        } else {
            self.mood_hold_ms = Some(left - ms);
        }
    }

    fn decay_line(&mut self, ms: u64) {
        let Some(line) = self.line.as_mut() else {
            return;
        };
        if line.phase != Phase::Held {
            return;
        }
        let Some(left) = line.hold_ms else {
            return;
        };
        if left <= ms {
            line.phase = Phase::Closing;
            line.anim = 0;
            line.hold_ms = None;
        } else {
            line.hold_ms = Some(left - ms);
        }
    }
}

fn prepare_line(
    text: &str,
    from: Option<String>,
    for_secs: Option<u64>,
    priority: bool,
) -> Result<Pending, String> {
    speech::check(text)?;
    let from = match from {
        Some(name) => Some(protocol::check_from(&name)?),
        None => None,
    };
    Ok(Pending {
        text: text.trim().to_string(),
        from,
        hold_ms: hold_ms(for_secs)?,
        priority,
    })
}

fn hold_ms(for_secs: Option<u64>) -> Result<Option<u64>, String> {
    for_secs
        .map(|secs| protocol::check_secs(secs).map(|secs| secs.saturating_mul(1000)))
        .transpose()
}

fn utterance(pending: Pending, phase: Phase) -> Utterance {
    Utterance {
        text: pending.text,
        phase,
        anim: 0,
        from: pending.from,
        hold_ms: pending.hold_ms,
        priority: pending.priority,
    }
}

fn same_speaker(left: &Option<String>, right: &Option<String>) -> bool {
    left == right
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

    #[test]
    fn a_line_is_reported_at_once_replaced_in_place_and_dropped_on_clear() {
        let mut app = App::new(false);
        assert!(app.status_value()["speech"].is_null());
        assert!(app.status_value()["since_ms"].is_null());

        app.say("  alpha stays  ").unwrap();
        assert_eq!(app.status_value()["speech"], "alpha stays");
        assert!(matches!(app.shown(64).unwrap().reveal, Reveal::Hairline));

        app.advance(10_000);
        assert!(matches!(app.shown(64).unwrap().reveal, Reveal::Lines(_)));

        app.say("beta replaces it").unwrap();
        assert_eq!(app.status_value()["speech"], "beta replaces it");
        assert!(matches!(app.shown(64).unwrap().reveal, Reveal::Lines(_)));
        assert_eq!(
            app.mood(),
            Mood::Idle,
            "saying a line leaves the mood alone"
        );

        let err = app.say(&"z".repeat(241)).unwrap_err();
        assert!(err.contains("241"), "{err}");
        assert_eq!(app.status_value()["speech"], "beta replaces it");

        app.clear_line();
        assert!(app.status_value()["speech"].is_null());
        assert!(app.shown(64).is_some(), "the exit is still on screen");
        app.advance(10_000);
        assert!(app.shown(64).is_none());
    }

    #[test]
    fn another_speaker_waits_and_a_priority_line_shows_now() {
        let mut app = App::new(false);
        say_as(&mut app, "claude is on", "claude");
        let queued = say_as(&mut app, "codex is next", "codex");
        assert_eq!(queued["speech"], "claude is on");
        assert_eq!(queued["queued"], true);
        assert_eq!(queued["waiting"], 1);

        let now = app
            .respond(&Request::Say {
                text: "ada needs the screen".into(),
                from: Some("ada".into()),
                for_secs: None,
                priority: true,
            })
            .0;
        assert_eq!(now["speech"], "ada needs the screen");
        assert_eq!(now["from"], "ada");
        assert!(now.get("queued").is_none());

        let (cleared, _) = app.respond(&Request::Clear {
            from: Some("ada".into()),
        });
        assert!(cleared["speech"].is_null());
        app.advance(10_000);
        assert_eq!(
            app.status_value()["speech"],
            "claude is on",
            "the line a priority say displaced comes back"
        );
        app.clear_line();
        app.advance(10_000);
        assert!(
            app.status_value()["speech"].is_null(),
            "a clear with no name takes the queue down too"
        );
    }

    #[test]
    fn a_full_queue_is_refused_and_timeouts_return_the_face_to_idle() {
        let mut app = App::new(false);
        say_as(&mut app, "one", "a");
        for (text, name) in [("two", "b"), ("three", "c"), ("four", "d"), ("five", "e")] {
            let value = say_as(&mut app, text, name);
            assert_eq!(value["queued"], true, "{name}");
        }
        let refused = say_as(&mut app, "six", "f");
        assert!(
            refused["error"].as_str().unwrap().contains("queue is full"),
            "{refused}"
        );
        assert_eq!(app.status_value()["speech"], "one");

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
        app.advance(6);
        assert_eq!(app.status_value()["speech"], "still here");
        assert_eq!(app.mood(), Mood::Working);
        app.advance(63);
        assert!(app.status_value()["speech"].is_null());
        assert_eq!(app.mood(), Mood::Idle);
        assert!(app.caption().is_none());
        app.advance(10_000);
        assert!(app.shown(64).is_none());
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
}
