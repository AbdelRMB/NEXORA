//! Queries of the `files` domain.

use rusqlite::{Connection, params};

const LIST_FILE_FAVORITES: &str = r"SELECT relative_path FROM file_favorites WHERE project_id = ?
ORDER BY relative_path COLLATE NOCASE, relative_path";

/// The favourite files of a project, by path.
///
/// # Errors
///
/// SQLite errors.
pub fn list_file_favorites(conn: &Connection, project_id: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(LIST_FILE_FAVORITES)?;
    stmt.query_map(params![project_id], |r| r.get(0))?.collect()
}

const ADD_FILE_FAVORITE: &str = r"INSERT INTO file_favorites (project_id, relative_path, created_at) VALUES (?, ?, ?)
ON CONFLICT (project_id, relative_path) DO NOTHING";

/// Adds a favourite file.
///
/// # Errors
///
/// SQLite errors.
pub fn add_file_favorite(
    conn: &Connection,
    project_id: &str,
    relative_path: &str,
    created_at: i64,
) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(ADD_FILE_FAVORITE)?;
    stmt.execute(params![project_id, relative_path, created_at])
}

const DELETE_FILE_FAVORITE: &str = r"DELETE FROM file_favorites WHERE project_id = ? AND relative_path = ?";

/// Removes a favourite file.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_file_favorite(
    conn: &Connection,
    project_id: &str,
    relative_path: &str,
) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(DELETE_FILE_FAVORITE)?;
    stmt.execute(params![project_id, relative_path])
}

/// The queries of this module, by name.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("ListFileFavorites", LIST_FILE_FAVORITES),
    ("AddFileFavorite", ADD_FILE_FAVORITE),
    ("DeleteFileFavorite", DELETE_FILE_FAVORITE),
];
