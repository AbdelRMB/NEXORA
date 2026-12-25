//! The actions on the pull request shown, at the bottom of its
//! conversation: comment, close or reopen, merge. Each change on GitHub is
//! confirmed first; the merge only happens if the branch did not move
//! since it was shown.

use gpui::{
    AnyElement, AnyView, AppContext, Context, Entity, IntoElement, ParentElement, SharedString, Styled,
    Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{MergeMethod, PullStatus};
use nexora_i18n::{Msg, msg};
use nexora_ui::scale::px;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::Theme;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::markdown_editor::MarkdownEditor;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use super::super::meta::{MetaClosed, MetaDialog, MetaTarget};
use super::super::reactions::{Reacting, writing};
use super::edit::{EditPullClosed, EditPullDialog};
use super::merge::{MergeChosen, MergeDialog, MergeOffer, MergePlan, When};
use super::{Loading, PullChanged, PullView, Shown};
use crate::github::GitHubService;

/// What is sent to GitHub.
pub(super) enum Action {
    Comment(String),
    SetOpen(bool),
    /// Draft (`true`) or ready, with the GraphQL identifier.
    Draft(bool, String),
    Merge(Box<nexora_github::PullRequest>, MergePlan),
    /// The automatic merge asked no more (GraphQL identifier).
    CancelAuto(String),
    /// The branch brought up to date (from the commit seen), by a rebase
    /// (GraphQL identifier) when `true`.
    UpdateBranch(String, String, bool),
    Rerun(nexora_github::Rerun),
    /// An answer under a review comment.
    Reply(u64, String),
    /// A thread resolved (`true`) or opened again.
    Resolve(String, bool),
    /// The review being written, of the commit seen.
    Review(String, nexora_github::ReviewEvent),
}

/// The state of the actions of a [`PullView`].
pub(super) struct Actions {
    comment: Entity<MarkdownEditor>,
    pub(super) reacting: Reacting,
    confirm: Option<Entity<ConfirmDialog>>,
    merging: Option<Entity<MergeDialog>>,
    editing: Option<Entity<EditPullDialog>>,
    meta: Option<Entity<MetaDialog>>,
    pub(super) sending: bool,
    subscriptions: Vec<Subscription>,
}

pub(super) const fn method_label(method: MergeMethod) -> Msg {
    match method {
        MergeMethod::Merge => msg!("github-pulls-merge-merge"),
        MergeMethod::Squash => msg!("github-pulls-merge-squash"),
        MergeMethod::Rebase => msg!("github-pulls-merge-rebase"),
    }
}

impl Actions {
    pub(super) fn new(
        github: &GitHubService,
        project: &str,
        window: &mut Window,
        cx: &mut Context<PullView>,
    ) -> Self {
        let comment = writing(
            github,
            project,
            (
                msg!("github-pulls-comment"),
                msg!("github-pulls-commentPlaceholder"),
            ),
            3,
            window,
            cx,
        );
        let subscriptions = vec![cx.subscribe(&comment, |_: &mut PullView, _, _: &Changed, cx| cx.notify())];
        Self {
            comment,
            reacting: Reacting::new(cx),
            merging: None,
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
        let merging = self.merging.clone().map(AnyView::from);
        confirm
            .into_iter()
            .chain(editing)
            .chain(meta)
            .chain(merging)
            .collect()
    }
}

impl PullView {
    /// The people of the conversation, completed first.
    pub(super) fn set_near(&mut self, people: &[SharedString], cx: &mut Context<Self>) {
        let review = &self.review;
        for field in [
            &self.actions.comment,
            &review.comment,
            &review.summary,
            &review.reply,
        ] {
            field.update(cx, |f, _| f.set_near(people.to_vec()));
        }
    }

    pub(super) fn shown_pull(&self) -> Option<&nexora_github::PullRequest> {
        match &self.shown {
            Loading::Ready(shown) => Some(&shown.detail.pull),
            _ => None,
        }
    }

    /// Asks `spec`, then sends `action`.
    pub(super) fn ask(
        &mut self,
        spec: Confirmation,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let mut action = Some(action);
        self.actions.subscriptions.push(cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, dialog, outcome: &ConfirmOutcome, window, cx| {
                this.actions.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed
                    && let Some(mut action) = action.take()
                {
                    if let Action::UpdateBranch(_, _, rebase) = &mut action {
                        *rebase = dialog.read(cx).option_checked();
                    }
                    this.send(action, window, cx);
                }
                cx.notify();
            },
        ));
        self.actions.confirm = Some(dialog);
        cx.notify();
    }

    /// Opens the merge dialog with what the repository and the pull
    /// request allow.
    fn open_merge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Loading::Ready(shown) = &self.shown else {
            return;
        };
        let d = &shown.detail;
        let pull = d.pull.clone();
        let blocked = !nexora_github::blockers(&pull, &d.checks).is_empty();
        let base_repo = pull.base.repo.as_ref().map(|r| r.full_name.to_lowercase());
        let same_repo = pull.head.repo.as_ref().map(|r| r.full_name.to_lowercase()) == base_repo;
        let offer = MergeOffer {
            methods: d.repo.as_ref().map_or_else(
                || vec![MergeMethod::Merge, MergeMethod::Squash, MergeMethod::Rebase],
                nexora_github::Repository::merge_methods,
            ),
            now: !blocked && pull.status() == PullStatus::Open,
            auto: blocked
                && pull.auto_merge.is_none()
                && pull.status() == PullStatus::Open
                && d.repo.as_ref().and_then(|r| r.allow_auto_merge) == Some(true),
            queue: d.queue,
            delete_branch: same_repo && d.repo.as_ref().and_then(|r| r.delete_branch_on_merge) != Some(true),
            commits: d.commits.iter().map(|c| c.title().to_string()).collect(),
        };
        let dialog = cx.new(|cx| MergeDialog::new(pull.clone(), offer, window, cx));
        self.actions.subscriptions.push(cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, _, chosen: &MergeChosen, window, cx| {
                this.actions.merging = None;
                if let Some(plan) = chosen.0.clone() {
                    this.send(Action::Merge(Box::new(pull.clone()), plan), window, cx);
                }
                cx.notify();
            },
        ));
        self.actions.merging = Some(dialog);
        cx.notify();
    }

    /// Asks before the automatic merge is cancelled.
    fn ask_cancel_auto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pull) = self.shown_pull() else {
            return;
        };
        let mut spec = Confirmation::new(
            msg!("github-pulls-autoCancelTitle", number = pull.number),
            msg!("github-pulls-autoCancel"),
        );
        spec.danger = false;
        let action = Action::CancelAuto(pull.node_id.clone());
        self.ask(spec, action, window, cx);
    }

    /// Asks before the branch is brought up to date with its base.
    fn ask_update_branch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pull) = self.shown_pull() else {
            return;
        };
        let mut spec = Confirmation::new(
            msg!("github-pulls-updateTitle", number = pull.number),
            msg!("github-pulls-update"),
        );
        spec.danger = false;
        spec.consequences = vec![
            msg!(
                "github-pulls-updateWhat",
                base = pull.base.branch.clone(),
                head = pull.head.branch.clone()
            )
            .into(),
        ];
        spec.option = Some((msg!("github-pulls-updateRebase").into(), false));
        let action = Action::UpdateBranch(pull.head.sha.clone(), pull.node_id.clone(), false);
        self.ask(spec, action, window, cx);
    }

    /// Asks before a check is run again.
    pub(super) fn ask_rerun(
        &mut self,
        name: String,
        rerun: nexora_github::Rerun,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut spec = Confirmation::new(
            msg!("github-pulls-rerunTitle", name = name),
            msg!("github-pulls-rerun"),
        );
        spec.danger = false;
        self.ask(spec, Action::Rerun(rerun), window, cx);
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
        let target = match &self.shown {
            Loading::Ready(shown) => MetaTarget::pull(&shown.detail),
            _ => return,
        };
        let (github, project) = (self.github.clone(), self.project.clone());
        let dialog = cx.new(|cx| MetaDialog::new(github, project, target, window, cx));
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

    pub(super) fn send(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some(number) = self.number else {
            return;
        };
        self.actions.sending = true;
        let (github, project) = (self.github.clone(), self.project.clone());
        let kind = match &action {
            Action::Reply(..) => 1,
            Action::Review(..) => 2,
            _ => 0,
        };
        let (done, comment) = match &action {
            Action::Comment(_) => (msg!("github-pulls-commented"), true),
            Action::SetOpen(true) => (msg!("github-pulls-reopened", number = number), false),
            Action::SetOpen(false) => (msg!("github-pulls-closed", number = number), false),
            Action::Draft(true, _) => (msg!("github-pulls-nowDraft", number = number), false),
            Action::Draft(false, _) => (msg!("github-pulls-nowReady", number = number), false),
            Action::Merge(_, plan) => match plan.when {
                When::Now => (msg!("github-pulls-merged", number = number), false),
                When::Auto => (msg!("github-pulls-autoAsked", number = number), false),
                When::Queue => (msg!("github-pulls-queued", number = number), false),
            },
            Action::CancelAuto(_) => (msg!("github-pulls-autoCancelled", number = number), false),
            Action::UpdateBranch(..) => (msg!("github-pulls-updated", number = number), false),
            Action::Rerun(_) => (msg!("github-pulls-rerunAsked"), false),
            Action::Reply(..) => (msg!("github-review-replied"), false),
            Action::Resolve(_, true) => (msg!("github-review-resolvedDone"), false),
            Action::Resolve(_, false) => (msg!("github-review-unresolvedDone"), false),
            Action::Review(_, nexora_github::ReviewEvent::Approve) => {
                (msg!("github-review-approved", number = number), false)
            }
            Action::Review(_, nexora_github::ReviewEvent::RequestChanges) => {
                (msg!("github-review-changesAsked", number = number), false)
            }
            Action::Review(_, nexora_github::ReviewEvent::Comment) => {
                (msg!("github-review-sent", number = number), false)
            }
        };
        let task = cx.background_spawn(async move {
            match action {
                Action::Comment(body) => github.comment_pull(&project, number, &body).map(drop),
                Action::SetOpen(open) => github.set_pull_open(&project, number, open),
                Action::Draft(draft, node) => github.set_pull_draft(&node, draft),
                Action::Merge(pull, plan) => match plan.when {
                    When::Now => {
                        let request = nexora_github::MergeRequest {
                            method: plan.method,
                            sha: pull.head.sha.clone(),
                            title: plan.title,
                            message: plan.message,
                        };
                        github.merge_pull_as(&project, &pull, &request, plan.delete_branch)
                    }
                    When::Auto => github.set_auto_merge(
                        &pull.node_id,
                        Some((plan.method, plan.title.as_str(), plan.message.as_str())),
                    ),
                    When::Queue => github.enqueue_pull(&pull.node_id),
                },
                Action::CancelAuto(node) => github.set_auto_merge(&node, None),
                Action::UpdateBranch(sha, node, true) => github.rebase_pull_branch(&node, &sha),
                Action::UpdateBranch(sha, _, false) => github.update_pull_branch(&project, number, &sha),
                Action::Rerun(rerun) => github.rerun_check(&project, rerun),
                Action::Reply(comment, body) => github.reply_thread(&project, number, comment, &body),
                Action::Resolve(thread, resolved) => github.resolve_thread(&thread, resolved),
                Action::Review(sha, event) => github.submit_review(&project, number, &sha, event),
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
                        match kind {
                            1 => this.replied(window, cx),
                            2 => this.reviewed(window, cx),
                            _ => {}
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
        // Other blockers leave auto-merge or the queue in the dialog.
        let can_merge = status == PullStatus::Open && pull.mergeable != Some(false) && !sending;
        let behind = open && pull.mergeable_state == "behind";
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
                    .when(pull.auto_merge.is_some() && open, |d| {
                        d.child(
                            Button::new("github-pull-auto-cancel", msg!("github-pulls-autoCancel"))
                                .icon(IconName::CircleX)
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .disabled(sending)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.ask_cancel_auto(window, cx)),
                                ),
                        )
                    })
                    .when(behind, |d| {
                        d.child(
                            Button::new("github-pull-update", msg!("github-pulls-update"))
                                .icon(IconName::RefreshCw)
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .disabled(sending)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.ask_update_branch(window, cx)),
                                ),
                        )
                    })
                    .when(open && pull.auto_merge.is_none(), |d| {
                        d.child(
                            Button::new("github-pull-merge", msg!("github-pulls-merge"))
                                .icon(IconName::Merge)
                                .size(ButtonSize::Sm)
                                .disabled(!can_merge)
                                .on_click(cx.listener(|this, _, window, cx| this.open_merge(window, cx))),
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
