//! The notes for the views: every change goes through here, so that the
//! views shown are told ([`NOTES_CHANGED`]).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nexora_core::{AppError, Bus, EventName, SystemClock};
use nexora_db::Db;
use nexora_notes::exchange::Files;
use nexora_notes::{Backlink, Change, Folder, NewNote, Note, Repository, Revision, Saved, Target};
use nexora_projects::TagInfo;

use crate::projects::Projects;

/// The notes changed.
pub const NOTES_CHANGED: EventName = EventName::new("notes.changed");

/// What the views show.
#[derive(Clone, Debug, Default)]
pub struct Catalogue {
    /// Every note, with the start of its text: pinned first, then the last
    /// changed.
    pub notes: Vec<Note>,
    /// The folders, by name.
    pub folders: Vec<Folder>,
    /// Identifier and title of the projects.
    pub projects: Vec<(String, String)>,
    /// The tags.
    pub tags: Vec<TagInfo>,
    /// Identifier and title of the tasks, which notes link to.
    pub tasks: Vec<(String, String)>,
}

/// What surrounds an open note.
#[derive(Clone, Debug, Default)]
pub struct Links {
    /// The notes that link to it.
    pub back: Vec<Backlink>,
    /// Where its links lead.
    pub targets: Vec<Target>,
    /// Identifier and title of the tasks linked to it.
    pub tasks: Vec<(String, String)>,
}

/// The notes.
#[derive(Clone, Debug)]
pub struct Notes {
    repo: Repository,
    tasks: nexora_tasks::Repository,
    projects: Projects,
    bus: Bus,
}

impl Notes {
    /// The notes of `db`.
    #[must_use]
    pub fn new(db: Arc<Db>, projects: Projects, bus: Bus) -> Self {
        Self {
            repo: Repository::new(db.clone(), Arc::new(SystemClock)),
            tasks: nexora_tasks::Repository::new(db, Arc::new(SystemClock)),
            projects,
            bus,
        }
    }

    fn changed<T>(&self, result: Result<T, AppError>) -> Result<T, AppError> {
        if result.is_ok() {
            self.bus.publish(NOTES_CHANGED, ());
        }
        result
    }

    /// The notes, the folders, the projects and the tags.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn catalogue(&self) -> Result<Catalogue, AppError> {
        Ok(Catalogue {
            notes: self.repo.list()?,
            folders: self.repo.folders()?,
            projects: self.projects.names()?,
            tags: self.projects.tags()?,
            tasks: self.tasks.list()?.into_iter().map(|t| (t.id, t.title)).collect(),
        })
    }

    /// The notes of the trash.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn trash(&self) -> Result<Vec<Note>, AppError> {
        self.repo.trash()
    }

    /// A note with its whole text.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn get(&self, id: &str) -> Result<Note, AppError> {
        self.repo.get(id)
    }

    /// The notes whose title or text has every word of `text`.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn search(&self, text: &str) -> Result<HashSet<String>, AppError> {
        self.repo.search(text)
    }

    /// The links from and to a note.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn links(&self, id: &str, title: &str) -> Result<Links, AppError> {
        Ok(Links {
            back: self.repo.backlinks(title)?,
            targets: self.repo.targets(id)?,
            tasks: self.tasks.linked_to(nexora_tasks::LinkKind::Note, id)?,
        })
    }

    /// Identifier and title of the notes that name a task (`[[task:…]]`).
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn naming_task(&self, title: &str) -> Result<Vec<Backlink>, AppError> {
        self.repo.backlinks(&format!("task:{title}"))
    }

    /// Creates a note and returns its identifier.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn create(&self, new: &NewNote) -> Result<String, AppError> {
        self.changed(self.repo.create(new))
    }

    /// Writes the title and the text of a note read at `version`.
    ///
    /// # Errors
    ///
    /// `CONFLICT` when it was changed since, `INVALID_ARGUMENT`,
    /// `NOT_FOUND`, database errors.
    pub fn save(&self, id: &str, title: &str, body: &str, version: i64) -> Result<Saved, AppError> {
        self.changed(self.repo.save(id, title, body, version))
    }

    /// Writes the title and the text of a note whatever its version; the
    /// text it had becomes a revision.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, database errors.
    pub fn save_over(&self, id: &str, title: &str, body: &str) -> Result<Saved, AppError> {
        self.changed(self.repo.save_over(id, title, body))
    }

    /// Files notes elsewhere, all or none.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, database errors.
    pub fn update(&self, ids: &[String], changes: &[Change]) -> Result<(), AppError> {
        self.changed(self.repo.update(ids, changes))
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

    /// Puts notes in the trash.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn delete(&self, ids: &[String]) -> Result<(), AppError> {
        self.changed(self.repo.delete(ids))
    }

    /// Takes notes out of the trash.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn restore(&self, ids: &[String]) -> Result<(), AppError> {
        self.changed(self.repo.restore(ids))
    }

    /// Empties the trash.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn empty_trash(&self) -> Result<usize, AppError> {
        self.changed(self.repo.empty_trash())
    }

    /// Deletes for good what stayed long enough in the trash.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn purge(&self) -> Result<usize, AppError> {
        self.repo.purge()
    }

    /// Creates a folder and returns its identifier.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `CONFLICT`, `NOT_FOUND`, database errors.
    pub fn create_folder(&self, name: &str, parent: Option<&str>) -> Result<String, AppError> {
        self.changed(self.repo.create_folder(name, parent))
    }

    /// Renames a folder.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `CONFLICT`, `NOT_FOUND`, database errors.
    pub fn rename_folder(&self, id: &str, name: &str) -> Result<(), AppError> {
        self.changed(self.repo.rename_folder(id, name))
    }

    /// Moves a folder into another, or to the root.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `CONFLICT`, `NOT_FOUND`, database errors.
    pub fn move_folder(&self, id: &str, parent: Option<&str>) -> Result<(), AppError> {
        self.changed(self.repo.move_folder(id, parent))
    }

    /// Deletes a folder; its notes go to the root, or to the trash.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn delete_folder(&self, id: &str, with_notes: bool) -> Result<(), AppError> {
        self.changed(self.repo.delete_folder(id, with_notes))
    }

    /// The earlier texts of a note, most recent first.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn revisions(&self, id: &str) -> Result<Vec<Revision>, AppError> {
        self.repo.revisions(id)
    }

    /// Gives a note an earlier text back.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn restore_revision(&self, revision: &str) -> Result<(), AppError> {
        self.changed(self.repo.restore_revision(revision))
    }

    /// Writes a note in the file chosen by the user.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INTERNAL` when it cannot be written, database errors.
    pub fn export_note(&self, id: &str, path: &Path) -> Result<(), AppError> {
        self.repo.export_note(id, path)
    }

    /// Writes the notes of a folder (`None`: all) in a new folder of `dir`
    /// called `name`; returns how many there are.
    ///
    /// # Errors
    ///
    /// `INTERNAL` when a file cannot be written, database errors.
    pub fn export_folder(&self, folder: Option<&str>, dir: &Path, name: &str) -> Result<usize, AppError> {
        self.repo.export_folder(folder, dir, name).map(|(_, count)| count)
    }

    /// Creates a note for each Markdown file of `paths` (files or folders);
    /// returns how many, and how many files were left out.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INTERNAL` when a folder cannot be read, database
    /// errors.
    pub fn import(
        &self,
        paths: &[PathBuf],
        folder: Option<&str>,
        project: Option<&str>,
    ) -> Result<(usize, usize), AppError> {
        let files = Files::read(paths)?;
        let mut tags = HashMap::new();
        for name in files.tags() {
            let id = self.create_tag(&name)?;
            tags.insert(name.to_lowercase(), id);
        }
        let result = self.repo.import(&files, folder, project, &tags);
        // Some may be written even when it fails.
        self.bus.publish(NOTES_CHANGED, ());
        Ok((result?.len(), files.skipped))
    }

    /// Makes the links to the title `old` lead to `new`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn rename_links(&self, old: &str, new: &str) -> Result<usize, AppError> {
        self.changed(self.repo.rename_links(old, new))
    }
}
