//! One function per query of the Go version (`internal/db/queries/*.sql`),
//! with the SQL text sqlc produced. Ported once from the sqlc output, then
//! maintained here.

pub mod app_meta;
pub mod discovery;
pub mod git;
pub mod github;
pub mod models;
pub mod projects;
pub mod settings;
pub mod terminal;

/// Every query, by name, for the test that prepares them.
#[cfg(test)]
pub(crate) fn all() -> Vec<(&'static str, &'static str)> {
    [
        app_meta::ALL,
        discovery::ALL,
        git::ALL,
        github::ALL,
        projects::ALL,
        settings::ALL,
        terminal::ALL,
    ]
    .concat()
}
