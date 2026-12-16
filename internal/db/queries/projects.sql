-- Project catalogue ---------------------------------------------------------
-- List filters are optional: an empty JSON list, an empty text or a negative
-- number means "any". JSON lists are read with json_each, so every value is
-- bound, never concatenated.

-- name: ListProjects :many
SELECT p.id, p.name, p.display_name, p.path, p.description, p.primary_language, p.detected_language, p.source, p.status,
       p.short_notes, p.editor_override, p.color, p.icon, p.parent_project_id,
       p.is_favorite, p.is_git, p.volume_id, p.last_opened_at, p.last_modified_at, p.created_at,
       CAST(COALESCE(r.kind, '') AS TEXT) AS repo_kind,
       r.head_branch, r.head_commit,
       CAST(COALESCE(r.is_detached, 0) AS INTEGER) AS is_detached,
       CAST(COALESCE(r.is_unborn, 0) AS INTEGER) AS is_unborn,
       r.upstream, r.ahead, r.behind,
       CAST(COALESCE(r.staged_count, 0) AS INTEGER) AS staged_count,
       CAST(COALESCE(r.unstaged_count, 0) AS INTEGER) AS unstaged_count,
       CAST(COALESCE(r.untracked_count, 0) AS INTEGER) AS untracked_count,
       CAST(COALESCE(r.conflict_count, 0) AS INTEGER) AS conflict_count,
       r.status_checked_at, r.status_error,
       r.last_commit_at, r.last_commit_subject, r.last_commit_author,
       CAST(COALESCE(m.provider, '') AS TEXT) AS provider,
       CAST(COALESCE(m.host, '') AS TEXT) AS host,
       CAST(COALESCE(m.owner, '') AS TEXT) AS owner,
       CAST(COALESCE(m.repo_name, '') AS TEXT) AS repo_name,
       CAST((SELECT COUNT(*) FROM git_remotes c
             WHERE m.repo_key IS NOT NULL AND c.repo_key = m.repo_key AND c.is_primary = 1) AS INTEGER) AS clones,
       CAST((SELECT json_group_array(t.technology) FROM project_technologies t
             WHERE t.project_id = p.id) AS TEXT) AS technologies_json,
       CAST((SELECT json_group_array(json_object('id', g.id, 'name', g.name, 'color', COALESCE(g.color, '')))
             FROM project_tags pt JOIN tags g ON g.id = pt.tag_id
             WHERE pt.project_id = p.id) AS TEXT) AS tags_json,
       CAST((SELECT COUNT(*) FROM projects c WHERE c.parent_project_id = p.id) AS INTEGER) AS submodules,
       CAST(COALESCE(p.workspace_kind, '') AS TEXT) AS workspace_kind,
       CAST((SELECT json_group_array(pm.path) FROM (SELECT path FROM project_modules
             WHERE project_id = p.id ORDER BY path) pm) AS TEXT) AS modules_json,
       CAST(COUNT(*) OVER () AS INTEGER) AS total
FROM projects p
LEFT JOIN git_repositories r ON r.project_id = p.id
LEFT JOIN git_remotes m ON m.repository_id = r.id AND m.is_primary = 1
WHERE (sqlc.arg(id) = '' OR p.id = sqlc.arg(id))
  -- Submodules are listed under their repository, not as projects.
  AND (sqlc.arg(id) != '' OR p.parent_project_id IS NULL)
  AND (sqlc.arg(statuses) = '[]' OR p.status IN (SELECT value FROM json_each(sqlc.arg(statuses))))
  AND (sqlc.arg(text) = ''
       OR instr(lower(p.name), lower(sqlc.arg(text))) > 0
       OR instr(lower(COALESCE(p.display_name, '')), lower(sqlc.arg(text))) > 0
       OR instr(lower(p.path), lower(sqlc.arg(text))) > 0
       OR instr(lower(COALESCE(p.description, '')), lower(sqlc.arg(text))) > 0
       OR EXISTS (SELECT 1 FROM project_tags pt JOIN tags g ON g.id = pt.tag_id
                  WHERE pt.project_id = p.id AND instr(lower(g.name), lower(sqlc.arg(text))) > 0))
  AND (sqlc.arg(favorites_only) = 0 OR p.is_favorite = 1)
  AND (sqlc.arg(volume_id) = '' OR p.volume_id = sqlc.arg(volume_id))
  AND (sqlc.arg(tags) = '[]'
       OR EXISTS (SELECT 1 FROM project_tags pt
                  WHERE pt.project_id = p.id AND pt.tag_id IN (SELECT value FROM json_each(sqlc.arg(tags)))))
  AND (sqlc.arg(languages) = '[]'
       OR p.primary_language IN (SELECT value FROM json_each(sqlc.arg(languages)))
       OR EXISTS (SELECT 1 FROM project_technologies t
                  WHERE t.project_id = p.id AND t.technology IN (SELECT value FROM json_each(sqlc.arg(languages)))))
  AND (sqlc.arg(technologies) = '[]'
       OR EXISTS (SELECT 1 FROM project_technologies t
                  WHERE t.project_id = p.id AND t.technology IN (SELECT value FROM json_each(sqlc.arg(technologies)))))
  AND (sqlc.arg(github) < 0
       OR COALESCE(m.provider = 'github' AND m.host = 'github.com', 0) = sqlc.arg(github))
  AND (sqlc.arg(github_or_manual) = 0 OR p.source = 'manual'
       OR COALESCE(m.provider = 'github' AND m.host = 'github.com', 0) = 1)
  AND (sqlc.arg(git_states) = '[]'
       OR (r.status_checked_at IS NOT NULL AND r.status_error IS NULL AND (
              ('modified' IN (SELECT value FROM json_each(sqlc.arg(git_states)))
               AND r.staged_count + r.unstaged_count + r.untracked_count > 0)
           OR ('ahead' IN (SELECT value FROM json_each(sqlc.arg(git_states))) AND r.ahead > 0)
           OR ('behind' IN (SELECT value FROM json_each(sqlc.arg(git_states))) AND r.behind > 0)
           OR ('conflicts' IN (SELECT value FROM json_each(sqlc.arg(git_states))) AND r.conflict_count > 0)
           OR ('clean' IN (SELECT value FROM json_each(sqlc.arg(git_states)))
               AND r.staged_count + r.unstaged_count + r.untracked_count + r.conflict_count = 0))))
ORDER BY p.is_favorite DESC, lower(COALESCE(p.display_name, p.name)), p.path_key
LIMIT sqlc.arg(page_limit) OFFSET sqlc.arg(page_offset);

-- name: InsertProject :exec
INSERT INTO projects (id, name, path, path_key, source, status, is_git, created_at, updated_at)
VALUES (?, ?, ?, ?, ?, 'active', ?, ?, ?);

-- name: UpdateProjectMetadata :execrows
UPDATE projects SET
    display_name    = ?,
    description     = ?,
    editor_override = ?,
    color           = ?,
    icon            = ?,
    short_notes     = ?,
    updated_at      = ?
WHERE id = ?;

-- name: SetProjectFavorite :execrows
UPDATE projects SET is_favorite = ?, updated_at = ? WHERE id = ?;

-- name: SetProjectUserStatus :execrows
-- Archives, hides or restores a project. Projects that are missing or on an
-- unplugged drive keep the status given by discovery.
UPDATE projects SET status = ?, updated_at = ?
WHERE id = ? AND status IN ('active', 'archived', 'hidden');

-- name: RemoveProject :execrows
DELETE FROM projects WHERE id = ?;

-- name: SetProjectOpened :execrows
UPDATE projects SET last_opened_at = ? WHERE id = ?;

-- name: SetProjectModified :exec
-- Keeps the latest change seen.
UPDATE projects SET last_modified_at = MAX(COALESCE(last_modified_at, 0), sqlc.arg(modified_at))
WHERE id = sqlc.arg(id);

-- Tags -----------------------------------------------------------------------

-- name: ListTags :many
SELECT t.id, t.name, CAST(COALESCE(t.color, '') AS TEXT) AS color,
       CAST((SELECT COUNT(*) FROM project_tags pt WHERE pt.tag_id = t.id) AS INTEGER) AS projects
FROM tags t
ORDER BY t.name COLLATE NOCASE;

-- name: GetTagIDByName :one
SELECT id FROM tags WHERE name = ?;

-- name: InsertTag :exec
INSERT INTO tags (id, name, color) VALUES (?, ?, ?);

-- name: UpdateTag :execrows
UPDATE tags SET name = ?, color = ? WHERE id = ?;

-- name: DeleteTag :execrows
DELETE FROM tags WHERE id = ?;

-- name: AddProjectTag :exec
INSERT INTO project_tags (project_id, tag_id)
SELECT p.id, t.id FROM projects p, tags t WHERE p.id = sqlc.arg(project_id) AND t.id = sqlc.arg(tag_id)
ON CONFLICT DO NOTHING;

-- name: RemoveProjectTag :exec
DELETE FROM project_tags WHERE project_id = ? AND tag_id = ?;

-- name: MoveTagProjects :exec
-- Gives the projects of tag source the tag target (merge).
INSERT INTO project_tags (project_id, tag_id)
SELECT src.project_id, sqlc.arg(target) FROM project_tags AS src WHERE src.tag_id = sqlc.arg(source)
ON CONFLICT DO NOTHING;

-- Activity -------------------------------------------------------------------

-- name: InsertActivity :exec
INSERT INTO recent_activity (id, kind, project_id, summary, metadata_json, occurred_at)
VALUES (?, ?, ?, ?, ?, ?);

-- name: ListProjectActivity :many
SELECT id, kind, CAST(COALESCE(metadata_json, '{}') AS TEXT) AS metadata_json, occurred_at
FROM recent_activity WHERE project_id = ? ORDER BY occurred_at DESC LIMIT ?;

-- name: PurgeActivity :execrows
DELETE FROM recent_activity WHERE occurred_at < ?;
