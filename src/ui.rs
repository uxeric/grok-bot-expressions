//! The black field, the face, the lines, and the alert rim.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::Color;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::face::{self, CANON_H, CANON_W};
use crate::speech;
use crate::state::{App, Shown};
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
    let rows = shown.as_ref().map(stack_rows).unwrap_or(0);
    let layout = face_layout(area, rows);
    paint_face(buf, area, app, palette, &layout);
    if let Some(shown) = shown.as_ref() {
        paint_messages(buf, area, shown, layout.speech_y, palette);
    }
    paint_rim(
        buf,
        area,
        palette,
        face::alert_rise(app.mood(), app.mood_age()),
    );
    paint_version(buf, area, palette);
    if let Some(caption) = app.caption() {
        paint_caption(buf, area, caption, palette);
    }
}

fn stack_rows(shown: &Shown) -> u16 {
    shown
        .lines
        .iter()
        .map(|line| u16::try_from(line.rows.len().max(1)).unwrap_or(u16::MAX))
        .fold(0u16, u16::saturating_add)
}

struct FaceLayout {
    ox: i32,
    oy: i32,
    scale: i32,
    speech_y: u16,
}

/// The face rests a little above center. Lines sit one row under the sprite,
/// and the face moves up only when those lines would meet the caption.
fn face_layout(area: Rect, stack_rows: u16) -> FaceLayout {
    let avail_w = i32::from(area.width);
    let avail_h = i32::from(area.height) * 2;
    let scale = if avail_w < CANON_W || avail_h < CANON_H {
        1
    } else {
        (avail_w / CANON_W).min(avail_h / CANON_H).clamp(1, 8)
    };
    let face_w = CANON_W * scale;
    let face_h = CANON_H * scale;
    let ox = i32::from(area.x) + (i32::from(area.width) - face_w) / 2;
    let mut oy = i32::from(area.y) * 2 + (i32::from(area.height) * 2 - face_h) / 2;
    if stack_rows == 0 {
        oy -= (i32::from(area.height) * 2 / 16).min(6);
    }
    let bottom_cell = |oy: i32| (oy + face_h - 1).div_euclid(2);
    let mut speech_cell = bottom_cell(oy) + 2;
    let limit = i32::from(area.y + area.height.saturating_sub(2));
    if stack_rows > 0 {
        let end = speech_cell + i32::from(stack_rows);
        if end > limit {
            let shift = end - limit;
            oy -= shift * 2;
            speech_cell -= shift;
        }
    }
    let min_oy = i32::from(area.y) * 2;
    if oy < min_oy {
        speech_cell += (min_oy - oy).div_euclid(2);
        oy = min_oy;
    }
    FaceLayout {
        ox,
        oy,
        scale,
        speech_y: u16::try_from(speech_cell.max(i32::from(area.y))).unwrap_or(area.y),
    }
}

fn paint_face(buf: &mut Buffer, area: Rect, app: &App, palette: Palette, layout: &FaceLayout) {
    let mood = app.mood();
    let age = app.mood_age();
    let tick = app.tick();
    let speaking = app.speaking();
    let span = Span {
        ox: layout.ox,
        oy: layout.oy,
        width: CANON_W * layout.scale,
        height: CANON_H * layout.scale,
        scale: layout.scale,
    };
    blit(buf, area, &span, |x, y| {
        face::pixel(x, y, mood, age, tick, speaking, palette)
    });
}

struct Span {
    ox: i32,
    oy: i32,
    width: i32,
    height: i32,
    scale: i32,
}

fn blit(buf: &mut Buffer, area: Rect, span: &Span, sample: impl Fn(i32, i32) -> Rgb) {
    let x0 = span.ox.max(i32::from(area.x));
    let x1 = (span.ox + span.width).min(i32::from(area.x) + i32::from(area.width));
    let y0 = span.oy.max(i32::from(area.y) * 2);
    let y1 = (span.oy + span.height).min((i32::from(area.y) + i32::from(area.height)) * 2);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let cell_y0 = y0.div_euclid(2);
    let cell_y1 = (y1 + 1).div_euclid(2);
    for cy in cell_y0..cell_y1 {
        let py_top = cy * 2;
        let py_bot = py_top + 1;
        for cx in x0..x1 {
            let top = pixel_at(cx, py_top, span, &sample);
            let bot = pixel_at(cx, py_bot, span, &sample);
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

fn pixel_at(tx: i32, ty: i32, span: &Span, sample: &impl Fn(i32, i32) -> Rgb) -> Option<Rgb> {
    if span.scale <= 0
        || tx < span.ox
        || ty < span.oy
        || tx >= span.ox + span.width
        || ty >= span.oy + span.height
    {
        return None;
    }
    Some(sample(
        (tx - span.ox) / span.scale,
        (ty - span.oy) / span.scale,
    ))
}

fn paint_pair(buf: &mut Buffer, x: u16, y: u16, top: Option<Rgb>, bot: Option<Rgb>) {
    let field = (0, 0, 0);
    let top = top.unwrap_or(field);
    let bot = bot.unwrap_or(field);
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
            y = y.saturating_add(u16::try_from(line.rows.len().max(1)).unwrap_or(1));
            continue;
        }
        let ink = theme::mix(palette.ink, palette.field, 1.0 - line.strength);
        // The age is fainter than its line, and it is not part of the centering.
        let age_ink = theme::mix(ink, palette.field, 0.45);
        let age_cols = u16::try_from(UnicodeWidthStr::width(line.age.as_str())).unwrap_or(0);
        for (index, row) in line.rows.iter().enumerate() {
            if y >= floor {
                break;
            }
            let row_cols = u16::try_from(UnicodeWidthStr::width(row.as_str())).unwrap_or(0);
            let mut x = area.x + area.width.saturating_sub(row_cols) / 2;
            if index == 0 {
                let tail = age_cols.saturating_add(2);
                let right = x.saturating_add(row_cols).saturating_add(tail);
                let limit = area.x + area.width.saturating_sub(1);
                if right > limit {
                    x = x.saturating_sub(right - limit);
                }
                put_str(buf, area, x, y, row, ink, palette.field);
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
                put_str(buf, area, x, y, row, ink, palette.field);
            }
            y = y.saturating_add(1);
        }
    }
}

fn paint_rim(buf: &mut Buffer, area: Rect, palette: Palette, rise: f32) {
    if rise <= 0.01 || area.width < 2 || area.height < 2 {
        return;
    }
    let color = theme::mix(palette.field, palette.alert, rise);
    let right = area.x + area.width - 1;
    let bottom = area.y + area.height - 1;
    for x in area.x..=right {
        tint(buf, x, area.y, color);
        tint(buf, x, bottom, color);
    }
    for y in area.y..=bottom {
        tint(buf, area.x, y, color);
        tint(buf, right, y, color);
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

fn tint(buf: &mut Buffer, x: u16, y: u16, color: Rgb) {
    if let Some(cell) = buf.cell_mut(Position::new(x, y)) {
        cell.set_bg(color_of(color));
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

        app.advance(20);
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
        let age_at = row.find("now").unwrap();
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
        assert!(aged.contains("1s"), "{aged}");

        app.say("gamma takes over").unwrap();
        app.advance(20);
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

        app.advance(56_172);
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
        // Inside the screen and outside the face, so the rim is the only red.
        let mid = buf[Position::new(1, 1)].bg;
        assert_eq!(mid, Color::Rgb(0, 0, 0));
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

    fn row_text(buf: &Buffer, y: u16) -> String {
        (0..buf.area.width)
            .map(|x| {
                buf[Position::new(x, y)]
                    .symbol()
                    .chars()
                    .next()
                    .unwrap_or(' ')
            })
            .collect()
    }
}
