//! Queries of the `tasks` domain.

use rusqlite::{Connection, Row, params};

/// A row of `tasks`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskRow {
    pub id: String,
    pub project_id: Option<String>,
    pub parent_id: Option<String>,
    pub title: String,
    pub description: String,
    pub status: String,
    pub priority: i64,
    pub sort_key: String,
    pub start_day: Option<i64>,
    pub due_day: Option<i64>,
    pub recurrence: String,
    pub source_id: Option<String>,
    pub notified: String,
    pub completed_at: Option<i64>,
    pub deleted_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

fn task(r: &Row<'_>) -> rusqlite::Result<TaskRow> {
    Ok(TaskRow {
        id: r.get(0)?,
        project_id: r.get(1)?,
        parent_id: r.get(2)?,
        title: r.get(3)?,
        description: r.get(4)?,
        status: r.get(5)?,
        priority: r.get(6)?,
        sort_key: r.get(7)?,
        start_day: r.get(8)?,
        due_day: r.get(9)?,
        recurrence: r.get(10)?,
        source_id: r.get(11)?,
        notified: r.get(12)?,
        completed_at: r.get(13)?,
        deleted_at: r.get(14)?,
        created_at: r.get(15)?,
        updated_at: r.get(16)?,
    })
}

const LIST_TASKS: &str = r"SELECT id, project_id, parent_id, title, description, status, priority, sort_key, start_day, due_day, recurrence, source_id, notified, completed_at, deleted_at, created_at, updated_at FROM tasks
WHERE (deleted_at IS NOT NULL) = ? ORDER BY sort_key, id";

/// Every task, or every task of the trash, in the manual order.
///
/// # Errors
///
/// SQLite errors.
pub fn list_tasks(conn: &Connection, deleted: bool) -> rusqlite::Result<Vec<TaskRow>> {
    let mut stmt = conn.prepare_cached(LIST_TASKS)?;
    stmt.query_map(params![i64::from(deleted)], task)?.collect()
}

const GET_TASK: &str = r"SELECT id, project_id, parent_id, title, description, status, priority, sort_key, start_day, due_day, recurrence, source_id, notified, completed_at, deleted_at, created_at, updated_at FROM tasks WHERE id = ?";

/// A task, in the trash or not.
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` for an unknown one.
pub fn get_task(conn: &Connection, id: &str) -> rusqlite::Result<TaskRow> {
    let mut stmt = conn.prepare_cached(GET_TASK)?;
    stmt.query_row(params![id], task)
}

const LIST_SUBTASKS: &str = r"SELECT id, project_id, parent_id, title, description, status, priority, sort_key, start_day, due_day, recurrence, source_id, notified, completed_at, deleted_at, created_at, updated_at FROM tasks
WHERE parent_id = ? AND deleted_at IS NULL ORDER BY sort_key, id";

/// The subtasks of a task, without those of the trash.
///
/// # Errors
///
/// SQLite errors.
pub fn list_subtasks(conn: &Connection, parent: &str) -> rusqlite::Result<Vec<TaskRow>> {
    let mut stmt = conn.prepare_cached(LIST_SUBTASKS)?;
    stmt.query_map(params![parent], task)?.collect()
}

const PUT_TASK: &str = r"INSERT INTO tasks (id, project_id, parent_id, title, description, status, priority, sort_key, start_day, due_day, recurrence, source_id, notified, completed_at, deleted_at, created_at, updated_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT (id) DO UPDATE SET project_id = excluded.project_id, title = excluded.title, description = excluded.description,
    status = excluded.status, priority = excluded.priority, sort_key = excluded.sort_key, start_day = excluded.start_day,
    due_day = excluded.due_day, recurrence = excluded.recurrence, notified = excluded.notified,
    completed_at = excluded.completed_at, deleted_at = excluded.deleted_at, updated_at = excluded.updated_at";

/// Creates a task, or writes it again.
///
/// # Errors
///
/// SQLite errors.
pub fn put_task(conn: &Connection, t: &TaskRow) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(PUT_TASK)?;
    stmt.execute(params![
        t.id,
        t.project_id,
        t.parent_id,
        t.title,
        t.description,
        t.status,
        t.priority,
        t.sort_key,
        t.start_day,
        t.due_day,
        t.recurrence,
        t.source_id,
        t.notified,
        t.completed_at,
        t.deleted_at,
        t.created_at,
        t.updated_at
    ])?;
    Ok(())
}

const LAST_TASK_KEY: &str = r"SELECT COALESCE(MAX(sort_key), '') FROM tasks";

/// The last key of the manual order (empty without any task).
///
/// # Errors
///
/// SQLite errors.
pub fn last_task_key(conn: &Connection) -> rusqlite::Result<String> {
    conn.prepare_cached(LAST_TASK_KEY)?.query_row([], |r| r.get(0))
}

const NEXT_TASK_KEY: &str = r"SELECT COALESCE(MIN(sort_key), '') FROM tasks WHERE sort_key > ?";

/// The key that follows `key` in the manual order (empty at the end).
///
/// # Errors
///
/// SQLite errors.
pub fn next_task_key(conn: &Connection, key: &str) -> rusqlite::Result<String> {
    conn.prepare_cached(NEXT_TASK_KEY)?
        .query_row(params![key], |r| r.get(0))
}

const LIST_TASKS_DUE: &str = r"SELECT id, project_id, parent_id, title, description, status, priority, sort_key, start_day, due_day, recurrence, source_id, notified, completed_at, deleted_at, created_at, updated_at FROM tasks
WHERE due_day IS NOT NULL AND completed_at IS NULL AND due_day <= ? AND deleted_at IS NULL ORDER BY due_day, sort_key";

/// The tasks not finished whose last day is `day` at most.
///
/// # Errors
///
/// SQLite errors.
pub fn list_tasks_due(conn: &Connection, day: i64) -> rusqlite::Result<Vec<TaskRow>> {
    let mut stmt = conn.prepare_cached(LIST_TASKS_DUE)?;
    stmt.query_map(params![day], task)?.collect()
}

const SET_SUBTASKS_PROJECT: &str = r"UPDATE tasks SET project_id = ? WHERE parent_id = ?";

/// Puts the subtasks of a task in a project.
///
/// # Errors
///
/// SQLite errors.
pub fn set_subtasks_project(conn: &Connection, parent: &str, project: Option<&str>) -> rusqlite::Result<()> {
    conn.prepare_cached(SET_SUBTASKS_PROJECT)?
        .execute(params![project, parent])?;
    Ok(())
}

const RESTORE_SUBTASKS: &str = r"UPDATE tasks SET deleted_at = NULL WHERE parent_id = ? AND deleted_at = ?";

/// Takes out of the trash the subtasks deleted with their task.
///
/// # Errors
///
/// SQLite errors.
pub fn restore_subtasks(conn: &Connection, parent: &str, deleted_at: i64) -> rusqlite::Result<()> {
    conn.prepare_cached(RESTORE_SUBTASKS)?
        .execute(params![parent, deleted_at])?;
    Ok(())
}

const PURGE_TASKS: &str = r"DELETE FROM tasks WHERE deleted_at IS NOT NULL AND deleted_at < ?";

/// Deletes for good the tasks put in the trash before `before`.
///
/// # Errors
///
/// SQLite errors.
pub fn purge_tasks(conn: &Connection, before: i64) -> rusqlite::Result<usize> {
    conn.prepare_cached(PURGE_TASKS)?.execute(params![before])
}

/// A tag of a task.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskTagRow {
    pub task_id: String,
    pub tag_id: String,
    pub name: String,
    pub color: String,
}

const LIST_TASK_TAGS: &str = r"SELECT l.task_id, t.id, t.name, COALESCE(t.color, '') FROM task_tags l JOIN tags t ON t.id = l.tag_id ORDER BY t.name COLLATE NOCASE";

/// The tags of every task, by name.
///
/// # Errors
///
/// SQLite errors.
pub fn list_task_tags(conn: &Connection) -> rusqlite::Result<Vec<TaskTagRow>> {
    let mut stmt = conn.prepare_cached(LIST_TASK_TAGS)?;
    stmt.query_map([], |r| {
        Ok(TaskTagRow {
            task_id: r.get(0)?,
            tag_id: r.get(1)?,
            name: r.get(2)?,
            color: r.get(3)?,
        })
    })?
    .collect()
}

const CLEAR_TASK_TAGS: &str = r"DELETE FROM task_tags WHERE task_id = ?";

/// Takes every tag off a task.
///
/// # Errors
///
/// SQLite errors.
pub fn clear_task_tags(conn: &Connection, task_id: &str) -> rusqlite::Result<()> {
    conn.prepare_cached(CLEAR_TASK_TAGS)?.execute(params![task_id])?;
    Ok(())
}

const ADD_TASK_TAG: &str = r"INSERT OR IGNORE INTO task_tags (task_id, tag_id) VALUES (?, ?)";

/// Gives a tag to a task.
///
/// # Errors
///
/// SQLite errors (an unknown tag breaks a foreign key).
pub fn add_task_tag(conn: &Connection, task_id: &str, tag_id: &str) -> rusqlite::Result<()> {
    conn.prepare_cached(ADD_TASK_TAG)?
        .execute(params![task_id, tag_id])?;
    Ok(())
}

const COPY_TASK_TAGS: &str =
    r"INSERT OR IGNORE INTO task_tags (task_id, tag_id) SELECT ?, tag_id FROM task_tags WHERE task_id = ?";

/// Gives the tags of the task `from` to the task `to`.
///
/// # Errors
///
/// SQLite errors.
pub fn copy_task_tags(conn: &Connection, to: &str, from: &str) -> rusqlite::Result<()> {
    conn.prepare_cached(COPY_TASK_TAGS)?.execute(params![to, from])?;
    Ok(())
}

const MOVE_TAG_TASKS: &str =
    r"INSERT OR IGNORE INTO task_tags (task_id, tag_id) SELECT task_id, ? FROM task_tags WHERE tag_id = ?";

/// Gives the tag `target` to the tasks of the tag `source`.
///
/// # Errors
///
/// SQLite errors.
pub fn move_tag_tasks(conn: &Connection, target: &str, source: &str) -> rusqlite::Result<()> {
    conn.prepare_cached(MOVE_TAG_TASKS)?
        .execute(params![target, source])?;
    Ok(())
}

/// A row of `task_events`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskEventRow {
    pub id: String,
    pub task_id: String,
    pub kind: String,
    pub old_value: String,
    pub new_value: String,
    pub created_at: i64,
}

const INSERT_TASK_EVENT: &str = r"INSERT INTO task_events (id, task_id, kind, old_value, new_value, created_at) VALUES (?, ?, ?, ?, ?, ?)";

/// Adds an event to the history of a task.
///
/// # Errors
///
/// SQLite errors.
pub fn insert_task_event(conn: &Connection, e: &TaskEventRow) -> rusqlite::Result<()> {
    conn.prepare_cached(INSERT_TASK_EVENT)?.execute(params![
        e.id,
        e.task_id,
        e.kind,
        e.old_value,
        e.new_value,
        e.created_at
    ])?;
    Ok(())
}

const LIST_TASK_EVENTS: &str = r"SELECT id, task_id, kind, old_value, new_value, created_at FROM task_events WHERE task_id = ? ORDER BY created_at DESC, id DESC LIMIT 200";

/// The history of a task, most recent first (200 events at most).
///
/// # Errors
///
/// SQLite errors.
pub fn list_task_events(conn: &Connection, task_id: &str) -> rusqlite::Result<Vec<TaskEventRow>> {
    let mut stmt = conn.prepare_cached(LIST_TASK_EVENTS)?;
    stmt.query_map(params![task_id], |r| {
        Ok(TaskEventRow {
            id: r.get(0)?,
            task_id: r.get(1)?,
            kind: r.get(2)?,
            old_value: r.get(3)?,
            new_value: r.get(4)?,
            created_at: r.get(5)?,
        })
    })?
    .collect()
}

const DELETE_TASK: &str = r"DELETE FROM tasks WHERE id = ?";

/// Deletes a task for good, with its subtasks.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_task(conn: &Connection, id: &str) -> rusqlite::Result<usize> {
    conn.prepare_cached(DELETE_TASK)?.execute(params![id])
}

/// Every query of the file, for the test that prepares them.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("ListTasks", LIST_TASKS),
    ("GetTask", GET_TASK),
    ("ListSubtasks", LIST_SUBTASKS),
    ("PutTask", PUT_TASK),
    ("LastTaskKey", LAST_TASK_KEY),
    ("NextTaskKey", NEXT_TASK_KEY),
    ("ListTasksDue", LIST_TASKS_DUE),
    ("SetSubtasksProject", SET_SUBTASKS_PROJECT),
    ("RestoreSubtasks", RESTORE_SUBTASKS),
    ("PurgeTasks", PURGE_TASKS),
    ("ListTaskTags", LIST_TASK_TAGS),
    ("ClearTaskTags", CLEAR_TASK_TAGS),
    ("AddTaskTag", ADD_TASK_TAG),
    ("CopyTaskTags", COPY_TASK_TAGS),
    ("MoveTagTasks", MOVE_TAG_TASKS),
    ("InsertTaskEvent", INSERT_TASK_EVENT),
    ("ListTaskEvents", LIST_TASK_EVENTS),
    ("DeleteTask", DELETE_TASK),
];
