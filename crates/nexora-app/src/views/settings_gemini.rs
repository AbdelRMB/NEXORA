//! Settings › Git › Commit messages: the Gemini key, its test and its
//! removal. The key is written to the vault and never shown again.

use gpui::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Role, Styled,
    Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconName, IconSize};

use super::settings::section;
use crate::assistant::Assistant;

/// Where Google gives keys.
const KEYS_URL: &str = "https://aistudio.google.com/apikey";

/// The Gemini key of the settings.
pub struct GeminiSettings {
    assistant: Assistant,
    field: Entity<TextField>,
    /// Whether a key is stored; `None` until the vault answered.
    stored: Option<bool>,
    busy: bool,
    /// The last test, or why the key could not be stored.
    result: Option<Result<(), AppError>>,
    confirm: Option<Entity<ConfirmDialog>>,
    subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for GeminiSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeminiSettings").finish_non_exhaustive()
    }
}

impl GeminiSettings {
    /// The section; the vault is read in the background.
    pub fn new(assistant: Assistant, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| TextField::masked(msg!("settings-gemini-key"), Text::data(""), window, cx));
        let subscriptions = vec![
            cx.subscribe_in(&field, window, |this: &mut Self, _, _: &Submitted, window, cx| {
                this.save(window, cx);
            }),
            cx.subscribe(&field, |_, _, _: &Changed, cx| cx.notify()),
        ];
        let mut this = Self {
            assistant,
            field,
            stored: None,
            busy: false,
            result: None,
            confirm: None,
            subscriptions,
        };
        this.run(cx, Assistant::has_key, |this, result, _| match result {
            Ok(stored) => this.stored = Some(stored),
            Err(e) => this.result = Some(Err(e)),
        });
        this
    }

    fn run<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(&Assistant) -> Result<T, AppError> + Send + 'static,
        then: impl FnOnce(&mut Self, Result<T, AppError>, &mut Context<Self>) + 'static,
    ) {
        self.busy = true;
        let assistant = self.assistant.clone();
        let task = cx.background_spawn(async move { work(&assistant) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                then(this, result, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Stores the key typed, then tests it. A key Google refuses is kept:
    /// a new one may need a minute before it works.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = self.field.read(cx).text(cx).trim().to_string();
        if key.is_empty() || self.busy {
            return;
        }
        self.result = None;
        self.field.update(cx, |f, cx| f.set_text("", window, cx));
        self.run(
            cx,
            move |a| a.set_key(&key),
            |this, result, cx| match result {
                Ok(()) => {
                    this.stored = Some(true);
                    this.test(cx);
                }
                Err(e) => this.result = Some(Err(e)),
            },
        );
    }

    fn test(&mut self, cx: &mut Context<Self>) {
        self.result = None;
        self.run(cx, Assistant::test, |this, result, _| this.result = Some(result));
    }

    fn ask_remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(
            msg!("settings-gemini-removeTitle"),
            msg!("settings-gemini-remove"),
        );
        spec.description = Some(msg!("settings-gemini-removeDescription").into());
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        self.subscriptions.push(
            cx.subscribe(&dialog, |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    this.remove(cx);
                }
                cx.notify();
            }),
        );
        self.confirm = Some(dialog);
        cx.notify();
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        self.result = None;
        self.run(cx, Assistant::remove_key, |this, result, cx| match result {
            Ok(()) => {
                this.stored = Some(false);
                Toasts::success(msg!("settings-gemini-removed"), ToastOptions::default(), cx);
            }
            Err(e) => this.result = Some(Err(e)),
        });
    }

    /// What is known of the key: the last test, else whether there is one.
    fn status(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let palette = &cx.global::<Theme>().palette;
        let (icon, color, role, message) = match &self.result {
            Some(Ok(())) => (
                IconName::CircleCheck,
                palette.success,
                Role::Status,
                msg!("settings-gemini-works"),
            ),
            Some(Err(e)) => (IconName::CircleX, palette.danger, Role::Alert, Msg::error(e)),
            None if self.stored == Some(true) => (
                IconName::KeyRound,
                palette.text_muted,
                Role::Status,
                msg!("settings-gemini-stored"),
            ),
            None => return None,
        };
        let label = t(&message, cx);
        Some(
            div()
                .id("gemini-status")
                .accessible(role, label.clone())
                .flex()
                .items_start()
                .gap(px(8.0))
                .text_size(text_px(text::SM.size))
                .text_color(color)
                .child(
                    div()
                        .flex_none()
                        .pt(px(2.0))
                        .child(Icon::new(icon).size(IconSize::Sm).color(color)),
                )
                .child(div().flex_1().min_w_0().child(label)),
        )
    }

    fn buttons(&self, stored: bool, cx: &Context<Self>) -> impl IntoElement {
        let typed = !self.field.read(cx).text(cx).trim().is_empty();
        div()
            .flex()
            .flex_wrap()
            .gap(px(8.0))
            .child(
                Button::new("gemini-save", msg!("settings-gemini-save"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Primary)
                    .disabled(!typed || self.busy)
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
            .when(stored, |d| {
                d.child(
                    Button::new("gemini-test", msg!("settings-gemini-test"))
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Secondary)
                        .loading(self.busy)
                        .on_click(cx.listener(|this, _, _, cx| this.test(cx))),
                )
                .child(
                    Button::new("gemini-remove", msg!("settings-gemini-remove"))
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .disabled(self.busy)
                        .on_click(cx.listener(|this, _, window, cx| this.ask_remove(window, cx))),
                )
            })
            .child(
                Button::new("gemini-get", msg!("settings-gemini-get"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .icon(IconName::ExternalLink)
                    .on_click(|_, _, cx| cx.open_url(KEYS_URL)),
            )
    }
}

impl Render for GeminiSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.global::<Theme>().palette.text_muted;
        let stored = self.stored == Some(true);
        let label = if stored {
            msg!("settings-gemini-replace")
        } else {
            msg!("settings-gemini-key")
        };
        let content = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(Field::new(
                label,
                div().max_w(px(420.0)).child(self.field.clone()),
            ))
            .children(self.status(cx))
            .child(self.buttons(stored, cx))
            .child(
                div()
                    .text_size(text_px(text::XS.size))
                    .text_color(muted)
                    .child(t(&msg!("settings-gemini-privacy"), cx)),
            );
        div()
            .child(section(
                &msg!("settings-gemini-title"),
                Some(&msg!("settings-gemini-description")),
                content,
                cx,
            ))
            .children(self.confirm.clone())
    }
}
