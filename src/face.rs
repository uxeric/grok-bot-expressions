//! The Grok bot: a round head and two vertical eyes. Moods are poses of it.

use crate::mood::Mood;
use crate::theme::{self, Palette, Rgb};

/// Canonical pixels. The screen scales this by an integer and draws it in half-blocks.
pub const CANON_W: i32 = 96;
pub const CANON_H: i32 = 56;

const HEAD_CX: f32 = 48.0;
const HEAD_CY: f32 = 28.0;
const HEAD_R: f32 = 22.0;
const LEFT_CX: f32 = 42.2;
const RIGHT_CX: f32 = 53.8;
const EYE_CY: f32 = 24.0;
const MOUTH_CY: f32 = 37.0;

#[derive(Clone, Copy)]
enum EyeKind {
    /// A dark vertical pill. The whole eye is the mark.
    Open,
    /// A dark arch, the pleased pose.
    Arc,
    /// A short dark dash, asleep or mid-blink.
    Shut,
}

struct Pose {
    eye_rx: f32,
    eye_ry: f32,
    shift_x: f32,
    shift_y: f32,
    /// Degrees. The left eye uses this, the right eye mirrors it.
    tilt: f32,
    kind: EyeKind,
    /// Zero hides the mouth. It only appears while a line is up.
    mouth_ry: f32,
    /// 1 is full brightness. Asleep breathes below that.
    dim: f32,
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
        Sample::Head => theme::mix(palette.field, palette.ink, pose.dim),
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
    Head,
}

fn pose(mood: Mood, age: u64, tick: u64, speaking: bool) -> Pose {
    let mut pose = match mood {
        Mood::Idle => open(3.15, 8.0),
        Mood::Attentive => {
            let t = ease(age, 12);
            open(3.15 + t * 0.45, 8.0 + t * 1.3)
        }
        Mood::Thinking => {
            let mut pose = open(3.05, 7.6);
            pose.shift_y = -ease(age, 18) * 3.4;
            pose
        }
        Mood::Working => {
            let mut pose = open(1.7, 7.2);
            pose.shift_x = (age as f32 / 8.0).sin() * 3.0;
            pose
        }
        Mood::Pleased => Pose {
            eye_rx: 4.4,
            eye_ry: 3.4,
            shift_x: 0.0,
            shift_y: 0.6,
            tilt: 0.0,
            kind: EyeKind::Arc,
            mouth_ry: 0.0,
            dim: 1.0,
        },
        Mood::Surprised => open(5.0, 5.6),
        Mood::Concerned => {
            let mut pose = open(3.2, 7.4);
            pose.tilt = 8.0;
            pose.shift_y = 1.4;
            pose
        }
        Mood::Alert => open(4.3, 8.8),
        Mood::Asleep => {
            let breath = (age as f32 / 28.0).sin();
            Pose {
                eye_rx: 4.6,
                eye_ry: 1.05,
                shift_x: 0.0,
                shift_y: 0.4,
                tilt: 0.0,
                kind: EyeKind::Shut,
                mouth_ry: 0.0,
                dim: 0.78 + (breath * 0.5 + 0.5) * 0.14,
            }
        }
    };
    if mood == Mood::Idle && blinking(age) {
        pose.kind = EyeKind::Shut;
        pose.eye_rx = 4.4;
        pose.eye_ry = 1.05;
    }
    if speaking {
        let wave = (tick as f32 / 20.0) * std::f32::consts::TAU;
        pose.mouth_ry = 0.85 + wave.sin().max(0.0) * 1.7;
    }
    pose
}

fn open(eye_rx: f32, eye_ry: f32) -> Pose {
    Pose {
        eye_rx,
        eye_ry,
        shift_x: 0.0,
        shift_y: 0.0,
        tilt: 0.0,
        kind: EyeKind::Open,
        mouth_ry: 0.0,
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
    if eye_sample(x, y, LEFT_CX, pose, -1.0).is_some()
        || eye_sample(x, y, RIGHT_CX, pose, 1.0).is_some()
    {
        return Sample::Field;
    }
    if pose.mouth_ry > 0.3 && in_ellipse(x, y, HEAD_CX, MOUTH_CY, 4.2, pose.mouth_ry) {
        return Sample::Field;
    }
    if in_circle(x, y, HEAD_CX, HEAD_CY, HEAD_R) {
        return Sample::Head;
    }
    Sample::Field
}

fn eye_sample(x: f32, y: f32, cx: f32, pose: &Pose, tilt_sign: f32) -> Option<Sample> {
    let cx = cx + pose.shift_x;
    let cy = EYE_CY + pose.shift_y;
    let (x, y) = rotate(x, y, cx, cy, tilt_sign * pose.tilt);
    let hit = match pose.kind {
        EyeKind::Open => in_ellipse(x, y, cx, cy, pose.eye_rx, pose.eye_ry),
        EyeKind::Shut => in_ellipse(x, y, cx, cy, pose.eye_rx, 1.05),
        EyeKind::Arc => happy_arc(x, y, cx, cy, pose.eye_rx, pose.eye_ry),
    };
    hit.then_some(Sample::Field)
}

/// An arch that peaks in the middle, like a closed smile.
fn happy_arc(x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> bool {
    let dx = (x - cx) / rx.max(0.4);
    if dx.abs() > 1.0 {
        return false;
    }
    let arch = cy - ry * (1.0 - dx * dx);
    (y - arch).abs() <= 1.2
}

fn rotate(x: f32, y: f32, cx: f32, cy: f32, degrees: f32) -> (f32, f32) {
    if degrees == 0.0 {
        return (x, y);
    }
    let (sin, cos) = degrees.to_radians().sin_cos();
    let dx = x - cx;
    let dy = y - cy;
    (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos)
}

fn in_circle(x: f32, y: f32, cx: f32, cy: f32, r: f32) -> bool {
    let dx = x - cx;
    let dy = y - cy;
    dx * dx + dy * dy <= r * r
}

fn in_ellipse(x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> bool {
    let nx = (x - cx) / rx.max(0.4);
    let ny = (y - cy) / ry.max(0.4);
    nx * nx + ny * ny <= 1.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::FALLBACK;

    #[test]
    fn the_idle_face_is_a_light_round_head_with_dark_vertical_eyes() {
        let head = pixel(48, 40, Mood::Idle, 0, 0, false, FALLBACK);
        assert_eq!(head, FALLBACK.ink, "the head is the foreground");
        let eye = pixel(42, 23, Mood::Idle, 0, 0, false, FALLBACK);
        assert_eq!(eye, FALLBACK.field, "the eye is black");
        let beside = pixel(36, 23, Mood::Idle, 0, 0, false, FALLBACK);
        assert_eq!(beside, FALLBACK.ink, "the eye is a narrow pill");
        let along = pixel(42, 18, Mood::Idle, 0, 0, false, FALLBACK);
        assert_eq!(along, FALLBACK.field, "the eye is taller than it is wide");
        let mouth = pixel(48, 36, Mood::Idle, 0, 0, false, FALLBACK);
        assert_eq!(mouth, FALLBACK.ink, "a resting face has no mouth");
        let talking = pixel(48, 36, Mood::Idle, 0, 0, true, FALLBACK);
        assert_eq!(
            talking, FALLBACK.field,
            "the mouth shows while a line is up"
        );
    }
}
