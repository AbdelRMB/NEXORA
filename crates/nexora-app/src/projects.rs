//! The actions on projects shared by the views: the catalogue, favorites,
//! statuses, opening, removal.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nexora_core::{AppError, Bus, ErrorCode, EventName, Id, SystemClock, pathguard};
use nexora_db::Db;
use nexora_discovery::{FoundMove, Service};
use nexora_projects::repository::MAX_BATCH;
use nexora_projects::{Filter, Metadata, Project, Repository, Status, Tag, TagInfo};
use nexora_settings::{Registry, definitions as keys};

use crate::dependency_check::DependencyCheck;
use crate::discovery::{Discovery, MoveProgress, MoveReport};

/// A project was opened.
pub const PROJECT_OPENED: EventName = EventName::new("projects.opened");

/// The catalogue changed through an action of the interface (favorite,
/// status, tags, removal).
pub const CATALOGUE_CHANGED: EventName = EventName::new("projects.catalogueChanged");

/// Payload of [`PROJECT_OPENED`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectOpened {
    /// The project.
    pub project_id: String,
}

/// The statuses the user can give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserStatus {
    /// Back to the list.
    Active,
    /// Archived.
    Archived,
    /// Hidden.
    Hidden,
}

impl UserStatus {
    const fn status(self) -> Status {
        match self {
            UserStatus::Active => Status::Active,
            UserStatus::Archived => Status::Archived,
            UserStatus::Hidden => Status::Hidden,
        }
    }
}

/// The folder of the repositories when the user chose none:
/// `Nexora\Github` on the system drive.
#[must_use]
pub fn default_repositories_folder() -> PathBuf {
    let root = if cfg!(windows) {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        PathBuf::from(format!("{drive}\\"))
    } else {
        PathBuf::from(crate::discovery::home_dir())
    };
    root.join("Nexora").join("Github")
}

/// The folder where repositories are cloned, created and gathered: the
/// `github.folder` setting when it is a usable path, else the default one.
/// It may not exist yet.
#[must_use]
pub fn repositories_folder(settings: &Registry) -> PathBuf {
    let chosen = settings.string(keys::GITHUB_FOLDER);
    if chosen.trim().is_empty() {
        return default_repositories_folder();
    }
    pathguard::clean(chosen.trim()).unwrap_or_else(|_| default_repositories_folder())
}

/// The actions on projects.
#[derive(Clone)]
pub struct Projects {
    repo: Arc<Repository>,
    tasks: nexora_tasks::Repository,
    notes: nexora_notes::Repository,
    discovery: Arc<Service>,
    mover: Arc<Discovery>,
    settings: Arc<Registry>,
    bus: Bus,
    dependencies: DependencyCheck,
}

impl std::fmt::Debug for Projects {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Projects").finish_non_exhaustive()
    }
}

fn check_ids(ids: &[String]) -> Result<(), AppError> {
    if ids.is_empty() || ids.len() > MAX_BATCH {
        return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "ids"));
    }
    for id in ids {
        Id::parse(id)?;
    }
    Ok(())
}

impl Projects {
    /// The actions on the catalogue of `db`.
    #[must_use]
    pub fn new(db: Arc<Db>, discovery: Arc<Discovery>, settings: Arc<Registry>, bus: Bus) -> Self {
        Self {
            repo: Arc::new(Repository::new(db.clone(), Arc::new(SystemClock))),
            tasks: nexora_tasks::Repository::new(db.clone(), Arc::new(SystemClock)),
            notes: nexora_notes::Repository::new(db, Arc::new(SystemClock)),
            discovery: discovery.service().clone(),
            mover: discovery,
            dependencies: DependencyCheck::new(settings.clone(), crate::startup::registry_server()),
            settings,
            bus,
        }
    }

    /// Looks for newer versions of the dependencies of a project.
    #[must_use]
    pub fn dependencies(&self) -> &DependencyCheck {
        &self.dependencies
    }

    /// The catalogue.
    #[must_use]
    pub fn repository(&self) -> &Arc<Repository> {
        &self.repo
    }

    /// Adds a folder chosen by the user, whatever it holds: a repository of
    /// any site, or files only. Returns the project's ID.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` for the root of a drive, `PATH_*`, database errors.
    pub fn add_folder(&self, path: &str) -> Result<String, AppError> {
        let id = self.discovery.add_project(path)?;
        self.changed();
        Ok(id)
    }

    fn changed(&self) {
        self.bus.publish(CATALOGUE_CHANGED, ());
    }

    /// The whole catalogue shown by the lists: every status, GitHub
    /// repositories and folders added by hand.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn catalogue(&self) -> Result<Vec<Project>, AppError> {
        let mut all = Vec::new();
        loop {
            let page = self.repo.list(Filter {
                all_statuses: true,
                github_or_manual: true,
                limit: nexora_projects::model::MAX_PAGE_SIZE,
                offset: all.len(),
                ..Filter::default()
            })?;
            let count = page.items.len();
            all.extend(page.items);
            if count == 0 || all.len() >= page.total {
                return Ok(all);
            }
        }
    }

    /// Identifier and title of every project, by title.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn names(&self) -> Result<Vec<(String, String)>, AppError> {
        let mut names: Vec<(String, String)> = self
            .catalogue()?
            .into_iter()
            .map(|p| (p.id.clone(), p.title().to_string()))
            .collect();
        names.sort_by_key(|(_, title)| title.to_lowercase());
        Ok(names)
    }

    /// The tags with their number of projects.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn tags(&self) -> Result<Vec<TagInfo>, AppError> {
        self.repo.list_tags()
    }

    /// Pins the projects to the sidebar, or unpins them.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn set_favorites(&self, ids: &[String], favorite: bool) -> Result<(), AppError> {
        check_ids(ids)?;
        let result = ids
            .iter()
            .try_for_each(|id| self.ignore_missing(self.repo.set_favorite(id, favorite)));
        self.changed();
        result
    }

    /// Gives a status to the projects.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn set_status(&self, ids: &[String], status: UserStatus) -> Result<(), AppError> {
        check_ids(ids)?;
        let result = ids
            .iter()
            .try_for_each(|id| self.ignore_missing(self.repo.set_status(id, status.status())));
        self.changed();
        result
    }

    // A project removed meanwhile is not an error.
    #[allow(clippy::unused_self, reason = "reads as a method of the actions")]
    fn ignore_missing(&self, result: Result<(), AppError>) -> Result<(), AppError> {
        match result {
            Err(e) if e.code() == ErrorCode::NotFound => Ok(()),
            other => other,
        }
    }

    /// Creates a tag (or takes the one with this name) and gives it to
    /// the projects `ids` (none: only created).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn create_tag(&self, name: &str, ids: &[String]) -> Result<Tag, AppError> {
        let tag = self.repo.create_tag(name, "")?;
        if !ids.is_empty() {
            check_ids(ids)?;
            self.repo.tag_projects(ids, &tag.id, true)?;
        }
        self.changed();
        Ok(tag)
    }

    /// Renames or recolours a tag, for every project.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `TAG_NAME_TAKEN`, `NOT_FOUND`.
    pub fn update_tag(&self, id: &str, name: &str, color: &str) -> Result<(), AppError> {
        let result = self.repo.update_tag(id, name, color);
        self.changed();
        result
    }

    /// Deletes a tag and takes it away from its projects.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`.
    pub fn delete_tag(&self, id: &str) -> Result<(), AppError> {
        let result = self.repo.delete_tag(id);
        self.changed();
        result
    }

    /// Gives the projects of `source` the tag `target`, then deletes
    /// `source`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (same tag), `NOT_FOUND`.
    pub fn merge_tags(&self, source: &str, target: &str) -> Result<(), AppError> {
        let result = self.repo.merge_tags(source, target);
        self.changed();
        result
    }

    /// Saves the metadata of a project.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, database errors.
    pub fn update(&self, id: &str, metadata: &Metadata) -> Result<(), AppError> {
        Id::parse(id)?;
        let result = self.repo.update(id, metadata);
        self.changed();
        result
    }

    /// Gives a tag to the projects, or takes it away.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, database errors.
    pub fn set_tag(&self, ids: &[String], tag_id: &str, add: bool) -> Result<(), AppError> {
        check_ids(ids)?;
        let result = self.repo.tag_projects(ids, tag_id, add);
        self.changed();
        result
    }

    /// Takes projects out of NEXORA; the folders on the disk are never
    /// touched. With `forget`, their paths are recorded so that scans do
    /// not import them again. With `content`, their tasks and notes go to
    /// the trash; without it, they stay, without a project.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn remove(&self, ids: &[String], forget: bool, content: bool) -> Result<(), AppError> {
        check_ids(ids)?;
        if content {
            self.trash_content(ids)?;
        }
        let result = ids.iter().try_for_each(|id| {
            if forget {
                self.discovery.ignore_project(id)
            } else {
                self.repo.remove(id)
            }
        });
        tracing::info!(count = ids.len(), forget, content, "projects removed");
        self.changed();
        result
    }

    /// Puts the tasks and the notes of the projects in the trash.
    fn trash_content(&self, ids: &[String]) -> Result<(), AppError> {
        let theirs = |project: &Option<String>| project.as_ref().is_some_and(|p| ids.contains(p));
        let tasks = self.tasks.list()?.into_iter().filter(|t| theirs(&t.project_id));
        self.tasks.delete(&tasks.map(|t| t.id).collect::<Vec<_>>())?;
        self.bus.publish(crate::tasks::TASKS_CHANGED, ());
        let notes = self.notes.list()?.into_iter().filter(|n| theirs(&n.project_id));
        self.notes.delete(&notes.map(|n| n.id).collect::<Vec<_>>())?;
        self.bus.publish(crate::notes::NOTES_CHANGED, ());
        Ok(())
    }

    /// Excludes the folder of a project from the next scans.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, database errors.
    pub fn exclude(&self, id: &str) -> Result<(), AppError> {
        Id::parse(id)?;
        let project = self.repo.get(id)?;
        self.discovery.exclude_path(&project.path)
    }

    /// Moves the folder of a project to the recycle bin and forgets it.
    ///
    /// # Errors
    ///
    /// The errors of [`Service::delete_from_disk`].
    pub fn delete_from_disk(&self, id: &str) -> Result<(), AppError> {
        Id::parse(id)?;
        let result = self.discovery.delete_from_disk(id);
        self.changed();
        result
    }

    /// Points a missing project to the folder it moved to.
    ///
    /// # Errors
    ///
    /// The errors of [`Service::relocate`].
    pub fn relocate(&self, id: &str, path: &str) -> Result<(), AppError> {
        Id::parse(id)?;
        let result = self.discovery.relocate(id, path);
        self.changed();
        result
    }

    /// The missing projects that seem to be in another folder.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn found_moves(&self) -> Result<Vec<FoundMove>, AppError> {
        self.discovery.found_moves()
    }

    /// Answers "Was this project moved?": the project takes the new folder,
    /// or the pair is not proposed again.
    ///
    /// # Errors
    ///
    /// The errors of [`Service::accept_move`].
    pub fn answer_move(&self, found: &FoundMove, moved: bool) -> Result<(), AppError> {
        let result = if moved {
            self.discovery.accept_move(&found.missing, &found.found)
        } else {
            self.discovery.refuse_move(&found.missing, &found.found)
        };
        self.changed();
        result
    }

    /// The folder of the repositories (see [`repositories_folder`]).
    #[must_use]
    pub fn repositories_folder(&self) -> PathBuf {
        repositories_folder(&self.settings)
    }

    /// Moves the folders of projects into the folder of the repositories;
    /// `progress` follows the move.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`; what happened to each project is in the report.
    pub fn move_to_folder(&self, ids: &[String], progress: &MoveProgress) -> Result<MoveReport, AppError> {
        check_ids(ids)?;
        let report = self
            .mover
            .move_projects(ids, &self.repositories_folder(), progress);
        self.changed();
        Ok(report)
    }

    /// Shows the folder of a project in the file explorer.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, `PATH_NOT_FOUND`,
    /// `UNSUPPORTED_PLATFORM`.
    pub fn reveal(&self, id: &str) -> Result<(), AppError> {
        Id::parse(id)?;
        let project = self.repo.get(id)?;
        let path = Path::new(&project.path);
        if !path.is_dir() {
            return Err(AppError::new(ErrorCode::PathNotFound).param("path", &project.path));
        }
        nexora_platform::shell::reveal(path)?;
        let params = BTreeMap::from([("target".to_string(), "explorer".to_string())]);
        self.repo
            .record_activity(id, nexora_projects::ActivityKind::Opened, &params)?;
        self.opened(id)
    }

    /// The user works on a project: it comes first among the recent ones.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn opened(&self, id: &str) -> Result<(), AppError> {
        self.repo.mark_opened(id)?;
        self.bus.publish(
            PROJECT_OPENED,
            ProjectOpened {
                project_id: id.to_string(),
            },
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_checked() {
        assert_eq!(check_ids(&[]).unwrap_err().code(), ErrorCode::InvalidArgument);
        assert!(check_ids(&["not-an-id".to_string()]).is_err());
        assert!(check_ids(&[Id::new().to_string()]).is_ok());
    }
}
