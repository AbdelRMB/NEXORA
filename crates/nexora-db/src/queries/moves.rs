//! Queries of the projects found again in another folder.

use rusqlite::Connection;

/// Row of [`list_project_moves`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectMoveRow {
    pub missing_id: String,
    pub name: String,
    pub old_path: String,
    pub found_id: String,
    pub new_path: String,
}

// Only a project added since the missing one was last seen: a second clone
// already there is another project.
const LIST_PROJECT_MOVES: &str = r"
SELECT m.id, COALESCE(m.display_name, m.name), m.path, n.id, n.path
FROM projects m
JOIN git_repositories mr ON mr.project_id = m.id
JOIN projects n ON n.id <> m.id AND n.status = 'active' AND n.created_at >= COALESCE(m.last_seen_at, m.created_at)
JOIN git_repositories nr ON nr.project_id = n.id AND nr.kind = mr.kind
LEFT JOIN git_remotes mm ON mm.repository_id = mr.id AND mm.is_primary = 1
LEFT JOIN git_remotes nm ON nm.repository_id = nr.id AND nm.is_primary = 1
WHERE m.status = 'missing'
  AND (mr.origin_hash = nr.origin_hash
       OR (mr.head_branch = nr.head_branch
           AND COALESCE(NULLIF(mm.repo_key, ''), NULLIF(mm.fetch_url, ''))
             = COALESCE(NULLIF(nm.repo_key, ''), NULLIF(nm.fetch_url, ''))))
  AND NOT EXISTS (SELECT 1 FROM project_move_refusals x WHERE x.missing_id = m.id AND x.found_id = n.id)
ORDER BY COALESCE(mr.origin_hash = nr.origin_hash, 0) DESC, n.name = m.name DESC, n.created_at, n.id";

/// The missing projects and the new ones that look like them, the surest
/// pairs first. A project can be in several pairs.
///
/// # Errors
///
/// SQLite errors.
pub fn list_project_moves(conn: &Connection) -> rusqlite::Result<Vec<ProjectMoveRow>> {
    let mut stmt = conn.prepare_cached(LIST_PROJECT_MOVES)?;
    stmt.query_map([], |r| {
        Ok(ProjectMoveRow {
            missing_id: r.get(0)?,
            name: r.get(1)?,
            old_path: r.get(2)?,
            found_id: r.get(3)?,
            new_path: r.get(4)?,
        })
    })?
    .collect()
}

const REFUSE_PROJECT_MOVE: &str =
    r"INSERT OR IGNORE INTO project_move_refusals (missing_id, found_id) VALUES (?, ?)";

/// Records that two projects are different.
///
/// # Errors
///
/// SQLite errors.
pub fn refuse_project_move(conn: &Connection, missing_id: &str, found_id: &str) -> rusqlite::Result<()> {
    conn.prepare_cached(REFUSE_PROJECT_MOVE)?
        .execute([missing_id, found_id])?;
    Ok(())
}

/// Gives to the project `?1` what belongs to the project `?2`.
const ABSORB: &[(&str, &str)] = &[
    (
        "AbsorbFields",
        r"UPDATE projects SET
    name            = n.name,
    display_name    = COALESCE(projects.display_name, n.display_name),
    description     = COALESCE(projects.description, n.description),
    editor_override = COALESCE(projects.editor_override, n.editor_override),
    color           = COALESCE(projects.color, n.color),
    icon            = COALESCE(projects.icon, n.icon),
    is_favorite     = MAX(projects.is_favorite, n.is_favorite),
    last_opened_at  = NULLIF(MAX(COALESCE(projects.last_opened_at, 0), COALESCE(n.last_opened_at, 0)), 0)
FROM projects n WHERE projects.id = ?1 AND n.id = ?2",
    ),
    (
        "AbsorbChildren",
        "UPDATE projects SET parent_project_id = ?1 WHERE parent_project_id = ?2 AND id <> ?1",
    ),
    (
        "AbsorbTasks",
        "UPDATE tasks SET project_id = ?1 WHERE project_id = ?2",
    ),
    (
        "AbsorbTaskLinks",
        "UPDATE task_links SET project_id = ?1 WHERE project_id = ?2",
    ),
    (
        "AbsorbNotes",
        "UPDATE notes SET project_id = ?1 WHERE project_id = ?2",
    ),
    (
        "AbsorbSnippets",
        "UPDATE snippets SET project_id = ?1 WHERE project_id = ?2",
    ),
    (
        "AbsorbActivity",
        "UPDATE recent_activity SET project_id = ?1 WHERE project_id = ?2",
    ),
    (
        "AbsorbTerminalProfiles",
        "UPDATE terminal_profiles SET project_id = ?1 WHERE project_id = ?2",
    ),
    (
        "AbsorbSavedCommands",
        "UPDATE saved_commands SET project_id = ?1 WHERE project_id = ?2",
    ),
    (
        "AbsorbCommandHistory",
        "UPDATE command_history SET project_id = ?1 WHERE project_id = ?2",
    ),
    (
        "AbsorbUsage",
        "UPDATE usage_sessions SET project_id = ?1 WHERE project_id = ?2",
    ),
    (
        "AbsorbTerminalSessions",
        "UPDATE terminal_sessions SET project_id = ?1 WHERE project_id = ?2",
    ),
    (
        "AbsorbTags",
        "INSERT OR IGNORE INTO project_tags (project_id, tag_id) SELECT ?1, tag_id FROM project_tags WHERE project_id = ?2",
    ),
    (
        "AbsorbFileFavorites",
        "UPDATE OR IGNORE file_favorites SET project_id = ?1 WHERE project_id = ?2",
    ),
    (
        "AbsorbWorkspaces",
        "UPDATE OR IGNORE workspace_projects SET project_id = ?1 WHERE project_id = ?2",
    ),
    (
        "AbsorbEnvironmentDefault",
        r"UPDATE project_env_profiles SET is_default = 0 WHERE project_id = ?2
  AND EXISTS (SELECT 1 FROM project_env_profiles k WHERE k.project_id = ?1 AND k.is_default = 1)",
    ),
    // Two profiles of one name are kept: their secrets are in the vault.
    (
        "AbsorbEnvironmentNames",
        r"UPDATE project_env_profiles SET name = name || ' (' || lower(substr(id, -6)) || ')' WHERE project_id = ?2
  AND EXISTS (SELECT 1 FROM project_env_profiles k WHERE k.project_id = ?1 AND k.name = project_env_profiles.name)",
    ),
    (
        "AbsorbEnvironments",
        "UPDATE project_env_profiles SET project_id = ?1 WHERE project_id = ?2",
    ),
];

/// Gives to `kept` everything the user attached to `absorbed`, which can
/// then be deleted without losing anything.
///
/// # Errors
///
/// SQLite errors.
pub fn absorb_project(conn: &Connection, kept: &str, absorbed: &str) -> rusqlite::Result<()> {
    for (_, sql) in ABSORB {
        conn.prepare_cached(sql)?.execute([kept, absorbed])?;
    }
    Ok(())
}

/// Every query of the file, for the test that prepares them.
#[cfg(test)]
pub(crate) fn all() -> Vec<(&'static str, &'static str)> {
    let mut all = ABSORB.to_vec();
    all.push(("ListProjectMoves", LIST_PROJECT_MOVES));
    all.push(("RefuseProjectMove", REFUSE_PROJECT_MOVE));
    all
}
