//! Queries of `internal/db/queries/settings.sql`, ported from the Go version.

use rusqlite::Connection;

use super::models::Setting;

const DELETE_SETTING: &str = r"DELETE FROM settings WHERE key = ?";

/// `DeleteSetting` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn delete_setting(conn: &Connection, key: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(DELETE_SETTING)?;
    stmt.execute(rusqlite::params![key])?;
    Ok(())
}

const LIST_SETTINGS: &str = r"SELECT key, value_json, updated_at FROM settings ORDER BY key";

/// `ListSettings` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_settings(conn: &Connection) -> rusqlite::Result<Vec<Setting>> {
    let mut stmt = conn.prepare_cached(LIST_SETTINGS)?;
    stmt.query_map(rusqlite::params![], |r| {
        Ok(Setting {
            key: r.get(0)?,
            value_json: r.get(1)?,
            updated_at: r.get(2)?,
        })
    })?
    .collect()
}

/// Parameters of [`upsert_setting`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpsertSettingParams {
    pub key: String,
    pub value_json: String,
    pub updated_at: i64,
}

const UPSERT_SETTING: &str = r"INSERT INTO settings (key, value_json, updated_at) VALUES (?, ?, ?)
ON CONFLICT (key) DO UPDATE SET
    value_json = excluded.value_json,
    updated_at = excluded.updated_at";

/// `UpsertSetting` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn upsert_setting(conn: &Connection, arg: &UpsertSettingParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(UPSERT_SETTING)?;
    stmt.execute(rusqlite::params![arg.key, arg.value_json, arg.updated_at])?;
    Ok(())
}

/// Every query of the file, for the test that prepares them.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("DeleteSetting", DELETE_SETTING),
    ("ListSettings", LIST_SETTINGS),
    ("UpsertSetting", UPSERT_SETTING),
];
