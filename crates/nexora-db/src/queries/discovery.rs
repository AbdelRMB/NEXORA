//! Queries of the `discovery` domain.

use rusqlite::Connection;

use super::models::{DiscoveryRoot, DiscoveryRun, DiscoveryVolume, IgnoredPath};

const CLOSE_INTERRUPTED_RUNS: &str = r"UPDATE discovery_runs SET status = 'cancelled', finished_at = ?
WHERE status IN ('running', 'paused')";

/// `CloseInterruptedRuns` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn close_interrupted_runs(conn: &Connection, finished_at: Option<i64>) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(CLOSE_INTERRUPTED_RUNS)?;
    stmt.execute(rusqlite::params![finished_at])?;
    Ok(())
}

/// Parameters of [`delete_default_exclusion`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeleteDefaultExclusionParams {
    pub kind: String,
    pub pattern: String,
}

const DELETE_DEFAULT_EXCLUSION: &str =
    r"DELETE FROM discovery_exclusions WHERE is_default = 1 AND kind = ? AND pattern = ?";

/// `DeleteDefaultExclusion` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn delete_default_exclusion(
    conn: &Connection,
    arg: &DeleteDefaultExclusionParams,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(DELETE_DEFAULT_EXCLUSION)?;
    stmt.execute(rusqlite::params![arg.kind, arg.pattern])?;
    Ok(())
}

const DELETE_EXCLUSION: &str = r"DELETE FROM discovery_exclusions WHERE id = ? AND is_default = 0";

/// `DeleteExclusion` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn delete_exclusion(conn: &Connection, id: &str) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(DELETE_EXCLUSION)?;
    stmt.execute(rusqlite::params![id])
}

const DELETE_GIT_REMOTES: &str = r"DELETE FROM git_remotes WHERE repository_id = ?";

/// `DeleteGitRemotes` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn delete_git_remotes(conn: &Connection, repository_id: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(DELETE_GIT_REMOTES)?;
    stmt.execute(rusqlite::params![repository_id])?;
    Ok(())
}

const DELETE_GIT_REPOSITORY: &str = r"DELETE FROM git_repositories WHERE project_id = ?";

/// `DeleteGitRepository` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn delete_git_repository(conn: &Connection, project_id: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(DELETE_GIT_REPOSITORY)?;
    stmt.execute(rusqlite::params![project_id])?;
    Ok(())
}

const DELETE_IGNORED_PATH: &str = r"DELETE FROM ignored_paths WHERE path_key = ?";

/// `DeleteIgnoredPath` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn delete_ignored_path(conn: &Connection, path_key: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(DELETE_IGNORED_PATH)?;
    stmt.execute(rusqlite::params![path_key])?;
    Ok(())
}

const DELETE_PROJECT: &str = r"DELETE FROM projects WHERE id = ?";

/// `DeleteProject` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn delete_project(conn: &Connection, id: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(DELETE_PROJECT)?;
    stmt.execute(rusqlite::params![id])?;
    Ok(())
}

const DELETE_PROJECT_MODULES: &str = r"DELETE FROM project_modules WHERE project_id = ?";

/// `DeleteProjectModules` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn delete_project_modules(conn: &Connection, project_id: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(DELETE_PROJECT_MODULES)?;
    stmt.execute(rusqlite::params![project_id])?;
    Ok(())
}

const DELETE_PROJECT_TECHNOLOGIES: &str = r"DELETE FROM project_technologies WHERE project_id = ?";

/// `DeleteProjectTechnologies` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn delete_project_technologies(conn: &Connection, project_id: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(DELETE_PROJECT_TECHNOLOGIES)?;
    stmt.execute(rusqlite::params![project_id])?;
    Ok(())
}

const DELETE_ROOT: &str = r"DELETE FROM discovery_roots WHERE id = ?";

/// `DeleteRoot` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn delete_root(conn: &Connection, id: &str) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(DELETE_ROOT)?;
    stmt.execute(rusqlite::params![id])
}

/// Parameters of [`finish_run`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FinishRunParams {
    pub status: String,
    pub finished_at: Option<i64>,
    pub dirs_visited: i64,
    pub dirs_pruned: i64,
    pub access_denied: i64,
    pub repos_found: i64,
    pub github_found: i64,
    pub projects_found: i64,
    pub error_code: Option<String>,
    pub id: String,
}

const FINISH_RUN: &str = r"UPDATE discovery_runs SET
    status = ?, finished_at = ?, dirs_visited = ?, dirs_pruned = ?, access_denied = ?,
    repos_found = ?, github_found = ?, projects_found = ?, error_code = ?
WHERE id = ?";

/// `FinishRun` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn finish_run(conn: &Connection, arg: &FinishRunParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(FINISH_RUN)?;
    stmt.execute(rusqlite::params![
        arg.status,
        arg.finished_at,
        arg.dirs_visited,
        arg.dirs_pruned,
        arg.access_denied,
        arg.repos_found,
        arg.github_found,
        arg.projects_found,
        arg.error_code,
        arg.id
    ])?;
    Ok(())
}

const GET_IGNORED_PATH: &str =
    r"SELECT path_key, path, reason, created_at FROM ignored_paths WHERE path_key = ?";

/// `GetIgnoredPath` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn get_ignored_path(conn: &Connection, path_key: &str) -> rusqlite::Result<IgnoredPath> {
    let mut stmt = conn.prepare_cached(GET_IGNORED_PATH)?;
    stmt.query_row(rusqlite::params![path_key], |r| {
        Ok(IgnoredPath {
            path_key: r.get(0)?,
            path: r.get(1)?,
            reason: r.get(2)?,
            created_at: r.get(3)?,
        })
    })
}

/// Row of [`get_project_by_path_key`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GetProjectByPathKeyRow {
    pub id: String,
    pub status: String,
}

const GET_PROJECT_BY_PATH_KEY: &str = r"
SELECT id, status FROM projects WHERE path_key = ?";

/// `GetProjectByPathKey` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn get_project_by_path_key(
    conn: &Connection,
    path_key: &str,
) -> rusqlite::Result<GetProjectByPathKeyRow> {
    let mut stmt = conn.prepare_cached(GET_PROJECT_BY_PATH_KEY)?;
    stmt.query_row(rusqlite::params![path_key], |r| {
        Ok(GetProjectByPathKeyRow {
            id: r.get(0)?,
            status: r.get(1)?,
        })
    })
}

/// Row of [`get_project_path`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GetProjectPathRow {
    pub path: String,
    pub path_key: String,
    pub source: String,
}

const GET_PROJECT_PATH: &str = r"SELECT path, path_key, source FROM projects WHERE id = ?";

/// `GetProjectPath` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn get_project_path(conn: &Connection, id: &str) -> rusqlite::Result<GetProjectPathRow> {
    let mut stmt = conn.prepare_cached(GET_PROJECT_PATH)?;
    stmt.query_row(rusqlite::params![id], |r| {
        Ok(GetProjectPathRow {
            path: r.get(0)?,
            path_key: r.get(1)?,
            source: r.get(2)?,
        })
    })
}

/// Row of [`get_project_to_verify`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GetProjectToVerifyRow {
    pub id: String,
    pub path: String,
    pub path_key: String,
    pub source: String,
    pub status: String,
}

const GET_PROJECT_TO_VERIFY: &str = r"SELECT id, path, path_key, source, status FROM projects WHERE id = ?";

/// `GetProjectToVerify` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn get_project_to_verify(conn: &Connection, id: &str) -> rusqlite::Result<GetProjectToVerifyRow> {
    let mut stmt = conn.prepare_cached(GET_PROJECT_TO_VERIFY)?;
    stmt.query_row(rusqlite::params![id], |r| {
        Ok(GetProjectToVerifyRow {
            id: r.get(0)?,
            path: r.get(1)?,
            path_key: r.get(2)?,
            source: r.get(3)?,
            status: r.get(4)?,
        })
    })
}

/// Parameters of [`insert_discovered_project`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InsertDiscoveredProjectParams {
    pub id: String,
    pub name: String,
    pub path: String,
    pub path_key: String,
    pub source: String,
    pub is_git: i64,
    pub volume_id: Option<String>,
    pub last_modified_at: Option<i64>,
    pub last_seen_at: Option<i64>,
    pub last_seen_run_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

const INSERT_DISCOVERED_PROJECT: &str = r"INSERT INTO projects (id, name, path, path_key, source, status, is_git, volume_id,
                      last_modified_at, last_seen_at, last_seen_run_id, created_at, updated_at)
VALUES (?, ?, ?, ?, ?, 'active', ?, ?, ?, ?, ?, ?, ?)";

/// `InsertDiscoveredProject` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn insert_discovered_project(
    conn: &Connection,
    arg: &InsertDiscoveredProjectParams,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(INSERT_DISCOVERED_PROJECT)?;
    stmt.execute(rusqlite::params![
        arg.id,
        arg.name,
        arg.path,
        arg.path_key,
        arg.source,
        arg.is_git,
        arg.volume_id,
        arg.last_modified_at,
        arg.last_seen_at,
        arg.last_seen_run_id,
        arg.created_at,
        arg.updated_at
    ])?;
    Ok(())
}

/// Parameters of [`insert_exclusion`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InsertExclusionParams {
    pub id: String,
    pub kind: String,
    pub pattern: String,
    pub scope_path: Option<String>,
    pub scope_key: String,
    pub created_at: i64,
}

const INSERT_EXCLUSION: &str = r"INSERT INTO discovery_exclusions (id, kind, pattern, scope_path, scope_key, is_default, enabled, created_at)
VALUES (?, ?, ?, ?, ?, 0, 1, ?)
ON CONFLICT DO NOTHING";

/// `InsertExclusion` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn insert_exclusion(conn: &Connection, arg: &InsertExclusionParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(INSERT_EXCLUSION)?;
    stmt.execute(rusqlite::params![
        arg.id,
        arg.kind,
        arg.pattern,
        arg.scope_path,
        arg.scope_key,
        arg.created_at
    ])?;
    Ok(())
}

/// Parameters of [`insert_git_remote`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InsertGitRemoteParams {
    pub id: String,
    pub repository_id: String,
    pub name: String,
    pub fetch_url: String,
    pub push_url: Option<String>,
    pub provider: String,
    pub host: Option<String>,
    pub owner: Option<String>,
    pub repo_name: Option<String>,
    pub repo_key: Option<String>,
    pub is_primary: i64,
}

const INSERT_GIT_REMOTE: &str = r"INSERT INTO git_remotes (id, repository_id, name, fetch_url, push_url, provider, host, owner,
                         repo_name, repo_key, is_primary)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";

/// `InsertGitRemote` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn insert_git_remote(conn: &Connection, arg: &InsertGitRemoteParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(INSERT_GIT_REMOTE)?;
    stmt.execute(rusqlite::params![
        arg.id,
        arg.repository_id,
        arg.name,
        arg.fetch_url,
        arg.push_url,
        arg.provider,
        arg.host,
        arg.owner,
        arg.repo_name,
        arg.repo_key,
        arg.is_primary
    ])?;
    Ok(())
}

/// Parameters of [`insert_ignored_path`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InsertIgnoredPathParams {
    pub path_key: String,
    pub path: String,
    pub reason: String,
    pub created_at: i64,
}

const INSERT_IGNORED_PATH: &str = r"INSERT INTO ignored_paths (path_key, path, reason, created_at) VALUES (?, ?, ?, ?)
ON CONFLICT (path_key) DO NOTHING";

/// `InsertIgnoredPath` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn insert_ignored_path(conn: &Connection, arg: &InsertIgnoredPathParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(INSERT_IGNORED_PATH)?;
    stmt.execute(rusqlite::params![
        arg.path_key,
        arg.path,
        arg.reason,
        arg.created_at
    ])?;
    Ok(())
}

/// Parameters of [`insert_project_module`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InsertProjectModuleParams {
    pub project_id: String,
    pub path: String,
}

const INSERT_PROJECT_MODULE: &str =
    r"INSERT INTO project_modules (project_id, path) VALUES (?, ?) ON CONFLICT DO NOTHING";

/// `InsertProjectModule` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn insert_project_module(conn: &Connection, arg: &InsertProjectModuleParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(INSERT_PROJECT_MODULE)?;
    stmt.execute(rusqlite::params![arg.project_id, arg.path])?;
    Ok(())
}

/// Parameters of [`insert_project_technology`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InsertProjectTechnologyParams {
    pub project_id: String,
    pub technology: String,
    pub source_file: Option<String>,
    pub confidence: f64,
}

const INSERT_PROJECT_TECHNOLOGY: &str = r"INSERT INTO project_technologies (project_id, technology, source_file, confidence) VALUES (?, ?, ?, ?)
ON CONFLICT DO NOTHING";

/// `InsertProjectTechnology` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn insert_project_technology(
    conn: &Connection,
    arg: &InsertProjectTechnologyParams,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(INSERT_PROJECT_TECHNOLOGY)?;
    stmt.execute(rusqlite::params![
        arg.project_id,
        arg.technology,
        arg.source_file,
        arg.confidence
    ])?;
    Ok(())
}

/// Parameters of [`insert_root`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InsertRootParams {
    pub id: String,
    pub path: String,
    pub path_key: String,
    pub created_at: i64,
}

const INSERT_ROOT: &str = r"INSERT INTO discovery_roots (id, path, path_key, enabled, created_at) VALUES (?, ?, ?, 1, ?)
ON CONFLICT (path_key) DO NOTHING";

/// `InsertRoot` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn insert_root(conn: &Connection, arg: &InsertRootParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(INSERT_ROOT)?;
    stmt.execute(rusqlite::params![arg.id, arg.path, arg.path_key, arg.created_at])?;
    Ok(())
}

/// Parameters of [`insert_run`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InsertRunParams {
    pub id: String,
    pub mode: String,
    pub started_at: i64,
}

const INSERT_RUN: &str = r"
INSERT INTO discovery_runs (id, mode, status, started_at) VALUES (?, ?, 'running', ?)";

/// `InsertRun` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn insert_run(conn: &Connection, arg: &InsertRunParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(INSERT_RUN)?;
    stmt.execute(rusqlite::params![arg.id, arg.mode, arg.started_at])?;
    Ok(())
}

/// Row of [`list_discovered_projects`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListDiscoveredProjectsRow {
    pub id: String,
    pub name: String,
    pub path: String,
    pub source: String,
    pub status: String,
    pub is_git: i64,
    pub last_modified_at: Option<i64>,
    pub last_seen_at: Option<i64>,
    pub created_at: i64,
    pub repo_kind: String,
    pub head_branch: String,
    pub provider: String,
    pub host: String,
    pub owner: String,
    pub repo_name: String,
    pub clones: i64,
    pub technologies: String,
}

const LIST_DISCOVERED_PROJECTS: &str = r"SELECT p.id, p.name, p.path, p.source, p.status, p.is_git, p.last_modified_at, p.last_seen_at, p.created_at,
       CAST(COALESCE(r.kind, '') AS TEXT) AS repo_kind,
       CAST(COALESCE(r.head_branch, '') AS TEXT) AS head_branch,
       CAST(COALESCE(m.provider, '') AS TEXT) AS provider,
       CAST(COALESCE(m.host, '') AS TEXT) AS host,
       CAST(COALESCE(m.owner, '') AS TEXT) AS owner,
       CAST(COALESCE(m.repo_name, '') AS TEXT) AS repo_name,
       CAST((SELECT COUNT(*) FROM git_remotes c
             WHERE m.repo_key IS NOT NULL AND c.repo_key = m.repo_key AND c.is_primary = 1) AS INTEGER) AS clones,
       CAST(COALESCE((SELECT group_concat(t.technology, ',') FROM project_technologies t
                      WHERE t.project_id = p.id), '') AS TEXT) AS technologies
FROM projects p
LEFT JOIN git_repositories r ON r.project_id = p.id
LEFT JOIN git_remotes m ON m.repository_id = r.id AND m.is_primary = 1
WHERE p.status IN ('active', 'missing', 'volume_unavailable')
ORDER BY p.created_at DESC, p.path_key
LIMIT ?";

/// `ListDiscoveredProjects` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_discovered_projects(
    conn: &Connection,
    limit: i64,
) -> rusqlite::Result<Vec<ListDiscoveredProjectsRow>> {
    let mut stmt = conn.prepare_cached(LIST_DISCOVERED_PROJECTS)?;
    stmt.query_map(rusqlite::params![limit], |r| {
        Ok(ListDiscoveredProjectsRow {
            id: r.get(0)?,
            name: r.get(1)?,
            path: r.get(2)?,
            source: r.get(3)?,
            status: r.get(4)?,
            is_git: r.get(5)?,
            last_modified_at: r.get(6)?,
            last_seen_at: r.get(7)?,
            created_at: r.get(8)?,
            repo_kind: r.get(9)?,
            head_branch: r.get(10)?,
            provider: r.get(11)?,
            host: r.get(12)?,
            owner: r.get(13)?,
            repo_name: r.get(14)?,
            clones: r.get(15)?,
            technologies: r.get(16)?,
        })
    })?
    .collect()
}

/// Row of [`list_exclusions`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListExclusionsRow {
    pub id: String,
    pub kind: String,
    pub pattern: String,
    pub scope_path: Option<String>,
    pub is_default: i64,
    pub enabled: i64,
    pub created_at: i64,
}

const LIST_EXCLUSIONS: &str = r"
SELECT id, kind, pattern, scope_path, is_default, enabled, created_at
FROM discovery_exclusions ORDER BY kind, pattern";

/// `ListExclusions` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_exclusions(conn: &Connection) -> rusqlite::Result<Vec<ListExclusionsRow>> {
    let mut stmt = conn.prepare_cached(LIST_EXCLUSIONS)?;
    stmt.query_map(rusqlite::params![], |r| {
        Ok(ListExclusionsRow {
            id: r.get(0)?,
            kind: r.get(1)?,
            pattern: r.get(2)?,
            scope_path: r.get(3)?,
            is_default: r.get(4)?,
            enabled: r.get(5)?,
            created_at: r.get(6)?,
        })
    })?
    .collect()
}

const LIST_IGNORED_PATH_KEYS: &str = r"
SELECT path_key FROM ignored_paths";

/// `ListIgnoredPathKeys` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_ignored_path_keys(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(LIST_IGNORED_PATH_KEYS)?;
    stmt.query_map(rusqlite::params![], |r| r.get(0))?.collect()
}

const LIST_IGNORED_PATHS: &str =
    r"SELECT path_key, path, reason, created_at FROM ignored_paths ORDER BY path";

/// `ListIgnoredPaths` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_ignored_paths(conn: &Connection) -> rusqlite::Result<Vec<IgnoredPath>> {
    let mut stmt = conn.prepare_cached(LIST_IGNORED_PATHS)?;
    stmt.query_map(rusqlite::params![], |r| {
        Ok(IgnoredPath {
            path_key: r.get(0)?,
            path: r.get(1)?,
            reason: r.get(2)?,
            created_at: r.get(3)?,
        })
    })?
    .collect()
}

/// Parameters of [`list_language_candidates`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListLanguageCandidatesParams {
    pub before: Option<i64>,
    pub max: i64,
}

/// Row of [`list_language_candidates`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListLanguageCandidatesRow {
    pub id: String,
    pub path: String,
    pub technologies_json: String,
}

const LIST_LANGUAGE_CANDIDATES: &str = r"SELECT p.id, p.path,
       CAST((SELECT json_group_array(t.technology) FROM project_technologies t
             WHERE t.project_id = p.id) AS TEXT) AS technologies_json
FROM projects p
WHERE p.status = 'active' AND (p.language_checked_at IS NULL OR p.language_checked_at < ?1)
ORDER BY p.is_favorite DESC, p.last_opened_at DESC, p.language_checked_at IS NOT NULL, p.path_key
LIMIT ?2";

/// `ListLanguageCandidates` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_language_candidates(
    conn: &Connection,
    arg: &ListLanguageCandidatesParams,
) -> rusqlite::Result<Vec<ListLanguageCandidatesRow>> {
    let mut stmt = conn.prepare_cached(LIST_LANGUAGE_CANDIDATES)?;
    stmt.query_map(rusqlite::params![arg.before, arg.max], |r| {
        Ok(ListLanguageCandidatesRow {
            id: r.get(0)?,
            path: r.get(1)?,
            technologies_json: r.get(2)?,
        })
    })?
    .collect()
}

/// Row of [`list_projects_to_verify`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListProjectsToVerifyRow {
    pub id: String,
    pub path: String,
    pub path_key: String,
    pub source: String,
    pub status: String,
}

/// Row of [`list_project_paths`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListProjectPathsRow {
    pub id: String,
    pub path: String,
}

const LIST_PROJECT_PATHS: &str = r"SELECT id, path FROM projects ORDER BY path_key";

/// `ListProjectPaths` (`:many`): every project, whatever its status.
///
/// # Errors
///
/// SQLite errors.
pub fn list_project_paths(conn: &Connection) -> rusqlite::Result<Vec<ListProjectPathsRow>> {
    let mut stmt = conn.prepare_cached(LIST_PROJECT_PATHS)?;
    stmt.query_map(rusqlite::params![], |r| {
        Ok(ListProjectPathsRow {
            id: r.get(0)?,
            path: r.get(1)?,
        })
    })?
    .collect()
}

const LIST_PROJECTS_TO_VERIFY: &str = r"SELECT id, path, path_key, source, status FROM projects
WHERE status IN ('active', 'missing', 'volume_unavailable') ORDER BY path_key";

/// `ListProjectsToVerify` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_projects_to_verify(conn: &Connection) -> rusqlite::Result<Vec<ListProjectsToVerifyRow>> {
    let mut stmt = conn.prepare_cached(LIST_PROJECTS_TO_VERIFY)?;
    stmt.query_map(rusqlite::params![], |r| {
        Ok(ListProjectsToVerifyRow {
            id: r.get(0)?,
            path: r.get(1)?,
            path_key: r.get(2)?,
            source: r.get(3)?,
            status: r.get(4)?,
        })
    })?
    .collect()
}

const LIST_ROOTS: &str = r"
SELECT id, path, path_key, enabled, created_at FROM discovery_roots ORDER BY path_key";

/// `ListRoots` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_roots(conn: &Connection) -> rusqlite::Result<Vec<DiscoveryRoot>> {
    let mut stmt = conn.prepare_cached(LIST_ROOTS)?;
    stmt.query_map(rusqlite::params![], |r| {
        Ok(DiscoveryRoot {
            id: r.get(0)?,
            path: r.get(1)?,
            path_key: r.get(2)?,
            enabled: r.get(3)?,
            created_at: r.get(4)?,
        })
    })?
    .collect()
}

const LIST_RUNS: &str = r"SELECT id, mode, status, started_at, finished_at, dirs_visited, dirs_pruned, access_denied,
       repos_found, github_found, projects_found, error_code
FROM discovery_runs ORDER BY started_at DESC LIMIT ?";

/// `ListRuns` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_runs(conn: &Connection, limit: i64) -> rusqlite::Result<Vec<DiscoveryRun>> {
    let mut stmt = conn.prepare_cached(LIST_RUNS)?;
    stmt.query_map(rusqlite::params![limit], |r| {
        Ok(DiscoveryRun {
            id: r.get(0)?,
            mode: r.get(1)?,
            status: r.get(2)?,
            started_at: r.get(3)?,
            finished_at: r.get(4)?,
            dirs_visited: r.get(5)?,
            dirs_pruned: r.get(6)?,
            access_denied: r.get(7)?,
            repos_found: r.get(8)?,
            github_found: r.get(9)?,
            projects_found: r.get(10)?,
            error_code: r.get(11)?,
        })
    })?
    .collect()
}

const PURGE_RUNS: &str = r"DELETE FROM discovery_runs
WHERE started_at < ? AND status NOT IN ('running', 'paused')
  AND id NOT IN (SELECT id FROM discovery_runs ORDER BY started_at DESC LIMIT 10)";

/// `PurgeRuns` (`:execrows`): the last ten always stay.
///
/// # Errors
///
/// SQLite errors.
pub fn purge_runs(conn: &Connection, started_at: i64) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(PURGE_RUNS)?;
    stmt.execute(rusqlite::params![started_at])
}

/// Row of [`list_unseen_active_projects`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListUnseenActiveProjectsRow {
    pub id: String,
    pub path: String,
    pub path_key: String,
    pub volume_id: Option<String>,
}

const LIST_UNSEEN_ACTIVE_PROJECTS: &str = r"SELECT id, path, path_key, volume_id FROM projects
WHERE source = 'discovered' AND status = 'active'
  AND (last_seen_run_id IS NULL OR last_seen_run_id != ?)";

/// `ListUnseenActiveProjects` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_unseen_active_projects(
    conn: &Connection,
    last_seen_run_id: Option<&str>,
) -> rusqlite::Result<Vec<ListUnseenActiveProjectsRow>> {
    let mut stmt = conn.prepare_cached(LIST_UNSEEN_ACTIVE_PROJECTS)?;
    stmt.query_map(rusqlite::params![last_seen_run_id], |r| {
        Ok(ListUnseenActiveProjectsRow {
            id: r.get(0)?,
            path: r.get(1)?,
            path_key: r.get(2)?,
            volume_id: r.get(3)?,
        })
    })?
    .collect()
}

const LIST_VOLUMES: &str = r"SELECT id, serial, mount_path, label, kind, filesystem, is_ssd, included, last_seen_at, last_scanned_at
FROM discovery_volumes ORDER BY mount_path";

/// `ListVolumes` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_volumes(conn: &Connection) -> rusqlite::Result<Vec<DiscoveryVolume>> {
    let mut stmt = conn.prepare_cached(LIST_VOLUMES)?;
    stmt.query_map(rusqlite::params![], |r| {
        Ok(DiscoveryVolume {
            id: r.get(0)?,
            serial: r.get(1)?,
            mount_path: r.get(2)?,
            label: r.get(3)?,
            kind: r.get(4)?,
            filesystem: r.get(5)?,
            is_ssd: r.get(6)?,
            included: r.get(7)?,
            last_seen_at: r.get(8)?,
            last_scanned_at: r.get(9)?,
        })
    })?
    .collect()
}

/// Parameters of [`mark_volume_projects_unavailable`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MarkVolumeProjectsUnavailableParams {
    pub updated_at: i64,
    pub volume_id: Option<String>,
}

const MARK_VOLUME_PROJECTS_UNAVAILABLE: &str = r"UPDATE projects SET status = 'volume_unavailable', updated_at = ?
WHERE volume_id = ? AND status = 'active'";

/// `MarkVolumeProjectsUnavailable` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn mark_volume_projects_unavailable(
    conn: &Connection,
    arg: &MarkVolumeProjectsUnavailableParams,
) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(MARK_VOLUME_PROJECTS_UNAVAILABLE)?;
    stmt.execute(rusqlite::params![arg.updated_at, arg.volume_id])
}

/// Parameters of [`set_default_exclusion`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetDefaultExclusionParams {
    pub id: String,
    pub kind: String,
    pub pattern: String,
    pub created_at: i64,
}

const SET_DEFAULT_EXCLUSION: &str = r"INSERT INTO discovery_exclusions (id, kind, pattern, scope_key, is_default, enabled, created_at)
VALUES (?, ?, ?, '', 1, 0, ?)
ON CONFLICT (kind, pattern, scope_key) DO UPDATE SET enabled = 0";

/// `SetDefaultExclusion` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_default_exclusion(conn: &Connection, arg: &SetDefaultExclusionParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_DEFAULT_EXCLUSION)?;
    stmt.execute(rusqlite::params![arg.id, arg.kind, arg.pattern, arg.created_at])?;
    Ok(())
}

/// Parameters of [`set_detected_language`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetDetectedLanguageParams {
    pub language: Option<String>,
    pub checked_at: Option<i64>,
    pub id: String,
}

const SET_DETECTED_LANGUAGE: &str = r"UPDATE projects SET detected_language = ?1, language_checked_at = ?2
WHERE id = ?3";

/// `SetDetectedLanguage` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_detected_language(conn: &Connection, arg: &SetDetectedLanguageParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_DETECTED_LANGUAGE)?;
    stmt.execute(rusqlite::params![arg.language, arg.checked_at, arg.id])?;
    Ok(())
}

/// Parameters of [`set_project_parent`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetProjectParentParams {
    pub parent_key: Option<String>,
    pub id: String,
}

const SET_PROJECT_PARENT: &str = r"UPDATE projects
SET parent_project_id = (SELECT parent.id FROM projects AS parent WHERE parent.path_key = ?1)
WHERE projects.id = ?2";

/// `SetProjectParent` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_project_parent(conn: &Connection, arg: &SetProjectParentParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_PROJECT_PARENT)?;
    stmt.execute(rusqlite::params![arg.parent_key, arg.id])?;
    Ok(())
}

/// Parameters of [`set_project_status`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetProjectStatusParams {
    pub status: String,
    pub updated_at: i64,
    pub id: String,
}

const SET_PROJECT_STATUS: &str = r"UPDATE projects SET status = ?, updated_at = ? WHERE id = ?";

/// `SetProjectStatus` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_project_status(conn: &Connection, arg: &SetProjectStatusParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_PROJECT_STATUS)?;
    stmt.execute(rusqlite::params![arg.status, arg.updated_at, arg.id])?;
    Ok(())
}

/// Parameters of [`set_run_status`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetRunStatusParams {
    pub status: String,
    pub id: String,
}

const SET_RUN_STATUS: &str = r"UPDATE discovery_runs SET status = ? WHERE id = ?";

/// `SetRunStatus` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_run_status(conn: &Connection, arg: &SetRunStatusParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_RUN_STATUS)?;
    stmt.execute(rusqlite::params![arg.status, arg.id])?;
    Ok(())
}

/// Parameters of [`set_volume_included`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetVolumeIncludedParams {
    pub included: i64,
    pub id: String,
}

const SET_VOLUME_INCLUDED: &str = r"UPDATE discovery_volumes SET included = ? WHERE id = ?";

/// `SetVolumeIncluded` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_volume_included(conn: &Connection, arg: &SetVolumeIncludedParams) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(SET_VOLUME_INCLUDED)?;
    stmt.execute(rusqlite::params![arg.included, arg.id])
}

/// Parameters of [`set_volume_scanned`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetVolumeScannedParams {
    pub last_scanned_at: Option<i64>,
    pub id: String,
}

const SET_VOLUME_SCANNED: &str = r"UPDATE discovery_volumes SET last_scanned_at = ? WHERE id = ?";

/// `SetVolumeScanned` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_volume_scanned(conn: &Connection, arg: &SetVolumeScannedParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_VOLUME_SCANNED)?;
    stmt.execute(rusqlite::params![arg.last_scanned_at, arg.id])?;
    Ok(())
}

/// Parameters of [`set_workspace_kind`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetWorkspaceKindParams {
    pub kind: Option<String>,
    pub id: String,
}

const SET_WORKSPACE_KIND: &str = r"UPDATE projects SET workspace_kind = ?1 WHERE id = ?2";

/// `SetWorkspaceKind` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_workspace_kind(conn: &Connection, arg: &SetWorkspaceKindParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_WORKSPACE_KIND)?;
    stmt.execute(rusqlite::params![arg.kind, arg.id])?;
    Ok(())
}

/// Parameters of [`update_discovered_project`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateDiscoveredProjectParams {
    pub path: String,
    pub is_git: i64,
    pub volume_id: Option<String>,
    pub last_modified_at: Option<i64>,
    pub last_seen_at: Option<i64>,
    pub last_seen_run_id: Option<String>,
    pub updated_at: i64,
    pub id: String,
}

const UPDATE_DISCOVERED_PROJECT: &str = r"UPDATE projects SET
    path             = ?,
    is_git           = ?,
    volume_id        = ?,
    status           = CASE WHEN status IN ('missing', 'volume_unavailable') THEN 'active' ELSE status END,
    last_modified_at = ?,
    last_seen_at     = ?,
    last_seen_run_id = ?,
    updated_at       = ?
WHERE id = ?";

/// `UpdateDiscoveredProject` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn update_discovered_project(
    conn: &Connection,
    arg: &UpdateDiscoveredProjectParams,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(UPDATE_DISCOVERED_PROJECT)?;
    stmt.execute(rusqlite::params![
        arg.path,
        arg.is_git,
        arg.volume_id,
        arg.last_modified_at,
        arg.last_seen_at,
        arg.last_seen_run_id,
        arg.updated_at,
        arg.id
    ])?;
    Ok(())
}

/// Parameters of [`update_project_path`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateProjectPathParams {
    pub path: String,
    pub path_key: String,
    pub updated_at: i64,
    pub id: String,
}

const UPDATE_PROJECT_PATH: &str = r"UPDATE projects SET path = ?, path_key = ?, updated_at = ? WHERE id = ?";

/// `UpdateProjectPath` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn update_project_path(conn: &Connection, arg: &UpdateProjectPathParams) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(UPDATE_PROJECT_PATH)?;
    stmt.execute(rusqlite::params![arg.path, arg.path_key, arg.updated_at, arg.id])
}

/// Parameters of [`upsert_git_repository`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpsertGitRepositoryParams {
    pub id: String,
    pub project_id: String,
    pub kind: String,
    pub git_dir: String,
    pub common_dir: Option<String>,
    pub head_branch: Option<String>,
    pub head_commit: Option<String>,
    pub is_detached: i64,
    pub config_includes: i64,
    pub last_activity_at: Option<i64>,
    pub origin_hash: Option<String>,
}

const UPSERT_GIT_REPOSITORY: &str = r"
INSERT INTO git_repositories (id, project_id, kind, git_dir, common_dir, head_branch, head_commit,
                              is_detached, config_includes, last_activity_at, origin_hash)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT (project_id) DO UPDATE SET
    kind             = excluded.kind,
    git_dir          = excluded.git_dir,
    common_dir       = excluded.common_dir,
    head_branch      = excluded.head_branch,
    head_commit      = excluded.head_commit,
    is_detached      = excluded.is_detached,
    config_includes  = excluded.config_includes,
    last_activity_at = excluded.last_activity_at,
    origin_hash      = excluded.origin_hash
RETURNING id";

/// `UpsertGitRepository` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn upsert_git_repository(conn: &Connection, arg: &UpsertGitRepositoryParams) -> rusqlite::Result<String> {
    let mut stmt = conn.prepare_cached(UPSERT_GIT_REPOSITORY)?;
    stmt.query_row(
        rusqlite::params![
            arg.id,
            arg.project_id,
            arg.kind,
            arg.git_dir,
            arg.common_dir,
            arg.head_branch,
            arg.head_commit,
            arg.is_detached,
            arg.config_includes,
            arg.last_activity_at,
            arg.origin_hash
        ],
        |r| r.get(0),
    )
}

/// Parameters of [`upsert_volume`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpsertVolumeParams {
    pub id: String,
    pub serial: String,
    pub mount_path: String,
    pub label: Option<String>,
    pub kind: String,
    pub filesystem: Option<String>,
    pub is_ssd: Option<i64>,
    pub included: i64,
    pub last_seen_at: i64,
}

/// Row of [`upsert_volume`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpsertVolumeRow {
    pub id: String,
    pub included: i64,
    pub last_scanned_at: Option<i64>,
}

const UPSERT_VOLUME: &str = r"
INSERT INTO discovery_volumes (id, serial, mount_path, label, kind, filesystem, is_ssd, included, last_seen_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT (serial) DO UPDATE SET
    mount_path   = excluded.mount_path,
    label        = excluded.label,
    kind         = excluded.kind,
    filesystem   = excluded.filesystem,
    is_ssd       = excluded.is_ssd,
    last_seen_at = excluded.last_seen_at
RETURNING id, included, last_scanned_at";

/// `UpsertVolume` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn upsert_volume(conn: &Connection, arg: &UpsertVolumeParams) -> rusqlite::Result<UpsertVolumeRow> {
    let mut stmt = conn.prepare_cached(UPSERT_VOLUME)?;
    stmt.query_row(
        rusqlite::params![
            arg.id,
            arg.serial,
            arg.mount_path,
            arg.label,
            arg.kind,
            arg.filesystem,
            arg.is_ssd,
            arg.included,
            arg.last_seen_at
        ],
        |r| {
            Ok(UpsertVolumeRow {
                id: r.get(0)?,
                included: r.get(1)?,
                last_scanned_at: r.get(2)?,
            })
        },
    )
}

/// Every query of the file, for the test that prepares them.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("CloseInterruptedRuns", CLOSE_INTERRUPTED_RUNS),
    ("DeleteDefaultExclusion", DELETE_DEFAULT_EXCLUSION),
    ("DeleteExclusion", DELETE_EXCLUSION),
    ("DeleteGitRemotes", DELETE_GIT_REMOTES),
    ("DeleteGitRepository", DELETE_GIT_REPOSITORY),
    ("DeleteIgnoredPath", DELETE_IGNORED_PATH),
    ("DeleteProject", DELETE_PROJECT),
    ("DeleteProjectModules", DELETE_PROJECT_MODULES),
    ("DeleteProjectTechnologies", DELETE_PROJECT_TECHNOLOGIES),
    ("DeleteRoot", DELETE_ROOT),
    ("FinishRun", FINISH_RUN),
    ("GetIgnoredPath", GET_IGNORED_PATH),
    ("GetProjectByPathKey", GET_PROJECT_BY_PATH_KEY),
    ("GetProjectPath", GET_PROJECT_PATH),
    ("GetProjectToVerify", GET_PROJECT_TO_VERIFY),
    ("InsertDiscoveredProject", INSERT_DISCOVERED_PROJECT),
    ("InsertExclusion", INSERT_EXCLUSION),
    ("InsertGitRemote", INSERT_GIT_REMOTE),
    ("InsertIgnoredPath", INSERT_IGNORED_PATH),
    ("InsertProjectModule", INSERT_PROJECT_MODULE),
    ("InsertProjectTechnology", INSERT_PROJECT_TECHNOLOGY),
    ("InsertRoot", INSERT_ROOT),
    ("InsertRun", INSERT_RUN),
    ("ListDiscoveredProjects", LIST_DISCOVERED_PROJECTS),
    ("ListExclusions", LIST_EXCLUSIONS),
    ("ListIgnoredPathKeys", LIST_IGNORED_PATH_KEYS),
    ("ListIgnoredPaths", LIST_IGNORED_PATHS),
    ("ListLanguageCandidates", LIST_LANGUAGE_CANDIDATES),
    ("ListProjectsToVerify", LIST_PROJECTS_TO_VERIFY),
    ("ListRoots", LIST_ROOTS),
    ("ListRuns", LIST_RUNS),
    ("ListUnseenActiveProjects", LIST_UNSEEN_ACTIVE_PROJECTS),
    ("ListVolumes", LIST_VOLUMES),
    ("MarkVolumeProjectsUnavailable", MARK_VOLUME_PROJECTS_UNAVAILABLE),
    ("PurgeRuns", PURGE_RUNS),
    ("SetDefaultExclusion", SET_DEFAULT_EXCLUSION),
    ("SetDetectedLanguage", SET_DETECTED_LANGUAGE),
    ("SetProjectParent", SET_PROJECT_PARENT),
    ("SetProjectStatus", SET_PROJECT_STATUS),
    ("SetRunStatus", SET_RUN_STATUS),
    ("SetVolumeIncluded", SET_VOLUME_INCLUDED),
    ("SetVolumeScanned", SET_VOLUME_SCANNED),
    ("SetWorkspaceKind", SET_WORKSPACE_KIND),
    ("UpdateDiscoveredProject", UPDATE_DISCOVERED_PROJECT),
    ("UpdateProjectPath", UPDATE_PROJECT_PATH),
    ("UpsertGitRepository", UPSERT_GIT_REPOSITORY),
    ("UpsertVolume", UPSERT_VOLUME),
];
