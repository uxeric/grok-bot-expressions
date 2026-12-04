//! Ink from the Omarchy theme. The field stays black, and alert stays a real red.

use std::path::PathBuf;
use std::time::SystemTime;

/// A color the face paints. Scene code treats this as the theme's ink, never its accent.
pub type Rgb = (u8, u8, u8);

/// The four colors the screen is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub field: Rgb,
    pub mass: Rgb,
    pub ink: Rgb,
    pub alert: Rgb,
}

/// Ice on a blue-grey head. Used when Omarchy isn't there, or its foreground is too dark to read.
pub const FALLBACK: Palette = Palette {
    field: (0, 0, 0),
    mass: (0x2D, 0x34, 0x50),
    ink: (0xDD, 0xF7, 0xFF),
    alert: ALERT,
};

/// A deep red. The live theme's own `red` token is green, so alert does not read it.
const ALERT: Rgb = (0xB3, 0x3A, 0x3A);

/// Watches the theme file and keeps the palette the face is painting with.
#[derive(Clone, Debug)]
pub struct Watch {
    path: PathBuf,
    seen: Option<SystemTime>,
    palette: Palette,
}

impl Watch {
    #[must_use]
    pub fn open() -> Self {
        let path = omarchy_path();
        Self {
            palette: load_path(&path),
            seen: mtime(&path),
            path,
        }
    }

    #[must_use]
    pub fn palette(&self) -> Palette {
        self.palette
    }

    /// Reloads when the theme file is replaced. Returns whether the palette changed.
    pub fn poll(&mut self) -> bool {
        let seen = mtime(&self.path);
        if seen == self.seen {
            return false;
        }
        self.seen = seen;
        let next = load_path(&self.path);
        let changed = next != self.palette;
        self.palette = next;
        changed
    }
}

/// Reads foreground and muted. The accent is ignored on purpose: on this machine it is acid green.
#[must_use]
pub fn from_omarchy(text: &str) -> Palette {
    let Ok(table) = text.parse::<toml::Table>() else {
        return FALLBACK;
    };
    let Some(ink) = table.get("foreground").and_then(hex) else {
        return FALLBACK;
    };
    if !bright_enough(ink) {
        return FALLBACK;
    }
    let mass = table
        .get("muted")
        .and_then(hex)
        .filter(|mass| luminance(*mass) < luminance(ink))
        .unwrap_or_else(|| mix(ink, (0, 0, 0), 0.78));
    Palette {
        field: (0, 0, 0),
        mass,
        ink,
        alert: ALERT,
    }
}

/// Omarchy writes the live theme here, not under `$XDG_STATE_HOME`.
fn omarchy_path() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
        .join(".local/state/omarchy/current/theme/colors.toml")
}

fn load_path(path: &std::path::Path) -> Palette {
    std::fs::read_to_string(path)
        .map(|text| from_omarchy(&text))
        .unwrap_or(FALLBACK)
}

fn mtime(path: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
}

fn hex(value: &toml::Value) -> Option<Rgb> {
    let text = value.as_str()?.strip_prefix('#')?;
    if text.len() != 6 {
        return None;
    }
    let byte = |index: usize| u8::from_str_radix(&text[index..index + 2], 16).ok();
    Some((byte(0)?, byte(2)?, byte(4)?))
}

fn luminance(rgb: Rgb) -> u32 {
    u32::from(rgb.0) * 3 + u32::from(rgb.1) * 6 + u32::from(rgb.2)
}

/// Below this, ice-on-black is used instead. `#333333` fails, `#ddf7ff` passes.
fn bright_enough(rgb: Rgb) -> bool {
    luminance(rgb) >= 800
}

#[must_use]
pub fn mix(from: Rgb, to: Rgb, t: f32) -> Rgb {
    let channel = |left: u8, right: u8| {
        let mixed = f32::from(left) + (f32::from(right) - f32::from(left)) * t;
        let mixed = mixed.round().clamp(0.0, 255.0);
        u8::try_from(u16::try_from(mixed as i32).unwrap_or(0)).unwrap_or(0)
    };
    (
        channel(from.0, to.0),
        channel(from.1, to.1),
        channel(from.2, to.2),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_face_takes_foreground_and_muted_and_leaves_the_accent_alone() {
        let theme = "\
            accent = \"#82FB9C\"\n\
            red = \"#50f872\"\n\
            foreground = \"#ddf7ff\"\n\
            muted = \"#2d3450\"\n\
        ";
        let palette = from_omarchy(theme);
        assert_eq!(palette.ink, (0xDD, 0xF7, 0xFF));
        assert_eq!(palette.mass, (0x2D, 0x34, 0x50));
        assert_eq!(palette.field, (0, 0, 0));
        assert_ne!(palette.alert, (0x50, 0xF8, 0x72));
        assert_ne!(palette.ink, (0x82, 0xFB, 0x9C));
    }

    #[test]
    fn a_dark_foreground_falls_back_and_a_bright_mass_is_quieted() {
        assert_eq!(from_omarchy("foreground = \"#111111\"\n").ink, FALLBACK.ink);
        let loud = from_omarchy("foreground = \"#ddeeff\"\nmuted = \"#ffffff\"\n");
        assert!(luminance(loud.mass) < luminance(loud.ink));
        assert_eq!(from_omarchy("not toml").ink, FALLBACK.ink);
    }
}
