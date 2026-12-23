//! The dialog that commits on GitHub what was changed there: the message,
//! and the branch it goes on, with a pull request if it is a new one.

use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::{AppError, ErrorCode};
use nexora_github::{FileChange, FileCommit};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::Checkbox;
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::{Button, ButtonVariant};

use super::At;
use crate::github::{CodeCommit, GitHubService};
use crate::views::git::model::split_path;

/// Visible lines of the description.
const BODY_ROWS: usize = 4;
/// The files GitHub runs: writing them takes a permission of its own.
const WORKFLOWS: &str = ".github/workflows/";

/// The dialog was closed; with the commit, if it was made.
#[derive(Clone, Debug)]
pub struct CommitClosed(pub Option<CodeCommit>);

/// What to commit.
#[derive(Clone, Debug)]
pub struct Proposal {
    /// The branch, and its commit when the files were read.
    pub at: At,
    /// The message proposed.
    pub title: String,
    /// The files.
    pub changes: Vec<FileChange>,
    /// The path that must be free.
    pub new_path: Option<String>,
}

impl Proposal {
    /// It only removes files.
    fn deletes(&self) -> bool {
        self.changes
            .iter()
            .all(|c| matches!(c, FileChange::Delete { .. }))
    }

    fn touches_workflows(&self) -> bool {
        self.changes.iter().any(|c| match c {
            FileChange::Write { path, .. } | FileChange::Delete { path } => path.starts_with(WORKFLOWS),
            FileChange::Move { from, to, .. } => from.starts_with(WORKFLOWS) || to.starts_with(WORKFLOWS),
        })
    }

    /// A name for the new branch, after the first file.
    fn branch(&self) -> String {
        let path = match self.changes.first() {
            Some(FileChange::Write { path, .. } | FileChange::Delete { path }) => path,
            Some(FileChange::Move { to, .. }) => to,
            None => "",
        };
        let name: String = split_path(path)
            .1
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let verb = if self.deletes() { "delete" } else { "edit" };
        format!("{verb}-{}", name.trim_matches('-'))
    }
}

/// Why GitHub refused, in words that help when we know them.
fn reason(e: &AppError, what: &Proposal) -> Msg {
    let field = e.params().get("field").map(String::as_str);
    match (e.code(), field) {
        (ErrorCode::Conflict, _) => msg!("github-edit-moved", branch = what.at.label.clone()),
        (ErrorCode::InvalidArgument, Some("path")) => msg!("github-edit-taken"),
        (ErrorCode::GitHubNotFound | ErrorCode::GitHubForbidden, _) if what.touches_workflows() => {
            msg!("github-edit-workflowScope")
        }
        _ => Msg::error(e),
    }
}

/// The dialog.
#[allow(clippy::struct_excessive_bools, reason = "independent states of the form")]
pub struct CommitDialog {
    github: GitHubService,
    project: String,
    what: Proposal,
    title: Entity<TextField>,
    body: Entity<TextField>,
    branch: Entity<TextField>,
    on_new_branch: bool,
    pull: bool,
    busy: bool,
    error: Option<AppError>,
    new_branch_focus: FocusHandle,
    pull_focus: FocusHandle,
    cancel: FocusHandle,
    confirm: FocusHandle,
    closed: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for CommitDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommitDialog")
            .field("project", &self.project)
            .field("at", &self.what.at)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<CommitClosed> for CommitDialog {}

impl CommitDialog {
    /// Opens the dialog for `what`.
    pub fn new(
        github: GitHubService,
        project: String,
        what: Proposal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let title = cx.new(|cx| TextField::new(msg!("github-edit-message"), Text::data(""), window, cx));
        let body = cx.new(|cx| {
            TextField::multiline(
                msg!("github-edit-description"),
                Text::data(""),
                BODY_ROWS,
                window,
                cx,
            )
        });
        let branch = cx.new(|cx| TextField::new(msg!("github-edit-branchName"), Text::data(""), window, cx));
        title.update(cx, |f, cx| f.set_text(&what.title, window, cx));
        branch.update(cx, |f, cx| f.set_text(&what.branch(), window, cx));
        let subscriptions = [&title, &body, &branch]
            .map(|field| cx.subscribe(field, |_, _, _: &Changed, cx| cx.notify()))
            .into();
        let this = Self {
            github,
            project,
            what,
            title,
            body,
            branch,
            on_new_branch: false,
            pull: true,
            busy: false,
            error: None,
            new_branch_focus: cx.focus_handle(),
            pull_focus: cx.focus_handle(),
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
        let mut order = vec![
            self.title.focus_handle(cx),
            self.body.focus_handle(cx),
            self.new_branch_focus.clone(),
        ];
        if self.on_new_branch {
            order.extend([self.branch.focus_handle(cx), self.pull_focus.clone()]);
        }
        order.extend([self.cancel.clone(), self.confirm.clone()]);
        order
    }

    fn request(&self, cx: &gpui::App) -> FileCommit {
        FileCommit {
            branch: self.what.at.label.clone(),
            parent: self.what.at.sha.clone(),
            new_branch: self
                .on_new_branch
                .then(|| self.branch.read(cx).text(cx).trim().to_string()),
            title: self.title.read(cx).text(cx).trim().to_string(),
            body: self.body.read(cx).text(cx).to_string(),
            changes: self.what.changes.clone(),
        }
    }

    fn close(&mut self, made: Option<CodeCommit>, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed || (self.busy && made.is_none()) {
            return;
        }
        self.closed = true;
        dialog::close(window, cx);
        cx.emit(CommitClosed(made));
    }

    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let request = self.request(cx);
        if self.busy || request.validate().is_err() {
            return;
        }
        self.busy = true;
        self.error = None;
        let (github, project) = (self.github.clone(), self.project.clone());
        let (new_path, pull) = (self.what.new_path.clone(), self.pull);
        let task =
            cx.background_spawn(
                async move { github.commit_code(&project, &request, new_path.as_deref(), pull) },
            );
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(made) => this.close(Some(made), window, cx),
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn form(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let (this, that) = (cx.entity().downgrade(), cx.entity().downgrade());
        let note = |line: Msg, cx: &gpui::App| {
            div()
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_muted)
                .child(t(&line, cx))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(Field::new(msg!("github-edit-message"), self.title.clone()))
            .child(Field::new(msg!("github-edit-description"), self.body.clone()))
            .child(
                Checkbox::new(
                    "github-edit-new-branch",
                    msg!("github-edit-newBranch"),
                    self.on_new_branch,
                )
                .track_focus(&self.new_branch_focus)
                .on_change(move |on, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.on_new_branch = on;
                        this.error = None;
                        dialog::set_focus_order(this.focus_order(cx), cx);
                        cx.notify();
                    });
                }),
            )
            .when(self.on_new_branch, |d| {
                d.child(Field::new(msg!("github-edit-branchName"), self.branch.clone()))
                    .child(
                        Checkbox::new(
                            "github-edit-pull",
                            msg!("github-edit-openPull", branch = self.what.at.label.clone()),
                            self.pull,
                        )
                        .track_focus(&self.pull_focus)
                        .on_change(move |on, _, cx| {
                            let _ = that.update(cx, |this, cx| {
                                this.pull = on;
                                cx.notify();
                            });
                        }),
                    )
            })
            .child(note(msg!("github-edit-onGitHub"), cx))
    }
}

impl Render for CommitDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        let request = self.request(cx);
        let error = self.error.as_ref().map(|e| {
            let message = t(&reason(e, &self.what), cx);
            div()
                .id("github-edit-error")
                .accessible(Role::Alert, message.clone())
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.danger)
                .child(message)
        });
        let deletes = self.what.deletes();
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("github-edit-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.busy)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(|this, _, window, cx| this.close(None, window, cx))),
            )
            .child(
                Button::new(
                    "github-edit-commit",
                    msg!("github-edit-commit", branch = request.target().to_string()),
                )
                .variant(if deletes {
                    ButtonVariant::Danger
                } else {
                    ButtonVariant::Primary
                })
                .disabled(request.validate().is_err())
                .loading(self.busy)
                .track_focus(&self.confirm)
                .on_click(cx.listener(|this, _, window, cx| this.commit(window, cx))),
            );
        let title = match self.what.changes.first() {
            Some(FileChange::Delete { path }) if deletes => {
                msg!("github-edit-deleteTitle", name = split_path(path).1.to_string())
            }
            _ => msg!("github-edit-commitTitle"),
        };
        Dialog::new(title)
            .size(DialogSize::Md)
            .body(self.form(&theme, cx).when_some(error, ParentElement::child))
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.close(None, window, cx));
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proposal(changes: Vec<FileChange>) -> Proposal {
        Proposal {
            at: At::default(),
            title: String::new(),
            changes,
            new_path: None,
        }
    }

    #[test]
    fn a_new_branch_is_named_after_the_file() {
        let path = "docs/Été à lire.md".to_string();
        let name = proposal(vec![FileChange::Delete { path }]).branch();
        assert_eq!(name, "delete-t----lire-md");
        let moved = FileChange::Move {
            from: "a".into(),
            to: "src/Main.rs".into(),
            blob: String::new(),
            executable: false,
        };
        assert_eq!(proposal(vec![moved]).branch(), "edit-main-rs");
    }

    #[test]
    fn a_refused_workflow_says_which_permission_is_missing() {
        let write = |path: &str| {
            proposal(vec![FileChange::Write {
                path: path.into(),
                content: Vec::new(),
                executable: false,
            }])
        };
        let refused = AppError::new(ErrorCode::GitHubNotFound);
        assert_eq!(
            reason(&refused, &write(".github/workflows/ci.yml")).key(),
            "github-edit-workflowScope"
        );
        assert_ne!(
            reason(&refused, &write("ci.yml")).key(),
            "github-edit-workflowScope"
        );
    }
}
