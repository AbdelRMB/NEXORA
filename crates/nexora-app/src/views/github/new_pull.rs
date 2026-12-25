//! The dialog that opens a pull request from the current branch: a form
//! already filled, then a summary to confirm. Nothing is pushed nor sent to
//! GitHub before the confirmation.

use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::NewPull;
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::choice::Checkbox;
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::markdown_editor::MarkdownEditor;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::{Button, ButtonVariant};

use crate::github::{GitHubService, PullDraft, PushFirst};
use crate::views::github::reactions::writing;

/// Visible lines of the description.
const BODY_ROWS: usize = 8;

/// The dialog was closed; with the number of the pull request opened, if
/// any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewPullClosed(pub Option<u64>);

/// The dialog.
#[allow(clippy::struct_excessive_bools, reason = "independent states of the form")]
pub struct NewPullDialog {
    github: GitHubService,
    project: String,
    from: PullDraft,
    base: Entity<Select>,
    base_value: String,
    title: Entity<TextField>,
    body: Entity<MarkdownEditor>,
    draft: bool,
    confirming: bool,
    busy: bool,
    error: Option<AppError>,
    cancel: FocusHandle,
    confirm: FocusHandle,
    closed: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for NewPullDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NewPullDialog")
            .field("project", &self.project)
            .field("confirming", &self.confirming)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<NewPullClosed> for NewPullDialog {}

impl NewPullDialog {
    /// Opens the dialog, filled with `from`.
    pub fn new(
        github: GitHubService,
        project: String,
        from: PullDraft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let options = from
            .bases
            .iter()
            .map(|b| SelectOption::new(b.clone(), Text::data(b.clone())))
            .collect();
        let base_value = from.base.clone();
        let chosen = (!base_value.is_empty()).then(|| SharedString::from(base_value.clone()));
        let base = cx.new(|cx| {
            Select::new("new-pull-base", msg!("github-newPull-base"), options, chosen, cx).searchable()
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
        title.update(cx, |f, cx| f.set_text(&from.title, window, cx));
        body.update(cx, |f, cx| f.set_text(&from.body, window, cx));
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
            from,
            base,
            base_value,
            title,
            body,
            draft: false,
            confirming: false,
            busy: false,
            error: None,
            cancel: cx.focus_handle(),
            confirm: cx.focus_handle(),
            closed: false,
            _subscriptions: subscriptions,
        };
        dialog::open(this.focus_order(cx), window, cx);
        window.focus(&this.title.focus_handle(cx), cx);
        this
    }

    fn focus_order(&self, cx: &gpui::App) -> Vec<FocusHandle> {
        let mut order = Vec::new();
        if !self.confirming {
            order.push(self.base.focus_handle(cx));
            order.push(self.title.focus_handle(cx));
            order.push(self.body.focus_handle(cx));
        }
        order.push(self.cancel.clone());
        order.push(self.confirm.clone());
        order
    }

    fn request(&self, cx: &gpui::App) -> NewPull {
        NewPull {
            base: self.base_value.clone(),
            head: self.from.head.clone(),
            title: self.title.read(cx).text(cx).trim().to_string(),
            body: self.body.read(cx).text(cx).to_string(),
            draft: self.draft,
        }
    }

    fn close(&mut self, created: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed || (self.busy && created.is_none()) {
            return;
        }
        self.closed = true;
        dialog::close(window, cx);
        cx.emit(NewPullClosed(created));
    }

    /// Goes to the summary, or back to the form.
    fn step(&mut self, confirming: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || (confirming && self.request(cx).validate().is_err()) {
            return;
        }
        self.confirming = confirming;
        self.error = None;
        dialog::set_focus_order(self.focus_order(cx), cx);
        let first = if confirming {
            self.cancel.clone()
        } else {
            self.title.focus_handle(cx)
        };
        window.focus(&first, cx);
        cx.notify();
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || !self.confirming {
            return;
        }
        self.busy = true;
        self.error = None;
        let (github, project, from, new) = (
            self.github.clone(),
            self.project.clone(),
            self.from.clone(),
            self.request(cx),
        );
        let task = cx.background_spawn(async move { github.create_pull_request(&project, &from, &new) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(pull) => this.close(Some(pull.number), window, cx),
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// What the push before the pull request sends, if it needs one.
    fn push_line(&self) -> Option<Msg> {
        let (branch, remote) = (self.from.head.clone(), self.from.remote.clone());
        match self.from.push {
            PushFirst::No => None,
            PushFirst::Publish => Some(msg!(
                "github-newPull-willPublish",
                branch = branch,
                remote = remote
            )),
            PushFirst::Commits(count) => Some(msg!(
                "github-newPull-willPush",
                count = i64::from(count),
                branch = branch,
                remote = remote
            )),
        }
    }

    fn form(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let this = cx.entity().downgrade();
        let same = self.base_value == self.from.head;
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                Field::new(msg!("github-newPull-base"), self.base.clone())
                    .description(msg!("github-newPull-from", branch = self.from.head.clone()))
                    .error(same.then(|| msg!("github-newPull-sameBranch").into())),
            )
            .child(Field::new(msg!("github-newPull-title"), self.title.clone()))
            .child(Field::new(msg!("github-newPull-body"), self.body.clone()))
            .child(
                Checkbox::new("new-pull-draft", msg!("github-newPull-draft"), self.draft).on_change(
                    move |on, _, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.draft = on;
                            cx.notify();
                        });
                    },
                ),
            )
            .children(self.push_line().map(|line| {
                div()
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_muted)
                    .child(t(&line, cx))
            }))
    }

    fn summary(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let new = self.request(cx);
        let opens = if new.draft {
            msg!(
                "github-newPull-willOpenDraft",
                repository = self.from.repository.clone(),
                head = new.head.clone(),
                base = new.base.clone()
            )
        } else {
            msg!(
                "github-newPull-willOpen",
                repository = self.from.repository.clone(),
                head = new.head.clone(),
                base = new.base.clone()
            )
        };
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .children(self.push_line().map(|line| div().child(t(&line, cx))))
            .child(div().child(t(&opens, cx)))
            .child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(theme.palette.border)
                    .child(new.title),
            )
            .child(
                div()
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_muted)
                    .child(t(&msg!("github-newPull-visible"), cx)),
            )
    }
}

impl Render for NewPullDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        let confirming = self.confirming;
        let content = if confirming {
            self.summary(&theme, cx)
        } else {
            self.form(&theme, cx)
        };
        let error = self.error.as_ref().map(|e| {
            let message = t(&Msg::error(e), cx);
            div()
                .id("new-pull-error")
                .accessible(Role::Alert, message.clone())
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.danger)
                .child(message)
        });
        let (left, right) = if confirming {
            let create = if self.from.push == PushFirst::No {
                msg!("github-newPull-create")
            } else {
                msg!("github-newPull-pushAndCreate")
            };
            (msg!("github-newPull-back"), create)
        } else {
            (msg!("ui-confirm-cancel"), msg!("github-newPull-review"))
        };
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("new-pull-cancel", left)
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.busy)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.confirming {
                            this.step(false, window, cx);
                        } else {
                            this.close(None, window, cx);
                        }
                    })),
            )
            .child(
                Button::new("new-pull-confirm", right)
                    .variant(ButtonVariant::Primary)
                    .disabled(self.request(cx).validate().is_err())
                    .loading(self.busy)
                    .track_focus(&self.confirm)
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.confirming {
                            this.create(window, cx);
                        } else {
                            this.step(true, window, cx);
                        }
                    })),
            );
        Dialog::new(if confirming {
            msg!("github-newPull-confirmTitle")
        } else {
            msg!("github-newPull-dialogTitle")
        })
        .size(DialogSize::Md)
        .body(content.when_some(error, ParentElement::child))
        .footer(footer)
        .on_close(move |window, cx| {
            let _ = this.update(cx, |d, cx| d.close(None, window, cx));
        })
    }
}
