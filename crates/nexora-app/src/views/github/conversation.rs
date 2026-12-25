//! What the pull requests and the issues draw alike: a value read in the
//! background, messages in Markdown, labels.

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString,
    Styled, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::Label;
use nexora_i18n::{Msg, Text};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Rgb, Theme, radius, text};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::feedback::{Badge, Tag};
use nexora_widgets::markdown::Markdown;

/// A value read in the background.
pub(in crate::views) enum Loading<T> {
    /// Nothing asked yet.
    Idle,
    /// Being read.
    Busy,
    /// Read.
    Ready(T),
    /// Not readable.
    Failed(AppError),
}

/// A small, discreet line.
pub(super) fn faint_line(text: impl Into<SharedString>, theme: &Theme) -> gpui::Div {
    div()
        .text_size(text_px(text::XS.size))
        .text_color(theme.palette.text_faint)
        .child(text.into())
}

/// `text` rendered, its links opened after a confirmation; none when empty.
pub(super) fn markdown<V: 'static>(text: &str, cx: &mut Context<V>) -> Option<Entity<Markdown>> {
    (!text.trim().is_empty())
        .then(|| cx.new(|cx| Markdown::new(text, cx).on_link(|url, _, cx| super::external::open(url, cx))))
}

/// A message of a conversation.
pub(super) struct Message {
    /// Identifier of its date.
    pub(super) id: (&'static str, usize),
    /// Who wrote it.
    pub(super) author: String,
    /// What it is, when not a mere comment.
    pub(super) label: Option<Msg>,
    /// When, Unix milliseconds (0: unknown).
    pub(super) at: i64,
    /// Its text.
    pub(super) body: Option<Entity<Markdown>>,
    /// Shown without text.
    pub(super) empty: Msg,
    /// The reactions to it.
    pub(super) reactions: Option<AnyElement>,
}

impl Message {
    /// The message in its frame.
    pub(super) fn render(self, theme: &Theme, cx: &App) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .flex_none()
            .rounded(px(radius::MD))
            .border_1()
            .border_color(theme.palette.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(12.0))
                    .py(px(6.0))
                    .bg(theme.palette.bg_subtle)
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .text_size(text_px(text::XS.size))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(self.author))
                    .when_some(self.label, |d, label| d.child(Badge::new(label)))
                    .when(self.at > 0, |d| {
                        d.child(
                            div()
                                .text_color(theme.palette.text_faint)
                                .child(RelativeTime::new(self.id, self.at)),
                        )
                    }),
            )
            .child(div().p(px(12.0)).child(match self.body {
                Some(view) => view.into_any_element(),
                None => faint_line(t(&self.empty, cx), theme).into_any_element(),
            }))
            .when_some(self.reactions, |d, row| {
                d.child(div().px(px(12.0)).pb(px(8.0)).child(row))
            })
            .into_any_element()
    }
}

/// A colour of GitHub (`rrggbb`), checked before it is drawn.
pub(super) fn colour(hex: &str) -> Option<u32> {
    (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(hex, 16).ok())
        .flatten()
}

/// A label in its colour.
pub(super) fn label_tag(id: (&'static str, usize), label: &Label) -> Tag {
    Tag::new(id, Text::data(label.name.clone())).color(colour(&label.color).map(Rgb))
}

#[cfg(test)]
mod tests {
    use super::colour;

    #[test]
    fn only_a_real_colour_is_drawn() {
        assert_eq!(colour("d73a4a"), Some(0x00d7_3a4a));
        assert_eq!(colour("zzzzzz"), None);
        assert_eq!(colour("fff"), None);
        assert_eq!(colour("+12345"), None);
    }
}
