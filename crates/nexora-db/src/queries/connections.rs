//! Queries of the connections to databases.

use rusqlite::{Connection, params};

/// A connection to a database of the user. Its password is in the vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionRow {
    /// Its id.
    pub id: String,
    /// The name the user gives it.
    pub name: String,
    /// `sqlite`, `postgres` or `mysql`.
    pub kind: String,
    /// Its server; empty for a file.
    pub host: String,
    /// Its port; zero for a file.
    pub port: i64,
    /// Its name on the server, or its file.
    pub database: String,
    /// The user of the server.
    pub username: String,
    /// Encrypted.
    pub tls: bool,
    /// Queries may change the data.
    pub writable: bool,
    /// Unix milliseconds.
    pub created_at: i64,
    /// Unix milliseconds.
    pub updated_at: i64,
}

const LIST_CONNECTIONS: &str = r"SELECT id, name, kind, host, port, database, username, tls, writable, created_at, updated_at
FROM database_connections ORDER BY name COLLATE NOCASE, id";

/// Every connection, by name.
///
/// # Errors
///
/// SQLite errors.
pub fn list_connections(conn: &Connection) -> rusqlite::Result<Vec<ConnectionRow>> {
    let mut stmt = conn.prepare_cached(LIST_CONNECTIONS)?;
    stmt.query_map([], |r| {
        Ok(ConnectionRow {
            id: r.get(0)?,
            name: r.get(1)?,
            kind: r.get(2)?,
            host: r.get(3)?,
            port: r.get(4)?,
            database: r.get(5)?,
            username: r.get(6)?,
            tls: r.get(7)?,
            writable: r.get(8)?,
            created_at: r.get(9)?,
            updated_at: r.get(10)?,
        })
    })?
    .collect()
}

const INSERT_CONNECTION: &str = r"INSERT INTO database_connections
    (id, name, kind, host, port, database, username, tls, writable, created_at, updated_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";

/// Adds a connection.
///
/// # Errors
///
/// SQLite errors.
pub fn insert_connection(conn: &Connection, row: &ConnectionRow) -> rusqlite::Result<()> {
    conn.prepare_cached(INSERT_CONNECTION)?.execute(params![
        row.id,
        row.name,
        row.kind,
        row.host,
        row.port,
        row.database,
        row.username,
        row.tls,
        row.writable,
        row.created_at,
        row.updated_at
    ])?;
    Ok(())
}

const UPDATE_CONNECTION: &str = r"UPDATE database_connections
SET name = ?, kind = ?, host = ?, port = ?, database = ?, username = ?, tls = ?, writable = ?, updated_at = ?
WHERE id = ?";

/// Writes a connection again; its creation stays. Gives how many were
/// changed.
///
/// # Errors
///
/// SQLite errors.
pub fn update_connection(conn: &Connection, row: &ConnectionRow) -> rusqlite::Result<usize> {
    conn.prepare_cached(UPDATE_CONNECTION)?.execute(params![
        row.name,
        row.kind,
        row.host,
        row.port,
        row.database,
        row.username,
        row.tls,
        row.writable,
        row.updated_at,
        row.id
    ])
}

const DELETE_CONNECTION: &str = r"DELETE FROM database_connections WHERE id = ?";

/// Removes a connection.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_connection(conn: &Connection, id: &str) -> rusqlite::Result<usize> {
    conn.prepare_cached(DELETE_CONNECTION)?.execute([id])
}

/// Every query, by name.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("ListConnections", LIST_CONNECTIONS),
    ("InsertConnection", INSERT_CONNECTION),
    ("UpdateConnection", UPDATE_CONNECTION),
    ("DeleteConnection", DELETE_CONNECTION),
];
