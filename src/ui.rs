//! The black field, the face, the lines, and the alert rim.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::Color;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::face;
use crate::skull;
use crate::speech;
use crate::state::{App, Shown, ShownLine};
use crate::theme::{self, Palette, Rgb};

/// What the terminal can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colors {
    /// 24-bit color, as foot and other terminal emulators draw it.
    True,
    /// The bare Linux console: 16 colors, and no bright ones behind the text.
    Console,
}

impl Colors {
    /// From `TERM`. The Linux console calls itself `linux`.
    #[must_use]
    pub fn detect() -> Self {
        Self::from_term(std::env::var("TERM").ok().as_deref())
    }

    fn from_term(term: Option<&str>) -> Self {
        if term == Some("linux") {
            Self::Console
        } else {
            Self::True
        }
    }
}

/// Which face to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Round,
    /// Red scanline bone, three embers, and a glitch. `--skull`.
    Skull,
}

/// What the terminal can show, the shape of its cells, and which face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    pub colors: Colors,
    /// A half-block pixel's height over its width. 1 when a cell is twice as tall as wide.
    pub tall: f32,
    pub face: Face,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            colors: Colors::True,
            tall: 1.0,
            face: Face::Round,
        }
    }
}

impl Display {
    /// Asks the terminal now, so a font change is followed on the next frame.
    #[must_use]
    pub fn detect(face: Face) -> Self {
        let size = ratatui::crossterm::terminal::window_size().ok();
        Self {
            face,
            colors: Colors::detect(),
            tall: size.map_or(1.0, |size| {
                cell_tall(size.columns, size.rows, size.width, size.height)
            }),
        }
    }
}

/// From the window's size in cells and in pixels. A terminal that does not give
/// pixels (the Linux console gives none across) gets 1, which fits its 8x16 font.
fn cell_tall(columns: u16, rows: u16, width: u16, height: u16) -> f32 {
    if columns == 0 || rows == 0 || width == 0 || height == 0 {
        return 1.0;
    }
    let cell_w = f32::from(width) / f32::from(columns);
    let cell_h = f32::from(height) / f32::from(rows);
    (cell_h / cell_w / 2.0).clamp(0.6, 1.6)
}

pub fn render(frame: &mut Frame, app: &App, palette: Palette, display: Display) {
    let area = frame.area();
    paint(frame.buffer_mut(), area, app, palette, display);
}

pub fn paint(buf: &mut Buffer, area: Rect, app: &App, palette: Palette, display: Display) {
    let colors = display.colors;
    // The skull keeps its own reds, whatever the theme.
    let palette = match display.face {
        Face::Round => palette,
        Face::Skull => skull::PALETTE,
    };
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
    let layout = face_layout(area, room, rows, display.tall);
    paint_face(buf, area, app, palette, display, &layout);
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
    if colors == Colors::Console {
        snap(buf, area, palette);
    }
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
    /// Head center, in half-block pixels.
    cx: f32,
    cy: f32,
    /// Head radius, in columns.
    radius: f32,
    tall: f32,
    speech_y: u16,
}

/// The face and its lines are one block, a little above center. As a line
/// arrives, the block grows and the face glides up to make room.
fn face_layout(area: Rect, room: f32, rows: u16, tall: f32) -> FaceLayout {
    let width = f32::from(area.width);
    let height = f32::from(area.height) * 2.0;
    let radius = (width * 0.19).min(height * tall * 0.3).max(3.0);
    // Up and down, in half-block pixels, which may be taller than they are wide.
    let reach = radius / tall;
    // Space under the chin: the head may hop, squash, or grow a little.
    let chin = reach * 1.08;
    let gap = 4.0;
    let lines = if room > 0.0 { gap + room * 2.0 } else { 0.0 };
    let block = reach + chin + lines;
    let top = f32::from(area.y) * 2.0;
    let mut cy = top + (height - block) / 2.0 - height * 0.04 + reach;
    // Keep the lines off the caption row, and the head on the screen.
    let floor = top + (f32::from(area.height.saturating_sub(2))) * 2.0;
    let needed = cy + chin + gap + f32::from(rows) * 2.0;
    if rows > 0 && needed > floor {
        cy -= (needed - floor).min(cy - top - reach * 0.9).max(0.0);
    }
    let speech_cell = ((cy + chin) / 2.0).ceil() + gap / 2.0;
    FaceLayout {
        cx: f32::from(area.x) + width / 2.0,
        cy,
        radius,
        tall,
        speech_y: (speech_cell.max(f32::from(area.y)) as u16).max(area.y),
    }
}

fn paint_face(
    buf: &mut Buffer,
    area: Rect,
    app: &App,
    palette: Palette,
    display: Display,
    layout: &FaceLayout,
) {
    let moment = app.moment();
    let plain = display.colors == Colors::Console;
    match display.face {
        Face::Round => {
            let scene = face::Scene::new(&moment, palette, layout.cx, layout.cy, layout.radius)
                .cells(layout.tall);
            let scene = if plain { scene.plain() } else { scene };
            paint_pixels(buf, area, scene.bounds(), |x, y| scene.color(x, y));
        }
        Face::Skull => {
            let scene =
                skull::Scene::new(&moment, layout.cx, layout.cy, layout.radius).cells(layout.tall);
            let scene = if plain { scene.plain() } else { scene };
            paint_pixels(buf, area, scene.bounds(), |x, y| scene.color(x, y));
        }
    }
}

/// Two pixels a cell, over the square `bounds` and inside `area`.
fn paint_pixels(
    buf: &mut Buffer,
    area: Rect,
    (x0, y0, x1, y1): (i32, i32, i32, i32),
    color: impl Fn(i32, i32) -> Rgb,
) {
    let x0 = x0.max(i32::from(area.x));
    let x1 = x1.min(i32::from(area.x) + i32::from(area.width));
    let cell_y0 = y0.div_euclid(2).max(i32::from(area.y));
    let cell_y1 = (y1 + 1)
        .div_euclid(2)
        .min(i32::from(area.y) + i32::from(area.height));
    for cy in cell_y0..cell_y1 {
        for cx in x0..x1 {
            let top = color(cx, cy * 2);
            let bot = color(cx, cy * 2 + 1);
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

/// The console's own black, white, greys, and red. The kernel rounds 24-bit color
/// to its 16, and these are the values it rounds to themselves.
const BLACK: Rgb = (0, 0, 0);
const WHITE: Rgb = (0xFF, 0xFF, 0xFF);
const GREY: Rgb = (0xAA, 0xAA, 0xAA);
const DIM: Rgb = (0x55, 0x55, 0x55);
const RED: Rgb = (0xAA, 0, 0);

/// Redoes the frame in colors the Linux console shows as they are.
///
/// The console rounds a pale background to grey while the same color as text
/// stays white, so a half-block head comes out striped. Faint glow rounds up to
/// grey too. So every pixel becomes black, white, or red, white is only ever
/// the text color, and words step through three greys.
fn snap(buf: &mut Buffer, area: Rect, palette: Palette) {
    let ink = brightness(palette.ink).max(1.0);
    let pixel = |rgb: Rgb| {
        if reddish(rgb) {
            RED
        } else if brightness(rgb) > ink * 0.5 {
            WHITE
        } else {
            BLACK
        }
    };
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            let Some(cell) = buf.cell_mut(Position::new(x, y)) else {
                continue;
            };
            let (fg, bg) = (rgb_of(cell.fg), rgb_of(cell.bg));
            let pair = match cell.symbol() {
                "▀" => Some((fg, bg)),
                "▄" => Some((bg, fg)),
                "█" => Some((fg, fg)),
                " " => Some((bg, bg)),
                _ => None,
            };
            let (ch, fg, bg) = match pair {
                Some((top, bot)) => match (pixel(top), pixel(bot)) {
                    (top, bot) if top == bot && top == WHITE => ('█', WHITE, BLACK),
                    (top, bot) if top == bot => (' ', BLACK, top),
                    (top, BLACK) => ('▀', top, BLACK),
                    (BLACK, bot) => ('▄', bot, BLACK),
                    (WHITE, _) => ('▀', WHITE, RED),
                    _ => ('▄', WHITE, RED),
                },
                None => {
                    let level = brightness(fg) / ink;
                    let fg = if reddish(fg) {
                        RED
                    } else if level > 0.7 {
                        WHITE
                    } else if level > 0.4 {
                        GREY
                    } else if level > 0.12 {
                        DIM
                    } else {
                        BLACK
                    };
                    let bg = if reddish(bg) { RED } else { BLACK };
                    cell.set_fg(color_of(fg)).set_bg(color_of(bg));
                    continue;
                }
            };
            cell.set_char(ch).set_fg(color_of(fg)).set_bg(color_of(bg));
        }
    }
}

fn brightness(rgb: Rgb) -> f32 {
    0.3 * f32::from(rgb.0) + 0.59 * f32::from(rgb.1) + 0.11 * f32::from(rgb.2)
}

/// The alert red, or enough of it over black or the head to count.
fn reddish(rgb: Rgb) -> bool {
    let (r, g, b) = (i32::from(rgb.0), i32::from(rgb.1), i32::from(rgb.2));
    r > 64 && r - g.max(b) > 48
}

fn rgb_of(color: Color) -> Rgb {
    match color {
        Color::Rgb(r, g, b) => (r, g, b),
        _ => BLACK,
    }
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
        paint(&mut buf, area, app, FALLBACK, Display::default());
        buf
    }

    fn console_frame(app: &App) -> Buffer {
        let area = Rect::new(0, 0, 120, 40);
        let mut buf = Buffer::empty(area);
        let console = Display {
            colors: Colors::Console,
            tall: 1.0,
            face: Face::Round,
        };
        paint(&mut buf, area, app, FALLBACK, console);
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
    fn the_linux_console_gets_only_colors_it_shows_as_they_are() {
        assert_eq!(Colors::from_term(Some("linux")), Colors::Console);
        assert_eq!(Colors::from_term(Some("foot")), Colors::True);
        assert_eq!(Colors::from_term(None), Colors::True);

        let mut app = App::new(false);
        app.say("the build is finished").unwrap();
        app.advance(200);
        let calm = console_frame(&app);
        app.emote(crate::mood::Mood::Alert);
        app.advance(60);
        let alert = console_frame(&app);
        for buf in [&calm, &alert] {
            for cell in buf.content() {
                let fg = rgb_of(cell.fg);
                let bg = rgb_of(cell.bg);
                assert!([BLACK, WHITE, GREY, DIM, RED].contains(&fg), "{fg:?}");
                // A pale background is what striped the head.
                assert!([BLACK, RED].contains(&bg), "{bg:?}");
            }
        }
        let text = text_of(&calm);
        assert!(text.contains("████"), "the head is solid\n{text}");
        assert!(text.contains("the build is finished"), "{text}");
        assert_eq!(alert[Position::new(0, 0)].bg, color_of(RED));
        assert_eq!(alert[Position::new(14, 20)].bg, color_of(BLACK));
    }

    #[test]
    fn the_head_stays_round_in_cells_taller_than_two_to_one() {
        // foot with a narrow font: 10 by 25 pixel cells.
        let tall = cell_tall(192, 43, 1920, 1075);
        assert!((tall - 1.25).abs() < 0.01, "{tall}");
        assert_eq!(cell_tall(240, 67, 0, 0), 1.0, "no pixels given");

        let app = App::new(false);
        let area = Rect::new(0, 0, 120, 40);
        let span = |tall: f32| {
            let mut buf = Buffer::empty(area);
            let display = Display {
                colors: Colors::True,
                tall,
                face: Face::Round,
            };
            paint(&mut buf, area, &app, FALLBACK, display);
            // The head, shaded or not. The glow around it is far darker.
            let lit = |color: Color| brightness(rgb_of(color)) > 90.0;
            let ink = |x: u16, y: u16| {
                let cell = &buf[Position::new(x, y)];
                (cell.symbol() != " " && lit(cell.fg)) || lit(cell.bg)
            };
            let middle = (0..40).find(|&y| (0..120).filter(|&x| ink(x, y)).count() > 30);
            let middle = middle.unwrap_or(20);
            let rows = (0..40).filter(|&y| ink(60, y)).count();
            let columns = (0..120).filter(|&x| ink(x, middle + 4)).count();
            (rows, columns)
        };
        let (square_rows, square_cols) = span(1.0);
        let (tall_rows, tall_cols) = span(1.25);
        assert_eq!(square_cols, tall_cols, "the width holds");
        // The same head on taller cells takes fewer rows.
        let ratio = square_rows as f32 / tall_rows as f32;
        assert!(
            (1.1..1.4).contains(&ratio),
            "{square_rows} rows, then {tall_rows}"
        );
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
