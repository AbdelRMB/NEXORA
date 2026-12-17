//! Events published on the bus during a scan.

use nexora_core::{ErrorCode, EventName};

use crate::types::{Mode, Totals};

/// A scan started. Payload: [`Started`].
pub const STARTED: EventName = EventName::new("discovery.started");
/// Live progress. Payload: [`Progress`].
pub const PROGRESS: EventName = EventName::new("discovery.progress");
/// One root walked. Payload: [`RootCompleted`].
pub const ROOT_COMPLETED: EventName = EventName::new("discovery.rootCompleted");
/// New projects in the catalogue. Payload: [`ProjectsDiscovered`].
pub const PROJECTS_DISCOVERED: EventName = EventName::new("discovery.projectsDiscovered");
/// Projects whose folder is gone. Payload: [`ProjectsMissing`].
pub const PROJECTS_MISSING: EventName = EventName::new("discovery.projectsMissing");
/// A scan ended. Payload: [`Completed`].
pub const COMPLETED: EventName = EventName::new("discovery.completed");
/// A scan failed. Payload: [`Failed`].
pub const FAILED: EventName = EventName::new("discovery.failed");
/// The saved remotes of a repository changed. Payload: [`RemotesChanged`].
pub const REMOTES_CHANGED: EventName = EventName::new("git.remotesChanged");

/// Payload of [`STARTED`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Started {
    /// Run.
    pub run_id: String,
    /// What it covers.
    pub mode: Mode,
    /// Folders walked.
    pub roots: Vec<String>,
}

/// The progress state of a root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootState {
    /// Not started.
    Pending,
    /// Being walked.
    Running,
    /// Walked.
    Done,
    /// Stopped by the user.
    Cancelled,
    /// The drive disappeared during the walk: its projects are not marked
    /// missing.
    Unavailable,
}

/// The progress of one root.
#[derive(Clone, Debug, PartialEq)]
pub struct RootProgress {
    /// Folder.
    pub path: String,
    /// State.
    pub state: RootState,
    /// Counters.
    pub totals: Totals,
    /// Folder being listed.
    pub current: String,
    /// Folders listed per second.
    pub per_second: f64,
}

/// Payload of [`PROGRESS`] and the live status of a scan.
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    /// Run.
    pub run_id: String,
    /// What it covers.
    pub mode: Mode,
    /// Unix milliseconds.
    pub started_at: i64,
    /// Since the start.
    pub elapsed_ms: i64,
    /// Each root.
    pub roots: Vec<RootProgress>,
    /// Sum of the roots.
    pub totals: Totals,
}

/// Payload of [`ROOT_COMPLETED`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootCompleted {
    /// Run.
    pub run_id: String,
    /// Folder.
    pub path: String,
    /// Counters.
    pub totals: Totals,
    /// Stopped before the end.
    pub cancelled: bool,
}

/// A project added to the catalogue by a scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredRef {
    /// Project.
    pub id: String,
    /// Name.
    pub name: String,
    /// Folder.
    pub path: String,
    /// Hosted on github.com.
    pub github: bool,
}

/// Payload of [`PROJECTS_DISCOVERED`], for each batch of new projects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectsDiscovered {
    /// Run.
    pub run_id: String,
    /// New projects.
    pub projects: Vec<DiscoveredRef>,
}

/// Payload of [`PROJECTS_MISSING`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectsMissing {
    /// Projects.
    pub ids: Vec<String>,
}

/// Payload of [`COMPLETED`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completed {
    /// Run.
    pub run_id: String,
    /// Counters.
    pub totals: Totals,
    /// Projects added to the catalogue.
    pub new: i64,
    /// Projects marked missing.
    pub missing: i64,
    /// Duration.
    pub duration_ms: i64,
    /// Stopped before the end.
    pub cancelled: bool,
}

/// Payload of [`FAILED`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failed {
    /// Run.
    pub run_id: String,
    /// Why.
    pub code: ErrorCode,
}

/// Payload of [`REMOTES_CHANGED`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemotesChanged {
    /// Project.
    pub project_id: String,
}
