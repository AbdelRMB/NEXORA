//! The snippets for the views: every change goes through here, so that the
//! views shown are told ([`SNIPPETS_CHANGED`]).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use nexora_core::{AppError, Bus, ErrorCode, EventName, SystemClock};
use nexora_db::Db;
use nexora_projects::TagInfo;
use nexora_snippets::{Category, Draft, Duplicates, Imported, Library, Plan, Repository, Snippet};

use crate::projects::Projects;

/// The snippets changed.
pub const SNIPPETS_CHANGED: EventName = EventName::new("snippets.changed");

/// What the views show.
#[derive(Clone, Debug, Default)]
pub struct Catalogue {
    /// Every snippet, by title.
    pub snippets: Vec<Snippet>,
    /// The categories, in order.
    pub categories: Vec<Category>,
    /// Identifier and title of the projects.
    pub projects: Vec<(String, String)>,
    /// The tags.
    pub tags: Vec<TagInfo>,
}

/// The snippets.
#[derive(Clone, Debug)]
pub struct Snippets {
    repo: Repository,
    projects: Projects,
    bus: Bus,
}

fn file_error(path: &Path, e: &std::io::Error) -> AppError {
    AppError::new(ErrorCode::of_io(e)).param("path", path.to_string_lossy())
}

impl Snippets {
    /// The snippets of `db`.
    #[must_use]
    pub fn new(db: Arc<Db>, projects: Projects, bus: Bus) -> Self {
        Self {
            repo: Repository::new(db, Arc::new(SystemClock)),
            projects,
            bus,
        }
    }

    fn changed<T>(&self, result: Result<T, AppError>) -> Result<T, AppError> {
        if result.is_ok() {
            self.bus.publish(SNIPPETS_CHANGED, ());
        }
        result
    }

    /// The snippets, the categories, the projects and the tags.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn catalogue(&self) -> Result<Catalogue, AppError> {
        Ok(Catalogue {
            snippets: self.repo.list()?,
            categories: self.repo.categories()?,
            projects: self.projects.names()?,
            tags: self.projects.tags()?,
        })
    }

    /// The snippets alone.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn list(&self) -> Result<Vec<Snippet>, AppError> {
        self.repo.list()
    }

    /// Creates a snippet, or changes the one with this identifier; returns
    /// its identifier.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (field), `NOT_FOUND`, database errors.
    pub fn put(&self, id: Option<&str>, draft: &Draft) -> Result<String, AppError> {
        self.changed(match id {
            Some(id) => self.repo.update(id, draft).map(|()| id.to_string()),
            None => self.repo.create(draft),
        })
    }

    /// Creates a tag, or takes the one with this name; returns its
    /// identifier.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn create_tag(&self, name: &str) -> Result<String, AppError> {
        Ok(self.projects.create_tag(name, &[])?.id)
    }

    /// Keeps a snippet at hand, or not.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn set_favorite(&self, id: &str, favorite: bool) -> Result<(), AppError> {
        self.changed(self.repo.set_favorite(id, favorite))
    }

    /// Files a snippet in a category, or in none.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, database errors.
    pub fn file(&self, id: &str, category: Option<&str>) -> Result<(), AppError> {
        self.changed(self.repo.file(id, category))
    }

    /// A snippet was copied: one more use.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn used(&self, id: &str) -> Result<(), AppError> {
        self.changed(self.repo.used(id))
    }

    /// Deletes a snippet for good.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn delete(&self, id: &str) -> Result<(), AppError> {
        self.changed(self.repo.delete(id))
    }

    /// Creates a category and returns its identifier.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (field), `CONFLICT`, database errors.
    pub fn create_category(&self, name: &str) -> Result<String, AppError> {
        self.changed(self.repo.create_category(name))
    }

    /// Renames a category.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (field), `CONFLICT`, `NOT_FOUND`, database errors.
    pub fn rename_category(&self, id: &str, name: &str) -> Result<(), AppError> {
        self.changed(self.repo.rename_category(id, name))
    }

    /// Moves a category up or down.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn move_category(&self, id: &str, up: bool) -> Result<(), AppError> {
        self.changed(self.repo.move_category(id, up))
    }

    /// Deletes a category; its snippets have none any more.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn delete_category(&self, id: &str) -> Result<(), AppError> {
        self.changed(self.repo.delete_category(id))
    }

    /// Writes every snippet in a file chosen by the user.
    ///
    /// # Errors
    ///
    /// Database errors, `INTERNAL` when the file cannot be written.
    pub fn export(&self, path: &Path) -> Result<(), AppError> {
        let text = self.repo.export()?;
        std::fs::write(path, text).map_err(|e| file_error(path, &e))
    }

    /// Reads a file chosen by the user, and what it would bring; nothing is
    /// written.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (what is wrong), `NOT_FOUND`, database errors.
    pub fn read_file(&self, path: &Path) -> Result<(Library, Plan), AppError> {
        let size = std::fs::metadata(path).map_err(|e| file_error(path, &e))?.len();
        if size > nexora_snippets::exchange::MAX_FILE as u64 {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "size"));
        }
        let bytes = std::fs::read(path).map_err(|e| file_error(path, &e))?;
        let text = String::from_utf8(bytes)
            .map_err(|_| AppError::new(ErrorCode::InvalidArgument).param("field", "format"))?;
        let library = Library::parse(&text)?;
        let plan = library.plan(&self.repo.list()?);
        Ok((library, plan))
    }

    /// Snippets that come from elsewhere: what they would bring, and how
    /// many cannot be kept.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn propose(&self, drafts: Vec<Draft>) -> Result<(Library, Plan, usize), AppError> {
        let (library, left_out) = Library::of(drafts);
        let plan = library.plan(&self.repo.list()?);
        Ok((library, plan, left_out))
    }

    /// Writes the snippets of a file read before.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn import(&self, library: &Library, duplicates: Duplicates) -> Result<Imported, AppError> {
        let mut tags = HashMap::new();
        for name in library.tags() {
            let id = self.create_tag(&name)?;
            tags.insert(name.to_lowercase(), id);
        }
        self.changed(self.repo.import(library, duplicates, &tags))
    }
}
