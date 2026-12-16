//! Queries of `internal/db/queries/projects.sql`, ported from the Go version.

use rusqlite::Connection;
use rusqlite::types::Value;

/// Parameters of [`add_project_tag`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AddProjectTagParams {
    pub project_id: String,
    pub tag_id: String,
}

const ADD_PROJECT_TAG: &str = r"INSERT INTO project_tags (project_id, tag_id)
SELECT p.id, t.id FROM projects p, tags t WHERE p.id = ?1 AND t.id = ?2
ON CONFLICT DO NOTHING";

/// `AddProjectTag` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn add_project_tag(conn: &Connection, arg: &AddProjectTagParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(ADD_PROJECT_TAG)?;
    stmt.execute(rusqlite::params![arg.project_id, arg.tag_id])?;
    Ok(())
}

const DELETE_TAG: &str = r"DELETE FROM tags WHERE id = ?";

/// `DeleteTag` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn delete_tag(conn: &Connection, id: &str) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(DELETE_TAG)?;
    stmt.execute(rusqlite::params![id])
}

const GET_TAG_ID_BY_NAME: &str = r"SELECT id FROM tags WHERE name = ?";

/// `GetTagIDByName` (`:one`).
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` when no row matches.
pub fn get_tag_id_by_name(conn: &Connection, name: &str) -> rusqlite::Result<String> {
    let mut stmt = conn.prepare_cached(GET_TAG_ID_BY_NAME)?;
    stmt.query_row(rusqlite::params![name], |r| r.get(0))
}

/// Parameters of [`insert_activity`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InsertActivityParams {
    pub id: String,
    pub kind: String,
    pub project_id: Option<String>,
    pub summary: String,
    pub metadata_json: Option<String>,
    pub occurred_at: i64,
}

const INSERT_ACTIVITY: &str = r"
INSERT INTO recent_activity (id, kind, project_id, summary, metadata_json, occurred_at)
VALUES (?, ?, ?, ?, ?, ?)";

/// `InsertActivity` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn insert_activity(conn: &Connection, arg: &InsertActivityParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(INSERT_ACTIVITY)?;
    stmt.execute(rusqlite::params![
        arg.id,
        arg.kind,
        arg.project_id,
        arg.summary,
        arg.metadata_json,
        arg.occurred_at
    ])?;
    Ok(())
}

/// Parameters of [`insert_project`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InsertProjectParams {
    pub id: String,
    pub name: String,
    pub path: String,
    pub path_key: String,
    pub source: String,
    pub is_git: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

const INSERT_PROJECT: &str = r"INSERT INTO projects (id, name, path, path_key, source, status, is_git, created_at, updated_at)
VALUES (?, ?, ?, ?, ?, 'active', ?, ?, ?)";

/// `InsertProject` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn insert_project(conn: &Connection, arg: &InsertProjectParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(INSERT_PROJECT)?;
    stmt.execute(rusqlite::params![
        arg.id,
        arg.name,
        arg.path,
        arg.path_key,
        arg.source,
        arg.is_git,
        arg.created_at,
        arg.updated_at
    ])?;
    Ok(())
}

/// Parameters of [`insert_tag`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InsertTagParams {
    pub id: String,
    pub name: String,
    pub color: Option<String>,
}

const INSERT_TAG: &str = r"INSERT INTO tags (id, name, color) VALUES (?, ?, ?)";

/// `InsertTag` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn insert_tag(conn: &Connection, arg: &InsertTagParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(INSERT_TAG)?;
    stmt.execute(rusqlite::params![arg.id, arg.name, arg.color])?;
    Ok(())
}

/// Parameters of [`list_project_activity`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListProjectActivityParams {
    pub project_id: Option<String>,
    pub limit: i64,
}

/// Row of [`list_project_activity`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListProjectActivityRow {
    pub id: String,
    pub kind: String,
    pub metadata_json: String,
    pub occurred_at: i64,
}

const LIST_PROJECT_ACTIVITY: &str = r"SELECT id, kind, CAST(COALESCE(metadata_json, '{}') AS TEXT) AS metadata_json, occurred_at
FROM recent_activity WHERE project_id = ? ORDER BY occurred_at DESC LIMIT ?";

/// `ListProjectActivity` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_project_activity(
    conn: &Connection,
    arg: &ListProjectActivityParams,
) -> rusqlite::Result<Vec<ListProjectActivityRow>> {
    let mut stmt = conn.prepare_cached(LIST_PROJECT_ACTIVITY)?;
    stmt.query_map(rusqlite::params![arg.project_id, arg.limit], |r| {
        Ok(ListProjectActivityRow {
            id: r.get(0)?,
            kind: r.get(1)?,
            metadata_json: r.get(2)?,
            occurred_at: r.get(3)?,
        })
    })?
    .collect()
}

/// Parameters of [`list_projects`].
#[derive(Clone, Debug, PartialEq)]
pub struct ListProjectsParams {
    pub id: Value,
    pub statuses: Value,
    pub text: Value,
    pub favorites_only: Value,
    pub volume_id: Value,
    pub tags: Value,
    pub languages: Value,
    pub technologies: Value,
    pub github: Value,
    pub github_or_manual: Value,
    pub git_states: Value,
    pub page_offset: i64,
    pub page_limit: i64,
}

/// Row of [`list_projects`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListProjectsRow {
    pub id: String,
    pub name: String,
    pub display_name: Option<String>,
    pub path: String,
    pub description: Option<String>,
    pub primary_language: Option<String>,
    pub detected_language: Option<String>,
    pub source: String,
    pub status: String,
    pub short_notes: Option<String>,
    pub editor_override: Option<String>,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub parent_project_id: Option<String>,
    pub is_favorite: i64,
    pub is_git: i64,
    pub volume_id: Option<String>,
    pub last_opened_at: Option<i64>,
    pub last_modified_at: Option<i64>,
    pub created_at: i64,
    pub repo_kind: String,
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
    pub status_checked_at: Option<i64>,
    pub status_error: Option<String>,
    pub last_commit_at: Option<i64>,
    pub last_commit_subject: Option<String>,
    pub last_commit_author: Option<String>,
    pub provider: String,
    pub host: String,
    pub owner: String,
    pub repo_name: String,
    pub clones: i64,
    pub technologies_json: String,
    pub tags_json: String,
    pub submodules: i64,
    pub workspace_kind: String,
    pub modules_json: String,
    pub total: i64,
}

const LIST_PROJECTS: &str = r"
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
WHERE (?1 = '' OR p.id = ?1)
  -- Submodules are listed under their repository, not as projects.
  AND (?1 != '' OR p.parent_project_id IS NULL)
  AND (?2 = '[]' OR p.status IN (SELECT value FROM json_each(?2)))
  AND (?3 = ''
       OR instr(lower(p.name), lower(?3)) > 0
       OR instr(lower(COALESCE(p.display_name, '')), lower(?3)) > 0
       OR instr(lower(p.path), lower(?3)) > 0
       OR instr(lower(COALESCE(p.description, '')), lower(?3)) > 0
       OR EXISTS (SELECT 1 FROM project_tags pt JOIN tags g ON g.id = pt.tag_id
                  WHERE pt.project_id = p.id AND instr(lower(g.name), lower(?3)) > 0))
  AND (?4 = 0 OR p.is_favorite = 1)
  AND (?5 = '' OR p.volume_id = ?5)
  AND (?6 = '[]'
       OR EXISTS (SELECT 1 FROM project_tags pt
                  WHERE pt.project_id = p.id AND pt.tag_id IN (SELECT value FROM json_each(?6))))
  AND (?7 = '[]'
       OR p.primary_language IN (SELECT value FROM json_each(?7))
       OR EXISTS (SELECT 1 FROM project_technologies t
                  WHERE t.project_id = p.id AND t.technology IN (SELECT value FROM json_each(?7))))
  AND (?8 = '[]'
       OR EXISTS (SELECT 1 FROM project_technologies t
                  WHERE t.project_id = p.id AND t.technology IN (SELECT value FROM json_each(?8))))
  AND (?9 < 0
       OR COALESCE(m.provider = 'github' AND m.host = 'github.com', 0) = ?9)
  AND (?10 = 0 OR p.source = 'manual'
       OR COALESCE(m.provider = 'github' AND m.host = 'github.com', 0) = 1)
  AND (?11 = '[]'
       OR (r.status_checked_at IS NOT NULL AND r.status_error IS NULL AND (
              ('modified' IN (SELECT value FROM json_each(?11))
               AND r.staged_count + r.unstaged_count + r.untracked_count > 0)
           OR ('ahead' IN (SELECT value FROM json_each(?11)) AND r.ahead > 0)
           OR ('behind' IN (SELECT value FROM json_each(?11)) AND r.behind > 0)
           OR ('conflicts' IN (SELECT value FROM json_each(?11)) AND r.conflict_count > 0)
           OR ('clean' IN (SELECT value FROM json_each(?11))
               AND r.staged_count + r.unstaged_count + r.untracked_count + r.conflict_count = 0))))
ORDER BY p.is_favorite DESC, lower(COALESCE(p.display_name, p.name)), p.path_key
LIMIT ?13 OFFSET ?12";

/// `ListProjects` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_projects(conn: &Connection, arg: &ListProjectsParams) -> rusqlite::Result<Vec<ListProjectsRow>> {
    let mut stmt = conn.prepare_cached(LIST_PROJECTS)?;
    stmt.query_map(
        rusqlite::params![
            arg.id,
            arg.statuses,
            arg.text,
            arg.favorites_only,
            arg.volume_id,
            arg.tags,
            arg.languages,
            arg.technologies,
            arg.github,
            arg.github_or_manual,
            arg.git_states,
            arg.page_offset,
            arg.page_limit
        ],
        |r| {
            Ok(ListProjectsRow {
                id: r.get(0)?,
                name: r.get(1)?,
                display_name: r.get(2)?,
                path: r.get(3)?,
                description: r.get(4)?,
                primary_language: r.get(5)?,
                detected_language: r.get(6)?,
                source: r.get(7)?,
                status: r.get(8)?,
                short_notes: r.get(9)?,
                editor_override: r.get(10)?,
                color: r.get(11)?,
                icon: r.get(12)?,
                parent_project_id: r.get(13)?,
                is_favorite: r.get(14)?,
                is_git: r.get(15)?,
                volume_id: r.get(16)?,
                last_opened_at: r.get(17)?,
                last_modified_at: r.get(18)?,
                created_at: r.get(19)?,
                repo_kind: r.get(20)?,
                head_branch: r.get(21)?,
                head_commit: r.get(22)?,
                is_detached: r.get(23)?,
                is_unborn: r.get(24)?,
                upstream: r.get(25)?,
                ahead: r.get(26)?,
                behind: r.get(27)?,
                staged_count: r.get(28)?,
                unstaged_count: r.get(29)?,
                untracked_count: r.get(30)?,
                conflict_count: r.get(31)?,
                status_checked_at: r.get(32)?,
                status_error: r.get(33)?,
                last_commit_at: r.get(34)?,
                last_commit_subject: r.get(35)?,
                last_commit_author: r.get(36)?,
                provider: r.get(37)?,
                host: r.get(38)?,
                owner: r.get(39)?,
                repo_name: r.get(40)?,
                clones: r.get(41)?,
                technologies_json: r.get(42)?,
                tags_json: r.get(43)?,
                submodules: r.get(44)?,
                workspace_kind: r.get(45)?,
                modules_json: r.get(46)?,
                total: r.get(47)?,
            })
        },
    )?
    .collect()
}

/// Row of [`list_tags`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListTagsRow {
    pub id: String,
    pub name: String,
    pub color: String,
    pub projects: i64,
}

const LIST_TAGS: &str = r"
SELECT t.id, t.name, CAST(COALESCE(t.color, '') AS TEXT) AS color,
       CAST((SELECT COUNT(*) FROM project_tags pt WHERE pt.tag_id = t.id) AS INTEGER) AS projects
FROM tags t
ORDER BY t.name COLLATE NOCASE";

/// `ListTags` (`:many`).
///
/// # Errors
///
/// SQLite errors.
pub fn list_tags(conn: &Connection) -> rusqlite::Result<Vec<ListTagsRow>> {
    let mut stmt = conn.prepare_cached(LIST_TAGS)?;
    stmt.query_map(rusqlite::params![], |r| {
        Ok(ListTagsRow {
            id: r.get(0)?,
            name: r.get(1)?,
            color: r.get(2)?,
            projects: r.get(3)?,
        })
    })?
    .collect()
}

/// Parameters of [`move_tag_projects`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MoveTagProjectsParams {
    pub target: String,
    pub source: String,
}

const MOVE_TAG_PROJECTS: &str = r"INSERT INTO project_tags (project_id, tag_id)
SELECT src.project_id, ?1 FROM project_tags AS src WHERE src.tag_id = ?2
ON CONFLICT DO NOTHING";

/// `MoveTagProjects` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn move_tag_projects(conn: &Connection, arg: &MoveTagProjectsParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(MOVE_TAG_PROJECTS)?;
    stmt.execute(rusqlite::params![arg.target, arg.source])?;
    Ok(())
}

const PURGE_ACTIVITY: &str = r"DELETE FROM recent_activity WHERE occurred_at < ?";

/// `PurgeActivity` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn purge_activity(conn: &Connection, occurred_at: i64) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(PURGE_ACTIVITY)?;
    stmt.execute(rusqlite::params![occurred_at])
}

const REMOVE_PROJECT: &str = r"DELETE FROM projects WHERE id = ?";

/// `RemoveProject` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn remove_project(conn: &Connection, id: &str) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(REMOVE_PROJECT)?;
    stmt.execute(rusqlite::params![id])
}

/// Parameters of [`remove_project_tag`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoveProjectTagParams {
    pub project_id: String,
    pub tag_id: String,
}

const REMOVE_PROJECT_TAG: &str = r"DELETE FROM project_tags WHERE project_id = ? AND tag_id = ?";

/// `RemoveProjectTag` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn remove_project_tag(conn: &Connection, arg: &RemoveProjectTagParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(REMOVE_PROJECT_TAG)?;
    stmt.execute(rusqlite::params![arg.project_id, arg.tag_id])?;
    Ok(())
}

/// Parameters of [`set_project_favorite`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetProjectFavoriteParams {
    pub is_favorite: i64,
    pub updated_at: i64,
    pub id: String,
}

const SET_PROJECT_FAVORITE: &str = r"UPDATE projects SET is_favorite = ?, updated_at = ? WHERE id = ?";

/// `SetProjectFavorite` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_project_favorite(conn: &Connection, arg: &SetProjectFavoriteParams) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(SET_PROJECT_FAVORITE)?;
    stmt.execute(rusqlite::params![arg.is_favorite, arg.updated_at, arg.id])
}

/// Parameters of [`set_project_modified`].
#[derive(Clone, Debug, PartialEq)]
pub struct SetProjectModifiedParams {
    pub modified_at: Value,
    pub id: String,
}

const SET_PROJECT_MODIFIED: &str = r"UPDATE projects SET last_modified_at = MAX(COALESCE(last_modified_at, 0), ?1)
WHERE id = ?2";

/// `SetProjectModified` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_project_modified(conn: &Connection, arg: &SetProjectModifiedParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(SET_PROJECT_MODIFIED)?;
    stmt.execute(rusqlite::params![arg.modified_at, arg.id])?;
    Ok(())
}

/// Parameters of [`set_project_opened`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetProjectOpenedParams {
    pub last_opened_at: Option<i64>,
    pub id: String,
}

const SET_PROJECT_OPENED: &str = r"UPDATE projects SET last_opened_at = ? WHERE id = ?";

/// `SetProjectOpened` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_project_opened(conn: &Connection, arg: &SetProjectOpenedParams) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(SET_PROJECT_OPENED)?;
    stmt.execute(rusqlite::params![arg.last_opened_at, arg.id])
}

/// Parameters of [`set_project_user_status`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetProjectUserStatusParams {
    pub status: String,
    pub updated_at: i64,
    pub id: String,
}

const SET_PROJECT_USER_STATUS: &str = r"UPDATE projects SET status = ?, updated_at = ?
WHERE id = ? AND status IN ('active', 'archived', 'hidden')";

/// `SetProjectUserStatus` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_project_user_status(
    conn: &Connection,
    arg: &SetProjectUserStatusParams,
) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(SET_PROJECT_USER_STATUS)?;
    stmt.execute(rusqlite::params![arg.status, arg.updated_at, arg.id])
}

/// Parameters of [`update_project_metadata`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateProjectMetadataParams {
    pub display_name: Option<String>,
    pub description: Option<String>,
    pub editor_override: Option<String>,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub short_notes: Option<String>,
    pub updated_at: i64,
    pub id: String,
}

const UPDATE_PROJECT_METADATA: &str = r"UPDATE projects SET
    display_name    = ?,
    description     = ?,
    editor_override = ?,
    color           = ?,
    icon            = ?,
    short_notes     = ?,
    updated_at      = ?
WHERE id = ?";

/// `UpdateProjectMetadata` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn update_project_metadata(
    conn: &Connection,
    arg: &UpdateProjectMetadataParams,
) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(UPDATE_PROJECT_METADATA)?;
    stmt.execute(rusqlite::params![
        arg.display_name,
        arg.description,
        arg.editor_override,
        arg.color,
        arg.icon,
        arg.short_notes,
        arg.updated_at,
        arg.id
    ])
}

/// Parameters of [`update_tag`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateTagParams {
    pub name: String,
    pub color: Option<String>,
    pub id: String,
}

const UPDATE_TAG: &str = r"UPDATE tags SET name = ?, color = ? WHERE id = ?";

/// `UpdateTag` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn update_tag(conn: &Connection, arg: &UpdateTagParams) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(UPDATE_TAG)?;
    stmt.execute(rusqlite::params![arg.name, arg.color, arg.id])
}

/// Every query of the file, for the test that prepares them.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("AddProjectTag", ADD_PROJECT_TAG),
    ("DeleteTag", DELETE_TAG),
    ("GetTagIDByName", GET_TAG_ID_BY_NAME),
    ("InsertActivity", INSERT_ACTIVITY),
    ("InsertProject", INSERT_PROJECT),
    ("InsertTag", INSERT_TAG),
    ("ListProjectActivity", LIST_PROJECT_ACTIVITY),
    ("ListProjects", LIST_PROJECTS),
    ("ListTags", LIST_TAGS),
    ("MoveTagProjects", MOVE_TAG_PROJECTS),
    ("PurgeActivity", PURGE_ACTIVITY),
    ("RemoveProject", REMOVE_PROJECT),
    ("RemoveProjectTag", REMOVE_PROJECT_TAG),
    ("SetProjectFavorite", SET_PROJECT_FAVORITE),
    ("SetProjectModified", SET_PROJECT_MODIFIED),
    ("SetProjectOpened", SET_PROJECT_OPENED),
    ("SetProjectUserStatus", SET_PROJECT_USER_STATUS),
    ("UpdateProjectMetadata", UPDATE_PROJECT_METADATA),
    ("UpdateTag", UPDATE_TAG),
];
