//! One function per query, by domain. The SQL text is next to it.

pub mod app_meta;
pub mod connections;
pub mod discovery;
pub mod environments;
pub mod files;
pub mod forges;
pub mod git;
pub mod github;
pub mod models;
pub mod moves;
pub mod notes;
pub mod notifications;
pub mod plugin_packages;
pub mod plugins;
pub mod projects;
pub mod requests;
pub mod settings;
pub mod snippets;
pub mod stats;
pub mod sync;
pub mod task_links;
pub mod tasks;
pub mod terminal;

/// Every query, by name, for the test that prepares them.
#[cfg(test)]
pub(crate) fn all() -> Vec<(&'static str, &'static str)> {
    [
        app_meta::ALL,
        connections::ALL,
        discovery::ALL,
        environments::ALL,
        git::ALL,
        github::ALL,
        notes::ALL,
        notifications::ALL,
        projects::ALL,
        settings::ALL,
        files::ALL,
        forges::ALL,
        snippets::ALL,
        stats::ALL,
        sync::ALL,
        plugin_packages::ALL,
        plugins::ALL,
        requests::ALL,
        tasks::ALL,
        task_links::ALL,
        terminal::ALL,
        &moves::all(),
    ]
    .concat()
}
