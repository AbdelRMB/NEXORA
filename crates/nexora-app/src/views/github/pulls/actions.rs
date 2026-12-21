//! The actions on the pull request shown, at the bottom of its
//! conversation: comment, close or reopen, merge. Each change on GitHub is
//! confirmed first; the merge only happens if the branch did not move
//! since it was shown.

use gpui::{
    AnyElement, AnyView, AppContext, Context, Entity, IntoElement, ParentElement, Styled, Subscription,
    Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{MergeMethod, PullStatus};
use nexora_i18n::{Msg, msg};
use nexora_ui::scale::px;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::Theme;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::input::TextField;
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use super::super::meta::{MetaClosed, MetaDialog, MetaTarget};
use super::edit::{EditPullClosed, EditPullDialog};
use super::{Loading, PullChanged, PullView, Shown};

/// What is sent to GitHub.
enum Action {
    Comment(String),
    SetOpen(bool),
    /// Draft (`true`) or ready, with the GraphQL identifier.
    Draft(bool, String),
    Merge(MergeMethod, String),
}

/// The state of the actions of a [`PullView`].
pub(super) struct Actions {
    comment: Entity<TextField>,
    menu: Entity<Menu>,
    confirm: Option<Entity<ConfirmDialog>>,
    editing: Option<Entity<EditPullDialog>>,
    meta: Option<Entity<MetaDialog>>,
    sending: bool,
    subscriptions: Vec<Subscription>,
}

const fn method_label(method: MergeMethod) -> Msg {
    match method {
        MergeMethod::Merge => msg!("github-pulls-merge-merge"),
        MergeMethod::Squash => msg!("github-pulls-merge-squash"),
        MergeMethod::Rebase => msg!("github-pulls-merge-rebase"),
    }
}

impl Actions {
    pub(super) fn new(window: &mut Window, cx: &mut Context<PullView>) -> Self {
        let comment = cx.new(|cx| {
            TextField::multiline(
                msg!("github-pulls-comment"),
                msg!("github-pulls-commentPlaceholder"),
                3,
                window,
                cx,
            )
        });
        let menu = cx.new(|cx| Menu::new(msg!("github-pulls-mergeMethods"), Vec::new(), cx));
        let subscriptions = vec![
            cx.subscribe_in(
                &menu,
                window,
                |this: &mut PullView, _, chosen: &MenuChosen, window, cx| {
                    let method = match chosen.0.as_ref() {
                        "squash" => MergeMethod::Squash,
                        "rebase" => MergeMethod::Rebase,
                        _ => MergeMethod::Merge,
                    };
                    this.ask_merge(method, window, cx);
                },
            ),
            cx.subscribe(&comment, |_: &mut PullView, _, _: &Changed, cx| cx.notify()),
        ];
        Self {
            comment,
            menu,
            confirm: None,
            editing: None,
            meta: None,
            sending: false,
            subscriptions,
        }
    }

    /// The dialogs shown: a confirmation, the edit form.
    pub(super) fn dialogs(&self) -> Vec<AnyView> {
        let confirm = self.confirm.clone().map(AnyView::from);
        let editing = self.editing.clone().map(AnyView::from);
        let meta = self.meta.clone().map(AnyView::from);
        confirm.into_iter().chain(editing).chain(meta).collect()
    }
}

impl PullView {
    fn shown_pull(&self) -> Option<&nexora_github::PullRequest> {
        match &self.shown {
            Loading::Ready(shown) => Some(&shown.detail.pull),
            _ => None,
        }
    }

    /// Asks `spec`, then sends `action`.
    fn ask(&mut self, spec: Confirmation, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let mut action = Some(action);
        self.actions.subscriptions.push(cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, window, cx| {
                this.actions.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed
                    && let Some(action) = action.take()
                {
                    this.send(action, window, cx);
                }
                cx.notify();
            },
        ));
        self.actions.confirm = Some(dialog);
        cx.notify();
    }

    fn ask_merge(&mut self, method: MergeMethod, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pull) = self.shown_pull() else {
            return;
        };
        let how = match method {
            MergeMethod::Merge => msg!("github-pulls-mergeHow-merge"),
            MergeMethod::Squash => msg!("github-pulls-mergeHow-squash"),
            MergeMethod::Rebase => msg!("github-pulls-mergeHow-rebase", base = pull.base.branch.clone()),
        };
        let mut spec = Confirmation::new(
            msg!("github-pulls-mergeTitle", number = pull.number),
            method_label(method),
        );
        spec.danger = false;
        spec.consequences = vec![
            msg!(
                "github-pulls-mergeWhat",
                head = pull.head.label.clone(),
                base = pull.base.branch.clone()
            )
            .into(),
            how.into(),
        ];
        let action = Action::Merge(method, pull.head.sha.clone());
        self.ask(spec, action, window, cx);
    }

    fn ask_set_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pull) = self.shown_pull() else {
            return;
        };
        let number = pull.number;
        let mut spec = if open {
            let mut spec = Confirmation::new(
                msg!("github-pulls-reopenTitle", number = number),
                msg!("github-pulls-reopen"),
            );
            spec.danger = false;
            spec.consequences = vec![msg!("github-pulls-reopenWhat").into()];
            spec
        } else {
            Confirmation::new(
                msg!("github-pulls-closeTitle", number = number),
                msg!("github-pulls-closeConfirm"),
            )
        };
        if !open {
            spec.consequences = vec![msg!("github-pulls-closeWhat").into()];
        }
        self.ask(spec, Action::SetOpen(open), window, cx);
    }

    fn ask_draft(&mut self, draft: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pull) = self.shown_pull() else {
            return;
        };
        let number = pull.number;
        let mut spec = if draft {
            let mut spec = Confirmation::new(
                msg!("github-pulls-toDraftTitle", number = number),
                msg!("github-pulls-toDraft"),
            );
            spec.consequences = vec![msg!("github-pulls-toDraftWhat").into()];
            spec
        } else {
            let mut spec = Confirmation::new(
                msg!("github-pulls-readyTitle", number = number),
                msg!("github-pulls-ready"),
            );
            spec.consequences = vec![msg!("github-pulls-readyWhat").into()];
            spec
        };
        spec.danger = false;
        let action = Action::Draft(draft, pull.node_id.clone());
        self.ask(spec, action, window, cx);
    }

    /// Opens the form that changes the pull request, once its possible
    /// bases are read.
    pub(super) fn open_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pull) = self.shown_pull().cloned() else {
            return;
        };
        if self.actions.editing.is_some() || self.actions.sending {
            return;
        }
        let (github, project) = (self.github.clone(), self.project.clone());
        let base = pull.base.branch.clone();
        let task = cx.background_spawn(async move { github.pull_bases(&project, &base) });
        cx.spawn_in(window, async move |this, cx| {
            let bases = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                // Without the local branches, the base can still be kept.
                let bases = bases.unwrap_or_else(|_| vec![pull.base.branch.clone()]);
                let (github, project) = (this.github.clone(), this.project.clone());
                let dialog = cx.new(|cx| EditPullDialog::new(github, project, &pull, &bases, window, cx));
                this.actions.subscriptions.push(cx.subscribe(
                    &dialog,
                    move |this: &mut Self, _, closed: &EditPullClosed, cx| {
                        this.actions.editing = None;
                        if closed.0 {
                            let done = msg!("github-pulls-edited", number = pull.number);
                            Toasts::success(done, ToastOptions::default(), cx);
                            this.load(true, cx);
                            cx.emit(PullChanged);
                        }
                        cx.notify();
                    },
                ));
                this.actions.editing = Some(dialog);
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens the form of the reviewers, assignees, labels and milestone.
    pub(super) fn open_meta(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pull) = self.shown_pull().cloned() else {
            return;
        };
        if self.actions.meta.is_some() || self.actions.sending {
            return;
        }
        let (github, project) = (self.github.clone(), self.project.clone());
        let dialog = cx.new(|cx| MetaDialog::new(github, project, MetaTarget::pull(&pull), window, cx));
        let number = pull.number;
        self.actions.subscriptions.push(cx.subscribe(
            &dialog,
            move |this: &mut Self, _, closed: &MetaClosed, cx| {
                this.actions.meta = None;
                if closed.0 {
                    let done = msg!("github-pulls-edited", number = number);
                    Toasts::success(done, ToastOptions::default(), cx);
                    this.load(true, cx);
                    cx.emit(PullChanged);
                }
                cx.notify();
            },
        ));
        self.actions.meta = Some(dialog);
        cx.notify();
    }

    fn send_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let body = self.actions.comment.read(cx).text(cx).trim().to_string();
        if body.is_empty() || self.actions.sending {
            return;
        }
        self.send(Action::Comment(body), window, cx);
    }

    fn send(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some(number) = self.number else {
            return;
        };
        self.actions.sending = true;
        let (github, project) = (self.github.clone(), self.project.clone());
        let (done, comment) = match &action {
            Action::Comment(_) => (msg!("github-pulls-commented"), true),
            Action::SetOpen(true) => (msg!("github-pulls-reopened", number = number), false),
            Action::SetOpen(false) => (msg!("github-pulls-closed", number = number), false),
            Action::Draft(true, _) => (msg!("github-pulls-nowDraft", number = number), false),
            Action::Draft(false, _) => (msg!("github-pulls-nowReady", number = number), false),
            Action::Merge(..) => (msg!("github-pulls-merged", number = number), false),
        };
        let task = cx.background_spawn(async move {
            match action {
                Action::Comment(body) => github.comment_pull(&project, number, &body).map(drop),
                Action::SetOpen(open) => github.set_pull_open(&project, number, open),
                Action::Draft(draft, node) => github.set_pull_draft(&node, draft),
                Action::Merge(method, sha) => github.merge_pull(&project, number, method, &sha),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result: Result<(), AppError> = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.actions.sending = false;
                match result {
                    Ok(()) => {
                        Toasts::success(done, ToastOptions::default(), cx);
                        if comment {
                            this.actions
                                .comment
                                .update(cx, |f, cx| f.set_text("", window, cx));
                        }
                        // GitHub has changed: read it again, here and in the list.
                        this.load(true, cx);
                        cx.emit(PullChanged);
                    }
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The comment box and the buttons below the conversation.
    pub(super) fn actions_footer(&self, shown: &Shown, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let pull = &shown.detail.pull;
        let status = pull.status();
        // Nothing is sent from a state that may be out of date.
        let sending = self.actions.sending || shown.stage != super::Stage::Complete;
        let empty = self.actions.comment.read(cx).text(cx).trim().is_empty();
        let open = matches!(status, PullStatus::Open | PullStatus::Draft);
        let set_open = match status {
            PullStatus::Open | PullStatus::Draft => Some(
                Button::new("github-pull-close", msg!("github-pulls-close"))
                    .icon(IconName::CircleX)
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .disabled(sending)
                    .on_click(cx.listener(|this, _, window, cx| this.ask_set_open(false, window, cx))),
            ),
            PullStatus::Closed => Some(
                Button::new("github-pull-reopen", msg!("github-pulls-reopen"))
                    .icon(IconName::RotateCcw)
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .disabled(sending)
                    .on_click(cx.listener(|this, _, window, cx| this.ask_set_open(true, window, cx))),
            ),
            PullStatus::Merged => None,
        };
        let draft_button = Self::draft_button(status, sending, cx);
        // A draft must be marked ready first; conflicts block the merge.
        let can_merge = status == PullStatus::Open && pull.mergeable != Some(false) && !sending;
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(8.0))
            .p(px(12.0))
            .border_t_1()
            .border_color(theme.palette.border)
            .child(self.actions.comment.clone())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .children(set_open)
                    .children(draft_button)
                    .child(div().flex_1())
                    .when(open, |d| {
                        d.child(
                            div()
                                .child(
                                    Button::new("github-pull-merge", msg!("github-pulls-merge"))
                                        .icon(IconName::Merge)
                                        .size(ButtonSize::Sm)
                                        .disabled(!can_merge)
                                        .on_click(cx.listener(
                                            |this, event: &gpui::ClickEvent, window, cx| {
                                                let keyboard = event.is_keyboard();
                                                let entries = [
                                                    MergeMethod::Merge,
                                                    MergeMethod::Squash,
                                                    MergeMethod::Rebase,
                                                ]
                                                .into_iter()
                                                .map(|m| {
                                                    MenuEntry::Item(MenuItem::new(
                                                        m.as_str(),
                                                        method_label(m),
                                                    ))
                                                })
                                                .collect();
                                                this.actions.menu.update(cx, |m, cx| {
                                                    m.set_entries(entries, cx);
                                                    m.open_below(keyboard, window, cx);
                                                });
                                            },
                                        )),
                                )
                                .child(self.actions.menu.clone()),
                        )
                    })
                    .child(
                        Button::new("github-pull-comment", msg!("github-pulls-commentSend"))
                            .variant(ButtonVariant::Primary)
                            .size(ButtonSize::Sm)
                            .disabled(empty || sending)
                            .on_click(cx.listener(|this, _, window, cx| this.send_comment(window, cx))),
                    ),
            )
            .into_any_element()
    }

    fn draft_button(status: PullStatus, sending: bool, cx: &mut Context<Self>) -> Option<Button> {
        match status {
            PullStatus::Draft => Some(
                Button::new("github-pull-ready", msg!("github-pulls-ready"))
                    .icon(IconName::CircleCheck)
                    .size(ButtonSize::Sm)
                    .disabled(sending)
                    .on_click(cx.listener(|this, _, window, cx| this.ask_draft(false, window, cx))),
            ),
            PullStatus::Open => Some(
                Button::new("github-pull-draft", msg!("github-pulls-toDraft"))
                    .icon(IconName::Circle)
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .disabled(sending)
                    .on_click(cx.listener(|this, _, window, cx| this.ask_draft(true, window, cx))),
            ),
            _ => None,
        }
    }
}
