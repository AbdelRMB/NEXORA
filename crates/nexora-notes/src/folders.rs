//! The folders of the notes.

use std::collections::HashSet;

use nexora_core::{AppError, ErrorCode, Id};
use nexora_db::DbResultExt;
use nexora_db::queries::notes::{self as q, NoteFolderRow};

use crate::repository::{Repository, invalid};

/// Characters of a name at most.
pub(crate) const MAX_NAME: usize = 100;
/// Levels of folders at most.
pub(crate) const MAX_DEPTH: usize = 10;

/// A folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    /// Identifier.
    pub id: String,
    /// The folder it is in; `None`: at the root.
    pub parent_id: Option<String>,
    /// Name.
    pub name: String,
}

pub(crate) fn clean_name(name: &str) -> Result<String, AppError> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(invalid("name"));
    }
    Ok(name)
}

/// The folders inside `id`, at every level, and itself.
fn inside(all: &[NoteFolderRow], id: &str) -> HashSet<String> {
    let mut found = HashSet::from([id.to_string()]);
    loop {
        let before = found.len();
        for f in all {
            if f.parent_id.as_ref().is_some_and(|p| found.contains(p)) {
                found.insert(f.id.clone());
            }
        }
        if found.len() == before {
            return found;
        }
    }
}

fn depth(all: &[NoteFolderRow], id: Option<&str>) -> usize {
    let mut levels = 0;
    let mut at = id;
    while let Some(id) = at {
        levels += 1;
        if levels > MAX_DEPTH {
            break;
        }
        at = all
            .iter()
            .find(|f| f.id == id)
            .and_then(|f| f.parent_id.as_deref());
    }
    levels
}

fn find<'a>(all: &'a [NoteFolderRow], id: &str) -> Result<&'a NoteFolderRow, AppError> {
    all.iter()
        .find(|f| f.id == id)
        .ok_or_else(|| AppError::new(ErrorCode::NotFound).param("folder", id))
}

/// Two folders of the same place have different names.
fn check_name(all: &[NoteFolderRow], row: &NoteFolderRow) -> Result<(), AppError> {
    let same = |f: &&NoteFolderRow| {
        f.id != row.id && f.parent_id == row.parent_id && f.name.to_lowercase() == row.name.to_lowercase()
    };
    if all.iter().any(|f| same(&f)) {
        return Err(AppError::new(ErrorCode::Conflict).param("name", row.name.clone()));
    }
    Ok(())
}

impl Repository {
    /// Every folder, by name.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn folders(&self) -> Result<Vec<Folder>, AppError> {
        Ok(self
            .db
            .read(|c| q::list_note_folders(c).db())?
            .into_iter()
            .map(|f| Folder {
                id: f.id,
                parent_id: f.parent_id,
                name: f.name,
            })
            .collect())
    }

    /// Creates a folder and returns its identifier.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (field), `CONFLICT` (name taken), `NOT_FOUND`
    /// (parent), database errors.
    pub fn create_folder(&self, name: &str, parent: Option<&str>) -> Result<String, AppError> {
        let name = clean_name(name)?;
        self.db.write(|tx| {
            let all = q::list_note_folders(tx).db()?;
            if let Some(parent) = parent {
                find(&all, parent)?;
            }
            if depth(&all, parent) >= MAX_DEPTH {
                return Err(invalid("parent"));
            }
            let row = NoteFolderRow {
                id: Id::new().to_string(),
                parent_id: parent.map(str::to_string),
                name,
                created_at: self.now(),
            };
            check_name(&all, &row)?;
            q::put_note_folder(tx, &row).db()?;
            Ok(row.id)
        })
    }

    /// Renames a folder.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (field), `CONFLICT` (name taken), `NOT_FOUND`,
    /// database errors.
    pub fn rename_folder(&self, id: &str, name: &str) -> Result<(), AppError> {
        let name = clean_name(name)?;
        self.db.write(|tx| {
            let all = q::list_note_folders(tx).db()?;
            let row = NoteFolderRow {
                name,
                ..find(&all, id)?.clone()
            };
            check_name(&all, &row)?;
            q::put_note_folder(tx, &row).db()?;
            Ok(())
        })
    }

    /// Moves a folder into another, or to the root.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (into itself, too deep), `CONFLICT` (name taken),
    /// `NOT_FOUND`, database errors.
    pub fn move_folder(&self, id: &str, parent: Option<&str>) -> Result<(), AppError> {
        self.db.write(|tx| {
            let all = q::list_note_folders(tx).db()?;
            let moved = inside(&all, id);
            if let Some(parent) = parent {
                find(&all, parent)?;
                if moved.contains(parent) {
                    return Err(invalid("parent"));
                }
            }
            let own = depth(&all, Some(id));
            let deepest = moved.iter().map(|f| depth(&all, Some(f))).max().unwrap_or(own);
            if depth(&all, parent) + 1 + deepest - own > MAX_DEPTH {
                return Err(invalid("parent"));
            }
            let row = NoteFolderRow {
                parent_id: parent.map(str::to_string),
                ..find(&all, id)?.clone()
            };
            check_name(&all, &row)?;
            q::put_note_folder(tx, &row).db()?;
            Ok(())
        })
    }

    /// Deletes a folder and those inside. Its notes go to the root, or to
    /// the trash with `with_notes`.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn delete_folder(&self, id: &str, with_notes: bool) -> Result<(), AppError> {
        self.db.write(|tx| {
            let all = q::list_note_folders(tx).db()?;
            find(&all, id)?;
            if with_notes {
                for folder in inside(&all, id) {
                    q::trash_notes_of_folder(tx, &folder, self.now()).db()?;
                }
            }
            q::delete_note_folder(tx, id).db()?;
            Ok(())
        })
    }
}
