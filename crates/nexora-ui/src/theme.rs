//! Design tokens, taken from the Go version's `shared/styles/tokens.css`:
//! colours of the dark and light themes, accent, type scale, spacing, radii
//! and motion. Views never use raw colours: they read the [`Theme`].

#![allow(
    clippy::unreadable_literal,
    reason = "colours are written 0xRRGGBB, like the CSS tokens"
)]

/// A colour as `0xRRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgb(pub u32);

impl Rgb {
    /// Reads `#rrggbb` (case ignored).
    #[must_use]
    pub fn parse(hex: &str) -> Option<Self> {
        let digits = hex.strip_prefix('#')?;
        if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(digits, 16).ok().map(Rgb)
    }

    fn channels(self) -> [u8; 3] {
        let [_, r, g, b] = self.0.to_be_bytes();
        [r, g, b]
    }

    /// `#rrggbb`, lower case.
    #[must_use]
    pub fn to_hex(self) -> String {
        format!("#{:06x}", self.0)
    }

    /// Relative luminance (WCAG 2.x).
    #[must_use]
    pub fn luminance(self) -> f64 {
        let [r, g, b] = self.channels().map(|c| {
            let c = f64::from(c) / 255.0;
            if c <= 0.039_28 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// WCAG contrast ratio with `other`, from 1 to 21.
    #[must_use]
    pub fn contrast(self, other: Rgb) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Black or white, whichever reads best on this background.
    #[must_use]
    pub fn readable_foreground(self) -> Rgb {
        if self.contrast(WHITE) >= self.contrast(BLACK) {
            WHITE
        } else {
            BLACK
        }
    }

    /// `color-mix(in srgb, self weight, other)`.
    #[must_use]
    pub fn mix(self, other: Rgb, weight: f32) -> Rgb {
        let (a, b) = (self.channels(), other.channels());
        let channel = |i: usize| {
            let v = f32::from(a[i]) * weight + f32::from(b[i]) * (1.0 - weight);
            // In 0..=255 by construction.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let v = v.round().clamp(0.0, 255.0) as u32;
            v
        };
        Rgb(channel(0) << 16 | channel(1) << 8 | channel(2))
    }

    /// The GPUI colour, with an opacity from 0 to 1.
    #[must_use]
    pub fn alpha(self, opacity: f32) -> gpui::Rgba {
        let mut c = gpui::rgb(self.0);
        c.a = opacity;
        c
    }
}

impl From<Rgb> for gpui::Hsla {
    fn from(c: Rgb) -> Self {
        gpui::rgb(c.0).into()
    }
}

impl From<Rgb> for gpui::Fill {
    fn from(c: Rgb) -> Self {
        gpui::Hsla::from(c).into()
    }
}

/// White.
pub const WHITE: Rgb = Rgb(0xffffff);
/// Black.
pub const BLACK: Rgb = Rgb(0x000000);

/// Dark or light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Dark theme.
    Dark,
    /// Light theme.
    Light,
}

/// The `core.theme` setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preference {
    /// Follow Windows.
    System,
    /// Always dark.
    Dark,
    /// Always light.
    Light,
}

impl Preference {
    /// Reads the setting value; anything else is `System`.
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value {
            "dark" => Preference::Dark,
            "light" => Preference::Light,
            _ => Preference::System,
        }
    }

    /// The theme to show; `System` follows the operating system.
    #[must_use]
    pub fn resolve(self, system_is_light: bool) -> Mode {
        match self {
            Preference::Light => Mode::Light,
            Preference::System if system_is_light => Mode::Light,
            Preference::Dark | Preference::System => Mode::Dark,
        }
    }
}

macro_rules! palette {
    ($($field:ident = $css:literal),+ $(,)?) => {
        /// The colours of a theme.
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub struct Palette {
            $(#[doc = concat!("`--nx-", $css, "`")] pub $field: Rgb,)+
            /// The 16 ANSI colours of the terminal, in order (`--nx-ansi-*`).
            pub ansi: [Rgb; 16],
        }

        impl Palette {
            /// Every colour with its token name (without `--nx-`), ANSI included.
            #[must_use]
            pub fn tokens(&self) -> Vec<(String, Rgb)> {
                let mut out = vec![$(($css.to_string(), self.$field)),+];
                out.extend(ANSI_NAMES.iter().zip(self.ansi).map(|(name, c)| (format!("ansi-{name}"), c)));
                out
            }
        }
    };
}

palette!(
    bg = "bg",
    bg_subtle = "bg-subtle",
    bg_elevated = "bg-elevated",
    surface = "surface",
    surface_hover = "surface-hover",
    border = "border",
    border_strong = "border-strong",
    text = "text",
    text_muted = "text-muted",
    text_faint = "text-faint",
    success = "success",
    warning = "warning",
    danger = "danger",
    info = "info",
    danger_solid = "danger-solid",
    git_added = "git-added",
    git_modified = "git-modified",
    git_deleted = "git-deleted",
    git_renamed = "git-renamed",
    git_untracked = "git-untracked",
    git_conflict = "git-conflict",
    git_ignored = "git-ignored",
);

/// Names of the ANSI colours, in order.
pub const ANSI_NAMES: [&str; 16] = [
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "magenta",
    "cyan",
    "white",
    "bright-black",
    "bright-red",
    "bright-green",
    "bright-yellow",
    "bright-blue",
    "bright-magenta",
    "bright-cyan",
    "bright-white",
];

/// The dark theme.
pub const DARK: Palette = Palette {
    bg: Rgb(0x0e0f11),
    bg_subtle: Rgb(0x141518),
    bg_elevated: Rgb(0x1a1b1f),
    surface: Rgb(0x202127),
    surface_hover: Rgb(0x272930),
    border: Rgb(0x2a2c33),
    border_strong: Rgb(0x3b3e47),
    text: Rgb(0xe8e9ed),
    text_muted: Rgb(0xa1a5ae),
    text_faint: Rgb(0x7d828c),
    success: Rgb(0x3fb950),
    warning: Rgb(0xd29922),
    danger: Rgb(0xf85149),
    info: Rgb(0x58a6ff),
    danger_solid: Rgb(0xc93c37),
    git_added: Rgb(0x3fb950),
    git_modified: Rgb(0xd29922),
    git_deleted: Rgb(0xf85149),
    git_renamed: Rgb(0xa371f7),
    git_untracked: Rgb(0x58a6ff),
    git_conflict: Rgb(0xf0883e),
    git_ignored: Rgb(0x7d828c),
    ansi: [
        Rgb(0x1a1b1f),
        Rgb(0xf85149),
        Rgb(0x3fb950),
        Rgb(0xd29922),
        Rgb(0x58a6ff),
        Rgb(0xbc8cff),
        Rgb(0x39c5cf),
        Rgb(0xc9ccd3),
        Rgb(0x6e7380),
        Rgb(0xff7b72),
        Rgb(0x56d364),
        Rgb(0xe3b341),
        Rgb(0x79c0ff),
        Rgb(0xd2a8ff),
        Rgb(0x56d4dd),
        Rgb(0xf0f1f4),
    ],
};

/// The light theme.
pub const LIGHT: Palette = Palette {
    bg: Rgb(0xffffff),
    bg_subtle: Rgb(0xf6f7f9),
    bg_elevated: Rgb(0xffffff),
    surface: Rgb(0xeef0f3),
    surface_hover: Rgb(0xe4e7ec),
    border: Rgb(0xe1e4e9),
    border_strong: Rgb(0xc9ced6),
    text: Rgb(0x16181c),
    text_muted: Rgb(0x545b66),
    text_faint: Rgb(0x6c7380),
    success: Rgb(0x1a7f37),
    warning: Rgb(0x9a6700),
    danger: Rgb(0xcf222e),
    info: Rgb(0x0969da),
    danger_solid: Rgb(0xcf222e),
    git_added: Rgb(0x1a7f37),
    git_modified: Rgb(0x9a6700),
    git_deleted: Rgb(0xcf222e),
    git_renamed: Rgb(0x8250df),
    git_untracked: Rgb(0x0969da),
    git_conflict: Rgb(0xbc4c00),
    git_ignored: Rgb(0x6c7380),
    ansi: [
        Rgb(0x24292f),
        Rgb(0xcf222e),
        Rgb(0x116329),
        Rgb(0x7d4e00),
        Rgb(0x0969da),
        Rgb(0x8250df),
        Rgb(0x1b7c83),
        Rgb(0x6e7781),
        Rgb(0x57606a),
        Rgb(0xa40e26),
        Rgb(0x1a7f37),
        Rgb(0x633c01),
        Rgb(0x218bff),
        Rgb(0xa475f9),
        Rgb(0x3192aa),
        Rgb(0x8c959f),
    ],
};

/// The accent presets of the appearance settings.
pub const ACCENT_PRESETS: [(&str, Rgb); 6] = [
    ("indigo", Rgb(0x5b5bd6)),
    ("blue", Rgb(0x2563eb)),
    ("teal", Rgb(0x0f766e)),
    ("green", Rgb(0x15803d)),
    ("orange", Rgb(0xc2410c)),
    ("pink", Rgb(0xbe185d)),
];

/// The accent colour and the colours derived from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accent {
    /// The accent.
    pub color: Rgb,
    /// Text on top of the accent (black or white, AA).
    pub fg: Rgb,
}

impl Accent {
    /// An accent of `color`, with readable text.
    #[must_use]
    pub fn new(color: Rgb) -> Self {
        Self {
            color,
            fg: color.readable_foreground(),
        }
    }
}

impl Default for Accent {
    fn default() -> Self {
        Self::new(ACCENT_PRESETS[0].1)
    }
}

/// Text sizes and line heights, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextSize {
    /// Font size.
    pub size: f32,
    /// Line height.
    pub line: f32,
}

/// The type scale.
pub mod text {
    use super::TextSize;
    /// 11 / 16.
    pub const XS2: TextSize = TextSize {
        size: 11.0,
        line: 16.0,
    };
    /// 12 / 16.
    pub const XS: TextSize = TextSize {
        size: 12.0,
        line: 16.0,
    };
    /// 13 / 20, the body text.
    pub const SM: TextSize = TextSize {
        size: 13.0,
        line: 20.0,
    };
    /// 14 / 20.
    pub const BASE: TextSize = TextSize {
        size: 14.0,
        line: 20.0,
    };
    /// 16 / 24.
    pub const LG: TextSize = TextSize {
        size: 16.0,
        line: 24.0,
    };
    /// 20 / 28.
    pub const XL: TextSize = TextSize {
        size: 20.0,
        line: 28.0,
    };
}

/// Corner radii, in pixels.
pub mod radius {
    /// 4 px.
    pub const SM: f32 = 4.0;
    /// 6 px.
    pub const MD: f32 = 6.0;
    /// 8 px.
    pub const LG: f32 = 8.0;
}

/// The spacing unit (Tailwind's 4 px): `space(3)` is 12 px.
#[must_use]
pub fn space(units: u16) -> f32 {
    f32::from(units) * 4.0
}

/// The theme in use: a global of the GPUI application.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// Dark or light.
    pub mode: Mode,
    /// Its colours.
    pub palette: &'static Palette,
    /// The accent.
    pub accent: Accent,
    /// The "reduce animations" setting: every duration becomes zero.
    pub reduce_motion: bool,
}

impl gpui::Global for Theme {}

impl Default for Theme {
    fn default() -> Self {
        Self::new(Mode::Dark, Accent::default(), false)
    }
}

impl Theme {
    /// The theme of `mode`.
    #[must_use]
    pub fn new(mode: Mode, accent: Accent, reduce_motion: bool) -> Self {
        let palette = match mode {
            Mode::Dark => &DARK,
            Mode::Light => &LIGHT,
        };
        Self {
            mode,
            palette,
            accent,
            reduce_motion,
        }
    }

    /// Accent under the pointer.
    #[must_use]
    pub fn accent_hover(&self) -> Rgb {
        self.accent.color.mix(self.palette.text, 0.86)
    }

    /// Accent used as text on the background.
    #[must_use]
    pub fn accent_text(&self) -> Rgb {
        self.accent.color.mix(self.palette.text, 0.70)
    }

    /// Light accent background (selected rows…).
    #[must_use]
    pub fn accent_subtle(&self) -> gpui::Rgba {
        self.accent.color.alpha(0.16)
    }

    /// The keyboard focus ring.
    #[must_use]
    pub fn focus_ring(&self) -> gpui::Rgba {
        self.accent.color.alpha(0.70)
    }

    /// Opacity of shadows.
    #[must_use]
    pub fn shadow_strength(&self) -> f32 {
        match self.mode {
            Mode::Dark => 0.5,
            Mode::Light => 0.14,
        }
    }

    /// A duration of the motion scale, zero when animations are reduced.
    #[must_use]
    pub fn duration(&self, speed: Speed) -> std::time::Duration {
        if self.reduce_motion {
            return std::time::Duration::ZERO;
        }
        std::time::Duration::from_millis(match speed {
            Speed::Fast => 100,
            Speed::Base => 150,
            Speed::Slow => 250,
        })
    }
}

/// The motion scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed {
    /// 100 ms.
    Fast,
    /// 150 ms.
    Base,
    /// 250 ms.
    Slow,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG AA: 4.5:1 for body text; 3:1 for faint text, status colours and
    /// icons (AA large text and interface components). Same pairs as the Go
    /// version's frontend test.
    const PAIRS: [(&str, &str, f64); 17] = [
        ("text", "bg", 4.5),
        ("text", "bg-elevated", 4.5),
        ("text", "surface", 4.5),
        ("text-muted", "bg", 4.5),
        ("text-muted", "bg-subtle", 4.5),
        ("text-faint", "bg", 3.0),
        ("text-faint", "bg-subtle", 3.0),
        ("success", "bg", 3.0),
        ("warning", "bg", 3.0),
        ("danger", "bg", 3.0),
        ("info", "bg", 3.0),
        ("git-added", "bg", 3.0),
        ("git-modified", "bg", 3.0),
        ("git-deleted", "bg", 3.0),
        ("git-renamed", "bg", 3.0),
        ("git-untracked", "bg", 3.0),
        ("git-conflict", "bg", 3.0),
    ];

    #[test]
    fn contrast_is_aa() {
        for palette in [&DARK, &LIGHT] {
            let tokens: std::collections::HashMap<String, Rgb> = palette.tokens().into_iter().collect();
            for (fg, bg, min) in PAIRS {
                let ratio = tokens[fg].contrast(tokens[bg]);
                assert!(ratio >= min, "{fg} on {bg}: {ratio:.2} < {min}");
            }
            assert!(
                WHITE.contrast(palette.danger_solid) >= 4.5,
                "white text on danger-solid"
            );
        }
        for (name, color) in ACCENT_PRESETS {
            let accent = Accent::new(color);
            assert!(accent.color.contrast(accent.fg) >= 4.5, "{name}");
        }
        assert_eq!(Rgb::parse("#FFD60A").map(Rgb::readable_foreground), Some(BLACK));
        assert_eq!(Rgb::parse("red"), None);
        assert!((WHITE.contrast(BLACK) - 21.0).abs() < 1e-9);
    }

    #[test]
    fn derived_colours_and_motion() {
        assert_eq!(WHITE.mix(BLACK, 0.5), Rgb(0x808080));
        assert_eq!(Rgb(0x123456).to_hex(), "#123456");
        let theme = Theme::new(Mode::Light, Accent::default(), false);
        assert_eq!(theme.accent_hover(), Rgb(0x5b5bd6).mix(LIGHT.text, 0.86));
        assert_eq!(theme.duration(Speed::Base).as_millis(), 150);
        assert!(
            Theme::new(Mode::Dark, Accent::default(), true)
                .duration(Speed::Slow)
                .is_zero()
        );
        assert_eq!(Preference::parse("system").resolve(true), Mode::Light);
        assert_eq!(Preference::parse("dark").resolve(true), Mode::Dark);
        assert_eq!(Preference::parse("???").resolve(false), Mode::Dark);
        assert_eq!(space(3), 12.0);
    }

    /// While the Go version's frontend exists, the tokens stay identical.
    #[test]
    fn tokens_match_the_go_version() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../frontend/src/shared/styles/tokens.css");
        let Ok(css) = std::fs::read_to_string(path) else {
            return;
        };
        for (selector, palette) in [
            ("[data-theme=\"dark\"] {", &DARK),
            ("[data-theme=\"light\"] {", &LIGHT),
        ] {
            // Every block of the selector (the danger-solid one comes later).
            let mut css_tokens = std::collections::BTreeMap::new();
            for (start, _) in css.match_indices(selector) {
                let block = &css[start..start + css[start..].find('}').unwrap_or(0)];
                for line in block.lines() {
                    let Some((name, value)) =
                        line.trim().strip_prefix("--nx-").and_then(|l| l.split_once(':'))
                    else {
                        continue;
                    };
                    if let Some(color) = Rgb::parse(value.trim().trim_end_matches(';')) {
                        css_tokens.insert(name.to_string(), color);
                    }
                }
            }
            let rust: std::collections::BTreeMap<String, Rgb> = palette.tokens().into_iter().collect();
            assert_eq!(rust, css_tokens, "{selector}");
        }
    }
}
