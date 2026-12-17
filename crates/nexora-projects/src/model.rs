//! The projects of the catalogue and the filters that select them.

use nexora_core::{AppError, ErrorCode};
use serde::Deserialize;

/// The lifecycle state of a project. `Missing` and `VolumeUnavailable` are
/// set by discovery; `Archived` and `Hidden` by the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    /// Shown by default.
    Active,
    /// The folder is gone.
    Missing,
    /// The drive is unplugged.
    VolumeUnavailable,
    /// Out of the default views, still searchable.
    Archived,
    /// Only in the "hidden" view.
    Hidden,
}

impl Status {
    /// Every status.
    pub const ALL: [Status; 5] = [
        Status::Active,
        Status::Missing,
        Status::VolumeUnavailable,
        Status::Archived,
        Status::Hidden,
    ];

    /// The statuses shown when a filter names none.
    pub const DEFAULT: [Status; 3] = [Status::Active, Status::Missing, Status::VolumeUnavailable];

    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Status::Active => "active",
            Status::Missing => "missing",
            Status::VolumeUnavailable => "volume_unavailable",
            Status::Archived => "archived",
            Status::Hidden => "hidden",
        }
    }

    /// Reads a stored status; unknown text is `Active`.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|s| s.as_str() == text)
            .unwrap_or(Status::Active)
    }
}

/// How a project entered the catalogue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// Found by discovery.
    Discovered,
    /// Added by the user.
    Manual,
}

impl Source {
    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Source::Discovered => "discovered",
            Source::Manual => "manual",
        }
    }

    /// Reads a stored source; unknown text is `Discovered`.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        if text == "manual" {
            Source::Manual
        } else {
            Source::Discovered
        }
    }
}

/// A Git condition a list can be filtered on. `Modified` covers staged,
/// unstaged and untracked changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GitState {
    /// Local changes.
    Modified,
    /// Commits to push.
    Ahead,
    /// Commits to pull.
    Behind,
    /// Merge conflicts.
    Conflicts,
    /// Nothing to commit.
    Clean,
}

impl GitState {
    /// Every Git state.
    pub const ALL: [GitState; 5] = [
        GitState::Modified,
        GitState::Ahead,
        GitState::Behind,
        GitState::Conflicts,
        GitState::Clean,
    ];

    /// The text used by the query.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            GitState::Modified => "modified",
            GitState::Ahead => "ahead",
            GitState::Behind => "behind",
            GitState::Conflicts => "conflicts",
            GitState::Clean => "clean",
        }
    }
}

/// A label attached to projects.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Tag {
    /// Identifier.
    pub id: String,
    /// Name, unique without case.
    pub name: String,
    /// `#rrggbb`, empty when none.
    pub color: String,
}

/// The saved Git state of a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "independent Git flags")]
pub struct GitSummary {
    /// `repository`, `worktree`, `submodule` or `bare`.
    pub kind: String,
    /// Empty when detached.
    pub branch: String,
    /// HEAD commit.
    pub commit: String,
    /// HEAD is detached.
    pub detached: bool,
    /// No commit yet.
    pub unborn: bool,
    /// Upstream branch.
    pub upstream: String,
    /// False when there is no upstream or it is gone.
    pub has_ahead_behind: bool,
    /// Commits to push.
    pub ahead: i64,
    /// Commits to pull.
    pub behind: i64,
    /// Staged changes.
    pub staged: i64,
    /// Unstaged changes.
    pub unstaged: i64,
    /// Untracked files.
    pub untracked: i64,
    /// Conflicts.
    pub conflicts: i64,
    /// When the status was last read (0: never).
    pub checked_at: i64,
    /// Code of the last failed read, empty on success.
    pub error_code: String,
    /// Last commit of HEAD, Unix milliseconds (0 when unknown).
    pub last_commit_at: i64,
    /// Its subject.
    pub last_commit_subject: String,
    /// Its author.
    pub last_commit_author: String,
}

/// The primary remote of a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Remote {
    /// `github`, `gitlab`, `bitbucket`, `azure`, `other` or `local`.
    pub provider: String,
    /// Host name.
    pub host: String,
    /// Owner (user or organisation).
    pub owner: String,
    /// Repository name.
    pub repo: String,
    /// Repositories of the computer with the same primary remote, this one
    /// included.
    pub clones: i64,
}

impl Remote {
    /// Whether the remote is a github.com repository.
    #[must_use]
    pub fn is_github(&self) -> bool {
        self.provider == "github"
            && self.host == "github.com"
            && !self.owner.is_empty()
            && !self.repo.is_empty()
    }
}

/// The monorepo layout of a project: the tool that declares it and the
/// folders of its internal modules.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Workspace {
    /// `pnpm`, `npm`, `go`, `cargo` or `gradle`; empty when none.
    pub kind: String,
    /// Folders relative to the project, with `/`.
    pub modules: Vec<String>,
}

/// A project of the catalogue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    /// Identifier.
    pub id: String,
    /// Folder name, the reference.
    pub name: String,
    /// Chosen by the user, empty when not set.
    pub display_name: String,
    /// Folder.
    pub path: String,
    /// Description.
    pub description: String,
    /// The language stored for the project.
    pub primary_language: String,
    /// The language to show: the stored one, the detected one, or else
    /// deduced from the technologies.
    pub language: String,
    /// Technologies, sorted.
    pub technologies: Vec<String>,
    /// Tags.
    pub tags: Vec<Tag>,
    /// How it entered the catalogue.
    pub source: Source,
    /// Lifecycle state.
    pub status: Status,
    /// Favorite.
    pub favorite: bool,
    /// A Git repository.
    pub is_git: bool,
    /// Volume of the folder.
    pub volume_id: String,
    /// Unix milliseconds.
    pub created_at: i64,
    /// 0: never.
    pub last_opened_at: i64,
    /// 0: unknown.
    pub last_modified_at: i64,
    /// Submodules listed under this repository.
    pub submodules: i64,
    /// Short notes (edited by the user).
    pub notes: String,
    /// Editor of this project, empty: the default one.
    pub editor: String,
    /// `#rrggbb`, empty: none.
    pub color: String,
    /// Icon name, empty: the language icon.
    pub icon: String,
    /// The repository of a submodule.
    pub parent_id: String,
    /// Monorepo layout.
    pub workspace: Workspace,
    /// Git state.
    pub git: Option<GitSummary>,
    /// Primary remote.
    pub remote: Option<Remote>,
}

impl Project {
    /// The name to show: the display name, or the folder name.
    #[must_use]
    pub fn title(&self) -> &str {
        if self.display_name.is_empty() {
            &self.name
        } else {
            &self.display_name
        }
    }
}

/// The largest page returned by a list.
pub const MAX_PAGE_SIZE: usize = 1000;

/// Longest search text, in characters.
const MAX_TEXT_FILTER: usize = 200;

/// Selects projects. Empty fields do not filter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "independent filters")]
pub struct Filter {
    /// One project.
    pub id: String,
    /// Name, display name, path, description or tag name.
    pub text: String,
    /// Any of them; empty means [`Status::DEFAULT`] unless `all_statuses`.
    pub statuses: Vec<Status>,
    /// Every status.
    pub all_statuses: bool,
    /// Tag identifiers: any of them.
    pub tags: Vec<String>,
    /// Primary language or language technology: any of them.
    pub languages: Vec<String>,
    /// Any of them.
    pub technologies: Vec<String>,
    /// Favorites only.
    pub favorites_only: bool,
    /// One volume.
    pub volume_id: String,
    /// With (true) or without (false) a GitHub remote.
    pub github: Option<bool>,
    /// Any of them.
    pub git_states: Vec<GitState>,
    /// Keeps the GitHub repositories and the folders added by the user.
    pub github_or_manual: bool,
    /// 0: [`MAX_PAGE_SIZE`].
    pub limit: usize,
    /// Projects skipped.
    pub offset: usize,
}

impl Filter {
    /// Validates the filter and applies the defaults.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`field`: `text` or `limit`).
    pub fn normalized(mut self) -> Result<Self, AppError> {
        self.text = self.text.trim().to_string();
        if self.text.chars().count() > MAX_TEXT_FILTER {
            return Err(invalid_field("text"));
        }
        match self.limit {
            0 => self.limit = MAX_PAGE_SIZE,
            n if n > MAX_PAGE_SIZE => return Err(invalid_field("limit")),
            _ => {}
        }
        if self.all_statuses {
            self.statuses.clear();
        } else if self.statuses.is_empty() {
            self.statuses = Status::DEFAULT.to_vec();
        }
        Ok(self)
    }
}

/// One page of a list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    /// The projects.
    pub items: Vec<Project>,
    /// Projects matching the filter, all pages included.
    pub total: usize,
    /// First project of the page.
    pub offset: usize,
    /// Page size.
    pub limit: usize,
}

impl Page {
    /// Whether more projects follow this page.
    #[must_use]
    pub fn has_more(&self) -> bool {
        self.offset + self.items.len() < self.total
    }
}

/// `INVALID_ARGUMENT` on `field`.
pub(crate) fn invalid_field(field: &str) -> AppError {
    AppError::new(ErrorCode::InvalidArgument).param("field", field)
}

/// The technologies that are languages, the most specific first
/// (TypeScript before Node, Kotlin before Gradle).
const LANGUAGE_PRIORITY: [&str; 18] = [
    "typescript",
    "go",
    "rust",
    "python",
    "kotlin",
    "java",
    "csharp",
    "fsharp",
    "vbnet",
    "php",
    "ruby",
    "dart",
    "swift",
    "elixir",
    "deno",
    "node",
    "dotnet",
    "cmake",
];

/// `primary` (chosen by the user) when it is set, else `detected` (from a
/// sample of the files), else the language among `technologies` that best
/// describes the project.
#[must_use]
pub fn main_language(primary: &str, detected: &str, technologies: &[String]) -> String {
    if !primary.is_empty() {
        return primary.to_string();
    }
    if !detected.is_empty() {
        return detected.to_string();
    }
    LANGUAGE_PRIORITY
        .iter()
        .find(|l| technologies.iter().any(|t| t == *l))
        .map_or_else(String::new, |l| (*l).to_string())
}

/// Whether `s` is a `#rrggbb` colour.
pub(crate) fn is_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}
