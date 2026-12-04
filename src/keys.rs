//! Keys for a face running in an ordinary terminal. The kiosk ignores them.

use ratatui::crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};

use crate::mood::Mood;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Quit,
    Mood(Mood),
}

/// Press and repeat count. A release does not, or a key fires twice under the kitty protocol.
#[must_use]
pub fn on_event(event: Event) -> Option<Action> {
    let Event::Key(key) = event else {
        return None;
    };
    if key.kind == KeyEventKind::Release {
        return None;
    }
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return match key.code {
            KeyCode::Char('c' | 'C') => Some(Action::Quit),
            _ => None,
        };
    }
    match key.code {
        KeyCode::Esc | KeyCode::Char('q' | 'Q') => Some(Action::Quit),
        KeyCode::Char(ch) => Mood::from_digit(ch).map(Action::Mood),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::{KeyEvent, KeyEventState};

    fn press(code: KeyCode) -> Event {
        Event::Key(KeyEvent {
            code,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        })
    }

    #[test]
    fn quit_and_the_digit_moods_and_a_release_does_nothing() {
        assert_eq!(on_event(press(KeyCode::Char('q'))), Some(Action::Quit));
        assert_eq!(on_event(press(KeyCode::Esc)), Some(Action::Quit));
        assert_eq!(
            on_event(press(KeyCode::Char('4'))),
            Some(Action::Mood(Mood::Working))
        );
        let release = Event::Key(KeyEvent {
            code: KeyCode::Char('q'),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Release,
            state: KeyEventState::empty(),
        });
        assert_eq!(on_event(release), None);
    }
}
