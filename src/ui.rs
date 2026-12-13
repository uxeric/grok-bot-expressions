//! The black field, the face, the lines, and the alert rim.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::Color;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::face;
use crate::speech;
use crate::state::{App, Shown, ShownLine};
use crate::theme::{self, Palette, Rgb};

pub fn render(frame: &mut Frame, app: &App, palette: Palette) {
    let area = frame.area();
    paint(frame.buffer_mut(), area, app, palette);
}

pub fn paint(buf: &mut Buffer, area: Rect, app: &App, palette: Palette) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    fill(buf, area, palette.field);
    // Room for the age (`15m`) and the two cells between it and the words.
    let measure = speech::MEASURE
        .min(usize::from(area.width.saturating_sub(8)))
        .max(1);
    let shown = app.shown(measure);
    let room = shown.as_ref().map_or(0.0, stack_room);
    let rows = shown.as_ref().map_or(0, stack_rows);
    let layout = face_layout(area, room, rows);
    paint_face(buf, area, app, palette, &layout);
    if let Some(shown) = shown.as_ref() {
        paint_messages(buf, area, shown, layout.speech_y, palette);
    }
    paint_version(buf, area, palette);
    if let Some(caption) = app.caption() {
        paint_caption(buf, area, caption, palette);
    }
    // Last, so the red reaches under the corner labels too.
    paint_rim(
        buf,
        area,
        palette,
        face::alert_rise(app.mood(), app.mood_age()),
    );
}

fn line_rows(line: &ShownLine) -> u16 {
    u16::try_from(line.rows.len().max(1)).unwrap_or(u16::MAX)
}

fn stack_rows(shown: &Shown) -> u16 {
    shown
        .lines
        .iter()
        .map(line_rows)
        .fold(0u16, u16::saturating_add)
}

/// Rows the lines ask for, eased: a line arriving or leaving asks for part of its rows.
fn stack_room(shown: &Shown) -> f32 {
    shown
        .lines
        .iter()
        .map(|line| f32::from(line_rows(line)) * line.room)
        .sum()
}

struct FaceLayout {
    /// Head center and radius, in half-block pixels.
    cx: f32,
    cy: f32,
    radius: f32,
    speech_y: u16,
}

/// The face and its lines are one block, a little above center. As a line
/// arrives, the block grows and the face glides up to make room.
fn face_layout(area: Rect, room: f32, rows: u16) -> FaceLayout {
    let width = f32::from(area.width);
    let height = f32::from(area.height) * 2.0;
    let radius = (width * 0.19).min(height * 0.3).max(3.0);
    // Space under the chin: the head may hop, squash, or grow a little.
    let chin = radius * 1.08;
    let gap = 4.0;
    let lines = if room > 0.0 { gap + room * 2.0 } else { 0.0 };
    let block = radius + chin + lines;
    let top = f32::from(area.y) * 2.0;
    let mut cy = top + (height - block) / 2.0 - height * 0.04 + radius;
    // Keep the lines off the caption row, and the head on the screen.
    let floor = top + (f32::from(area.height.saturating_sub(2))) * 2.0;
    let needed = cy + chin + gap + f32::from(rows) * 2.0;
    if rows > 0 && needed > floor {
        cy -= (needed - floor).min(cy - top - radius * 0.9).max(0.0);
    }
    let speech_cell = ((cy + chin) / 2.0).ceil() + gap / 2.0;
    FaceLayout {
        cx: f32::from(area.x) + width / 2.0,
        cy,
        radius,
        speech_y: (speech_cell.max(f32::from(area.y)) as u16).max(area.y),
    }
}

fn paint_face(buf: &mut Buffer, area: Rect, app: &App, palette: Palette, layout: &FaceLayout) {
    let scene = face::Scene::new(&app.moment(), palette, layout.cx, layout.cy, layout.radius);
    let (x0, y0, x1, y1) = scene.bounds();
    let x0 = x0.max(i32::from(area.x));
    let x1 = x1.min(i32::from(area.x) + i32::from(area.width));
    let cell_y0 = y0.div_euclid(2).max(i32::from(area.y));
    let cell_y1 = (y1 + 1)
        .div_euclid(2)
        .min(i32::from(area.y) + i32::from(area.height));
    for cy in cell_y0..cell_y1 {
        for cx in x0..x1 {
            let top = scene.color(cx, cy * 2);
            let bot = scene.color(cx, cy * 2 + 1);
            paint_pair(
                buf,
                u16::try_from(cx).unwrap_or(0),
                u16::try_from(cy).unwrap_or(0),
                top,
                bot,
            );
        }
    }
}

fn paint_pair(buf: &mut Buffer, x: u16, y: u16, top: Rgb, bot: Rgb) {
    let field = (0, 0, 0);
    let (ch, fg, bg) = match (top == field, bot == field) {
        (true, true) => return,
        (false, false) if top == bot => ('█', top, field),
        (false, true) => ('▀', top, field),
        (true, false) => ('▄', bot, field),
        (false, false) => ('▀', top, bot),
    };
    put(buf, x, y, ch, fg, bg);
}

fn paint_messages(buf: &mut Buffer, area: Rect, shown: &Shown, mut y: u16, palette: Palette) {
    let floor = area.y + area.height.saturating_sub(2);
    for line in &shown.lines {
        if line.strength < 0.02 || y >= floor {
            y = y.saturating_add(line_rows(line));
            continue;
        }
        let ink = theme::mix(palette.ink, palette.field, 1.0 - line.strength);
        // The age is fainter than its line, and it is not part of the centering.
        let age_ink = theme::mix(ink, palette.field, 0.45);
        let age_cols = u16::try_from(UnicodeWidthStr::width(line.age.as_str())).unwrap_or(0);
        let mut left = line.typed;
        for (index, row) in line.rows.iter().enumerate() {
            if y >= floor {
                break;
            }
            // Rows are placed by their full width, so typing never shifts the words.
            let row_cols = u16::try_from(UnicodeWidthStr::width(row.as_str())).unwrap_or(0);
            let mut x = area.x + area.width.saturating_sub(row_cols) / 2;
            let count = row.chars().count();
            let typed: String = row.chars().take(left).collect();
            // The space the wrap dropped between rows counts as a letter.
            left = left.saturating_sub(count + 1);
            if index == 0 {
                let tail = age_cols.saturating_add(2);
                let right = x.saturating_add(row_cols).saturating_add(tail);
                let limit = area.x + area.width.saturating_sub(1);
                if right > limit {
                    x = x.saturating_sub(right - limit);
                }
                put_str(buf, area, x, y, &typed, ink, palette.field);
                put_str(
                    buf,
                    area,
                    x.saturating_add(row_cols).saturating_add(2),
                    y,
                    &line.age,
                    age_ink,
                    palette.field,
                );
            } else {
                put_str(buf, area, x, y, &typed, ink, palette.field);
            }
            y = y.saturating_add(1);
        }
    }
}

/// Alert: red rises in from the edges and holds. The middle of the screen stays black.
fn paint_rim(buf: &mut Buffer, area: Rect, palette: Palette, rise: f32) {
    if rise <= 0.01 || area.width < 2 || area.height < 2 {
        return;
    }
    // A cell is about twice as tall as it is wide, so the rim is twice as many columns deep.
    let depth = (f32::from(area.height) * 0.14).clamp(1.5, 6.0);
    let right = area.x + area.width - 1;
    let bottom = area.y + area.height - 1;
    for y in area.y..=bottom {
        for x in area.x..=right {
            let across = f32::from((x - area.x).min(right - x)) / 2.0;
            let down = f32::from((y - area.y).min(bottom - y));
            let edge = across.min(down);
            if edge >= depth {
                continue;
            }
            let t = 1.0 - edge / depth;
            blend(buf, x, y, palette.alert, rise * t * t * t * 0.9);
        }
    }
}

fn paint_caption(buf: &mut Buffer, area: Rect, caption: &str, palette: Palette) {
    let columns = u16::try_from(unicode_width::UnicodeWidthStr::width(caption)).unwrap_or(u16::MAX);
    let version = env!("CARGO_PKG_VERSION");
    let version_cols =
        u16::try_from(unicode_width::UnicodeWidthStr::width(version)).unwrap_or(u16::MAX);
    // The version keeps its inset. The caption takes the other corner, with a gap.
    if area.height < 3 || area.width < columns.saturating_add(version_cols).saturating_add(4) {
        return;
    }
    let faint = theme::mix(palette.ink, palette.field, 0.7);
    put_str(
        buf,
        area,
        area.x + 1,
        area.y + area.height - 2,
        caption,
        faint,
        palette.field,
    );
}

fn paint_version(buf: &mut Buffer, area: Rect, palette: Palette) {
    let text = env!("CARGO_PKG_VERSION");
    let columns = u16::try_from(unicode_width::UnicodeWidthStr::width(text)).unwrap_or(u16::MAX);
    // One cell in from the rim, so the alert edge stays a clean line.
    if area.height < 3 || area.width < columns.saturating_add(2) {
        return;
    }
    let x = area.x + area.width - columns - 1;
    let y = area.y + area.height - 2;
    let faint = theme::mix(palette.ink, palette.field, 0.7);
    put_str(buf, area, x, y, text, faint, palette.field);
}

/// Moves both colors of a cell toward `color`, so half-blocks and words tint evenly.
fn blend(buf: &mut Buffer, x: u16, y: u16, color: Rgb, amount: f32) {
    if let Some(cell) = buf.cell_mut(Position::new(x, y)) {
        let toward = |current: Color| match current {
            Color::Rgb(r, g, b) => color_of(theme::mix((r, g, b), color, amount)),
            _ => color_of(theme::mix((0, 0, 0), color, amount)),
        };
        let (fg, bg) = (toward(cell.fg), toward(cell.bg));
        cell.set_fg(fg).set_bg(bg);
    }
}

fn fill(buf: &mut Buffer, area: Rect, field: Rgb) {
    let color = color_of(field);
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            if let Some(cell) = buf.cell_mut(Position::new(x, y)) {
                cell.set_symbol(" ").set_fg(color).set_bg(color);
            }
        }
    }
}

fn put(buf: &mut Buffer, x: u16, y: u16, ch: char, fg: Rgb, bg: Rgb) {
    if let Some(cell) = buf.cell_mut(Position::new(x, y)) {
        cell.set_char(ch).set_fg(color_of(fg)).set_bg(color_of(bg));
    }
}

fn put_str(buf: &mut Buffer, area: Rect, x: u16, y: u16, text: &str, fg: Rgb, bg: Rgb) {
    if y < area.y || y >= area.y + area.height {
        return;
    }
    let end = area.x + area.width;
    let mut col = x;
    for ch in text.chars() {
        let width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if width == 0 {
            if col > x && col <= end {
                append_mark(buf, col - 1, y, ch);
            }
            continue;
        }
        let step = u16::try_from(width).unwrap_or(1);
        if col >= end || col.saturating_add(step) > end {
            break;
        }
        put(buf, col, y, ch, fg, bg);
        col = col.saturating_add(step);
    }
}

fn append_mark(buf: &mut Buffer, x: u16, y: u16, ch: char) {
    if let Some(cell) = buf.cell_mut(Position::new(x, y)) {
        let mut symbol = cell.symbol().to_string();
        symbol.push(ch);
        cell.set_symbol(&symbol);
    }
}

fn color_of(rgb: Rgb) -> Color {
    Color::Rgb(rgb.0, rgb.1, rgb.2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Request;
    use crate::state::App;
    use crate::theme::FALLBACK;

    fn frame(app: &App) -> Buffer {
        let area = Rect::new(0, 0, 120, 40);
        let mut buf = Buffer::empty(area);
        paint(&mut buf, area, app, FALLBACK);
        buf
    }

    fn text_of(buf: &Buffer) -> String {
        let mut out = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                out.push(
                    buf[Position::new(x, y)]
                        .symbol()
                        .chars()
                        .next()
                        .unwrap_or(' '),
                );
            }
            out.push('\n');
        }
        out
    }

    fn has_color(buf: &Buffer, rgb: Rgb) -> bool {
        let want = color_of(rgb);
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                if buf[Position::new(x, y)].fg == want {
                    return true;
                }
            }
        }
        false
    }

    #[test]
    fn a_line_is_centered_under_the_face_with_its_age_on_the_right() {
        let mut app = App::new(false);
        app.say("beta is the word").unwrap();
        let opening = text_of(&frame(&app));
        assert!(!opening.contains("beta"), "the line eases in\n{opening}");

        // A breath, then the words type out at the pace the mouth says them.
        app.advance(20);
        let typing = text_of(&frame(&app));
        assert!(typing.contains("be"), "{typing}");
        assert!(!typing.contains("beta is"), "{typing}");
        app.advance(60);
        let buf = frame(&app);
        let y = row_with(&buf, "beta is the word");
        assert!(
            y < buf.area.height - 3,
            "the line sits above the bottom edge, at row {y}"
        );
        let row = row_text(&buf, y);
        let start = row.find("beta is the word").unwrap();
        let width = u16::try_from("beta is the word".len()).unwrap();
        assert_eq!(
            start,
            usize::from((buf.area.width - width) / 2),
            "the words are centered\n{row}"
        );
        let age_at = row.find("1s").unwrap();
        assert!(
            age_at > start + "beta is the word".len(),
            "the age sits to the right\n{row}"
        );
        assert!(
            has_color(&buf, FALLBACK.ink),
            "the head is the theme foreground"
        );

        app.advance(63);
        let aged = row_text(&frame(&app), row_with(&frame(&app), "beta is the word"));
        assert!(aged.contains("2s"), "{aged}");

        app.say("gamma takes over").unwrap();
        app.advance(80);
        let buf = frame(&app);
        let gamma = row_with(&buf, "gamma takes over");
        let beta = row_with(&buf, "beta is the word");
        assert!(gamma < beta, "the newest line is the higher one");
        let gamma_fg = buf[Position::new(
            u16::try_from(row_text(&buf, gamma).find('g').unwrap()).unwrap(),
            gamma,
        )]
        .fg;
        let beta_fg = buf[Position::new(
            u16::try_from(row_text(&buf, beta).find('b').unwrap()).unwrap(),
            beta,
        )]
        .fg;
        assert_ne!(gamma_fg, beta_fg, "the older line is quieter");

        app.advance(56_052);
        let buf = frame(&app);
        let beta = row_with(&buf, "beta is the word");
        let fading = buf[Position::new(
            u16::try_from(row_text(&buf, beta).find('b').unwrap()).unwrap(),
            beta,
        )]
        .fg;
        assert_ne!(fading, color_of(FALLBACK.ink));
        assert_ne!(fading, color_of(FALLBACK.field));
        app.advance(63);
        let left = text_of(&frame(&app));
        assert!(!left.contains("beta"), "{left}");
        assert!(left.contains("gamma"), "{left}");
    }

    #[test]
    fn alert_raises_a_red_rim_and_leaves_the_center_black() {
        let mut app = App::new(false);
        app.emote(crate::mood::Mood::Alert);
        app.advance(30);
        let buf = frame(&app);
        let corner = buf[Position::new(0, 0)].bg;
        assert_ne!(corner, Color::Rgb(0, 0, 0));
        let inside = buf[Position::new(2, 2)].bg;
        assert_ne!(inside, corner, "the red falls off away from the edge");
        // Past the rim and beside the face, the field is still black.
        let clear = buf[Position::new(14, 20)].bg;
        assert_eq!(clear, Color::Rgb(0, 0, 0));
    }

    #[test]
    fn the_version_is_faint_and_sits_in_the_bottom_right() {
        let buf = frame(&App::new(false));
        let version = env!("CARGO_PKG_VERSION");
        let y = buf.area.height - 2;
        let row = row_text(&buf, y);
        let shown = row.trim_end();
        assert_eq!(
            row.len() - shown.len(),
            1,
            "the right edge stays clear\n{row}"
        );
        assert!(shown.ends_with(version), "{row}");
        assert!(!row_text(&buf, buf.area.height - 1).contains(version));

        let col = buf.area.width - 2;
        let fg = buf[Position::new(col, y)].fg;
        assert_ne!(
            fg,
            color_of(FALLBACK.ink),
            "the number is fainter than the face"
        );
        assert_ne!(fg, color_of(FALLBACK.field), "the number is still visible");
    }

    #[test]
    fn the_speaker_is_faint_and_sits_in_the_bottom_left() {
        let mut app = App::new(false);
        let (mood, _) = app.respond(&Request::Emote {
            mood: "working".into(),
            from: Some("claude".into()),
            for_secs: None,
        });
        assert_eq!(mood["mood_from"], "claude");
        let buf = frame(&app);
        let y = buf.area.height - 2;
        let row = row_text(&buf, y);
        assert!(
            row.trim_start().starts_with("claude"),
            "the mood's source sits on the left\n{row}"
        );
        assert!(!row_text(&buf, buf.area.height - 1).contains("claude"));
        let fg = buf[Position::new(1, y)].fg;
        assert_ne!(
            fg,
            color_of(FALLBACK.ink),
            "the name is fainter than the face"
        );
        assert_ne!(fg, color_of(FALLBACK.field), "the name is still visible");

        let (said, _) = app.respond(&Request::Say {
            text: "the build is finished".into(),
            from: Some("codex".into()),
            for_secs: None,
            priority: false,
        });
        assert_eq!(said["from"], "codex");
        let row = row_text(&frame(&app), y);
        assert!(
            row.contains("codex"),
            "the line's source replaces the mood's\n{row}"
        );
        assert!(!row.contains("claude"), "{row}");
    }

    fn row_with(buf: &Buffer, needle: &str) -> u16 {
        (0..buf.area.height)
            .find(|y| row_text(buf, *y).contains(needle))
            .unwrap_or_else(|| panic!("{needle} is not on screen\n{}", text_of(buf)))
    }

    /// One byte per cell, so a byte offset is a column. Face pixels read as `#`.
    fn row_text(buf: &Buffer, y: u16) -> String {
        (0..buf.area.width)
            .map(|x| {
                let ch = buf[Position::new(x, y)]
                    .symbol()
                    .chars()
                    .next()
                    .unwrap_or(' ');
                if ch.is_ascii() { ch } else { '#' }
            })
            .collect()
    }
}
