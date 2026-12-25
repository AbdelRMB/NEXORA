//! Queries of the `notes` domain.

use rusqlite::{Connection, Row, params};

/// A row of `notes`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoteRow {
    pub id: String,
    pub project_id: Option<String>,
    pub folder_id: Option<String>,
    pub title: String,
    pub title_key: String,
    pub body: String,
    pub version: i64,
    pub is_favorite: bool,
    pub is_pinned: bool,
    pub deleted_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A row of `note_folders`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoteFolderRow {
    pub id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub created_at: i64,
}

/// A row of `note_revisions`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoteRevisionRow {
    pub id: String,
    pub note_id: String,
    pub title: String,
    pub body: String,
    pub created_at: i64,
}

/// A tag of a note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteTagRow {
    pub note_id: String,
    pub tag_id: String,
    pub name: String,
    pub color: String,
}

fn note(r: &Row<'_>) -> rusqlite::Result<NoteRow> {
    Ok(NoteRow {
        id: r.get(0)?,
        project_id: r.get(1)?,
        folder_id: r.get(2)?,
        title: r.get(3)?,
        title_key: r.get(4)?,
        body: r.get(5)?,
        version: r.get(6)?,
        is_favorite: r.get(7)?,
        is_pinned: r.get(8)?,
        deleted_at: r.get(9)?,
        created_at: r.get(10)?,
        updated_at: r.get(11)?,
    })
}

fn revision(r: &Row<'_>) -> rusqlite::Result<NoteRevisionRow> {
    Ok(NoteRevisionRow {
        id: r.get(0)?,
        note_id: r.get(1)?,
        title: r.get(2)?,
        body: r.get(3)?,
        created_at: r.get(4)?,
    })
}

const LIST_NOTES: &str = r"SELECT id, project_id, folder_id, title, title_key, substr(body, 1, 400), version, is_favorite, is_pinned, deleted_at, created_at, updated_at FROM notes
WHERE (deleted_at IS NOT NULL) = ? ORDER BY is_pinned DESC, updated_at DESC, id";

/// Every note, or every note of the trash, with the start of its text only.
///
/// # Errors
///
/// SQLite errors.
pub fn list_notes(conn: &Connection, deleted: bool) -> rusqlite::Result<Vec<NoteRow>> {
    let mut stmt = conn.prepare_cached(LIST_NOTES)?;
    stmt.query_map(params![i64::from(deleted)], note)?.collect()
}

const GET_NOTE: &str = r"SELECT id, project_id, folder_id, title, title_key, body, version, is_favorite, is_pinned, deleted_at, created_at, updated_at FROM notes WHERE id = ?";

/// A note, in the trash or not.
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` for an unknown one.
pub fn get_note(conn: &Connection, id: &str) -> rusqlite::Result<NoteRow> {
    let mut stmt = conn.prepare_cached(GET_NOTE)?;
    stmt.query_row(params![id], note)
}

const LIST_NOTE_TEXTS: &str = r"SELECT id, title, body FROM notes WHERE deleted_at IS NULL";

/// Identifier, title and text of every note.
///
/// # Errors
///
/// SQLite errors.
pub fn list_note_texts(conn: &Connection) -> rusqlite::Result<Vec<(String, String, String)>> {
    let mut stmt = conn.prepare_cached(LIST_NOTE_TEXTS)?;
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect()
}

const PUT_NOTE: &str = r"INSERT INTO notes (id, project_id, folder_id, title, title_key, body, version, is_favorite, is_pinned, deleted_at, created_at, updated_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT (id) DO UPDATE SET project_id = excluded.project_id, folder_id = excluded.folder_id, title = excluded.title,
    title_key = excluded.title_key, body = excluded.body, version = excluded.version, is_favorite = excluded.is_favorite,
    is_pinned = excluded.is_pinned, deleted_at = excluded.deleted_at, updated_at = excluded.updated_at";

/// Creates a note, or writes it again.
///
/// # Errors
///
/// SQLite errors.
pub fn put_note(conn: &Connection, n: &NoteRow) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(PUT_NOTE)?;
    stmt.execute(params![
        n.id,
        n.project_id,
        n.folder_id,
        n.title,
        n.title_key,
        n.body,
        n.version,
        n.is_favorite,
        n.is_pinned,
        n.deleted_at,
        n.created_at,
        n.updated_at
    ])?;
    Ok(())
}

const PURGE_NOTES: &str = r"DELETE FROM notes WHERE deleted_at IS NOT NULL AND deleted_at <= ?";

/// Deletes for good the notes put in the trash by `before`.
///
/// # Errors
///
/// SQLite errors.
pub fn purge_notes(conn: &Connection, before: i64) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(PURGE_NOTES)?;
    stmt.execute(params![before])
}

const LIST_NOTE_TAGS: &str = r"SELECT nt.note_id, t.id, t.name, COALESCE(t.color, '') FROM note_tags nt JOIN tags t ON t.id = nt.tag_id
ORDER BY t.name COLLATE NOCASE";

/// The tags of every note.
///
/// # Errors
///
/// SQLite errors.
pub fn list_note_tags(conn: &Connection) -> rusqlite::Result<Vec<NoteTagRow>> {
    let mut stmt = conn.prepare_cached(LIST_NOTE_TAGS)?;
    stmt.query_map([], |r| {
        Ok(NoteTagRow {
            note_id: r.get(0)?,
            tag_id: r.get(1)?,
            name: r.get(2)?,
            color: r.get(3)?,
        })
    })?
    .collect()
}

const CLEAR_NOTE_TAGS: &str = r"DELETE FROM note_tags WHERE note_id = ?";

/// Removes the tags of a note.
///
/// # Errors
///
/// SQLite errors.
pub fn clear_note_tags(conn: &Connection, note: &str) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(CLEAR_NOTE_TAGS)?;
    stmt.execute(params![note])
}

const ADD_NOTE_TAG: &str = r"INSERT OR IGNORE INTO note_tags (note_id, tag_id) VALUES (?, ?)";

/// Adds a tag to a note.
///
/// # Errors
///
/// SQLite errors.
pub fn add_note_tag(conn: &Connection, note: &str, tag: &str) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(ADD_NOTE_TAG)?;
    stmt.execute(params![note, tag])
}

const LIST_NOTE_FOLDERS: &str =
    r"SELECT id, parent_id, name, created_at FROM note_folders ORDER BY name COLLATE NOCASE, id";

/// Every folder, by name.
///
/// # Errors
///
/// SQLite errors.
pub fn list_note_folders(conn: &Connection) -> rusqlite::Result<Vec<NoteFolderRow>> {
    let mut stmt = conn.prepare_cached(LIST_NOTE_FOLDERS)?;
    stmt.query_map([], |r| {
        Ok(NoteFolderRow {
            id: r.get(0)?,
            parent_id: r.get(1)?,
            name: r.get(2)?,
            created_at: r.get(3)?,
        })
    })?
    .collect()
}

const PUT_NOTE_FOLDER: &str = r"INSERT INTO note_folders (id, parent_id, name, created_at) VALUES (?, ?, ?, ?)
ON CONFLICT (id) DO UPDATE SET parent_id = excluded.parent_id, name = excluded.name";

/// Creates a folder, or writes it again.
///
/// # Errors
///
/// SQLite errors.
pub fn put_note_folder(conn: &Connection, f: &NoteFolderRow) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(PUT_NOTE_FOLDER)?;
    stmt.execute(params![f.id, f.parent_id, f.name, f.created_at])
}

const DELETE_NOTE_FOLDER: &str = r"DELETE FROM note_folders WHERE id = ?";

/// Deletes a folder and those inside; their notes go to the root.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_note_folder(conn: &Connection, id: &str) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(DELETE_NOTE_FOLDER)?;
    stmt.execute(params![id])
}

const TRASH_NOTES_OF_FOLDER: &str =
    r"UPDATE notes SET deleted_at = ? WHERE folder_id = ? AND deleted_at IS NULL";

/// Puts the notes of a folder in the trash.
///
/// # Errors
///
/// SQLite errors.
pub fn trash_notes_of_folder(conn: &Connection, folder: &str, now: i64) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(TRASH_NOTES_OF_FOLDER)?;
    stmt.execute(params![now, folder])
}

const INSERT_NOTE_REVISION: &str =
    r"INSERT INTO note_revisions (id, note_id, title, body, created_at) VALUES (?, ?, ?, ?, ?)";

/// Keeps a revision.
///
/// # Errors
///
/// SQLite errors.
pub fn insert_note_revision(conn: &Connection, r: &NoteRevisionRow) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(INSERT_NOTE_REVISION)?;
    stmt.execute(params![r.id, r.note_id, r.title, r.body, r.created_at])
}

const LIST_NOTE_REVISIONS: &str = r"SELECT id, note_id, title, body, created_at FROM note_revisions WHERE note_id = ? ORDER BY created_at DESC, id DESC";

/// The revisions of a note, most recent first.
///
/// # Errors
///
/// SQLite errors.
pub fn list_note_revisions(conn: &Connection, note: &str) -> rusqlite::Result<Vec<NoteRevisionRow>> {
    let mut stmt = conn.prepare_cached(LIST_NOTE_REVISIONS)?;
    stmt.query_map(params![note], revision)?.collect()
}

const GET_NOTE_REVISION: &str =
    r"SELECT id, note_id, title, body, created_at FROM note_revisions WHERE id = ?";

/// A revision.
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` for an unknown one.
pub fn get_note_revision(conn: &Connection, id: &str) -> rusqlite::Result<NoteRevisionRow> {
    let mut stmt = conn.prepare_cached(GET_NOTE_REVISION)?;
    stmt.query_row(params![id], revision)
}

const LAST_NOTE_REVISION: &str = r"SELECT MAX(created_at) FROM note_revisions WHERE note_id = ?";

/// When the last revision of a note was kept.
///
/// # Errors
///
/// SQLite errors.
pub fn last_note_revision(conn: &Connection, note: &str) -> rusqlite::Result<Option<i64>> {
    let mut stmt = conn.prepare_cached(LAST_NOTE_REVISION)?;
    stmt.query_row(params![note], |r| r.get(0))
}

const TRIM_NOTE_REVISIONS: &str = r"DELETE FROM note_revisions WHERE note_id = ?1 AND id NOT IN (
    SELECT id FROM note_revisions WHERE note_id = ?1 ORDER BY created_at DESC, id DESC LIMIT ?2)";

/// Keeps the last `keep` revisions of a note.
///
/// # Errors
///
/// SQLite errors.
pub fn trim_note_revisions(conn: &Connection, note: &str, keep: i64) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(TRIM_NOTE_REVISIONS)?;
    stmt.execute(params![note, keep])
}

const CLEAR_NOTE_LINKS: &str = r"DELETE FROM note_links WHERE source_id = ?";

/// Forgets the links of a note.
///
/// # Errors
///
/// SQLite errors.
pub fn clear_note_links(conn: &Connection, note: &str) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(CLEAR_NOTE_LINKS)?;
    stmt.execute(params![note])
}

const ADD_NOTE_LINK: &str =
    r"INSERT OR IGNORE INTO note_links (source_id, target_key, target_title) VALUES (?, ?, ?)";

/// Keeps a link of a note.
///
/// # Errors
///
/// SQLite errors.
pub fn add_note_link(conn: &Connection, note: &str, key: &str, title: &str) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(ADD_NOTE_LINK)?;
    stmt.execute(params![note, key, title])
}

const LIST_NOTE_BACKLINKS: &str = r"SELECT n.id, n.title FROM note_links l JOIN notes n ON n.id = l.source_id
WHERE l.target_key = ? AND n.deleted_at IS NULL ORDER BY n.title_key, n.id";

/// Identifier and title of the notes that link to a title.
///
/// # Errors
///
/// SQLite errors.
pub fn list_note_backlinks(conn: &Connection, key: &str) -> rusqlite::Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare_cached(LIST_NOTE_BACKLINKS)?;
    stmt.query_map(params![key], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect()
}

const LIST_NOTE_TARGETS: &str = r"SELECT l.target_title, (SELECT n.id FROM notes n WHERE n.title_key = l.target_key AND n.deleted_at IS NULL
    ORDER BY n.created_at, n.id LIMIT 1)
FROM note_links l WHERE l.source_id = ? ORDER BY l.target_key";

/// The links of a note: title as written, and the note it leads to.
///
/// # Errors
///
/// SQLite errors.
pub fn list_note_targets(conn: &Connection, note: &str) -> rusqlite::Result<Vec<(String, Option<String>)>> {
    let mut stmt = conn.prepare_cached(LIST_NOTE_TARGETS)?;
    stmt.query_map(params![note], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect()
}

const MOVE_TAG_NOTES: &str =
    r"INSERT OR IGNORE INTO note_tags (note_id, tag_id) SELECT note_id, ? FROM note_tags WHERE tag_id = ?";

/// Gives the tag `target` to the notes of the tag `source`.
///
/// # Errors
///
/// SQLite errors.
pub fn move_tag_notes(conn: &Connection, target: &str, source: &str) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(MOVE_TAG_NOTES)?;
    stmt.execute(params![target, source])
}

const DELETE_NOTE: &str = r"DELETE FROM notes WHERE id = ?";

/// Deletes a note for good.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_note(conn: &Connection, id: &str) -> rusqlite::Result<usize> {
    conn.prepare_cached(DELETE_NOTE)?.execute(params![id])
}

const NOTE_FOLDER_IN_USE: &str = r"SELECT EXISTS (SELECT 1 FROM notes WHERE folder_id = ?1) OR EXISTS (SELECT 1 FROM note_folders WHERE parent_id = ?1)";

/// Whether a folder holds a note or a folder.
///
/// # Errors
///
/// SQLite errors.
pub fn note_folder_in_use(conn: &Connection, id: &str) -> rusqlite::Result<bool> {
    conn.prepare_cached(NOTE_FOLDER_IN_USE)?
        .query_row(params![id], |r| r.get(0))
}

/// Every query of the file, for the test that prepares them.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("ListNotes", LIST_NOTES),
    ("GetNote", GET_NOTE),
    ("ListNoteTexts", LIST_NOTE_TEXTS),
    ("PutNote", PUT_NOTE),
    ("PurgeNotes", PURGE_NOTES),
    ("ListNoteTags", LIST_NOTE_TAGS),
    ("ClearNoteTags", CLEAR_NOTE_TAGS),
    ("AddNoteTag", ADD_NOTE_TAG),
    ("ListNoteFolders", LIST_NOTE_FOLDERS),
    ("PutNoteFolder", PUT_NOTE_FOLDER),
    ("DeleteNoteFolder", DELETE_NOTE_FOLDER),
    ("TrashNotesOfFolder", TRASH_NOTES_OF_FOLDER),
    ("InsertNoteRevision", INSERT_NOTE_REVISION),
    ("ListNoteRevisions", LIST_NOTE_REVISIONS),
    ("GetNoteRevision", GET_NOTE_REVISION),
    ("LastNoteRevision", LAST_NOTE_REVISION),
    ("TrimNoteRevisions", TRIM_NOTE_REVISIONS),
    ("ClearNoteLinks", CLEAR_NOTE_LINKS),
    ("AddNoteLink", ADD_NOTE_LINK),
    ("ListNoteBacklinks", LIST_NOTE_BACKLINKS),
    ("ListNoteTargets", LIST_NOTE_TARGETS),
    ("MoveTagNotes", MOVE_TAG_NOTES),
    ("DeleteNote", DELETE_NOTE),
    ("NoteFolderInUse", NOTE_FOLDER_IN_USE),
];
