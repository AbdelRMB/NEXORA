-- Volumes ------------------------------------------------------------------

-- name: UpsertVolume :one
INSERT INTO discovery_volumes (id, serial, mount_path, label, kind, filesystem, is_ssd, included, last_seen_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT (serial) DO UPDATE SET
    mount_path   = excluded.mount_path,
    label        = excluded.label,
    kind         = excluded.kind,
    filesystem   = excluded.filesystem,
    is_ssd       = excluded.is_ssd,
    last_seen_at = excluded.last_seen_at
RETURNING id, included, last_scanned_at;

-- name: ListVolumes :many
SELECT id, serial, mount_path, label, kind, filesystem, is_ssd, included, last_seen_at, last_scanned_at
FROM discovery_volumes ORDER BY mount_path;

-- name: SetVolumeIncluded :execrows
UPDATE discovery_volumes SET included = ? WHERE id = ?;

-- name: SetVolumeScanned :exec
UPDATE discovery_volumes SET last_scanned_at = ? WHERE id = ?;

-- Chosen folders -----------------------------------------------------------

-- name: ListRoots :many
SELECT id, path, path_key, enabled, created_at FROM discovery_roots ORDER BY path_key;

-- name: InsertRoot :exec
INSERT INTO discovery_roots (id, path, path_key, enabled, created_at) VALUES (?, ?, ?, 1, ?)
ON CONFLICT (path_key) DO NOTHING;

-- name: DeleteRoot :execrows
DELETE FROM discovery_roots WHERE id = ?;

-- Exclusions ---------------------------------------------------------------

-- name: ListExclusions :many
SELECT id, kind, pattern, scope_path, is_default, enabled, created_at
FROM discovery_exclusions ORDER BY kind, pattern;

-- name: InsertExclusion :exec
INSERT INTO discovery_exclusions (id, kind, pattern, scope_path, scope_key, is_default, enabled, created_at)
VALUES (?, ?, ?, ?, ?, 0, 1, ?)
ON CONFLICT DO NOTHING;

-- name: SetDefaultExclusion :exec
-- Switches a built-in rule on or off. Only disabled built-in rules are
-- kept: enabling one deletes its row.
INSERT INTO discovery_exclusions (id, kind, pattern, scope_key, is_default, enabled, created_at)
VALUES (?, ?, ?, '', 1, 0, ?)
ON CONFLICT (kind, pattern, scope_key) DO UPDATE SET enabled = 0;

-- name: DeleteDefaultExclusion :exec
DELETE FROM discovery_exclusions WHERE is_default = 1 AND kind = ? AND pattern = ?;

-- name: DeleteExclusion :execrows
DELETE FROM discovery_exclusions WHERE id = ? AND is_default = 0;

-- Runs ---------------------------------------------------------------------

-- name: InsertRun :exec
INSERT INTO discovery_runs (id, mode, status, started_at) VALUES (?, ?, 'running', ?);

-- name: SetRunStatus :exec
UPDATE discovery_runs SET status = ? WHERE id = ?;

-- name: FinishRun :exec
UPDATE discovery_runs SET
    status = ?, finished_at = ?, dirs_visited = ?, dirs_pruned = ?, access_denied = ?,
    repos_found = ?, github_found = ?, projects_found = ?, error_code = ?
WHERE id = ?;

-- name: CloseInterruptedRuns :exec
UPDATE discovery_runs SET status = 'cancelled', finished_at = ?
WHERE status IN ('running', 'paused');

-- name: ListRuns :many
SELECT id, mode, status, started_at, finished_at, dirs_visited, dirs_pruned, access_denied,
       repos_found, github_found, projects_found, error_code
FROM discovery_runs ORDER BY started_at DESC LIMIT ?;

-- Ignored paths ------------------------------------------------------------

-- name: ListIgnoredPathKeys :many
SELECT path_key FROM ignored_paths;

-- name: ListIgnoredPaths :many
SELECT path_key, path, reason, created_at FROM ignored_paths ORDER BY path;

-- name: GetIgnoredPath :one
SELECT path_key, path, reason, created_at FROM ignored_paths WHERE path_key = ?;

-- name: DeleteIgnoredPath :exec
DELETE FROM ignored_paths WHERE path_key = ?;

-- name: InsertIgnoredPath :exec
INSERT INTO ignored_paths (path_key, path, reason, created_at) VALUES (?, ?, ?, ?)
ON CONFLICT (path_key) DO NOTHING;

-- Projects -----------------------------------------------------------------

-- name: GetProjectByPathKey :one
SELECT id, status FROM projects WHERE path_key = ?;

-- name: GetProjectPath :one
SELECT path, path_key, source FROM projects WHERE id = ?;

-- name: InsertDiscoveredProject :exec
INSERT INTO projects (id, name, path, path_key, source, status, is_git, volume_id,
                      last_modified_at, last_seen_at, last_seen_run_id, created_at, updated_at)
VALUES (?, ?, ?, ?, ?, 'active', ?, ?, ?, ?, ?, ?, ?);

-- name: UpdateDiscoveredProject :exec
UPDATE projects SET
    path             = ?,
    is_git           = ?,
    volume_id        = ?,
    status           = CASE WHEN status IN ('missing', 'volume_unavailable') THEN 'active' ELSE status END,
    last_modified_at = ?,
    last_seen_at     = ?,
    last_seen_run_id = ?,
    updated_at       = ?
WHERE id = ?;

-- name: SetWorkspaceKind :exec
UPDATE projects SET workspace_kind = sqlc.narg(kind) WHERE id = sqlc.arg(id);

-- name: DeleteProjectModules :exec
DELETE FROM project_modules WHERE project_id = ?;

-- name: InsertProjectModule :exec
INSERT INTO project_modules (project_id, path) VALUES (?, ?) ON CONFLICT DO NOTHING;

-- name: DeleteProjectTechnologies :exec
DELETE FROM project_technologies WHERE project_id = ?;

-- name: InsertProjectTechnology :exec
INSERT INTO project_technologies (project_id, technology, source_file, confidence) VALUES (?, ?, ?, ?)
ON CONFLICT DO NOTHING;

-- name: ListUnseenActiveProjects :many
SELECT id, path, path_key, volume_id FROM projects
WHERE source = 'discovered' AND status = 'active'
  AND (last_seen_run_id IS NULL OR last_seen_run_id != ?);

-- name: ListProjectsToVerify :many
SELECT id, path, path_key, source, status FROM projects
WHERE status IN ('active', 'missing', 'volume_unavailable') ORDER BY path_key;

-- name: GetProjectToVerify :one
SELECT id, path, path_key, source, status FROM projects WHERE id = ?;

-- name: SetProjectParent :exec
-- Links a submodule to its repository (NULL parent_key: independent).
UPDATE projects
SET parent_project_id = (SELECT parent.id FROM projects AS parent WHERE parent.path_key = sqlc.narg(parent_key))
WHERE projects.id = sqlc.arg(id);

-- name: ListLanguageCandidates :many
-- Projects whose language was never computed, or long ago: favourites and
-- recently opened ones first.
SELECT p.id, p.path,
       CAST((SELECT json_group_array(t.technology) FROM project_technologies t
             WHERE t.project_id = p.id) AS TEXT) AS technologies_json
FROM projects p
WHERE p.status = 'active' AND (p.language_checked_at IS NULL OR p.language_checked_at < sqlc.arg(before))
ORDER BY p.is_favorite DESC, p.last_opened_at DESC, p.language_checked_at IS NOT NULL, p.path_key
LIMIT sqlc.arg(max);

-- name: SetDetectedLanguage :exec
UPDATE projects SET detected_language = sqlc.narg(language), language_checked_at = sqlc.arg(checked_at)
WHERE id = sqlc.arg(id);

-- name: UpdateProjectPath :execrows
-- Points a project to the folder it moved to.
UPDATE projects SET path = ?, path_key = ?, updated_at = ? WHERE id = ?;

-- name: SetProjectStatus :exec
UPDATE projects SET status = ?, updated_at = ? WHERE id = ?;

-- name: MarkVolumeProjectsUnavailable :execrows
UPDATE projects SET status = 'volume_unavailable', updated_at = ?
WHERE volume_id = ? AND status = 'active';

-- name: DeleteProject :exec
DELETE FROM projects WHERE id = ?;

-- name: ListDiscoveredProjects :many
SELECT p.id, p.name, p.path, p.source, p.status, p.is_git, p.last_modified_at, p.last_seen_at, p.created_at,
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
LIMIT ?;

-- Git identity -------------------------------------------------------------

-- name: UpsertGitRepository :one
INSERT INTO git_repositories (id, project_id, kind, git_dir, common_dir, head_branch, head_commit,
                              is_detached, config_includes, last_activity_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT (project_id) DO UPDATE SET
    kind             = excluded.kind,
    git_dir          = excluded.git_dir,
    common_dir       = excluded.common_dir,
    head_branch      = excluded.head_branch,
    head_commit      = excluded.head_commit,
    is_detached      = excluded.is_detached,
    config_includes  = excluded.config_includes,
    last_activity_at = excluded.last_activity_at
RETURNING id;

-- name: DeleteGitRepository :exec
DELETE FROM git_repositories WHERE project_id = ?;

-- name: DeleteGitRemotes :exec
DELETE FROM git_remotes WHERE repository_id = ?;

-- name: InsertGitRemote :exec
INSERT INTO git_remotes (id, repository_id, name, fetch_url, push_url, provider, host, owner,
                         repo_name, repo_key, is_primary)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?);
