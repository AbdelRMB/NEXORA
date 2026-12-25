//! What the server answered: its status, its body, its headers.

use gpui::{
    AnyElement, ClipboardItem, Context, InteractiveElement, IntoElement, ParentElement, Role, Styled, div,
};
use nexora_i18n::{Msg, Text, msg};
use nexora_requests::Answer;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::feedback::{Badge, EmptyState, Spinner, Tone};
use nexora_widgets::navigation::{TabItem, Tabs, TabsVariant};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{ButtonSize, ButtonVariant, IconButton, IconName};

use super::{RequestsView, Sent};

/// The part of the answer shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Body,
    Headers,
}

/// What a status is worth.
const fn tone(status: u16) -> Tone {
    match status {
        200..=299 => Tone::Success,
        300..=399 => Tone::Info,
        400..=499 => Tone::Warning,
        500..=599 => Tone::Danger,
        _ => Tone::Neutral,
    }
}

fn headers(answer: &Answer) -> String {
    let lines: Vec<String> = answer.headers.iter().map(|(k, v)| format!("{k}: {v}")).collect();
    lines.join("\n")
}

fn centred(child: impl IntoElement) -> AnyElement {
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .items_center()
        .justify_center()
        .child(child)
        .into_any_element()
}

impl RequestsView {
    pub(super) fn show_answer(&mut self, answer: &Answer, cx: &mut Context<Self>) {
        let (text, language) = match self.answer_part {
            Part::Body => answer.pretty().unwrap_or_default(),
            Part::Headers => (headers(answer), "text"),
        };
        self.answer_text
            .update(cx, |v, cx| v.set_text(&text, language, true, cx));
    }

    fn choose_part(&mut self, part: Part, cx: &mut Context<Self>) {
        self.answer_part = part;
        if let Sent::Answered(answer) = &self.sent {
            let answer = answer.clone();
            self.show_answer(&answer, cx);
        }
        cx.notify();
    }

    fn copy_answer(&self, cx: &mut Context<Self>) {
        let Sent::Answered(answer) = &self.sent else {
            return;
        };
        let text = match self.answer_part {
            Part::Body => answer.pretty().map(|(text, _)| text),
            Part::Headers => Some(headers(answer)),
        };
        if let Some(text) = text {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            Toasts::success(msg!("requests-copied"), ToastOptions::default(), cx);
        }
    }

    pub(super) fn answer(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let area = div()
            .id("request-answer")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .border_t_1()
            .border_color(p.border);
        match &self.sent {
            Sent::Nothing => area
                .child(centred(
                    div()
                        .text_size(text_px(text::SM.size))
                        .text_color(p.text_faint)
                        .child(t(&msg!("requests-notSent"), cx)),
                ))
                .into_any_element(),
            Sent::Waiting => area.child(centred(Spinner::new())).into_any_element(),
            Sent::Failed(e) => {
                let message = t(&Msg::error(e), cx);
                area.child(centred(
                    div()
                        .id("request-failed")
                        .accessible(Role::Alert, message.clone())
                        .max_w(px(560.0))
                        .px(px(16.0))
                        .text_size(text_px(text::SM.size))
                        .text_color(p.danger)
                        .child(message),
                ))
                .into_any_element()
            }
            Sent::Answered(answer) => area
                .child(self.answer_bar(answer, theme, cx))
                .child(self.answer_body(answer))
                .into_any_element(),
        }
    }

    fn answer_bar(&self, answer: &Answer, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let format = Format::of(cx);
        let size = format.bytes(answer.body.len() as u64);
        #[allow(clippy::cast_precision_loss, reason = "a duration to read")]
        let time = format.duration(answer.millis as f64);
        let status = format!("{} {}", answer.status, answer.reason).trim().to_string();
        let this = cx.entity().downgrade();
        let tabs = Tabs::new(
            "answer-parts",
            msg!("requests-answer"),
            vec![
                TabItem::new("body", msg!("requests-body")),
                TabItem::new(
                    "headers",
                    msg!("requests-answerHeaders", count = answer.headers.len()),
                ),
            ],
            if self.answer_part == Part::Body {
                "body"
            } else {
                "headers"
            },
        )
        .variant(TabsVariant::Pill)
        .on_select(move |value, _, cx| {
            let part = if value == "headers" {
                Part::Headers
            } else {
                Part::Body
            };
            let _ = this.update(cx, |this, cx| this.choose_part(part, cx));
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(8.0))
            .child(
                div()
                    .id("answer-status")
                    .accessible(Role::Status, status.clone())
                    .flex_none()
                    .child(Badge::new(Text::data(status)).tone(tone(answer.status))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_muted)
                    .child(if answer.cut {
                        t(&msg!("requests-cut", time = time, size = size), cx)
                    } else {
                        t(&msg!("requests-measured", time = time, size = size), cx)
                    }),
            )
            .child(div().flex_none().child(tabs))
            .child(
                IconButton::new("answer-copy", IconName::Copy, msg!("requests-copy"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|this, _, _, cx| this.copy_answer(cx))),
            )
            .into_any_element()
    }

    fn answer_body(&self, answer: &Answer) -> AnyElement {
        if self.answer_part == Part::Body {
            if answer.body.is_empty() {
                return centred(EmptyState::new(IconName::Inbox, msg!("requests-noBody")));
            }
            if answer.text().is_none() {
                let kind = answer.header("content-type").to_string();
                return centred(
                    EmptyState::new(IconName::File, msg!("requests-notText")).description(Text::data(kind)),
                );
            }
        }
        div()
            .flex_1()
            .min_h_0()
            .child(self.answer_text.clone())
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_has_a_tone_and_headers_a_line_each() {
        assert_eq!(tone(204), Tone::Success);
        assert_eq!(tone(302), Tone::Info);
        assert_eq!(tone(404), Tone::Warning);
        assert_eq!(tone(503), Tone::Danger);
        let answer = Answer {
            headers: vec![("a".into(), "1".into()), ("b".into(), "2".into())],
            ..Answer::default()
        };
        assert_eq!(headers(&answer), "a: 1\nb: 2");
    }
}
