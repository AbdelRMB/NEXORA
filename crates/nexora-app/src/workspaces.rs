//! The workspaces for the views: the active one, its projects, and every
//! change told on the bus ([`WORKSPACES_CHANGED`], [`WORKSPACE_SWITCHED`]).

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use nexora_core::{AppError, Bus, EventName, SystemClock};
use nexora_db::queries::app_meta::{SetMetaParams, get_meta, set_meta};
use nexora_db::{Db, DbResultExt};
use nexora_projects::Project;
use nexora_workspaces::{ALL, Rules, Workspace, Workspaces};

use crate::projects::Projects;
use crate::views::dashboard::layout as dashboard;

/// A workspace was added, renamed, filled or removed.
pub const WORKSPACES_CHANGED: EventName = EventName::new("workspaces.changed");
/// Another workspace is active: the filtered lists read again.
pub const WORKSPACE_SWITCHED: EventName = EventName::new("workspaces.switched");

const ACTIVE_KEY: &str = "workspace.active";
/// The layout of "All projects", which has no row.
const ALL_LAYOUT_KEY: &str = "workspace.all.layout";

/// The workspaces.
#[derive(Clone)]
pub struct WorkspaceService {
    repo: Workspaces,
    db: Arc<Db>,
    projects: Projects,
    bus: Bus,
    /// The data folder, where the dashboards are.
    data: PathBuf,
}

impl std::fmt::Debug for WorkspaceService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WorkspaceService").finish_non_exhaustive()
    }
}

impl WorkspaceService {
    /// The workspaces of `db`, their dashboards in the folder `data`.
    #[must_use]
    pub fn new(db: Arc<Db>, projects: Projects, bus: Bus, data: PathBuf) -> Self {
        Self {
            repo: Workspaces::new(db.clone(), Arc::new(SystemClock)),
            db,
            projects,
            bus,
            data,
        }
    }

    fn changed<T>(&self, result: Result<T, AppError>) -> Result<T, AppError> {
        if result.is_ok() {
            self.bus.publish(WORKSPACES_CHANGED, ());
        }
        result
    }

    pub(crate) fn projects(&self) -> &Projects {
        &self.projects
    }

    /// The file of the dashboard of a workspace.
    #[must_use]
    pub fn dashboard_file(&self, id: &str) -> PathBuf {
        dashboard::file_for(&self.data, id)
    }

    /// The workspace `id`.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn get(&self, id: &str) -> Result<Workspace, AppError> {
        self.repo.get(id)
    }

    /// Puts the workspaces in the order of `ids`.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn reorder(&self, ids: &[String]) -> Result<(), AppError> {
        self.changed(self.repo.reorder(ids))
    }

    fn meta(&self, key: &str) -> String {
        self.db.read(|c| get_meta(c, key).db()).unwrap_or_default()
    }

    fn set_meta(&self, key: &str, value: &str) -> Result<(), AppError> {
        self.db.write(|tx| {
            set_meta(
                tx,
                &SetMetaParams {
                    key: key.to_string(),
                    value: value.to_string(),
                },
            )
            .db()
        })
    }

    /// Every workspace, "All projects" first.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn list(&self) -> Result<Vec<Workspace>, AppError> {
        self.repo.list()
    }

    /// The id of the active workspace; "All projects" when none or gone.
    #[must_use]
    pub fn active_id(&self) -> String {
        let id = self.meta(ACTIVE_KEY);
        if id.is_empty() || (id != ALL && self.repo.get(&id).is_err()) {
            ALL.to_string()
        } else {
            id
        }
    }

    /// The active workspace.
    #[must_use]
    pub fn active(&self) -> Workspace {
        self.repo
            .get(&self.active_id())
            .unwrap_or_else(|_| Workspace::all())
    }

    /// The projects of the active workspace; `None` when it holds them all.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn visible(&self) -> Result<Option<HashSet<String>>, AppError> {
        let active = self.active();
        if active.is_all() {
            return Ok(None);
        }
        Ok(Some(active.members(&self.projects.catalogue()?)))
    }

    /// The ids of the projects of `projects` in the active workspace;
    /// `None` when it holds them all.
    #[must_use]
    pub fn members(&self, projects: &[Project]) -> Option<HashSet<String>> {
        let active = self.active();
        (!active.is_all()).then(|| active.members(projects))
    }

    /// The layout kept for a workspace (JSON); empty when never kept.
    #[must_use]
    pub fn layout_of(&self, id: &str) -> String {
        if id == ALL {
            self.meta(ALL_LAYOUT_KEY)
        } else {
            self.repo.get(id).map_or_else(|_| String::new(), |w| w.layout)
        }
    }

    /// Keeps the layout of a workspace.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn keep_layout(&self, id: &str, layout: &str) -> Result<(), AppError> {
        if id == ALL {
            self.set_meta(ALL_LAYOUT_KEY, layout)
        } else {
            self.repo.set_layout(id, layout)
        }
    }

    /// Keeps the terminals closed when leaving a workspace (JSON).
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn keep_terminals(&self, id: &str, json: &str) -> Result<(), AppError> {
        self.set_meta(&format!("workspace.{id}.terminals"), json)
    }

    /// The terminals closed when leaving a workspace, forgotten once read.
    #[must_use]
    pub fn take_terminals(&self, id: &str) -> String {
        let key = format!("workspace.{id}.terminals");
        let json = self.meta(&key);
        if !json.is_empty() {
            let _ = self.set_meta(&key, "");
        }
        json
    }

    /// Makes `id` the active workspace.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn activate(&self, id: &str) -> Result<(), AppError> {
        self.repo.get(id)?;
        self.set_meta(ACTIVE_KEY, id)?;
        self.bus.publish(WORKSPACE_SWITCHED, ());
        Ok(())
    }

    /// Creates a workspace.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn create(&self, name: &str) -> Result<String, AppError> {
        self.changed(self.repo.create(name))
    }

    /// Creates the workspace `id`, made by another computer.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `CONFLICT`, database errors.
    pub fn create_as(&self, id: &str, name: &str) -> Result<String, AppError> {
        self.changed(self.repo.create_as(id, name))
    }

    /// Renames a workspace.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn update(&self, id: &str, name: &str, icon: &str, color: &str) -> Result<(), AppError> {
        self.changed(self.repo.update(id, name, icon, color))
    }

    /// Sets the rules of a workspace.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn set_rules(&self, id: &str, rules: &Rules) -> Result<(), AppError> {
        let result = self.changed(self.repo.set_rules(id, rules));
        if result.is_ok() && id == self.active_id() {
            self.bus.publish(WORKSPACE_SWITCHED, ());
        }
        result
    }

    /// Adds or removes projects by hand.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn set_projects(&self, id: &str, projects: &[String], add: bool) -> Result<(), AppError> {
        let result = self.changed(self.repo.set_projects(id, projects, add));
        if result.is_ok() && id == self.active_id() {
            self.bus.publish(WORKSPACE_SWITCHED, ());
        }
        result
    }

    /// Copies a workspace.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, database errors.
    pub fn duplicate(&self, id: &str, name: &str) -> Result<String, AppError> {
        let copy = self.repo.duplicate(id, name)?;
        // Its dashboard, with its shortcuts.
        if let Err(e) = std::fs::copy(self.dashboard_file(id), dashboard::own_file(&self.data, &copy))
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(error = %e, "dashboard not copied");
        }
        self.changed(Ok(copy))
    }

    /// Removes a workspace; when it was active, "All projects" is.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn delete(&self, id: &str) -> Result<(), AppError> {
        let was_active = id == self.active_id();
        self.changed(self.repo.delete(id))?;
        let _ = std::fs::remove_file(dashboard::own_file(&self.data, id));
        if was_active {
            self.set_meta(ACTIVE_KEY, ALL)?;
            self.bus.publish(WORKSPACE_SWITCHED, ());
        }
        Ok(())
    }
}
