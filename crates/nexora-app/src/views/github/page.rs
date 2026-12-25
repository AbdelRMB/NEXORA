//! The GitHub section: the current repository, as in GitHub Desktop; every
//! repository linked to GitHub on this computer; clone a repository or
//! create a new one.

use std::sync::Arc;

use gpui::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Subscription, WeakEntity,
    Window, div,
};
use nexora_i18n::msg;
use nexora_ui::scale::px;
use nexora_widgets::navigation::{TabItem, Tabs, ViewHeader};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use super::account::AccountView;
use super::create::{CloneDialog, CreateDialog, Done};
use super::current::{CurrentRepository, OpenTerminal};
use super::explore::ExploreView;
use super::gists::GistsView;
use super::my_pulls::MyPulls;
use super::notifications::{Inbox, OpenSubject};
use super::projects::{ProjectsView, ReadSubject};
use super::repositories::{OpenHere, OpenProject, RepositoriesTable};
use super::stars::{CloneUrl, StarsView};
use crate::git::GitService;
use crate::github::GitHubService;
use crate::nav::{Page, ProjectTab, Route};
use crate::projects::Projects;
use crate::shell::Shell;
use crate::snippets::Snippets;
use crate::startup::Services;

/// A part of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Current,
    Repositories,
    MyPulls,
    Projects,
    Explore,
    Stars,
    Gists,
    Notifications,
    Account,
}

impl Section {
    const fn key(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::Repositories => "repositories",
            Self::MyPulls => "pulls",
            Self::Projects => "projects",
            Self::Explore => "explore",
            Self::Stars => "stars",
            Self::Gists => "gists",
            Self::Notifications => "notifications",
            Self::Account => "account",
        }
    }

    fn parse(key: &str) -> Self {
        match key {
            "repositories" => Self::Repositories,
            "pulls" => Self::MyPulls,
            "projects" => Self::Projects,
            "explore" => Self::Explore,
            "stars" => Self::Stars,
            "gists" => Self::Gists,
            "notifications" => Self::Notifications,
            "account" => Self::Account,
            _ => Self::Current,
        }
    }
}

/// The GitHub page.
pub struct GitHubPage {
    shell: WeakEntity<Shell>,
    github: GitHubService,
    git: GitService,
    projects: Projects,
    data: std::path::PathBuf,
    table: Entity<RepositoriesTable>,
    current: Option<Entity<CurrentRepository>>,
    pulls: Option<Entity<MyPulls>>,
    boards: Option<Entity<ProjectsView>>,
    explore: Option<Entity<ExploreView>>,
    stars: Option<Entity<StarsView>>,
    snippets: Snippets,
    gists: Option<Entity<GistsView>>,
    account: Option<Entity<AccountView>>,
    inbox: Option<Entity<Inbox>>,
    section: Section,
    clone: Option<Entity<CloneDialog>>,
    create: Option<Entity<CreateDialog>>,
    subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for GitHubPage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GitHubPage").finish_non_exhaustive()
    }
}

impl GitHubPage {
    /// The page, on the current repository.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "built by the router like the other views"
    )]
    pub fn new(
        shell: WeakEntity<Shell>,
        services: Arc<Services>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (github, git) = (services.github.clone(), services.git.clone());
        let table = cx.new(|cx| {
            RepositoriesTable::new(github.clone(), git.clone(), services.projects.clone(), window, cx)
        });
        let subscriptions = vec![
            cx.subscribe_in(
                &table,
                window,
                |this: &mut Self, _, e: &OpenProject, window, cx| {
                    this.open_project(&e.0, ProjectTab::Overview, window, cx);
                },
            ),
            cx.subscribe_in(&table, window, |this: &mut Self, _, e: &OpenHere, window, cx| {
                this.show_repository(e.0.clone(), window, cx);
            }),
        ];
        let mut page = Self {
            shell,
            github,
            git,
            projects: services.projects.clone(),
            data: services.paths.data.clone(),
            table,
            current: None,
            pulls: None,
            boards: None,
            explore: None,
            stars: None,
            snippets: services.snippets.clone(),
            gists: None,
            account: None,
            inbox: None,
            section: Section::Current,
            clone: None,
            create: None,
            subscriptions,
        };
        page.show_section(Section::Current, window, cx);
        page
    }

    /// Shows a project's repository in the "current repository" tab.
    fn show_repository(&mut self, project: String, window: &mut Window, cx: &mut Context<Self>) {
        self.show_section(Section::Current, window, cx);
        if let Some(current) = &self.current {
            current.update(cx, |c, cx| c.show(project, window, cx));
        }
    }

    /// Shows the workflow runs of a project.
    pub fn show_actions(&mut self, project: String, window: &mut Window, cx: &mut Context<Self>) {
        self.show_section(Section::Current, window, cx);
        if let Some(current) = &self.current {
            current.update(cx, |c, cx| c.show_actions(project, window, cx));
        }
    }

    /// Shows a pull request, an issue… of a project.
    pub fn show_subject(&mut self, e: &OpenSubject, window: &mut Window, cx: &mut Context<Self>) {
        self.show_section(Section::Current, window, cx);
        if let Some(current) = &self.current {
            current.update(cx, |c, cx| c.show_subject(e.0.clone(), &e.1, window, cx));
        }
    }

    /// Shows the pull requests of the account.
    pub fn show_my_pulls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_section(Section::MyPulls, window, cx);
    }

    fn open_project(&self, id: &str, tab: ProjectTab, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(id) = uuid::Uuid::parse_str(id) else {
            return;
        };
        let _ = self
            .shell
            .update(cx, |s, cx| s.navigate(Route::Project(id, tab), window, cx));
    }

    fn on_done(&mut self, done: &Done, window: &mut Window, cx: &mut Context<Self>) {
        self.clone = None;
        self.create = None;
        if let Some(id) = &done.0 {
            self.show_repository(id.clone(), window, cx);
        }
        cx.notify();
    }

    fn open_clone(&mut self, url: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let github = self.github.clone();
        let dialog = cx.new(|cx| match url {
            Some(url) => CloneDialog::of(github, &url, window, cx),
            None => CloneDialog::new(github, window, cx),
        });
        self.subscriptions
            .push(cx.subscribe_in(&dialog, window, Self::on_clone_done));
        self.clone = Some(dialog);
        cx.notify();
    }

    fn open_create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let github = self.github.clone();
        let dialog = cx.new(|cx| CreateDialog::new(github, window, cx));
        self.subscriptions
            .push(cx.subscribe_in(&dialog, window, Self::on_create_done));
        self.create = Some(dialog);
        cx.notify();
    }

    fn on_clone_done(
        &mut self,
        _: &Entity<CloneDialog>,
        done: &Done,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.on_done(done, window, cx);
    }

    fn on_create_done(
        &mut self,
        _: &Entity<CreateDialog>,
        done: &Done,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.on_done(done, window, cx);
    }
}

impl GitHubPage {
    /// Shows a section (created the first time).
    fn show_section(&mut self, section: Section, window: &mut Window, cx: &mut Context<Self>) {
        self.section = section;
        if section == Section::Notifications && self.inbox.is_none() {
            let github = self.github.clone();
            let inbox = cx.new(|cx| Inbox::new(github, cx));
            self.subscriptions.push(cx.subscribe_in(
                &inbox,
                window,
                |this, _, e: &OpenSubject, window, cx| {
                    this.show_subject(e, window, cx);
                },
            ));
            self.inbox = Some(inbox);
        }
        if section == Section::MyPulls && self.pulls.is_none() {
            let github = self.github.clone();
            let pulls = cx.new(|cx| MyPulls::new(github, cx));
            self.subscriptions.push(cx.subscribe_in(
                &pulls,
                window,
                |this, _, e: &OpenSubject, window, cx| {
                    this.show_subject(e, window, cx);
                },
            ));
            self.pulls = Some(pulls);
        }
        if section == Section::Stars && self.stars.is_none() {
            let github = self.github.clone();
            let stars = cx.new(|cx| StarsView::new(github, window, cx));
            self.subscriptions.push(
                cx.subscribe_in(&stars, window, |this, _, e: &CloneUrl, window, cx| {
                    this.open_clone(Some(e.0.clone()), window, cx);
                }),
            );
            self.stars = Some(stars);
        }
        if section == Section::Projects && self.boards.is_none() {
            let github = self.github.clone();
            let boards = cx.new(|cx| ProjectsView::new(github, window, cx));
            self.subscriptions.push(cx.subscribe_in(
                &boards,
                window,
                |this, _, e: &ReadSubject, window, cx| {
                    this.show_section(Section::Explore, window, cx);
                    if let Some(explore) = &this.explore {
                        explore.update(cx, |v, cx| v.open_subject(e.0.clone(), e.1, cx));
                    }
                },
            ));
            self.boards = Some(boards);
        }
        if section == Section::Explore && self.explore.is_none() {
            self.explore = Some(self.new_explore(window, cx));
        }
        if section == Section::Account && self.account.is_none() {
            let github = self.github.clone();
            self.account = Some(cx.new(|cx| AccountView::new(github, window, cx)));
        }
        if section == Section::Gists && self.gists.is_none() {
            let (github, snippets) = (self.github.clone(), self.snippets.clone());
            let gists = cx.new(|cx| GistsView::new(github, snippets, window, cx));
            self.subscriptions.push(
                cx.subscribe_in(&gists, window, |this, _, e: &CloneUrl, window, cx| {
                    this.open_clone(Some(e.0.clone()), window, cx);
                }),
            );
            self.gists = Some(gists);
        }
        if section == Section::Current && self.current.is_none() {
            let (github, git, projects, data) = (
                self.github.clone(),
                self.git.clone(),
                self.projects.clone(),
                self.data.clone(),
            );
            let view = cx.new(|cx| CurrentRepository::new(github, git, projects, data, window, cx));
            self.subscriptions.push(cx.subscribe_in(
                &view,
                window,
                |this, _, e: &OpenTerminal, window, cx| {
                    this.open_project(&e.0, ProjectTab::Terminals, window, cx);
                },
            ));
            self.current = Some(view);
        }
        cx.notify();
    }

    fn new_explore(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<ExploreView> {
        let github = self.github.clone();
        let view = cx.new(|cx| ExploreView::new(github, window, cx));
        self.subscriptions.extend([
            cx.subscribe_in(&view, window, |this, _, e: &CloneUrl, window, cx| {
                this.open_clone(Some(e.0.clone()), window, cx);
            }),
            cx.subscribe_in(&view, window, |this, _, e: &OpenHere, window, cx| {
                this.show_repository(e.0.clone(), window, cx);
            }),
            cx.subscribe_in(&view, window, |this, _, e: &OpenSubject, window, cx| {
                this.show_subject(e, window, cx);
            }),
        ]);
        view
    }

    fn sections(&self, cx: &mut Context<Self>) -> Tabs {
        let items = vec![
            TabItem::new("current", msg!("github-page-current")),
            TabItem::new("repositories", msg!("github-page-repositories")),
            TabItem::new("pulls", msg!("github-page-pulls")),
            TabItem::new("projects", msg!("github-page-projects")),
            TabItem::new("explore", msg!("github-page-explore")),
            TabItem::new("stars", msg!("github-page-stars")),
            TabItem::new("gists", msg!("github-page-gists")),
            TabItem::new("notifications", msg!("github-page-notifications")),
            TabItem::new("account", msg!("github-page-account")),
        ];
        let this = cx.entity().downgrade();
        Tabs::new(
            "github-sections",
            msg!("github-page-sections"),
            items,
            self.section.key(),
        )
        .on_select(move |value, window, cx| {
            let section = Section::parse(value.as_ref());
            let _ = this.update(cx, |this, cx| this.show_section(section, window, cx));
        })
    }
}

impl Render for GitHubPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body: gpui::AnyElement = match self.section {
            Section::Current => self.current.clone().map(IntoElement::into_any_element),
            Section::Projects => self.boards.clone().map(IntoElement::into_any_element),
            Section::Explore => self.explore.clone().map(IntoElement::into_any_element),
            Section::Stars => self.stars.clone().map(IntoElement::into_any_element),
            Section::Gists => self.gists.clone().map(IntoElement::into_any_element),
            Section::Account => self.account.clone().map(IntoElement::into_any_element),
            Section::MyPulls => self.pulls.clone().map(IntoElement::into_any_element),
            Section::Notifications => self.inbox.clone().map(IntoElement::into_any_element),
            Section::Repositories => None,
        }
        .unwrap_or_else(|| self.table.clone().into_any_element());
        let actions = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                Button::new("github-clone", msg!("github-page-clone"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Secondary)
                    .icon(IconName::FolderPlus)
                    .on_click(cx.listener(|this, _, window, cx| this.open_clone(None, window, cx))),
            )
            .child(
                Button::new("github-create", msg!("github-page-create"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Secondary)
                    .icon(IconName::Plus)
                    .on_click(cx.listener(|this, _, window, cx| this.open_create(window, cx))),
            );
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .min_h_0()
            .child(
                ViewHeader::new(IconName::GitPullRequest, Page::GitHub.label())
                    .description(msg!("github-page-description"))
                    .action(actions),
            )
            .child(div().pt(px(4.0)).child(self.sections(cx)))
            .child(div().flex().flex_col().flex_1().min_h_0().min_w_0().child(body))
            .children(self.clone.clone())
            .children(self.create.clone())
    }
}
