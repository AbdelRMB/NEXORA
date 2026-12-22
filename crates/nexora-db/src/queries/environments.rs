//! Queries of the `environments` domain.

use rusqlite::{Connection, OptionalExtension, params};

/// A cached tool.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolRow {
    pub tool_id: String,
    pub data_json: String,
    pub path_hash: String,
    pub checked_at: i64,
}

const LIST_TOOLS: &str = r"SELECT tool_id, data_json, path_hash, checked_at FROM environment_tools";

/// Every cached tool.
///
/// # Errors
///
/// SQLite errors.
pub fn list_tools(conn: &Connection) -> rusqlite::Result<Vec<ToolRow>> {
    let mut stmt = conn.prepare_cached(LIST_TOOLS)?;
    stmt.query_map([], |r| {
        Ok(ToolRow {
            tool_id: r.get(0)?,
            data_json: r.get(1)?,
            path_hash: r.get(2)?,
            checked_at: r.get(3)?,
        })
    })?
    .collect()
}

const CLEAR_TOOLS: &str = r"DELETE FROM environment_tools";

/// Forgets every cached tool.
///
/// # Errors
///
/// SQLite errors.
pub fn clear_tools(conn: &Connection) -> rusqlite::Result<usize> {
    conn.prepare_cached(CLEAR_TOOLS)?.execute([])
}

const PUT_TOOL: &str = r"INSERT INTO environment_tools (tool_id, data_json, path_hash, checked_at) VALUES (?, ?, ?, ?)
ON CONFLICT (tool_id) DO UPDATE SET
    data_json = excluded.data_json,
    path_hash = excluded.path_hash,
    checked_at = excluded.checked_at";

/// Writes a cached tool.
///
/// # Errors
///
/// SQLite errors.
pub fn put_tool(conn: &Connection, row: &ToolRow) -> rusqlite::Result<usize> {
    conn.prepare_cached(PUT_TOOL)?
        .execute(params![row.tool_id, row.data_json, row.path_hash, row.checked_at])
}

/// A profile of variables.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileRow {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub is_default: bool,
    pub created_at: i64,
}

const LIST_PROFILES: &str = r"SELECT id, project_id, name, is_default, created_at FROM project_env_profiles
WHERE project_id = ? ORDER BY is_default DESC, name COLLATE NOCASE";

/// The profiles of a project, the default first.
///
/// # Errors
///
/// SQLite errors.
pub fn list_profiles(conn: &Connection, project_id: &str) -> rusqlite::Result<Vec<ProfileRow>> {
    let mut stmt = conn.prepare_cached(LIST_PROFILES)?;
    stmt.query_map(params![project_id], |r| {
        Ok(ProfileRow {
            id: r.get(0)?,
            project_id: r.get(1)?,
            name: r.get(2)?,
            is_default: r.get(3)?,
            created_at: r.get(4)?,
        })
    })?
    .collect()
}

const INSERT_PROFILE: &str = r"INSERT INTO project_env_profiles (id, project_id, name, is_default, created_at)
VALUES (?, ?, ?, ?, ?)";

/// Adds a profile.
///
/// # Errors
///
/// SQLite errors (a name used twice in a project).
pub fn insert_profile(conn: &Connection, row: &ProfileRow) -> rusqlite::Result<usize> {
    conn.prepare_cached(INSERT_PROFILE)?.execute(params![
        row.id,
        row.project_id,
        row.name,
        row.is_default,
        row.created_at
    ])
}

const SET_DEFAULT_PROFILE: &str =
    r"UPDATE project_env_profiles SET is_default = (id = ?) WHERE project_id = ?";

/// Makes `id` the default profile of its project.
///
/// # Errors
///
/// SQLite errors.
pub fn set_default_profile(conn: &Connection, project_id: &str, id: &str) -> rusqlite::Result<usize> {
    conn.prepare_cached(SET_DEFAULT_PROFILE)?
        .execute(params![id, project_id])
}

const DELETE_PROFILE: &str = r"DELETE FROM project_env_profiles WHERE id = ?";

/// Removes a profile and its variables.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_profile(conn: &Connection, id: &str) -> rusqlite::Result<usize> {
    conn.prepare_cached(DELETE_PROFILE)?.execute(params![id])
}

/// A variable of a profile.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VarRow {
    pub profile_id: String,
    pub key: String,
    pub value: String,
    pub secret_ref: Option<String>,
    pub updated_at: i64,
}

const LIST_VARS: &str = r"SELECT profile_id, key, value, secret_ref, updated_at FROM project_env_vars
WHERE profile_id = ? ORDER BY key";

/// The variables of a profile, by name.
///
/// # Errors
///
/// SQLite errors.
pub fn list_vars(conn: &Connection, profile_id: &str) -> rusqlite::Result<Vec<VarRow>> {
    let mut stmt = conn.prepare_cached(LIST_VARS)?;
    stmt.query_map(params![profile_id], |r| {
        Ok(VarRow {
            profile_id: r.get(0)?,
            key: r.get(1)?,
            value: r.get(2)?,
            secret_ref: r.get(3)?,
            updated_at: r.get(4)?,
        })
    })?
    .collect()
}

const GET_VAR: &str = r"SELECT secret_ref FROM project_env_vars WHERE profile_id = ? AND key = ?";

/// The secret reference of a variable: `None` when it does not exist,
/// `Some(None)` when it is not secret.
///
/// # Errors
///
/// SQLite errors.
pub fn var_secret_ref(
    conn: &Connection,
    profile_id: &str,
    key: &str,
) -> rusqlite::Result<Option<Option<String>>> {
    conn.prepare_cached(GET_VAR)?
        .query_row(params![profile_id, key], |r| r.get(0))
        .optional()
}

const PUT_VAR: &str = r"INSERT INTO project_env_vars (profile_id, key, value, secret_ref, updated_at) VALUES (?, ?, ?, ?, ?)
ON CONFLICT (profile_id, key) DO UPDATE SET
    value = excluded.value,
    secret_ref = excluded.secret_ref,
    updated_at = excluded.updated_at";

/// Writes a variable.
///
/// # Errors
///
/// SQLite errors.
pub fn put_var(conn: &Connection, row: &VarRow) -> rusqlite::Result<usize> {
    conn.prepare_cached(PUT_VAR)?.execute(params![
        row.profile_id,
        row.key,
        row.value,
        row.secret_ref,
        row.updated_at
    ])
}

const DELETE_VAR: &str = r"DELETE FROM project_env_vars WHERE profile_id = ? AND key = ?";

/// Removes a variable.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_var(conn: &Connection, profile_id: &str, key: &str) -> rusqlite::Result<usize> {
    conn.prepare_cached(DELETE_VAR)?.execute(params![profile_id, key])
}

/// Every query of the file, for the test that prepares them.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("ListTools", LIST_TOOLS),
    ("ClearTools", CLEAR_TOOLS),
    ("PutTool", PUT_TOOL),
    ("ListProfiles", LIST_PROFILES),
    ("InsertProfile", INSERT_PROFILE),
    ("SetDefaultProfile", SET_DEFAULT_PROFILE),
    ("DeleteProfile", DELETE_PROFILE),
    ("ListVars", LIST_VARS),
    ("GetVar", GET_VAR),
    ("PutVar", PUT_VAR),
    ("DeleteVar", DELETE_VAR),
];
