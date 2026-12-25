//! Queries of the statistics.

use rusqlite::{Connection, OptionalExtension, params};

/// The commits of a project on a day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitDayRow {
    /// The project.
    pub project_id: String,
    /// What two copies of the same repository share.
    pub repository: String,
    /// Days since 1970.
    pub day: i64,
    /// Commits.
    pub commits: i64,
}

const LIST_COMMIT_DAYS: &str = r"SELECT d.project_id, COALESCE(
    (SELECT m.repo_key FROM git_remotes m WHERE m.repository_id = r.id AND m.is_primary = 1 AND m.repo_key <> ''),
    NULLIF(r.common_dir, ''), r.git_dir, d.project_id), d.day, d.commits
FROM commit_days d LEFT JOIN git_repositories r ON r.project_id = d.project_id
WHERE d.day >= ? ORDER BY d.day";

/// The commits by project and by day, from a day on.
///
/// # Errors
///
/// SQLite errors.
pub fn list_commit_days(conn: &Connection, first: i64) -> rusqlite::Result<Vec<CommitDayRow>> {
    let mut stmt = conn.prepare_cached(LIST_COMMIT_DAYS)?;
    stmt.query_map(params![first], |r| {
        Ok(CommitDayRow {
            project_id: r.get(0)?,
            repository: r.get(1)?,
            day: r.get(2)?,
            commits: r.get(3)?,
        })
    })?
    .collect()
}

const GET_COMMIT_STATE: &str = r"SELECT state FROM commit_states WHERE project_id = ?";

/// The state the commits of a project were counted in.
///
/// # Errors
///
/// SQLite errors.
pub fn get_commit_state(conn: &Connection, project_id: &str) -> rusqlite::Result<Option<String>> {
    let mut stmt = conn.prepare_cached(GET_COMMIT_STATE)?;
    stmt.query_row(params![project_id], |r| r.get(0)).optional()
}

const SET_COMMIT_STATE: &str = r"INSERT INTO commit_states (project_id, state) VALUES (?, ?)
ON CONFLICT (project_id) DO UPDATE SET state = excluded.state";

/// Writes the state the commits of a project were counted in.
///
/// # Errors
///
/// SQLite errors.
pub fn set_commit_state(conn: &Connection, project_id: &str, state: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_COMMIT_STATE)?;
    stmt.execute(params![project_id, state])?;
    Ok(())
}

const CLEAR_COMMIT_STATES: &str = r"DELETE FROM commit_states";

/// Forgets every state.
///
/// # Errors
///
/// SQLite errors.
pub fn clear_commit_states(conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(CLEAR_COMMIT_STATES)?;
    stmt.execute(params![])?;
    Ok(())
}

const DELETE_COMMIT_DAYS: &str = r"DELETE FROM commit_days WHERE project_id = ?";

/// Forgets the commits of a project.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_commit_days(conn: &Connection, project_id: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(DELETE_COMMIT_DAYS)?;
    stmt.execute(params![project_id])?;
    Ok(())
}

const INSERT_COMMIT_DAY: &str = r"INSERT INTO commit_days (project_id, day, commits) VALUES (?, ?, ?)";

/// Writes the commits of a project on a day.
///
/// # Errors
///
/// SQLite errors.
pub fn insert_commit_day(
    conn: &Connection,
    project_id: &str,
    day: i64,
    commits: i64,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(INSERT_COMMIT_DAY)?;
    stmt.execute(params![project_id, day, commits])?;
    Ok(())
}

const CLEAR_COMMIT_DAYS: &str = r"DELETE FROM commit_days";

/// Forgets the commits of every project.
///
/// # Errors
///
/// SQLite errors.
pub fn clear_commit_days(conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(CLEAR_COMMIT_DAYS)?;
    stmt.execute(params![])?;
    Ok(())
}

const COUNT_DAY: &str = r"INSERT INTO day_counts (kind, day, count) VALUES (?, ?, 1)
ON CONFLICT (kind, day) DO UPDATE SET count = count + 1";

/// Adds one to a counter of a day.
///
/// # Errors
///
/// SQLite errors.
pub fn count_day(conn: &Connection, kind: &str, day: i64) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(COUNT_DAY)?;
    stmt.execute(params![kind, day])?;
    Ok(())
}

const LIST_DAY_COUNTS: &str = r"SELECT day, count FROM day_counts WHERE kind = ? AND day >= ? ORDER BY day";

/// A counter by day, from a day on.
///
/// # Errors
///
/// SQLite errors.
pub fn list_day_counts(conn: &Connection, kind: &str, first: i64) -> rusqlite::Result<Vec<(i64, i64)>> {
    let mut stmt = conn.prepare_cached(LIST_DAY_COUNTS)?;
    stmt.query_map(params![kind, first], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect()
}

const CLEAR_DAY_COUNTS: &str = r"DELETE FROM day_counts WHERE kind = ?";

/// Forgets a counter.
///
/// # Errors
///
/// SQLite errors.
pub fn clear_day_counts(conn: &Connection, kind: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(CLEAR_DAY_COUNTS)?;
    stmt.execute(params![kind])?;
    Ok(())
}

const PURGE_DAY_COUNTS: &str = r"DELETE FROM day_counts WHERE day < ?";

/// Forgets the counters before a day.
///
/// # Errors
///
/// SQLite errors.
pub fn purge_day_counts(conn: &Connection, day: i64) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(PURGE_DAY_COUNTS)?;
    stmt.execute(params![day])?;
    Ok(())
}

const LIST_TOP_COMMANDS: &str = r"SELECT s.name, COUNT(*) AS runs FROM command_history h JOIN saved_commands s ON s.id = h.command_id
WHERE h.ran_at >= ? GROUP BY s.id ORDER BY runs DESC, s.name LIMIT ?";

/// The saved commands run the most since a time.
///
/// # Errors
///
/// SQLite errors.
pub fn list_top_commands(conn: &Connection, since: i64, max: i64) -> rusqlite::Result<Vec<(String, i64)>> {
    let mut stmt = conn.prepare_cached(LIST_TOP_COMMANDS)?;
    stmt.query_map(params![since, max], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect()
}

const INSERT_USAGE: &str =
    r"INSERT INTO usage_sessions (id, project_id, started_at, ended_at) VALUES (?, ?, ?, ?)";

/// Writes some time spent on a project.
///
/// # Errors
///
/// SQLite errors.
pub fn insert_usage(
    conn: &Connection,
    id: &str,
    project_id: &str,
    started_at: i64,
    ended_at: i64,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(INSERT_USAGE)?;
    stmt.execute(params![id, project_id, started_at, ended_at])?;
    Ok(())
}

const EXTEND_USAGE: &str =
    r"UPDATE usage_sessions SET ended_at = ?3 WHERE project_id = ?1 AND started_at = ?2";

/// Makes a session longer; how many were found.
///
/// # Errors
///
/// SQLite errors.
pub fn extend_usage(
    conn: &Connection,
    project_id: &str,
    started_at: i64,
    ended_at: i64,
) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(EXTEND_USAGE)?;
    stmt.execute(params![project_id, started_at, ended_at])
}

const LIST_USAGE: &str = r"SELECT project_id, SUM(ended_at - MAX(started_at, ?1)) AS spent FROM usage_sessions WHERE ended_at > ?1
GROUP BY project_id HAVING spent > 0 ORDER BY spent DESC";

/// The time spent on each project since a time, the most first.
///
/// # Errors
///
/// SQLite errors.
pub fn list_usage(conn: &Connection, since: i64) -> rusqlite::Result<Vec<(String, i64)>> {
    let mut stmt = conn.prepare_cached(LIST_USAGE)?;
    stmt.query_map(params![since], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect()
}

const CLEAR_USAGE: &str = r"DELETE FROM usage_sessions";

/// Forgets the time spent.
///
/// # Errors
///
/// SQLite errors.
pub fn clear_usage(conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(CLEAR_USAGE)?;
    stmt.execute(params![])?;
    Ok(())
}

const PURGE_USAGE: &str = r"DELETE FROM usage_sessions WHERE ended_at < ?";

/// Forgets the time spent before a time.
///
/// # Errors
///
/// SQLite errors.
pub fn purge_usage(conn: &Connection, before: i64) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(PURGE_USAGE)?;
    stmt.execute(params![before])?;
    Ok(())
}

/// The queries of this module, by name.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("ListCommitDays", LIST_COMMIT_DAYS),
    ("GetCommitState", GET_COMMIT_STATE),
    ("SetCommitState", SET_COMMIT_STATE),
    ("ClearCommitStates", CLEAR_COMMIT_STATES),
    ("DeleteCommitDays", DELETE_COMMIT_DAYS),
    ("InsertCommitDay", INSERT_COMMIT_DAY),
    ("ClearCommitDays", CLEAR_COMMIT_DAYS),
    ("CountDay", COUNT_DAY),
    ("ListDayCounts", LIST_DAY_COUNTS),
    ("ClearDayCounts", CLEAR_DAY_COUNTS),
    ("PurgeDayCounts", PURGE_DAY_COUNTS),
    ("ListTopCommands", LIST_TOP_COMMANDS),
    ("InsertUsage", INSERT_USAGE),
    ("ExtendUsage", EXTEND_USAGE),
    ("ListUsage", LIST_USAGE),
    ("ClearUsage", CLEAR_USAGE),
    ("PurgeUsage", PURGE_USAGE),
];
