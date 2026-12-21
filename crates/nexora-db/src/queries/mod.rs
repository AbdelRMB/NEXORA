//! One function per query, by domain. The SQL text and the names come from
//! the Go version (sqlc), so its databases are read as they are.

pub mod app_meta;
pub mod discovery;
pub mod git;
pub mod github;
pub mod models;
pub mod notifications;
pub mod projects;
pub mod settings;
pub mod tasks;
pub mod terminal;

/// Every query, by name, for the test that prepares them.
#[cfg(test)]
pub(crate) fn all() -> Vec<(&'static str, &'static str)> {
    [
        app_meta::ALL,
        discovery::ALL,
        git::ALL,
        github::ALL,
        notifications::ALL,
        projects::ALL,
        settings::ALL,
        tasks::ALL,
        terminal::ALL,
    ]
    .concat()
}
