//! Queries of `internal/db/queries/app_meta.sql`, ported from the Go version.

use rusqlite::Connection;

const GET_META: &str = r"SELECT value FROM app_meta WHERE key = ?";

/// `GetMeta` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn get_meta(conn: &Connection, key: &str) -> rusqlite::Result<String> {
    let mut stmt = conn.prepare_cached(GET_META)?;
    stmt.query_row(rusqlite::params![key], |r| r.get(0))
}

/// Parameters of [`set_meta`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetMetaParams {
    pub key: String,
    pub value: String,
}

const SET_META: &str = r"INSERT INTO app_meta (key, value) VALUES (?, ?)
ON CONFLICT (key) DO UPDATE SET
    value = excluded.value,
    updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')";

/// `SetMeta` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_meta(conn: &Connection, arg: &SetMetaParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_META)?;
    stmt.execute(rusqlite::params![arg.key, arg.value])?;
    Ok(())
}

/// Every query of the file, for the test that prepares them.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[("GetMeta", GET_META), ("SetMeta", SET_META)];
