//! Queries of what the tasks are linked to.

use rusqlite::{Connection, params};

/// A row of `task_links`, without its task.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskLinkRow {
    pub kind: String,
    pub reference: String,
    pub project_id: Option<String>,
    pub title: String,
}

// The title of a note is the one it has now; a note in the trash is hidden.
const LIST_TASK_LINKS: &str = r"SELECT l.kind, l.reference, l.project_id, COALESCE(n.title, l.title)
FROM task_links l LEFT JOIN notes n ON n.id = l.note_id
WHERE l.task_id = ? AND (l.note_id IS NULL OR n.deleted_at IS NULL)
ORDER BY l.created_at, l.kind, l.reference";

/// What a task is linked to, in the order it was.
///
/// # Errors
///
/// SQLite errors.
pub fn list_task_links(conn: &Connection, task: &str) -> rusqlite::Result<Vec<TaskLinkRow>> {
    let mut stmt = conn.prepare_cached(LIST_TASK_LINKS)?;
    stmt.query_map([task], |r| {
        Ok(TaskLinkRow {
            kind: r.get(0)?,
            reference: r.get(1)?,
            project_id: r.get(2)?,
            title: r.get(3)?,
        })
    })?
    .collect()
}

const PUT_TASK_LINK: &str = r"INSERT INTO task_links (task_id, kind, reference, note_id, project_id, title, created_at)
VALUES (?1, ?2, ?3, CASE WHEN ?2 = 'note' THEN ?3 END, ?4, ?5, ?6)
ON CONFLICT (task_id, kind, reference) DO UPDATE SET project_id = excluded.project_id, title = excluded.title";

/// Links a task; an existing link takes the new title and project.
///
/// # Errors
///
/// SQLite errors.
pub fn put_task_link(conn: &Connection, task: &str, link: &TaskLinkRow, now: i64) -> rusqlite::Result<()> {
    conn.prepare_cached(PUT_TASK_LINK)?.execute(params![
        task,
        link.kind,
        link.reference,
        link.project_id,
        link.title,
        now
    ])?;
    Ok(())
}

const DELETE_TASK_LINK: &str = r"DELETE FROM task_links WHERE task_id = ? AND kind = ? AND reference = ?";

/// Removes a link.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_task_link(
    conn: &Connection,
    task: &str,
    kind: &str,
    reference: &str,
) -> rusqlite::Result<usize> {
    conn.prepare_cached(DELETE_TASK_LINK)?
        .execute([task, kind, reference])
}

const LIST_LINKED_TASKS: &str = r"SELECT t.id, t.title FROM task_links l JOIN tasks t ON t.id = l.task_id
WHERE l.kind = ? AND l.reference = ? AND t.deleted_at IS NULL
ORDER BY t.completed_at IS NOT NULL, l.created_at, t.id";

/// Identifier and title of the tasks linked to something: those to do
/// first.
///
/// # Errors
///
/// SQLite errors.
pub fn list_linked_tasks(
    conn: &Connection,
    kind: &str,
    reference: &str,
) -> rusqlite::Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare_cached(LIST_LINKED_TASKS)?;
    stmt.query_map([kind, reference], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect()
}

/// Every query of the file, for the test that prepares them.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("ListTaskLinks", LIST_TASK_LINKS),
    ("PutTaskLink", PUT_TASK_LINK),
    ("DeleteTaskLink", DELETE_TASK_LINK),
    ("ListLinkedTasks", LIST_LINKED_TASKS),
];
