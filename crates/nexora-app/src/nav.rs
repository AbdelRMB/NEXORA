//! The pages of the application, their routes and the navigation history.

use nexora_i18n::{Msg, msg};
use nexora_widgets::IconName;

/// An entry of the sidebar: one page of the application.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    /// Overview.
    Dashboard,
    /// Projects found on the computer.
    Projects,
    /// Any file or folder of the computer.
    Editor,
    /// GitHub.
    GitHub,
    /// Terminals.
    Terminals,
    /// Tasks.
    Tasks,
    /// Notes.
    Notes,
    /// Snippets.
    Snippets,
    /// Environments.
    Environments,
    /// Search.
    Search,
    /// Statistics.
    Statistics,
    /// GitLab and Bitbucket.
    Forges,
    /// The Docker engine.
    Docker,
    /// The clusters of the user.
    Kubernetes,
    /// The databases of the user.
    Databases,
    /// Extensions.
    Extensions,
    /// Settings: never hidden, so the sidebar can always be restored.
    Settings,
}

impl Page {
    /// Every page, in the default order of the sidebar.
    pub const ALL: [Page; 17] = [
        Page::Dashboard,
        Page::Projects,
        Page::Editor,
        Page::GitHub,
        Page::Terminals,
        Page::Tasks,
        Page::Notes,
        Page::Snippets,
        Page::Environments,
        Page::Search,
        Page::Statistics,
        Page::Forges,
        Page::Docker,
        Page::Kubernetes,
        Page::Databases,
        Page::Extensions,
        Page::Settings,
    ];

    /// Stable identifier (saved layout, commands).
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Page::Dashboard => "dashboard",
            Page::Projects => "projects",
            Page::Editor => "editor",
            Page::GitHub => "github",
            Page::Terminals => "terminals",
            Page::Tasks => "tasks",
            Page::Notes => "notes",
            Page::Snippets => "snippets",
            Page::Environments => "environments",
            Page::Search => "search",
            Page::Statistics => "statistics",
            Page::Forges => "forges",
            Page::Docker => "docker",
            Page::Kubernetes => "kubernetes",
            Page::Databases => "databases",
            Page::Extensions => "extensions",
            Page::Settings => "settings",
        }
    }

    /// The page of an identifier.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }

    /// Its icon.
    #[must_use]
    pub const fn icon(self) -> IconName {
        match self {
            Page::Dashboard => IconName::LayoutDashboard,
            Page::Projects => IconName::FolderGit2,
            Page::Editor => IconName::FileCode2,
            Page::GitHub => IconName::GitPullRequest,
            Page::Terminals => IconName::SquareTerminal,
            Page::Tasks => IconName::ListTodo,
            Page::Notes => IconName::NotebookPen,
            Page::Snippets => IconName::Braces,
            Page::Environments => IconName::FileKey,
            Page::Search => IconName::Search,
            Page::Statistics => IconName::ChartColumn,
            Page::Forges => IconName::GitFork,
            Page::Docker => IconName::Box,
            Page::Kubernetes => IconName::ShipWheel,
            Page::Databases => IconName::Database,
            Page::Extensions => IconName::Blocks,
            Page::Settings => IconName::Settings,
        }
    }

    /// Its name.
    #[must_use]
    pub fn label(self) -> Msg {
        match self {
            Page::Dashboard => msg!("shell-nav-dashboard"),
            Page::Projects => msg!("shell-nav-projects"),
            Page::Editor => msg!("shell-nav-editor"),
            Page::GitHub => msg!("shell-nav-github"),
            Page::Terminals => msg!("shell-nav-terminals"),
            Page::Tasks => msg!("shell-nav-tasks"),
            Page::Notes => msg!("shell-nav-notes"),
            Page::Snippets => msg!("shell-nav-snippets"),
            Page::Environments => msg!("shell-nav-environments"),
            Page::Search => msg!("shell-nav-search"),
            Page::Statistics => msg!("shell-nav-statistics"),
            Page::Forges => msg!("shell-nav-forges"),
            Page::Docker => msg!("shell-nav-docker"),
            Page::Kubernetes => msg!("shell-nav-kubernetes"),
            Page::Databases => msg!("shell-nav-databases"),
            Page::Extensions => msg!("shell-nav-extensions"),
            Page::Settings => msg!("shell-nav-settings"),
        }
    }

    /// A page that cannot be hidden.
    #[must_use]
    pub const fn locked(self) -> bool {
        matches!(self, Page::Settings)
    }

    /// Default shortcut.
    #[must_use]
    pub const fn shortcut(self) -> Option<&'static str> {
        match self {
            Page::Dashboard => Some("Mod+1"),
            Page::Projects => Some("Mod+2"),
            Page::GitHub => Some("Mod+3"),
            Page::Terminals => Some("Mod+4"),
            Page::Tasks => Some("Mod+5"),
            Page::Notes => Some("Mod+6"),
            Page::Search => Some("Mod+Shift+F"),
            Page::Settings => Some("Mod+,"),
            _ => None,
        }
    }
}

/// A section of the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SettingsSection {
    /// Language, backups, folders.
    General,
    /// Theme, accent, animations.
    Appearance,
    /// Discovery of the projects.
    Projects,
    /// The workspaces.
    Workspaces,
    /// Shells, appearance, sessions of the terminals.
    Terminal,
    /// Git executable, pull, automatic fetch, protected branches.
    Git,
    /// Account, quota, refresh.
    GitHub,
    /// The keys of the commands.
    Shortcuts,
    /// How each category is announced, do not disturb.
    Notifications,
    /// Version, automatic updates.
    Updates,
    /// What is kept on the computer, and clearing it.
    Privacy,
    /// The other computers of the user, and the teams.
    Sync,
    /// Sizes, backups, clean-up, reset.
    Storage,
    /// Logs and diagnostics.
    Advanced,
}

impl SettingsSection {
    /// Every section, in order.
    pub const ALL: [SettingsSection; 14] = [
        SettingsSection::General,
        SettingsSection::Appearance,
        SettingsSection::Projects,
        SettingsSection::Workspaces,
        SettingsSection::Terminal,
        SettingsSection::Git,
        SettingsSection::GitHub,
        SettingsSection::Shortcuts,
        SettingsSection::Notifications,
        SettingsSection::Updates,
        SettingsSection::Privacy,
        SettingsSection::Sync,
        SettingsSection::Storage,
        SettingsSection::Advanced,
    ];

    /// Stable identifier.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            SettingsSection::General => "general",
            SettingsSection::Appearance => "appearance",
            SettingsSection::Projects => "projects",
            SettingsSection::Workspaces => "workspaces",
            SettingsSection::Terminal => "terminal",
            SettingsSection::Git => "git",
            SettingsSection::GitHub => "github",
            SettingsSection::Shortcuts => "shortcuts",
            SettingsSection::Notifications => "notifications",
            SettingsSection::Updates => "updates",
            SettingsSection::Privacy => "privacy",
            SettingsSection::Sync => "sync",
            SettingsSection::Storage => "storage",
            SettingsSection::Advanced => "advanced",
        }
    }

    /// Its icon.
    #[must_use]
    pub const fn icon(self) -> IconName {
        match self {
            SettingsSection::General => IconName::SlidersHorizontal,
            SettingsSection::Appearance => IconName::Paintbrush,
            SettingsSection::Projects => IconName::FolderGit2,
            SettingsSection::Workspaces => IconName::Layers,
            SettingsSection::Terminal => IconName::SquareTerminal,
            SettingsSection::Git => IconName::GitBranch,
            SettingsSection::GitHub => IconName::GitPullRequest,
            SettingsSection::Shortcuts => IconName::Keyboard,
            SettingsSection::Notifications => IconName::Bell,
            SettingsSection::Updates => IconName::CloudDownload,
            SettingsSection::Privacy => IconName::ShieldCheck,
            SettingsSection::Sync => IconName::Users,
            SettingsSection::Storage => IconName::DatabaseBackup,
            SettingsSection::Advanced => IconName::Settings,
        }
    }

    /// Its name.
    #[must_use]
    pub fn label(self) -> Msg {
        match self {
            SettingsSection::General => msg!("settings-sections-general"),
            SettingsSection::Appearance => msg!("settings-sections-appearance"),
            SettingsSection::Projects => msg!("settings-sections-projects"),
            SettingsSection::Workspaces => msg!("shell-workspace-title"),
            SettingsSection::Terminal => msg!("settings-sections-terminal"),
            SettingsSection::Git => msg!("settings-sections-git"),
            SettingsSection::GitHub => msg!("settings-sections-github"),
            SettingsSection::Shortcuts => msg!("settings-sections-shortcuts"),
            SettingsSection::Notifications => msg!("settings-sections-notifications"),
            SettingsSection::Updates => msg!("settings-sections-updates"),
            SettingsSection::Privacy => msg!("settings-sections-privacy"),
            SettingsSection::Sync => msg!("sync-title"),
            SettingsSection::Storage => msg!("settings-sections-storage"),
            SettingsSection::Advanced => msg!("settings-sections-advanced"),
        }
    }
}

/// A tab of the project view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProjectTab {
    /// Description, technologies, Git, GitHub, activity.
    Overview,
    /// Files.
    Files,
    /// Git (R09).
    Git,
    /// Terminals (R11).
    Terminals,
    /// Tasks.
    Tasks,
    /// Notes.
    Notes,
    /// What the manifests declare.
    Dependencies,
    /// HTTP requests.
    Requests,
    /// Metadata, tags, status, removal.
    Settings,
}

impl ProjectTab {
    /// Every tab, in order.
    pub const ALL: [ProjectTab; 9] = [
        ProjectTab::Overview,
        ProjectTab::Files,
        ProjectTab::Git,
        ProjectTab::Terminals,
        ProjectTab::Tasks,
        ProjectTab::Notes,
        ProjectTab::Dependencies,
        ProjectTab::Requests,
        ProjectTab::Settings,
    ];

    /// Stable identifier.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            ProjectTab::Overview => "overview",
            ProjectTab::Files => "files",
            ProjectTab::Git => "git",
            ProjectTab::Terminals => "terminals",
            ProjectTab::Tasks => "tasks",
            ProjectTab::Notes => "notes",
            ProjectTab::Dependencies => "dependencies",
            ProjectTab::Requests => "requests",
            ProjectTab::Settings => "settings",
        }
    }

    /// The tab of an identifier.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.id() == id)
    }

    /// Its icon.
    #[must_use]
    pub const fn icon(self) -> IconName {
        match self {
            ProjectTab::Overview => IconName::LayoutDashboard,
            ProjectTab::Files => IconName::Code,
            ProjectTab::Git => IconName::GitBranch,
            ProjectTab::Terminals => IconName::SquareTerminal,
            ProjectTab::Tasks => IconName::ListTodo,
            ProjectTab::Notes => IconName::NotebookPen,
            ProjectTab::Dependencies => IconName::Box,
            ProjectTab::Requests => IconName::Cloud,
            ProjectTab::Settings => IconName::Settings,
        }
    }

    /// Its name.
    #[must_use]
    pub fn label(self) -> Msg {
        Msg::dynamic(nexora_i18n::msg_prefix!("views-project-tabs-"), self.id())
    }
}
/// Where the main area is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Route {
    /// A page other than the settings.
    Page(Page),
    /// A section of the settings.
    Settings(SettingsSection),
    /// A project, on one of its tabs.
    Project(uuid::Uuid, ProjectTab),
    /// Projects › Git: every repository.
    Repositories,
}

impl Default for Route {
    fn default() -> Self {
        Route::Page(Page::Dashboard)
    }
}

impl Route {
    /// The route of a sidebar entry (the settings open on their first section).
    #[must_use]
    pub const fn of(page: Page) -> Self {
        match page {
            Page::Settings => Route::Settings(SettingsSection::General),
            other => Route::Page(other),
        }
    }

    /// The sidebar entry it belongs to.
    #[must_use]
    pub const fn page(self) -> Page {
        match self {
            Route::Page(page) => page,
            Route::Settings(_) => Page::Settings,
            Route::Project(..) | Route::Repositories => Page::Projects,
        }
    }

    /// Its path, saved to reopen it: `/dashboard`, `/settings/general`.
    #[must_use]
    pub fn path(self) -> String {
        match self {
            Route::Page(page) => format!("/{}", page.id()),
            Route::Settings(section) => format!("/settings/{}", section.id()),
            Route::Project(id, ProjectTab::Overview) => format!("/projects/{id}"),
            Route::Project(id, tab) => format!("/projects/{id}/{}", tab.id()),
            Route::Repositories => "/projects/git".to_string(),
        }
    }

    /// The route of a saved path; `None` for an unknown one.
    #[must_use]
    pub fn parse(path: &str) -> Option<Self> {
        let mut parts = path.strip_prefix('/')?.split('/');
        let page = Page::from_id(parts.next()?)?;
        let rest = parts.next().filter(|s| !s.is_empty());
        let tab = parts.next();
        if parts.next().is_some() {
            return None;
        }
        if let (Page::Projects, Some("git"), None) = (page, rest, tab) {
            return Some(Route::Repositories);
        }
        if let (Page::Projects, Some(id)) = (page, rest) {
            let tab = match tab {
                // The tab of an earlier version: GitHub has its own section.
                Some("github") => return Some(Route::Page(Page::GitHub)),
                None => ProjectTab::Overview,
                Some(t) => ProjectTab::from_id(t).filter(|t| *t != ProjectTab::Overview)?,
            };
            return uuid::Uuid::parse_str(id).ok().map(|id| Route::Project(id, tab));
        }
        if tab.is_some() {
            return None;
        }
        match (page, rest) {
            (Page::Settings, None) => Some(Route::of(page)),
            (Page::Settings, Some(id)) => SettingsSection::ALL
                .into_iter()
                .find(|s| s.id() == id)
                .map(Route::Settings),
            (_, None) => Some(Route::Page(page)),
            (_, Some(_)) => None,
        }
    }

    /// The breadcrumb: each entry with the route it leads to (`None` for the
    /// current one).
    #[must_use]
    pub fn crumbs(self) -> Vec<(Msg, Option<Route>)> {
        match self {
            Route::Page(page) => vec![(page.label(), None)],
            Route::Settings(section) => vec![
                (Page::Settings.label(), Some(Route::of(Page::Settings))),
                (section.label(), None),
            ],
            Route::Project(_, tab) => vec![
                (Page::Projects.label(), Some(Route::of(Page::Projects))),
                (tab.label(), None),
            ],
            Route::Repositories => vec![
                (Page::Projects.label(), Some(Route::of(Page::Projects))),
                (msg!("git-all-title"), None),
            ],
        }
    }
}

/// Routes kept to go back.
const MAX_HISTORY: usize = 50;

/// Back and forward navigation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    back: Vec<Route>,
    current: Route,
    forward: Vec<Route>,
}

impl History {
    /// A history that starts on `route`.
    #[must_use]
    pub fn new(route: Route) -> Self {
        Self {
            back: Vec::new(),
            current: route,
            forward: Vec::new(),
        }
    }

    /// The current route.
    #[must_use]
    pub fn current(&self) -> Route {
        self.current
    }

    /// The last route out of the projects: where "Global view" goes back.
    #[must_use]
    pub fn last_global(&self) -> Route {
        std::iter::once(&self.current)
            .chain(self.back.iter().rev())
            .copied()
            .find(|route| !matches!(route, Route::Project(..)))
            .unwrap_or_default()
    }

    /// Goes to `route`; `false` when it is already the current one.
    pub fn go(&mut self, route: Route) -> bool {
        if route == self.current {
            return false;
        }
        self.back.push(self.current);
        if self.back.len() > MAX_HISTORY {
            self.back.remove(0);
        }
        self.forward.clear();
        self.current = route;
        true
    }

    /// Goes back; `false` at the start.
    pub fn back(&mut self) -> bool {
        let Some(route) = self.back.pop() else {
            return false;
        };
        self.forward.push(self.current);
        self.current = route;
        true
    }

    /// Goes forward again; `false` at the end.
    pub fn forward(&mut self) -> bool {
        let Some(route) = self.forward.pop() else {
            return false;
        };
        self.back.push(self.current);
        self.current = route;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_route_reads_back_from_its_path() {
        for page in Page::ALL {
            let route = Route::of(page);
            assert_eq!(Route::parse(&route.path()), Some(route));
        }
        for section in SettingsSection::ALL {
            let route = Route::Settings(section);
            assert_eq!(Route::parse(&route.path()), Some(route));
        }
        let id = uuid::Uuid::now_v7();
        for tab in ProjectTab::ALL {
            let route = Route::Project(id, tab);
            assert_eq!(Route::parse(&route.path()), Some(route));
        }
        assert_eq!(Route::parse("/projects/git"), Some(Route::Repositories));
        assert_eq!(Route::Repositories.path(), "/projects/git");
    }

    #[test]
    fn unknown_paths_are_refused() {
        for path in [
            "",
            "dashboard",
            "/",
            "/nope",
            "/dashboard/x",
            "/settings/x",
            "/settings/general/x",
            "/projects/not-an-id",
            "/projects/0190a6c2-7b3e-7d4f-8a1b-2c3d4e5f6a7b/overview",
            "/projects/0190a6c2-7b3e-7d4f-8a1b-2c3d4e5f6a7b/x",
            "/projects/0190a6c2-7b3e-7d4f-8a1b-2c3d4e5f6a7b/git/x",
        ] {
            assert_eq!(Route::parse(path), None, "{path}");
        }
        assert_eq!(
            Route::parse("/settings"),
            Some(Route::Settings(SettingsSection::General))
        );
    }

    #[test]
    fn the_history_goes_back_and_forward() {
        let tasks = Route::of(Page::Tasks);
        let notes = Route::of(Page::Notes);
        let mut history = History::new(Route::default());
        assert!(!history.go(Route::default()));
        assert!(history.go(tasks));
        assert!(history.go(notes));
        assert!(history.back());
        assert_eq!(history.current(), tasks);
        assert!(history.forward());
        assert_eq!(history.current(), notes);
        assert!(!history.forward());
        history.back();
        history.go(Route::of(Page::Search));
        assert!(!history.forward(), "a new route drops the forward routes");
        assert!(history.back() && history.back());
        assert!(!history.back());
    }

    #[test]
    fn the_global_view_is_the_last_page_out_of_the_projects() {
        let project = |tab| Route::Project(uuid::Uuid::nil(), tab);
        let mut history = History::new(project(ProjectTab::Git));
        assert_eq!(history.last_global(), Route::default());
        history.go(Route::of(Page::Notes));
        history.go(project(ProjectTab::Git));
        history.go(project(ProjectTab::Files));
        assert_eq!(history.last_global(), Route::of(Page::Notes));
    }

    #[test]
    fn the_history_is_bounded() {
        let mut history = History::new(Route::default());
        for i in 0..(MAX_HISTORY * 2) {
            history.go(Route::of(if i % 2 == 0 { Page::Tasks } else { Page::Notes }));
        }
        let mut steps = 0;
        while history.back() {
            steps += 1;
        }
        assert_eq!(steps, MAX_HISTORY);
    }
}
