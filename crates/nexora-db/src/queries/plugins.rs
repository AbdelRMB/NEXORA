//! Queries of the extensions.

use rusqlite::{Connection, params};

/// The state an extension was left in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginConfigurationRow {
    /// The extension.
    pub plugin_id: String,
    /// `enabled`, `disabled` or `failed`.
    pub state: String,
    /// JSON list of the permissions given.
    pub permissions: String,
    /// Unix milliseconds.
    pub updated_at: i64,
}

/// Something that happened to an extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginEventRow {
    /// What happened.
    pub kind: String,
    /// The permission or the code of the error.
    pub detail: String,
    /// Unix milliseconds.
    pub created_at: i64,
}

const LIST_PLUGIN_CONFIGURATIONS: &str =
    r"SELECT plugin_id, state, permissions, updated_at FROM plugin_configurations ORDER BY plugin_id";

/// The state of every extension.
///
/// # Errors
///
/// SQLite errors.
pub fn list_plugin_configurations(conn: &Connection) -> rusqlite::Result<Vec<PluginConfigurationRow>> {
    let mut stmt = conn.prepare_cached(LIST_PLUGIN_CONFIGURATIONS)?;
    stmt.query_map([], |r| {
        Ok(PluginConfigurationRow {
            plugin_id: r.get(0)?,
            state: r.get(1)?,
            permissions: r.get(2)?,
            updated_at: r.get(3)?,
        })
    })?
    .collect()
}

const SET_PLUGIN_CONFIGURATION: &str = r"INSERT INTO plugin_configurations (plugin_id, state, permissions, updated_at)
VALUES (?, ?, ?, ?)
ON CONFLICT (plugin_id) DO UPDATE SET state = excluded.state, permissions = excluded.permissions,
    updated_at = excluded.updated_at";

/// Writes the state of an extension.
///
/// # Errors
///
/// SQLite errors.
pub fn set_plugin_configuration(conn: &Connection, row: &PluginConfigurationRow) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_PLUGIN_CONFIGURATION)?;
    stmt.execute(params![row.plugin_id, row.state, row.permissions, row.updated_at])?;
    Ok(())
}

const ADD_PLUGIN_EVENT: &str =
    r"INSERT INTO plugin_events (plugin_id, kind, detail, created_at) VALUES (?, ?, ?, ?)";

/// Writes something that happened to an extension.
///
/// # Errors
///
/// SQLite errors.
pub fn add_plugin_event(
    conn: &Connection,
    plugin_id: &str,
    kind: &str,
    detail: &str,
    created_at: i64,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(ADD_PLUGIN_EVENT)?;
    stmt.execute(params![plugin_id, kind, detail, created_at])?;
    Ok(())
}

const TRIM_PLUGIN_EVENTS: &str = r"DELETE FROM plugin_events WHERE plugin_id = ?1 AND id NOT IN
(SELECT id FROM plugin_events WHERE plugin_id = ?1 ORDER BY id DESC LIMIT ?2)";

/// Keeps the last `max` events of an extension.
///
/// # Errors
///
/// SQLite errors.
pub fn trim_plugin_events(conn: &Connection, plugin_id: &str, max: i64) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(TRIM_PLUGIN_EVENTS)?;
    stmt.execute(params![plugin_id, max])?;
    Ok(())
}

const LIST_PLUGIN_EVENTS: &str =
    r"SELECT kind, detail, created_at FROM plugin_events WHERE plugin_id = ? ORDER BY id DESC LIMIT ?";

/// The last events of an extension, last first.
///
/// # Errors
///
/// SQLite errors.
pub fn list_plugin_events(
    conn: &Connection,
    plugin_id: &str,
    max: i64,
) -> rusqlite::Result<Vec<PluginEventRow>> {
    let mut stmt = conn.prepare_cached(LIST_PLUGIN_EVENTS)?;
    stmt.query_map(params![plugin_id, max], |r| {
        Ok(PluginEventRow {
            kind: r.get(0)?,
            detail: r.get(1)?,
            created_at: r.get(2)?,
        })
    })?
    .collect()
}

#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("ListPluginConfigurations", LIST_PLUGIN_CONFIGURATIONS),
    ("SetPluginConfiguration", SET_PLUGIN_CONFIGURATION),
    ("AddPluginEvent", ADD_PLUGIN_EVENT),
    ("TrimPluginEvents", TRIM_PLUGIN_EVENTS),
    ("ListPluginEvents", LIST_PLUGIN_EVENTS),
];
