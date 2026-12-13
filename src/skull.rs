//! The skull, behind `--skull`. Bone drawn in red scanlines, three embers that
//! bleed, and a signal that tears. The same moods as the round face, read darker.

use std::f32::consts::{PI, TAU};

use crate::face::{
    Moment, arc, blink, bump, ellipse, hash, hop, length, lerp, side, smooth, smoothstep, spring,
    wander,
};
use crate::mood::Mood;
use crate::theme::{self, Palette, Rgb};

/// The skull keeps its own colors, whatever the theme. Lines are pale ember.
pub const PALETTE: Palette = Palette {
    field: (0, 0, 0),
    mass: ASH,
    ink: (0xFF, 0x94, 0x78),
    alert: (0xB3, 0x3A, 0x3A),
};

/// An unlit stretch of scanline, and the dark rows between the lines.
const ASH: Rgb = (0x2A, 0x05, 0x07);
const SOOT: Rgb = (0x12, 0x02, 0x03);
/// A lit stretch of scanline, and its brightest.
const BONE: Rgb = (0xB0, 0x24, 0x1B);
const FLARE: Rgb = (0xE8, 0x45, 0x2E);
/// The embers, and their white-hot middle.
const EMBER: Rgb = (0xFF, 0x52, 0x30);
const CORE: Rgb = (0xFF, 0xB4, 0x94);
/// Inside the sockets, the nose, and the mouth.
const HOLLOW: Rgb = (0x07, 0x00, 0x00);

/// Frames to ease from one mood into the next.
const BLEND: f32 = 14.0;
const EYE_X: f32 = 0.33;
const EYE_Y: f32 = 0.0;
const EYE_R: f32 = 0.095;
const THIRD_Y: f32 = -0.5;
const THIRD_R: f32 = 0.07;
/// Teeth: the top of the upper row, where the rows meet, and one tooth's width.
const TEETH_TOP: f32 = 0.5;
const BITE: f32 = 0.61;
const TOOTH: f32 = 0.078;
const TEETH_HALF: f32 = 0.3;

/// A pose of the skull. Every field blends, so one mood can ease into the next.
#[derive(Clone, Copy, Debug)]
struct Pose {
    head_x: f32,
    head_y: f32,
    /// Radians, clockwise.
    tilt: f32,
    grow: f32,
    /// How bright the two eyes burn, and how big they are.
    ember: f32,
    size: f32,
    /// 0 is red, 1 is white-hot in the middle.
    heat: f32,
    /// Brows down toward the middle.
    slant: f32,
    /// A lid from the top.
    squint: f32,
    /// The eyes bent into arches, laughing.
    crescent: f32,
    look_x: f32,
    look_y: f32,
    /// The ember in the forehead.
    third: f32,
    /// 0 is shut, 1 is as wide as the jaw goes.
    jaw: f32,
    /// How often the signal tears. 1 is now and then.
    glitch: f32,
    /// How fast the scanlines run.
    stream: f32,
    /// How much the embers bleed.
    drip: f32,
    /// 1 is full brightness.
    dim: f32,
    /// 1 when the embers gutter now and then, as the round face blinks.
    gutters: f32,
    /// 1 when the embers drift around the room.
    wander: f32,
}

const BASE: Pose = Pose {
    head_x: 0.0,
    head_y: 0.0,
    tilt: 0.0,
    grow: 0.0,
    ember: 1.0,
    size: 1.0,
    heat: 0.35,
    slant: 0.0,
    squint: 0.0,
    crescent: 0.0,
    look_x: 0.0,
    look_y: 0.0,
    third: 0.8,
    jaw: 0.03,
    glitch: 1.0,
    stream: 0.15,
    drip: 1.0,
    dim: 1.0,
    gutters: 1.0,
    wander: 1.0,
};

impl Pose {
    fn mix(a: &Self, b: &Self, t: f32) -> Self {
        let m = |x: f32, y: f32| lerp(x, y, t);
        Self {
            head_x: m(a.head_x, b.head_x),
            head_y: m(a.head_y, b.head_y),
            tilt: m(a.tilt, b.tilt),
            grow: m(a.grow, b.grow),
            ember: m(a.ember, b.ember),
            size: m(a.size, b.size),
            heat: m(a.heat, b.heat),
            slant: m(a.slant, b.slant),
            squint: m(a.squint, b.squint),
            crescent: m(a.crescent, b.crescent),
            look_x: m(a.look_x, b.look_x),
            look_y: m(a.look_y, b.look_y),
            third: m(a.third, b.third),
            jaw: m(a.jaw, b.jaw),
            glitch: m(a.glitch, b.glitch),
            stream: m(a.stream, b.stream),
            drip: m(a.drip, b.drip),
            dim: m(a.dim, b.dim),
            gutters: m(a.gutters, b.gutters),
            wander: m(a.wander, b.wander),
        }
    }
}

/// Each mood, read darker. `age` is frames in the mood, `tick` frames since start.
fn pose_of(mood: Mood, age: u64, tick: u64) -> Pose {
    let a = age as f32;
    let t = tick as f32;
    let mut p = BASE;
    match mood {
        // Lurking: the embers smoulder, slowly.
        Mood::Idle => {
            p.ember = 0.97 + 0.05 * (t * TAU / 250.0).sin();
            p.third = 0.75 + 0.12 * (t * TAU / 250.0 + 1.3).sin();
        }
        // Fixed on you: the embers shrink to points and burn hotter, and it leans in.
        Mood::Attentive => {
            let lean = spring(a, 20.0, 0.2);
            p.grow = 0.035 * lean;
            p.head_y = -0.01 * lean;
            p.size = lerp(1.0, 0.62, lean);
            p.ember = 1.15;
            p.heat = 0.6;
            p.third = 0.75;
            p.glitch = 0.4;
            p.wander = 0.0;
        }
        // Scheming: eyes narrowed and off to one side, the third eye pulsing.
        Mood::Thinking => {
            let slot = tick / 360;
            let turn = smooth((tick % 360) as f32 / 40.0);
            let s = lerp(side(slot.wrapping_sub(1)), side(slot), turn);
            p.look_x = 0.05 * s;
            p.look_y = -0.045;
            p.squint = 0.3;
            p.slant = 0.15;
            p.tilt = 0.05 * s * smooth(a / 30.0);
            p.third = 0.35 + 0.55 * (0.5 + 0.5 * (t * TAU / 90.0).sin());
            p.wander = 0.0;
        }
        // Harvesting: the scanlines run, the eyes scan and flicker.
        Mood::Working => {
            let flicker = hash(tick / 3) - 0.5;
            p.stream = 1.0;
            p.look_x = 0.06 * (t * TAU / 84.0).sin();
            p.look_y = 0.02;
            p.ember = 0.95 + 0.14 * flicker;
            p.third = 1.0 + 0.12 * flicker;
            p.squint = 0.2;
            p.glitch = 1.4;
            p.heat = 0.45;
            p.wander = 0.0;
        }
        // The evil laugh: a burst of ha-ha-ha with the jaw, then a smirk and a chuckle.
        Mood::Pleased => {
            let burst = laugh(a);
            let ha = (a * PI / 11.0).sin().abs();
            p.jaw = 0.08 + burst * (0.16 + 0.3 * ha);
            p.head_y = -0.02 - 0.03 * burst * ha;
            p.tilt = 0.035 * burst * (a * PI / 22.0).sin();
            p.grow = 0.02 * burst * ha;
            p.crescent = smooth(a / 8.0);
            p.ember = 1.15 + 0.2 * burst * ha;
            p.heat = 0.7;
            p.third = 0.8 + 0.4 * burst * ha;
            p.drip = 1.0 + 0.4 * burst;
            p.glitch = 1.2;
            p.gutters = 0.0;
        }
        // A jolt: the signal tears, the embers flare, the jaw drops.
        Mood::Surprised => {
            let burst = (-a / 18.0).exp();
            p.size = 1.3 - 0.18 * smooth(a / 40.0);
            p.ember = 1.4 - 0.2 * smooth(a / 60.0);
            p.heat = 0.95 - 0.35 * smooth(a / 60.0);
            p.jaw = 0.12 + 0.24 * (1.0 - smooth((a - 18.0) / 40.0));
            p.head_y = -0.06 * hop(a, 22.0);
            p.glitch = 1.0 + 6.0 * burst;
            p.third = 1.2;
            p.wander = 0.0;
            p.gutters = smoothstep(80.0, 120.0, a);
        }
        // A glare: brows down, jaw shut, the head low and a little closer, trembling.
        Mood::Concerned => {
            let set = smooth(a / 12.0);
            p.slant = 0.9 * set;
            p.squint = 0.36 * set;
            p.heat = 0.2;
            p.size = 0.95;
            p.jaw = 0.0;
            p.head_y = 0.03 * set;
            p.grow = 0.03 * smooth(a / 60.0);
            // A tremor in small steps, not a smooth sway.
            p.head_x = 0.006 * (hash(tick / 6 + 900) - 0.5);
            p.look_y = -0.012;
            p.third = 0.25;
            p.glitch = 0.8;
            p.wander = 0.3;
        }
        // Rage: white-hot, shaking, snarling, the signal breaking up.
        Mood::Alert => {
            let jolt = 0.045 * (-a / 25.0).exp() * (a * 1.9).sin();
            p.head_x = jolt + 0.006 * (t * 3.1).sin();
            p.ember = 1.5;
            p.heat = 1.0;
            p.size = 1.12;
            p.slant = 0.6;
            p.squint = 0.12;
            p.jaw = 0.12 + 0.06 * (t * 0.9).sin().abs();
            p.glitch = 2.6;
            p.drip = 1.5;
            p.third = 1.4;
            p.stream = 0.6;
            p.gutters = 0.0;
            p.wander = 0.0;
        }
        // Dormant: the embers down to coals, the bone dim, the jaw slack.
        Mood::Asleep => {
            let slow = (t * TAU / 320.0).sin();
            let settle = smooth(a / 60.0);
            p.ember = 0.16 + 0.06 * slow;
            p.heat = 0.0;
            p.third = 0.05;
            p.drip = 0.0;
            p.glitch = 0.25;
            p.dim = 0.62 + 0.04 * slow;
            p.tilt = 0.05 * settle;
            p.head_y = 0.03 * settle;
            p.jaw = 0.06;
            p.stream = 0.0;
            p.gutters = 0.0;
            p.wander = 0.0;
        }
    }
    p
}

/// How hard it laughs: a long burst at first, then a short chuckle every so often.
fn laugh(age: f32) -> f32 {
    let first = 1.0 - smoothstep(110.0, 150.0, age);
    let later = if age > 150.0 {
        bump((age - 150.0) % 420.0, 300.0, 308.0, 330.0, 360.0) * 0.55
    } else {
        0.0
    };
    first.max(later)
}

/// The pose for this frame: the mood, eased from the last one, with glances, gutters, and the jaw.
fn pose_at(moment: &Moment) -> Pose {
    let now = pose_of(moment.mood, moment.age, moment.tick);
    let mut pose = match moment.previous {
        Some((before, held)) if (moment.age as f32) < BLEND => {
            let then = pose_of(before, held + moment.age, moment.tick);
            Pose::mix(&then, &now, smooth(moment.age as f32 / BLEND))
        }
        _ => now,
    };
    let (wx, wy) = wander(moment.tick);
    pose.look_x += wx * 0.6 * pose.wander;
    pose.look_y += wy * 0.6 * pose.wander;
    // A new line: a look down at it.
    if let Some(ms) = moment.line_ms {
        let look = bump(ms as f32, 60.0, 180.0, 560.0, 900.0);
        pose.look_y = lerp(pose.look_y, 0.045, look);
    }
    if pose.gutters > 0.5 {
        pose.ember *= 1.0 - 0.7 * blink(moment.tick);
    }
    // Speaking works the jaw, and the embers brighten on the open sounds.
    if let Some(voice) = moment.voice.filter(|voice| voice.presence > 0.01) {
        let open = voice.open * voice.presence;
        pose.jaw = pose.jaw.max(0.05 + 0.34 * open);
        pose.ember += 0.1 * open;
    }
    pose
}

/// The dark bands down the screen, and a strip of rows torn sideways.
#[derive(Clone, Copy, Debug)]
struct Glitch {
    /// Center, half width, and how much darker, in head radii across the screen.
    bands: [(f32, f32, f32); 2],
    /// Top, bottom, and how far the rows slide.
    tear: Option<(f32, f32, f32)>,
}

fn glitch_at(tick: u64, rate: f32, cut: bool) -> Glitch {
    let t = tick as f32;
    // A wide band left of center and a thin one on the right, drifting.
    let flicker = hash(tick / 5 + 7_000) - 0.5;
    let mut bands = [
        (
            -0.17 + 0.03 * (t * 0.011).sin(),
            0.075,
            0.55 + 0.12 * flicker,
        ),
        (0.47 + 0.02 * (t * 0.017 + 1.0).sin(), 0.026, 0.62),
    ];
    // Now and then the signal jumps for a few frames.
    let slot = tick / 45;
    let within = tick % 45;
    let start = (hash(slot * 3 + 2) * 30.0) as u64;
    let span = 3 + (hash(slot * 3 + 3) * 6.0) as u64;
    let chance = (0.16 * rate).min(0.9);
    let event = hash(slot * 3 + 1) < chance && within >= start && within < start + span;
    let seed = if cut { tick / 3 + 50_000 } else { slot };
    let tear = if event || cut {
        bands[0].0 += (hash(seed + 11) - 0.5) * 0.5;
        bands[0].1 *= 1.8;
        bands[1].0 += (hash(seed + 12) - 0.5) * 0.3;
        let top = -0.95 + hash(seed + 13) * 1.7;
        let height = 0.08 + hash(seed + 14) * 0.22;
        let way = if hash(seed + 16) < 0.5 { -1.0 } else { 1.0 };
        Some((top, top + height, way * (0.08 + hash(seed + 15) * 0.14)))
    } else {
        None
    };
    Glitch { bands, tear }
}

/// A frame of the skull, sized and placed on the screen.
pub struct Scene {
    pose: Pose,
    glitch: Glitch,
    tick: f32,
    /// Head center, in half-block pixels.
    cx: f32,
    cy: f32,
    /// Head radius, in columns.
    radius: f32,
    /// A half-block pixel's height over its width.
    tall: f32,
    /// No glow, for a screen with a few flat colors.
    plain: bool,
    cos: f32,
    sin: f32,
}

impl Scene {
    #[must_use]
    pub fn new(moment: &Moment, cx: f32, cy: f32, radius: f32) -> Self {
        let pose = pose_at(moment);
        // A change of mood tears the picture, the way the round face blinks.
        let cut = moment.previous.is_some() && moment.age < 8;
        let (sin, cos) = pose.tilt.sin_cos();
        Self {
            pose,
            glitch: glitch_at(moment.tick, pose.glitch, cut),
            tick: moment.tick as f32,
            cx,
            cy,
            radius: radius.max(1.0),
            tall: 1.0,
            plain: false,
            cos,
            sin,
        }
    }

    /// For cells that are not twice as tall as they are wide.
    #[must_use]
    pub fn cells(mut self, tall: f32) -> Self {
        self.tall = tall.clamp(0.5, 2.0);
        self
    }

    /// For a screen with a few flat colors: no glow around the bone or the embers.
    #[must_use]
    pub fn plain(mut self) -> Self {
        self.plain = true;
        self
    }

    /// The square of pixels this frame may paint, glow and drips included: x0, y0, x1, y1.
    #[must_use]
    pub fn bounds(&self) -> (i32, i32, i32, i32) {
        let reach = self.radius * 1.3 * (1.0 + self.pose.grow);
        let cx = self.cx + self.pose.head_x * self.radius;
        let cy = self.cy + self.pose.head_y * self.radius / self.tall;
        let rows = self.radius * 1.35 / self.tall;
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
        let scale = 1.0 + pose.grow;
        // Screen-aligned, in head radii: the scanlines, bands, and drips live here.
        let mut sx = (x as f32 + 0.5 - self.cx) / self.radius - pose.head_x;
        let sy = (y as f32 + 0.5 - self.cy) * self.tall / self.radius - pose.head_y;
        let mut pattern_x = x;
        if let Some((top, bottom, shift)) = self.glitch.tear
            && sy > top
            && sy < bottom
        {
            sx -= shift;
            pattern_x -= (shift * self.radius).round() as i32;
        }
        let band = self.band(sx);
        let (lx, ly) = (sx / scale, sy / scale);
        // The bone turns with the head. Drips fall straight down.
        let (px, py) = (
            lx * self.cos + ly * self.sin,
            -lx * self.sin + ly * self.cos,
        );
        let pixel = 0.5 * (1.0 + self.tall) / (self.radius * scale);
        let cover = |d: f32| (0.5 - d / pixel).clamp(0.0, 1.0);

        let jaw = pose.jaw * 0.26;
        let skull = silhouette(px, py, jaw);
        let mut color = if self.plain || skull <= 0.0 {
            PALETTE.field
        } else {
            theme::mix(PALETTE.field, BONE, 0.1 * (-skull * 6.0).exp())
        };
        let skull_cover = cover(skull);
        if skull_cover > 0.0 {
            // Misregistered inside a band: its scanlines sit one row off.
            let row = if band > 0.0 { y + 1 } else { y };
            let (hole, teeth) = holes(px, py, jaw);
            // Teeth are solid, so they stand out of the scanlines.
            let bone = if teeth {
                theme::mix(BONE, FLARE, 0.55)
            } else {
                self.scanline(row, pattern_x, shading(px, py, skull, hole))
            };
            let bone = theme::mix(bone, HOLLOW, cover(hole));
            color = theme::mix(color, bone, skull_cover);
        }

        let (burn, hot) = self.embers(px, py, pixel);
        let (drip, bead) = self.drips(lx, ly, pixel);
        let fire = burn.max(drip).min(1.0);
        if fire > 0.0 {
            let ember = theme::mix(EMBER, CORE, (pose.heat * hot * (1.0 - bead)).min(1.0));
            color = theme::mix(color, ember, fire);
        }

        if band > 0.0 {
            color = theme::mix(color, PALETTE.field, band);
        }
        theme::mix(PALETTE.field, color, pose.dim)
    }

    /// How much a band darkens this column, with a soft pixel at its edges.
    fn band(&self, sx: f32) -> f32 {
        let edge = 1.0 / self.radius;
        self.glitch
            .bands
            .iter()
            .map(|&(center, half, depth)| {
                let inside = smoothstep(half + edge, half - edge * 0.5, (sx - center).abs());
                inside * depth
            })
            .fold(0.0, f32::max)
    }

    /// One pixel of bone: lit dashes along every other row, as many as the light allows.
    fn scanline(&self, row: i32, x: i32, light: f32) -> Rgb {
        let row = u64::from(row.unsigned_abs());
        if row % 2 == 1 {
            return SOOT;
        }
        let seg = 1 + (hash(row * 7 + 1) * 4.0) as i64;
        // Some rows run, like data going by.
        let offset = if hash(row * 7 + 2) < 0.35 {
            let speed = (hash(row * 7 + 3) - 0.5) * 2.0;
            (self.tick * self.pose.stream * speed * 0.5).floor() as i64
        } else {
            0
        };
        let start = (hash(row * 7 + 4) * 50.0) as i64;
        let id = (i64::from(x) + offset + start).div_euclid(seg);
        let n = hash(row.wrapping_mul(7919) ^ (id as u64).wrapping_mul(104_729));
        if n < light {
            theme::mix(BONE, FLARE, smoothstep(0.55, 1.0, light))
        } else {
            ASH
        }
    }

    /// How much ember covers this pixel, and how near it is to a white-hot middle.
    fn embers(&self, px: f32, py: f32, pixel: f32) -> (f32, f32) {
        let pose = &self.pose;
        let glow = if self.plain { 0.0 } else { 0.42 };
        let mut burn: f32 = 0.0;
        let mut hot: f32 = 0.0;
        for side in [-1.0, 1.0] {
            let r = EYE_R * pose.size;
            let x = px - side * EYE_X - pose.look_x;
            let y = py - EYE_Y - pose.look_y;
            let inward = -side * x;
            let mut d = ellipse(x, y, r * 1.12, r);
            // A lid from the top, sloping down toward the nose in a glare.
            let lid = -r + pose.squint * 2.0 * r - pose.slant * inward * 0.9;
            d = d.max(lid - y);
            if pose.crescent > 0.0 {
                let arch = arc(x, y - r * 0.6, 1.2, r * 1.25, 0.06);
                d = lerp(d, arch, pose.crescent);
            }
            let (b, h) = ember(d, r, pixel, glow);
            burn = burn.max(b * pose.ember);
            hot = hot.max(h);
        }
        let r = THIRD_R * (0.8 + 0.2 * pose.size);
        let d = length(px - pose.look_x * 0.4, py - THIRD_Y - pose.look_y * 0.4) - r;
        let (b, h) = ember(d, r, pixel, glow);
        burn = burn.max(b * pose.third);
        hot = hot.max(h * pose.third.min(1.0));
        (burn.min(1.0), hot)
    }

    /// Light bleeding down from the embers, in thin lines with a bead at the end.
    fn drips(&self, lx: f32, ly: f32, pixel: f32) -> (f32, f32) {
        let pose = &self.pose;
        if pose.drip <= 0.01 {
            return (0.0, 0.0);
        }
        let half = 0.014_f32.max(0.55 / self.radius);
        let sources = [
            (-EYE_X, EYE_Y, EYE_R, pose.ember, 2u64),
            (EYE_X, EYE_Y, EYE_R, pose.ember, 2u64),
            (0.0, THIRD_Y, THIRD_R, pose.third, 1u64),
        ];
        let mut out: f32 = 0.0;
        let mut bead: f32 = 0.0;
        for (k, (ox, oy, r, strength, count)) in sources.into_iter().enumerate() {
            for j in 0..count {
                let id = k as u64 * 7 + j;
                let period = 200.0 + hash(id * 13 + 1) * 260.0;
                let phase = hash(id * 13 + 2) * period;
                let clock = self.tick + phase;
                let p = (clock % period) / period;
                let cycle = (clock / period) as u64;
                let x = ox + (hash(id * 13 + cycle * 31 + 3) - 0.5) * r * 1.2;
                if (lx - x).abs() > half * 1.7 {
                    continue;
                }
                let top = oy + r * 0.5;
                // They stop short of the line under the chin.
                let reach = ((0.25 + hash(id * 13 + cycle * 31 + 4) * 0.8) * pose.drip.min(1.5))
                    .min(1.18 - top)
                    * smooth(p / 0.7);
                let fade =
                    (1.0 - smoothstep(0.75, 1.0, p)) * strength.min(1.0) * pose.drip.min(1.0);
                let along = ly - top;
                if along < 0.0 || along > reach + pixel {
                    continue;
                }
                let tip = along > reach - 0.035;
                let width = if tip { half * 1.7 } else { half };
                if (lx - x).abs() > width {
                    continue;
                }
                let fall = 0.85 - 0.5 * along / reach.max(0.01);
                out = out.max(fall * fade);
                if tip {
                    bead = bead.max(fade);
                }
            }
        }
        (out.min(1.0), bead)
    }
}

/// Solid in the middle with a soft edge, and a glow past it.
fn ember(d: f32, r: f32, pixel: f32, glow: f32) -> (f32, f32) {
    let core = smoothstep(pixel + 0.02, -0.02, d);
    let halo = glow * (-d.max(0.0) * 24.0).exp();
    let burn = core + halo * (1.0 - core);
    (burn, smoothstep(0.0, -r * 0.6, d))
}

/// The outline: a domed cranium, cheekbones, the upper jaw, and a jaw that drops by `jaw`.
fn silhouette(px: f32, py: f32, jaw: f32) -> f32 {
    let cranium = ellipse(px, py + 0.24, 0.78, 0.78);
    let cheeks = ellipse(px, py - 0.12, 0.8, 0.26);
    let upper = round_box(px, py - 0.45, 0.37, 0.15, 0.08);
    let mut d = smin(smin(cranium, cheeks, 0.12), upper, 0.1);
    // The temples pinch in at eye level.
    let temple = length(px.abs() - 0.93, py + 0.02) - 0.17;
    d = smax(d, -temple, 0.08);
    let taper = 1.0 + 0.45 * ((py - 0.62 - jaw) / 0.32).clamp(0.0, 1.0);
    let chin = round_box(px * taper, py - (0.8 + jaw), 0.34, 0.17, 0.1);
    let hinge = round_box(px.abs() - 0.36, py - (0.5 + jaw * 0.5), 0.045, 0.2, 0.04);
    smin(d, smin(chin, hinge, 0.06), 0.03)
}

/// Distance to the nearest hole (sockets, nose, the gap between the teeth),
/// and whether this pixel is on a tooth.
fn holes(px: f32, py: f32, jaw: f32) -> (f32, bool) {
    let mut d = f32::MAX;
    for side in [-1.0_f32, 1.0] {
        // Sockets lean down toward the nose a little.
        let (x, y) = (px - side * EYE_X, py - EYE_Y);
        let (s, c) = (side * 0.12_f32).sin_cos();
        let (x, y) = (x * c + y * s, -x * s + y * c);
        d = d.min(ellipse(x, y, 0.21, 0.19));
    }
    // The nose: narrow at the top, two lobes at the bottom.
    let ny = py - 0.31;
    let nx = px.abs() * (1.0 + 1.8 * (-ny / 0.13).clamp(0.0, 1.0));
    d = d.min(ellipse(nx, ny, 0.1, 0.13));

    let upper = (TEETH_TOP..BITE).contains(&py);
    let lower = py >= BITE + jaw && py < BITE + jaw + 0.1;
    let across = px.abs() < TEETH_HALF;
    // The mouth: a seam when shut, open as far as the jaw has dropped.
    let mouth = round_box(
        px,
        py - (BITE + jaw * 0.5),
        TEETH_HALF,
        (jaw * 0.5).max(0.004),
        0.0,
    );
    d = d.min(mouth);
    let teeth = across && (upper || lower);
    if teeth {
        let gap = ((px / TOOTH + 0.5).fract() - 0.5).abs() * TOOTH - 0.012;
        d = d.min(gap);
    }
    (d, teeth)
}

/// How much light the bone takes here, from 0 to 1: a bright brow, forehead, and
/// cheekbones and rims around the holes; dark hollows under the cheekbones and at the temples.
fn shading(px: f32, py: f32, skull: f32, hole: f32) -> f32 {
    let ax = px.abs();
    let mut b = 0.62;
    b += 0.3 * gauss(px / 0.5, (py + 0.58) / 0.28);
    b += 0.3 * gauss((ax - 0.33) / 0.2, (py + 0.23) / 0.05);
    b += 0.32 * gauss((ax - 0.52) / 0.16, (py - 0.2) / 0.07);
    b -= 0.6 * gauss((ax - 0.47) / 0.11, (py - 0.43) / 0.12);
    b -= 0.4 * gauss((ax - 0.72) / 0.1, (py + 0.05) / 0.22);
    b -= 0.3 * gauss(px / 0.2, (py - 0.47) / 0.04);
    b -= 0.35 * smoothstep(-0.14, 0.0, skull);
    // A bright rim around every hole, the way bone catches light at an edge.
    b += 0.35 * smoothstep(0.0, 0.02, hole) * smoothstep(0.09, 0.03, hole);
    b.clamp(0.0, 1.0)
}

fn gauss(u: f32, v: f32) -> f32 {
    (-(u * u + v * v)).exp()
}

fn round_box(x: f32, y: f32, half_w: f32, half_h: f32, round: f32) -> f32 {
    let qx = x.abs() - half_w + round;
    let qy = y.abs() - half_h + round;
    length(qx.max(0.0), qy.max(0.0)) + qx.max(qy).min(0.0) - round
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    lerp(b, a, h) - k * h * (1.0 - h)
}

fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::face::Voice;

    const R: f32 = 30.0;

    fn scene(moment: &Moment) -> Scene {
        Scene::new(moment, 0.0, 0.0, R)
    }

    /// The pixel at head-space `(x, y)`, in radii.
    fn at(scene: &Scene, x: f32, y: f32) -> Rgb {
        scene.color((x * R) as i32, (y * R) as i32)
    }

    fn brightness(rgb: Rgb) -> u32 {
        u32::from(rgb.0) + u32::from(rgb.1) + u32::from(rgb.2)
    }

    #[test]
    fn it_is_a_red_skull_with_burning_eyes_and_dark_sockets_on_black() {
        let skull = scene(&Moment::still(Mood::Idle, 120));
        let eye = at(&skull, EYE_X, EYE_Y);
        assert!(
            eye.0 > 200 && eye.0 > eye.1,
            "an ember in the socket: {eye:?}"
        );
        let rim = at(&skull, EYE_X + 0.17, EYE_Y + 0.08);
        assert!(
            brightness(rim) < brightness(eye),
            "the socket around it is dark"
        );
        let nose = at(&skull, 0.0, 0.36);
        assert!(brightness(nose) < 120, "the nose is a hole: {nose:?}");
        assert_eq!(at(&skull, 1.2, -0.9), (0, 0, 0), "the field is black");
        // Every color is a red: no white bone, no theme color.
        for y in -30..30 {
            for x in -30..30 {
                let (r, g, b) = skull.color(x, y);
                assert!(r >= g && r >= b, "({x}, {y}) is ({r}, {g}, {b})");
            }
        }
    }

    #[test]
    fn the_skull_reads_each_mood_differently() {
        let frames: Vec<(Mood, Vec<Rgb>)> = Mood::ALL
            .iter()
            .map(|&mood| {
                let skull = scene(&Moment::still(mood, 140));
                let mut probe = Vec::new();
                for j in 0..14 {
                    for i in 0..14 {
                        let x = -0.55 + 1.1 * i as f32 / 13.0;
                        let y = -0.6 + 1.45 * j as f32 / 13.0;
                        probe.push(at(&skull, x, y));
                    }
                }
                (mood, probe)
            })
            .collect();
        for (i, (a, pa)) in frames.iter().enumerate() {
            for (b, pb) in &frames[i + 1..] {
                let differ = pa.iter().zip(pb).filter(|(x, y)| x != y).count();
                assert!(
                    differ > 8,
                    "{a:?} and {b:?} look alike ({differ} pixels apart)"
                );
            }
        }
    }

    #[test]
    fn the_evil_laugh_works_the_jaw() {
        let open = |age: u64| pose_at(&Moment::still(Mood::Pleased, age)).jaw;
        let jaws: Vec<f32> = (40..64).map(open).collect();
        let (low, high) = jaws
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), &j| (lo.min(j), hi.max(j)));
        assert!(high - low > 0.2, "ha, ha, ha: {low} to {high}");
        assert!(open(160) < 0.15, "then a smirk");
        // Speaking opens the jaw on vowels, whatever the mood.
        let mut moment = Moment::still(Mood::Concerned, 120);
        moment.voice = Some(Voice {
            open: 1.0,
            wide: 0.7,
            presence: 1.0,
        });
        assert!(pose_at(&moment).jaw > 0.3);
    }

    #[test]
    fn the_bands_darken_the_bone_and_a_change_of_mood_tears_it() {
        let mut moment = Moment::still(Mood::Idle, 0);
        moment.tick = 3;
        let glitch = glitch_at(moment.tick, 0.0, false);
        assert!(glitch.tear.is_none());
        let (center, half, depth) = glitch.bands[0];
        assert!(
            center < 0.0 && half > glitch.bands[1].1,
            "the wide band is left of center"
        );
        assert!(depth > 0.3);
        let skull = scene(&moment);
        let sum = |x0: f32| -> u32 {
            (-20..20)
                .map(|j| brightness(at(&skull, x0, -0.45 + j as f32 * 0.02)))
                .sum()
        };
        assert!(
            sum(center) < sum(center + 0.25),
            "the band is darker than beside it"
        );

        moment.previous = Some((Mood::Thinking, 200));
        moment.age = 2;
        assert!(glitch_at(moment.tick, 0.0, true).tear.is_some());
    }
}
