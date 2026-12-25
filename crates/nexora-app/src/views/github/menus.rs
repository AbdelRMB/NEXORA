//! The Repository and Branch menus of the toolbar: the ones of the menu bar
//! of GitHub Desktop.

use gpui::{AppContext, Context, Window};
use nexora_core::AppError;
use nexora_i18n::{Msg, msg};
use nexora_widgets::IconName;
use nexora_widgets::menu::{MenuEntry, MenuItem};
use nexora_widgets::toast::{ToastOptions, Toasts};

use super::current::{CurrentRepository, OpenTerminal};
use super::external::escaped;
use crate::github::Repo;
use crate::projects::OpenTarget;
use crate::views::git::{BranchCommand, SyncStep};

/// The page of a repository on GitHub.
pub(super) fn page_of(r: &Repo) -> String {
    let server = nexora_core::github_host::current();
    if server.path_of(&r.html_url).is_some() {
        r.html_url.clone()
    } else {
        server.page(&format!("{}/{}", escaped(&r.owner), escaped(&r.name)))
    }
}

fn item(id: &'static str, label: Msg, icon: Option<IconName>, enabled: bool) -> MenuEntry {
    let mut item = MenuItem::new(id, label).disabled(!enabled);
    item.icon = icon;
    MenuEntry::Item(item)
}

impl CurrentRepository {
    /// Whether the repository shown has a page on GitHub.
    fn on_github(&self) -> bool {
        self.current_repo().is_some_and(|r| !r.owner.is_empty())
    }

    fn repository_entries(&self, published: bool) -> Vec<MenuEntry> {
        let github = self.on_github();
        vec![
            item(
                "fetch",
                msg!("github-menu-fetch"),
                Some(IconName::RefreshCw),
                true,
            ),
            item(
                "pull",
                msg!("github-menu-pull"),
                Some(IconName::ArrowDown),
                published,
            ),
            item(
                "push",
                msg!("github-menu-push"),
                Some(IconName::ArrowUp),
                published,
            ),
            item(
                "pushTags",
                msg!("git-header-pushTags"),
                Some(IconName::Tag),
                published,
            ),
            MenuEntry::Item(
                MenuItem::new("forcePush", msg!("git-header-forcePush"))
                    .danger()
                    .disabled(!published),
            ),
            MenuEntry::Separator,
            item(
                "viewOnGitHub",
                msg!("github-menu-viewRepository"),
                Some(IconName::ExternalLink),
                github,
            ),
            item(
                "createIssue",
                msg!("github-menu-createIssue"),
                Some(IconName::CircleDot),
                github,
            ),
            MenuEntry::Separator,
            item(
                "explorer",
                msg!("projects-open-explorer"),
                Some(IconName::FolderOpen),
                true,
            ),
            item(
                "editor",
                msg!("projects-open-editor"),
                Some(IconName::FileCode2),
                true,
            ),
            item(
                "terminal",
                msg!("github-menu-terminal"),
                Some(IconName::SquareTerminal),
                true,
            ),
            MenuEntry::Separator,
            item("details", msg!("github-menu-details"), Some(IconName::Info), true),
            item(
                "settings",
                msg!("github-menu-repositorySettings"),
                Some(IconName::Settings),
                true,
            ),
            item(
                "admin",
                msg!("github-menu-admin"),
                Some(IconName::ShieldCheck),
                github,
            ),
            item(
                "insights",
                msg!("github-menu-insights"),
                Some(IconName::Activity),
                github,
            ),
        ]
    }

    fn branch_entries(&self, branch: &str, published: bool, changes: bool) -> Vec<MenuEntry> {
        let github = self.on_github();
        let default = self.default_branch();
        let named = !branch.is_empty();
        let other = named && !default.is_empty() && default != branch;
        vec![
            item(
                "new",
                msg!("github-menu-newBranch"),
                Some(IconName::GitBranchPlus),
                true,
            ),
            item(
                "rename",
                msg!("git-branches-renameAction"),
                Some(IconName::Pencil),
                named,
            ),
            MenuEntry::Item(
                MenuItem::new("delete", msg!("git-branches-deleteAction"))
                    .icon(IconName::Trash2)
                    .danger()
                    .disabled(!other),
            ),
            MenuEntry::Separator,
            item(
                "stashAll",
                msg!("github-menu-stashAll"),
                Some(IconName::Archive),
                changes,
            ),
            MenuEntry::Item(
                MenuItem::new("discardAll", msg!("github-menu-discardAll"))
                    .icon(IconName::Undo2)
                    .danger()
                    .disabled(!changes),
            ),
            MenuEntry::Separator,
            item(
                "update",
                if default.is_empty() {
                    msg!("github-menu-updateUnknown")
                } else {
                    msg!("github-menu-update", branch = default)
                },
                Some(IconName::Merge),
                other,
            ),
            item(
                "mergeInto",
                msg!("github-menu-merge"),
                Some(IconName::Merge),
                named,
            ),
            item(
                "rebaseOnto",
                msg!("github-menu-rebase"),
                Some(IconName::GitBranch),
                named,
            ),
            item(
                "branches",
                msg!("github-menu-branches"),
                Some(IconName::GitBranch),
                true,
            ),
            item("tags", msg!("github-menu-tags"), Some(IconName::Tag), true),
            MenuEntry::Separator,
            item(
                "compareOnGitHub",
                msg!("github-menu-compare"),
                None,
                github && published,
            ),
            item(
                "branchOnGitHub",
                msg!("github-menu-viewBranch"),
                Some(IconName::ExternalLink),
                github && published,
            ),
            item(
                "createPull",
                msg!("github-menu-createPull"),
                Some(IconName::GitPullRequest),
                github && named,
            ),
        ]
    }

    /// The default branch, empty when GitHub has not said it yet.
    fn default_branch(&self) -> String {
        self.current_repo()
            .map_or_else(String::new, |r| r.default_branch.clone())
    }

    /// Opens the Repository menu (or the Branch one) under the pointer.
    pub(super) fn open_menu(&mut self, branch: bool, window: &mut Window, cx: &mut Context<Self>) {
        let details = self.details_shown(cx);
        let (name, published, changes) = details.map_or_else(Default::default, |d| {
            (
                d.status.head.branch.clone(),
                !d.status.upstream.is_empty(),
                !d.status.entries.is_empty(),
            )
        });
        let entries = if branch {
            self.branch_entries(&name, published, changes)
        } else {
            self.repository_entries(published)
        };
        let at = super::current::anchor(if branch {
            &self.branch_menu_slot
        } else {
            &self.repo_menu_slot
        });
        self.menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(at, window, cx);
        });
    }

    /// Runs an entry of the two menus.
    pub(super) fn run_menu(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let branch = self
            .details_shown(cx)
            .map_or_else(String::new, |d| d.status.head.branch.clone());
        let page = self.current_repo().map_or_else(String::new, page_of);
        let step = match id {
            "fetch" => Some(SyncStep::Fetch),
            "pull" => Some(SyncStep::Pull),
            "push" => Some(SyncStep::Push),
            _ => None,
        };
        if let Some(step) = step {
            self.run(step, window, cx);
            return;
        }
        let command = match id {
            "pushTags" => Some(BranchCommand::PushTags),
            "forcePush" => Some(BranchCommand::ForcePush),
            "new" => Some(BranchCommand::New),
            "rename" => Some(BranchCommand::Rename),
            "delete" => Some(BranchCommand::Delete {
                then: self.default_branch(),
            }),
            "stashAll" => Some(BranchCommand::StashAll),
            "discardAll" => Some(BranchCommand::DiscardAll),
            "update" => Some(BranchCommand::UpdateFrom(self.default_branch())),
            "mergeInto" => Some(BranchCommand::MergeInto(self.default_branch())),
            "rebaseOnto" => Some(BranchCommand::RebaseOnto(self.default_branch())),
            "branches" => Some(BranchCommand::ShowAll),
            "tags" => Some(BranchCommand::ShowTags),
            _ => None,
        };
        if let Some(command) = command {
            self.show_details(false, window, cx);
            if let Some(view) = self.view.clone() {
                view.update(cx, |v, cx| v.branch_command(command, window, cx));
            }
            return;
        }
        match id {
            "viewOnGitHub" => super::external::open(&page, cx),
            "createIssue" => self.open_new_issue(window, cx),
            "compareOnGitHub" => {
                super::external::open(&format!("{page}/compare/{}", escaped(&branch)), cx);
            }
            "branchOnGitHub" => super::external::open(&format!("{page}/tree/{}", escaped(&branch)), cx),
            "createPull" => self.new_pull_from_menu(window, cx),
            "explorer" => self.open_in(OpenTarget::Explorer, cx),
            "editor" => self.open_in(OpenTarget::Editor, cx),
            "terminal" => {
                if let Some(project) = self.project.clone() {
                    cx.emit(OpenTerminal(project));
                }
            }
            "details" => self.show_details(true, window, cx),
            "settings" => self.open_settings(window, cx),
            "admin" => self.open_admin(window, cx),
            "insights" => self.open_insights(window, cx),
            _ => {}
        }
    }

    fn open_in(&self, target: OpenTarget, cx: &mut Context<Self>) {
        let (Some(project), projects) = (self.project.clone(), self.projects.clone()) else {
            return;
        };
        let task = cx.background_spawn(async move { projects.open(&project, target) });
        cx.spawn(async move |_, cx| {
            let result: Result<(), AppError> = task.await;
            if let Err(e) = result {
                cx.update(|cx| Toasts::error(Msg::error(&e), ToastOptions::default(), cx));
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_escaped() {
        assert_eq!(escaped("feat/a b#1"), "feat/a%20b%231");
        assert_eq!(escaped("é?x=1"), "%C3%A9%3Fx%3D1");
        let mut r = Repo {
            owner: "octo".into(),
            name: "demo".into(),
            html_url: "https://evil.example/".into(),
            ..Repo::default()
        };
        assert_eq!(page_of(&r), "https://github.com/octo/demo");
        r.html_url = "https://github.com/octo/renamed".into();
        assert_eq!(page_of(&r), "https://github.com/octo/renamed");
    }
}
