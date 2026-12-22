//! The merge of a pull request: the methods its repository accepts, the
//! message of the commit made, the branch deleted after, and how: now, by
//! GitHub once the checks pass (auto-merge), or through the merge queue.
//! What will happen is written in the dialog; nothing is sent before the
//! button is pressed.

use gpui::{
    AppContext, Context, Entity, EventEmitter, Focusable, IntoElement, ParentElement, Render, SharedString,
    Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_github::{MergeMethod, PullRequest};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::scale::px;
use nexora_ui::text_input::Changed;
use nexora_widgets::choice::Checkbox;
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::feedback::{StatusText, Tone};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::{Button, ButtonVariant};

/// When the merge happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Now.
    Now,
    /// By GitHub, once the checks and rules are met.
    Auto,
    /// Through the merge queue of the base branch.
    Queue,
}

/// The merge chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergePlan {
    /// How.
    pub method: MergeMethod,
    /// Title of the commit made (empty: GitHub's).
    pub title: String,
    /// Message of the commit made.
    pub message: String,
    /// The branch is deleted after (merge now only).
    pub delete_branch: bool,
    /// When.
    pub when: When,
}

/// The dialog closed: the merge chosen, or `None`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeChosen(pub Option<MergePlan>);

/// What the dialog offers, read from the pull request and its repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "what the dialog offers")]
pub struct MergeOffer {
    /// Methods accepted.
    pub methods: Vec<MergeMethod>,
    /// It can be merged now.
    pub now: bool,
    /// Auto-merge can be asked (the repository allows it, it cannot be
    /// merged yet).
    pub auto: bool,
    /// The base branch has a merge queue.
    pub queue: bool,
    /// The branch can be deleted after (it is in the repository).
    pub delete_branch: bool,
    /// Commit titles of the pull request, for the squash message.
    pub commits: Vec<String>,
}

const fn method_value(method: MergeMethod) -> &'static str {
    method.as_str()
}

fn method_of(value: &str) -> MergeMethod {
    match value {
        "squash" => MergeMethod::Squash,
        "rebase" => MergeMethod::Rebase,
        _ => MergeMethod::Merge,
    }
}

/// The title and message GitHub would give the commit of `method`.
#[must_use]
pub fn default_message(method: MergeMethod, pull: &PullRequest, commits: &[String]) -> (String, String) {
    match method {
        MergeMethod::Merge => (
            format!("Merge pull request #{} from {}", pull.number, pull.head.label),
            pull.title.clone(),
        ),
        MergeMethod::Squash => (
            format!("{} (#{})", pull.title, pull.number),
            commits
                .iter()
                .map(|c| format!("* {c}"))
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        MergeMethod::Rebase => (String::new(), String::new()),
    }
}

/// Asks how to merge a pull request.
pub struct MergeDialog {
    pull: PullRequest,
    offer: MergeOffer,
    method: MergeMethod,
    select: Entity<Select>,
    title: Entity<TextField>,
    message: Entity<TextField>,
    delete_branch: bool,
    answered: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for MergeDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MergeDialog")
            .field("number", &self.pull.number)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<MergeChosen> for MergeDialog {}

impl MergeDialog {
    /// The dialog of `pull`, with what `offer` allows.
    pub fn new(pull: PullRequest, offer: MergeOffer, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let method = offer.methods.first().copied().unwrap_or(MergeMethod::Merge);
        let options = offer
            .methods
            .iter()
            .map(|m| SelectOption::new(method_value(*m), super::actions::method_label(*m)))
            .collect();
        let select = cx.new(|cx| {
            Select::new(
                "merge-method",
                msg!("github-pulls-merge-method"),
                options,
                Some(SharedString::from(method_value(method))),
                cx,
            )
        });
        let title =
            cx.new(|cx| TextField::new(msg!("github-pulls-merge-commitTitle"), Text::data(""), window, cx));
        let message = cx.new(|cx| {
            TextField::multiline(
                msg!("github-pulls-merge-commitMessage"),
                Text::data(""),
                6,
                window,
                cx,
            )
        });
        let subscriptions = vec![
            cx.subscribe_in(
                &select,
                window,
                |this: &mut Self, _, e: &SelectChanged, window, cx| {
                    this.method = method_of(&e.0);
                    this.fill_message(window, cx);
                    cx.notify();
                },
            ),
            cx.subscribe(&title, |_, _, _: &Changed, cx| cx.notify()),
        ];
        let mut this = Self {
            delete_branch: offer.delete_branch,
            pull,
            offer,
            method,
            select,
            title,
            message,
            answered: false,
            _subscriptions: subscriptions,
        };
        this.fill_message(window, cx);
        let order = vec![
            this.select.focus_handle(cx),
            this.title.focus_handle(cx),
            this.message.focus_handle(cx),
        ];
        dialog::open(order, window, cx);
        window.focus(&this.select.focus_handle(cx), cx);
        this
    }

    fn fill_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (title, message) = default_message(self.method, &self.pull, &self.offer.commits);
        self.title.update(cx, |f, cx| f.load_text(&title, window, cx));
        self.message.update(cx, |f, cx| f.load_text(&message, window, cx));
    }

    fn answer(&mut self, when: Option<When>, window: &mut Window, cx: &mut Context<Self>) {
        if self.answered {
            return;
        }
        self.answered = true;
        dialog::close(window, cx);
        let plan = when.map(|when| MergePlan {
            method: self.method,
            title: self.title.read(cx).text(cx).trim().to_string(),
            message: self.message.read(cx).text(cx).to_string(),
            delete_branch: self.delete_branch && when == When::Now,
            when,
        });
        cx.emit(MergeChosen(plan));
    }
}

impl Render for MergeDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pull = &self.pull;
        let rebase = self.method == MergeMethod::Rebase;
        let what: Msg = msg!(
            "github-pulls-mergeWhat",
            head = pull.head.label.clone(),
            base = pull.base.branch.clone()
        );
        let (when, label) = if self.offer.queue {
            (When::Queue, msg!("github-pulls-merge-queue"))
        } else if self.offer.now {
            (When::Now, msg!("github-pulls-merge-now"))
        } else {
            (When::Auto, msg!("github-pulls-merge-auto"))
        };
        let explain = match when {
            When::Now => None,
            When::Auto => Some(msg!("github-pulls-merge-autoHelp")),
            When::Queue => Some(msg!("github-pulls-merge-queueHelp")),
        };
        let allowed = match when {
            When::Now => self.offer.now,
            When::Auto => self.offer.auto,
            When::Queue => true,
        } && !self.offer.methods.is_empty();
        let this = cx.entity().downgrade();
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("merge-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|this, _, window, cx| this.answer(None, window, cx))),
            )
            .child(
                Button::new("merge-confirm", label)
                    .variant(ButtonVariant::Primary)
                    .disabled(!allowed)
                    .on_click(cx.listener(move |this, _, window, cx| this.answer(Some(when), window, cx))),
            );
        Dialog::new(msg!("github-pulls-mergeTitle", number = pull.number))
            .size(DialogSize::Md)
            .description(what)
            .body(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(Field::new(msg!("github-pulls-merge-method"), self.select.clone()))
                    .when(!rebase, |d| {
                        d.child(Field::new(
                            msg!("github-pulls-merge-commitTitle"),
                            self.title.clone(),
                        ))
                        .child(Field::new(
                            msg!("github-pulls-merge-commitMessage"),
                            self.message.clone(),
                        ))
                    })
                    .when(rebase, |d| {
                        d.child(StatusText::new(
                            Tone::Neutral,
                            msg!("github-pulls-mergeHow-rebase", base = pull.base.branch.clone()),
                        ))
                    })
                    .when(self.offer.delete_branch && when == When::Now, |d| {
                        let this = this.clone();
                        d.child(
                            Checkbox::new(
                                "merge-delete-branch",
                                msg!(
                                    "github-pulls-merge-deleteBranch",
                                    branch = pull.head.branch.clone()
                                ),
                                self.delete_branch,
                            )
                            .on_change(move |on, _, cx| {
                                let _ = this.update(cx, |d, cx| {
                                    d.delete_branch = on;
                                    cx.notify();
                                });
                            }),
                        )
                    })
                    .children(explain.map(|m| StatusText::new(Tone::Neutral, m))),
            )
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.answer(None, window, cx));
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_starts_as_github_writes_it() {
        let mut pull = PullRequest {
            number: 7,
            title: "Fix the cache".into(),
            ..PullRequest::default()
        };
        pull.head.label = "octo:fix".into();
        assert_eq!(
            default_message(MergeMethod::Merge, &pull, &[]),
            (
                "Merge pull request #7 from octo:fix".into(),
                "Fix the cache".into()
            )
        );
        assert_eq!(
            default_message(MergeMethod::Squash, &pull, &["one".into(), "two".into()]),
            ("Fix the cache (#7)".into(), "* one\n* two".into())
        );
        assert_eq!(method_of("rebase"), MergeMethod::Rebase);
    }
}
