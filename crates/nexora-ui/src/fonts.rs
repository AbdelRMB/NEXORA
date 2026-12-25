//! Embedded fonts (Inter and `JetBrains Mono`, SIL Open Font License 1.1,
//! licences next to the files in `assets/fonts`), system fallbacks, and
//! search matches drawn in bold with the accent colour.

use std::borrow::Cow;
use std::ops::Range;

use gpui::{App, Font, FontFallbacks, FontWeight, HighlightStyle, SharedString, StyledText, font};

use crate::theme::Theme;

/// Interface font family.
pub const SANS: &str = "Inter";
/// Code and terminal font family.
pub const MONO: &str = "JetBrains Mono";
/// The font of a lone emoji: the interface font draws some (a heart) in
/// black and white.
pub const EMOJI: &str = "Segoe UI Emoji";
/// Used when a glyph is missing from the embedded fonts.
/// The emoji come before the symbols, which draw them without colour.
const SANS_FALLBACKS: [&str; 3] = ["Segoe UI", EMOJI, "Segoe UI Symbol"];
const MONO_FALLBACKS: [&str; 3] = ["Cascadia Code", "Consolas", EMOJI];

const FILES: [&[u8]; 6] = [
    include_bytes!("../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Inter-Bold.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"),
];

/// Registers the embedded fonts. Without them (error), the fallbacks are
/// used.
pub fn load(cx: &mut App) {
    let fonts = FILES.iter().map(|bytes| Cow::Borrowed(*bytes)).collect();
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        tracing::warn!(error = %e, "embedded fonts not loaded");
    }
}

fn with_fallbacks(family: &'static str, fallbacks: &[&str]) -> Font {
    let mut f = font(family);
    f.fallbacks = Some(FontFallbacks::from_fonts(
        fallbacks.iter().map(|s| (*s).to_string()).collect(),
    ));
    f
}

/// The interface font.
#[must_use]
pub fn sans() -> Font {
    with_fallbacks(SANS, &SANS_FALLBACKS)
}

/// The code font.
#[must_use]
pub fn mono() -> Font {
    with_fallbacks(MONO, &MONO_FALLBACKS)
}

/// Byte ranges of the characters at `indices` (character positions, as the
/// search returns them), consecutive characters merged.
#[must_use]
pub fn match_ranges(text: &str, indices: &[usize]) -> Vec<Range<usize>> {
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for (i, (start, ch)) in text.char_indices().enumerate() {
        if !indices.contains(&i) {
            continue;
        }
        let end = start + ch.len_utf8();
        match ranges.last_mut() {
            Some(last) if last.end == start => last.end = end,
            _ => ranges.push(start..end),
        }
    }
    ranges
}

/// `text` with the characters found by the search in semi-bold accent
/// colour.
#[must_use]
pub fn highlighted(text: impl Into<SharedString>, indices: &[usize], theme: &Theme) -> StyledText {
    let text = text.into();
    let style = HighlightStyle {
        color: Some(theme.accent_text().into()),
        font_weight: Some(FontWeight::SEMIBOLD),
        ..HighlightStyle::default()
    };
    let ranges = match_ranges(&text, indices);
    StyledText::new(text).with_highlights(ranges.into_iter().map(|r| (r, style)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_merge_and_respect_characters() {
        assert_eq!(match_ranges("nexora", &[0, 1, 2, 5]), [0..3, 5..6]);
        // "é" takes two bytes: "été" is 5 bytes, "a" starts at 6.
        assert_eq!(match_ranges("été app", &[0, 1, 4]), [0..3, 6..7]);
        assert_eq!(match_ranges("abc", &[]), Vec::<Range<usize>>::new());
        assert_eq!(match_ranges("abc", &[9]), Vec::<Range<usize>>::new());
    }

    #[test]
    fn the_embedded_fonts_are_valid_true_type_files() {
        for bytes in FILES {
            assert!(bytes.starts_with(&[0, 1, 0, 0]), "not a TrueType font");
        }
        assert_eq!(sans().fallbacks.map(|f| f.fallback_list().len()), Some(3));
    }
}
