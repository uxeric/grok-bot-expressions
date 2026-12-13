//! The Grok bot: a round head and two black pill eyes. Moods are poses of it.
//!
//! The face is drawn as signed distances, so it has smooth edges at any size.
//! Units are head radii: the head is the unit circle, `y` points down.
//! A frame computes one [`Pose`], then [`Scene::color`] is asked for each half-block pixel.

use std::f32::consts::PI;

use crate::mood::Mood;
use crate::theme::{self, Palette, Rgb};

/// Frames of 16 ms that a mood change takes to settle.
const BLEND: f32 = 14.0;

/// Everything about this moment that moves the face.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub mood: Mood,
    /// Frames spent in this mood.
    pub age: u64,
    /// The mood before this one, and the frames it had been held when it left.
    pub previous: Option<(Mood, u64)>,
    /// Frames since the face came up. Blinks and glances run on this clock.
    pub tick: u64,
    /// The mouth, while a line is being spoken.
    pub voice: Option<Voice>,
    /// Milliseconds since the newest line arrived.
    pub line_ms: Option<u64>,
}

impl Moment {
    /// A mood held for `age` frames, with nothing said.
    #[must_use]
    pub fn still(mood: Mood, age: u64) -> Self {
        Self {
            mood,
            age,
            previous: None,
            tick: age,
            voice: None,
            line_ms: None,
        }
    }
}

/// The mouth shape for the letter being spoken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Voice {
    /// 0 is lips together, 1 is an open vowel.
    pub open: f32,
    /// 0 is rounded, 1 is wide.
    pub wide: f32,
    /// Fades the mouth in at the first letter and out after the last.
    pub presence: f32,
}

impl Voice {
    /// The mouth `elapsed_ms` into a line that takes `speak_ms` to say.
    #[must_use]
    pub fn speaking(text: &str, elapsed_ms: u64, speak_ms: u64) -> Option<Self> {
        if speak_ms == 0 || elapsed_ms >= speak_ms {
            return None;
        }
        let letters: Vec<char> = text.chars().collect();
        if letters.is_empty() {
            return None;
        }
        let progress = elapsed_ms as f32 / speak_ms as f32;
        let at = progress * letters.len() as f32;
        let index = (at as usize).min(letters.len() - 1);
        let next = (index + 1).min(letters.len() - 1);
        let blend = smooth(at.fract());
        let (open_a, wide_a) = shape_of(letters[index]);
        let (open_b, wide_b) = shape_of(letters[next]);
        let start = smooth((elapsed_ms as f32 / 90.0).min(1.0));
        let end = smooth(((speak_ms - elapsed_ms) as f32 / 160.0).min(1.0));
        Some(Self {
            open: lerp(open_a, open_b, blend),
            wide: lerp(wide_a, wide_b, blend),
            presence: start * end,
        })
    }
}

/// How open and how wide a letter leaves the mouth. Lips close on m, b, and p.
fn shape_of(letter: char) -> (f32, f32) {
    let lower = letter.to_lowercase().next().unwrap_or(letter);
    match lower {
        'a' | 'à' | 'â' | 'á' | 'ä' => (1.0, 0.7),
        'o' | 'ô' | 'ó' | 'ö' | 'œ' => (0.85, 0.05),
        'u' | 'ù' | 'û' | 'ú' | 'ü' | 'w' => (0.55, 0.0),
        'e' | 'é' | 'è' | 'ê' | 'ë' => (0.6, 1.0),
        'i' | 'î' | 'ï' | 'í' | 'y' => (0.45, 1.0),
        'm' | 'b' | 'p' => (0.0, 0.55),
        'f' | 'v' => (0.15, 0.7),
        c if c.is_alphanumeric() => (0.32, 0.6),
        _ => (0.08, 0.5),
    }
}

/// A pose of the face. Every field blends, so one mood can ease into the next.
#[derive(Clone, Copy, Debug)]
struct Pose {
    head_x: f32,
    head_y: f32,
    /// Radians, clockwise.
    tilt: f32,
    /// Positive is tall and narrow, negative is squashed.
    squash: f32,
    /// Uniform growth of the head and everything on it.
    grow: f32,

    gaze_x: f32,
    gaze_y: f32,
    eye_y: f32,
    spread: f32,
    eye_w: f32,
    eye_h: f32,
    /// Eye size on top of width and height, for pops.
    eye_scale: f32,
    /// 0 is open, 1 is shut, from the top.
    lid_top: f32,
    /// From the bottom.
    lid_bottom: f32,
    /// Extra bottom lid on the left eye only.
    squint: f32,
    /// Positive raises the inner corners: worry.
    slant: f32,
    /// Shape weights: an open pill, a pleased arch, a sleeping curve.
    pill: f32,
    happy: f32,
    sleep: f32,
    /// The highlight in each eye.
    shine: f32,

    /// Mouth weights. Their sum is how present the mouth is.
    smile: f32,
    frown: f32,
    /// A tight straight line, for alarm.
    flat: f32,
    round: f32,
    /// Size of the round mouth.
    round_size: f32,
    wobble: f32,

    /// 1 lets the eyes blink on their own.
    blinks: f32,
    /// 1 lets the eyes wander when nothing holds them.
    wander: f32,
    /// 1 is full brightness.
    dim: f32,
}

const BASE: Pose = Pose {
    head_x: 0.0,
    head_y: 0.0,
    tilt: 0.0,
    squash: 0.0,
    grow: 0.0,
    gaze_x: 0.0,
    gaze_y: 0.0,
    eye_y: -0.12,
    spread: 0.25,
    eye_w: 0.135,
    eye_h: 0.32,
    eye_scale: 1.0,
    lid_top: 0.0,
    lid_bottom: 0.0,
    squint: 0.0,
    slant: 0.0,
    pill: 1.0,
    happy: 0.0,
    sleep: 0.0,
    shine: 1.0,
    smile: 0.0,
    frown: 0.0,
    flat: 0.0,
    round: 0.0,
    round_size: 1.0,
    wobble: 0.0,
    blinks: 1.0,
    wander: 1.0,
    dim: 1.0,
};

impl Pose {
    fn mix(a: &Self, b: &Self, t: f32) -> Self {
        let m = |x: f32, y: f32| lerp(x, y, t);
        Self {
            head_x: m(a.head_x, b.head_x),
            head_y: m(a.head_y, b.head_y),
            tilt: m(a.tilt, b.tilt),
            squash: m(a.squash, b.squash),
            grow: m(a.grow, b.grow),
            gaze_x: m(a.gaze_x, b.gaze_x),
            gaze_y: m(a.gaze_y, b.gaze_y),
            eye_y: m(a.eye_y, b.eye_y),
            spread: m(a.spread, b.spread),
            eye_w: m(a.eye_w, b.eye_w),
            eye_h: m(a.eye_h, b.eye_h),
            eye_scale: m(a.eye_scale, b.eye_scale),
            lid_top: m(a.lid_top, b.lid_top),
            lid_bottom: m(a.lid_bottom, b.lid_bottom),
            squint: m(a.squint, b.squint),
            slant: m(a.slant, b.slant),
            pill: m(a.pill, b.pill),
            happy: m(a.happy, b.happy),
            sleep: m(a.sleep, b.sleep),
            shine: m(a.shine, b.shine),
            smile: m(a.smile, b.smile),
            frown: m(a.frown, b.frown),
            flat: m(a.flat, b.flat),
            round: m(a.round, b.round),
            round_size: m(a.round_size, b.round_size),
            wobble: m(a.wobble, b.wobble),
            blinks: m(a.blinks, b.blinks),
            wander: m(a.wander, b.wander),
            dim: m(a.dim, b.dim),
        }
    }
}

/// The pose a mood holds `age` frames in. `tick` is the face's own clock.
fn pose_of(mood: Mood, age: u64, tick: u64) -> Pose {
    let a = age as f32;
    let t = tick as f32;
    // Awake, the head holds still and the eyes carry the life. A head that drifts
    // every frame would make the terminal repaint all of it, all day.
    let mut pose = BASE;
    match mood {
        Mood::Idle => {}
        Mood::Attentive => {
            let perk = spring(a, 9.0, 0.5);
            pose.head_y = -0.03 * perk;
            pose.grow = 0.025 * perk;
            pose.eye_w = 0.145;
            pose.eye_h = 0.345;
            pose.eye_y = -0.135;
            pose.wander = 0.3;
        }
        Mood::Thinking => {
            // Up and to one side. Every few seconds the look moves across.
            let slot = tick / 360;
            let side_now = side(slot);
            let side_before = side(slot.wrapping_sub(1));
            let turn = smooth(((tick % 360) as f32 / 40.0).min(1.0));
            let side = lerp(side_before, side_now, turn);
            pose.gaze_x = side * (0.07 + 0.012 * (t / 70.0).sin());
            pose.gaze_y = -0.1;
            pose.tilt = side * 0.07 * smooth((a / 30.0).min(1.0));
            pose.lid_bottom = 0.18;
            pose.squint = 0.16;
            pose.eye_h = 0.3;
            pose.wander = 0.0;
        }
        Mood::Working => {
            // Reading: along a row in fixations, a fast sweep back, then the next row.
            const ROW: f32 = 84.0;
            let u = (a % ROW) / ROW;
            let row = ((a / ROW) as u64 % 4) as f32;
            let x = if u < 0.8 {
                let step = u / 0.8 * 4.0;
                let fixation = step.floor() + smooth((step.fract() / 0.25).min(1.0));
                -0.075 + 0.15 * (fixation / 4.0).min(1.0)
            } else {
                lerp(0.075, -0.075, smooth((u - 0.8) / 0.2))
            };
            pose.gaze_x = x;
            pose.gaze_y = 0.01 + row * 0.012;
            pose.head_y = 0.018;
            pose.eye_w = 0.165;
            pose.eye_h = 0.3;
            pose.lid_top = 0.36;
            pose.lid_bottom = 0.26;
            pose.wander = 0.0;
        }
        Mood::Pleased => {
            let bounce = (-a / 11.0).exp() * (a * 0.55).cos();
            pose.squash = -0.07 * bounce;
            pose.head_y = -0.05 * hop(a, 20.0);
            pose.tilt = 0.03 * (t / 48.0).sin();
            pose.pill = 0.0;
            pose.happy = 1.0;
            pose.shine = 0.0;
            pose.smile = 1.0;
            pose.blinks = 0.0;
            pose.wander = 0.0;
        }
        Mood::Surprised => {
            let pop = 1.0 + 0.32 * (-a / 7.0).exp() * (a * 0.6).cos();
            pose.head_y = -0.06 * hop(a, 18.0);
            pose.grow = 0.02;
            pose.eye_w = 0.175;
            pose.eye_h = 0.25;
            pose.eye_y = -0.15;
            pose.spread = 0.27;
            pose.eye_scale = pop;
            pose.round = 1.0;
            pose.round_size = pop;
            pose.blinks = if a > 90.0 { 1.0 } else { 0.0 };
            pose.wander = 0.0;
        }
        Mood::Concerned => {
            let settle = smooth((a / 40.0).min(1.0));
            pose.gaze_y = 0.045 * settle;
            pose.gaze_x = 0.02 * (t / 160.0).sin();
            pose.tilt = -0.06 * settle;
            pose.head_y = 0.015 * settle;
            pose.eye_h = 0.3;
            pose.lid_top = 0.2;
            pose.slant = 0.7;
            pose.frown = 1.0;
            pose.wobble = 1.0;
            pose.wander = 0.3;
        }
        Mood::Alert => {
            let jolt = (-a / 12.0).exp();
            pose.head_x = 0.032 * (a * 1.15).sin() * jolt;
            pose.head_y = -0.02 * spring(a, 6.0, 0.4);
            pose.grow = 0.03;
            pose.eye_w = 0.165;
            pose.eye_h = 0.38;
            pose.eye_y = -0.14;
            pose.spread = 0.27;
            pose.eye_scale = 1.0 + 0.12 * jolt;
            pose.flat = 1.0;
            pose.blinks = 0.0;
            pose.wander = 0.0;
        }
        Mood::Asleep => {
            let settle = smooth((a / 70.0).min(1.0));
            let sleep_breath = (a / 28.0).sin();
            pose.tilt = 0.1 * settle;
            pose.head_y = 0.04 * settle;
            pose.grow = 0.012 * sleep_breath;
            pose.eye_y = -0.08;
            pose.pill = 0.0;
            pose.sleep = 1.0;
            pose.shine = 0.0;
            pose.blinks = 0.0;
            pose.wander = 0.0;
            pose.dim = 0.78 + (sleep_breath * 0.5 + 0.5) * 0.14;
        }
    }
    pose
}

/// The pose for this frame: the mood, eased from the last one, with blinks, glances, and the mouth.
fn pose_at(moment: &Moment) -> (Pose, Option<Voice>) {
    let now = pose_of(moment.mood, moment.age, moment.tick);
    let mut pose = match moment.previous {
        Some((before, held)) if (moment.age as f32) < BLEND => {
            let then = pose_of(before, held + moment.age, moment.tick);
            Pose::mix(&then, &now, smooth(moment.age as f32 / BLEND))
        }
        _ => now,
    };

    // The eyes wander when nothing else holds them.
    let (wx, wy) = wander(moment.tick);
    pose.gaze_x += wx * pose.wander;
    pose.gaze_y += wy * pose.wander;

    // A new line: a quick look down at it, then back.
    if let Some(ms) = moment.line_ms {
        let look = bump(ms as f32, 60.0, 180.0, 560.0, 900.0);
        pose.gaze_y = lerp(pose.gaze_y, 0.1, look * pose.pill);
        pose.gaze_x *= 1.0 - look;
    }

    // Blinks on their own, and one to cover a change of mood.
    let mut blink = if pose.blinks > 0.5 {
        blink(moment.tick)
    } else {
        0.0
    };
    // Surprise and alarm open the eyes at once. Arches and sleep morph on their own.
    let covered = matches!(
        moment.mood,
        Mood::Idle | Mood::Attentive | Mood::Thinking | Mood::Working | Mood::Concerned
    );
    if covered && moment.previous.is_some() {
        blink = blink.max(blink_shape(moment.age as f32 - 1.0));
    }
    if blink > 0.0 {
        let bottom = lerp(pose.lid_bottom, pose.lid_bottom.max(0.15), blink);
        pose.lid_top = lerp(pose.lid_top, 1.0 - bottom, blink);
        pose.lid_bottom = bottom;
    }

    let voice = moment.voice.filter(|voice| voice.presence > 0.01);
    (pose, voice)
}

/// A frame of the face, sized and placed on the screen.
pub struct Scene {
    pose: Pose,
    voice: Option<Voice>,
    palette: Palette,
    tick: f32,
    /// The alert rim, from 0 to 1. It lights the edge of the head too.
    rise: f32,
    /// Head center, in half-block pixels.
    cx: f32,
    cy: f32,
    /// Head radius, in columns.
    radius: f32,
    /// How much taller a half-block pixel is than it is wide. 1 when a cell is twice as tall as wide.
    tall: f32,
    cos: f32,
    sin: f32,
}

impl Scene {
    #[must_use]
    pub fn new(moment: &Moment, palette: Palette, cx: f32, cy: f32, radius: f32) -> Self {
        let (pose, voice) = pose_at(moment);
        let (sin, cos) = pose.tilt.sin_cos();
        Self {
            pose,
            voice,
            palette,
            tick: moment.tick as f32,
            rise: alert_rise(moment.mood, moment.age),
            cx,
            cy,
            radius: radius.max(1.0),
            tall: 1.0,
            cos,
            sin,
        }
    }

    /// For cells that are not twice as tall as they are wide, so the head stays round.
    /// `tall` is a half-block pixel's height over its width.
    #[must_use]
    pub fn cells(mut self, tall: f32) -> Self {
        self.tall = tall.clamp(0.5, 2.0);
        self
    }

    /// For a screen with a few flat colors: no catchlights, and no red on the head's rim.
    #[must_use]
    pub fn plain(mut self) -> Self {
        self.pose.shine = 0.0;
        self.rise = 0.0;
        self
    }

    /// The square of pixels this frame may paint, glow included: x0, y0, x1, y1.
    #[must_use]
    pub fn bounds(&self) -> (i32, i32, i32, i32) {
        let reach = self.radius * 1.45;
        let cx = self.cx + self.pose.head_x * self.radius;
        let cy = self.cy + self.pose.head_y * self.radius / self.tall;
        let rows = reach / self.tall;
        (
            (cx - reach).floor() as i32,
            (cy - rows).floor() as i32,
            (cx + reach).ceil() as i32,
            (cy + rows).ceil() as i32,
        )
    }

    /// The color of the half-block pixel at `x`, `y`. Black is the field.
    #[must_use]
    pub fn color(&self, x: i32, y: i32) -> Rgb {
        let pose = &self.pose;
        let palette = self.palette;
        let scale = 1.0 + pose.grow;
        let sx = scale * (1.0 - pose.squash * 0.6);
        let sy = scale * (1.0 + pose.squash);
        // Into head space: move, turn, then undo the squash.
        let px = (x as f32 + 0.5 - self.cx) / self.radius - pose.head_x;
        let py = (y as f32 + 0.5 - self.cy) * self.tall / self.radius - pose.head_y;
        // The light stays put when the head tilts.
        let (lit_x, lit_y) = (px / sx, py / sy);
        let (px, py) = (
            px * self.cos + py * self.sin,
            -px * self.sin + py * self.cos,
        );
        let (px, py) = (px / sx, py / sy);
        // One pixel, in head radii.
        let pixel = 0.5 * (1.0 + self.tall) / (self.radius * sx.min(sy));
        let cover = |d: f32| (0.5 - d / pixel).clamp(0.0, 1.0);

        let head = length(px, py) - 1.0;
        let glow = if head > 0.0 {
            0.075 * (-head * 7.0).exp()
        } else {
            0.0
        };
        let field = theme::mix(palette.field, palette.ink, glow * pose.dim);
        let head_cover = cover(head);
        if head_cover <= 0.0 {
            return field;
        }

        // Lit from above and to the left, settling into the theme's muted color at the lower rim.
        let shade = smoothstep(0.55, 1.45, length(lit_x + 0.32, lit_y + 0.4)) * 0.34
            + smoothstep(-0.12, 0.0, head) * 0.12;
        let mut color = theme::mix(palette.ink, palette.mass, shade);
        if self.rise > 0.0 {
            // The red at the edges of the screen catches the rim of the head.
            let edge = smoothstep(-0.32, 0.0, head) * (0.55 + 0.45 * smoothstep(-0.2, 0.9, lit_y));
            color = theme::mix(color, palette.alert, edge * self.rise * 0.6);
        }

        let (eyes, shine) = self.eyes(px, py);
        let mouth = self.mouth(px, py);
        let hole = cover(eyes).max(cover(mouth.0) * mouth.1);
        color = theme::mix(color, palette.field, hole);
        color = theme::mix(color, palette.ink, cover(shine) * pose.shine * pose.pill);

        let color = theme::mix(field, color, head_cover);
        theme::mix(palette.field, color, pose.dim)
    }

    /// Distance to the nearer eye, and to its highlight.
    fn eyes(&self, x: f32, y: f32) -> (f32, f32) {
        let (left, left_shine) = self.eye(x, y, -1.0);
        let (right, right_shine) = self.eye(x, y, 1.0);
        (left.min(right), left_shine.min(right_shine))
    }

    fn eye(&self, x: f32, y: f32, side: f32) -> (f32, f32) {
        let pose = &self.pose;
        let ex = side * pose.spread + pose.gaze_x;
        let ey = pose.eye_y + pose.gaze_y;
        let w = pose.eye_w * pose.eye_scale;
        let h = (pose.eye_h * pose.eye_scale).max(w);
        let lx = x - ex;
        let ly = y - ey;

        // The open pill, cut by its lids.
        let lid_bottom = pose.lid_bottom + if side < 0.0 { pose.squint } else { 0.0 };
        let lid_top = pose.lid_top.min(1.0 - lid_bottom);
        // Inner corners sit toward the middle of the face.
        let inward = -side * lx;
        // Lids are curved, like real ones: an arch on top, a shallow cup below.
        let across = (lx / w).clamp(-1.0, 1.0);
        let curve = across * across * h * 0.22;
        let top_line =
            -h + lid_top * 2.0 * h - pose.slant * inward + curve * smoothstep(0.0, 0.12, lid_top);
        let bottom_line = h - lid_bottom * 2.0 * h - curve * smoothstep(0.0, 0.12, lid_bottom);
        let norm = (1.0 + pose.slant * pose.slant).sqrt();
        let capsule = length(lx, (ly.abs() - (h - w)).max(0.0)) - w;
        let cut = capsule.max((top_line - ly) / norm).max(ly - bottom_line);
        let mut pill = cut;
        let shut = smoothstep(0.82, 1.0, lid_top + lid_bottom);
        if shut > 0.0 {
            // Shut, the lids leave a line.
            let meet = top_line.max(-h).min(bottom_line);
            let lash = length((lx.abs() - w * 0.95).max(0.0), ly - meet) - 0.04 * shut;
            pill = pill.min(lash);
        }

        let mut d = pill * pose.pill;
        let mut weight = pose.pill;
        if pose.happy > 0.0 {
            // An arch, like a closed smile.
            let arch = arc(lx, ly - 0.07, 1.05, 0.14, 0.042);
            d += arch * pose.happy;
            weight += pose.happy;
        }
        if pose.sleep > 0.0 {
            // A shallow curve, lids resting.
            let rest = arc(lx, -(ly + 0.12), 0.85, 0.17, 0.036);
            d += rest * pose.sleep;
            weight += pose.sleep;
        }
        let d = d / weight.max(0.001);

        let shine_r = 0.04 * pose.eye_scale;
        let shine = (length(lx + w * 0.32, ly + h * 0.52) - shine_r).max(cut + 0.025);
        (d, shine)
    }

    /// Distance to the mouth, and how present it is.
    fn mouth(&self, x: f32, y: f32) -> (f32, f32) {
        let pose = &self.pose;
        let talk = self.voice.map_or(0.0, |voice| voice.presence);
        let rest = 1.0 - talk;
        let mut d = 0.0;
        let mut weight = 0.0;
        let mut add = |distance: f32, w: f32| {
            if w > 0.001 {
                d += distance * w;
                weight += w;
            }
        };
        if let Some(voice) = self.voice {
            let rx = 0.09 + 0.065 * voice.wide + 0.02 * pose.smile;
            let ry = 0.026 + 0.12 * voice.open;
            add(ellipse(x, y - 0.42 - ry * 0.3, rx, ry), talk);
        }
        add(arc(x, -(y - 0.3), 0.85, 0.13, 0.032), pose.smile * rest);
        let wobble = pose.wobble * 0.01 * (x * 38.0 + self.tick * 0.12).sin();
        add(
            arc(x, y - 0.53 + wobble, 0.72, 0.13, 0.028),
            pose.frown * rest,
        );
        let size = pose.round_size;
        add(
            ellipse(x, y - 0.46, 0.072 * size, 0.095 * size),
            pose.round * rest,
        );
        add(
            length((x.abs() - 0.075).max(0.0), y - 0.43) - 0.03,
            pose.flat * rest,
        );
        if weight <= 0.001 {
            return (1.0, 0.0);
        }
        (d / weight, weight.min(1.0))
    }
}

/// How far the alert rim has risen, from 0 to 1. It holds at 1.
#[must_use]
pub fn alert_rise(mood: Mood, mood_age: u64) -> f32 {
    if mood == Mood::Alert {
        smooth((mood_age as f32 / 36.0).min(1.0))
    } else {
        0.0
    }
}

/// An arc of radius `r` around `(0, 0)`, opening downward in these coordinates,
/// `half` radians to each side of straight up, `thick` from its center line.
pub(crate) fn arc(x: f32, y: f32, half: f32, r: f32, thick: f32) -> f32 {
    let (s, c) = half.sin_cos();
    // Straight up is -y on screen. Flip so the arc's middle sits above its center.
    let (x, y) = (x.abs(), -y);
    let d = if c * x > s * y {
        length(x - s * r, y - c * r)
    } else {
        (length(x, y) - r).abs()
    };
    d - thick
}

pub(crate) fn ellipse(x: f32, y: f32, rx: f32, ry: f32) -> f32 {
    let k0 = length(x / rx, y / ry);
    let k1 = length(x / (rx * rx), y / (ry * ry));
    if k1 < 1e-6 {
        return -rx.min(ry);
    }
    k0 * (k0 - 1.0) / k1
}

pub(crate) fn length(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

pub(crate) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub(crate) fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(crate) fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    smooth((x - edge0) / (edge1 - edge0))
}

/// Rises from 0 at `a` to 1 at `b`, holds to `c`, and is back at 0 by `d`.
pub(crate) fn bump(x: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    if x <= a || x >= d {
        0.0
    } else if x < b {
        smooth((x - a) / (b - a))
    } else if x <= c {
        1.0
    } else {
        1.0 - smooth((x - c) / (d - c))
    }
}

/// Settles at 1, past it once, over about `frames`.
pub(crate) fn spring(age: f32, frames: f32, overshoot: f32) -> f32 {
    let t = age / frames;
    1.0 - (-t * 2.2).exp() * (t * PI * 1.1).cos() * (1.0 - overshoot) - (-t * 2.2).exp() * overshoot
}

/// One hop, up and back down, over `frames`.
pub(crate) fn hop(age: f32, frames: f32) -> f32 {
    if age >= frames {
        0.0
    } else {
        (age / frames * PI).sin()
    }
}

/// A number in [0, 1) for each slot.
pub(crate) fn hash(n: u64) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    (x >> 40) as f32 / (1u64 << 24) as f32
}

pub(crate) fn side(slot: u64) -> f32 {
    if hash(slot.wrapping_add(77)) < 0.5 {
        -1.0
    } else {
        1.0
    }
}

/// Lids down quickly, up a little slower.
fn blink_shape(frame: f32) -> f32 {
    if frame < 0.0 {
        0.0
    } else if frame < 3.0 {
        smooth(frame / 3.0)
    } else if frame < 4.0 {
        1.0
    } else if frame < 10.0 {
        1.0 - smooth((frame - 4.0) / 6.0)
    } else {
        0.0
    }
}

/// A blink every few seconds at no fixed beat, sometimes two together.
pub(crate) fn blink(tick: u64) -> f32 {
    const SLOT: u64 = 230;
    let slot = tick / SLOT;
    let within = (tick % SLOT) as f32;
    let at = 30.0 + hash(slot) * 170.0;
    let mut closed = blink_shape(within - at);
    if hash(slot.wrapping_add(991)) < 0.2 {
        closed = closed.max(blink_shape(within - at - 15.0));
    }
    closed
}

/// Small looks around the room. Often straight ahead.
pub(crate) fn wander(tick: u64) -> (f32, f32) {
    const SLOT: u64 = 150;
    let slot = tick / SLOT;
    let target = |slot: u64| {
        if hash(slot.wrapping_add(31)) < 0.45 {
            (0.0, 0.0)
        } else {
            (
                (hash(slot.wrapping_add(5)) * 2.0 - 1.0) * 0.06,
                (hash(slot.wrapping_add(17)) * 2.0 - 1.0) * 0.035,
            )
        }
    };
    let (ax, ay) = target(slot.wrapping_sub(1));
    let (bx, by) = target(slot);
    let t = smooth((tick % SLOT) as f32 / 5.0);
    (lerp(ax, bx, t), lerp(ay, by, t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::FALLBACK;

    const R: f32 = 40.0;

    fn at(moment: &Moment, x: f32, y: f32) -> Rgb {
        let scene = Scene::new(moment, FALLBACK, 0.0, 0.0, R);
        scene.color((x * R).floor() as i32, (y * R).floor() as i32)
    }

    fn dark(rgb: Rgb) -> bool {
        u32::from(rgb.0) + u32::from(rgb.1) + u32::from(rgb.2) < 60
    }

    fn light(rgb: Rgb) -> bool {
        u32::from(rgb.0) + u32::from(rgb.1) + u32::from(rgb.2) > 450
    }

    #[test]
    fn the_idle_face_is_a_light_round_head_with_dark_pill_eyes() {
        let idle = Moment::still(Mood::Idle, 0);
        assert!(light(at(&idle, 0.0, 0.55)), "the head is the foreground");
        assert!(dark(at(&idle, -0.25, -0.05)), "the eye is black");
        assert!(light(at(&idle, -0.45, -0.05)), "the eye is narrow");
        assert!(dark(at(&idle, -0.25, -0.33)), "the eye is taller than wide");
        assert!(dark(at(&idle, 0.0, -1.3)), "outside the head is the field");
        assert!(light(at(&idle, 0.0, 0.44)), "a resting face has no mouth");
    }

    #[test]
    fn a_spoken_vowel_opens_the_mouth_and_lips_close_on_m() {
        let mut moment = Moment::still(Mood::Idle, 0);
        moment.voice = Voice::speaking("aaaa", 500, 1000);
        assert!(dark(at(&moment, 0.0, 0.45)), "the mouth is open");
        let m = Voice::speaking("mmmm", 500, 1000).unwrap();
        let a = Voice::speaking("aaaa", 500, 1000).unwrap();
        assert!(m.open < a.open);
        assert!(Voice::speaking("aaaa", 1000, 1000).is_none());
    }

    #[test]
    fn moods_read_differently_where_the_eyes_are() {
        let probe = |mood| {
            let moment = Moment::still(mood, 200);
            (0..12)
                .flat_map(|j| (0..12).map(move |i| (i, j)))
                .map(|(i, j)| {
                    let x = -0.5 + i as f32 * 0.04;
                    let y = -0.55 + j as f32 * 0.08;
                    dark(at(&moment, x, y))
                })
                .collect::<Vec<_>>()
        };
        let shapes: Vec<_> = Mood::ALL.iter().map(|mood| probe(*mood)).collect();
        for (i, a) in shapes.iter().enumerate() {
            for (j, b) in shapes.iter().enumerate().skip(i + 1) {
                assert_ne!(
                    a,
                    b,
                    "{} and {} draw the same eyes",
                    Mood::ALL[i].name(),
                    Mood::ALL[j].name()
                );
            }
        }
    }

    #[test]
    fn a_change_of_mood_eases_instead_of_cutting() {
        let mut moment = Moment::still(Mood::Surprised, 0);
        moment.previous = Some((Mood::Idle, 300));
        let first = Scene::new(&moment, FALLBACK, 0.0, 0.0, R).pose;
        assert!((first.eye_w - BASE.eye_w).abs() < 0.01, "starts from idle");
        moment.age = 40;
        let settled = Scene::new(&moment, FALLBACK, 0.0, 0.0, R).pose;
        assert!(settled.eye_w > 0.17);
    }
}
