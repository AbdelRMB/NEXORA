//! Queries of the `github` domain.

use rusqlite::Connection;

use super::models::{GithubAccount, GithubApiCache, GithubRepository};

const CLEAR_GITHUB_CACHE: &str = r"DELETE FROM github_api_cache";

/// `ClearGitHubCache` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn clear_github_cache(conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(CLEAR_GITHUB_CACHE)?;
    stmt.execute(rusqlite::params![])?;
    Ok(())
}

const CLEAR_GITHUB_CACHE_OF: &str = r"DELETE FROM github_api_cache
WHERE instr(lower(key) || '/', '/repos/' || lower(?1) || '/') > 0
   OR instr(lower(key), '/repos/' || lower(?1) || '?') > 0";

/// `ClearGitHubCacheOf` (`:execrows`): the answers about one repository
/// (`owner/name`).
///
/// # Errors
///
/// SQLite errors.
pub fn clear_github_cache_of(conn: &Connection, repository: &str) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(CLEAR_GITHUB_CACHE_OF)?;
    stmt.execute(rusqlite::params![repository])
}

const GITHUB_CACHE_SIZE: &str = r"SELECT COALESCE(SUM(LENGTH(body)), 0) FROM github_api_cache";

/// `GitHubCacheSize` (`:one`): the bytes of the answers kept.
///
/// # Errors
///
/// SQLite errors.
pub fn github_cache_size(conn: &Connection) -> rusqlite::Result<i64> {
    let mut stmt = conn.prepare_cached(GITHUB_CACHE_SIZE)?;
    stmt.query_row([], |r| r.get(0))
}

const TRIM_GITHUB_CACHE: &str = r"DELETE FROM github_api_cache WHERE key IN (
  SELECT key FROM (
    SELECT key, SUM(LENGTH(body)) OVER (ORDER BY fetched_at DESC, key) AS kept FROM github_api_cache
  ) WHERE kept > ?
)";

/// `TrimGitHubCache` (`:execrows`): keeps the newest answers, up to
/// `bytes`.
///
/// # Errors
///
/// SQLite errors.
pub fn trim_github_cache(conn: &Connection, bytes: i64) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(TRIM_GITHUB_CACHE)?;
    stmt.execute(rusqlite::params![bytes])
}

const CLEAR_GITHUB_REPOSITORIES: &str = r"DELETE FROM github_repositories";

/// `ClearGitHubRepositories` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn clear_github_repositories(conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(CLEAR_GITHUB_REPOSITORIES)?;
    stmt.execute(rusqlite::params![])?;
    Ok(())
}

const COUNT_LOCAL_ONLY_REPOSITORIES: &str = r"SELECT COUNT(*) FROM git_repositories r
JOIN projects p ON p.id = r.project_id
WHERE p.status IN ('active', 'archived', 'hidden')
  AND NOT EXISTS (SELECT 1 FROM git_remotes m WHERE m.repository_id = r.id AND m.provider = 'github')";

/// `CountLocalOnlyRepositories` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn count_local_only_repositories(conn: &Connection) -> rusqlite::Result<i64> {
    let mut stmt = conn.prepare_cached(COUNT_LOCAL_ONLY_REPOSITORIES)?;
    stmt.query_row(rusqlite::params![], |r| r.get(0))
}

const DELETE_GITHUB_ACCOUNTS: &str = r"DELETE FROM github_accounts";

/// `DeleteGitHubAccounts` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn delete_github_accounts(conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(DELETE_GITHUB_ACCOUNTS)?;
    stmt.execute(rusqlite::params![])?;
    Ok(())
}

const LIST_GITHUB_ACCOUNTS: &str = r"
SELECT id, login, name, avatar_url, scopes, method, secret_ref, status, created_at, checked_at, is_main
FROM github_accounts ORDER BY is_main DESC, created_at, id";

/// The accounts, the main one first.
///
/// # Errors
///
/// SQLite errors.
pub fn list_github_accounts(conn: &Connection) -> rusqlite::Result<Vec<GithubAccount>> {
    let mut stmt = conn.prepare_cached(LIST_GITHUB_ACCOUNTS)?;
    let rows = stmt.query_map(rusqlite::params![], |r| {
        Ok(GithubAccount {
            id: r.get(0)?,
            login: r.get(1)?,
            name: r.get(2)?,
            avatar_url: r.get(3)?,
            scopes: r.get(4)?,
            method: r.get(5)?,
            secret_ref: r.get(6)?,
            status: r.get(7)?,
            created_at: r.get(8)?,
            checked_at: r.get(9)?,
            is_main: r.get(10)?,
        })
    })?;
    rows.collect()
}

const DELETE_GITHUB_ACCOUNT: &str = r"DELETE FROM github_accounts WHERE id = ?";

/// Removes an account and what was chosen for it.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_github_account(conn: &Connection, id: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(DELETE_GITHUB_ACCOUNT)?;
    stmt.execute(rusqlite::params![id])?;
    Ok(())
}

const SET_MAIN_GITHUB_ACCOUNT: &str = r"UPDATE github_accounts SET is_main = (id = ?)";

/// Makes an account the main one, and the others not.
///
/// # Errors
///
/// SQLite errors.
pub fn set_main_github_account(conn: &Connection, id: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_MAIN_GITHUB_ACCOUNT)?;
    stmt.execute(rusqlite::params![id])?;
    Ok(())
}

const LIST_GITHUB_ACCOUNT_RULES: &str = r"SELECT place, account_id FROM github_account_rules ORDER BY place";

/// The account chosen for each owner (`owner`) or repository (`owner/name`),
/// in lower case.
///
/// # Errors
///
/// SQLite errors.
pub fn list_github_account_rules(conn: &Connection) -> rusqlite::Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare_cached(LIST_GITHUB_ACCOUNT_RULES)?;
    let rows = stmt.query_map(rusqlite::params![], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect()
}

const SET_GITHUB_ACCOUNT_RULE: &str = r"INSERT INTO github_account_rules (place, account_id) VALUES (?, ?)
ON CONFLICT (place) DO UPDATE SET account_id = excluded.account_id";

/// Chooses the account of an owner or a repository.
///
/// # Errors
///
/// SQLite errors.
pub fn set_github_account_rule(conn: &Connection, place: &str, account: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_GITHUB_ACCOUNT_RULE)?;
    stmt.execute(rusqlite::params![place, account])?;
    Ok(())
}

const DELETE_GITHUB_ACCOUNT_RULE: &str = r"DELETE FROM github_account_rules WHERE place = ?";

/// Forgets the account chosen for an owner or a repository.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_github_account_rule(conn: &Connection, place: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(DELETE_GITHUB_ACCOUNT_RULE)?;
    stmt.execute(rusqlite::params![place])?;
    Ok(())
}

const CLEAR_GITHUB_CACHE_FOR: &str =
    r"DELETE FROM github_api_cache WHERE substr(key, 1, length(?1) + 1) = ?1 || ' '";

/// Removes the answers read by an account.
///
/// # Errors
///
/// SQLite errors.
pub fn clear_github_cache_for(conn: &Connection, account: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(CLEAR_GITHUB_CACHE_FOR)?;
    stmt.execute(rusqlite::params![account])?;
    Ok(())
}

const GET_GITHUB_CACHE: &str = r#"
SELECT "key", etag, last_modified, body, link, fetched_at, expires_at FROM github_api_cache WHERE key = ?"#;

/// `GetGitHubCache` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn get_github_cache(conn: &Connection, key: &str) -> rusqlite::Result<GithubApiCache> {
    let mut stmt = conn.prepare_cached(GET_GITHUB_CACHE)?;
    stmt.query_row(rusqlite::params![key], |r| {
        Ok(GithubApiCache {
            key: r.get(0)?,
            etag: r.get(1)?,
            last_modified: r.get(2)?,
            body: r.get(3)?,
            link: r.get(4)?,
            fetched_at: r.get(5)?,
            expires_at: r.get(6)?,
        })
    })
}

const LIST_GITHUB_CACHED_SUBJECTS: &str = r"
SELECT body FROM github_api_cache
WHERE substr(key, 1, length(?1)) = ?1
  AND (key LIKE '% GET /repos/%/issues?%' OR key LIKE '% GET /repos/%/pulls?%' OR key LIKE '% GET /search/issues?%')
ORDER BY fetched_at DESC LIMIT ?2";

/// The cached lists of issues and pull requests whose key starts with
/// `prefix` (an account), the last read first.
///
/// # Errors
///
/// SQLite errors.
pub fn list_github_cached_subjects(
    conn: &Connection,
    prefix: &str,
    limit: i64,
) -> rusqlite::Result<Vec<Vec<u8>>> {
    let mut stmt = conn.prepare_cached(LIST_GITHUB_CACHED_SUBJECTS)?;
    stmt.query_map(rusqlite::params![prefix, limit], |r| r.get(0))?
        .collect()
}

const GET_GITHUB_REPOSITORY: &str = r"SELECT repo_key, full_name, description, visibility, default_branch, is_fork, parent_full_name, is_archived, stars, open_issues, pushed_at, html_url, can_push, access, renamed_to, checked_at, remote_branch, remote_sha, tracking_sha, compare_ahead, compare_behind, verified_at FROM github_repositories WHERE repo_key = ?";

/// `GetGitHubRepository` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn get_github_repository(conn: &Connection, repo_key: &str) -> rusqlite::Result<GithubRepository> {
    let mut stmt = conn.prepare_cached(GET_GITHUB_REPOSITORY)?;
    stmt.query_row(rusqlite::params![repo_key], |r| {
        Ok(GithubRepository {
            repo_key: r.get(0)?,
            full_name: r.get(1)?,
            description: r.get(2)?,
            visibility: r.get(3)?,
            default_branch: r.get(4)?,
            is_fork: r.get(5)?,
            parent_full_name: r.get(6)?,
            is_archived: r.get(7)?,
            stars: r.get(8)?,
            open_issues: r.get(9)?,
            pushed_at: r.get(10)?,
            html_url: r.get(11)?,
            can_push: r.get(12)?,
            access: r.get(13)?,
            renamed_to: r.get(14)?,
            checked_at: r.get(15)?,
            remote_branch: r.get(16)?,
            remote_sha: r.get(17)?,
            tracking_sha: r.get(18)?,
            compare_ahead: r.get(19)?,
            compare_behind: r.get(20)?,
            verified_at: r.get(21)?,
        })
    })
}

const CHANGE_GITHUB_SERVER: &str = r"
UPDATE git_remotes SET provider = CASE
    WHEN host = ?1 OR host = 'github.com' OR host LIKE '%.ghe.com' THEN 'github' ELSE 'other' END
WHERE host = ?1 OR provider = 'github'";

/// Marks the remotes on `host` as GitHub's, and no longer those of the
/// server used before.
///
/// # Errors
///
/// SQLite errors.
pub fn change_github_server(conn: &Connection, host: &str) -> rusqlite::Result<usize> {
    conn.prepare_cached(CHANGE_GITHUB_SERVER)?.execute([host])
}

/// Row of [`list_github_remotes`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListGitHubRemotesRow {
    pub project_id: String,
    pub name: String,
    pub display_name: Option<String>,
    pub path: String,
    pub volume_id: Option<String>,
    pub project_status: String,
    pub repository_id: String,
    pub git_dir: String,
    pub head_branch: String,
    pub head_commit: String,
    pub is_detached: i64,
    pub is_unborn: i64,
    pub upstream: String,
    pub ahead: Option<i64>,
    pub behind: Option<i64>,
    pub staged_count: i64,
    pub unstaged_count: i64,
    pub untracked_count: i64,
    pub conflict_count: i64,
    pub last_commit_at: Option<i64>,
    pub last_commit_subject: String,
    pub remote_name: String,
    pub fetch_url: String,
    pub provider: String,
    pub host: String,
    pub owner: String,
    pub repo_name: String,
    pub alias_hostname: String,
}

const LIST_GITHUB_REMOTES: &str = r"
SELECT p.id AS project_id, p.name, p.display_name, p.path, p.volume_id, p.status AS project_status,
       r.id AS repository_id, r.git_dir,
       CAST(COALESCE(r.head_branch, '') AS TEXT) AS head_branch,
       CAST(COALESCE(r.head_commit, '') AS TEXT) AS head_commit,
       r.is_detached, r.is_unborn,
       CAST(COALESCE(r.upstream, '') AS TEXT) AS upstream,
       r.ahead, r.behind, r.staged_count, r.unstaged_count, r.untracked_count, r.conflict_count,
       r.last_commit_at, CAST(COALESCE(r.last_commit_subject, '') AS TEXT) AS last_commit_subject,
       m.name AS remote_name, m.fetch_url, m.provider,
       CAST(COALESCE(m.host, '') AS TEXT) AS host,
       CAST(COALESCE(m.owner, '') AS TEXT) AS owner,
       CAST(COALESCE(m.repo_name, '') AS TEXT) AS repo_name,
       CAST(COALESCE(a.hostname, '') AS TEXT) AS alias_hostname
FROM projects p
JOIN git_repositories r ON r.project_id = p.id
JOIN git_remotes m ON m.repository_id = r.id
LEFT JOIN github_ssh_aliases a ON a.alias = m.host
WHERE p.status IN ('active', 'archived', 'hidden', 'missing', 'volume_unavailable')
  AND (m.provider = 'github' OR (m.provider = 'other' AND m.owner IS NOT NULL AND m.repo_name IS NOT NULL
       AND instr(COALESCE(m.host, ''), '.') = 0))
ORDER BY p.path_key, m.name";

/// `ListGitHubRemotes` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_github_remotes(conn: &Connection) -> rusqlite::Result<Vec<ListGitHubRemotesRow>> {
    let mut stmt = conn.prepare_cached(LIST_GITHUB_REMOTES)?;
    stmt.query_map(rusqlite::params![], |r| {
        Ok(ListGitHubRemotesRow {
            project_id: r.get(0)?,
            name: r.get(1)?,
            display_name: r.get(2)?,
            path: r.get(3)?,
            volume_id: r.get(4)?,
            project_status: r.get(5)?,
            repository_id: r.get(6)?,
            git_dir: r.get(7)?,
            head_branch: r.get(8)?,
            head_commit: r.get(9)?,
            is_detached: r.get(10)?,
            is_unborn: r.get(11)?,
            upstream: r.get(12)?,
            ahead: r.get(13)?,
            behind: r.get(14)?,
            staged_count: r.get(15)?,
            unstaged_count: r.get(16)?,
            untracked_count: r.get(17)?,
            conflict_count: r.get(18)?,
            last_commit_at: r.get(19)?,
            last_commit_subject: r.get(20)?,
            remote_name: r.get(21)?,
            fetch_url: r.get(22)?,
            provider: r.get(23)?,
            host: r.get(24)?,
            owner: r.get(25)?,
            repo_name: r.get(26)?,
            alias_hostname: r.get(27)?,
        })
    })?
    .collect()
}

const LIST_GITHUB_REPOSITORY_CACHE: &str = r"SELECT repo_key, full_name, description, visibility, default_branch, is_fork, parent_full_name, is_archived, stars, open_issues, pushed_at, html_url, can_push, access, renamed_to, checked_at, remote_branch, remote_sha, tracking_sha, compare_ahead, compare_behind, verified_at FROM github_repositories";

/// `ListGitHubRepositoryCache` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_github_repository_cache(conn: &Connection) -> rusqlite::Result<Vec<GithubRepository>> {
    let mut stmt = conn.prepare_cached(LIST_GITHUB_REPOSITORY_CACHE)?;
    stmt.query_map(rusqlite::params![], |r| {
        Ok(GithubRepository {
            repo_key: r.get(0)?,
            full_name: r.get(1)?,
            description: r.get(2)?,
            visibility: r.get(3)?,
            default_branch: r.get(4)?,
            is_fork: r.get(5)?,
            parent_full_name: r.get(6)?,
            is_archived: r.get(7)?,
            stars: r.get(8)?,
            open_issues: r.get(9)?,
            pushed_at: r.get(10)?,
            html_url: r.get(11)?,
            can_push: r.get(12)?,
            access: r.get(13)?,
            renamed_to: r.get(14)?,
            checked_at: r.get(15)?,
            remote_branch: r.get(16)?,
            remote_sha: r.get(17)?,
            tracking_sha: r.get(18)?,
            compare_ahead: r.get(19)?,
            compare_behind: r.get(20)?,
            verified_at: r.get(21)?,
        })
    })?
    .collect()
}

const LIST_SSH_ALIAS_CANDIDATES: &str = r"SELECT DISTINCT m.host FROM git_remotes m
LEFT JOIN github_ssh_aliases a ON a.alias = m.host
WHERE m.provider = 'other' AND m.host IS NOT NULL AND instr(m.host, '.') = 0 AND m.host != 'localhost'
  AND (a.alias IS NULL OR a.checked_at < ?)";

/// `ListSSHAliasCandidates` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_ssh_alias_candidates(
    conn: &Connection,
    checked_at: i64,
) -> rusqlite::Result<Vec<Option<String>>> {
    let mut stmt = conn.prepare_cached(LIST_SSH_ALIAS_CANDIDATES)?;
    stmt.query_map(rusqlite::params![checked_at], |r| r.get(0))?
        .collect()
}

const PURGE_GITHUB_CACHE: &str = r"DELETE FROM github_api_cache WHERE expires_at < ?";

/// `PurgeGitHubCache` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn purge_github_cache(conn: &Connection, expires_at: i64) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(PURGE_GITHUB_CACHE)?;
    stmt.execute(rusqlite::params![expires_at])
}

/// Parameters of [`put_github_cache`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PutGitHubCacheParams {
    pub key: String,
    pub etag: String,
    pub last_modified: String,
    pub body: Vec<u8>,
    pub link: String,
    pub fetched_at: i64,
    pub expires_at: i64,
}

const PUT_GITHUB_CACHE: &str = r"INSERT INTO github_api_cache (key, etag, last_modified, body, link, fetched_at, expires_at)
VALUES (?, ?, ?, ?, ?, ?, ?)
ON CONFLICT (key) DO UPDATE SET
    etag = excluded.etag, last_modified = excluded.last_modified, body = excluded.body,
    link = excluded.link, fetched_at = excluded.fetched_at, expires_at = excluded.expires_at";

/// `PutGitHubCache` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn put_github_cache(conn: &Connection, arg: &PutGitHubCacheParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(PUT_GITHUB_CACHE)?;
    stmt.execute(rusqlite::params![
        arg.key,
        arg.etag,
        arg.last_modified,
        arg.body,
        arg.link,
        arg.fetched_at,
        arg.expires_at
    ])?;
    Ok(())
}

/// Parameters of [`set_github_account_status`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetGitHubAccountStatusParams {
    pub status: String,
    pub checked_at: i64,
    pub id: String,
}

const SET_GITHUB_ACCOUNT_STATUS: &str = r"UPDATE github_accounts SET status = ?, checked_at = ? WHERE id = ?";

/// `SetGitHubAccountStatus` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_github_account_status(
    conn: &Connection,
    arg: &SetGitHubAccountStatusParams,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_GITHUB_ACCOUNT_STATUS)?;
    stmt.execute(rusqlite::params![arg.status, arg.checked_at, arg.id])?;
    Ok(())
}

/// Parameters of [`set_github_repository_access`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetGitHubRepositoryAccessParams {
    pub repo_key: String,
    pub access: String,
    pub checked_at: i64,
}

const SET_GITHUB_REPOSITORY_ACCESS: &str = r"INSERT INTO github_repositories (repo_key, access, checked_at) VALUES (?, ?, ?)
ON CONFLICT (repo_key) DO UPDATE SET access = excluded.access, checked_at = excluded.checked_at";

/// `SetGitHubRepositoryAccess` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_github_repository_access(
    conn: &Connection,
    arg: &SetGitHubRepositoryAccessParams,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_GITHUB_REPOSITORY_ACCESS)?;
    stmt.execute(rusqlite::params![arg.repo_key, arg.access, arg.checked_at])?;
    Ok(())
}

/// Parameters of [`set_github_verification`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetGitHubVerificationParams {
    pub remote_branch: String,
    pub remote_sha: String,
    pub tracking_sha: String,
    pub compare_ahead: Option<i64>,
    pub compare_behind: Option<i64>,
    pub verified_at: i64,
    pub repo_key: String,
}

const SET_GITHUB_VERIFICATION: &str = r"UPDATE github_repositories SET remote_branch = ?, remote_sha = ?, tracking_sha = ?,
    compare_ahead = ?, compare_behind = ?, verified_at = ?
WHERE repo_key = ?";

/// `SetGitHubVerification` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_github_verification(conn: &Connection, arg: &SetGitHubVerificationParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_GITHUB_VERIFICATION)?;
    stmt.execute(rusqlite::params![
        arg.remote_branch,
        arg.remote_sha,
        arg.tracking_sha,
        arg.compare_ahead,
        arg.compare_behind,
        arg.verified_at,
        arg.repo_key
    ])?;
    Ok(())
}

/// Parameters of [`touch_github_cache`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TouchGitHubCacheParams {
    pub fetched_at: i64,
    pub expires_at: i64,
    pub key: String,
}

const TOUCH_GITHUB_CACHE: &str = r"UPDATE github_api_cache SET fetched_at = ?, expires_at = ? WHERE key = ?";

/// `TouchGitHubCache` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn touch_github_cache(conn: &Connection, arg: &TouchGitHubCacheParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(TOUCH_GITHUB_CACHE)?;
    stmt.execute(rusqlite::params![arg.fetched_at, arg.expires_at, arg.key])?;
    Ok(())
}

/// Parameters of [`update_github_account_profile`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateGitHubAccountProfileParams {
    pub login: String,
    pub name: String,
    pub avatar_url: String,
    pub scopes: String,
    pub checked_at: i64,
    pub id: String,
}

const UPDATE_GITHUB_ACCOUNT_PROFILE: &str = r"UPDATE github_accounts SET login = ?, name = ?, avatar_url = ?, scopes = ?, status = 'connected', checked_at = ?
WHERE id = ?";

/// `UpdateGitHubAccountProfile` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn update_github_account_profile(
    conn: &Connection,
    arg: &UpdateGitHubAccountProfileParams,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(UPDATE_GITHUB_ACCOUNT_PROFILE)?;
    stmt.execute(rusqlite::params![
        arg.login,
        arg.name,
        arg.avatar_url,
        arg.scopes,
        arg.checked_at,
        arg.id
    ])?;
    Ok(())
}

/// Parameters of [`upsert_github_account`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpsertGitHubAccountParams {
    pub id: String,
    pub login: String,
    pub name: String,
    pub avatar_url: String,
    pub scopes: String,
    pub method: String,
    pub secret_ref: String,
    pub created_at: i64,
    pub checked_at: i64,
}

const UPSERT_GITHUB_ACCOUNT: &str = r"INSERT INTO github_accounts (id, login, name, avatar_url, scopes, method, secret_ref, status, created_at, checked_at)
VALUES (?, ?, ?, ?, ?, ?, ?, 'connected', ?, ?)
ON CONFLICT (id) DO UPDATE SET
    login = excluded.login, name = excluded.name, avatar_url = excluded.avatar_url,
    scopes = excluded.scopes, method = excluded.method, secret_ref = excluded.secret_ref,
    status = 'connected', checked_at = excluded.checked_at";

/// `UpsertGitHubAccount` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn upsert_github_account(conn: &Connection, arg: &UpsertGitHubAccountParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(UPSERT_GITHUB_ACCOUNT)?;
    stmt.execute(rusqlite::params![
        arg.id,
        arg.login,
        arg.name,
        arg.avatar_url,
        arg.scopes,
        arg.method,
        arg.secret_ref,
        arg.created_at,
        arg.checked_at
    ])?;
    Ok(())
}

/// Parameters of [`upsert_github_repository`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpsertGitHubRepositoryParams {
    pub repo_key: String,
    pub full_name: String,
    pub description: String,
    pub visibility: String,
    pub default_branch: String,
    pub is_fork: i64,
    pub parent_full_name: String,
    pub is_archived: i64,
    pub stars: i64,
    pub open_issues: i64,
    pub pushed_at: i64,
    pub html_url: String,
    pub can_push: i64,
    pub access: String,
    pub renamed_to: String,
    pub checked_at: i64,
}

const UPSERT_GITHUB_REPOSITORY: &str = r"INSERT INTO github_repositories (repo_key, full_name, description, visibility, default_branch, is_fork,
    parent_full_name, is_archived, stars, open_issues, pushed_at, html_url, can_push, access, renamed_to, checked_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT (repo_key) DO UPDATE SET
    full_name = excluded.full_name, description = excluded.description, visibility = excluded.visibility,
    default_branch = excluded.default_branch, is_fork = excluded.is_fork, parent_full_name = excluded.parent_full_name,
    is_archived = excluded.is_archived, stars = excluded.stars, open_issues = excluded.open_issues,
    pushed_at = excluded.pushed_at, html_url = excluded.html_url, can_push = excluded.can_push,
    access = excluded.access, renamed_to = excluded.renamed_to, checked_at = excluded.checked_at";

/// `UpsertGitHubRepository` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn upsert_github_repository(
    conn: &Connection,
    arg: &UpsertGitHubRepositoryParams,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(UPSERT_GITHUB_REPOSITORY)?;
    stmt.execute(rusqlite::params![
        arg.repo_key,
        arg.full_name,
        arg.description,
        arg.visibility,
        arg.default_branch,
        arg.is_fork,
        arg.parent_full_name,
        arg.is_archived,
        arg.stars,
        arg.open_issues,
        arg.pushed_at,
        arg.html_url,
        arg.can_push,
        arg.access,
        arg.renamed_to,
        arg.checked_at
    ])?;
    Ok(())
}

/// Parameters of [`upsert_ssh_alias`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpsertSSHAliasParams {
    pub alias: String,
    pub hostname: String,
    pub checked_at: i64,
}

const UPSERT_SSH_ALIAS: &str = r"
INSERT INTO github_ssh_aliases (alias, hostname, checked_at) VALUES (?, ?, ?)
ON CONFLICT (alias) DO UPDATE SET hostname = excluded.hostname, checked_at = excluded.checked_at";

/// `UpsertSSHAlias` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn upsert_ssh_alias(conn: &Connection, arg: &UpsertSSHAliasParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(UPSERT_SSH_ALIAS)?;
    stmt.execute(rusqlite::params![arg.alias, arg.hostname, arg.checked_at])?;
    Ok(())
}

/// Every query of the file, for the test that prepares them.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("ChangeGitHubServer", CHANGE_GITHUB_SERVER),
    ("ListGitHubCi", LIST_GITHUB_CI),
    ("SetGitHubCi", SET_GITHUB_CI),
    ("DeleteGitHubCi", DELETE_GITHUB_CI),
    ("ClearGitHubCi", CLEAR_GITHUB_CI),
    ("ClearGitHubCache", CLEAR_GITHUB_CACHE),
    ("ClearGitHubCacheOf", CLEAR_GITHUB_CACHE_OF),
    ("GitHubCacheSize", GITHUB_CACHE_SIZE),
    ("TrimGitHubCache", TRIM_GITHUB_CACHE),
    ("ClearGitHubRepositories", CLEAR_GITHUB_REPOSITORIES),
    ("CountLocalOnlyRepositories", COUNT_LOCAL_ONLY_REPOSITORIES),
    ("DeleteGitHubAccounts", DELETE_GITHUB_ACCOUNTS),
    ("ListGitHubAccounts", LIST_GITHUB_ACCOUNTS),
    ("DeleteGitHubAccount", DELETE_GITHUB_ACCOUNT),
    ("SetMainGitHubAccount", SET_MAIN_GITHUB_ACCOUNT),
    ("ListGitHubAccountRules", LIST_GITHUB_ACCOUNT_RULES),
    ("SetGitHubAccountRule", SET_GITHUB_ACCOUNT_RULE),
    ("DeleteGitHubAccountRule", DELETE_GITHUB_ACCOUNT_RULE),
    ("ClearGitHubCacheFor", CLEAR_GITHUB_CACHE_FOR),
    ("GetGitHubCache", GET_GITHUB_CACHE),
    ("ListGitHubCachedSubjects", LIST_GITHUB_CACHED_SUBJECTS),
    ("GetGitHubRepository", GET_GITHUB_REPOSITORY),
    ("ListGitHubRemotes", LIST_GITHUB_REMOTES),
    ("ListGitHubRepositoryCache", LIST_GITHUB_REPOSITORY_CACHE),
    ("ListSSHAliasCandidates", LIST_SSH_ALIAS_CANDIDATES),
    ("PurgeGitHubCache", PURGE_GITHUB_CACHE),
    ("PutGitHubCache", PUT_GITHUB_CACHE),
    ("SetGitHubAccountStatus", SET_GITHUB_ACCOUNT_STATUS),
    ("SetGitHubRepositoryAccess", SET_GITHUB_REPOSITORY_ACCESS),
    ("SetGitHubVerification", SET_GITHUB_VERIFICATION),
    ("TouchGitHubCache", TOUCH_GITHUB_CACHE),
    ("UpdateGitHubAccountProfile", UPDATE_GITHUB_ACCOUNT_PROFILE),
    ("UpsertGitHubAccount", UPSERT_GITHUB_ACCOUNT),
    ("UpsertGitHubRepository", UPSERT_GITHUB_REPOSITORY),
    ("UpsertSSHAlias", UPSERT_SSH_ALIAS),
];

/// How the last runs of a branch stand.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GithubCi {
    /// `github.com/owner/name`, lower case.
    pub repo_key: String,
    /// The branch.
    pub branch: String,
    /// `queued`, `running`, `success`, `failure`…
    pub state: String,
}

const LIST_GITHUB_CI: &str = r"SELECT repo_key, branch, state FROM github_ci";

/// The state of the runs of every branch known.
///
/// # Errors
///
/// SQLite errors.
pub fn list_github_ci(conn: &Connection) -> rusqlite::Result<Vec<GithubCi>> {
    let mut stmt = conn.prepare_cached(LIST_GITHUB_CI)?;
    let rows = stmt.query_map(rusqlite::params![], |r| {
        Ok(GithubCi {
            repo_key: r.get(0)?,
            branch: r.get(1)?,
            state: r.get(2)?,
        })
    })?;
    rows.collect()
}

const SET_GITHUB_CI: &str = r"INSERT INTO github_ci (repo_key, branch, state, checked_at) VALUES (?, ?, ?, ?)
ON CONFLICT (repo_key, branch) DO UPDATE SET state = excluded.state, checked_at = excluded.checked_at";

/// Writes the state of the runs of a branch.
///
/// # Errors
///
/// SQLite errors.
pub fn set_github_ci(conn: &Connection, ci: &GithubCi, checked_at: i64) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_GITHUB_CI)?;
    stmt.execute(rusqlite::params![ci.repo_key, ci.branch, ci.state, checked_at])?;
    Ok(())
}

const DELETE_GITHUB_CI: &str = r"DELETE FROM github_ci WHERE repo_key = ? AND branch = ?";

/// Forgets the runs of a branch (it has none any more).
///
/// # Errors
///
/// SQLite errors.
pub fn delete_github_ci(conn: &Connection, repo_key: &str, branch: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(DELETE_GITHUB_CI)?;
    stmt.execute(rusqlite::params![repo_key, branch])?;
    Ok(())
}

const CLEAR_GITHUB_CI: &str = r"DELETE FROM github_ci";

/// Forgets the runs of every branch.
///
/// # Errors
///
/// SQLite errors.
pub fn clear_github_ci(conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(CLEAR_GITHUB_CI)?;
    stmt.execute(rusqlite::params![])?;
    Ok(())
}
