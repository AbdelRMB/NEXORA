-- Git status ---------------------------------------------------------------

-- name: ListStatusRepositories :many
-- Repositories whose status can be read: present on the disk, with a
-- working tree.
SELECT p.id, p.path, p.is_favorite
FROM projects p
JOIN git_repositories r ON r.project_id = p.id
WHERE p.status IN ('active', 'archived', 'hidden') AND r.kind != 'bare'
ORDER BY p.is_favorite DESC, p.last_opened_at DESC, p.path_key;

-- name: GetStatusRepository :one
SELECT p.path, p.status, r.kind
FROM projects p
JOIN git_repositories r ON r.project_id = p.id
WHERE p.id = ?;

-- name: UpdateGitStatus :execrows
UPDATE git_repositories SET
    head_branch       = sqlc.narg(head_branch),
    head_commit       = sqlc.narg(head_commit),
    is_detached       = sqlc.arg(is_detached),
    is_unborn         = sqlc.arg(is_unborn),
    upstream          = sqlc.narg(upstream),
    ahead             = sqlc.narg(ahead),
    behind            = sqlc.narg(behind),
    staged_count      = sqlc.arg(staged_count),
    unstaged_count    = sqlc.arg(unstaged_count),
    untracked_count   = sqlc.arg(untracked_count),
    conflict_count    = sqlc.arg(conflict_count),
    status_checked_at = sqlc.arg(checked_at),
    status_error      = NULL
WHERE project_id = sqlc.arg(project_id);

-- name: SetGitStatusError :execrows
UPDATE git_repositories SET status_error = ?, status_checked_at = ? WHERE project_id = ?;

-- name: ListWatchTargets :many
-- Repositories watched for changes: favourites first, then the ones opened
-- most recently.
SELECT p.id, p.path, r.git_dir, r.common_dir
FROM projects p
JOIN git_repositories r ON r.project_id = p.id
WHERE p.status = 'active' AND r.kind != 'bare' AND (p.is_favorite = 1 OR p.last_opened_at IS NOT NULL)
ORDER BY p.is_favorite DESC, p.last_opened_at DESC, p.path_key
LIMIT ?;

-- name: GetLastCommit :one
SELECT head_commit, last_commit_at FROM git_repositories WHERE project_id = ?;

-- name: SetLastCommit :exec
UPDATE git_repositories SET last_commit_at = ?, last_commit_subject = ?, last_commit_author = ?
WHERE project_id = ?;

-- Remotes ------------------------------------------------------------------

-- name: GetGitRepositoryID :one
SELECT id FROM git_repositories WHERE project_id = ?;

-- name: ListGitRemotes :many
SELECT name, fetch_url, COALESCE(push_url, '') AS push_url
FROM git_remotes WHERE repository_id = ? ORDER BY name;
