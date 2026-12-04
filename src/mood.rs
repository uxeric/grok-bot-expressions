//! The nine moods. Each one is a pose of the same face.

/// A pose the face can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Idle,
    Attentive,
    Thinking,
    Working,
    Pleased,
    Surprised,
    Concerned,
    Alert,
    Asleep,
}

impl Mood {
    pub const ALL: [Mood; 9] = [
        Mood::Idle,
        Mood::Attentive,
        Mood::Thinking,
        Mood::Working,
        Mood::Pleased,
        Mood::Surprised,
        Mood::Concerned,
        Mood::Alert,
        Mood::Asleep,
    ];

    /// The names, in the same order as [`Mood::ALL`], for errors and `--list`.
    pub const LIST: &str =
        "idle, attentive, thinking, working, pleased, surprised, concerned, alert, asleep";

    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "idle" => Some(Self::Idle),
            "attentive" => Some(Self::Attentive),
            "thinking" => Some(Self::Thinking),
            "working" => Some(Self::Working),
            "pleased" => Some(Self::Pleased),
            "surprised" => Some(Self::Surprised),
            "concerned" => Some(Self::Concerned),
            "alert" => Some(Self::Alert),
            "asleep" => Some(Self::Asleep),
            _ => None,
        }
    }

    /// `1` is idle, `9` is asleep. Any other character is none.
    #[must_use]
    pub fn from_digit(ch: char) -> Option<Self> {
        let index = ch.to_digit(10)?;
        Self::ALL
            .get(usize::try_from(index).ok()?.checked_sub(1)?)
            .copied()
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Attentive => "attentive",
            Self::Thinking => "thinking",
            Self::Working => "working",
            Self::Pleased => "pleased",
            Self::Surprised => "surprised",
            Self::Concerned => "concerned",
            Self::Alert => "alert",
            Self::Asleep => "asleep",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mood_parses_and_digits_follow_the_list() {
        for (index, mood) in Mood::ALL.iter().enumerate() {
            assert_eq!(Mood::parse(mood.name()), Some(*mood));
            let digit = char::from_digit(u32::try_from(index + 1).unwrap(), 10).unwrap();
            assert_eq!(Mood::from_digit(digit), Some(*mood));
        }
        assert_eq!(Mood::parse("happy"), None);
        assert_eq!(Mood::parse("Idle"), None);
        assert_eq!(Mood::from_digit('0'), None);
        assert!(Mood::LIST.contains("asleep"));
    }
}
