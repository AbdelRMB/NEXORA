//! A dialog that asks for one line of text: a repository, a number, a
//! name. What is typed is checked by whoever asked.

use gpui::{
    AppContext, Context, Entity, EventEmitter, Focusable, IntoElement, ParentElement, Render, Styled, Window,
    div,
};
use nexora_i18n::{Text, msg};
use nexora_ui::scale::px;
use nexora_ui::text_input::Changed;
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::{Button, ButtonVariant};

/// The text typed, trimmed; `None` when cancelled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptAnswer(pub Option<String>);

/// What the dialog says.
#[derive(Clone, Debug)]
pub struct Prompt {
    /// Its title.
    pub title: Text,
    /// A sentence below it.
    pub description: Option<Text>,
    /// The label of the field.
    pub label: Text,
    /// What the field holds as an example.
    pub hint: Text,
    /// The label of the button that answers.
    pub confirm: Text,
}

/// Asks for one line of text.
pub struct PromptDialog {
    prompt: Prompt,
    field: Entity<TextField>,
    answered: bool,
    _changed: gpui::Subscription,
}

impl std::fmt::Debug for PromptDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PromptDialog").finish_non_exhaustive()
    }
}

impl EventEmitter<PromptAnswer> for PromptDialog {}

impl PromptDialog {
    /// Opens the dialog, the field focused.
    pub fn new(prompt: Prompt, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| TextField::new(prompt.label.clone(), prompt.hint.clone(), window, cx));
        let changed = cx.subscribe(&field, |_, _, _: &Changed, cx| cx.notify());
        let first = field.focus_handle(cx);
        dialog::open(vec![first.clone(), cx.focus_handle()], window, cx);
        window.focus(&first, cx);
        Self {
            prompt,
            field,
            answered: false,
            _changed: changed,
        }
    }

    /// Starts from `text`, to be changed.
    pub fn fill(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.field.update(cx, |f, cx| f.set_text(text, window, cx));
    }

    fn answer(&mut self, ok: bool, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.field.read(cx).text(cx).trim().to_string();
        if self.answered || (ok && text.is_empty()) {
            return;
        }
        self.answered = true;
        dialog::close(window, cx);
        cx.emit(PromptAnswer(ok.then_some(text)));
    }
}

impl Render for PromptDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = self.field.read(cx).text(cx).trim().is_empty();
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("prompt-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|this, _, window, cx| this.answer(false, window, cx))),
            )
            .child(
                Button::new("prompt-ok", self.prompt.confirm.clone())
                    .variant(ButtonVariant::Primary)
                    .disabled(empty)
                    .on_click(cx.listener(|this, _, window, cx| this.answer(true, window, cx))),
            );
        let mut d = Dialog::new(self.prompt.title.clone()).size(DialogSize::Sm);
        if let Some(description) = self.prompt.description.clone() {
            d = d.description(description);
        }
        let this = cx.entity().downgrade();
        d.body(Field::new(self.prompt.label.clone(), self.field.clone()))
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.answer(false, window, cx));
            })
    }
}
