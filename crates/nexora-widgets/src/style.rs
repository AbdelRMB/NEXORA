//! Shared look of the components: theme access, focus ring, text sizes and
//! the translation of texts.

use gpui::{App, Hsla, Pixels, SharedString, Styled};
use nexora_i18n::Text;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{TextSize, Theme};

/// The theme in use (the default dark theme when none is installed).
#[must_use]
pub fn theme(cx: &App) -> Theme {
    cx.try_global::<Theme>().cloned().unwrap_or_default()
}

/// A visible text in the active language.
#[must_use]
pub fn tr(text: &Text, cx: &App) -> SharedString {
    nexora_ui::i18n::text(text, cx)
}

/// Pixels of a size in points.
#[must_use]
pub fn pt(value: f32) -> Pixels {
    px(value)
}

/// Applies a text size (size and line height).
pub fn text_size<S: Styled>(element: S, size: TextSize) -> S {
    element
        .text_size(text_px(size.size))
        .line_height(text_px(size.line))
}

/// The colour of the keyboard focus ring.
#[must_use]
pub fn ring(theme: &Theme) -> Hsla {
    theme.focus_ring().into()
}

/// A colour of the theme as GPUI colour.
#[must_use]
pub fn color(rgb: nexora_ui::theme::Rgb) -> Hsla {
    rgb.into()
}

/// Transparent.
#[must_use]
pub fn transparent() -> Hsla {
    gpui::transparent_black()
}
