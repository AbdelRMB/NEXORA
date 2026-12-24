//! The actions of GitHub Desktop in the Git view: the menu of a commit
//! (cherry-pick, revert, branch, tag), of a branch (merge, rebase, compare) and of a changed file (ignore it, keep one side of a conflict),
//! the banner of an operation in progress (continue, abort), undoing the
//! last commit and comparing two branches.

use std::rc::Rc;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_git::{BranchComparison, MergeMode, Operation, OperationStep, PushOptions, Side, StashOptions};
use nexora_i18n::{Msg, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::dialog::{self, Confirmation, Dialog, DialogSize};
use nexora_widgets::feedback::{ErrorState, Skeleton};
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconName, IconSize};

use super::branches::MAX_NAME;
use super::commit_actions::{DELETE_TAG, PUSH_TAG, tag_entries};
use super::diff::{self, Layout, Prepared};
use super::merge::{MergeDialog, MergeOutcome};
use super::rebase::{RebaseDialog, RebaseOutcome};
use super::reset::ResetDialog;
use super::{GitView, Loaded, Tab, faint};
use crate::git::{Details, GitService};
use crate::views::projects::name_dialog::NameSpec;

/// What the menu acts on.
#[derive(Clone, Debug)]
enum Target {
    Commit { hash: String, subject: String },
    Branch(String),
    File(String),
}

/// What the Repository and Branch menus of the GitHub section ask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BranchCommand {
    /// Create a branch from the current one.
    New,
    /// Rename the current branch.
    Rename,
    /// Switch to `then`, then delete the branch left.
    Delete {
        /// The branch to switch to.
        then: String,
    },
    /// Put every change aside.
    StashAll,
    /// Give up every change.
    DiscardAll,
    /// Merge this branch, as last fetched, into the current one.
    UpdateFrom(String),
    /// Choose a branch to merge into the current one, this one first.
    MergeInto(String),
    /// Choose a branch to replay the current one on, this one first.
    RebaseOnto(String),
    /// Every branch, with what can be done with each.
    ShowAll,
    /// Shows the tags.
    ShowTags,
    /// Push with the tags.
    PushTags,
    /// Replace the remote branch.
    ForcePush,
}

/// What the actions remember.
pub(super) struct State {
    pub(super) menu: Entity<Menu>,
    target: Option<Target>,
    pub(super) compare: Option<Entity<CompareDialog>>,
    pub(super) merge: Option<Entity<MergeDialog>>,
    pub(super) rebase: Option<Entity<RebaseDialog>>,
    pub(super) reset: Option<Entity<ResetDialog>>,
}

impl State {
    pub(super) fn new(
        window: &mut Window,
        cx: &mut Context<GitView>,
        subscriptions: &mut Vec<Subscription>,
    ) -> Self {
        let menu = cx.new(|cx| Menu::new(msg!("git-view-actions"), Vec::new(), cx));
        subscriptions.push(cx.subscribe_in(
            &menu,
            window,
            |this: &mut GitView, _, chosen: &MenuChosen, window, cx| {
                this.run_action(chosen.0.as_ref(), window, cx);
            },
        ));
        Self {
            menu,
            target: None,
            compare: None,
            merge: None,
            rebase: None,
            reset: None,
        }
    }
}

/// The extension pattern of a file (`*.log`), if it has one.
fn extension_pattern(path: &str) -> Option<String> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let (stem, ext) = name.rsplit_once('.')?;
    (!stem.is_empty() && !ext.is_empty()).then(|| format!("*.{ext}"))
}

pub(super) fn short(hash: &str) -> String {
    hash.chars().take(7).collect()
}

impl GitView {
    /// The current branch, or `HEAD` when none is checked out.
    pub(super) fn branch_or_head(&self) -> String {
        let branch = self.current_branch();
        if branch.is_empty() {
            "HEAD".to_string()
        } else {
            branch
        }
    }

    fn current_branch(&self) -> String {
        self.details
            .ready()
            .map_or_else(String::new, |d| d.status.head.branch.clone())
    }

    /// Runs a command of the menus of the GitHub section.
    pub fn branch_command(&mut self, command: BranchCommand, window: &mut Window, cx: &mut Context<Self>) {
        let Some(details) = self.current_details() else {
            return;
        };
        let current = details.status.head.branch.clone();
        match command {
            BranchCommand::New => self.ask_new_branch(window, cx),
            BranchCommand::Rename => {
                let published = !details.status.upstream.is_empty();
                self.ask_rename(&current, published, window, cx);
            }
            BranchCommand::Delete { then } => self.ask_delete_current(current, then, window, cx),
            BranchCommand::StashAll => self.act(
                window,
                cx,
                |s, id| {
                    s.stash_push(
                        id,
                        &StashOptions {
                            untracked: true,
                            ..StashOptions::default()
                        },
                    )
                },
                Some(msg!("git-stash-saved")),
            ),
            BranchCommand::DiscardAll => self.ask_discard_all(&details, window, cx),
            BranchCommand::UpdateFrom(branch) => {
                let remote = details
                    .remotes
                    .iter()
                    .find(|r| r.name == "origin")
                    .or_else(|| details.remotes.first());
                let from = remote.map_or_else(|| branch.clone(), |r| format!("{}/{branch}", r.name));
                self.open_merge(Some(from), false, window, cx);
            }
            BranchCommand::MergeInto(branch) => {
                let first = (!branch.is_empty()).then_some(branch);
                self.open_merge(first, false, window, cx);
            }
            BranchCommand::RebaseOnto(branch) => {
                let first = (!branch.is_empty()).then_some(branch);
                self.open_rebase(first, window, cx);
            }
            BranchCommand::ShowAll => self.show(Tab::Branches, window, cx),
            BranchCommand::ShowTags => self.show(Tab::Tags, window, cx),
            BranchCommand::PushTags => self.push(
                PushOptions {
                    tags: true,
                    ..PushOptions::default()
                },
                window,
                cx,
            ),
            BranchCommand::ForcePush => self.ask_force_push(window, cx),
        }
    }

    /// Git keeps the branch checked out: the view goes to `then` first.
    fn ask_delete_current(
        &mut self,
        branch: String,
        then: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut spec = Confirmation::new(
            msg!("git-branches-unmergedTitle", branch = branch.clone()),
            msg!("git-branches-deleteAction"),
        );
        spec.consequences = vec![msg!("git-branches-deleteCurrent", branch = then.clone()).into()];
        self.confirm(spec, window, cx, move |this, _, window, cx| {
            this.work(
                window,
                cx,
                move |s, id| s.switch(id, &then, false, false),
                move |this, result, window, cx| match result {
                    Ok(()) => this.delete_branch(branch, false, window, cx),
                    Err(e) => super::notify(Err(e), None, cx),
                },
            );
        });
    }

    fn open_menu(
        &mut self,
        target: Target,
        entries: Vec<MenuEntry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.desktop.target = Some(target);
        let position = window.mouse_position();
        self.desktop.menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(position, window, cx);
        });
    }

    /// The menu of a commit of the history.
    pub(super) fn open_commit_menu(
        &mut self,
        hash: &str,
        subject: &str,
        tags: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut entries = vec![
            MenuEntry::Item(MenuItem::new("copy", msg!("git-history-copyHash")).icon(IconName::Copy)),
            MenuEntry::Item(MenuItem::new("task", msg!("tasks-fromThis")).icon(IconName::ListTodo)),
            MenuEntry::Separator,
            MenuEntry::Item(MenuItem::new("reset", msg!("git-history-reset")).icon(IconName::RotateCcw)),
            MenuEntry::Item(
                MenuItem::new("checkout", msg!("git-history-checkoutMenu"))
                    .icon(IconName::GitCommitHorizontal),
            ),
            MenuEntry::Item(MenuItem::new("cherry", msg!("git-history-cherryPick")).icon(IconName::Cherry)),
            MenuEntry::Item(MenuItem::new("revert", msg!("git-history-revert")).icon(IconName::Undo2)),
            MenuEntry::Separator,
            MenuEntry::Item(
                MenuItem::new("branch", msg!("git-history-branchHere")).icon(IconName::GitBranchPlus),
            ),
            MenuEntry::Item(MenuItem::new("tag", msg!("git-history-tagHere")).icon(IconName::Tag)),
        ];
        entries.extend(super::rewrite::rewrite_entries());
        entries.extend(tag_entries(tags));
        if self.has_web_page() {
            entries.push(MenuEntry::Separator);
            entries.push(MenuEntry::Item(
                MenuItem::new("github", msg!("git-history-viewOnGithub")).icon(IconName::ExternalLink),
            ));
        }
        let target = Target::Commit {
            hash: hash.to_string(),
            subject: subject.to_string(),
        };
        self.open_menu(target, entries, window, cx);
    }

    /// The menu of a branch other than the current one.
    pub(super) fn open_branch_menu(&mut self, branch: &str, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.current_branch();
        let detached = current.is_empty();
        let item = |id: &'static str, label: Msg, icon: IconName| {
            let mut item = MenuItem::new(id, label).icon(icon);
            item.disabled = detached;
            MenuEntry::Item(item)
        };
        let b = branch.to_string();
        let entries = vec![
            MenuEntry::Item(
                MenuItem::new("new", msg!("git-branches-newFrom", branch = b.clone()))
                    .icon(IconName::GitBranchPlus),
            ),
            MenuEntry::Separator,
            item(
                "merge",
                msg!(
                    "git-branches-mergeInto",
                    branch = b.clone(),
                    current = current.clone()
                ),
                IconName::Merge,
            ),
            item(
                "squash",
                msg!(
                    "git-branches-squashInto",
                    branch = b.clone(),
                    current = current.clone()
                ),
                IconName::Merge,
            ),
            item(
                "rebase",
                msg!(
                    "git-branches-rebaseOnto",
                    branch = b.clone(),
                    current = current.clone()
                ),
                IconName::GitBranch,
            ),
            MenuEntry::Separator,
            item(
                "compare",
                msg!("git-branches-compareWith", branch = current),
                IconName::FileDiff,
            ),
        ];
        self.open_menu(Target::Branch(b), entries, window, cx);
    }

    /// The menu of a changed file: keep a side of a conflict, or ignore it.
    pub(super) fn open_file_menu(
        &mut self,
        path: &str,
        conflict: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = if conflict {
            // A side without the file: keeping it deletes the file.
            let gone = self
                .details
                .ready()
                .and_then(|d| d.status.entries.iter().find(|e| e.path == path))
                .map_or((false, false), |e| match (e.index, e.worktree) {
                    (b'D', b'D') => (true, true),
                    (b'D', b'U') | (b'U', b'A') => (true, false),
                    (b'U', b'D') | (b'A', b'U') => (false, true),
                    _ => (false, false),
                });
            let ours = if gone.0 {
                msg!("git-conflicts-oursDeleted")
            } else {
                msg!("git-conflicts-ours")
            };
            let theirs = if gone.1 {
                msg!("git-conflicts-theirsDeleted")
            } else {
                msg!("git-conflicts-theirs")
            };
            vec![
                MenuEntry::Item(MenuItem::new("ours", ours)),
                MenuEntry::Item(MenuItem::new("theirs", theirs)),
            ]
        } else {
            let mut entries = vec![
                MenuEntry::Item(
                    MenuItem::new("nexora", msg!("git-changes-openInNexora")).icon(IconName::Code),
                ),
                MenuEntry::Item(
                    MenuItem::new("editor", msg!("git-changes-openInEditor")).icon(IconName::FileCode2),
                ),
                MenuEntry::Item(
                    MenuItem::new("reveal", msg!("git-changes-reveal")).icon(IconName::FolderOpen),
                ),
                MenuEntry::Separator,
                MenuEntry::Item(MenuItem::new("copyPath", msg!("git-changes-copyPath")).icon(IconName::Copy)),
                MenuEntry::Item(
                    MenuItem::new("copyRelative", msg!("git-changes-copyRelativePath")).icon(IconName::Copy),
                ),
                MenuEntry::Separator,
            ];
            if self.has_web_page() && !self.current_branch().is_empty() {
                entries.push(MenuEntry::Item(
                    MenuItem::new("github", msg!("git-history-viewOnGithub")).icon(IconName::ExternalLink),
                ));
                entries.push(MenuEntry::Separator);
            }
            entries.extend([MenuEntry::Item(
                MenuItem::new("ignoreFile", msg!("git-changes-ignoreFile")).icon(IconName::EyeOff),
            )]);
            if let Some(pattern) = extension_pattern(path) {
                entries.push(MenuEntry::Item(
                    MenuItem::new(
                        "ignoreExt",
                        msg!("git-changes-ignoreExtension", pattern = pattern),
                    )
                    .icon(IconName::EyeOff),
                ));
            }
            entries
        };
        self.open_menu(Target::File(path.to_string()), entries, window, cx);
    }

    fn run_action(&mut self, action: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.desktop.target.take() else {
            return;
        };
        match (target, action) {
            (Target::Commit { .. }, a) if a.starts_with(PUSH_TAG) => {
                self.push_tag(a[PUSH_TAG.len()..].to_string(), window, cx);
            }
            (Target::Commit { .. }, a) if a.starts_with(DELETE_TAG) => {
                self.ask_delete_tag(a[DELETE_TAG.len()..].to_string(), window, cx);
            }
            (
                Target::Commit { hash, subject },
                a @ ("moveUp" | "moveDown" | "squash" | "reword" | "drop"),
            ) => {
                self.rewrite_action(a, hash, &subject, window, cx);
            }
            (Target::Commit { hash, .. }, "copy") => Self::copy_hash(&hash, cx),
            (Target::Commit { hash, subject }, "task") => {
                let link = nexora_tasks::Link {
                    kind: nexora_tasks::LinkKind::Commit,
                    reference: hash,
                    title: subject,
                    project_id: Some(self.id.clone()),
                };
                crate::shell::task_about(link, cx);
            }
            (Target::Commit { hash, .. }, "reset") => self.ask_reset(hash, window, cx),
            (Target::Commit { hash, .. }, "checkout") => self.ask_checkout_commit(hash, window, cx),
            (Target::Commit { hash, .. }, "github") => self.open_on_github(&hash, cx),
            (Target::Commit { hash, subject }, "cherry") => self.ask_cherry_pick(hash, &subject, window, cx),
            (Target::Commit { hash, subject }, "revert") => self.ask_revert(hash, &subject, window, cx),
            (Target::Commit { hash, .. }, "branch") => self.ask_branch_here(hash, window, cx),
            (Target::Commit { hash, .. }, "tag") => self.ask_tag(hash, window, cx),
            (Target::Branch(branch), "new") => self.ask_new_branch_named("", &branch, window, cx),
            (Target::Branch(branch), "merge") => self.open_merge(Some(branch), false, window, cx),
            (Target::Branch(branch), "squash") => self.open_merge(Some(branch), true, window, cx),
            (Target::Branch(branch), "rebase") => self.open_rebase(Some(branch), window, cx),
            (Target::Branch(branch), "compare") => self.compare(branch, window, cx),
            (Target::File(path), "ours") => self.resolve(path, Side::Ours, window, cx),
            (Target::File(path), "theirs") => self.resolve(path, Side::Theirs, window, cx),
            (Target::File(path), "ignoreFile") => self.ignore(path, window, cx),
            (Target::File(path), "nexora") => crate::shell::open_in_files(&self.id, path, None, window, cx),
            (Target::File(path), "editor") => {
                self.work(
                    window,
                    cx,
                    move |s, id| s.open_in_editor(id, &path),
                    |_, result, _, cx| {
                        if let Err(e) = result {
                            nexora_widgets::toast::Toasts::error(
                                Msg::error(&e),
                                nexora_widgets::toast::ToastOptions::default(),
                                cx,
                            );
                        }
                    },
                );
            }
            (Target::File(path), "reveal") => {
                self.work(
                    window,
                    cx,
                    move |s, id| s.reveal_file(id, &path),
                    |_, result, _, cx| {
                        if let Err(e) = result {
                            super::notify(Err(e), None, cx);
                        }
                    },
                );
            }
            (Target::File(path), "github") => {
                let branch = self.current_branch();
                self.open_file_on_github(&branch, &path, cx);
            }
            (Target::File(path), "copyRelative") => {
                // Git writes "/"; Windows tools expect its own separator.
                Self::copy_path(path.replace('/', std::path::MAIN_SEPARATOR_STR), cx);
            }
            (Target::File(path), "copyPath") => {
                self.work(
                    window,
                    cx,
                    move |s, id| s.file_path(id, &path),
                    |_, result, _, cx| match result {
                        Ok(full) => Self::copy_path(full.display().to_string(), cx),
                        Err(e) => super::notify(Err(e), None, cx),
                    },
                );
            }
            (Target::File(path), "ignoreExt") => {
                if let Some(pattern) = extension_pattern(&path) {
                    self.ignore(pattern, window, cx);
                }
            }
            _ => {}
        }
    }

    fn ask_cherry_pick(&mut self, hash: String, subject: &str, window: &mut Window, cx: &mut Context<Self>) {
        let s = short(&hash);
        let mut spec = Confirmation::new(
            msg!("git-history-cherryTitle", hash = s.clone()),
            msg!("git-history-cherryPick"),
        );
        spec.danger = false;
        spec.consequences = vec![msg!("git-history-cherryWhat", subject = subject.to_string()).into()];
        self.confirm(spec, window, cx, move |this, _, window, cx| {
            this.act(
                window,
                cx,
                move |s, id| s.cherry_pick(id, &hash),
                Some(msg!("git-history-cherryPicked", hash = s)),
            );
        });
    }

    fn ask_revert(&mut self, hash: String, subject: &str, window: &mut Window, cx: &mut Context<Self>) {
        let s = short(&hash);
        let mut spec = Confirmation::new(
            msg!("git-history-revertTitle", hash = s.clone()),
            msg!("git-history-revert"),
        );
        spec.danger = false;
        spec.consequences = vec![msg!("git-history-revertWhat", subject = subject.to_string()).into()];
        self.confirm(spec, window, cx, move |this, _, window, cx| {
            this.act(
                window,
                cx,
                move |s, id| s.revert(id, &hash),
                Some(msg!("git-history-reverted", hash = s)),
            );
        });
    }

    fn ask_branch_here(&mut self, hash: String, window: &mut Window, cx: &mut Context<Self>) {
        let spec = NameSpec {
            title: msg!("git-history-branchTitle", hash = short(&hash)),
            description: None,
            label: msg!("git-branches-name"),
            confirm: msg!("git-branches-create"),
            max: MAX_NAME,
            note: None,
            option: None,
            check: None,
        };
        self.ask_name_note(spec, window, cx, move |this, name, _, _, window, cx| {
            let created = name.replace(' ', "-");
            let branch = created.clone();
            this.act(
                window,
                cx,
                move |s, id| s.create_branch(id, &branch, &hash, true),
                Some(msg!("git-branches-created", branch = created)),
            );
        });
    }

    pub(super) fn ask_tag(&mut self, hash: String, window: &mut Window, cx: &mut Context<Self>) {
        let spec = NameSpec {
            title: msg!("git-history-tagTitle", hash = short(&hash)),
            description: None,
            label: msg!("git-branches-name"),
            confirm: msg!("git-history-createTag"),
            max: MAX_NAME,
            note: Some((msg!("git-history-tagMessage"), msg!("git-history-tagMessageHelp"))),
            option: None,
            check: None,
        };
        self.ask_name_note(spec, window, cx, move |this, name, message, _, window, cx| {
            let tag = name.replace(' ', "-");
            let created = tag.clone();
            this.act(
                window,
                cx,
                move |s, id| s.create_tag(id, &tag, &hash, &message),
                Some(msg!("git-history-tagged", tag = created)),
            );
        });
    }

    /// Opens the merge dialog, `branch` chosen first.
    pub(super) fn open_merge(
        &mut self,
        branch: Option<String>,
        squash: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.current_branch();
        let (service, id) = (self.service.clone(), self.id.clone());
        let dialog = cx.new(|cx| MergeDialog::new(service, id, current, branch, squash, window, cx));
        self.subscriptions.push(cx.subscribe_in(
            &dialog,
            window,
            |this: &mut Self, _, outcome: &MergeOutcome, window, cx| {
                this.desktop.merge = None;
                if let MergeOutcome::Merge { branch, mode } = outcome.clone() {
                    let done = if mode == MergeMode::Squash {
                        msg!("git-branches-squashed", branch = branch.clone())
                    } else {
                        msg!("git-branches-merged", branch = branch.clone())
                    };
                    this.act(window, cx, move |s, id| s.merge(id, &branch, mode), Some(done));
                }
                cx.notify();
            },
        ));
        self.desktop.merge = Some(dialog);
        cx.notify();
    }

    /// Opens the rebase dialog, `onto` chosen first.
    fn open_rebase(&mut self, onto: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.current_branch();
        let (service, id) = (self.service.clone(), self.id.clone());
        let dialog = cx.new(|cx| RebaseDialog::new(service, id, current, onto, window, cx));
        self.subscriptions.push(cx.subscribe_in(
            &dialog,
            window,
            |this: &mut Self, _, outcome: &RebaseOutcome, window, cx| {
                this.desktop.rebase = None;
                if let RebaseOutcome::Rebase { onto, autostash } = outcome.clone() {
                    let done = msg!("git-branches-rebased", branch = onto.clone());
                    this.act(
                        window,
                        cx,
                        move |s, id| s.rebase(id, &onto, autostash),
                        Some(done),
                    );
                }
                cx.notify();
            },
        ));
        self.desktop.rebase = Some(dialog);
        cx.notify();
    }

    fn resolve(&mut self, path: String, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        self.act(window, cx, move |s, id| s.resolve_conflict(id, &path, side), None);
    }

    fn ignore(&mut self, pattern: String, window: &mut Window, cx: &mut Context<Self>) {
        let done = msg!("git-changes-ignored", pattern = pattern.clone());
        self.act(window, cx, move |s, id| s.ignore(id, &pattern), Some(done));
    }

    /// Removes the last commit, its changes staged, after a confirmation.
    pub(super) fn ask_undo(&mut self, subject: &str, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(msg!("git-commit-undoTitle"), msg!("git-commit-undo"));
        spec.consequences = vec![msg!("git-commit-undoWhat", subject = subject.to_string()).into()];
        self.confirm(spec, window, cx, |this, _, window, cx| {
            this.act(
                window,
                cx,
                GitService::undo_last_commit,
                Some(msg!("git-commit-undone")),
            );
        });
    }

    fn continue_operation(&mut self, step: OperationStep, window: &mut Window, cx: &mut Context<Self>) {
        let done = match step {
            OperationStep::Continue => msg!("git-operation-continued"),
            OperationStep::Skip => msg!("git-operation-skipped"),
            OperationStep::Abort => msg!("git-operation-aborted"),
        };
        self.act(
            window,
            cx,
            move |s, id| s.continue_operation(id, step),
            Some(done),
        );
    }

    fn ask_abort(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(msg!("git-operation-abortTitle"), msg!("git-operation-abort"));
        spec.consequences = vec![msg!("git-operation-abortWhat").into()];
        self.confirm(spec, window, cx, |this, _, window, cx| {
            this.continue_operation(OperationStep::Abort, window, cx);
        });
    }

    /// Leaves the commit a rebase stopped on out, after a confirmation.
    fn ask_skip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(msg!("git-operation-skipTitle"), msg!("git-operation-skip"));
        spec.consequences = vec![msg!("git-operation-skipWhat").into()];
        self.confirm(spec, window, cx, |this, _, window, cx| {
            this.continue_operation(OperationStep::Skip, window, cx);
        });
    }

    fn compare(&mut self, branch: String, window: &mut Window, cx: &mut Context<Self>) {
        let base = self.current_branch();
        let (service, id, layout) = (self.service.clone(), self.id.clone(), self.changes_layout());
        let dialog = cx.new(|cx| CompareDialog::new(service, id, base, branch, layout, window, cx));
        self.subscriptions.push(
            cx.subscribe(&dialog, |this: &mut Self, _, _: &CompareClosed, cx| {
                this.desktop.compare = None;
                cx.notify();
            }),
        );
        self.desktop.compare = Some(dialog);
        cx.notify();
    }

    /// The banner of an operation in progress, with Continue and Abort.
    pub(super) fn operation_banner(
        details: &Details,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let message = match details.operation {
            Operation::None => return None,
            Operation::Merge => msg!("git-view-operation-merge"),
            Operation::Rebase => msg!("git-view-operation-rebase"),
            Operation::CherryPick => msg!("git-view-operation-cherry-pick"),
            Operation::Revert => msg!("git-view-operation-revert"),
            Operation::Bisect => msg!("git-view-operation-bisect"),
        };
        let conflicts = details.status.counts().conflicts;
        let bisect = details.operation == Operation::Bisect;
        let rebasing = details.operation == Operation::Rebase;
        let mut text = t(&message, cx).to_string();
        if conflicts > 0 {
            let count = i64::try_from(conflicts).unwrap_or(i64::MAX);
            text.push(' ');
            text.push_str(&t(&msg!("git-operation-conflictsLeft", count = count), cx));
        }
        let color = theme.palette.warning;
        Some(
            div()
                .id("git-operation")
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(12.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(theme.palette.border)
                .bg(color.alpha(0.08))
                .text_color(color)
                .text_size(text_px(text::XS.size))
                .child(Icon::new(IconName::AlertTriangle).size(IconSize::Sm))
                .child(div().flex_1().child(text))
                .when(!bisect, |d| {
                    d.child(
                        Button::new("git-operation-continue", msg!("git-operation-continue"))
                            .size(ButtonSize::Xs)
                            .variant(ButtonVariant::Primary)
                            .disabled(conflicts > 0)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.continue_operation(OperationStep::Continue, window, cx);
                            })),
                    )
                    .when(rebasing, |d| {
                        d.child(
                            Button::new("git-operation-skip", msg!("git-operation-skip"))
                                .size(ButtonSize::Xs)
                                .variant(ButtonVariant::Secondary)
                                .on_click(cx.listener(|this, _, window, cx| this.ask_skip(window, cx))),
                        )
                    })
                    .child(
                        Button::new("git-operation-abort", msg!("git-operation-abort"))
                            .size(ButtonSize::Xs)
                            .variant(ButtonVariant::Secondary)
                            .on_click(cx.listener(|this, _, window, cx| this.ask_abort(window, cx))),
                    )
                })
                .into_any_element(),
        )
    }
}

/// The comparison was closed.
#[derive(Clone, Copy, Debug)]
pub struct CompareClosed;

/// What a branch has that the current one has not: commits and files.
pub struct CompareDialog {
    base: String,
    head: String,
    layout: Layout,
    result: Loaded<(BranchComparison, Rc<Prepared>)>,
    /// The commits shown are those of the base (only on the current
    /// branch), not those of the branch compared.
    base_side: bool,
    close: FocusHandle,
    closed: bool,
}

impl std::fmt::Debug for CompareDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompareDialog").finish_non_exhaustive()
    }
}

impl EventEmitter<CompareClosed> for CompareDialog {}

impl CompareDialog {
    fn new(
        service: GitService,
        project: String,
        base: String,
        head: String,
        layout: Layout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (b, h) = (base.clone(), head.clone());
        let task = cx.background_spawn(async move { service.compare_branches(&project, &b, &h) });
        cx.spawn(async move |this, cx| {
            let result: Result<_, AppError> = task.await;
            let _ = this.update(cx, |this, cx| {
                this.result = match result {
                    Ok(mut c) => {
                        let prepared = Rc::new(diff::prepare(std::mem::take(&mut c.files), true));
                        Loaded::Ready((c, prepared))
                    }
                    Err(e) => Loaded::Failed(e),
                };
                cx.notify();
            });
        })
        .detach();
        let close = cx.focus_handle();
        dialog::open(vec![close.clone()], window, cx);
        window.focus(&close, cx);
        Self {
            base,
            head,
            layout,
            result: Loaded::Loading,
            base_side: false,
            close,
            closed: false,
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed {
            return;
        }
        self.closed = true;
        dialog::close(window, cx);
        cx.emit(CompareClosed);
    }

    fn body(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let (comparison, prepared) = match &self.result {
            Loaded::Loading => return Skeleton::new("git-compare-loading", 160.0).into_any_element(),
            Loaded::Failed(e) => return ErrorState::new("git-compare-error", e).into_any_element(),
            Loaded::Ready((c, p)) => (c, p),
        };
        let shown = if self.base_side {
            &comparison.base_commits
        } else {
            &comparison.commits
        };
        let commits: Vec<AnyElement> = if shown.is_empty() {
            vec![faint(t(&msg!("git-compare-noCommit"), cx), theme).into_any_element()]
        } else {
            shown
                .iter()
                .map(|c| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(text_px(text::SM.size))
                        .child(
                            div()
                                .font(nexora_ui::fonts::mono())
                                .text_size(text_px(text::XS.size))
                                .text_color(theme.palette.text_faint)
                                .child(short(&c.hash)),
                        )
                        .child(div().flex_1().min_w_0().truncate().child(c.subject.clone()))
                        .child(RelativeTime::new(
                            SharedString::from(format!("git-compare-time-{}", c.hash)),
                            c.author_time.saturating_mul(1000),
                        ))
                        .into_any_element()
                })
                .collect()
        };
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(self.sides(comparison, cx))
            .child(
                div()
                    .id("git-compare-commits")
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    // The same height for both sides: the dialog does not jump.
                    .h(px(128.0))
                    .pr(px(12.0))
                    .overflow_y_scroll()
                    .children(commits)
                    .scrollbar(),
            )
            .when(comparison.changed_files > 0, |d| {
                d.child(
                    div()
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_muted)
                        .child(t(
                            &msg!(
                                "git-compare-stats",
                                files = i64::from(comparison.changed_files),
                                additions = i64::from(comparison.additions),
                                deletions = i64::from(comparison.deletions)
                            ),
                            cx,
                        )),
                )
            })
            .child(if comparison.changed_files == 0 {
                faint(t(&msg!("git-compare-noDifference"), cx), theme).into_any_element()
            } else {
                div()
                    .h(px(320.0))
                    .flex()
                    .flex_col()
                    .border_1()
                    .border_color(theme.palette.border)
                    .child(diff::render("git-compare-diff", prepared, self.layout, theme))
                    .into_any_element()
            })
            .into_any_element()
    }
}

impl CompareDialog {
    /// The choice of the commits shown: those of each side only.
    fn sides(&self, comparison: &BranchComparison, cx: &mut Context<Self>) -> SegmentedControl {
        let this = cx.entity().downgrade();
        SegmentedControl::new(
            "git-compare-side",
            msg!("git-compare-commits"),
            vec![
                Choice::new(
                    "head",
                    msg!(
                        "git-compare-onlyOn",
                        branch = self.head.clone(),
                        count = i64::from(comparison.ahead)
                    ),
                ),
                Choice::new(
                    "base",
                    msg!(
                        "git-compare-onlyOn",
                        branch = self.base.clone(),
                        count = i64::from(comparison.behind)
                    ),
                ),
            ],
            if self.base_side { "base" } else { "head" },
        )
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.base_side = value.as_ref() == "base";
                cx.notify();
            });
        })
    }
}

impl Render for CompareDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        let mut dialog = Dialog::new(msg!(
            "git-compare-title",
            head = self.head.clone(),
            base = self.base.clone()
        ))
        .size(DialogSize::Lg);
        if let Loaded::Ready((c, _)) = &self.result {
            dialog = dialog.description(msg!(
                "git-compare-summary",
                ahead = i64::from(c.ahead),
                behind = i64::from(c.behind),
                head = self.head.clone(),
                base = self.base.clone()
            ));
        }
        dialog
            .body(self.body(&theme, cx))
            .footer(
                Button::new("git-compare-close", msg!("ui-dialog-close"))
                    .variant(ButtonVariant::Secondary)
                    .track_focus(&self.close)
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.close(window, cx));
            })
    }
}

#[cfg(test)]
mod tests {
    use super::extension_pattern;

    #[test]
    fn the_extension_pattern_of_a_file() {
        assert_eq!(extension_pattern("logs/app.log").as_deref(), Some("*.log"));
        assert_eq!(extension_pattern(".env"), None);
        assert_eq!(extension_pattern("Makefile"), None);
        assert_eq!(extension_pattern("a.tar.gz").as_deref(), Some("*.gz"));
    }
}
