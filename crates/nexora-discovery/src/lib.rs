//! Read-only discovery of the Git repositories of the whole computer: scan
//! plan, exclusions, parallel walker, detection of repositories and
//! projects, and their merge into the project catalogue.

mod delete;
mod detect;
pub mod events;
pub mod exclusions;
mod language;
mod leaves;
mod manual;
mod moves;
pub mod plan;
mod reconcile;
mod relocate;
mod remotes;
mod scan;
mod service;
pub mod types;
mod walker;
mod watch;
mod wsl;

pub use exclusions::{Environment, Matcher, Rule, RuleKind, RuleSource};
pub use language::LANGUAGE_REFRESH;
pub use manual::IgnoredPath;
pub use moves::FoundMove;
pub use plan::{Plan, PlanInput, Root, VolumeState, build_plan};
pub use relocate::Moved;
pub use scan::Gate;
pub use service::{Config, ENV_ROOTS, Exclusion, Service};
pub use types::{Candidate, GitInfo, Kind, Mode, Options, RemoteInfo, Totals};
pub use watch::{DEFAULT_WATCH_LIMIT, WATCH_DEBOUNCE, WatchTarget, Watcher};
pub use wsl::distribution as wsl_distribution;

#[cfg(test)]
mod tests;
