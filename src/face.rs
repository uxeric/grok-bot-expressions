//! One wide head, two block eyes, a mouth one pixel tall. Moods are poses of it.

use crate::mood::Mood;
use crate::theme::{self, Palette, Rgb};

/// Canonical pixels. The screen scales this by an integer and draws it in half-blocks.
pub const CANON_W: i32 = 96;
pub const CANON_H: i32 = 56;

const HEAD_CX: f32 = 48.0;
const HEAD_CY: f32 = 27.0;
const HEAD_RX: f32 = 44.0;
const HEAD_RY: f32 = 22.0;
const LEFT_CX: f32 = 33.0;
const RIGHT_CX: f32 = 63.0;
const EYE_CY: f32 = 25.0;
const MOUTH_CY: f32 = 42.0;

#[derive(Clone, Copy)]
enum EyeKind {
    /// A black opening with a pupil.
    Open,
    /// The upper rim of the eye, the pleased pose.
    Arc,
    /// A thin ink line, asleep or mid-blink.
    Shut,
}

struct Pose {
    eye_rx: f32,
    eye_ry: f32,
    kind: EyeKind,
    pupil: Option<Pupil>,
    brows: bool,
    mouth_ry: f32,
    /// 1 is full brightness. Asleep breathes below that.
    dim: f32,
}

struct Pupil {
    ox: f32,
    oy: f32,
    r: f32,
}

/// The color of one canonical pixel. Black is the field, and the blitter leaves it unpainted.
#[must_use]
pub fn pixel(
    x: i32,
    y: i32,
    mood: Mood,
    mood_age: u64,
    tick: u64,
    speaking: bool,
    palette: Palette,
) -> Rgb {
    let pose = pose(mood, mood_age, tick, speaking);
    let sample = sample(x as f32 + 0.5, y as f32 + 0.5, &pose);
    match sample {
        Sample::Field => palette.field,
        Sample::Mass => theme::mix(palette.field, palette.mass, pose.dim),
        Sample::Ink => theme::mix(palette.field, palette.ink, pose.dim),
    }
}

/// How far the alert rim has risen, from 0 to 1. It holds at 1.
#[must_use]
pub fn alert_rise(mood: Mood, mood_age: u64) -> f32 {
    if mood == Mood::Alert {
        (mood_age as f32 / 24.0).min(1.0)
    } else {
        0.0
    }
}

enum Sample {
    Field,
    Mass,
    Ink,
}

fn pose(mood: Mood, age: u64, tick: u64, speaking: bool) -> Pose {
    let mut pose = match mood {
        Mood::Idle => open(
            14.0,
            6.4,
            Pupil {
                ox: 0.0,
                oy: 1.2,
                r: 3.1,
            },
        ),
        Mood::Attentive => {
            let t = ease(age, 12);
            open(
                14.0,
                6.6,
                Pupil {
                    ox: 0.0,
                    oy: 1.2 * (1.0 - t),
                    r: 3.1 + t * 1.7,
                },
            )
        }
        Mood::Thinking => {
            let t = ease(age, 18);
            open(
                13.5,
                6.2,
                Pupil {
                    ox: 0.0,
                    oy: 1.0 - t * 3.6,
                    r: 3.0,
                },
            )
        }
        Mood::Working => {
            let ox = (age as f32 / 8.0).sin() * 5.5;
            open(
                14.0,
                2.5,
                Pupil {
                    ox,
                    oy: 0.0,
                    r: 1.7,
                },
            )
        }
        Mood::Pleased => Pose {
            eye_rx: 13.0,
            eye_ry: 6.5,
            kind: EyeKind::Arc,
            pupil: None,
            brows: false,
            mouth_ry: 1.6,
            dim: 1.0,
        },
        Mood::Surprised => open(
            10.5,
            10.5,
            Pupil {
                ox: 0.0,
                oy: 0.0,
                r: 2.6,
            },
        ),
        Mood::Concerned => {
            let mut pose = open(
                13.0,
                5.6,
                Pupil {
                    ox: 0.0,
                    oy: 1.4,
                    r: 2.8,
                },
            );
            pose.brows = true;
            pose
        }
        Mood::Alert => open(
            14.5,
            7.4,
            Pupil {
                ox: 0.0,
                oy: 0.0,
                r: 3.4,
            },
        ),
        Mood::Asleep => {
            let breath = (age as f32 / 28.0).sin();
            Pose {
                eye_rx: 13.0,
                eye_ry: 1.15,
                kind: EyeKind::Shut,
                pupil: None,
                brows: false,
                mouth_ry: 0.7,
                dim: 0.38 + (breath * 0.5 + 0.5) * 0.18,
            }
        }
    };
    if mood == Mood::Idle && blinking(age) {
        pose.kind = EyeKind::Shut;
        pose.eye_ry = 1.15;
        pose.pupil = None;
    }
    if speaking {
        let wave = (tick as f32 / 20.0) * std::f32::consts::TAU;
        pose.mouth_ry = 0.8 + wave.sin().max(0.0) * 2.8;
    }
    pose
}

fn open(eye_rx: f32, eye_ry: f32, pupil: Pupil) -> Pose {
    Pose {
        eye_rx,
        eye_ry,
        kind: EyeKind::Open,
        pupil: Some(pupil),
        brows: false,
        mouth_ry: 0.85,
        dim: 1.0,
    }
}

fn ease(age: u64, over: u64) -> f32 {
    (age as f32 / over as f32).min(1.0)
}

/// A blink about every five seconds, held for a short beat, never on the first moments.
fn blinking(age: u64) -> bool {
    let t = age % 300;
    (40..52).contains(&t)
}

fn sample(x: f32, y: f32, pose: &Pose) -> Sample {
    if let Some(eye) = eye_sample(x, y, LEFT_CX, pose).or_else(|| eye_sample(x, y, RIGHT_CX, pose))
    {
        return eye;
    }
    if pose.brows
        && (on_brow(x, y, 22.0, 16.0, 40.0, 13.0) || on_brow(x, y, 56.0, 13.0, 74.0, 16.0))
    {
        return Sample::Ink;
    }
    if in_ellipse(x, y, HEAD_CX, MOUTH_CY, 7.0, pose.mouth_ry) {
        return Sample::Ink;
    }
    if in_superellipse(x, y, HEAD_CX, HEAD_CY, HEAD_RX, HEAD_RY, 2.6) {
        return Sample::Mass;
    }
    Sample::Field
}

fn eye_sample(x: f32, y: f32, cx: f32, pose: &Pose) -> Option<Sample> {
    match pose.kind {
        EyeKind::Shut => {
            in_ellipse(x, y, cx, EYE_CY, pose.eye_rx, pose.eye_ry).then_some(Sample::Ink)
        }
        EyeKind::Arc => {
            // The top few pixels of the eye: a shallow lid, thick in the middle.
            let crown = EYE_CY - pose.eye_ry;
            let lid = in_ellipse(x, y, cx, EYE_CY, pose.eye_rx, pose.eye_ry) && y <= crown + 3.4;
            lid.then_some(Sample::Ink)
        }
        EyeKind::Open => {
            if !in_ellipse(x, y, cx, EYE_CY, pose.eye_rx, pose.eye_ry) {
                return None;
            }
            if let Some(pupil) = &pose.pupil
                && in_ellipse(
                    x,
                    y,
                    cx + pupil.ox,
                    EYE_CY + pupil.oy,
                    pupil.r,
                    pupil.r * 1.15,
                )
            {
                return Some(Sample::Ink);
            }
            Some(Sample::Field)
        }
    }
}

fn on_brow(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> bool {
    dist_to_segment(x, y, x0, y0, x1, y1) <= 1.7
}

fn in_ellipse(x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> bool {
    ellipse_parts(x, y, cx, cy, rx, ry).2 <= 1.0
}

fn ellipse_parts(x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> (f32, f32, f32) {
    let nx = (x - cx) / rx.max(0.4);
    let ny = (y - cy) / ry.max(0.4);
    (nx, ny, nx * nx + ny * ny)
}

fn in_superellipse(x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32, n: f32) -> bool {
    let ax = ((x - cx) / rx).abs();
    let ay = ((y - cy) / ry).abs();
    ax.powf(n) + ay.powf(n) <= 1.0
}

fn dist_to_segment(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len2 = dx * dx + dy * dy;
    let t = if len2 < 0.001 {
        0.0
    } else {
        (((px - x0) * dx + (py - y0) * dy) / len2).clamp(0.0, 1.0)
    };
    let ex = px - (x0 + t * dx);
    let ey = py - (y0 + t * dy);
    ex.hypot(ey)
}
