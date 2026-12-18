//! Queries of `internal/db/queries/terminal.sql`, ported from the Go version.

use rusqlite::Connection;

use super::models::{CommandHistory, SavedCommand, TerminalProfile, TerminalSession};

const CLEAR_TERMINAL_SESSIONS: &str = r"DELETE FROM terminal_sessions";

/// `ClearTerminalSessions` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn clear_terminal_sessions(conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(CLEAR_TERMINAL_SESSIONS)?;
    stmt.execute(rusqlite::params![])?;
    Ok(())
}

const DELETE_SAVED_COMMAND: &str = r"DELETE FROM saved_commands WHERE id = ?";

/// `DeleteSavedCommand` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn delete_saved_command(conn: &Connection, id: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(DELETE_SAVED_COMMAND)?;
    stmt.execute(rusqlite::params![id])?;
    Ok(())
}

const DELETE_TERMINAL_PROFILE: &str = r"DELETE FROM terminal_profiles WHERE id = ?";

/// `DeleteTerminalProfile` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn delete_terminal_profile(conn: &Connection, id: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(DELETE_TERMINAL_PROFILE)?;
    stmt.execute(rusqlite::params![id])?;
    Ok(())
}

const GET_SAVED_COMMAND: &str = r"SELECT id, project_id, name, command, dir, profile_id, favorite, button, approved_hash, run_count, last_run_at, position, created_at FROM saved_commands WHERE id = ?";

/// `GetSavedCommand` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn get_saved_command(conn: &Connection, id: &str) -> rusqlite::Result<SavedCommand> {
    let mut stmt = conn.prepare_cached(GET_SAVED_COMMAND)?;
    stmt.query_row(rusqlite::params![id], |r| {
        Ok(SavedCommand {
            id: r.get(0)?,
            project_id: r.get(1)?,
            name: r.get(2)?,
            command: r.get(3)?,
            dir: r.get(4)?,
            profile_id: r.get(5)?,
            favorite: r.get(6)?,
            button: r.get(7)?,
            approved_hash: r.get(8)?,
            run_count: r.get(9)?,
            last_run_at: r.get(10)?,
            position: r.get(11)?,
            created_at: r.get(12)?,
        })
    })
}

const GET_TERMINAL_LAYOUT: &str = r"SELECT data FROM terminal_layout WHERE id = 1";

/// `GetTerminalLayout` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn get_terminal_layout(conn: &Connection) -> rusqlite::Result<String> {
    let mut stmt = conn.prepare_cached(GET_TERMINAL_LAYOUT)?;
    stmt.query_row(rusqlite::params![], |r| r.get(0))
}

const GET_TERMINAL_PROFILE: &str = r"SELECT id, project_id, name, kind, shell_id, args, dir_mode, dir_value, env_json, startup_command, startup_hash, icon, color, position, created_at, updated_at FROM terminal_profiles WHERE id = ?";

/// `GetTerminalProfile` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn get_terminal_profile(conn: &Connection, id: &str) -> rusqlite::Result<TerminalProfile> {
    let mut stmt = conn.prepare_cached(GET_TERMINAL_PROFILE)?;
    stmt.query_row(rusqlite::params![id], |r| {
        Ok(TerminalProfile {
            id: r.get(0)?,
            project_id: r.get(1)?,
            name: r.get(2)?,
            kind: r.get(3)?,
            shell_id: r.get(4)?,
            args: r.get(5)?,
            dir_mode: r.get(6)?,
            dir_value: r.get(7)?,
            env_json: r.get(8)?,
            startup_command: r.get(9)?,
            startup_hash: r.get(10)?,
            icon: r.get(11)?,
            color: r.get(12)?,
            position: r.get(13)?,
            created_at: r.get(14)?,
            updated_at: r.get(15)?,
        })
    })
}

/// Parameters of [`insert_command_history`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InsertCommandHistoryParams {
    pub id: String,
    pub command_id: Option<String>,
    pub project_id: Option<String>,
    pub name: String,
    pub command: String,
    pub session_id: String,
    pub ran_at: i64,
}

const INSERT_COMMAND_HISTORY: &str = r"
INSERT INTO command_history (id, command_id, project_id, name, command, session_id, ran_at, exit_code)
VALUES (?, ?, ?, ?, ?, ?, ?, NULL)";

/// `InsertCommandHistory` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn insert_command_history(conn: &Connection, arg: &InsertCommandHistoryParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(INSERT_COMMAND_HISTORY)?;
    stmt.execute(rusqlite::params![
        arg.id,
        arg.command_id,
        arg.project_id,
        arg.name,
        arg.command,
        arg.session_id,
        arg.ran_at
    ])?;
    Ok(())
}

/// Parameters of [`insert_terminal_session`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InsertTerminalSessionParams {
    pub id: String,
    pub position: i64,
    pub title: String,
    pub shell_id: String,
    pub profile_id: Option<String>,
    pub project_id: Option<String>,
    pub dir: String,
    pub status: String,
    pub content: Vec<u8>,
    pub updated_at: i64,
}

const INSERT_TERMINAL_SESSION: &str = r"INSERT INTO terminal_sessions (id, position, title, shell_id, profile_id, project_id, dir, status, content, updated_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";

/// `InsertTerminalSession` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn insert_terminal_session(conn: &Connection, arg: &InsertTerminalSessionParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(INSERT_TERMINAL_SESSION)?;
    stmt.execute(rusqlite::params![
        arg.id,
        arg.position,
        arg.title,
        arg.shell_id,
        arg.profile_id,
        arg.project_id,
        arg.dir,
        arg.status,
        arg.content,
        arg.updated_at
    ])?;
    Ok(())
}

/// Parameters of [`list_command_history`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListCommandHistoryParams {
    pub project_id: Option<String>,
    pub max_rows: i64,
}

const LIST_COMMAND_HISTORY: &str = r"SELECT id, command_id, project_id, name, command, session_id, ran_at, exit_code FROM command_history
WHERE project_id IS COALESCE(?1, project_id)
ORDER BY ran_at DESC
LIMIT ?2";

/// `ListCommandHistory` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_command_history(
    conn: &Connection,
    arg: &ListCommandHistoryParams,
) -> rusqlite::Result<Vec<CommandHistory>> {
    let mut stmt = conn.prepare_cached(LIST_COMMAND_HISTORY)?;
    stmt.query_map(rusqlite::params![arg.project_id, arg.max_rows], |r| {
        Ok(CommandHistory {
            id: r.get(0)?,
            command_id: r.get(1)?,
            project_id: r.get(2)?,
            name: r.get(3)?,
            command: r.get(4)?,
            session_id: r.get(5)?,
            ran_at: r.get(6)?,
            exit_code: r.get(7)?,
        })
    })?
    .collect()
}

const LIST_SAVED_COMMANDS: &str = r"
SELECT id, project_id, name, command, dir, profile_id, favorite, button, approved_hash, run_count, last_run_at, position, created_at FROM saved_commands
WHERE project_id IS NULL OR project_id = ?1
ORDER BY favorite DESC, project_id IS NULL, position, name";

/// `ListSavedCommands` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_saved_commands(
    conn: &Connection,
    project_id: Option<&str>,
) -> rusqlite::Result<Vec<SavedCommand>> {
    let mut stmt = conn.prepare_cached(LIST_SAVED_COMMANDS)?;
    stmt.query_map(rusqlite::params![project_id], |r| {
        Ok(SavedCommand {
            id: r.get(0)?,
            project_id: r.get(1)?,
            name: r.get(2)?,
            command: r.get(3)?,
            dir: r.get(4)?,
            profile_id: r.get(5)?,
            favorite: r.get(6)?,
            button: r.get(7)?,
            approved_hash: r.get(8)?,
            run_count: r.get(9)?,
            last_run_at: r.get(10)?,
            position: r.get(11)?,
            created_at: r.get(12)?,
        })
    })?
    .collect()
}

const LIST_TERMINAL_PROFILES: &str = r"
SELECT id, project_id, name, kind, shell_id, args, dir_mode, dir_value, env_json, startup_command, startup_hash, icon, color, position, created_at, updated_at FROM terminal_profiles
WHERE project_id IS NULL OR project_id = ?1
ORDER BY project_id IS NOT NULL, position, name";

/// `ListTerminalProfiles` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_terminal_profiles(
    conn: &Connection,
    project_id: Option<&str>,
) -> rusqlite::Result<Vec<TerminalProfile>> {
    let mut stmt = conn.prepare_cached(LIST_TERMINAL_PROFILES)?;
    stmt.query_map(rusqlite::params![project_id], |r| {
        Ok(TerminalProfile {
            id: r.get(0)?,
            project_id: r.get(1)?,
            name: r.get(2)?,
            kind: r.get(3)?,
            shell_id: r.get(4)?,
            args: r.get(5)?,
            dir_mode: r.get(6)?,
            dir_value: r.get(7)?,
            env_json: r.get(8)?,
            startup_command: r.get(9)?,
            startup_hash: r.get(10)?,
            icon: r.get(11)?,
            color: r.get(12)?,
            position: r.get(13)?,
            created_at: r.get(14)?,
            updated_at: r.get(15)?,
        })
    })?
    .collect()
}

const LIST_TERMINAL_SESSIONS: &str = r"
SELECT id, position, title, shell_id, profile_id, project_id, dir, status, content, updated_at FROM terminal_sessions ORDER BY position";

/// `ListTerminalSessions` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_terminal_sessions(conn: &Connection) -> rusqlite::Result<Vec<TerminalSession>> {
    let mut stmt = conn.prepare_cached(LIST_TERMINAL_SESSIONS)?;
    stmt.query_map(rusqlite::params![], |r| {
        Ok(TerminalSession {
            id: r.get(0)?,
            position: r.get(1)?,
            title: r.get(2)?,
            shell_id: r.get(3)?,
            profile_id: r.get(4)?,
            project_id: r.get(5)?,
            dir: r.get(6)?,
            status: r.get(7)?,
            // NULL when the Go version saved no screen.
            content: r.get::<_, Option<Vec<u8>>>(8)?.unwrap_or_default(),
            updated_at: r.get(9)?,
        })
    })?
    .collect()
}

/// Parameters of [`mark_saved_command_run`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MarkSavedCommandRunParams {
    pub last_run_at: Option<i64>,
    pub id: String,
}

const MARK_SAVED_COMMAND_RUN: &str =
    r"UPDATE saved_commands SET run_count = run_count + 1, last_run_at = ? WHERE id = ?";

/// `MarkSavedCommandRun` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn mark_saved_command_run(conn: &Connection, arg: &MarkSavedCommandRunParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(MARK_SAVED_COMMAND_RUN)?;
    stmt.execute(rusqlite::params![arg.last_run_at, arg.id])?;
    Ok(())
}

const NEXT_SAVED_COMMAND_POSITION: &str = r"SELECT CAST(COALESCE(MAX(position), -1) + 1 AS INTEGER) FROM saved_commands
WHERE project_id IS ?1";

/// `NextSavedCommandPosition` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn next_saved_command_position(conn: &Connection, project_id: Option<&str>) -> rusqlite::Result<i64> {
    let mut stmt = conn.prepare_cached(NEXT_SAVED_COMMAND_POSITION)?;
    stmt.query_row(rusqlite::params![project_id], |r| r.get(0))
}

const NEXT_TERMINAL_PROFILE_POSITION: &str = r"SELECT CAST(COALESCE(MAX(position), -1) + 1 AS INTEGER) FROM terminal_profiles
WHERE project_id IS ?1";

/// `NextTerminalProfilePosition` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn next_terminal_profile_position(conn: &Connection, project_id: Option<&str>) -> rusqlite::Result<i64> {
    let mut stmt = conn.prepare_cached(NEXT_TERMINAL_PROFILE_POSITION)?;
    stmt.query_row(rusqlite::params![project_id], |r| r.get(0))
}

const PURGE_COMMAND_HISTORY: &str = r"DELETE FROM command_history WHERE id NOT IN (SELECT id FROM command_history ORDER BY ran_at DESC LIMIT ?)";

/// `PurgeCommandHistory` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn purge_command_history(conn: &Connection, limit: i64) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(PURGE_COMMAND_HISTORY)?;
    stmt.execute(rusqlite::params![limit])?;
    Ok(())
}

/// Parameters of [`set_command_history_exit`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetCommandHistoryExitParams {
    pub exit_code: Option<i64>,
    pub session_id: String,
}

const SET_COMMAND_HISTORY_EXIT: &str =
    r"UPDATE command_history SET exit_code = ? WHERE session_id = ? AND exit_code IS NULL";

/// `SetCommandHistoryExit` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_command_history_exit(
    conn: &Connection,
    arg: &SetCommandHistoryExitParams,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_COMMAND_HISTORY_EXIT)?;
    stmt.execute(rusqlite::params![arg.exit_code, arg.session_id])?;
    Ok(())
}

/// Parameters of [`set_saved_command_approval`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetSavedCommandApprovalParams {
    pub approved_hash: String,
    pub id: String,
}

const SET_SAVED_COMMAND_APPROVAL: &str = r"UPDATE saved_commands SET approved_hash = ? WHERE id = ?";

/// `SetSavedCommandApproval` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_saved_command_approval(
    conn: &Connection,
    arg: &SetSavedCommandApprovalParams,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_SAVED_COMMAND_APPROVAL)?;
    stmt.execute(rusqlite::params![arg.approved_hash, arg.id])?;
    Ok(())
}

/// Parameters of [`set_terminal_layout`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetTerminalLayoutParams {
    pub data: String,
    pub updated_at: i64,
}

const SET_TERMINAL_LAYOUT: &str = r"INSERT INTO terminal_layout (id, data, updated_at) VALUES (1, ?, ?)
ON CONFLICT (id) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at";

/// `SetTerminalLayout` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_terminal_layout(conn: &Connection, arg: &SetTerminalLayoutParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_TERMINAL_LAYOUT)?;
    stmt.execute(rusqlite::params![arg.data, arg.updated_at])?;
    Ok(())
}

/// Parameters of [`set_terminal_profile_position`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetTerminalProfilePositionParams {
    pub position: i64,
    pub id: String,
}

const SET_TERMINAL_PROFILE_POSITION: &str = r"UPDATE terminal_profiles SET position = ? WHERE id = ?";

/// `SetTerminalProfilePosition` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_terminal_profile_position(
    conn: &Connection,
    arg: &SetTerminalProfilePositionParams,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_TERMINAL_PROFILE_POSITION)?;
    stmt.execute(rusqlite::params![arg.position, arg.id])?;
    Ok(())
}

/// Parameters of [`set_terminal_profile_startup_hash`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetTerminalProfileStartupHashParams {
    pub startup_hash: String,
    pub id: String,
}

const SET_TERMINAL_PROFILE_STARTUP_HASH: &str = r"UPDATE terminal_profiles SET startup_hash = ? WHERE id = ?";

/// `SetTerminalProfileStartupHash` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_terminal_profile_startup_hash(
    conn: &Connection,
    arg: &SetTerminalProfileStartupHashParams,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_TERMINAL_PROFILE_STARTUP_HASH)?;
    stmt.execute(rusqlite::params![arg.startup_hash, arg.id])?;
    Ok(())
}

/// Parameters of [`upsert_saved_command`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpsertSavedCommandParams {
    pub id: String,
    pub project_id: Option<String>,
    pub name: String,
    pub command: String,
    pub dir: String,
    pub profile_id: Option<String>,
    pub favorite: i64,
    pub button: i64,
    pub approved_hash: String,
    pub position: i64,
    pub created_at: i64,
}

const UPSERT_SAVED_COMMAND: &str = r"INSERT INTO saved_commands (id, project_id, name, command, dir, profile_id, favorite, button, approved_hash,
    position, created_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT (id) DO UPDATE SET
    name = excluded.name, command = excluded.command, dir = excluded.dir, profile_id = excluded.profile_id,
    favorite = excluded.favorite, button = excluded.button, approved_hash = excluded.approved_hash";

/// `UpsertSavedCommand` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn upsert_saved_command(conn: &Connection, arg: &UpsertSavedCommandParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(UPSERT_SAVED_COMMAND)?;
    stmt.execute(rusqlite::params![
        arg.id,
        arg.project_id,
        arg.name,
        arg.command,
        arg.dir,
        arg.profile_id,
        arg.favorite,
        arg.button,
        arg.approved_hash,
        arg.position,
        arg.created_at
    ])?;
    Ok(())
}

/// Parameters of [`upsert_terminal_profile`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpsertTerminalProfileParams {
    pub id: String,
    pub project_id: Option<String>,
    pub name: String,
    pub kind: String,
    pub shell_id: String,
    pub args: String,
    pub dir_mode: String,
    pub dir_value: String,
    pub env_json: String,
    pub startup_command: String,
    pub startup_hash: String,
    pub icon: String,
    pub color: String,
    pub position: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

const UPSERT_TERMINAL_PROFILE: &str = r"INSERT INTO terminal_profiles (id, project_id, name, kind, shell_id, args, dir_mode, dir_value, env_json,
    startup_command, startup_hash, icon, color, position, created_at, updated_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT (id) DO UPDATE SET
    name = excluded.name, kind = excluded.kind, shell_id = excluded.shell_id, args = excluded.args,
    dir_mode = excluded.dir_mode, dir_value = excluded.dir_value, env_json = excluded.env_json,
    startup_command = excluded.startup_command, startup_hash = excluded.startup_hash,
    icon = excluded.icon, color = excluded.color, updated_at = excluded.updated_at";

/// `UpsertTerminalProfile` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn upsert_terminal_profile(conn: &Connection, arg: &UpsertTerminalProfileParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(UPSERT_TERMINAL_PROFILE)?;
    stmt.execute(rusqlite::params![
        arg.id,
        arg.project_id,
        arg.name,
        arg.kind,
        arg.shell_id,
        arg.args,
        arg.dir_mode,
        arg.dir_value,
        arg.env_json,
        arg.startup_command,
        arg.startup_hash,
        arg.icon,
        arg.color,
        arg.position,
        arg.created_at,
        arg.updated_at
    ])?;
    Ok(())
}

/// Every query of the file, for the test that prepares them.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("ClearTerminalSessions", CLEAR_TERMINAL_SESSIONS),
    ("DeleteSavedCommand", DELETE_SAVED_COMMAND),
    ("DeleteTerminalProfile", DELETE_TERMINAL_PROFILE),
    ("GetSavedCommand", GET_SAVED_COMMAND),
    ("GetTerminalLayout", GET_TERMINAL_LAYOUT),
    ("GetTerminalProfile", GET_TERMINAL_PROFILE),
    ("InsertCommandHistory", INSERT_COMMAND_HISTORY),
    ("InsertTerminalSession", INSERT_TERMINAL_SESSION),
    ("ListCommandHistory", LIST_COMMAND_HISTORY),
    ("ListSavedCommands", LIST_SAVED_COMMANDS),
    ("ListTerminalProfiles", LIST_TERMINAL_PROFILES),
    ("ListTerminalSessions", LIST_TERMINAL_SESSIONS),
    ("MarkSavedCommandRun", MARK_SAVED_COMMAND_RUN),
    ("NextSavedCommandPosition", NEXT_SAVED_COMMAND_POSITION),
    ("NextTerminalProfilePosition", NEXT_TERMINAL_PROFILE_POSITION),
    ("PurgeCommandHistory", PURGE_COMMAND_HISTORY),
    ("SetCommandHistoryExit", SET_COMMAND_HISTORY_EXIT),
    ("SetSavedCommandApproval", SET_SAVED_COMMAND_APPROVAL),
    ("SetTerminalLayout", SET_TERMINAL_LAYOUT),
    ("SetTerminalProfilePosition", SET_TERMINAL_PROFILE_POSITION),
    ("SetTerminalProfileStartupHash", SET_TERMINAL_PROFILE_STARTUP_HASH),
    ("UpsertSavedCommand", UPSERT_SAVED_COMMAND),
    ("UpsertTerminalProfile", UPSERT_TERMINAL_PROFILE),
];
