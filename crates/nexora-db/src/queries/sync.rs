//! Queries of `sync.sql`: the folders shared with other computers.

use rusqlite::{Connection, params};

/// A row of `sync_spaces`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncSpaceRow {
    pub id: String,
    pub role: String,
    pub name: String,
    pub folder: String,
    pub device: String,
    pub synced_at: i64,
    pub is_unwritten: bool,
    pub created_at: i64,
}

/// A row of `sync_records`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncRecordRow {
    pub kind: String,
    pub id: String,
    pub at: i64,
    pub data: Option<String>,
    pub seen: Option<String>,
    pub is_seen: bool,
    pub unplaced: String,
}

const LIST_SYNC_SPACES: &str = r"SELECT id, role, name, folder, device, synced_at, is_unwritten, created_at
FROM sync_spaces ORDER BY role, name COLLATE NOCASE, id";

/// The spaces: that of the user, then the teams by name.
///
/// # Errors
///
/// SQLite errors.
pub fn list_sync_spaces(conn: &Connection) -> rusqlite::Result<Vec<SyncSpaceRow>> {
    let mut stmt = conn.prepare_cached(LIST_SYNC_SPACES)?;
    stmt.query_map([], |r| {
        Ok(SyncSpaceRow {
            id: r.get(0)?,
            role: r.get(1)?,
            name: r.get(2)?,
            folder: r.get(3)?,
            device: r.get(4)?,
            synced_at: r.get(5)?,
            is_unwritten: r.get(6)?,
            created_at: r.get(7)?,
        })
    })?
    .collect()
}

const INSERT_SYNC_SPACE: &str = r"INSERT INTO sync_spaces (id, role, name, folder, device, synced_at, is_unwritten, created_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?)";

/// Adds a space.
///
/// # Errors
///
/// SQLite errors.
pub fn insert_sync_space(conn: &Connection, s: &SyncSpaceRow) -> rusqlite::Result<()> {
    conn.prepare_cached(INSERT_SYNC_SPACE)?.execute(params![
        s.id,
        s.role,
        s.name,
        s.folder,
        s.device,
        s.synced_at,
        s.is_unwritten,
        s.created_at
    ])?;
    Ok(())
}

const DELETE_SYNC_SPACE: &str = r"DELETE FROM sync_spaces WHERE id = ?";

/// Removes a space and what was known in it.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_sync_space(conn: &Connection, id: &str) -> rusqlite::Result<()> {
    conn.prepare_cached(DELETE_SYNC_SPACE)?.execute(params![id])?;
    Ok(())
}

const SET_SYNC_SPACE_TIME: &str = r"UPDATE sync_spaces SET synced_at = ? WHERE id = ?";

/// A synchronization went well.
///
/// # Errors
///
/// SQLite errors.
pub fn set_sync_space_time(conn: &Connection, id: &str, now: i64) -> rusqlite::Result<()> {
    conn.prepare_cached(SET_SYNC_SPACE_TIME)?
        .execute(params![now, id])?;
    Ok(())
}

const SET_SYNC_SPACE_UNWRITTEN: &str = r"UPDATE sync_spaces SET is_unwritten = ? WHERE id = ?";

/// Whether the file of this computer is behind what is known.
///
/// # Errors
///
/// SQLite errors.
pub fn set_sync_space_unwritten(conn: &Connection, id: &str, on: bool) -> rusqlite::Result<()> {
    conn.prepare_cached(SET_SYNC_SPACE_UNWRITTEN)?
        .execute(params![on, id])?;
    Ok(())
}

const LIST_SYNC_RECORDS: &str =
    r"SELECT kind, id, at, data, seen, is_seen, unplaced FROM sync_records WHERE space_id = ?";

/// Everything known in a space.
///
/// # Errors
///
/// SQLite errors.
pub fn list_sync_records(conn: &Connection, space: &str) -> rusqlite::Result<Vec<SyncRecordRow>> {
    let mut stmt = conn.prepare_cached(LIST_SYNC_RECORDS)?;
    stmt.query_map(params![space], |r| {
        Ok(SyncRecordRow {
            kind: r.get(0)?,
            id: r.get(1)?,
            at: r.get(2)?,
            data: r.get(3)?,
            seen: r.get(4)?,
            is_seen: r.get(5)?,
            unplaced: r.get(6)?,
        })
    })?
    .collect()
}

const UPSERT_SYNC_RECORD: &str = r"INSERT INTO sync_records (space_id, kind, id, at, data, seen, is_seen, unplaced)
VALUES (?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT (space_id, kind, id) DO UPDATE SET
    at = excluded.at,
    data = excluded.data,
    seen = excluded.seen,
    is_seen = excluded.is_seen,
    unplaced = excluded.unplaced";

/// Writes the last change known of a thing.
///
/// # Errors
///
/// SQLite errors.
pub fn upsert_sync_record(conn: &Connection, space: &str, r: &SyncRecordRow) -> rusqlite::Result<()> {
    conn.prepare_cached(UPSERT_SYNC_RECORD)?.execute(params![
        space, r.kind, r.id, r.at, r.data, r.seen, r.is_seen, r.unplaced
    ])?;
    Ok(())
}

const DELETE_SYNC_RECORD: &str = r"DELETE FROM sync_records WHERE space_id = ? AND kind = ? AND id = ?";

/// Forgets a thing.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_sync_record(conn: &Connection, space: &str, kind: &str, id: &str) -> rusqlite::Result<()> {
    conn.prepare_cached(DELETE_SYNC_RECORD)?
        .execute(params![space, kind, id])?;
    Ok(())
}

const LIST_SYNC_SPACES_OF: &str = r"SELECT r.space_id FROM sync_records r JOIN sync_spaces s ON s.id = r.space_id
WHERE r.kind = ? AND r.id = ? AND r.data IS NOT NULL AND s.role = 'team'";

/// The teams a thing is shared with.
///
/// # Errors
///
/// SQLite errors.
pub fn list_sync_spaces_of(conn: &Connection, kind: &str, id: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(LIST_SYNC_SPACES_OF)?;
    stmt.query_map(params![kind, id], |r| r.get(0))?.collect()
}

/// Every query of the file, for the test that prepares them.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("ListSyncSpaces", LIST_SYNC_SPACES),
    ("InsertSyncSpace", INSERT_SYNC_SPACE),
    ("DeleteSyncSpace", DELETE_SYNC_SPACE),
    ("SetSyncSpaceTime", SET_SYNC_SPACE_TIME),
    ("SetSyncSpaceUnwritten", SET_SYNC_SPACE_UNWRITTEN),
    ("ListSyncRecords", LIST_SYNC_RECORDS),
    ("UpsertSyncRecord", UPSERT_SYNC_RECORD),
    ("DeleteSyncRecord", DELETE_SYNC_RECORD),
    ("ListSyncSpacesOf", LIST_SYNC_SPACES_OF),
];
