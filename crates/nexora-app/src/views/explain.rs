//! Asks the assistant about a commit or the output of a terminal: what
//! would be sent is shown first, and nothing leaves before the button.

use gpui::{
    AnyElement, AppContext, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Render, Role, StatefulInteractiveElement, Styled, Window, div,
};
use nexora_ai::Topic;
use nexora_core::{AppError, ErrorCode};
use nexora_i18n::{Msg, msg};
use nexora_ui::a11y::Accessible as _;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::feedback::Spinner;
use nexora_widgets::markdown::Markdown;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonVariant, IconName};

use crate::assistant::{Assistant, Question};

/// The dialog was closed.
#[derive(Clone, Copy, Debug)]
pub struct Closed;

/// Where the dialog is.
enum Step {
    /// What would be sent is being read.
    Reading,
    /// Shown, waiting for the consent.
    Asking(Question),
    /// Sent.
    Waiting,
    /// The answer, and its text.
    Answered(Entity<Markdown>, String),
    Failed(Msg),
}

/// The question and its answer.
pub struct ExplainDialog {
    assistant: Assistant,
    topic: Topic,
    step: Step,
    focus: FocusHandle,
    closed: bool,
}

impl std::fmt::Debug for ExplainDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExplainDialog").finish_non_exhaustive()
    }
}

impl EventEmitter<Closed> for ExplainDialog {}

impl ExplainDialog {
    /// A question about what `read` gives, called in the background.
    pub fn new(
        assistant: Assistant,
        topic: Topic,
        read: impl FnOnce() -> Result<String, AppError> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        dialog::open(vec![focus.clone()], window, cx);
        window.focus(&focus, cx);
        let asked = assistant.clone();
        let task = cx.background_spawn(async move { asked.question(topic, read) });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| {
                this.step = match found {
                    Ok(question) => Step::Asking(question),
                    // Only files that may hold credentials, or an empty screen.
                    Err(e) if e.code() == ErrorCode::InvalidArgument => {
                        Step::Failed(msg!("views-explain-nothing"))
                    }
                    Err(e) => Step::Failed(Msg::error(&e)),
                };
                cx.notify();
            });
        })
        .detach();
        Self {
            assistant,
            topic,
            step: Step::Reading,
            focus,
            closed: false,
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.closed {
            self.closed = true;
            dialog::close(window, cx);
            cx.emit(Closed);
        }
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Step::Asking(question) = std::mem::replace(&mut self.step, Step::Waiting) else {
            return;
        };
        // The button that had the focus is gone.
        window.focus(&self.focus, cx);
        let assistant = self.assistant.clone();
        let language = nexora_ui::i18n::language(cx).english_name();
        let task = cx.background_spawn(async move { assistant.explain(&question, language) });
        cx.spawn(async move |this, cx| {
            let answer = task.await;
            let _ = this.update(cx, |this, cx| {
                this.step = match answer {
                    Ok(text) => {
                        let view = cx.new(|cx| {
                            Markdown::new(&text, cx)
                                .on_link(|url, _, cx| crate::views::github::external::open(url, cx))
                        });
                        Step::Answered(view, text)
                    }
                    Err(e) => Step::Failed(Msg::error(&e)),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn body(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        match &self.step {
            Step::Reading => div().child(Spinner::new()).into_any_element(),
            Step::Waiting => div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(Spinner::new())
                .child(t(&msg!("views-explain-waiting"), cx))
                .into_any_element(),
            Step::Failed(message) => {
                let message = t(message, cx);
                div()
                    .id("explain-error")
                    .accessible(Role::Alert, message.clone())
                    .text_color(theme.palette.danger)
                    .child(message)
                    .into_any_element()
            }
            Step::Answered(view, _) => view.clone().into_any_element(),
            Step::Asking(question) => div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .text_color(theme.palette.text_muted)
                        .child(t(&msg!("views-explain-consent"), cx)),
                )
                .child(
                    div()
                        .id("explain-sent")
                        .accessible(Role::Group, t(&msg!("views-explain-sent"), cx))
                        .max_h(px(320.0))
                        .overflow_y_scroll()
                        .p(px(10.0))
                        .rounded(px(radius::MD))
                        .border_1()
                        .border_color(theme.palette.border)
                        .bg(theme.palette.bg)
                        .font(nexora_ui::fonts::mono())
                        .text_size(text_px(text::XS.size))
                        .child(question.text().to_string())
                        .scrollbar(),
                )
                .into_any_element(),
        }
    }

    fn footer(&self, cx: &Context<Self>) -> AnyElement {
        let close = |label| {
            Button::new("explain-close", label)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)))
        };
        let row = div().flex().gap(px(8.0));
        match &self.step {
            Step::Asking(_) => row.child(close(msg!("ui-confirm-cancel"))).child(
                Button::new("explain-send", msg!("views-explain-send"))
                    .variant(ButtonVariant::Primary)
                    .icon(IconName::Sparkles)
                    .on_click(cx.listener(|this, _, window, cx| this.send(window, cx))),
            ),
            Step::Answered(_, text) => {
                let text = text.clone();
                row.child(
                    Button::new("explain-copy", msg!("views-explain-copy"))
                        .variant(ButtonVariant::Secondary)
                        .icon(IconName::Copy)
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                            Toasts::success(msg!("views-explain-copied"), ToastOptions::default(), cx);
                        }),
                )
                .child(close(msg!("views-explain-close")))
            }
            _ => row.child(close(msg!("views-explain-close"))),
        }
        .into_any_element()
    }
}

impl Render for ExplainDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        let title = match self.topic {
            Topic::Diff => msg!("views-explain-diff"),
            Topic::Output => msg!("views-explain-output"),
        };
        Dialog::new(title)
            .size(DialogSize::Lg)
            .body(self.body(&theme, cx))
            .footer(self.footer(cx))
            .close_button(&self.focus)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.close(window, cx));
            })
    }
}
