//! The widgets of the dashboard and their layout: which ones are shown, in
//! which order, how wide (columns of a grid of 12) and how tall (rows).
//! Saved in `dashboard.json`, next to the layout of the window.

use std::path::{Path, PathBuf};

use nexora_i18n::{Msg, msg};
use nexora_widgets::IconName;

/// Columns of the grid.
pub const COLUMNS: u8 = 12;

/// The widths a widget can take, in columns.
pub const SPANS: [u8; 5] = [3, 4, 6, 8, 12];

/// The tallest widget, in rows.
pub const MAX_ROWS: u8 = 4;

/// Most shortcuts kept by the shortcuts widget.
pub const MAX_SHORTCUTS: usize = 24;

/// A widget of the dashboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Projects opened lately.
    RecentProjects,
    /// Favorite projects with their Git state.
    Favorites,
    /// Projects modified lately.
    RecentlyModified,
    /// Repositories that need something: conflicts, changes, commits to
    /// push or to pull.
    GitAttention,
    /// Terminals open.
    Terminals,
    /// Last commit of each repository.
    GitActivity,
    /// Failed workflows, pull requests to review and of the user.
    GitHub,
    /// Tasks late, due today or in progress.
    Tasks,
    /// The last notifications.
    Notifications,
    /// Pinned notes.
    PinnedNotes,
    /// Buttons chosen by the user.
    Shortcuts,
    /// The last search for projects.
    Discovery,
    /// Commits of the last seven days.
    Commits,
    /// Languages of the projects.
    Languages,
    /// Projects modified in the last thirty days.
    ActiveProjects,
    /// First steps.
    GettingStarted,
    /// Version, commit, platform.
    Build,
}

/// What the registry knows of a widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// Narrowest, in columns.
    pub min_span: u8,
    /// Widest, in columns.
    pub max_span: u8,
    /// Width when added.
    pub span: u8,
    /// Height when added, in rows.
    pub rows: u8,
}

impl Kind {
    /// Every widget, in the order of the gallery.
    pub const ALL: [Kind; 17] = [
        Kind::RecentProjects,
        Kind::GitAttention,
        Kind::Favorites,
        Kind::GitActivity,
        Kind::GitHub,
        Kind::Terminals,
        Kind::Tasks,
        Kind::Notifications,
        Kind::PinnedNotes,
        Kind::RecentlyModified,
        Kind::Shortcuts,
        Kind::Discovery,
        Kind::Commits,
        Kind::Languages,
        Kind::ActiveProjects,
        Kind::GettingStarted,
        Kind::Build,
    ];

    /// Stable identifier (also the one of the file).
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Kind::RecentProjects => "recentProjects",
            Kind::Favorites => "favorites",
            Kind::RecentlyModified => "recentlyModified",
            Kind::GitAttention => "gitAttention",
            Kind::Terminals => "terminals",
            Kind::GitActivity => "gitActivity",
            Kind::GitHub => "gitHub",
            Kind::Tasks => "tasks",
            Kind::Notifications => "notifications",
            Kind::PinnedNotes => "pinnedNotes",
            Kind::Shortcuts => "shortcuts",
            Kind::Discovery => "discovery",
            Kind::Commits => "commits",
            Kind::Languages => "languages",
            Kind::ActiveProjects => "activeProjects",
            Kind::GettingStarted => "gettingStarted",
            Kind::Build => "build",
        }
    }

    /// The widget of `id`.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.id() == id)
    }

    /// Its title.
    #[must_use]
    pub fn title(self) -> Msg {
        match self {
            Kind::RecentProjects => msg!("views-dashboard-widgets-recentProjects"),
            Kind::Favorites => msg!("views-dashboard-widgets-favorites"),
            Kind::RecentlyModified => msg!("views-dashboard-widgets-recentlyModified"),
            Kind::GitAttention => msg!("views-dashboard-widgets-gitAttention"),
            Kind::Terminals => msg!("views-dashboard-widgets-terminals"),
            Kind::GitActivity => msg!("views-dashboard-widgets-gitActivity"),
            Kind::GitHub => msg!("views-dashboard-widgets-gitHub"),
            Kind::Tasks => msg!("views-dashboard-widgets-tasks"),
            Kind::Notifications => msg!("views-dashboard-widgets-notifications"),
            Kind::PinnedNotes => msg!("views-dashboard-widgets-pinnedNotes"),
            Kind::Shortcuts => msg!("views-dashboard-widgets-shortcuts"),
            Kind::Discovery => msg!("views-dashboard-widgets-discovery"),
            Kind::Commits => msg!("views-dashboard-widgets-commits"),
            Kind::Languages => msg!("views-dashboard-widgets-languages"),
            Kind::ActiveProjects => msg!("views-dashboard-widgets-activeProjects"),
            Kind::GettingStarted => msg!("views-dashboard-widgets-gettingStarted"),
            Kind::Build => msg!("views-dashboard-widgets-build"),
        }
    }

    /// What it shows, in a sentence.
    #[must_use]
    pub fn about(self) -> Msg {
        match self {
            Kind::RecentProjects => msg!("views-dashboard-about-recentProjects"),
            Kind::Favorites => msg!("views-dashboard-about-favorites"),
            Kind::RecentlyModified => msg!("views-dashboard-about-recentlyModified"),
            Kind::GitAttention => msg!("views-dashboard-about-gitAttention"),
            Kind::Terminals => msg!("views-dashboard-about-terminals"),
            Kind::GitActivity => msg!("views-dashboard-about-gitActivity"),
            Kind::GitHub => msg!("views-dashboard-about-gitHub"),
            Kind::Tasks => msg!("views-dashboard-about-tasks"),
            Kind::Notifications => msg!("views-dashboard-about-notifications"),
            Kind::PinnedNotes => msg!("views-dashboard-about-pinnedNotes"),
            Kind::Shortcuts => msg!("views-dashboard-about-shortcuts"),
            Kind::Discovery => msg!("views-dashboard-about-discovery"),
            Kind::Commits => msg!("views-dashboard-about-commits"),
            Kind::Languages => msg!("views-dashboard-about-languages"),
            Kind::ActiveProjects => msg!("views-dashboard-about-activeProjects"),
            Kind::GettingStarted => msg!("views-dashboard-about-gettingStarted"),
            Kind::Build => msg!("views-dashboard-about-build"),
        }
    }

    /// Its icon.
    #[must_use]
    pub const fn icon(self) -> IconName {
        match self {
            Kind::RecentProjects => IconName::History,
            Kind::Favorites => IconName::Star,
            Kind::RecentlyModified => IconName::FileCode2,
            Kind::GitAttention => IconName::GitBranch,
            Kind::Terminals => IconName::SquareTerminal,
            Kind::GitActivity => IconName::GitCommitHorizontal,
            Kind::GitHub => IconName::GitPullRequest,
            Kind::Tasks => IconName::ListTodo,
            Kind::Notifications => IconName::Bell,
            Kind::PinnedNotes => IconName::Pin,
            Kind::Shortcuts => IconName::Command,
            Kind::Discovery => IconName::FolderSearch,
            Kind::Commits => IconName::ChartColumn,
            Kind::Languages => IconName::Braces,
            Kind::ActiveProjects => IconName::Activity,
            Kind::GettingStarted => IconName::Play,
            Kind::Build => IconName::Info,
        }
    }

    /// Its sizes.
    #[must_use]
    pub const fn spec(self) -> Spec {
        let (min_span, max_span, span, rows) = match self {
            Kind::RecentProjects | Kind::GitAttention | Kind::GitHub => (4, 12, 6, 2),
            Kind::GitActivity => (4, 12, 8, 2),
            Kind::Favorites
            | Kind::Terminals
            | Kind::RecentlyModified
            | Kind::Shortcuts
            | Kind::Tasks
            | Kind::Notifications
            | Kind::PinnedNotes
            | Kind::Commits
            | Kind::Languages
            | Kind::ActiveProjects => (3, 12, 4, 2),
            Kind::Discovery => (3, 8, 4, 2),
            Kind::GettingStarted => (3, 8, 6, 2),
            Kind::Build => (3, 6, 6, 2),
        };
        Spec {
            min_span,
            max_span,
            span,
            rows,
        }
    }
}

/// What a shortcut opens.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", content = "target", rename_all = "camelCase")]
pub enum Shortcut {
    /// A project of the catalogue (its identifier).
    Project(String),
    /// A saved command (its identifier), run after the usual consent.
    Command(String),
    /// A view (`Page` identifier).
    Page(String),
    /// A note (its identifier).
    Note(String),
    /// A web address, opened in the browser after a confirmation.
    Url(String),
}

impl Shortcut {
    /// The shortcut of a kind and its target; `None` when it is not known
    /// here.
    #[must_use]
    pub fn parse(kind: &str, target: &str) -> Option<Self> {
        let text = target.to_string();
        match kind {
            "project" => Some(Self::Project(text)),
            "command" => Some(Self::Command(text)),
            "note" => Some(Self::Note(text)),
            "page" => crate::nav::Page::from_id(target).map(|_| Self::Page(text)),
            "url" => crate::views::github::external::is_web_url(target).then_some(Self::Url(text)),
            _ => None,
        }
    }
}

/// A widget in the layout.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    /// The widget.
    pub kind: Kind,
    /// Width, in columns.
    pub span: u8,
    /// Height, in rows.
    pub rows: u8,
    /// Git activity: only the commits of the user.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mine: bool,
    /// Shortcuts widget: its buttons.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shortcuts: Vec<Shortcut>,
}

impl Placement {
    /// `kind` at its default size.
    #[must_use]
    pub fn new(kind: Kind) -> Self {
        let spec = kind.spec();
        Self {
            kind,
            span: spec.span,
            rows: spec.rows,
            mine: false,
            shortcuts: Vec::new(),
        }
    }

    /// The size brought back within the limits of its widget.
    fn clamp(&mut self) {
        let spec = self.kind.spec();
        let span = self.span.clamp(spec.min_span, spec.max_span);
        // The closest allowed width that fits.
        self.span = SPANS
            .into_iter()
            .filter(|s| (spec.min_span..=spec.max_span).contains(s))
            .min_by_key(|s| s.abs_diff(span))
            .unwrap_or(spec.span);
        self.rows = self.rows.clamp(1, MAX_ROWS);
        self.shortcuts.truncate(MAX_SHORTCUTS);
    }
}

/// The dashboard layout.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Layout {
    /// The widgets shown, in order.
    pub widgets: Vec<Placement>,
}

impl Default for Layout {
    fn default() -> Self {
        // Full lines of 12 columns.
        let at = |kind, span| Placement {
            span,
            ..Placement::new(kind)
        };
        Self {
            widgets: vec![
                at(Kind::GettingStarted, 4),
                at(Kind::RecentProjects, 8),
                at(Kind::GitAttention, 6),
                at(Kind::Favorites, 6),
                at(Kind::GitActivity, 8),
                at(Kind::Terminals, 4),
                at(Kind::Discovery, 6),
                at(Kind::Shortcuts, 6),
            ],
        }
    }
}

/// A layout made for a way of working.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    /// Coding: projects, repositories, terminals.
    Code,
    /// Reviewing on GitHub.
    Review,
    /// Following tasks and projects.
    Planning,
}

impl Preset {
    /// Every preset, in the order of the menu.
    pub const ALL: [Self; 3] = [Self::Code, Self::Review, Self::Planning];

    /// Stable identifier.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Review => "review",
            Self::Planning => "planning",
        }
    }

    /// Its name.
    #[must_use]
    pub fn title(self) -> Msg {
        match self {
            Self::Code => msg!("views-dashboard-preset-code"),
            Self::Review => msg!("views-dashboard-preset-review"),
            Self::Planning => msg!("views-dashboard-preset-planning"),
        }
    }

    /// Its icon.
    #[must_use]
    pub const fn icon(self) -> IconName {
        match self {
            Self::Code => IconName::FileCode2,
            Self::Review => IconName::GitPullRequest,
            Self::Planning => IconName::ListTodo,
        }
    }

    /// Its widgets, width and height, in full lines of 12 columns.
    const fn widgets(self) -> &'static [(Kind, u8, u8)] {
        match self {
            Self::Code => &[
                (Kind::RecentProjects, 8, 2),
                (Kind::Terminals, 4, 2),
                (Kind::GitAttention, 6, 2),
                (Kind::GitActivity, 6, 2),
                (Kind::RecentlyModified, 6, 2),
                (Kind::Shortcuts, 6, 2),
            ],
            Self::Review => &[
                (Kind::GitHub, 8, 3),
                (Kind::Notifications, 4, 3),
                (Kind::GitActivity, 6, 2),
                (Kind::GitAttention, 6, 2),
            ],
            Self::Planning => &[
                (Kind::Tasks, 6, 3),
                (Kind::PinnedNotes, 6, 3),
                (Kind::Favorites, 6, 2),
                (Kind::RecentProjects, 6, 2),
                (Kind::Notifications, 12, 1),
            ],
        }
    }
}

/// The file of the layout.
#[must_use]
pub fn file(data: &Path) -> PathBuf {
    data.join("dashboard.json")
}

/// The file of the layout of a workspace: `dashboard.json` for "All
/// projects"; another one starts as a copy of it.
#[must_use]
pub fn file_for(data: &Path, workspace: &str) -> PathBuf {
    if workspace == nexora_workspaces::ALL {
        return file(data);
    }
    let own = own_file(data, workspace);
    if !own.exists() {
        let _ = std::fs::copy(file(data), &own);
    }
    own
}

/// The file of the layout of a workspace other than "All projects",
/// whether it exists or not.
#[must_use]
pub fn own_file(data: &Path, workspace: &str) -> PathBuf {
    data.join(format!("dashboard-{workspace}.json"))
}

impl Layout {
    /// The layout saved in `path`; the default one when it is missing or
    /// unreadable.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|data| serde_json::from_slice::<Layout>(&data).ok())
            .map_or_else(Layout::default, Layout::normalized)
    }

    /// Writes the layout to `path`, replacing it at once.
    ///
    /// # Errors
    ///
    /// The file cannot be written.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let data = serde_json::to_vec_pretty(self)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, data)?;
        std::fs::rename(&tmp, path)
    }

    /// Each widget at most once, sizes within their limits.
    #[must_use]
    pub fn normalized(mut self) -> Self {
        let mut seen = Vec::new();
        self.widgets.retain(|p| {
            if seen.contains(&p.kind) {
                false
            } else {
                seen.push(p.kind);
                true
            }
        });
        for p in &mut self.widgets {
            p.clamp();
        }
        self
    }

    /// Whether `kind` is shown.
    #[must_use]
    pub fn contains(&self, kind: Kind) -> bool {
        self.widgets.iter().any(|p| p.kind == kind)
    }

    /// The placement of `kind`.
    #[must_use]
    pub fn get(&self, kind: Kind) -> Option<&Placement> {
        self.widgets.iter().find(|p| p.kind == kind)
    }

    fn get_mut(&mut self, kind: Kind) -> Option<&mut Placement> {
        self.widgets.iter_mut().find(|p| p.kind == kind)
    }

    fn index(&self, kind: Kind) -> Option<usize> {
        self.widgets.iter().position(|p| p.kind == kind)
    }

    /// The widgets that can be added.
    #[must_use]
    pub fn missing(&self) -> Vec<Kind> {
        Kind::ALL.into_iter().filter(|k| !self.contains(*k)).collect()
    }

    /// Adds `kind` at the end, at its default size; nothing if it is shown.
    pub fn add(&mut self, kind: Kind) {
        if !self.contains(kind) {
            self.widgets.push(Placement::new(kind));
        }
    }

    /// Adds `kind` at the place of `target`, or moves it there.
    pub fn put_at(&mut self, kind: Kind, target: Kind) {
        self.add(kind);
        self.move_to(kind, target);
    }

    /// Replaces the widgets by those of `preset`; the shortcuts and the
    /// filter of the user stay with the widgets it has too.
    pub fn apply(&mut self, preset: Preset) {
        let old = std::mem::take(&mut self.widgets);
        self.widgets = preset
            .widgets()
            .iter()
            .map(|(kind, span, rows)| {
                let known = old.iter().find(|p| p.kind == *kind).cloned();
                Placement {
                    span: *span,
                    rows: *rows,
                    ..known.unwrap_or_else(|| Placement::new(*kind))
                }
            })
            .collect();
    }

    /// Removes `kind`.
    pub fn remove(&mut self, kind: Kind) {
        self.widgets.retain(|p| p.kind != kind);
    }

    /// Puts `kind` at the place of `target` (drag and drop).
    pub fn move_to(&mut self, kind: Kind, target: Kind) {
        let (Some(from), Some(to)) = (self.index(kind), self.index(target)) else {
            return;
        };
        if from != to {
            let placement = self.widgets.remove(from);
            self.widgets.insert(to, placement);
        }
    }

    /// Moves `kind` `step` places (negative: towards the start).
    pub fn shift(&mut self, kind: Kind, step: isize) {
        let Some(from) = self.index(kind) else {
            return;
        };
        let to = from.saturating_add_signed(step).min(self.widgets.len() - 1);
        if from != to {
            let placement = self.widgets.remove(from);
            self.widgets.insert(to, placement);
        }
    }

    /// Makes `kind` one allowed width wider (`step` > 0) or narrower.
    pub fn resize(&mut self, kind: Kind, step: i8) {
        let Some(p) = self.get_mut(kind) else {
            return;
        };
        let spec = kind.spec();
        let allowed: Vec<u8> = SPANS
            .into_iter()
            .filter(|s| (spec.min_span..=spec.max_span).contains(s))
            .collect();
        let at = allowed.iter().position(|s| *s == p.span).unwrap_or(0);
        let next = if step > 0 {
            (at + 1).min(allowed.len() - 1)
        } else {
            at.saturating_sub(1)
        };
        p.span = allowed[next];
    }

    /// Makes `kind` one row taller (`step` > 0) or shorter.
    pub fn grow(&mut self, kind: Kind, step: i8) {
        if let Some(p) = self.get_mut(kind) {
            p.rows = p.rows.saturating_add_signed(step).clamp(1, MAX_ROWS);
        }
    }

    /// Shows only the commits of the user in the Git activity.
    pub fn set_mine(&mut self, mine: bool) {
        if let Some(p) = self.get_mut(Kind::GitActivity) {
            p.mine = mine;
        }
    }

    /// The shortcuts of the shortcuts widget.
    #[must_use]
    pub fn shortcuts(&self) -> &[Shortcut] {
        self.get(Kind::Shortcuts).map_or(&[], |p| p.shortcuts.as_slice())
    }

    /// Adds a shortcut; nothing if it is there or the widget is full.
    pub fn add_shortcut(&mut self, shortcut: Shortcut) {
        if let Some(p) = self.get_mut(Kind::Shortcuts)
            && !p.shortcuts.contains(&shortcut)
            && p.shortcuts.len() < MAX_SHORTCUTS
        {
            p.shortcuts.push(shortcut);
        }
    }

    /// Removes every shortcut and gives them back.
    pub fn take_shortcuts(&mut self) -> Vec<Shortcut> {
        self.get_mut(Kind::Shortcuts)
            .map_or_default(|p| std::mem::take(&mut p.shortcuts))
    }

    /// Removes a shortcut.
    pub fn remove_shortcut(&mut self, shortcut: &Shortcut) {
        if let Some(p) = self.get_mut(Kind::Shortcuts) {
            p.shortcuts.retain(|s| s != shortcut);
        }
    }
}

/// The width given to a widget of `span` columns in a grid of `width`
/// pixels: narrow grids put widgets side by side less.
#[must_use]
pub fn effective_span(span: u8, width: f32) -> u8 {
    if width < 700.0 {
        COLUMNS
    } else if width < 900.0 {
        // Halves: a third next to two thirds would no longer fit.
        if span == COLUMNS { COLUMNS } else { 6 }
    } else {
        span
    }
}

/// The lines of the grid: how many widgets each one takes, given their
/// widths. Counted in columns, not left to the wrapping of the pixels: two
/// thirds and one third, once rounded, may not fit in a whole.
#[must_use]
pub fn lines(spans: &[u8]) -> Vec<usize> {
    let mut lines = Vec::new();
    let mut used = 0;
    for span in spans {
        match lines.last_mut() {
            Some(count) if used + span <= COLUMNS => {
                *count += 1;
                used += span;
            }
            _ => {
                lines.push(1);
                used = *span;
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_widgets_fill_the_lines_in_order() {
        assert_eq!(lines(&[8, 4, 6, 6, 12, 6]), [2, 2, 1, 1]);
        assert_eq!(lines(&[8, 6, 4, 3]), [1, 2, 1]);
        assert_eq!(lines(&[3, 3, 3, 3, 3]), [4, 1]);
        assert_eq!(lines(&[]), [0; 0]);
    }

    #[test]
    fn a_preset_fills_its_lines_and_keeps_the_shortcuts() {
        for preset in Preset::ALL {
            let mut layout = Layout::default();
            layout.add_shortcut(Shortcut::Page("projects".into()));
            layout.apply(preset);
            assert_eq!(layout.clone().normalized(), layout, "{preset:?}: sizes allowed");
            let columns: u32 = layout.widgets.iter().map(|p| u32::from(p.span)).sum();
            assert_eq!(columns % u32::from(COLUMNS), 0, "{preset:?}");
            if layout.contains(Kind::Shortcuts) {
                assert_eq!(layout.shortcuts().len(), 1);
            }
        }
    }

    #[test]
    fn a_widget_of_the_gallery_is_put_where_it_is_dropped() {
        let mut layout = Layout::default();
        layout.put_at(Kind::Tasks, Kind::RecentProjects);
        assert_eq!(layout.widgets[1].kind, Kind::Tasks);
        layout.put_at(Kind::Tasks, Kind::GettingStarted);
        assert_eq!(layout.widgets[0].kind, Kind::Tasks);
    }

    #[test]
    fn the_layout_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = file(dir.path());
        assert_eq!(Layout::load(&path), Layout::default());
        let mut layout = Layout::default();
        layout.remove(Kind::Discovery);
        layout.resize(Kind::Favorites, 1);
        layout.add_shortcut(Shortcut::Page("terminals".into()));
        layout.set_mine(true);
        layout.save(&path).unwrap();
        assert_eq!(Layout::load(&path), layout);
    }

    #[test]
    fn an_unreadable_file_gives_the_default_layout() {
        let dir = tempfile::tempdir().unwrap();
        let path = file(dir.path());
        std::fs::write(&path, b"{ not json").unwrap();
        assert_eq!(Layout::load(&path), Layout::default());
    }

    #[test]
    fn a_saved_layout_is_brought_within_limits() {
        let json = r#"{"widgets":[
            {"kind":"build","span":12,"rows":9},
            {"kind":"build","span":3,"rows":1},
            {"kind":"favorites","span":5,"rows":0}
        ]}"#;
        let layout: Layout = serde_json::from_str::<Layout>(json).unwrap().normalized();
        assert_eq!(layout.widgets.len(), 2);
        assert_eq!((layout.widgets[0].span, layout.widgets[0].rows), (6, MAX_ROWS));
        assert_eq!((layout.widgets[1].span, layout.widgets[1].rows), (4, 1));
    }

    #[test]
    fn an_unknown_widget_makes_the_file_unreadable() {
        let json = r#"{"widgets":[{"kind":"weather","span":4,"rows":2}]}"#;
        assert!(serde_json::from_str::<Layout>(json).is_err());
    }

    #[test]
    fn widgets_are_added_removed_and_moved() {
        let mut layout = Layout::default();
        assert!(layout.missing().contains(&Kind::Build));
        layout.add(Kind::Build);
        layout.add(Kind::Build);
        assert_eq!(layout.widgets.iter().filter(|p| p.kind == Kind::Build).count(), 1);
        assert_eq!(layout.widgets.last().unwrap().kind, Kind::Build);

        let first = layout.widgets[0].kind;
        layout.move_to(Kind::Build, first);
        assert_eq!(layout.widgets[0].kind, Kind::Build);
        assert_eq!(layout.widgets[1].kind, first);

        layout.shift(Kind::Build, 1);
        assert_eq!(layout.widgets[1].kind, Kind::Build);
        layout.shift(Kind::Build, -5);
        assert_eq!(layout.widgets[0].kind, Kind::Build);
        layout.shift(Kind::Build, 99);
        assert_eq!(layout.widgets.last().unwrap().kind, Kind::Build);

        layout.remove(Kind::Build);
        assert!(!layout.contains(Kind::Build));
    }

    #[test]
    fn sizes_stay_within_the_widget_limits() {
        let mut layout = Layout::default();
        layout.add(Kind::Build);
        for _ in 0..5 {
            layout.resize(Kind::Build, 1);
        }
        assert_eq!(layout.get(Kind::Build).unwrap().span, 6);
        for _ in 0..5 {
            layout.resize(Kind::Build, -1);
        }
        assert_eq!(layout.get(Kind::Build).unwrap().span, 3);
        for _ in 0..9 {
            layout.grow(Kind::Build, 1);
        }
        assert_eq!(layout.get(Kind::Build).unwrap().rows, MAX_ROWS);
        for _ in 0..9 {
            layout.grow(Kind::Build, -1);
        }
        assert_eq!(layout.get(Kind::Build).unwrap().rows, 1);
    }

    #[test]
    fn shortcuts_are_kept_once_and_bounded() {
        let mut layout = Layout::default();
        layout.add_shortcut(Shortcut::Project("a".into()));
        layout.add_shortcut(Shortcut::Project("a".into()));
        assert_eq!(layout.shortcuts().len(), 1);
        for i in 0..40 {
            layout.add_shortcut(Shortcut::Command(i.to_string()));
        }
        assert_eq!(layout.shortcuts().len(), MAX_SHORTCUTS);
        layout.remove_shortcut(&Shortcut::Project("a".into()));
        assert!(!layout.shortcuts().contains(&Shortcut::Project("a".into())));
        layout.remove(Kind::Shortcuts);
        layout.add_shortcut(Shortcut::Project("b".into()));
        assert_eq!(layout.shortcuts(), &[] as &[Shortcut]);
    }

    #[test]
    fn the_default_layout_fills_whole_lines() {
        let layout = Layout::default();
        assert_eq!(layout.clone().normalized(), layout);
        let total: u32 = layout.widgets.iter().map(|p| u32::from(p.span)).sum();
        assert_eq!(total % u32::from(COLUMNS), 0);
    }

    #[test]
    fn narrow_grids_widen_the_widgets() {
        assert_eq!(effective_span(3, 1400.0), 3);
        assert_eq!(effective_span(3, 800.0), 6);
        assert_eq!(effective_span(8, 800.0), 6);
        assert_eq!(effective_span(12, 800.0), 12);
        assert_eq!(effective_span(4, 600.0), 12);
    }

    #[test]
    fn every_widget_has_a_stable_id_and_valid_sizes() {
        for kind in Kind::ALL {
            assert_eq!(Kind::from_id(kind.id()), Some(kind));
            let spec = kind.spec();
            assert!(SPANS.contains(&spec.min_span) && SPANS.contains(&spec.max_span));
            assert!((spec.min_span..=spec.max_span).contains(&spec.span));
            assert!((1..=MAX_ROWS).contains(&spec.rows));
            let json = serde_json::to_string(&kind).unwrap();
            assert_eq!(json, format!("\"{}\"", kind.id()));
        }
    }

    proptest::proptest! {
        /// Any `dashboard.json` that reads gives each widget once, within its
        /// sizes; normalising twice changes nothing.
        #[test]
        fn fuzz_any_dashboard_file_is_normalised(data in nexora_core::fuzz::inputs(
            nexora_core::fuzz::crate_corpus(env!("CARGO_MANIFEST_DIR"), "dashboard"),
            4096,
        )) {
            if let Ok(layout) = serde_json::from_slice::<Layout>(&data) {
                let layout = layout.normalized();
                for (i, p) in layout.widgets.iter().enumerate() {
                    let spec = p.kind.spec();
                    proptest::prop_assert!(!layout.widgets[..i].iter().any(|o| o.kind == p.kind));
                    proptest::prop_assert!(SPANS.contains(&p.span) && (spec.min_span..=spec.max_span).contains(&p.span));
                    proptest::prop_assert!((1..=MAX_ROWS).contains(&p.rows));
                    proptest::prop_assert!(p.shortcuts.len() <= MAX_SHORTCUTS);
                }
                proptest::prop_assert_eq!(layout.clone().normalized(), layout);
            }
        }
    }
}
