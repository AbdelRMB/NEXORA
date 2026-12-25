//! The project catalogue: projects, tags, activity, and what a folder
//! reveals about itself (markers, monorepo layout, main language).

pub mod dependencies;
pub mod editors;
mod glob;
pub mod language;
pub mod markers;
pub mod model;
pub mod packages;
pub mod repository;
pub mod workspace;

pub use model::{Filter, GitState, GitSummary, Page, Project, Remote, Source, Status, Tag, Workspace};
pub use repository::{Activity, ActivityKind, Metadata, NewProject, Repository, TagInfo};

#[cfg(test)]
mod tests;
