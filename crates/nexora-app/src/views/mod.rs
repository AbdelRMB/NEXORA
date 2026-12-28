//! The views of the main area, one per route.

mod blame;
pub mod dashboard;
mod databases;
mod docker;
pub mod editor_page;
pub mod environments;
pub mod explain;
pub mod extension_page;
pub mod extensions;
pub mod files;
mod forges;
pub mod git;
pub mod github;
pub(crate) mod instant;
mod kubernetes;
pub mod module;
pub mod notes;
pub mod notifications;
pub mod projects;
mod prompt;
pub mod requests;
pub mod search;
pub mod servers;
pub mod settings;
pub mod settings_gemini;
pub mod settings_generic;
pub mod settings_notifications;
pub mod settings_projects;
pub mod settings_shortcuts;
pub mod settings_storage;
pub mod settings_sync;
pub mod settings_tags;
pub mod settings_terminal;
pub mod settings_transfer;
pub mod settings_updates;
pub mod settings_workspaces;
mod share;
pub mod snippets;
pub mod stats;
pub mod tasks;
pub mod terminal;
pub mod update_status;
pub mod workspace_rules;

use std::sync::Arc;

use gpui::{AnyView, AppContext, WeakEntity, Window};

use crate::nav::{Page, Route};
use crate::shell::Shell;
use crate::startup::Services;

/// The "Show all" button of a list the active workspace filters.
pub(crate) fn workspace_toggle(id: &'static str, show_all: bool) -> nexora_widgets::Button {
    use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};
    Button::new(
        id,
        if show_all {
            nexora_i18n::msg!("projects-workspaces-onlyWorkspace")
        } else {
            nexora_i18n::msg!("projects-workspaces-showAll")
        },
    )
    .size(ButtonSize::Sm)
    .variant(ButtonVariant::Ghost)
    .icon(IconName::Layers)
}

/// The view of `route`; `shell` runs the commands the view offers.
pub fn build(
    route: Route,
    shell: WeakEntity<Shell>,
    services: &Arc<Services>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> AnyView {
    if !matches!(route, Route::Project(..))
        && let Some(extension) = services.extensions.missing(route)
    {
        let extensions = services.extensions.clone();
        return cx
            .new(|_| module::ModuleView::new(route, extension, extensions))
            .into();
    }
    match route {
        Route::Page(Page::Dashboard) => {
            let services = services.clone();
            cx.new(|cx| dashboard::Dashboard::new(shell, services, window, cx))
                .into()
        }
        Route::Settings(section) => {
            let services = services.clone();
            cx.new(|cx| settings::SettingsView::new(section, shell, services, window, cx))
                .into()
        }
        Route::Project(id, tab) => {
            let services = services.clone();
            cx.new(|cx| projects::project::ProjectView::new(id, tab, shell, services, window, cx))
                .into()
        }
        Route::Page(Page::Projects) => {
            let services = services.clone();
            cx.new(|cx| projects::ProjectsView::new(shell, services, window, cx))
                .into()
        }
        Route::Page(Page::Editor) => {
            let services = services.clone();
            cx.new(|cx| editor_page::EditorPage::new(services, window, cx))
                .into()
        }
        Route::Page(Page::GitHub) => {
            let services = services.clone();
            cx.new(|cx| github::page::GitHubPage::new(shell, services, window, cx))
                .into()
        }
        Route::Repositories => {
            let services = services.clone();
            cx.new(|cx| git::repositories::RepositoriesView::new(shell, services, window, cx))
                .into()
        }
        Route::Page(Page::Terminals) => {
            let services = services.clone();
            cx.new(|cx| terminal::page::TerminalsPage::new(services, window, cx))
                .into()
        }
        Route::Page(Page::Tasks) => cx
            .new(|cx| tasks::TasksView::new(None, services, window, cx))
            .into(),
        Route::Page(Page::Notes) => cx
            .new(|cx| notes::NotesView::new(None, services, window, cx))
            .into(),
        Route::Page(Page::Environments) => cx
            .new(|cx| environments::EnvironmentsPage::new(services, window, cx))
            .into(),
        Route::Page(Page::Snippets) => cx
            .new(|cx| snippets::SnippetsView::new(services, window, cx))
            .into(),
        Route::Page(Page::Databases) => {
            let service = services.databases.clone();
            cx.new(|cx| databases::DatabasesView::new(service, window, cx))
                .into()
        }
        Route::Page(Page::Kubernetes) => cx
            .new(|cx| kubernetes::KubernetesView::new(services, window, cx))
            .into(),
        Route::Page(Page::Forges) => cx.new(|cx| forges::ForgesView::new(services, cx)).into(),
        Route::Page(Page::Docker) => cx.new(|cx| docker::DockerView::new(services, shell, cx)).into(),
        Route::Page(Page::Statistics) => cx.new(|cx| stats::StatsView::new(services, shell, cx)).into(),
        Route::Page(Page::Search) => cx
            .new(|cx| search::SearchView::new(services.clone(), window, cx))
            .into(),
        // The settings have their own route: this one is never made.
        Route::Page(Page::Extensions | Page::Settings) => {
            let services = services.clone();
            cx.new(|cx| extensions::ExtensionsView::new(services, shell, window, cx))
                .into()
        }
    }
}
