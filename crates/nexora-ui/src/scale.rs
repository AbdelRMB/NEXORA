//! The size of the interface: its scale, the size of its text and its
//! density (appearance settings).
//!
//! Views write sizes in logical pixels of the 100 % interface with [`px`]
//! (spacing, borders, icons) and [`text_px`] (font sizes, line heights); both
//! apply the scale in use. Sizes that follow their own setting (the terminal
//! grid) or the screen (window bounds) use `gpui::px`. A size read back from
//! the layout (pointer position, bounds) is turned into logical pixels with
//! [`logical`] before it is stored.
//!
//! The scale is read while elements are built, without access to the GPUI
//! context, so it is kept in process-wide atomics, set by the shell when the
//! settings change.

use std::sync::atomic::{AtomicU32, Ordering};

use gpui::Pixels;

/// Font size of the body text at the 100 % text size.
pub const BASE_FONT_SIZE: i64 = 13;

/// Size of a rem at the 100 % interface scale (GPUI's default).
const REM: f32 = 16.0;

/// The spacing of lists and rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Density {
    /// Shorter rows.
    Compact,
    /// The default.
    Comfortable,
    /// Taller rows.
    Spacious,
}

impl Density {
    /// Reads the `appearance.density` setting; anything else is `Comfortable`.
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value {
            "compact" => Density::Compact,
            "spacious" => Density::Spacious,
            _ => Density::Comfortable,
        }
    }

    /// Factor applied to row heights.
    #[must_use]
    pub fn factor(self) -> f32 {
        match self {
            Density::Compact => 0.86,
            Density::Comfortable => 1.0,
            Density::Spacious => 1.15,
        }
    }
}

/// The size of the interface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    /// Every size, text included (1.0: 100 %).
    pub interface: f32,
    /// Text sizes only, on top of `interface`.
    pub text: f32,
    /// Row heights.
    pub density: f32,
}

impl Default for Scale {
    fn default() -> Self {
        Self {
            interface: 1.0,
            text: 1.0,
            density: 1.0,
        }
    }
}

impl Scale {
    /// The scale of the settings: interface scale in percent, body font size
    /// in points and density. Out-of-range values are clamped.
    #[must_use]
    pub fn from_settings(percent: i64, font_size: i64, density: Density) -> Self {
        let percent = u16::try_from(percent.clamp(50, 200)).unwrap_or(100);
        let font = u16::try_from(font_size.clamp(8, 32)).unwrap_or(13);
        Self {
            interface: f32::from(percent) / 100.0,
            text: f32::from(font) / f32::from(u16::try_from(BASE_FONT_SIZE).unwrap_or(13)),
            density: density.factor(),
        }
    }

    /// `value` logical pixels on screen.
    #[must_use]
    pub fn px(&self, value: f32) -> f32 {
        value * self.interface
    }

    /// A text size of `value` on screen.
    #[must_use]
    pub fn text_px(&self, value: f32) -> f32 {
        value * self.interface * self.text
    }

    /// A row height of `value` at the 100 % density, in logical pixels: rows
    /// grow with larger text so that it never overflows them.
    #[must_use]
    pub fn row(&self, value: f32) -> f32 {
        (value * self.density * self.text.max(1.0)).round()
    }

    /// Screen pixels back to logical pixels.
    #[must_use]
    pub fn logical(&self, value: f32) -> f32 {
        value / self.interface
    }
}

static INTERFACE: AtomicU32 = AtomicU32::new(0x3f80_0000);
static TEXT: AtomicU32 = AtomicU32::new(0x3f80_0000);
static DENSITY: AtomicU32 = AtomicU32::new(0x3f80_0000);

fn load(cell: &AtomicU32) -> f32 {
    f32::from_bits(cell.load(Ordering::Relaxed))
}

/// The scale in use.
#[must_use]
pub fn current() -> Scale {
    Scale {
        interface: load(&INTERFACE),
        text: load(&TEXT),
        density: load(&DENSITY),
    }
}

/// Puts `scale` in use; true when it changed (windows must be redrawn).
pub fn set(scale: Scale) -> bool {
    if current() == scale {
        return false;
    }
    INTERFACE.store(scale.interface.to_bits(), Ordering::Relaxed);
    TEXT.store(scale.text.to_bits(), Ordering::Relaxed);
    DENSITY.store(scale.density.to_bits(), Ordering::Relaxed);
    true
}

/// `value` logical pixels, at the interface scale.
#[must_use]
pub fn px(value: f32) -> Pixels {
    gpui::px(current().px(value))
}

/// A font size or line height of `value`, at the interface and text scales.
#[must_use]
pub fn text_px(value: f32) -> Pixels {
    gpui::px(current().text_px(value))
}

/// A row height of `value` at the density and text size in use, in logical
/// pixels (to pass to [`px`]).
#[must_use]
pub fn row(value: f32) -> f32 {
    current().row(value)
}

/// A distance read from the layout, in logical pixels.
#[must_use]
pub fn logical(value: Pixels) -> f32 {
    current().logical(f32::from(value))
}

/// The rem size for the window, so that GPUI's rem-based sizes follow the
/// interface scale.
#[must_use]
pub fn rem_size() -> Pixels {
    gpui::px(current().px(REM))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_follow_the_settings() {
        let normal = Scale::from_settings(100, 13, Density::Comfortable);
        assert_eq!(normal, Scale::default());
        assert!((normal.px(12.0) - 12.0).abs() < f32::EPSILON);

        let big = Scale::from_settings(125, 15, Density::Compact);
        assert!((big.px(8.0) - 10.0).abs() < 1e-4);
        assert!((big.text_px(13.0) - 15.0 * 1.25).abs() < 1e-4);
        assert!((big.logical(10.0) - 8.0).abs() < 1e-4);
        // Larger text keeps rows tall enough even when compact.
        assert!(big.row(28.0) >= 28.0);
        assert!(Scale::from_settings(100, 13, Density::Compact).row(28.0) < 28.0);
        assert!(Scale::from_settings(100, 13, Density::Spacious).row(28.0) > 28.0);

        let clamped = Scale::from_settings(1000, 1, Density::parse("???"));
        assert!((clamped.interface - 2.0).abs() < f32::EPSILON);
        assert!((clamped.density - 1.0).abs() < f32::EPSILON);
    }
}
