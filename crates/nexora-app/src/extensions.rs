//! The extensions of the application: the modules that can be turned off,
//! and what the interface offers once they are.

use std::collections::BTreeSet;
use std::sync::Arc;

use gpui::{App, Global};
use nexora_core::events::EventName;
use nexora_core::{AppError, Bus, SystemClock};
use nexora_db::Db;
use nexora_plugins::{Extension, JournalEntry, Manifest, Origin, Permission, Point, Registry};

use crate::nav::{Page, ProjectTab, Route, SettingsSection};
use crate::search::Source;

/// An extension was turned on or off, or failed.
pub const EXTENSIONS_CHANGED: EventName = EventName::new("extensions.changed");

/// Identifiers of the modules with background work.
pub mod ids {
    /// GitHub.
    pub const GITHUB: &str = "com.nexora.github";
    /// Tasks.
    pub const TASKS: &str = "com.nexora.tasks";
    /// Environments.
    pub const ENVIRONMENTS: &str = "com.nexora.environments";
    /// Statistics.
    pub const STATISTICS: &str = "com.nexora.statistics";
}

/// The extensions.
#[derive(Clone, Debug)]
pub struct Extensions {
    registry: Arc<Registry>,
    bus: Bus,
}

impl Extensions {
    /// The modules of the application, in the state the user left them.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn new(db: Arc<Db>, bus: Bus) -> Result<Self, AppError> {
        let manifests = nexora_plugins::internal().map(|m| (Origin::Internal, m));
        Ok(Self {
            registry: Arc::new(Registry::new(db, Arc::new(SystemClock), &manifests)?),
            bus,
        })
    }

    /// Puts back an extension the user added, in the state they left it.
    pub(crate) fn restore(&self, manifest: Manifest) -> Result<(), AppError> {
        self.registry.restore(manifest)
    }

    /// Adds an extension whose permissions the user has just accepted, or
    /// puts a new version in its place, and turns it on.
    pub(crate) fn install(&self, manifest: Manifest) -> Result<(), AppError> {
        let (id, accepted) = (manifest.id.clone(), manifest.permissions.clone());
        self.registry.add(manifest)?;
        self.accept(&id, &accepted)
    }

    /// Turns on an extension the user added, with what they have just
    /// accepted.
    ///
    /// # Errors
    ///
    /// Those of [`Registry::enable`].
    pub fn accept(&self, id: &str, accepted: &BTreeSet<Permission>) -> Result<(), AppError> {
        self.registry.enable(id, accepted)?;
        self.bus.publish(EXTENSIONS_CHANGED, ());
        Ok(())
    }

    /// Takes a permission back from an extension the user added.
    ///
    /// # Errors
    ///
    /// Those of [`Registry::revoke`].
    pub fn revoke(&self, id: &str, permission: &Permission) -> Result<(), AppError> {
        self.registry.revoke(id, permission)?;
        self.bus.publish(EXTENSIONS_CHANGED, ());
        Ok(())
    }

    pub(crate) fn uninstall(&self, id: &str) -> Result<(), AppError> {
        self.registry.remove(id)?;
        self.bus.publish(EXTENSIONS_CHANGED, ());
        Ok(())
    }

    /// Whether an extension may do something now; a refusal is written in
    /// its journal.
    pub(crate) fn check(&self, id: &str, permission: &Permission) -> Result<(), AppError> {
        self.registry.check(id, permission)
    }

    /// Turns off an extension that went wrong.
    pub(crate) fn fail(&self, id: &str, code: nexora_core::ErrorCode) -> Result<(), AppError> {
        self.registry.fail(id, code)?;
        self.bus.publish(EXTENSIONS_CHANGED, ());
        Ok(())
    }

    /// Every extension.
    #[must_use]
    pub fn list(&self) -> Vec<Extension> {
        self.registry.list()
    }

    /// Turns a module on or off.
    ///
    /// # Errors
    ///
    /// Those of [`Registry::enable`] and [`Registry::disable`].
    pub fn set(&self, id: &str, on: bool) -> Result<(), AppError> {
        if on {
            self.registry.enable(id, &BTreeSet::new())?;
        } else {
            self.registry.disable(id)?;
        }
        self.bus.publish(EXTENSIONS_CHANGED, ());
        Ok(())
    }

    /// What happened to an extension lately, last first.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn journal(&self, id: &str) -> Result<Vec<JournalEntry>, AppError> {
        self.registry.journal(id)
    }

    /// Whether an extension is on.
    #[must_use]
    pub fn enabled(&self, id: &str) -> bool {
        self.registry.enabled(id)
    }

    /// Runs the background work of an extension, if it is on; a panic turns
    /// it off.
    ///
    /// # Errors
    ///
    /// Those of `work`.
    pub fn run(&self, id: &str, work: impl FnOnce() -> Result<(), AppError>) -> Result<(), AppError> {
        let before = self.enabled(id);
        let result = self.registry.run(id, work);
        if before && !self.enabled(id) {
            self.bus.publish(EXTENSIONS_CHANGED, ());
        }
        result
    }

    /// Whether the interface offers what is called `id` at `point`.
    #[must_use]
    pub fn offers(&self, point: Point, id: &str) -> bool {
        self.registry.offers(point, id)
    }

    /// Whether results of `source` are searched.
    #[must_use]
    pub fn searches(&self, source: Source) -> bool {
        provider(source).is_none_or(|id| self.offers(Point::SearchProvider, id))
    }

    /// The extension that is off and that `route` needs, if any.
    #[must_use]
    pub fn missing(&self, route: Route) -> Option<Extension> {
        self.registry
            .owner(Point::View, &view_of(route)?)
            .filter(|e| e.state != nexora_plugins::State::Enabled)
    }
}

/// The search provider of a source; `None`: a part of the application.
const fn provider(source: Source) -> Option<&'static str> {
    match source {
        Source::Snippet => Some("snippets"),
        Source::Task => Some("tasks"),
        Source::Note => Some("notes"),
        Source::GitHub => Some("github"),
        Source::Tool => Some("tools"),
        _ => None,
    }
}

/// The view of a route, as the manifests name it.
fn view_of(route: Route) -> Option<String> {
    match route {
        Route::Page(page) => Some(page.id().to_string()),
        Route::Project(_, tab) => Some(format!("project.{}", tab.id())),
        Route::Settings(_) | Route::Repositories => None,
    }
}

/// The extensions, for what is drawn.
struct Shared(Extensions);

impl Global for Shared {}

/// Gives the extensions to the views.
pub fn share(extensions: &Extensions, cx: &mut App) {
    cx.set_global(Shared(extensions.clone()));
}

/// Whether the interface offers what is called `id` at `point`.
#[must_use]
pub fn offers(point: Point, id: &str, cx: &App) -> bool {
    cx.try_global::<Shared>().is_none_or(|s| s.0.offers(point, id))
}

/// Whether a page is in the sidebar and in the lists.
#[must_use]
pub fn has_page(page: Page, cx: &App) -> bool {
    offers(Point::View, page.id(), cx)
}

/// Whether a project has a tab.
#[must_use]
pub fn has_tab(tab: ProjectTab, cx: &App) -> bool {
    offers(Point::View, &format!("project.{}", tab.id()), cx)
}

/// Whether the settings have a section.
#[must_use]
pub fn has_section(section: SettingsSection, cx: &App) -> bool {
    offers(Point::Settings, section.id(), cx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::dashboard::layout::Kind;

    /// What the manifests of the modules add exists, by its real name.
    #[test]
    fn the_manifests_name_what_exists() {
        let commands: Vec<String> = crate::commands::all().into_iter().map(|c| c.id).collect();
        let sources = [
            Source::Snippet,
            Source::Task,
            Source::Note,
            Source::GitHub,
            Source::Tool,
        ];
        for text in nexora_plugins::internal() {
            let m = Manifest::parse(text).unwrap();
            assert!(m.compatible(), "{}", m.id);
            for point in Point::ALL {
                for name in m.contributes.at(point) {
                    let exists = match point {
                        Point::Command => commands.contains(name),
                        Point::Widget => Kind::from_id(name).is_some(),
                        Point::View => name.strip_prefix("project.").map_or_else(
                            || Page::from_id(name).is_some(),
                            |tab| ProjectTab::from_id(tab).is_some(),
                        ),
                        Point::SearchProvider => sources.iter().any(|s| provider(*s) == Some(name)),
                        Point::StatusBarItem => ["github", "resources"].contains(&name.as_str()),
                        Point::Settings => SettingsSection::ALL.iter().any(|s| s.id() == name),
                    };
                    assert!(exists, "{}: {point:?} {name}", m.id);
                }
            }
            for locked in ["projects", "terminals", "settings", "extensions", "search"] {
                assert!(!m.contributes.views.contains(locked), "never turned off");
            }
        }
        for id in [ids::GITHUB, ids::TASKS, ids::ENVIRONMENTS, ids::STATISTICS] {
            assert!(
                nexora_plugins::internal()
                    .iter()
                    .any(|m| m.contains(&format!("\"{id}\"")))
            );
        }
    }
}
