//! The one line the face can hold: at most 240 characters, wrapped to a column.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Characters, counted as Unicode scalars, past which `say` is refused.
pub const LIMIT: usize = 240;
/// The column the line wraps to, in terminal cells.
pub const MEASURE: usize = 64;

const HAIR: u64 = 6;
const PER: u64 = 2;

/// Where a line is in its entrance or exit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Opening,
    Held,
    Closing,
}

/// What to draw for the current tick of an entrance or exit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reveal {
    /// A rule where the first line will be.
    Hairline,
    /// The first `n` wrapped lines.
    Lines(usize),
}

/// Refuse an empty line, a line with control characters, or a line past [`LIMIT`].
///
/// # Errors
/// The returned string is the sentence the bot and the shell should see.
pub fn check(text: &str) -> Result<(), String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("the line is empty".to_string());
    }
    if text.chars().any(char::is_control) {
        return Err(
            "the line is one paragraph, and it cannot contain control characters".to_string(),
        );
    }
    let count = text.chars().count();
    if count > LIMIT {
        return Err(format!("text is {count} characters; the limit is {LIMIT}"));
    }
    Ok(())
}

/// Wrap `text` to `measure` columns, breaking on whitespace and then on width.
#[must_use]
pub fn wrap(text: &str, measure: usize) -> Vec<String> {
    let measure = measure.max(1);
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    let mut width = 0usize;
    for word in text.split_whitespace() {
        let word_width = UnicodeWidthStr::width(word);
        if word_width > measure {
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                width = 0;
            }
            push_hard(&mut lines, word, measure);
            continue;
        }
        let gap = usize::from(!line.is_empty());
        if width + gap + word_width > measure {
            lines.push(std::mem::take(&mut line));
            line.push_str(word);
            width = word_width;
        } else {
            if gap == 1 {
                line.push(' ');
            }
            line.push_str(word);
            width += gap + word_width;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn push_hard(lines: &mut Vec<String>, word: &str, measure: usize) {
    let mut chunk = String::new();
    let mut width = 0usize;
    for ch in word.chars() {
        let ch_width = UnicodeWidthChar::width(ch).unwrap_or(0);
        // A mark with no width stays on the character it combines with.
        if ch_width > 0 && width + ch_width > measure && !chunk.is_empty() {
            lines.push(std::mem::take(&mut chunk));
            width = 0;
        }
        chunk.push(ch);
        width += ch_width;
    }
    if !chunk.is_empty() {
        lines.push(chunk);
    }
}

#[must_use]
pub fn reveal(phase: Phase, anim: u64, n_lines: usize) -> Reveal {
    let n = n_lines.max(1);
    match phase {
        Phase::Held => Reveal::Lines(n),
        Phase::Opening => {
            if anim < HAIR {
                Reveal::Hairline
            } else {
                let shown = 1 + usize::try_from((anim - HAIR) / PER).unwrap_or(usize::MAX);
                Reveal::Lines(shown.min(n))
            }
        }
        Phase::Closing => {
            let drop = usize::try_from(anim / PER).unwrap_or(usize::MAX);
            if drop >= n {
                Reveal::Hairline
            } else {
                Reveal::Lines(n - drop)
            }
        }
    }
}

#[must_use]
pub fn opening_finished(anim: u64, n_lines: usize) -> bool {
    matches!(
        reveal(Phase::Opening, anim, n_lines),
        Reveal::Lines(shown) if shown >= n_lines.max(1)
    )
}

#[must_use]
pub fn closing_finished(anim: u64, n_lines: usize) -> bool {
    let n = u64::try_from(n_lines.max(1)).unwrap_or(u64::MAX);
    anim >= n.saturating_mul(PER).saturating_add(HAIR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_past_the_limit_is_refused_and_a_full_one_is_kept() {
        let full = "a".repeat(LIMIT);
        assert!(check(&full).is_ok());
        let err = check(&format!("{full}b")).unwrap_err();
        assert!(err.contains("241"), "{err}");
        assert!(err.contains("240"), "{err}");
        assert!(check("  ").unwrap_err().contains("empty"));
        assert!(check("one\ntwo").unwrap_err().contains("paragraph"));
    }

    #[test]
    fn wrapping_breaks_on_words_and_then_on_a_word_wider_than_the_column() {
        assert_eq!(wrap("hello there", 64), vec!["hello there".to_string()]);
        let long = "x".repeat(70);
        let lines = wrap(&long, MEASURE);
        assert_eq!(lines.len(), 2);
        assert_eq!(UnicodeWidthStr::width(lines[0].as_str()), MEASURE);
        assert_eq!(lines[0].len() + lines[1].len(), 70);
        let sentence = "one two three four";
        assert_eq!(
            wrap(sentence, 8),
            vec![
                "one two".to_string(),
                "three".to_string(),
                "four".to_string()
            ]
        );
    }

    #[test]
    fn the_entrance_starts_as_a_hairline_and_the_exit_ends_as_one() {
        assert_eq!(reveal(Phase::Opening, 0, 4), Reveal::Hairline);
        assert_eq!(reveal(Phase::Opening, 1_000, 4), Reveal::Lines(4));
        assert!(opening_finished(1_000, 4));
        assert!(!opening_finished(0, 4));
        assert_eq!(reveal(Phase::Closing, 0, 3), Reveal::Lines(3));
        assert_eq!(reveal(Phase::Closing, 1_000, 3), Reveal::Hairline);
        assert!(closing_finished(1_000, 3));
        assert_eq!(reveal(Phase::Held, 0, 2), Reveal::Lines(2));
    }
}
