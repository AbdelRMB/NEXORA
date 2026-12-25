//! Queries of the HTTP requests.

use rusqlite::{Connection, params};

/// A request of a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestRow {
    /// Its id.
    pub id: String,
    /// Its project.
    pub project_id: String,
    /// Its folder; empty: none.
    pub folder: String,
    /// Its name.
    pub name: String,
    /// Its method.
    pub method: String,
    /// Its address.
    pub url: String,
    /// Its headers, one a line.
    pub headers: String,
    /// Its body.
    pub body: String,
    /// Unix milliseconds.
    pub created_at: i64,
    /// Unix milliseconds.
    pub updated_at: i64,
}

// The ids are in the order they were made.
const LIST_REQUESTS: &str = r"SELECT id, project_id, folder, name, method, url, headers, body, created_at, updated_at
FROM http_requests WHERE project_id = ? ORDER BY folder COLLATE NOCASE, folder, id";

/// The requests of a project, by folder.
///
/// # Errors
///
/// SQLite errors.
pub fn list_requests(conn: &Connection, project_id: &str) -> rusqlite::Result<Vec<RequestRow>> {
    let mut stmt = conn.prepare_cached(LIST_REQUESTS)?;
    stmt.query_map([project_id], |r| {
        Ok(RequestRow {
            id: r.get(0)?,
            project_id: r.get(1)?,
            folder: r.get(2)?,
            name: r.get(3)?,
            method: r.get(4)?,
            url: r.get(5)?,
            headers: r.get(6)?,
            body: r.get(7)?,
            created_at: r.get(8)?,
            updated_at: r.get(9)?,
        })
    })?
    .collect()
}

const INSERT_REQUEST: &str = r"INSERT INTO http_requests
    (id, project_id, folder, name, method, url, headers, body, created_at, updated_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";

/// Adds a request.
///
/// # Errors
///
/// SQLite errors.
pub fn insert_request(conn: &Connection, row: &RequestRow) -> rusqlite::Result<()> {
    conn.prepare_cached(INSERT_REQUEST)?.execute(params![
        row.id,
        row.project_id,
        row.folder,
        row.name,
        row.method,
        row.url,
        row.headers,
        row.body,
        row.created_at,
        row.updated_at
    ])?;
    Ok(())
}

const UPDATE_REQUEST: &str = r"UPDATE http_requests
SET folder = ?, name = ?, method = ?, url = ?, headers = ?, body = ?, updated_at = ?
WHERE id = ?";

/// Writes a request again; its project and its creation stay. Gives how many
/// were changed.
///
/// # Errors
///
/// SQLite errors.
pub fn update_request(conn: &Connection, row: &RequestRow) -> rusqlite::Result<usize> {
    conn.prepare_cached(UPDATE_REQUEST)?.execute(params![
        row.folder,
        row.name,
        row.method,
        row.url,
        row.headers,
        row.body,
        row.updated_at,
        row.id
    ])
}

const DELETE_REQUEST: &str = r"DELETE FROM http_requests WHERE id = ?";

/// Removes a request.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_request(conn: &Connection, id: &str) -> rusqlite::Result<usize> {
    conn.prepare_cached(DELETE_REQUEST)?.execute([id])
}

/// Every query, by name.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("ListRequests", LIST_REQUESTS),
    ("InsertRequest", INSERT_REQUEST),
    ("UpdateRequest", UPDATE_REQUEST),
    ("DeleteRequest", DELETE_REQUEST),
];
