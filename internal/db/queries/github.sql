-- Accounts -----------------------------------------------------------------

-- name: GetGitHubAccount :one
SELECT * FROM github_accounts ORDER BY created_at DESC LIMIT 1;

-- name: UpsertGitHubAccount :exec
INSERT INTO github_accounts (id, login, name, avatar_url, scopes, method, secret_ref, status, created_at, checked_at)
VALUES (?, ?, ?, ?, ?, ?, ?, 'connected', ?, ?)
ON CONFLICT (id) DO UPDATE SET
    login = excluded.login, name = excluded.name, avatar_url = excluded.avatar_url,
    scopes = excluded.scopes, method = excluded.method, secret_ref = excluded.secret_ref,
    status = 'connected', checked_at = excluded.checked_at;

-- name: UpdateGitHubAccountProfile :exec
UPDATE github_accounts SET login = ?, name = ?, avatar_url = ?, scopes = ?, status = 'connected', checked_at = ?
WHERE id = ?;

-- name: SetGitHubAccountStatus :exec
UPDATE github_accounts SET status = ?, checked_at = ? WHERE id = ?;

-- name: DeleteGitHubAccounts :exec
DELETE FROM github_accounts;

-- HTTP cache -----------------------------------------------------------------

-- name: GetGitHubCache :one
SELECT * FROM github_api_cache WHERE key = ?;

-- name: PutGitHubCache :exec
INSERT INTO github_api_cache (key, etag, last_modified, body, link, fetched_at, expires_at)
VALUES (?, ?, ?, ?, ?, ?, ?)
ON CONFLICT (key) DO UPDATE SET
    etag = excluded.etag, last_modified = excluded.last_modified, body = excluded.body,
    link = excluded.link, fetched_at = excluded.fetched_at, expires_at = excluded.expires_at;

-- name: TouchGitHubCache :exec
UPDATE github_api_cache SET fetched_at = ?, expires_at = ? WHERE key = ?;

-- name: PurgeGitHubCache :execrows
DELETE FROM github_api_cache WHERE expires_at < ?;

-- name: ClearGitHubCache :exec
DELETE FROM github_api_cache;

-- Repositories ---------------------------------------------------------------

-- name: ListGitHubRemotes :many
-- Every remote that is, or may be through an SSH alias, a GitHub
-- repository, with its project and the saved Git state.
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
ORDER BY p.path_key, m.name;

-- name: CountLocalOnlyRepositories :one
-- Git repositories with no GitHub remote (level 1).
SELECT COUNT(*) FROM git_repositories r
JOIN projects p ON p.id = r.project_id
WHERE p.status IN ('active', 'archived', 'hidden')
  AND NOT EXISTS (SELECT 1 FROM git_remotes m WHERE m.repository_id = r.id AND m.provider = 'github');

-- name: ListGitHubRepositoryCache :many
SELECT * FROM github_repositories;

-- name: GetGitHubRepository :one
SELECT * FROM github_repositories WHERE repo_key = ?;

-- name: UpsertGitHubRepository :exec
INSERT INTO github_repositories (repo_key, full_name, description, visibility, default_branch, is_fork,
    parent_full_name, is_archived, stars, open_issues, pushed_at, html_url, can_push, access, renamed_to, checked_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT (repo_key) DO UPDATE SET
    full_name = excluded.full_name, description = excluded.description, visibility = excluded.visibility,
    default_branch = excluded.default_branch, is_fork = excluded.is_fork, parent_full_name = excluded.parent_full_name,
    is_archived = excluded.is_archived, stars = excluded.stars, open_issues = excluded.open_issues,
    pushed_at = excluded.pushed_at, html_url = excluded.html_url, can_push = excluded.can_push,
    access = excluded.access, renamed_to = excluded.renamed_to, checked_at = excluded.checked_at;

-- name: SetGitHubRepositoryAccess :exec
INSERT INTO github_repositories (repo_key, access, checked_at) VALUES (?, ?, ?)
ON CONFLICT (repo_key) DO UPDATE SET access = excluded.access, checked_at = excluded.checked_at;

-- name: SetGitHubVerification :exec
UPDATE github_repositories SET remote_branch = ?, remote_sha = ?, tracking_sha = ?,
    compare_ahead = ?, compare_behind = ?, verified_at = ?
WHERE repo_key = ?;

-- name: ClearGitHubRepositories :exec
DELETE FROM github_repositories;

-- SSH aliases ----------------------------------------------------------------

-- name: UpsertSSHAlias :exec
INSERT INTO github_ssh_aliases (alias, hostname, checked_at) VALUES (?, ?, ?)
ON CONFLICT (alias) DO UPDATE SET hostname = excluded.hostname, checked_at = excluded.checked_at;

-- name: ListSSHAliasCandidates :many
-- Hosts without a dot (SSH aliases) of remotes, not resolved recently.
SELECT DISTINCT m.host FROM git_remotes m
LEFT JOIN github_ssh_aliases a ON a.alias = m.host
WHERE m.provider = 'other' AND m.host IS NOT NULL AND instr(m.host, '.') = 0 AND m.host != 'localhost'
  AND (a.alias IS NULL OR a.checked_at < ?);
