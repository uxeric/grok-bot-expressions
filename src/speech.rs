//! What a line may say: at most 240 characters, wrapped to a column.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Characters, counted as Unicode scalars, past which `say` is refused.
pub const LIMIT: usize = 240;
/// The column a line wraps to, in terminal cells.
pub const MEASURE: usize = 64;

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
}
