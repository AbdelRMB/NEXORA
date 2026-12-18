//! The GitHub section: every repository linked to GitHub on this computer;
//! clone a repository or create a new one; the current repository, as in
//! GitHub Desktop.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, AppContext, Context, Entity, Global, IntoElement, ParentElement, Render, Styled, Subscription,
    WeakEntity, Window, div,
};
use nexora_i18n::msg;
use nexora_ui::scale::px;
use nexora_widgets::navigation::{TabItem, Tabs, ViewHeader};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use super::create::{CloneDialog, CreateDialog, Done};
use super::current::CurrentRepository;
use super::repositories::{OpenHere, OpenProject, RepositoriesTable};
use crate::git::GitService;
use crate::github::GitHubService;
use crate::nav::{Page, ProjectTab, Route};
use crate::shell::Shell;
use crate::startup::Services;

/// The project whose repository the "current repository" tab shows next.
/// Read through the cell: changing the global notifies its observers.
#[derive(Debug, Default)]
struct PendingRepository(Rc<RefCell<Option<String>>>);

impl Global for PendingRepository {}

/// Asks the GitHub section to show `project` in its "current repository"
/// tab; navigating to the section is the caller's.
pub(crate) fn show_in_section(project: String, cx: &mut App) {
    let cell = cx
        .try_global::<PendingRepository>()
        .map_or_else(Default::default, |p| p.0.clone());
    *cell.borrow_mut() = Some(project);
    cx.set_global(PendingRepository(cell));
}

/// The GitHub page.
pub struct GitHubPage {
    shell: WeakEntity<Shell>,
    github: GitHubService,
    git: GitService,
    data: std::path::PathBuf,
    table: Entity<RepositoriesTable>,
    current: Option<Entity<CurrentRepository>>,
    showing_current: bool,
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
    /// The page; a repository opens the GitHub tab of its project.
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
        let table = cx.new(|cx| RepositoriesTable::new(github.clone(), git.clone(), window, cx));
        let subscriptions = vec![
            cx.subscribe_in(
                &table,
                window,
                |this: &mut Self, _, e: &OpenProject, window, cx| {
                    this.open_project(&e.0, ProjectTab::GitHub, window, cx);
                },
            ),
            cx.subscribe_in(&table, window, |this: &mut Self, _, e: &OpenHere, window, cx| {
                this.show_repository(e.0.clone(), window, cx);
            }),
            cx.observe_global_in::<PendingRepository>(window, |this, window, cx| {
                this.take_pending(window, cx);
            }),
        ];
        let mut page = Self {
            shell,
            github,
            git,
            data: services.paths.data.clone(),
            table,
            current: None,
            showing_current: false,
            clone: None,
            create: None,
            subscriptions,
        };
        page.take_pending(window, cx);
        page
    }

    /// Shows the repository another view asked for, if any.
    fn take_pending(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pending = cx
            .try_global::<PendingRepository>()
            .and_then(|p| p.0.borrow_mut().take());
        if let Some(project) = pending {
            self.show_repository(project, window, cx);
        }
    }

    /// Shows a project's repository in the "current repository" tab.
    fn show_repository(&mut self, project: String, window: &mut Window, cx: &mut Context<Self>) {
        self.show_section(true, window, cx);
        if let Some(current) = &self.current {
            current.update(cx, |c, cx| c.show(project, window, cx));
        }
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
            self.open_project(id, ProjectTab::Overview, window, cx);
        }
        cx.notify();
    }

    fn open_clone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let github = self.github.clone();
        let dialog = cx.new(|cx| CloneDialog::new(github, window, cx));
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
    /// Shows the repositories, or the current repository (created the
    /// first time).
    fn show_section(&mut self, current: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.showing_current = current;
        if current && self.current.is_none() {
            let (github, git, data) = (self.github.clone(), self.git.clone(), self.data.clone());
            self.current = Some(cx.new(|cx| CurrentRepository::new(github, git, data, window, cx)));
        }
        cx.notify();
    }

    fn sections(&self, cx: &mut Context<Self>) -> Tabs {
        let items = vec![
            TabItem::new("repositories", msg!("github-page-repositories")),
            TabItem::new("current", msg!("github-page-current")),
        ];
        let this = cx.entity().downgrade();
        Tabs::new(
            "github-sections",
            msg!("github-page-sections"),
            items,
            if self.showing_current {
                "current"
            } else {
                "repositories"
            },
        )
        .on_select(move |value, window, cx| {
            let current = value.as_ref() == "current";
            let _ = this.update(cx, |this, cx| this.show_section(current, window, cx));
        })
    }
}

impl Render for GitHubPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body: gpui::AnyElement = match &self.current {
            Some(current) if self.showing_current => current.clone().into_any_element(),
            _ => self.table.clone().into_any_element(),
        };
        let actions = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                Button::new("github-clone", msg!("github-page-clone"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Secondary)
                    .icon(IconName::FolderPlus)
                    .on_click(cx.listener(|this, _, window, cx| this.open_clone(window, cx))),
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
            .child(div().px(px(16.0)).pt(px(4.0)).child(self.sections(cx)))
            .child(div().flex().flex_col().flex_1().min_h_0().min_w_0().child(body))
            .children(self.clone.clone())
            .children(self.create.clone())
    }
}
