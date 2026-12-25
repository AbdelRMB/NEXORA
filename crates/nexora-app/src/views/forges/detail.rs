//! A change or an issue: its description and its comments.

use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, Role, StatefulInteractiveElement, Styled, Window, div,
};
use nexora_core::AppError;
use nexora_forges::{Forges, Place, Subject};
use nexora_i18n::{Msg, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::feedback::Spinner;
use nexora_widgets::markdown::Markdown;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

/// A comment, ready to be drawn.
struct Shown {
    author: String,
    created: i64,
    body: Entity<Markdown>,
}

/// The change or the issue shown.
pub(super) struct Detail {
    title: String,
    url: String,
    kind: &'static str,
    body: Option<Entity<Markdown>>,
    comments: Option<Result<Vec<Shown>, AppError>>,
}

fn document(markdown: &str, cx: &mut Context<Detail>) -> Entity<Markdown> {
    cx.new(|cx| Markdown::new(markdown, cx).on_link(|url, _, cx| cx.open_url(url)))
}

impl Detail {
    pub(super) fn new(
        forges: Forges,
        place: Place,
        subject: Subject,
        title: String,
        body: &str,
        cx: &mut Context<Self>,
    ) -> Self {
        let url = match subject {
            Subject::Change(n) => place.change_url(n),
            Subject::Issue(n) => place.issue_url(n),
        };
        let kind = place.kind.name();
        let task = cx.background_spawn(async move { forges.comments(&place, subject) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.comments = Some(result.map(|list| {
                    list.into_iter()
                        .map(|c| Shown {
                            author: c.author,
                            created: c.created,
                            body: document(&c.body, cx),
                        })
                        .collect()
                }));
                cx.notify();
            });
        })
        .detach();
        Self {
            title,
            url,
            kind,
            body: (!body.trim().is_empty()).then(|| document(body, cx)),
            comments: None,
        }
    }

    fn comments(&self, theme: &Theme, cx: &Context<Self>) -> Vec<AnyElement> {
        let p = theme.palette;
        let said = |message: &Msg| {
            div()
                .text_size(text_px(text::SM.size))
                .text_color(p.text_faint)
                .child(t(message, cx))
                .into_any_element()
        };
        match &self.comments {
            None => vec![Spinner::new().into_any_element()],
            Some(Err(e)) => vec![said(&Msg::error(e))],
            Some(Ok(list)) if list.is_empty() => vec![said(&msg!("forges-noComment"))],
            Some(Ok(list)) => list
                .iter()
                .map(|c| {
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .gap(px(6.0))
                        .p(px(12.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(p.border)
                        .child(
                            div()
                                .flex()
                                .gap(px(8.0))
                                .text_size(text_px(text::XS.size))
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(c.author.clone()))
                                .child(div().text_color(p.text_faint).child(super::ago(c.created, cx))),
                        )
                        .child(c.body.clone())
                        .into_any_element()
                })
                .collect(),
        }
    }
}

impl Render for Detail {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let url = self.url.clone();
        let empty = div()
            .text_size(text_px(text::SM.size))
            .text_color(theme.palette.text_faint)
            .child(t(&msg!("forges-noBody"), cx));
        div()
            .id("forge-detail")
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .gap(px(16.0))
            .p(px(16.0))
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_start()
                    .gap(px(12.0))
                    .child(
                        div()
                            .id("forge-detail-title")
                            .accessible(Role::Heading, self.title.clone())
                            .flex_1()
                            .min_w_0()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.title.clone()),
                    )
                    .child(
                        Button::new("forge-detail-open", msg!("forges-open", name = self.kind))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Secondary)
                            .icon(IconName::ExternalLink)
                            .on_click(move |_, _, cx| cx.open_url(&url)),
                    ),
            )
            .child(div().flex_none().child(match &self.body {
                Some(body) => body.clone().into_any_element(),
                None => empty.into_any_element(),
            }))
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(&msg!("forges-commentsTitle"), cx)),
            )
            .children(self.comments(&theme, cx))
            .scrollbar()
    }
}
