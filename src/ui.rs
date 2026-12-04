//! The black field, the face, the line, and the alert rim.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::Color;
use unicode_width::UnicodeWidthChar;

use crate::face::{self, CANON_H, CANON_W};
use crate::speech::{self, Reveal};
use crate::state::App;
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
    let measure = speech::MEASURE
        .min(usize::from(area.width.saturating_sub(4)))
        .max(1);
    let shown = app.shown(measure);
    let rows = shown.as_ref().map(speech_rows).unwrap_or(0);
    paint_face(buf, area, app, palette, rows);
    if let Some(shown) = shown.as_ref() {
        paint_speech(buf, area, shown, measure, palette);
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

fn speech_rows(shown: &crate::state::Shown) -> u16 {
    // Reserve the whole column during the hairline, so the face does not jump
    // when the words arrive.
    let lines = shown.lines.len().max(1);
    u16::try_from(lines).unwrap_or(u16::MAX).saturating_add(2)
}

fn paint_face(buf: &mut Buffer, area: Rect, app: &App, palette: Palette, speech_rows: u16) {
    let region_h = area.height.saturating_sub(speech_rows).max(1);
    let avail_w = i32::from(area.width);
    let avail_h = i32::from(region_h) * 2;
    let s = if avail_w < CANON_W || avail_h < CANON_H {
        1
    } else {
        (avail_w / CANON_W).min(avail_h / CANON_H).clamp(1, 8)
    };
    let face_w = CANON_W * s;
    let face_h = CANON_H * s;
    let ox = i32::from(area.x) + (i32::from(area.width) - face_w) / 2;
    // A face with nothing under it sits a little above center, where the eye rests.
    let mut oy = i32::from(area.y) * 2 + (i32::from(region_h) * 2 - face_h) / 2;
    if speech_rows == 0 {
        oy -= (i32::from(region_h) * 2 / 16).min(6);
    }
    let mood = app.mood();
    let age = app.mood_age();
    let tick = app.tick();
    let speaking = app.speaking();
    let span = Span {
        ox,
        oy,
        width: CANON_W * s,
        height: CANON_H * s,
        scale: s,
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

fn paint_speech(
    buf: &mut Buffer,
    area: Rect,
    shown: &crate::state::Shown,
    measure: usize,
    palette: Palette,
) {
    let width = u16::try_from(measure).unwrap_or(area.width).min(area.width);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let n = u16::try_from(shown.lines.len().max(1)).unwrap_or(u16::MAX);
    let top = area.y + area.height.saturating_sub(2 + n);
    let dim = theme::mix(palette.ink, palette.field, 0.55);
    match shown.reveal {
        Reveal::Hairline => {
            for col in 0..width {
                put(buf, x + col, top, '─', dim, palette.field);
            }
        }
        Reveal::Lines(count) => {
            for (index, line) in shown.lines.iter().take(count).enumerate() {
                let y = top.saturating_add(u16::try_from(index).unwrap_or(0));
                put_str(buf, area, x, y, line, palette.ink, palette.field);
            }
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
    fn the_line_waits_behind_a_hairline_then_replaces_in_place() {
        let mut app = App::new(false);
        app.say("beta is the word").unwrap();
        let opening = text_of(&frame(&app));
        assert!(opening.contains('─'), "the entrance starts as a hairline");
        assert!(!opening.contains("beta"), "{opening}");

        app.advance(10_000);
        let held = text_of(&frame(&app));
        assert!(held.contains("beta is the word"), "{held}");
        assert!(
            has_color(&frame(&app), FALLBACK.ink),
            "the head is the theme foreground"
        );

        app.say("gamma takes over").unwrap();
        let replaced = text_of(&frame(&app));
        assert!(replaced.contains("gamma takes over"), "{replaced}");
        assert!(!replaced.contains("beta"), "{replaced}");

        app.clear_line();
        app.advance(10_000);
        let cleared = text_of(&frame(&app));
        assert!(!cleared.contains("gamma"), "{cleared}");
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
