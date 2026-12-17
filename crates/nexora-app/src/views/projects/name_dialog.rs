//! A dialog that asks for a name: a saved view, a new tag.

use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, ParentElement, Render,
    Styled, Subscription, Window, div, px,
};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::text_input::{Changed, Submitted};
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::input::TextField;
use nexora_widgets::{Button, ButtonVariant};

/// The name typed; `None` when cancelled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named(pub Option<String>);

/// What the dialog shows.
#[derive(Clone, Debug)]
pub struct NameSpec {
    /// Title.
    pub title: Msg,
    /// Sentence below the title.
    pub description: Option<Msg>,
    /// Label of the field.
    pub label: Msg,
    /// Label of the confirm button.
    pub confirm: Msg,
    /// Longest name, in characters.
    pub max: usize,
}

/// Asks for a name. It opens itself when created and closes when answered.
pub struct NameDialog {
    spec: NameSpec,
    field: Entity<TextField>,
    name: String,
    cancel: FocusHandle,
    save: FocusHandle,
    answered: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for NameDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NameDialog").finish_non_exhaustive()
    }
}

impl EventEmitter<Named> for NameDialog {}

impl NameDialog {
    /// Opens the dialog.
    pub fn new(spec: NameSpec, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| TextField::new(spec.label.clone(), Text::data(""), window, cx));
        let max = spec.max;
        let subscriptions = vec![
            cx.subscribe(&field, move |this: &mut Self, _, e: &Changed, cx| {
                this.name = e.0.chars().take(max).collect();
                cx.notify();
            }),
            cx.subscribe_in(&field, window, |this: &mut Self, _, _: &Submitted, window, cx| {
                this.answer(true, window, cx);
            }),
        ];
        let (cancel, save) = (cx.focus_handle(), cx.focus_handle());
        let first = field.focus_handle(cx);
        dialog::open(vec![first.clone(), cancel.clone(), save.clone()], window, cx);
        window.focus(&first, cx);
        Self {
            spec,
            field,
            name: String::new(),
            cancel,
            save,
            answered: false,
            _subscriptions: subscriptions,
        }
    }

    fn answer(&mut self, save: bool, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.trim().to_string();
        if self.answered || (save && name.is_empty()) {
            return;
        }
        self.answered = true;
        dialog::close(window, cx);
        cx.emit(Named(save.then_some(name)));
    }
}

impl Render for NameDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = self.name.trim().is_empty();
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("name-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(|this, _, window, cx| this.answer(false, window, cx))),
            )
            .child(
                Button::new("name-save", self.spec.confirm.clone())
                    .variant(ButtonVariant::Primary)
                    .disabled(empty)
                    .track_focus(&self.save)
                    .on_click(cx.listener(|this, _, window, cx| this.answer(true, window, cx))),
            );
        let this = cx.entity().downgrade();
        let mut dialog = Dialog::new(self.spec.title.clone()).size(DialogSize::Sm);
        if let Some(description) = self.spec.description.clone() {
            dialog = dialog.description(description);
        }
        dialog
            .body(nexora_widgets::field::Field::new(
                self.spec.label.clone(),
                self.field.clone(),
            ))
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.answer(false, window, cx));
            })
    }
}
