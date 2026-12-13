//! The neon sign, behind `--neon`. A face bent from glass tubes and hung on a
//! brick wall at night: a pink outline, blue features, and the light they throw
//! on the bricks. A sign does not move. It changes which of its tubes are lit.

use std::f32::consts::TAU;

use crate::face::{Moment, arc, blink, hash, length, lerp, smooth, smoothstep, wander};
use crate::mood::Mood;
use crate::theme::{self, Palette, Rgb};

/// The sign keeps its own colors, whatever the theme. Lines are pale pink.
pub const PALETTE: Palette = Palette {
    field: (0, 0, 0),
    mass: (0x3A, 0x14, 0x2A),
    ink: (0xFF, 0xC4, 0xDE),
    alert: (0xB3, 0x2A, 0x3A),
};

/// Each gas, and the near-white middle of its tube.
const PINK: Rgb = (0xFF, 0x2E, 0x88);
const PINK_CORE: Rgb = (0xFF, 0xD8, 0xEA);
const BLUE: Rgb = (0x2E, 0xC8, 0xFF);
const BLUE_CORE: Rgb = (0xDC, 0xF8, 0xFF);
const RED: Rgb = (0xFF, 0x2A, 0x1C);
const RED_CORE: Rgb = (0xFF, 0xD2, 0xC4);
/// A tube with no current in it, and the black paint that blocks a stretch out.
const GLASS: Rgb = (0x30, 0x24, 0x2C);
const PAINT: Rgb = (0x0A, 0x07, 0x09);

/// Frames to ease the light from one mood into the next.
const BLEND: f32 = 14.0;
/// The outline's radius, and where it is painted out where the tube bends back.
const OUTLINE: f32 = 0.9;
const BLOCKOUT: f32 = 2.28;
const EYE_X: f32 = 0.3;
const EYE_Y: f32 = -0.1;
const MOUTH_Y: f32 = 0.42;
/// How far the light reaches across the wall, in head radii.
const SPILL: f32 = 0.32;
/// The sign against the space the layout gives a head, so the bulb on top fits.
const FIT: f32 = 0.87;

/// Which tubes make the eyes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Eyes {
    Dots,
    Wide,
    Narrow,
    /// Bent up, laughing.
    Arches,
    /// Bent down, asleep.
    Shut,
}

/// Which tube makes the mouth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mouth {
    Smile,
    Grin,
    Flat,
    Oh,
    Wave,
    Zigzag,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Brows {
    None,
    Worried,
    Angry,
}

/// The tubes a mood lights. These switch, they do not blend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Look {
    eyes: Eyes,
    mouth: Mouth,
    brows: Brows,
    /// Two strokes on each cheek.
    blush: bool,
    /// Three bubbles off the top right, lit one after another.
    thought: bool,
}

const LOOK: Look = Look {
    eyes: Eyes::Dots,
    mouth: Mouth::Smile,
    brows: Brows::None,
    blush: false,
    thought: false,
};

/// How the sign is lit. Every field blends, so one mood can ease into the next.
#[derive(Clone, Copy, Debug)]
struct Pose {
    /// The whole sign. Past 1 is overdriven, hot to the core.
    power: f32,
    outline: f32,
    features: f32,
    /// The bulb on top.
    bulb: f32,
    look_x: f32,
    look_y: f32,
    /// How big the eyes are bent.
    size: f32,
    /// 1 turns every tube red.
    red: f32,
    /// 1 runs lights around the outline, like a marquee.
    chase: f32,
    /// How much the current wavers from frame to frame.
    buzz: f32,
    /// How often a stretch of the outline fails for a moment.
    fail: f32,
    /// The sign rattling on its hooks, in head radii.
    shake: f32,
    /// 1 when the eyes drift around the room.
    wander: f32,
}

const BASE: Pose = Pose {
    power: 1.0,
    outline: 1.0,
    features: 1.0,
    bulb: 0.75,
    look_x: 0.0,
    look_y: 0.0,
    size: 1.0,
    red: 0.0,
    chase: 0.0,
    buzz: 0.0,
    fail: 1.0,
    shake: 0.0,
    wander: 1.0,
};

impl Pose {
    fn mix(a: &Self, b: &Self, t: f32) -> Self {
        let m = |x: f32, y: f32| lerp(x, y, t);
        Self {
            power: m(a.power, b.power),
            outline: m(a.outline, b.outline),
            features: m(a.features, b.features),
            bulb: m(a.bulb, b.bulb),
            look_x: m(a.look_x, b.look_x),
            look_y: m(a.look_y, b.look_y),
            size: m(a.size, b.size),
            red: m(a.red, b.red),
            chase: m(a.chase, b.chase),
            buzz: m(a.buzz, b.buzz),
            fail: m(a.fail, b.fail),
            shake: m(a.shake, b.shake),
            wander: m(a.wander, b.wander),
        }
    }
}

/// Each mood as a sign would show it. `age` is frames in the mood, `tick` frames since start.
fn pose_of(mood: Mood, age: u64, tick: u64) -> (Look, Pose) {
    let a = age as f32;
    let t = tick as f32;
    let mut look = LOOK;
    let mut p = BASE;
    match mood {
        Mood::Idle => {}
        Mood::Attentive => {
            look.eyes = Eyes::Wide;
            p.power = 1.12;
            p.bulb = 1.0;
            p.size = 1.1;
            p.fail = 0.0;
            p.wander = 0.3;
        }
        Mood::Thinking => {
            look.mouth = Mouth::Flat;
            look.thought = true;
            let side = if hash(tick / 360 + 77) < 0.5 {
                -1.0
            } else {
                1.0
            };
            p.look_x = 0.06 * side;
            p.look_y = -0.05;
            p.bulb = 0.55 + 0.45 * (t * 0.07).sin().abs();
            p.wander = 0.0;
        }
        Mood::Working => {
            look.mouth = Mouth::Flat;
            p.chase = 1.0;
            p.look_x = 0.06 * (t * 0.045).sin();
            p.look_y = 0.05;
            p.bulb = if (tick / 12).is_multiple_of(2) {
                1.0
            } else {
                0.35
            };
            p.fail = 0.0;
            p.wander = 0.0;
        }
        Mood::Pleased => {
            look.eyes = Eyes::Arches;
            look.mouth = Mouth::Grin;
            look.blush = true;
            p.bulb = 1.0;
            p.wander = 0.0;
            // The whole sign flashes twice, the way a bar sign says "open".
            if (5..10).contains(&age) || (15..20).contains(&age) {
                p.power = 0.0;
            }
        }
        Mood::Surprised => {
            look.eyes = Eyes::Wide;
            look.mouth = Mouth::Oh;
            p.size = 1.3;
            p.power = 1.0 + 0.7 * (-a / 20.0).exp();
            p.bulb = 1.0;
            p.shake = 0.014 * (-a / 14.0).exp() * (a * 1.4).sin();
            p.wander = 0.0;
        }
        Mood::Concerned => {
            look.eyes = Eyes::Narrow;
            look.mouth = Mouth::Wave;
            look.brows = Brows::Worried;
            p.look_y = 0.04;
            p.outline = 0.78;
            p.bulb = 0.3;
            p.buzz = 0.35;
            p.wander = 0.2;
        }
        Mood::Alert => {
            look.eyes = Eyes::Narrow;
            look.mouth = Mouth::Zigzag;
            look.brows = Brows::Angry;
            p.red = 1.0;
            p.buzz = 1.0;
            p.bulb = if (tick / 8).is_multiple_of(2) {
                1.0
            } else {
                0.0
            };
            p.shake = 0.007 * (hash(tick / 2 + 300) - 0.5);
            p.fail = 0.0;
            p.wander = 0.0;
        }
        Mood::Asleep => {
            look.eyes = Eyes::Shut;
            look.mouth = Mouth::Flat;
            p.outline = 0.32;
            p.features = 0.38;
            p.bulb = 0.0;
            p.fail = 0.0;
            p.wander = 0.0;
        }
    }
    (look, p)
}

/// A tube switched on: dark for a moment, then a stutter as the gas catches.
fn ignite(age: u64, tick: u64) -> f32 {
    match age {
        0..3 => 0.0,
        3..16 => {
            let catching = (age - 3) as f32 / 13.0;
            if hash(tick / 2 + 4_000) < 0.2 + catching {
                1.0
            } else {
                0.12
            }
        }
        _ => 1.0,
    }
}

/// The light on each group of tubes for this frame.
#[derive(Clone, Copy, Debug)]
struct Lit {
    eyes: f32,
    mouth: f32,
    brows: f32,
    blush: f32,
}

fn pose_at(moment: &Moment) -> (Look, Pose, Lit) {
    let (look, now) = pose_of(moment.mood, moment.age, moment.tick);
    let mut lit = Lit {
        eyes: 1.0,
        mouth: 1.0,
        brows: 1.0,
        blush: 1.0,
    };
    let mut pose = match moment.previous {
        Some((before, held)) => {
            let (was, then) = pose_of(before, held + moment.age, moment.tick);
            // A tube the new mood shares stays lit. The others catch one by one.
            let catch = ignite(moment.age, moment.tick);
            if was.eyes != look.eyes {
                lit.eyes = catch;
            }
            if was.mouth != look.mouth {
                lit.mouth = catch;
            }
            if was.brows != look.brows {
                lit.brows = catch;
            }
            if was.blush != look.blush {
                lit.blush = catch;
            }
            if (moment.age as f32) < BLEND {
                Pose::mix(&then, &now, smooth(moment.age as f32 / BLEND))
            } else {
                now
            }
        }
        None => now,
    };
    let (wx, wy) = wander(moment.tick);
    pose.look_x += wx * 0.5 * pose.wander;
    pose.look_y += wy * 0.5 * pose.wander;
    // A new line: a look down at it.
    if let Some(ms) = moment.line_ms {
        let look = crate::face::bump(ms as f32, 60.0, 180.0, 560.0, 900.0);
        pose.look_y = lerp(pose.look_y, 0.05, look);
    }
    // A blink is the eyes switched off for a few frames.
    let round = matches!(look.eyes, Eyes::Dots | Eyes::Wide | Eyes::Narrow);
    if round && blink(moment.tick) > 0.5 {
        lit.eyes = 0.0;
    }
    (look, pose, lit)
}

/// A frame of the sign, sized and placed on the screen.
pub struct Scene {
    look: Look,
    pose: Pose,
    lit: Lit,
    tick: u64,
    /// While a line is said: how open the mouth is, and how wide.
    lips: Option<(f32, f32)>,
    /// Head center, in half-block pixels.
    cx: f32,
    cy: f32,
    /// Head radius, in columns.
    radius: f32,
    /// A half-block pixel's height over its width.
    tall: f32,
    /// No glow and no wall, for a screen with a few flat colors.
    plain: bool,
    /// The whole sign's current this frame, after the waver.
    current: f32,
}

/// One tube at one pixel: distance from its middle line, its gas, and its light.
#[derive(Clone, Copy)]
struct Tube {
    d: f32,
    gas: Rgb,
    core: Rgb,
    lit: f32,
    /// The light it throws, which fades off softly where a stretch goes dark.
    glow: f32,
    painted: bool,
}

impl Scene {
    #[must_use]
    pub fn new(moment: &Moment, cx: f32, cy: f32, radius: f32) -> Self {
        let (look, pose, lit) = pose_at(moment);
        let lips = moment
            .voice
            .filter(|voice| voice.presence > 0.01)
            .map(|voice| (voice.open * voice.presence, voice.wide));
        // The current catches now and then, more often the more it buzzes.
        let step = moment.tick / 3;
        let waver = if hash(step + 9_000) < 0.15 + 0.35 * pose.buzz {
            hash(step + 19_000) - 0.5
        } else {
            0.0
        };
        let current = pose.power * (1.0 + pose.buzz * 0.6 * waver);
        Self {
            look,
            pose,
            lit,
            tick: moment.tick,
            lips,
            cx,
            cy,
            radius: (radius * FIT).max(1.0),
            tall: 1.0,
            plain: false,
            current,
        }
    }

    /// For cells that are not twice as tall as they are wide.
    #[must_use]
    pub fn cells(mut self, tall: f32) -> Self {
        self.tall = tall.clamp(0.5, 2.0);
        self
    }

    /// For a screen with a few flat colors: the tubes alone, no glow, no wall.
    #[must_use]
    pub fn plain(mut self) -> Self {
        self.plain = true;
        self
    }

    /// The pixels this frame may paint, light on the wall included: x0, y0, x1, y1.
    #[must_use]
    pub fn bounds(&self) -> (i32, i32, i32, i32) {
        let cx = self.cx + self.pose.shake * self.radius;
        let across = self.radius * (1.25 + SPILL);
        let up = self.radius * (1.25 + SPILL) / self.tall;
        let down = self.radius * (OUTLINE + SPILL + 0.05) / self.tall;
        (
            (cx - across).floor() as i32,
            (self.cy - up).floor() as i32,
            (cx + across).ceil() as i32,
            (self.cy + down).ceil() as i32,
        )
    }

    /// The color of the half-block pixel at `x`, `y`. Black is the field.
    #[must_use]
    pub fn color(&self, x: i32, y: i32) -> Rgb {
        // The wall stays put. The sign may rattle in front of it.
        let wx = (x as f32 + 0.5 - self.cx) / self.radius;
        let wy = (y as f32 + 0.5 - self.cy) * self.tall / self.radius;
        let (px, py) = (wx - self.pose.shake, wy);
        let pixel = 0.5 * (1.0 + self.tall) / self.radius;
        let half = 0.032_f32.max(pixel * 0.7);

        let mut bloom = [0.0_f32; 3];
        let mut wash = [0.0_f32; 3];
        let mut top: Option<(f32, Tube)> = None;
        self.tubes(px, py, &mut |tube: Tube| {
            let out = (tube.d - half).max(0.0);
            if out > SPILL + 0.05 && tube.d > half + pixel {
                return;
            }
            // A painted stretch is short. The glass on each side still lights the wall.
            let light = tube.glow;
            if light > 0.0 {
                let near = 0.5 * light * (-out * 20.0).exp();
                let far = light * spill(out);
                for (i, channel) in channels(tube.gas).iter().enumerate() {
                    bloom[i] += channel * near;
                    wash[i] += channel * far;
                }
            }
            let cover = (0.5 - (tube.d - half) / pixel).clamp(0.0, 1.0);
            if cover > top.map_or(0.0, |(c, _)| c) {
                top = Some((cover, tube));
            }
        });

        let mut color = [0.0_f32; 3];
        if !self.plain {
            let albedo = brick(wx, wy, x, y, self.radius, self.tall);
            for i in 0..3 {
                color[i] = bloom[i] + wash[i] * albedo * 0.5;
            }
        }
        let mut rgb = to_rgb(color);
        if let Some((cover, tube)) = top {
            let glass = if self.plain { PALETTE.field } else { GLASS };
            let face = if tube.painted {
                if self.plain { PALETTE.field } else { PAINT }
            } else if tube.lit <= 0.02 {
                glass
            } else if self.plain {
                // Each gas in one flat color: pink reads red, blue reads white.
                tube.gas
            } else {
                let hot =
                    (0.3 + 0.35 * tube.lit.min(1.0) + 0.5 * (tube.lit - 1.0).max(0.0)).min(1.0);
                let lit = theme::mix(tube.gas, tube.core, hot);
                theme::mix(glass, lit, tube.lit.min(1.0))
            };
            rgb = theme::mix(rgb, face, cover);
        }
        rgb
    }

    /// Every tube on the sign, as seen from one pixel.
    fn tubes(&self, px: f32, py: f32, each: &mut impl FnMut(Tube)) {
        let pose = &self.pose;
        let red = pose.red;
        let gas =
            |gas: Rgb, core: Rgb| (theme::mix(gas, RED, red), theme::mix(core, RED_CORE, red));
        let (pink, pink_core) = gas(PINK, PINK_CORE);
        let (blue, blue_core) = gas(BLUE, BLUE_CORE);
        let current = self.current.max(0.0);
        let features = current * pose.features;
        let tube = |d: f32, (gas, core): (Rgb, Rgb), lit: f32| Tube {
            d,
            gas,
            core,
            lit,
            glow: lit,
            painted: false,
        };

        // The outline, painted out where the tube bends back behind the sign.
        let angle = py.atan2(px).rem_euclid(TAU);
        let mut outline = tube(
            (length(px, py) - OUTLINE).abs(),
            (pink, pink_core),
            current * pose.outline * self.along(angle, false),
        );
        outline.glow = current * pose.outline * self.along(angle, true);
        outline.painted = (angle - BLOCKOUT).abs() < 0.07;
        each(outline);

        // The bulb on its stalk.
        let stalk = segment(px, py, (0.0, -OUTLINE), (0.0, -1.05));
        each(tube(stalk, (pink, pink_core), current * pose.outline));
        let bulb = (length(px, py + 1.12) - 0.03).max(0.0);
        each(tube(bulb, (blue, blue_core), current * pose.bulb));

        // The eyes.
        let lit = features * self.lit.eyes;
        for side in [-1.0_f32, 1.0] {
            let ex = px - side * EYE_X - pose.look_x;
            let ey = py - EYE_Y - pose.look_y;
            let size = pose.size;
            let d = match self.look.eyes {
                Eyes::Dots => (length(ex, ey) - 0.05 * size).max(0.0),
                Eyes::Wide => (length(ex, ey) - 0.1 * size).abs(),
                Eyes::Narrow => (length(ex, ey) - 0.035 * size).max(0.0),
                Eyes::Arches => arc(ex, ey - 0.05, 1.05, 0.1, 0.0),
                Eyes::Shut => arc(ex, -(ey + 0.07), 0.95, 0.11, 0.0),
            };
            each(tube(d, (blue, blue_core), lit));

            // Brows, in pink, over the eyes.
            if self.look.brows != Brows::None {
                let lean = if self.look.brows == Brows::Worried {
                    -1.0
                } else {
                    1.0
                };
                let (inner, outer) = (0.15, 0.44);
                let d = segment(
                    px * side,
                    py,
                    (inner, EYE_Y - 0.25 + lean * 0.05),
                    (outer, EYE_Y - 0.25 - lean * 0.03),
                );
                each(tube(d, (pink, pink_core), features * self.lit.brows));
            }
            // A blush: two strokes on each cheek.
            if self.look.blush {
                let lit = features * self.lit.blush;
                for k in [0.0_f32, 0.08] {
                    let x = 0.5 + k;
                    let d = segment(px * side, py, (x, 0.08), (x - 0.05, 0.2));
                    each(tube(d, (pink, pink_core), lit));
                }
            }
        }

        // The mouth. While a line is said, two lips part around the vowels.
        let mouth = match self.lips {
            Some((open, wide)) => {
                let rx = 0.15 + 0.07 * wide;
                let ry = 0.012 + 0.1 * open;
                ring(px, py - MOUTH_Y - 0.4 * ry, rx, ry)
            }
            None => self.mouth(px, py),
        };
        let lit = features
            * if self.lips.is_some() {
                1.0
            } else {
                self.lit.mouth
            };
        each(tube(mouth, (blue, blue_core), lit));

        // A thought rises off the top right, a bubble at a time.
        if self.look.thought {
            let step = (self.tick / 18) % 5;
            for (k, (x, y, r)) in [
                (0.78, -0.86, 0.025),
                (0.9, -1.0, 0.04),
                (1.04, -1.17, 0.055),
            ]
            .into_iter()
            .enumerate()
            {
                let on = if step as usize > k { 1.0 } else { 0.05 };
                let d = (length(px - x, py - y) - r).abs();
                each(tube(d, (blue, blue_core), features * on));
            }
        }
    }

    fn mouth(&self, px: f32, py: f32) -> f32 {
        let y = py - MOUTH_Y;
        match self.look.mouth {
            Mouth::Smile => arc(px, -(y + 0.22), 0.72, 0.24, 0.0),
            Mouth::Grin => {
                let (r, half, center) = (0.27, 0.95_f32, -0.25);
                let bowl = arc(px, -(y - center), half, r, 0.0);
                let (s, c) = half.sin_cos();
                let lid = segment(px, y, (-r * s, center + r * c), (r * s, center + r * c));
                bowl.min(lid)
            }
            Mouth::Flat => segment(px, y, (-0.15, 0.0), (0.15, 0.0)),
            Mouth::Oh => ring(px, y, 0.07, 0.09),
            Mouth::Wave => {
                let x = px.clamp(-0.2, 0.2);
                let wave = |x: f32| 0.03 * (x * TAU / 0.2).sin();
                let slope = 0.03 * TAU / 0.2 * (x * TAU / 0.2).cos();
                let off = length(px - x, y - wave(x));
                if px.abs() > 0.2 {
                    off
                } else {
                    (y - wave(x)).abs() / (1.0 + slope * slope).sqrt()
                }
            }
            Mouth::Zigzag => {
                let points: Vec<(f32, f32)> = (0..9)
                    .map(|k| {
                        let x = -0.22 + k as f32 * 0.055;
                        (x, if k % 2 == 0 { -0.04 } else { 0.04 })
                    })
                    .collect();
                points
                    .windows(2)
                    .map(|pair| segment(px, y, pair[0], pair[1]))
                    .fold(f32::MAX, f32::min)
            }
        }
    }

    /// The outline's light at `angle`: running lights while it works, and now
    /// and then a stretch that fails and stutters back.
    /// `soft` is for the light on the wall, which fades off past a dark stretch's ends.
    fn along(&self, angle: f32, soft: bool) -> f32 {
        let pose = &self.pose;
        let t = self.tick as f32;
        let mut light = 1.0;
        if pose.chase > 0.01 {
            // Marquee lights step from bulb to bulb; they do not glide.
            let t = (t / 6.0).floor() * 6.0;
            let phase = (angle / TAU * 4.0 - t * 0.02).rem_euclid(1.0);
            let run = (-((phase - 0.5) / 0.08).powi(2)).exp();
            light = lerp(light, 0.55 + 0.9 * run, pose.chase);
        }
        if pose.fail > 0.01 {
            let slot = self.tick / 100;
            let within = self.tick % 100;
            let failing = hash(slot * 7 + 3) < 0.3 * pose.fail && within < 24;
            if failing && hash(self.tick + 70_000) < 0.55 {
                let stretch = if soft {
                    smoothstep(4.95, 5.45, angle) * (1.0 - smoothstep(5.65, 6.15, angle))
                } else if (5.2..5.9).contains(&angle) {
                    1.0
                } else {
                    0.0
                };
                light *= 1.0 - 0.92 * stretch;
            }
        }
        light
    }
}

/// How much light a tube throws on the wall at `out` radii, gone by `SPILL`.
fn spill(out: f32) -> f32 {
    let edge = (-SPILL * 5.0).exp();
    (((-out * 5.0).exp() - edge) / (1.0 - edge)).max(0.0) * smoothstep(SPILL, SPILL * 0.6, out)
}

/// How much light the wall gives back at a pixel: bricks in a running bond, a
/// little grain in each, and dark mortar between them.
fn brick(wx: f32, wy: f32, x: i32, y: i32, radius: f32, tall: f32) -> f32 {
    const HIGH: f32 = 0.13;
    const WIDE: f32 = 0.34;
    let row = (wy / HIGH).floor();
    let shift = if row.rem_euclid(2.0) > 0.5 {
        WIDE / 2.0
    } else {
        0.0
    };
    let col = ((wx + shift) / WIDE).floor();
    let fx = wx + shift - col * WIDE;
    let fy = wy - row * HIGH;
    if fx < 1.0 / radius || fy < tall / radius {
        return 0.12;
    }
    let seed = (row as i64 * 131 + col as i64 * 7 + 10_000) as u64;
    let grain = hash((x as i64 * 92_821 + y as i64 * 68_917 + 1_000_000) as u64);
    (0.55 + 0.35 * hash(seed)) * (0.85 + 0.15 * grain)
}

/// Distance to the line of an ellipse, traced in short segments. The usual
/// estimate is far off beside a thin one, and that throws light across the wall.
fn ring(px: f32, py: f32, rx: f32, ry: f32) -> f32 {
    const STEPS: usize = 24;
    // Far off, a nearer bound will do: past the wall's light, no tube shows.
    let box_out = (px.abs() - rx).max(py.abs() - ry);
    if box_out > 0.5 {
        return box_out;
    }
    let point = |k: usize| {
        let a = k as f32 / STEPS as f32 * TAU;
        (rx * a.cos(), ry * a.sin())
    };
    (0..STEPS)
        .map(|k| segment(px, py, point(k), point(k + 1)))
        .fold(f32::MAX, f32::min)
}

fn segment(px: f32, py: f32, (ax, ay): (f32, f32), (bx, by): (f32, f32)) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    length(px - ax - t * dx, py - ay - t * dy)
}

fn channels((r, g, b): Rgb) -> [f32; 3] {
    [f32::from(r), f32::from(g), f32::from(b)]
}

fn to_rgb([r, g, b]: [f32; 3]) -> Rgb {
    let c = |v: f32| v.round().clamp(0.0, 255.0) as u8;
    (c(r), c(g), c(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::face::Voice;

    const R: f32 = 30.0;

    fn scene(moment: &Moment) -> Scene {
        Scene::new(moment, 0.0, 0.0, R / FIT)
    }

    /// The pixel at head-space `(x, y)`, in radii.
    fn at(scene: &Scene, x: f32, y: f32) -> Rgb {
        scene.color((x * R) as i32, (y * R) as i32)
    }

    fn brightness(rgb: Rgb) -> u32 {
        u32::from(rgb.0) + u32::from(rgb.1) + u32::from(rgb.2)
    }

    /// The pixels over the eyes and the mouth: the tubes a mood switches.
    fn features(scene: &Scene) -> Vec<Rgb> {
        let mut probe = Vec::new();
        for j in -18..18 {
            for i in -14..14 {
                probe.push(scene.color(i, j));
            }
        }
        probe
    }

    fn lit(probe: &[Rgb]) -> usize {
        probe.iter().filter(|rgb| brightness(**rgb) > 300).count()
    }

    #[test]
    fn it_is_a_pink_outline_with_blue_eyes_lighting_a_brick_wall() {
        let sign = scene(&Moment::still(Mood::Idle, 120));
        let rim = at(&sign, OUTLINE, 0.0);
        assert!(
            rim.0 > 200 && rim.0 > rim.2 && rim.2 > rim.1,
            "pink: {rim:?}"
        );
        let eye = at(&sign, EYE_X, EYE_Y);
        assert!(eye.2 > 200 && eye.2 > eye.0, "blue: {eye:?}");
        // Just past the outline, the light falls on the wall, brick and mortar.
        let wall: Vec<u32> = (0..12)
            .map(|k| brightness(at(&sign, 1.02, -0.3 + k as f32 * 0.025)))
            .collect();
        let (low, high) = (wall.iter().min().unwrap(), wall.iter().max().unwrap());
        assert!(
            *high > 30 && high - low > 10,
            "lit brick and dark mortar: {wall:?}"
        );
        assert_eq!(at(&sign, 1.6, 0.6), (0, 0, 0), "the night is black");
    }

    #[test]
    fn each_mood_lights_different_tubes() {
        let frames: Vec<(Mood, Vec<Rgb>)> = Mood::ALL
            .iter()
            .map(|&mood| (mood, features(&scene(&Moment::still(mood, 140)))))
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
    fn a_new_mood_switches_its_tubes_on_with_a_stutter() {
        let mut moment = Moment::still(Mood::Pleased, 1);
        moment.previous = Some((Mood::Idle, 400));
        moment.tick = 401;
        let switching = lit(&features(&scene(&moment)));
        moment.age = 60;
        moment.tick = 460;
        let settled = lit(&features(&scene(&moment)));
        assert!(
            switching * 2 < settled,
            "dark first: {switching} then {settled}"
        );

        let caught: Vec<f32> = (3..16).map(|age| ignite(age, 500 + age)).collect();
        assert!(
            caught.contains(&1.0) && caught.iter().any(|&c| c < 1.0),
            "{caught:?}"
        );
        assert_eq!(ignite(30, 530), 1.0);
    }

    #[test]
    fn working_runs_lights_around_the_outline() {
        let ring = |tick: u64| -> Vec<u32> {
            let mut moment = Moment::still(Mood::Working, tick);
            moment.tick = tick;
            let sign = scene(&moment);
            (0..24)
                .map(|k| {
                    let a = k as f32 / 24.0 * TAU;
                    brightness(at(&sign, OUTLINE * a.cos(), OUTLINE * a.sin()))
                })
                .collect()
        };
        let (now, later) = (ring(300), ring(310));
        assert_ne!(now, later, "the lights run");
        let spread = now.iter().max().unwrap() - now.iter().min().unwrap();
        assert!(spread > 100, "some stretches brighter than others: {now:?}");
    }

    #[test]
    fn alert_turns_every_tube_red() {
        let sign = scene(&Moment::still(Mood::Alert, 120));
        for (x, y) in [(OUTLINE, 0.0), (EYE_X, EYE_Y)] {
            let (r, g, b) = at(&sign, x, y);
            assert!(r > g && r > b, "({x}, {y}) is ({r}, {g}, {b})");
        }
    }

    #[test]
    fn speaking_parts_the_lips() {
        let mut moment = Moment::still(Mood::Idle, 120);
        // Stretches of lit tube straight down through the middle of the mouth.
        let mouth = |moment: &Moment| -> usize {
            let sign = scene(moment);
            let lit: Vec<bool> = (8..22).map(|y| sign.color(0, y).2 > 200).collect();
            lit.windows(2).filter(|pair| pair[1] && !pair[0]).count() + usize::from(lit[0])
        };
        moment.voice = Some(Voice {
            open: 0.0,
            wide: 0.5,
            presence: 1.0,
        });
        let shut = mouth(&moment);
        moment.voice = Some(Voice {
            open: 1.0,
            wide: 0.5,
            presence: 1.0,
        });
        let open = mouth(&moment);
        assert_eq!((shut, open), (1, 2), "one line, then two lips apart");
    }
}
