//! Read-only discovery of the Git repositories of the whole computer: scan
//! plan, exclusions, parallel walker, detection of repositories and
//! projects, and their merge into the project catalogue.

mod detect;
pub mod events;
pub mod exclusions;
pub mod plan;
mod reconcile;
mod scan;
mod service;
pub mod types;
mod walker;

pub use exclusions::{Environment, Matcher, Rule, RuleKind, RuleSource};
pub use plan::{Plan, PlanInput, Root, VolumeState, build_plan};
pub use scan::Gate;
pub use service::{Config, ENV_ROOTS, Exclusion, Service};
pub use types::{Candidate, GitInfo, Kind, Mode, Options, RemoteInfo, Totals};

#[cfg(test)]
mod tests;
