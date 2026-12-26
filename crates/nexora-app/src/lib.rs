//! NEXORA desktop application: services, views and entry point.

pub mod assistant;
pub mod catalogue;
mod chrome;
pub mod code_help;
pub mod commands;
pub mod databases;
pub mod deep;
pub mod dependency_check;
pub mod dialogs;
pub mod discovery;
pub mod discovery_status;
pub mod environments;
pub mod extensions;
pub mod files;
pub mod folders;
pub mod forges;
pub mod git;
pub mod github;
mod gitignore_presets;
pub mod jobs;
mod keymap;
pub mod layout;
pub mod links;
pub mod logging;
pub mod nav;
pub mod notes;
pub mod notifications;
pub mod palette;
mod placement;
pub mod plugins;
mod project_mode;
pub mod projects;
pub mod requests;
pub mod resource_status;
pub mod search;
pub mod shell;
mod shell_workspaces;
pub mod snippets;
pub mod startup;
pub mod stats;
pub mod storage;
pub mod sync;
pub mod tasks;
pub mod terminals;
pub mod updates;
pub mod views;
mod windows;
pub mod workspace_exchange;
pub mod workspaces;

#[cfg(test)]
mod security_tests;
#[cfg(test)]
mod tests;
