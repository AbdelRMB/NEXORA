//! Tooltips: a short text, and the shortcut of the action, shown above the
//! rest of the window after the pointer rests on an element. Attach one with
//! `.tooltip(tooltip(text, shortcut))` on an element that has an id.

use gpui::{
    AnyView, App, AppContext, Context, IntoElement, ParentElement, Render, SharedString, Styled, Window, div,
    prelude::FluentBuilder,
};
use nexora_i18n::Text;
use nexora_ui::scale::px;
use nexora_ui::theme::{radius, text};

use crate::kbd::KbdSequence;
use crate::style::{text_size, theme, tr};

/// The content of a tooltip.
#[derive(Debug)]
pub struct Tooltip {
    text: SharedString,
    shortcut: Option<SharedString>,
}

impl Render for Tooltip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if crate::menu::any_open(cx) || crate::dialog::covers_pointer(window, cx) {
            return div();
        }
        let theme = theme(cx);
        text_size(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(radius::MD))
                .bg(theme.palette.bg_elevated)
                .border_1()
                .border_color(theme.palette.border_strong)
                .text_color(theme.palette.text)
                .shadow_md(),
            text::XS,
        )
        .child(self.text.clone())
        .when_some(self.shortcut.clone(), |d, keys| d.child(KbdSequence::new(keys)))
    }
}

/// A builder for `.tooltip(…)`: `text` (translated when shown) and an
/// optional shortcut, written like the shortcut registry (`ctrl-shift-p`).
pub fn tooltip(
    text: impl Into<Text>,
    shortcut: Option<&str>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text: Text = text.into();
    let shortcut: Option<SharedString> = shortcut.map(|s| SharedString::from(s.to_string()));
    move |_, cx| {
        let text = tr(&text, cx);
        let shortcut = shortcut.clone();
        cx.new(|_| Tooltip { text, shortcut }).into()
    }
}
