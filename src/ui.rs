//! The black field, the face, the lines, and the alert rim.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::Color;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::face;
use crate::glyphs;
use crate::neon;
use crate::skull;
use crate::speech;
use crate::state::{App, ShownLine};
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
    /// Pink and blue glass tubes on a brick wall. `--neon`.
    Neon,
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
        Face::Neon => neon::PALETTE,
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
    let speech = shown.as_ref().map(|shown| Speech::plan(&shown.lines, area));
    let room = speech.as_ref().map_or(0.0, |speech| speech.room);
    let rows = speech.as_ref().map_or(0, |speech| speech.rows);
    let layout = face_layout(area, room, rows, display.tall);
    paint_face(buf, area, app, palette, display, &layout);
    if let Some(speech) = speech.as_ref() {
        speech.paint(buf, area, layout.speech_y, palette, display.face);
    }
    paint_version(buf, area, palette);
    // A line names its own speaker. The corner names who set the mood.
    if speech.is_none()
        && let Some(caption) = app.caption()
    {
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

fn cols(text: &str) -> u16 {
    u16::try_from(UnicodeWidthStr::width(text)).unwrap_or(u16::MAX)
}

/// Rows of large type the newest line may take, and how wide it may run.
const BIG_ROWS: usize = 3;
const BIG_MEASURE: usize = 36;
/// Terminal rows one row of large type takes.
const BIG_CELLS: u16 = (glyphs::LEADING / 2) as u16;

/// The lines under the face, set for this frame. The newest is said in large
/// type made of the face's own pixels, when it fits. The ones before it are a
/// quiet log, their ages hanging in the margin.
struct Speech<'a> {
    lines: &'a [ShownLine],
    /// The newest line in rows of large type. None sets it in the terminal's type.
    big: Option<Vec<String>>,
    /// Rows the speech takes, and the same eased while a line arrives or leaves.
    rows: u16,
    room: f32,
    /// The column everything shares a left edge in, and the margin for the ages.
    width: u16,
    gutter: u16,
}

impl<'a> Speech<'a> {
    fn plan(lines: &'a [ShownLine], area: Rect) -> Self {
        let big = big_rows(lines, area);
        let rows = speech_rows(lines, big.as_ref(), false);
        // A new line grows in from the layout before it, so nothing jumps.
        let room = match lines.split_first() {
            Some((newest, rest)) => {
                let before = speech_rows(rest, big_rows(rest, area).as_ref(), true);
                let now = speech_rows(lines, big.as_ref(), true);
                before + (now - before) * newest.room
            }
            None => 0.0,
        };
        let (newest, older) = lines
            .split_first()
            .map_or((None, &[][..]), |(n, o)| (Some(n), o));
        let voice = match (&big, newest) {
            (Some(rows), _) => rows
                .iter()
                .map(|row| u16::try_from(row.chars().count() * glyphs::ADVANCE).unwrap_or(0))
                .max()
                .unwrap_or(0)
                .saturating_sub(1),
            (None, Some(line)) => line.rows.iter().map(|row| cols(row)).max().unwrap_or(0),
            (None, None) => 0,
        };
        let meta = newest.map_or(0, |line| cols(&meta_text(line)));
        let log = older
            .iter()
            .flat_map(|line| line.rows.iter())
            .map(|row| cols(row))
            .max()
            .unwrap_or(0);
        let gutter = older
            .iter()
            .map(|line| cols(&line.age))
            .max()
            .map_or(0, |age| age + 2);
        Self {
            lines,
            big,
            rows: rows.ceil() as u16,
            room,
            width: voice.max(meta).max(log),
            gutter,
        }
    }

    /// The left edge of the column: centered, with room for the ages to hang.
    fn left(&self, area: Rect) -> u16 {
        let centered = area.x + area.width.saturating_sub(self.width) / 2;
        let right_most = (area.x + area.width).saturating_sub(self.width.saturating_add(1));
        centered.min(right_most).max(area.x + self.gutter + 1)
    }

    fn paint(&self, buf: &mut Buffer, area: Rect, top: u16, palette: Palette, face: Face) {
        let Some((newest, older)) = self.lines.split_first() else {
            return;
        };
        let floor = area.y + area.height.saturating_sub(2);
        let left = self.left(area);
        let fade = |strength: f32| theme::mix(palette.ink, palette.field, 1.0 - strength);
        let mut y = top;
        let voice = fade(newest.strength);
        if newest.strength >= 0.02 {
            match &self.big {
                Some(rows) => paint_big(
                    buf,
                    area,
                    (left, y, floor),
                    rows,
                    newest.typed,
                    voice,
                    palette,
                    face,
                ),
                None => paint_small(
                    buf,
                    area,
                    (left, y, floor),
                    &newest.rows,
                    newest.typed,
                    voice,
                    palette,
                ),
            }
        }
        y = y.saturating_add(match &self.big {
            Some(rows) => BIG_CELLS * u16::try_from(rows.len()).unwrap_or(0),
            None => line_rows(newest),
        });
        if y < floor && newest.strength >= 0.02 {
            let mut x = left;
            if let Some(from) = &newest.from {
                put_str(
                    buf,
                    area,
                    x,
                    y,
                    from,
                    fade(newest.strength * 0.6),
                    palette.field,
                );
                x = x.saturating_add(cols(from) + 2);
            }
            put_str(
                buf,
                area,
                x,
                y,
                &newest.age,
                fade(newest.strength * 0.38),
                palette.field,
            );
        }
        y = y.saturating_add(2);
        for line in older {
            if line.strength < 0.02 {
                y = y.saturating_add(line_rows(line));
                continue;
            }
            if y >= floor {
                break;
            }
            let age_x = left.saturating_sub(cols(&line.age) + 2);
            put_str(
                buf,
                area,
                age_x,
                y,
                &line.age,
                fade(line.strength * 0.3),
                palette.field,
            );
            for row in &line.rows {
                if y >= floor {
                    break;
                }
                put_str(
                    buf,
                    area,
                    left,
                    y,
                    row,
                    fade(line.strength * 0.6),
                    palette.field,
                );
                y = y.saturating_add(1);
            }
        }
    }
}

/// The speaker, if the line names one, and how long ago it was said.
fn meta_text(line: &ShownLine) -> String {
    match &line.from {
        Some(from) => format!("{from}  {}", line.age),
        None => line.age.clone(),
    }
}

/// The newest line in rows of large type, if every letter is in the font, no
/// word is wider than a row, and it fits in a few rows above the log.
fn big_rows(lines: &[ShownLine], area: Rect) -> Option<Vec<String>> {
    let (newest, older) = lines.split_first()?;
    let text = newest.rows.join(" ");
    let measure = (usize::from(area.width.saturating_sub(4)) / glyphs::ADVANCE).min(BIG_MEASURE);
    if measure < 10 || !glyphs::covers(&text) {
        return None;
    }
    if text
        .split_whitespace()
        .any(|word| word.chars().count() > measure)
    {
        return None;
    }
    let rows = speech::wrap(&text, measure);
    if rows.len() > BIG_ROWS {
        return None;
    }
    let log: u16 = older.iter().map(line_rows).sum();
    let need = BIG_CELLS * u16::try_from(rows.len()).unwrap_or(u16::MAX) + 3 + log;
    (f32::from(need) <= f32::from(area.height) * 0.45).then_some(rows)
}

/// Rows the speech takes. `eased` counts each older line by how far it has arrived.
fn speech_rows(lines: &[ShownLine], big: Option<&Vec<String>>, eased: bool) -> f32 {
    let Some((newest, older)) = lines.split_first() else {
        return 0.0;
    };
    let voice = match big {
        Some(rows) => f32::from(BIG_CELLS) * rows.len() as f32,
        None => f32::from(line_rows(newest)),
    };
    let log: f32 = older
        .iter()
        .map(|line| f32::from(line_rows(line)) * if eased { line.room } else { 1.0 })
        .sum();
    let gap = if older.is_empty() { 0.0 } else { 1.0 };
    voice + 1.0 + gap + log
}

/// How many letters of each row are typed so far, and where the cursor waits.
/// The space a wrap dropped between rows counts as a letter.
fn typed_rows(rows: &[String], typed: usize) -> (Vec<usize>, Option<(usize, usize)>) {
    let mut left = typed;
    let mut cursor = None;
    let shown = rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let count = row.chars().count();
            let shown = left.min(count);
            if cursor.is_none() && left < count {
                cursor = Some((index, shown));
            }
            left = left.saturating_sub(count + 1);
            shown
        })
        .collect();
    (shown, cursor)
}

/// Large type, in the face's own pixels. With the round face it is lit from
/// above like the head; with the skull, every other pixel row is dim, like its bone.
#[allow(clippy::too_many_arguments)]
fn paint_big(
    buf: &mut Buffer,
    area: Rect,
    (left, top, floor): (u16, u16, u16),
    rows: &[String],
    typed: usize,
    ink: Rgb,
    palette: Palette,
    face: Face,
) {
    use glyphs::{ADVANCE, HEIGHT, LEADING, WIDTH};
    let width = rows
        .iter()
        .map(|row| row.chars().count())
        .max()
        .unwrap_or(0)
        * ADVANCE;
    let height = rows.len() * LEADING;
    let mut lit = vec![false; width * height];
    let (shown, cursor) = typed_rows(rows, typed);
    for (index, row) in rows.iter().enumerate() {
        for (column, ch) in row.chars().take(shown[index]).enumerate() {
            let Some(glyph) = glyphs::glyph(ch) else {
                continue;
            };
            for (j, bits) in glyph.iter().enumerate() {
                for k in 0..WIDTH {
                    if bits >> (WIDTH - 1 - k) & 1 == 1 {
                        lit[(index * LEADING + j) * width + column * ADVANCE + k] = true;
                    }
                }
            }
        }
    }
    // While the words type out, a block waits where the next letter goes.
    if let Some((index, column)) = cursor {
        for j in 2..HEIGHT - 2 {
            for k in 0..WIDTH {
                let x = column * ADVANCE + k;
                if x < width {
                    lit[(index * LEADING + j) * width + x] = true;
                }
            }
        }
    }
    let color = |py: usize| match face {
        Face::Round | Face::Neon => theme::mix(
            ink,
            palette.mass,
            0.22 * (py % LEADING) as f32 / (HEIGHT - 1) as f32,
        ),
        Face::Skull if (usize::from(top) * 2 + py) % 2 == 1 => theme::mix(ink, palette.field, 0.5),
        Face::Skull => ink,
    };
    for cy in 0..height.div_ceil(2) {
        let y = top.saturating_add(u16::try_from(cy).unwrap_or(u16::MAX));
        if y >= floor {
            break;
        }
        for cx in 0..width {
            let x = left.saturating_add(u16::try_from(cx).unwrap_or(u16::MAX));
            if x >= area.x + area.width {
                break;
            }
            // Only the letters are drawn. Around them, the glow shows through.
            let on = |py: usize| py < height && lit[py * width + cx];
            if !on(cy * 2) && !on(cy * 2 + 1) {
                continue;
            }
            let pixel = |py: usize, upper: bool| {
                if on(py) {
                    color(py)
                } else {
                    pixel_at(buf, x, y, upper)
                }
            };
            let (upper, lower) = (pixel(cy * 2, true), pixel(cy * 2 + 1, false));
            paint_pair(buf, x, y, upper, lower);
        }
    }
}

/// The color already at one half of a cell.
fn pixel_at(buf: &Buffer, x: u16, y: u16, upper: bool) -> Rgb {
    let Some(cell) = buf.cell(Position::new(x, y)) else {
        return (0, 0, 0);
    };
    let color = match (cell.symbol(), upper) {
        ("▀", true) | ("▄", false) | ("█", _) => cell.fg,
        _ => cell.bg,
    };
    rgb_of(color)
}

/// The newest line in the terminal's own type, when large type will not fit.
fn paint_small(
    buf: &mut Buffer,
    area: Rect,
    (left, top, floor): (u16, u16, u16),
    rows: &[String],
    typed: usize,
    ink: Rgb,
    palette: Palette,
) {
    let (shown, cursor) = typed_rows(rows, typed);
    for (index, row) in rows.iter().enumerate() {
        let y = top.saturating_add(u16::try_from(index).unwrap_or(u16::MAX));
        if y >= floor {
            break;
        }
        let words: String = row.chars().take(shown[index]).collect();
        put_str(buf, area, left, y, &words, ink, palette.field);
        if cursor == Some((index, shown[index])) {
            put_str(
                buf,
                area,
                left.saturating_add(cols(&words)),
                y,
                "▌",
                ink,
                palette.field,
            );
        }
    }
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
        Face::Neon => {
            let scene =
                neon::Scene::new(&moment, layout.cx, layout.cy, layout.radius).cells(layout.tall);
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
    fn the_newest_line_is_said_in_large_type_under_the_face() {
        let mut app = App::new(false);
        app.say("beta is the word").unwrap();
        assert_eq!(voice(&frame(&app), &app), "", "the line eases in");

        // A breath, then the words type out at the pace the mouth says them,
        // with a block where the next letter goes.
        app.advance(20);
        let typing = voice(&frame(&app), &app);
        assert!(typing.starts_with("be"), "{typing}");
        assert!(
            typing.ends_with('█') && !typing.contains("beta"),
            "{typing}"
        );

        app.advance(60);
        let buf = frame(&app);
        assert_eq!(
            voice(&buf, &app),
            "beta is the word",
            "said, and the block gone"
        );
        let (left, top, width) = column(&buf, &app);
        let middle = left + width / 2;
        assert!(
            middle.abs_diff(buf.area.width / 2) <= 1,
            "centered under the face"
        );
        assert!(
            top < buf.area.height - 8,
            "above the bottom edge, at row {top}"
        );
        // Under it, in the terminal's type: how long ago, at the same left edge.
        let meta = row_text(&buf, meta_row(&buf, &app));
        assert_eq!(meta.find("1s"), Some(usize::from(left)), "{meta}");
        assert!(
            has_color(&buf, FALLBACK.ink),
            "the head is the theme foreground"
        );
    }

    #[test]
    fn older_lines_step_down_into_a_quiet_log_with_their_ages_in_the_margin() {
        let mut app = App::new(false);
        app.say("beta is the word").unwrap();
        app.advance(143);
        app.say("gamma takes over").unwrap();
        app.advance(80);
        let buf = frame(&app);
        assert_eq!(voice(&buf, &app), "gamma takes over");
        let (left, top, _) = column(&buf, &app);
        let beta = row_with(&buf, "beta is the word");
        assert!(top < beta, "the log sits under the newest line");
        assert!(meta_row(&buf, &app) < beta);
        let row = row_text(&buf, beta);
        assert_eq!(
            row.find("beta"),
            Some(usize::from(left)),
            "one left edge\n{row}"
        );
        let age = row.find("3s").expect("its age");
        assert!(
            age < usize::from(left),
            "the age hangs in the margin\n{row}"
        );
        let quiet = buf[Position::new(left, beta)].fg;
        assert_ne!(
            quiet,
            color_of(FALLBACK.ink),
            "the log is quieter than the voice"
        );

        app.advance(56_052);
        let buf = frame(&app);
        let beta = row_with(&buf, "beta is the word");
        let fading = buf[Position::new(left, beta)].fg;
        assert_ne!(fading, quiet, "at 15 minutes it fades");
        assert_ne!(fading, color_of(FALLBACK.field));
        app.advance(63);
        let buf = frame(&app);
        assert!(!text_of(&buf).contains("beta"), "{}", text_of(&buf));
        assert_eq!(voice(&buf, &app), "gamma takes over");
    }

    #[test]
    fn a_line_the_large_type_cannot_hold_is_set_in_the_terminal_type() {
        for text in [
            "the build is finished and every one of the four hundred and twelve tests \
             passed on the first try, which has not happened since the spring",
            "shipped ✓",
        ] {
            let mut app = App::new(false);
            app.say(text).unwrap();
            app.advance(400);
            let buf = frame(&app);
            let first = text.split(' ').take(2).collect::<Vec<_>>().join(" ");
            assert!(text_of(&buf).contains(&first), "{}", text_of(&buf));
        }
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
        assert_eq!(voice(&calm, &app_said()), "the build is finished");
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
        app.advance(200);
        let buf = frame(&app);
        let corner = row_text(&buf, y);
        assert!(
            !corner.contains("claude"),
            "a line names its own speaker\n{corner}"
        );
        let (left, _, _) = column(&buf, &app);
        let meta = row_text(&buf, meta_row(&buf, &app));
        assert_eq!(meta.find("codex"), Some(usize::from(left)), "{meta}");
    }

    /// The console test's app: the same line, said and settled.
    fn app_said() -> App {
        let mut app = App::new(false);
        app.say("the build is finished").unwrap();
        app.advance(200);
        app
    }

    /// Where the speech sits: its left edge, its top row, and its width.
    fn column(buf: &Buffer, app: &App) -> (u16, u16, u16) {
        let (left, top, width, _) = speech_at(buf, app);
        (left, top, width)
    }

    /// The row the speaker and age sit on, under the newest line.
    fn meta_row(buf: &Buffer, app: &App) -> u16 {
        speech_at(buf, app).3
    }

    fn speech_at(buf: &Buffer, app: &App) -> (u16, u16, u16, u16) {
        let area = buf.area;
        let measure = speech::MEASURE
            .min(usize::from(area.width.saturating_sub(8)))
            .max(1);
        let shown = app.shown(measure).expect("a line is up");
        let speech = Speech::plan(&shown.lines, area);
        let layout = face_layout(area, speech.room, speech.rows, 1.0);
        let voice = speech.big.as_ref().map_or_else(
            || line_rows(&shown.lines[0]),
            |rows| BIG_CELLS * u16::try_from(rows.len()).unwrap(),
        );
        let top = layout.speech_y;
        (speech.left(area), top, speech.width, top + voice)
    }

    /// The newest line read back off the screen, letter by letter, against the
    /// font. A cursor block reads as `█`. Empty while nothing is drawn yet.
    fn voice(buf: &Buffer, app: &App) -> String {
        let area = buf.area;
        let measure = speech::MEASURE
            .min(usize::from(area.width.saturating_sub(8)))
            .max(1);
        let shown = app.shown(measure).expect("a line is up");
        let speech = Speech::plan(&shown.lines, area);
        let rows = speech
            .big
            .clone()
            .expect("the newest line is in large type");
        let (left, top, _) = column(buf, app);
        // The letters are lit. The glow around them is far darker.
        let lit = |x: usize, py: usize| -> bool {
            let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(py / 2)) else {
                return false;
            };
            brightness(pixel_at(buf, x, y, py.is_multiple_of(2))) > 90.0
        };
        let known: Vec<char> = (' '..='~')
            .chain("àâäáéèêëîïíìôöóòùûüúÿñç…—«»".chars())
            .collect();
        let mut out = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            let mut line = String::new();
            for column in 0..row.chars().count() {
                let mut bits = [0u8; glyphs::HEIGHT];
                for (j, rowbits) in bits.iter_mut().enumerate() {
                    for k in 0..glyphs::WIDTH {
                        let x = usize::from(left) + column * glyphs::ADVANCE + k;
                        let py = usize::from(top) * 2 + index * glyphs::LEADING + j;
                        *rowbits = *rowbits << 1 | u8::from(lit(x, py));
                    }
                }
                let ch = known
                    .iter()
                    .copied()
                    .find(|ch| glyphs::glyph(*ch) == Some(bits))
                    .unwrap_or('█');
                line.push(ch);
            }
            out.push(line.trim_end().to_string());
        }
        out.retain(|line| !line.is_empty());
        out.join(" ")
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
