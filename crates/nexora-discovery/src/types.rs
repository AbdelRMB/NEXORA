//! What a scan covers and what it finds.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use nexora_git::config::Head;
use nexora_git::remote_url::Remote;
use nexora_projects::Workspace;
use nexora_projects::markers::Detection;

/// What a scan covers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Every included volume (fixed drives by default).
    #[default]
    FullComputer,
    /// Only the folders chosen by the user.
    SelectedRoots,
    /// Only [`Options::targets`] (a drive, a folder), on demand.
    Targeted,
}

impl Mode {
    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Mode::FullComputer => "full_computer",
            Mode::SelectedRoots => "selected_roots",
            Mode::Targeted => "targeted",
        }
    }

    /// Reads a stored mode.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "full_computer" => Some(Mode::FullComputer),
            "selected_roots" => Some(Mode::SelectedRoots),
            "targeted" => Some(Mode::Targeted),
            _ => None,
        }
    }
}

/// The protective depth limit of the walker.
pub const MAX_DEPTH_LIMIT: usize = 64;

/// The user settings that shape a scan.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "independent settings")]
pub struct Options {
    /// What the scan covers.
    pub mode: Mode,
    /// Projects without Git, found by their marker files.
    pub detect_non_git: bool,
    /// Keep only the repositories whose primary remote is on github.com.
    pub github_only: bool,
    /// Look for repositories inside repositories.
    pub nested_repositories: bool,
    /// Follow links and junctions (with loop detection).
    pub follow_symlinks: bool,
    /// Recognise bare repositories.
    pub include_bare: bool,
    /// Workers per volume, 0: automatic.
    pub concurrency: usize,
    /// 0: [`MAX_DEPTH_LIMIT`].
    pub max_depth: usize,
    /// List submodules as independent projects instead of under their
    /// repository.
    pub submodules_as_projects: bool,
    /// Leave out the folders without subfolder nor result that did not
    /// change since the last scan.
    pub reuse_leaves: bool,
    /// The folders of a [`Mode::Targeted`] scan.
    pub targets: Vec<String>,
}

impl Options {
    /// The effective depth limit.
    #[must_use]
    pub fn max_depth(&self) -> usize {
        if self.max_depth == 0 || self.max_depth > MAX_DEPTH_LIMIT {
            MAX_DEPTH_LIMIT
        } else {
            self.max_depth
        }
    }
}

/// What a candidate is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Folder with a `.git` directory.
    Repository,
    /// Linked worktree (`.git` file, shared common directory).
    Worktree,
    /// `.git` file pointing into a parent repository.
    Submodule,
    /// Bare repository.
    Bare,
    /// No Git, recognised by its marker files.
    Project,
}

impl Kind {
    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Kind::Repository => "repository",
            Kind::Worktree => "worktree",
            Kind::Submodule => "submodule",
            Kind::Bare => "bare",
            Kind::Project => "project",
        }
    }
}

/// A remote, its URLs stripped of credentials.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteInfo {
    /// Name.
    pub name: String,
    /// Fetch URL.
    pub fetch_url: String,
    /// Push URL, empty when pushes go to the fetch URL.
    pub push_url: String,
    /// The parsed fetch URL.
    pub parsed: Remote,
    /// `origin`, or the first remote.
    pub primary: bool,
}

/// What discovery reads from a repository without running git.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitInfo {
    /// Folder holding `HEAD`.
    pub git_dir: String,
    /// Shared folder of a worktree, empty otherwise.
    pub common_dir: String,
    /// `HEAD`.
    pub head: Head,
    /// Remotes.
    pub remotes: Vec<RemoteInfo>,
    /// The configuration includes other files: the remotes read here may
    /// be incomplete until git itself is asked.
    pub includes: bool,
    /// Hash of the first line of the reflog, empty without one: it follows
    /// the folder when it moves, and another clone has another one.
    pub origin_hash: String,
}

impl GitInfo {
    /// The primary remote, if any.
    #[must_use]
    pub fn primary_remote(&self) -> Option<&RemoteInfo> {
        self.remotes.iter().find(|r| r.primary)
    }

    /// Whether the primary remote is a github.com repository.
    #[must_use]
    pub fn is_github(&self) -> bool {
        self.primary_remote().is_some_and(|r| r.parsed.is_github())
    }
}

/// A repository or project found by the walker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// Folder.
    pub path: String,
    /// Folder name.
    pub name: String,
    /// What it is.
    pub kind: Kind,
    /// `None` for a project without Git.
    pub git: Option<GitInfo>,
    /// Technologies.
    pub technologies: Vec<Detection>,
    /// Latest change seen in the Git metadata, if known.
    pub last_activity: Option<SystemTime>,
    /// Volume of the folder.
    pub volume_id: String,
    /// The repository of a submodule; empty for a project.
    pub parent: String,
    /// Monorepo layout.
    pub workspace: Workspace,
}

/// The counters of a scan or of one of its roots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    /// Folders listed.
    pub visited: i64,
    /// Folders skipped (exclusions, depth, links).
    pub pruned: i64,
    /// Folders that could not be read: access denied.
    pub denied: i64,
    /// Other read errors (path too long, invalid name, vanished).
    pub errors: i64,
    /// Git repositories.
    pub repos: i64,
    /// Of which hosted on github.com.
    pub github: i64,
    /// Projects without Git.
    pub projects: i64,
}

impl Totals {
    /// Adds `other`.
    pub fn add(&mut self, other: Totals) {
        self.visited += other.visited;
        self.pruned += other.pruned;
        self.denied += other.denied;
        self.errors += other.errors;
        self.repos += other.repos;
        self.github += other.github;
        self.projects += other.projects;
    }
}

/// Paths kept for diagnosis.
const MAX_ERROR_SAMPLES: usize = 50;

/// The live counters of one root, shared by its workers.
#[derive(Debug, Default)]
pub(crate) struct Counters {
    pub visited: AtomicI64,
    pub pruned: AtomicI64,
    pub denied: AtomicI64,
    pub errors: AtomicI64,
    pub repos: AtomicI64,
    pub github: AtomicI64,
    pub projects: AtomicI64,
    pub current: Mutex<String>,
    samples: Mutex<Vec<String>>,
}

impl Counters {
    pub fn bump(counter: &AtomicI64) {
        counter.fetch_add(1, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> Totals {
        let load = |c: &AtomicI64| c.load(Ordering::Relaxed);
        Totals {
            visited: load(&self.visited),
            pruned: load(&self.pruned),
            denied: load(&self.denied),
            errors: load(&self.errors),
            repos: load(&self.repos),
            github: load(&self.github),
            projects: load(&self.projects),
        }
    }

    pub fn set_current(&self, path: &str) {
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        current.clear();
        current.push_str(path);
    }

    pub fn current(&self) -> String {
        self.current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn sample(&self, path: &str) {
        let mut samples = self.samples.lock().unwrap_or_else(PoisonError::into_inner);
        if samples.len() < MAX_ERROR_SAMPLES {
            samples.push(path.to_string());
        }
    }

    pub fn error_samples(&self) -> Vec<String> {
        self.samples
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
