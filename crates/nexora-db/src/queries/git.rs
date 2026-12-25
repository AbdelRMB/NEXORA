//! Queries of the `git` domain.

use rusqlite::Connection;

const GET_GIT_REPOSITORY_ID: &str = r"
SELECT id FROM git_repositories WHERE project_id = ?";

/// `GetGitRepositoryID` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn get_git_repository_id(conn: &Connection, project_id: &str) -> rusqlite::Result<String> {
    let mut stmt = conn.prepare_cached(GET_GIT_REPOSITORY_ID)?;
    stmt.query_row(rusqlite::params![project_id], |r| r.get(0))
}

/// Row of [`get_last_commit`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GetLastCommitRow {
    pub head_commit: Option<String>,
    pub last_commit_at: Option<i64>,
}

const GET_LAST_COMMIT: &str =
    r"SELECT head_commit, last_commit_at FROM git_repositories WHERE project_id = ?";

/// `GetLastCommit` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn get_last_commit(conn: &Connection, project_id: &str) -> rusqlite::Result<GetLastCommitRow> {
    let mut stmt = conn.prepare_cached(GET_LAST_COMMIT)?;
    stmt.query_row(rusqlite::params![project_id], |r| {
        Ok(GetLastCommitRow {
            head_commit: r.get(0)?,
            last_commit_at: r.get(1)?,
        })
    })
}

/// Row of [`get_status_repository`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GetStatusRepositoryRow {
    pub path: String,
    pub status: String,
    pub kind: String,
}

const GET_STATUS_REPOSITORY: &str = r"SELECT p.path, p.status, r.kind
FROM projects p
JOIN git_repositories r ON r.project_id = p.id
WHERE p.id = ?";

/// `GetStatusRepository` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn get_status_repository(conn: &Connection, id: &str) -> rusqlite::Result<GetStatusRepositoryRow> {
    let mut stmt = conn.prepare_cached(GET_STATUS_REPOSITORY)?;
    stmt.query_row(rusqlite::params![id], |r| {
        Ok(GetStatusRepositoryRow {
            path: r.get(0)?,
            status: r.get(1)?,
            kind: r.get(2)?,
        })
    })
}

/// Row of [`get_git_folders`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GetGitFoldersRow {
    pub git_dir: String,
    pub common_dir: Option<String>,
}

const GET_GIT_FOLDERS: &str = r"SELECT git_dir, common_dir FROM git_repositories WHERE project_id = ?";

/// `GetGitFolders` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn get_git_folders(conn: &Connection, project_id: &str) -> rusqlite::Result<GetGitFoldersRow> {
    let mut stmt = conn.prepare_cached(GET_GIT_FOLDERS)?;
    stmt.query_row(rusqlite::params![project_id], |r| {
        Ok(GetGitFoldersRow {
            git_dir: r.get(0)?,
            common_dir: r.get(1)?,
        })
    })
}

/// Row of [`list_git_remotes`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListGitRemotesRow {
    pub name: String,
    pub fetch_url: String,
    pub push_url: String,
}

const LIST_GIT_REMOTES: &str = r"SELECT name, fetch_url, COALESCE(push_url, '') AS push_url
FROM git_remotes WHERE repository_id = ? ORDER BY name";

/// `ListGitRemotes` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_git_remotes(conn: &Connection, repository_id: &str) -> rusqlite::Result<Vec<ListGitRemotesRow>> {
    let mut stmt = conn.prepare_cached(LIST_GIT_REMOTES)?;
    stmt.query_map(rusqlite::params![repository_id], |r| {
        Ok(ListGitRemotesRow {
            name: r.get(0)?,
            fetch_url: r.get(1)?,
            push_url: r.get(2)?,
        })
    })?
    .collect()
}

/// Row of [`list_status_repositories`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListStatusRepositoriesRow {
    pub id: String,
    pub path: String,
    pub is_favorite: i64,
}

const LIST_STATUS_REPOSITORIES: &str = r"
SELECT p.id, p.path, p.is_favorite
FROM projects p
JOIN git_repositories r ON r.project_id = p.id
WHERE p.status IN ('active', 'archived', 'hidden') AND r.kind != 'bare'
ORDER BY p.is_favorite DESC, p.last_opened_at DESC, p.path_key";

/// `ListStatusRepositories` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_status_repositories(conn: &Connection) -> rusqlite::Result<Vec<ListStatusRepositoriesRow>> {
    let mut stmt = conn.prepare_cached(LIST_STATUS_REPOSITORIES)?;
    stmt.query_map(rusqlite::params![], |r| {
        Ok(ListStatusRepositoriesRow {
            id: r.get(0)?,
            path: r.get(1)?,
            is_favorite: r.get(2)?,
        })
    })?
    .collect()
}

/// Row of [`list_watch_targets`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListWatchTargetsRow {
    pub id: String,
    pub path: String,
    pub git_dir: String,
    pub common_dir: Option<String>,
}

const LIST_WATCH_TARGETS: &str = r"SELECT p.id, p.path, r.git_dir, r.common_dir
FROM projects p
JOIN git_repositories r ON r.project_id = p.id
WHERE p.status = 'active' AND r.kind != 'bare' AND (p.is_favorite = 1 OR p.last_opened_at IS NOT NULL)
ORDER BY p.is_favorite DESC, p.last_opened_at DESC, p.path_key
LIMIT ?";

/// `ListWatchTargets` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_watch_targets(conn: &Connection, limit: i64) -> rusqlite::Result<Vec<ListWatchTargetsRow>> {
    let mut stmt = conn.prepare_cached(LIST_WATCH_TARGETS)?;
    stmt.query_map(rusqlite::params![limit], |r| {
        Ok(ListWatchTargetsRow {
            id: r.get(0)?,
            path: r.get(1)?,
            git_dir: r.get(2)?,
            common_dir: r.get(3)?,
        })
    })?
    .collect()
}

/// Parameters of [`set_git_status_error`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetGitStatusErrorParams {
    pub status_error: Option<String>,
    pub status_checked_at: Option<i64>,
    pub project_id: String,
}

const SET_GIT_STATUS_ERROR: &str =
    r"UPDATE git_repositories SET status_error = ?, status_checked_at = ? WHERE project_id = ?";

/// `SetGitStatusError` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_git_status_error(conn: &Connection, arg: &SetGitStatusErrorParams) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(SET_GIT_STATUS_ERROR)?;
    stmt.execute(rusqlite::params![
        arg.status_error,
        arg.status_checked_at,
        arg.project_id
    ])
}

/// Parameters of [`set_last_commit`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetLastCommitParams {
    pub last_commit_at: Option<i64>,
    pub last_commit_subject: Option<String>,
    pub last_commit_author: Option<String>,
    pub project_id: String,
}

const SET_LAST_COMMIT: &str = r"UPDATE git_repositories SET last_commit_at = ?, last_commit_subject = ?, last_commit_author = ?
WHERE project_id = ?";

/// `SetLastCommit` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_last_commit(conn: &Connection, arg: &SetLastCommitParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_LAST_COMMIT)?;
    stmt.execute(rusqlite::params![
        arg.last_commit_at,
        arg.last_commit_subject,
        arg.last_commit_author,
        arg.project_id
    ])?;
    Ok(())
}

/// Parameters of [`update_git_status`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateGitStatusParams {
    pub head_branch: Option<String>,
    pub head_commit: Option<String>,
    pub is_detached: i64,
    pub is_unborn: i64,
    pub upstream: Option<String>,
    pub ahead: Option<i64>,
    pub behind: Option<i64>,
    pub staged_count: i64,
    pub unstaged_count: i64,
    pub untracked_count: i64,
    pub conflict_count: i64,
    pub checked_at: Option<i64>,
    pub project_id: String,
}

const UPDATE_GIT_STATUS: &str = r"UPDATE git_repositories SET
    head_branch       = ?1,
    head_commit       = ?2,
    is_detached       = ?3,
    is_unborn         = ?4,
    upstream          = ?5,
    ahead             = ?6,
    behind            = ?7,
    staged_count      = ?8,
    unstaged_count    = ?9,
    untracked_count   = ?10,
    conflict_count    = ?11,
    status_checked_at = ?12,
    status_error      = NULL
WHERE project_id = ?13";

/// `UpdateGitStatus` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn update_git_status(conn: &Connection, arg: &UpdateGitStatusParams) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(UPDATE_GIT_STATUS)?;
    stmt.execute(rusqlite::params![
        arg.head_branch,
        arg.head_commit,
        arg.is_detached,
        arg.is_unborn,
        arg.upstream,
        arg.ahead,
        arg.behind,
        arg.staged_count,
        arg.unstaged_count,
        arg.untracked_count,
        arg.conflict_count,
        arg.checked_at,
        arg.project_id
    ])
}

/// Every query of the file, for the test that prepares them.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("GetGitRepositoryID", GET_GIT_REPOSITORY_ID),
    ("GetLastCommit", GET_LAST_COMMIT),
    ("GetStatusRepository", GET_STATUS_REPOSITORY),
    ("GetGitFolders", GET_GIT_FOLDERS),
    ("ListGitRemotes", LIST_GIT_REMOTES),
    ("ListStatusRepositories", LIST_STATUS_REPOSITORIES),
    ("ListWatchTargets", LIST_WATCH_TARGETS),
    ("SetGitStatusError", SET_GIT_STATUS_ERROR),
    ("SetLastCommit", SET_LAST_COMMIT),
    ("UpdateGitStatus", UPDATE_GIT_STATUS),
];
