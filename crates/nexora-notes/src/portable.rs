//! A note as another computer reads it: nothing in it is an identifier of
//! this one.

use std::collections::HashMap;

use nexora_core::{AppError, ErrorCode, Id};
use nexora_db::queries::notes::{self as q, NoteFolderRow, NoteRow};
use nexora_db::{DbResultExt, Transaction, tags};
use serde::{Deserialize, Serialize};

use crate::folders::{MAX_DEPTH, clean_name};
use crate::links;
use crate::repository::{Repository, check_body, clean_title, keep_revision, write_links};

/// What a note says, and where it is filed.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub struct Portable {
    /// Title.
    pub title: String,
    /// Text, in Markdown.
    pub body: String,
    /// The names of its folders, from the root.
    #[serde(default)]
    pub folder: Vec<String>,
    /// Favorite.
    #[serde(default)]
    pub favorite: bool,
    /// Pinned.
    #[serde(default)]
    pub pinned: bool,
    /// Name and color of its tags, by name.
    #[serde(default)]
    pub tags: Vec<(String, String)>,
    /// When it was put in the trash, Unix milliseconds.
    #[serde(default)]
    pub deleted_at: Option<i64>,
    /// Creation, Unix milliseconds.
    #[serde(default)]
    pub created_at: i64,
}

/// A note of this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outgoing {
    /// Identifier.
    pub id: String,
    /// Its project, on this computer.
    pub project_id: Option<String>,
    /// Last change, Unix milliseconds.
    pub updated_at: i64,
    /// What the others get.
    pub note: Portable,
}

fn path(folders: &HashMap<&str, &NoteFolderRow>, id: Option<&String>) -> Vec<String> {
    let mut names = Vec::new();
    let mut at = id;
    while let Some(folder) = at.and_then(|id| folders.get(id.as_str())) {
        names.push(folder.name.clone());
        if names.len() == MAX_DEPTH {
            break;
        }
        at = folder.parent_id.as_ref();
    }
    names.reverse();
    names
}

/// The folder at `path`, made when it is not there.
fn folder(tx: &Transaction<'_>, path: &[String], now: i64) -> Result<Option<String>, AppError> {
    if path.len() > MAX_DEPTH {
        return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "folder"));
    }
    let mut all = q::list_note_folders(tx).db()?;
    let mut at: Option<String> = None;
    for name in path {
        let name = clean_name(name)?;
        let wanted = name.to_lowercase();
        let found = all
            .iter()
            .find(|f| f.parent_id == at && f.name.to_lowercase() == wanted)
            .map(|f| f.id.clone());
        at = Some(if let Some(id) = found {
            id
        } else {
            let row = NoteFolderRow {
                id: Id::new().to_string(),
                parent_id: at,
                name,
                created_at: now,
            };
            q::put_note_folder(tx, &row).db()?;
            let id = row.id.clone();
            all.push(row);
            id
        });
    }
    Ok(at)
}

/// Removes a folder whose last note left, and those it was alone in.
fn tidy(tx: &Transaction<'_>, folder: Option<String>) -> Result<(), AppError> {
    let mut at = folder;
    while let Some(id) = at {
        if q::note_folder_in_use(tx, &id).db()? {
            break;
        }
        let parent = q::list_note_folders(tx)
            .db()?
            .into_iter()
            .find(|f| f.id == id)
            .and_then(|f| f.parent_id);
        q::delete_note_folder(tx, &id).db()?;
        at = parent;
    }
    Ok(())
}

impl Repository {
    /// Every note, those of the trash included, or the one asked.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn outgoing(&self, only: Option<&str>) -> Result<Vec<Outgoing>, AppError> {
        self.db.read(|c| {
            let folders = q::list_note_folders(c).db()?;
            let folders: HashMap<&str, &NoteFolderRow> = folders.iter().map(|f| (f.id.as_str(), f)).collect();
            let mut tags: HashMap<String, Vec<(String, String)>> = HashMap::new();
            for t in q::list_note_tags(c).db()? {
                tags.entry(t.note_id).or_default().push((t.name, t.color));
            }
            // The lists only have the start of the texts.
            let ids: Vec<String> = if let Some(id) = only {
                vec![id.to_string()]
            } else {
                let (here, trash) = (q::list_notes(c, false).db()?, q::list_notes(c, true).db()?);
                here.into_iter().chain(trash).map(|n| n.id).collect()
            };
            let mut found = Vec::new();
            for id in ids {
                let row = match q::get_note(c, &id) {
                    Err(rusqlite::Error::QueryReturnedNoRows) => continue,
                    other => other.db()?,
                };
                let mut tags = tags.remove(&row.id).unwrap_or_default();
                tags.sort();
                found.push(Outgoing {
                    note: Portable {
                        title: row.title,
                        body: row.body,
                        folder: path(&folders, row.folder_id.as_ref()),
                        favorite: row.is_favorite,
                        pinned: row.is_pinned,
                        tags,
                        deleted_at: row.deleted_at,
                        created_at: row.created_at,
                    },
                    id: row.id,
                    project_id: row.project_id,
                    updated_at: row.updated_at,
                });
            }
            Ok(found)
        })
    }

    /// Writes a note that comes from another computer, changed there `at`.
    /// The text it had here is kept as a revision.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (field), database errors.
    pub fn receive(&self, id: &str, project: Option<&str>, note: &Portable, at: i64) -> Result<(), AppError> {
        let id = Id::parse(id)?.to_string();
        let title = clean_title(&note.title)?;
        check_body(&note.body)?;
        let now = self.now();
        self.db.write(|tx| {
            let before = match q::get_note(tx, &id) {
                Err(rusqlite::Error::QueryReturnedNoRows) => None,
                other => Some(other.db()?),
            };
            let same = before
                .as_ref()
                .is_some_and(|b| b.title == title && b.body == note.body);
            if let Some(before) = &before
                && before.body != note.body
                && !before.body.trim().is_empty()
            {
                keep_revision(tx, before, now)?;
            }
            let left = before.as_ref().and_then(|b| b.folder_id.clone());
            let row = NoteRow {
                title_key: links::key(&title),
                title,
                body: note.body.clone(),
                project_id: project.map(ToString::to_string),
                folder_id: folder(tx, &note.folder, now)?,
                version: before.as_ref().map_or(1, |b| b.version + i64::from(!same)),
                is_favorite: note.favorite,
                is_pinned: note.pinned,
                deleted_at: note.deleted_at,
                created_at: note.created_at,
                updated_at: if same {
                    before.as_ref().map_or(at, |b| b.updated_at)
                } else {
                    at
                },
                id: id.clone(),
            };
            q::put_note(tx, &row).db()?;
            write_links(tx, &row)?;
            q::clear_note_tags(tx, &row.id).db()?;
            for tag in tags::named(tx, &note.tags)? {
                q::add_note_tag(tx, &row.id, &tag).db()?;
            }
            if left != row.folder_id {
                tidy(tx, left)?;
            }
            Ok(())
        })
    }

    /// Deletes for good a note another computer deleted for good.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn forget(&self, id: &str) -> Result<(), AppError> {
        self.db.write(|tx| q::delete_note(tx, id).db().map(drop))
    }
}
