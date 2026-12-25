//! Changes the title, the description or the base branch of a pull
//! request. Only the fields that changed are sent, when the user saves.

use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{PullEdit, PullRequest};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::markdown_editor::MarkdownEditor;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::{Button, ButtonVariant};

use crate::github::GitHubService;
use crate::views::github::reactions::writing;

/// Visible lines of the description.
const BODY_ROWS: usize = 10;

/// The dialog was closed; `true` when the pull request was changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditPullClosed(pub bool);

/// The form that changes a pull request.
pub struct EditPullDialog {
    github: GitHubService,
    project: String,
    number: u64,
    /// The values shown at the start.
    title_was: String,
    body_was: String,
    base_was: String,
    base_value: String,
    title: Entity<TextField>,
    body: Entity<MarkdownEditor>,
    base: Entity<Select>,
    busy: bool,
    error: Option<AppError>,
    cancel: FocusHandle,
    save: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for EditPullDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EditPullDialog")
            .field("number", &self.number)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<EditPullClosed> for EditPullDialog {}

impl EditPullDialog {
    /// The form of `pull`, its base chosen among `bases`.
    pub fn new(
        github: GitHubService,
        project: String,
        pull: &PullRequest,
        bases: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let options = bases
            .iter()
            .map(|b| SelectOption::new(b.clone(), Text::data(b.clone())))
            .collect();
        let base_was = pull.base.branch.clone();
        let chosen = Some(SharedString::from(base_was.clone()));
        let base = cx.new(|cx| {
            Select::new("edit-pull-base", msg!("github-newPull-base"), options, chosen, cx).searchable()
        });
        let title = cx.new(|cx| TextField::new(msg!("github-newPull-title"), Text::data(""), window, cx));
        let body = writing(
            &github,
            &project,
            (msg!("github-newPull-body"), msg!("github-newPull-bodyHint")),
            BODY_ROWS,
            window,
            cx,
        );
        let body_was = pull.body.clone().unwrap_or_default();
        title.update(cx, |f, cx| f.load_text(&pull.title, window, cx));
        body.update(cx, |f, cx| f.load_text(&body_was, window, cx));
        let subscriptions = vec![
            cx.subscribe(&base, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.base_value = e.0.to_string();
                cx.notify();
            }),
            cx.subscribe(&title, |_, _, _: &Changed, cx| cx.notify()),
            cx.subscribe(&body, |_, _, _: &Changed, cx| cx.notify()),
        ];
        let this = Self {
            github,
            project,
            number: pull.number,
            title_was: pull.title.clone(),
            body_was,
            base_value: base_was.clone(),
            base_was,
            title,
            body,
            base,
            busy: false,
            error: None,
            cancel: cx.focus_handle(),
            save: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        let order = vec![
            this.base.focus_handle(cx),
            this.title.focus_handle(cx),
            this.body.focus_handle(cx),
            this.cancel.clone(),
            this.save.clone(),
        ];
        dialog::open(order, window, cx);
        window.focus(&this.title.focus_handle(cx), cx);
        this
    }

    /// The fields that changed.
    fn edit(&self, cx: &gpui::App) -> PullEdit {
        let title = self.title.read(cx).text(cx).trim().to_string();
        let body = self.body.read(cx).text(cx).to_string();
        PullEdit {
            title: (title != self.title_was.trim()).then_some(title),
            body: (body != self.body_was).then_some(body),
            base: (self.base_value != self.base_was).then(|| self.base_value.clone()),
        }
    }

    fn close(changed: bool, window: &mut Window, cx: &mut Context<Self>) {
        dialog::close(window, cx);
        cx.emit(EditPullClosed(changed));
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let edit = self.edit(cx);
        if edit.is_empty() || edit.validate().is_err() || self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let (github, project, number) = (self.github.clone(), self.project.clone(), self.number);
        let task = cx.background_spawn(async move { github.edit_pull(&project, number, &edit) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(()) => Self::close(true, window, cx),
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for EditPullDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let edit = self.edit(cx);
        let title_bad = edit.title.as_deref().is_some_and(str::is_empty);
        let can_save = !edit.is_empty() && edit.validate().is_ok() && !self.busy;
        let error = self.error.as_ref().map(|e| {
            div()
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.danger)
                .child(t(&Msg::error(e), cx))
        });
        let form = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(Field::new(msg!("github-newPull-base"), self.base.clone()))
            .child(
                Field::new(msg!("github-newPull-title"), self.title.clone())
                    .error(title_bad.then(|| msg!("github-pulls-editTitleEmpty").into())),
            )
            .child(Field::new(msg!("github-newPull-body"), self.body.clone()))
            .when_some(error, ParentElement::child);
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("edit-pull-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.busy)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(|_, _, window, cx| Self::close(false, window, cx))),
            )
            .child(
                Button::new("edit-pull-save", msg!("github-pulls-editSave"))
                    .variant(ButtonVariant::Primary)
                    .disabled(!can_save)
                    .loading(self.busy)
                    .track_focus(&self.save)
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            );
        let this = cx.entity().downgrade();
        Dialog::new(msg!("github-pulls-editTitle", number = self.number))
            .size(DialogSize::Md)
            .body(form)
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |_, cx| Self::close(false, window, cx));
            })
    }
}
