//! The mood, the line, and how long either has been on the screen.

use std::time::Instant;

use serde_json::{Value, json};

use crate::mood::Mood;
use crate::protocol::{self, After, Request};
use crate::speech::{self, Phase, Reveal};

/// What the screen is holding.
#[derive(Debug)]
pub struct App {
    mood: Mood,
    mood_age: u64,
    tick: u64,
    line: Option<Utterance>,
    last_command: Option<Instant>,
    update: Option<String>,
    kiosk: bool,
}

#[derive(Debug)]
struct Utterance {
    text: String,
    phase: Phase,
    anim: u64,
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
            tick: 0,
            line: None,
            last_command: None,
            update: None,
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

    pub fn emote(&mut self, mood: Mood) {
        self.mood = mood;
        self.mood_age = 0;
        self.touch();
    }

    /// Put a line up. A line that is already up is replaced in place.
    ///
    /// # Errors
    /// When the text is empty, contains control characters, or is past 240 characters.
    pub fn say(&mut self, text: &str) -> Result<(), String> {
        speech::check(text)?;
        let text = text.trim().to_string();
        let phase = match &self.line {
            Some(line) if line.phase != Phase::Closing => Phase::Held,
            _ => Phase::Opening,
        };
        self.line = Some(Utterance {
            text,
            phase,
            anim: 0,
        });
        self.touch();
        Ok(())
    }

    pub fn clear_line(&mut self) {
        if let Some(line) = self.line.as_mut()
            && line.phase != Phase::Closing
        {
            line.phase = Phase::Closing;
            line.anim = 0;
        }
        self.touch();
    }

    pub fn offer_update(&mut self, rev: String) {
        self.update = Some(rev);
    }

    /// Move the clocks forward by `steps` frames of 16 ms.
    pub fn advance(&mut self, steps: u64) {
        if steps == 0 {
            return;
        }
        self.tick = self.tick.saturating_add(steps);
        self.mood_age = self.mood_age.saturating_add(steps);
        let Some(line) = self.line.as_mut() else {
            return;
        };
        line.anim = line.anim.saturating_add(steps);
        let n = speech::wrap(&line.text, speech::MEASURE).len();
        if line.phase == Phase::Opening && speech::opening_finished(line.anim, n) {
            line.phase = Phase::Held;
            line.anim = 0;
        } else if line.phase == Phase::Closing && speech::closing_finished(line.anim, n) {
            self.line = None;
        }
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
            Request::Emote { mood } => match Mood::parse(mood) {
                Some(mood) => {
                    self.emote(mood);
                    (self.status_value(), After::Stay)
                }
                None => (
                    protocol::failure(format!("unknown mood `{mood}` ({})", Mood::LIST)),
                    After::Stay,
                ),
            },
            Request::Say { text } => match self.say(text) {
                Ok(()) => (self.status_value(), After::Stay),
                Err(error) => (protocol::failure(error), After::Stay),
            },
            Request::Clear => {
                self.clear_line();
                (self.status_value(), After::Stay)
            }
            Request::Status => (self.status_value(), After::Stay),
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

    fn status_value(&self) -> Value {
        json!({
            "ok": true,
            "mood": self.mood.name(),
            "speech": self.reported_speech(),
            "since_ms": self.since_ms(),
            "update": self.update,
        })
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

    fn touch(&mut self) {
        self.last_command = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::After;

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
    fn an_unknown_mood_is_refused_and_an_update_shows_up_in_status() {
        let mut app = App::new(false);
        let (value, after) = app.respond(&Request::Emote {
            mood: "happy".into(),
        });
        assert_eq!(after, After::Stay);
        assert!(value["error"].as_str().unwrap().contains("unknown mood"));
        assert_eq!(app.mood(), Mood::Idle);

        let (value, _) = app.respond(&Request::Emote {
            mood: "alert".into(),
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
