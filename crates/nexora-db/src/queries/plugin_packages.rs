//! Queries of the extensions the user added.

use rusqlite::{Connection, OptionalExtension, params};

const LIST_PLUGIN_PACKAGES: &str = r"SELECT plugin_id, file FROM plugin_packages ORDER BY plugin_id";

/// Every extension added, with its file.
///
/// # Errors
///
/// SQLite errors.
pub fn list_plugin_packages(conn: &Connection) -> rusqlite::Result<Vec<(String, Vec<u8>)>> {
    let mut stmt = conn.prepare_cached(LIST_PLUGIN_PACKAGES)?;
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
}

const LIST_PLUGIN_PACKAGE_IDS: &str = r"SELECT plugin_id FROM plugin_packages ORDER BY plugin_id";

/// The identifiers of the extensions added.
///
/// # Errors
///
/// SQLite errors.
pub fn list_plugin_package_ids(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(LIST_PLUGIN_PACKAGE_IDS)?;
    stmt.query_map([], |r| r.get(0))?.collect()
}

const SET_PLUGIN_PACKAGE: &str = r"INSERT INTO plugin_packages (plugin_id, file, installed_at) VALUES (?, ?, ?)
ON CONFLICT (plugin_id) DO UPDATE SET file = excluded.file, installed_at = excluded.installed_at";

/// Writes the file of an extension.
///
/// # Errors
///
/// SQLite errors.
pub fn set_plugin_package(
    conn: &Connection,
    plugin_id: &str,
    file: &[u8],
    installed_at: i64,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_PLUGIN_PACKAGE)?;
    stmt.execute(params![plugin_id, file, installed_at])?;
    Ok(())
}

fn delete(conn: &Connection, query: &str, plugin_id: &str) -> rusqlite::Result<()> {
    conn.prepare_cached(query)?.execute([plugin_id])?;
    Ok(())
}

const DELETE_PLUGIN_PACKAGE: &str = r"DELETE FROM plugin_packages WHERE plugin_id = ?";

/// Deletes the file of an extension.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_plugin_package(conn: &Connection, plugin_id: &str) -> rusqlite::Result<()> {
    delete(conn, DELETE_PLUGIN_PACKAGE, plugin_id)
}

const CLEAR_PLUGIN_STORAGE: &str = r"DELETE FROM plugin_storage WHERE plugin_id = ?";

/// Deletes all that an extension keeps.
///
/// # Errors
///
/// SQLite errors.
pub fn clear_plugin_storage(conn: &Connection, plugin_id: &str) -> rusqlite::Result<()> {
    delete(conn, CLEAR_PLUGIN_STORAGE, plugin_id)
}

const DELETE_PLUGIN_CONFIGURATION: &str = r"DELETE FROM plugin_configurations WHERE plugin_id = ?";

/// Deletes the state and the permissions of an extension.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_plugin_configuration(conn: &Connection, plugin_id: &str) -> rusqlite::Result<()> {
    delete(conn, DELETE_PLUGIN_CONFIGURATION, plugin_id)
}

const DELETE_PLUGIN_EVENTS: &str = r"DELETE FROM plugin_events WHERE plugin_id = ?";

/// Deletes the journal of an extension.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_plugin_events(conn: &Connection, plugin_id: &str) -> rusqlite::Result<()> {
    delete(conn, DELETE_PLUGIN_EVENTS, plugin_id)
}

const LIST_PLUGIN_KEYS: &str = r"SELECT key FROM plugin_storage WHERE plugin_id = ? ORDER BY key";

/// The names an extension keeps something under.
///
/// # Errors
///
/// SQLite errors.
pub fn list_plugin_keys(conn: &Connection, plugin_id: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(LIST_PLUGIN_KEYS)?;
    stmt.query_map([plugin_id], |r| r.get(0))?.collect()
}

const GET_PLUGIN_VALUE: &str = r"SELECT value FROM plugin_storage WHERE plugin_id = ? AND key = ?";

/// What an extension keeps under a name.
///
/// # Errors
///
/// SQLite errors.
pub fn get_plugin_value(conn: &Connection, plugin_id: &str, key: &str) -> rusqlite::Result<Option<String>> {
    let mut stmt = conn.prepare_cached(GET_PLUGIN_VALUE)?;
    stmt.query_row([plugin_id, key], |r| r.get(0)).optional()
}

const SET_PLUGIN_VALUE: &str = r"INSERT INTO plugin_storage (plugin_id, key, value) VALUES (?, ?, ?)";

/// Keeps a value under a name that holds nothing.
///
/// # Errors
///
/// SQLite errors.
pub fn set_plugin_value(conn: &Connection, plugin_id: &str, key: &str, value: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_PLUGIN_VALUE)?;
    stmt.execute([plugin_id, key, value])?;
    Ok(())
}

const DELETE_PLUGIN_VALUE: &str = r"DELETE FROM plugin_storage WHERE plugin_id = ? AND key = ?";

/// Forgets what an extension keeps under a name.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_plugin_value(conn: &Connection, plugin_id: &str, key: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(DELETE_PLUGIN_VALUE)?;
    stmt.execute([plugin_id, key])?;
    Ok(())
}

const PLUGIN_STORAGE_SIZE: &str = r"SELECT COUNT(*),
    COALESCE(SUM(OCTET_LENGTH(key) + OCTET_LENGTH(value)), 0)
FROM plugin_storage WHERE plugin_id = ?";

/// How many values an extension keeps, and their size in bytes.
///
/// # Errors
///
/// SQLite errors.
pub fn plugin_storage_size(conn: &Connection, plugin_id: &str) -> rusqlite::Result<(i64, i64)> {
    let mut stmt = conn.prepare_cached(PLUGIN_STORAGE_SIZE)?;
    stmt.query_row([plugin_id], |r| Ok((r.get(0)?, r.get(1)?)))
}

#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("ListPluginPackages", LIST_PLUGIN_PACKAGES),
    ("ListPluginPackageIds", LIST_PLUGIN_PACKAGE_IDS),
    ("SetPluginPackage", SET_PLUGIN_PACKAGE),
    ("DeletePluginPackage", DELETE_PLUGIN_PACKAGE),
    ("ClearPluginStorage", CLEAR_PLUGIN_STORAGE),
    ("DeletePluginConfiguration", DELETE_PLUGIN_CONFIGURATION),
    ("DeletePluginEvents", DELETE_PLUGIN_EVENTS),
    ("ListPluginKeys", LIST_PLUGIN_KEYS),
    ("GetPluginValue", GET_PLUGIN_VALUE),
    ("SetPluginValue", SET_PLUGIN_VALUE),
    ("DeletePluginValue", DELETE_PLUGIN_VALUE),
    ("PluginStorageSize", PLUGIN_STORAGE_SIZE),
];
