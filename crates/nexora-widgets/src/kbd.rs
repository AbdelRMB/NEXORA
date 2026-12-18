//! Keys of a shortcut: `Ctrl` `Shift` `P`, named keys translated.

use gpui::{App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};
use nexora_i18n::msg;
use nexora_ui::scale::px;
use nexora_ui::theme::{radius, text};

use crate::style::{text_size, theme};

/// The label of one key of a combination (`ctrl`, `enter`, `k`…).
#[must_use]
pub fn key_label(key: &str, cx: &App) -> SharedString {
    let t = |m| nexora_ui::i18n::t(&m, cx);
    match key {
        "ctrl" | "control" => t(msg!("ui-keys-ctrl")),
        "alt" => t(msg!("ui-keys-alt")),
        "shift" => t(msg!("ui-keys-shift")),
        "escape" | "esc" => t(msg!("ui-keys-escape")),
        "enter" => t(msg!("ui-keys-enter")),
        "space" | " " => t(msg!("ui-keys-space")),
        "delete" => t(msg!("ui-keys-delete")),
        "tab" => t(msg!("ui-keys-tab")),
        "meta" | "cmd" => "⌘".into(),
        "up" | "arrowup" => "↑".into(),
        "down" | "arrowdown" => "↓".into(),
        "left" | "arrowleft" => "←".into(),
        "right" | "arrowright" => "→".into(),
        "backspace" => "⌫".into(),
        other => other.to_uppercase().into(),
    }
}

/// One key.
#[derive(Debug, IntoElement)]
pub struct Kbd(SharedString);

impl Kbd {
    /// A key with its label already resolved.
    #[must_use]
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self(label.into())
    }
}

impl RenderOnce for Kbd {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        text_size(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .h(px(18.0))
                .min_w(px(18.0))
                .px(px(4.0))
                .rounded(px(radius::SM))
                .border_1()
                .border_color(theme.palette.border)
                .bg(theme.palette.bg_subtle)
                .text_color(theme.palette.text_muted),
            text::XS2,
        )
        .child(self.0)
    }
}

/// A shortcut, combination by combination: `ctrl-k ctrl-s` shows two groups.
#[derive(Debug, IntoElement)]
pub struct KbdSequence(SharedString);

impl KbdSequence {
    /// A sequence written like the shortcut registry (`ctrl-shift-p`, `g g`).
    #[must_use]
    pub fn new(keys: impl Into<SharedString>) -> Self {
        Self(keys.into())
    }
}

/// The keys of each combination of `sequence`, in display order.
#[must_use]
pub fn combos(sequence: &str) -> Vec<Vec<String>> {
    // GPUI writes `ctrl-k`, the registry `Mod+K`: both are accepted.
    let sequence: String = sequence
        .split_whitespace()
        .map(|c| {
            if c.contains('+') || c.len() == 1 {
                c.to_string()
            } else {
                c.replace('-', "+")
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let sequence = sequence.as_str();
    nexora_ui::shortcuts::display_sequence(sequence, false).unwrap_or_else(|_| {
        sequence
            .split_whitespace()
            .map(|combo| combo.split(['-', '+']).map(str::to_lowercase).collect())
            .collect()
    })
}

impl RenderOnce for KbdSequence {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .children(combos(&self.0).into_iter().map(|combo| {
                div().flex().items_center().gap(px(2.0)).children(
                    combo
                        .iter()
                        .map(|key| Kbd::new(key_label(key, cx)))
                        .collect::<Vec<_>>(),
                )
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequences_are_split_into_combinations() {
        let parts = combos("ctrl-k ctrl-s");
        assert_eq!(parts.len(), 2);
        assert!(parts[0].iter().any(|k| k == "ctrl"));
    }

    #[gpui::test]
    fn named_keys_are_translated(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            nexora_ui::i18n::set_language(nexora_i18n::Lang::Fr, cx);
            assert_eq!(key_label("escape", cx), "Échap");
            assert_eq!(key_label("p", cx), "P");
            assert_eq!(key_label("up", cx), "↑");
        });
    }
}
