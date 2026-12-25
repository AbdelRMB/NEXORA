//! The notes in the database.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Clock, ErrorCode, Id};
use nexora_db::queries::notes::{self as q, NoteRevisionRow, NoteRow};
use nexora_db::{Db, DbResultExt, Transaction};

use crate::links;
use crate::model::{Backlink, Change, NewNote, Note, Revision, Saved, Tag, Target};

/// Days a deleted note stays in the trash.
pub const TRASH_DAYS: i64 = 30;
/// Characters of a title at most.
pub const MAX_TITLE: usize = 200;
/// Bytes of a text at most.
pub const MAX_BODY: usize = 2_000_000;
/// Revisions kept of a note.
pub const REVISIONS: i64 = 50;
/// Milliseconds between two revisions at least.
const REVISION_EVERY: i64 = 5 * 60 * 1000;

/// The notes of a database.
#[derive(Clone, Debug)]
pub struct Repository {
    pub(crate) db: Arc<Db>,
    clock: Arc<dyn Clock>,
}

pub(crate) fn invalid(field: &str) -> AppError {
    AppError::new(ErrorCode::InvalidArgument).param("field", field)
}

pub(crate) fn clean_title(title: &str) -> Result<String, AppError> {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() || title.chars().count() > MAX_TITLE {
        return Err(invalid("title"));
    }
    Ok(title)
}

pub(crate) fn check_body(body: &str) -> Result<(), AppError> {
    if body.len() > MAX_BODY {
        return Err(invalid("body"));
    }
    Ok(())
}

fn read(tx: &Transaction<'_>, id: &str) -> Result<NoteRow, AppError> {
    match q::get_note(tx, id) {
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            Err(AppError::new(ErrorCode::NotFound).param("note", id))
        }
        other => other.db(),
    }
}

fn note_of(row: NoteRow, tags: Vec<Tag>) -> Note {
    Note {
        id: row.id,
        project_id: row.project_id,
        folder_id: row.folder_id,
        title: row.title,
        body: row.body,
        version: row.version,
        favorite: row.is_favorite,
        pinned: row.is_pinned,
        tags,
        deleted_at: row.deleted_at,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

/// Identifiers given by the views are checked before they are written.
fn known(id: Option<&String>) -> Result<Option<String>, AppError> {
    id.map(|i| Id::parse(i))
        .transpose()
        .map(|i| i.map(|i| i.to_string()))
}

pub(crate) fn write_links(tx: &Transaction<'_>, row: &NoteRow) -> Result<(), AppError> {
    q::clear_note_links(tx, &row.id).db()?;
    for link in links::extract(&row.body) {
        q::add_note_link(tx, &row.id, &links::key(&link.title), &link.title).db()?;
    }
    Ok(())
}

pub(crate) fn keep_revision(tx: &Transaction<'_>, row: &NoteRow, now: i64) -> Result<(), AppError> {
    q::insert_note_revision(
        tx,
        &NoteRevisionRow {
            id: Id::new().to_string(),
            note_id: row.id.clone(),
            title: row.title.clone(),
            body: row.body.clone(),
            created_at: now,
        },
    )
    .db()?;
    q::trim_note_revisions(tx, &row.id, REVISIONS).db()?;
    Ok(())
}

/// Writes a new text. The one it replaces is kept as a revision, when it
/// says something and the last one is old enough (always with `keep`).
fn write_text(
    tx: &Transaction<'_>,
    row: &mut NoteRow,
    title: String,
    body: &str,
    keep: bool,
    now: i64,
) -> Result<(), AppError> {
    if row.title == title && row.body == body {
        return Ok(());
    }
    if row.body != body && !row.body.trim().is_empty() {
        let last = q::last_note_revision(tx, &row.id).db()?.unwrap_or(row.created_at);
        if keep || now - last >= REVISION_EVERY {
            keep_revision(tx, row, now)?;
        }
    }
    row.title_key = links::key(&title);
    row.title = title;
    row.body = body.to_string();
    row.version += 1;
    row.updated_at = now;
    q::put_note(tx, row).db()?;
    write_links(tx, row)
}

fn apply(tx: &Transaction<'_>, row: &mut NoteRow, change: &Change) -> Result<(), AppError> {
    match change {
        Change::Folder(folder) => row.folder_id = known(folder.as_ref())?,
        Change::Project(project) => row.project_id = known(project.as_ref())?,
        Change::Favorite(on) => row.is_favorite = *on,
        Change::Pinned(on) => row.is_pinned = *on,
        Change::Tags(tags) => {
            q::clear_note_tags(tx, &row.id).db()?;
            for tag in tags {
                q::add_note_tag(tx, &row.id, Id::parse(tag)?.as_str()).db()?;
            }
        }
    }
    Ok(())
}

impl Repository {
    /// The notes of `db`.
    #[must_use]
    pub fn new(db: Arc<Db>, clock: Arc<dyn Clock>) -> Self {
        Self { db, clock }
    }

    pub(crate) fn now(&self) -> i64 {
        unix_millis(self.clock.now())
    }

    fn read_all(&self, deleted: bool) -> Result<Vec<Note>, AppError> {
        let (rows, tags) = self
            .db
            .read(|c| Ok((q::list_notes(c, deleted).db()?, q::list_note_tags(c).db()?)))?;
        let mut by_note: HashMap<String, Vec<Tag>> = HashMap::new();
        for t in tags {
            by_note.entry(t.note_id).or_default().push(Tag {
                id: t.tag_id,
                name: t.name,
                color: t.color,
            });
        }
        Ok(rows
            .into_iter()
            .map(|row| {
                let tags = by_note.remove(&row.id).unwrap_or_default();
                note_of(row, tags)
            })
            .collect())
    }

    /// Every note, with the start of its text only: pinned first, then the
    /// last changed.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn list(&self) -> Result<Vec<Note>, AppError> {
        self.read_all(false)
    }

    /// The notes of the trash, last deleted first.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn trash(&self) -> Result<Vec<Note>, AppError> {
        let mut notes = self.read_all(true)?;
        notes.sort_by_key(|n| std::cmp::Reverse(n.deleted_at));
        Ok(notes)
    }

    /// A note with its whole text.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn get(&self, id: &str) -> Result<Note, AppError> {
        self.db.read(|c| {
            let row = match q::get_note(c, id) {
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    return Err(AppError::new(ErrorCode::NotFound).param("note", id));
                }
                other => other.db()?,
            };
            let tags = q::list_note_tags(c)
                .db()?
                .into_iter()
                .filter(|t| t.note_id == id)
                .map(|t| Tag {
                    id: t.tag_id,
                    name: t.name,
                    color: t.color,
                })
                .collect();
            Ok(note_of(row, tags))
        })
    }

    /// The notes whose title or text has every word of `text`, whatever
    /// the case.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn search(&self, text: &str) -> Result<HashSet<String>, AppError> {
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        let notes = self.db.read(|c| q::list_note_texts(c).db())?;
        Ok(notes
            .into_iter()
            .filter(|(_, title, body)| {
                let (title, body) = (title.to_lowercase(), body.to_lowercase());
                words.iter().all(|w| title.contains(w) || body.contains(w))
            })
            .map(|(id, _, _)| id)
            .collect())
    }

    /// Creates a note and returns its identifier.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (field), database errors.
    pub fn create(&self, new: &NewNote) -> Result<String, AppError> {
        let title = clean_title(&new.title)?;
        check_body(&new.body)?;
        let now = self.now();
        let row = NoteRow {
            id: Id::new().to_string(),
            project_id: known(new.project_id.as_ref())?,
            folder_id: known(new.folder_id.as_ref())?,
            title_key: links::key(&title),
            title,
            body: new.body.clone(),
            version: 1,
            created_at: now,
            updated_at: now,
            ..NoteRow::default()
        };
        self.db.write(|tx| {
            q::put_note(tx, &row).db()?;
            write_links(tx, &row)?;
            Ok(row.id.clone())
        })
    }

    /// Writes the title and the text of a note that was read at `version`.
    ///
    /// # Errors
    ///
    /// `CONFLICT` when it was changed since by another window, without
    /// writing; `INVALID_ARGUMENT` (field), `NOT_FOUND`, database errors.
    pub fn save(&self, id: &str, title: &str, body: &str, version: i64) -> Result<Saved, AppError> {
        let title = clean_title(title)?;
        check_body(body)?;
        let now = self.now();
        self.db.write(|tx| {
            let mut row = read(tx, id)?;
            if row.deleted_at.is_some() {
                return Err(AppError::new(ErrorCode::NotFound).param("note", id));
            }
            if row.version != version {
                return Err(AppError::new(ErrorCode::Conflict).param("note", id));
            }
            write_text(tx, &mut row, title, body, false, now)?;
            Ok(Saved {
                version: row.version,
                updated_at: row.updated_at,
            })
        })
    }

    /// Writes the title and the text of a note whatever its version. The
    /// text it had is kept as a revision.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (field), `NOT_FOUND`, database errors.
    pub fn save_over(&self, id: &str, title: &str, body: &str) -> Result<Saved, AppError> {
        let title = clean_title(title)?;
        check_body(body)?;
        let now = self.now();
        self.db.write(|tx| {
            let mut row = read(tx, id)?;
            write_text(tx, &mut row, title, body, true, now)?;
            Ok(Saved {
                version: row.version,
                updated_at: row.updated_at,
            })
        })
    }

    /// Files notes elsewhere, all or none.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, database errors.
    pub fn update(&self, ids: &[String], changes: &[Change]) -> Result<(), AppError> {
        self.db.write(|tx| {
            for id in ids {
                let mut row = read(tx, id)?;
                for change in changes {
                    apply(tx, &mut row, change)?;
                }
                q::put_note(tx, &row).db()?;
            }
            Ok(())
        })
    }

    /// Puts notes in the trash.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn delete(&self, ids: &[String]) -> Result<(), AppError> {
        let now = self.now();
        self.db.write(|tx| {
            for id in ids {
                let mut row = read(tx, id)?;
                if row.deleted_at.is_none() {
                    row.deleted_at = Some(now);
                    q::put_note(tx, &row).db()?;
                }
            }
            Ok(())
        })
    }

    /// Takes notes out of the trash.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn restore(&self, ids: &[String]) -> Result<(), AppError> {
        self.db.write(|tx| {
            for id in ids {
                let mut row = read(tx, id)?;
                row.deleted_at = None;
                q::put_note(tx, &row).db()?;
            }
            Ok(())
        })
    }

    /// Empties the trash.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn empty_trash(&self) -> Result<usize, AppError> {
        self.db.write(|tx| q::purge_notes(tx, i64::MAX).db())
    }

    /// Deletes for good what has been in the trash for [`TRASH_DAYS`].
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn purge(&self) -> Result<usize, AppError> {
        let before = self.now() - TRASH_DAYS * 86_400_000;
        self.db.write(|tx| q::purge_notes(tx, before).db())
    }

    /// The earlier texts of a note, most recent first.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn revisions(&self, id: &str) -> Result<Vec<Revision>, AppError> {
        Ok(self
            .db
            .read(|c| q::list_note_revisions(c, id).db())?
            .into_iter()
            .map(|r| Revision {
                id: r.id,
                title: r.title,
                body: r.body,
                at: r.created_at,
            })
            .collect())
    }

    /// Gives a note an earlier text back. The one it had is kept as a
    /// revision.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn restore_revision(&self, revision: &str) -> Result<(), AppError> {
        let now = self.now();
        self.db.write(|tx| {
            let old = match q::get_note_revision(tx, revision) {
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    return Err(AppError::new(ErrorCode::NotFound).param("revision", revision));
                }
                other => other.db()?,
            };
            let mut row = read(tx, &old.note_id)?;
            // The title stays: the links to the note follow it.
            let title = row.title.clone();
            write_text(tx, &mut row, title, &old.body, true, now)
        })
    }

    /// The notes that link to a title.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn backlinks(&self, title: &str) -> Result<Vec<Backlink>, AppError> {
        Ok(self
            .db
            .read(|c| q::list_note_backlinks(c, &links::key(title)).db())?
            .into_iter()
            .map(|(id, title)| Backlink { id, title })
            .collect())
    }

    /// Where the links of a note lead.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn targets(&self, id: &str) -> Result<Vec<Target>, AppError> {
        Ok(self
            .db
            .read(|c| q::list_note_targets(c, id).db())?
            .into_iter()
            .map(|(title, note)| Target { title, note })
            .collect())
    }

    /// Makes the links to the title `old` lead to `new`, in every note, and
    /// returns how many notes changed.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (a title no link can hold), database errors.
    pub fn rename_links(&self, old: &str, new: &str) -> Result<usize, AppError> {
        let new = clean_title(new)?;
        if !links::linkable(&new) {
            return Err(invalid("title"));
        }
        let now = self.now();
        self.db.write(|tx| {
            let mut changed = 0;
            for (id, _) in q::list_note_backlinks(tx, &links::key(old)).db()? {
                let mut row = read(tx, &id)?;
                let Some(body) = links::rename(&row.body, old, &new) else {
                    continue;
                };
                check_body(&body)?;
                let title = row.title.clone();
                write_text(tx, &mut row, title, &body, true, now)?;
                changed += 1;
            }
            Ok(changed)
        })
    }
}
