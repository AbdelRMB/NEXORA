//! The tasks in the database.

use std::collections::HashMap;
use std::sync::Arc;

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Clock, ErrorCode, Id};
use nexora_db::queries::tasks::{self as q, TaskEventRow, TaskRow};
use nexora_db::{Db, DbResultExt, Transaction};

use crate::day::Day;
use crate::model::{Change, Event, EventKind, NewTask, Priority, Status, Tag, Task};
use crate::order;
use crate::recurrence::Rule;

/// Days a deleted task stays in the trash.
pub const TRASH_DAYS: i64 = 30;
/// Characters of a title at most.
pub const MAX_TITLE: usize = 500;
/// Bytes of a description at most.
pub const MAX_DESCRIPTION: usize = 100_000;
/// Tasks changed at once at most.
const MAX_BATCH: usize = 5000;

/// A task whose last day comes, or is over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reminder {
    /// The task.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Its last day.
    pub due: Day,
    /// The day is over.
    pub late: bool,
}

/// The tasks of a database.
#[derive(Clone, Debug)]
pub struct Repository {
    pub(crate) db: Arc<Db>,
    clock: Arc<dyn Clock>,
}

pub(crate) fn invalid(field: &str) -> AppError {
    AppError::new(ErrorCode::InvalidArgument).param("field", field)
}

pub(crate) fn clean_title(title: &str) -> Result<String, AppError> {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() || title.chars().count() > MAX_TITLE {
        return Err(invalid("title"));
    }
    Ok(title)
}

pub(crate) fn clean_description(text: &str) -> Result<String, AppError> {
    if text.len() > MAX_DESCRIPTION {
        return Err(invalid("description"));
    }
    Ok(text.to_string())
}

pub(crate) fn read(tx: &Transaction<'_>, id: &str) -> Result<TaskRow, AppError> {
    match q::get_task(tx, id) {
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            Err(AppError::new(ErrorCode::NotFound).param("task", id))
        }
        other => other.db(),
    }
}

fn task_of(row: TaskRow) -> Task {
    Task {
        id: row.id,
        project_id: row.project_id,
        parent_id: row.parent_id,
        title: row.title,
        description: row.description,
        status: Status::parse(&row.status).unwrap_or_default(),
        priority: Priority::of_level(row.priority),
        sort_key: row.sort_key,
        start: row.start_day.map(Day),
        due: row.due_day.map(Day),
        recurrence: Rule::parse(&row.recurrence),
        tags: Vec::new(),
        subtasks: (0, 0),
        completed_at: row.completed_at,
        deleted_at: row.deleted_at,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

/// What a change happens at: the time, and the day of the user.
#[derive(Clone, Copy)]
struct Moment {
    now: i64,
    today: Day,
}

pub(crate) fn event(
    tx: &Transaction<'_>,
    task: &str,
    kind: EventKind,
    old: &str,
    new: &str,
    now: i64,
) -> Result<(), AppError> {
    q::insert_task_event(
        tx,
        &TaskEventRow {
            id: Id::new().to_string(),
            task_id: task.to_string(),
            kind: kind.as_str().to_string(),
            old_value: old.to_string(),
            new_value: new.to_string(),
            created_at: now,
        },
    )
    .db()
}

fn set_tags(tx: &Transaction<'_>, task: &str, tags: &[String]) -> Result<(), AppError> {
    q::clear_task_tags(tx, task).db()?;
    for tag in tags {
        q::add_task_tag(tx, task, Id::parse(tag)?.as_str()).db()?;
    }
    Ok(())
}

fn iso(day: Option<i64>) -> String {
    day.map_or_default(|d| Day(d).iso())
}

/// Moves the day kept by a rule with the last day of its task.
fn follow_due(rule: Rule, old: Option<Day>, new: Day) -> Rule {
    let Some(old) = old else {
        return rule.anchored(new);
    };
    let mut rule = rule;
    if u32::from(rule.month_day) == old.ymd().2 {
        rule.month_day = 0;
    }
    if rule.weekdays == 1 << old.weekday() {
        rule.weekdays = 0;
    }
    rule.anchored(new)
}

/// Creates the occurrence that follows `row`, just finished: the same task,
/// its dates and those of its subtasks moved.
fn repeat(tx: &Transaction<'_>, row: &TaskRow, at: Moment) -> Result<(), AppError> {
    let Some(rule) = Rule::parse(&row.recurrence) else {
        return Ok(());
    };
    let due = row.due_day.map_or(at.today, Day);
    let Some(next) = rule.next(due, at.today) else {
        return Ok(());
    };
    let shift = next.0 - due.0;
    let copy = |from: &TaskRow, parent: Option<String>, sort_key: String| TaskRow {
        id: Id::new().to_string(),
        parent_id: parent,
        status: Status::Todo.as_str().to_string(),
        sort_key,
        start_day: from.start_day.map(|d| d + shift),
        due_day: from.due_day.map(|d| d + shift),
        source_id: Some(from.id.clone()),
        notified: String::new(),
        completed_at: None,
        created_at: at.now,
        updated_at: at.now,
        ..from.clone()
    };
    let following = q::next_task_key(tx, &row.sort_key).db()?;
    let mut task = copy(row, None, order::between(&row.sort_key, &following));
    task.due_day = Some(next.0);
    q::put_task(tx, &task).db()?;
    q::copy_task_tags(tx, &task.id, &row.id).db()?;
    event(tx, &task.id, EventKind::Created, "", "", at.now)?;
    for sub in q::list_subtasks(tx, &row.id).db()? {
        let new = copy(&sub, Some(task.id.clone()), sub.sort_key.clone());
        q::put_task(tx, &new).db()?;
        q::copy_task_tags(tx, &new.id, &sub.id).db()?;
        event(tx, &new.id, EventKind::Created, "", "", at.now)?;
    }
    Ok(())
}

fn set_status(tx: &Transaction<'_>, row: &mut TaskRow, status: Status, at: Moment) -> Result<(), AppError> {
    if row.status == status.as_str() {
        return Ok(());
    }
    event(
        tx,
        &row.id,
        EventKind::Status,
        &row.status,
        status.as_str(),
        at.now,
    )?;
    row.status = status.as_str().to_string();
    if status == Status::Done {
        row.completed_at = Some(at.now);
        repeat(tx, row, at)?;
        // The next occurrence carries the series on.
        row.recurrence.clear();
    } else {
        row.completed_at = None;
    }
    Ok(())
}

fn set_project(
    tx: &Transaction<'_>,
    row: &mut TaskRow,
    project: Option<&String>,
    now: i64,
) -> Result<(), AppError> {
    // A subtask stays in the project of its task.
    if row.parent_id.is_some() {
        return Err(invalid("project"));
    }
    let project = project.map(|p| Id::parse(p)).transpose()?.map(|p| p.to_string());
    if row.project_id == project {
        return Ok(());
    }
    let name = |p: &Option<String>| p.clone().unwrap_or_default();
    event(
        tx,
        &row.id,
        EventKind::Project,
        &name(&row.project_id),
        &name(&project),
        now,
    )?;
    q::set_subtasks_project(tx, &row.id, project.as_deref()).db()?;
    row.project_id = project;
    Ok(())
}

fn set_due(tx: &Transaction<'_>, row: &mut TaskRow, due: Option<Day>, now: i64) -> Result<(), AppError> {
    let new = due.map(|d| d.0);
    if new == row.due_day {
        return Ok(());
    }
    event(tx, &row.id, EventKind::Due, &iso(row.due_day), &iso(new), now)?;
    match (Rule::parse(&row.recurrence), due) {
        (Some(rule), Some(due)) => {
            row.recurrence = follow_due(rule, row.due_day.map(Day), due).to_string();
        }
        // Without a day, nothing says when it comes back.
        (Some(_), None) => row.recurrence.clear(),
        (None, _) => {}
    }
    row.due_day = new;
    row.notified.clear();
    if let (Some(start), Some(due)) = (row.start_day, new)
        && start > due
    {
        row.start_day = new;
    }
    Ok(())
}

fn apply(tx: &Transaction<'_>, row: &mut TaskRow, change: &Change, at: Moment) -> Result<(), AppError> {
    match change {
        Change::Title(title) => {
            let title = clean_title(title)?;
            if title != row.title {
                event(tx, &row.id, EventKind::Title, &row.title, &title, at.now)?;
                row.title = title;
            }
        }
        Change::Description(text) => row.description = clean_description(text)?,
        Change::Status(status) => set_status(tx, row, *status, at)?,
        Change::Priority(priority) => {
            let old = Priority::of_level(row.priority);
            if old != *priority {
                event(
                    tx,
                    &row.id,
                    EventKind::Priority,
                    old.as_str(),
                    priority.as_str(),
                    at.now,
                )?;
                row.priority = priority.level();
            }
        }
        Change::Start(start) => {
            row.start_day = start.map(|d| d.0);
            if let (Some(start), Some(due)) = (*start, row.due_day)
                && start.0 > due
            {
                set_due(tx, row, Some(start), at.now)?;
            }
        }
        Change::Due(due) => set_due(tx, row, *due, at.now)?,
        Change::Project(project) => set_project(tx, row, project.as_ref(), at.now)?,
        Change::Recurrence(rule) => match rule {
            Some(rule) => {
                if row.parent_id.is_some() || !rule.is_valid() {
                    return Err(invalid("recurrence"));
                }
                if row.due_day.is_none() {
                    set_due(tx, row, Some(at.today), at.now)?;
                }
                row.recurrence = rule.anchored(row.due_day.map_or(at.today, Day)).to_string();
            }
            None => row.recurrence.clear(),
        },
        Change::Tags(tags) => set_tags(tx, &row.id, tags)?,
    }
    Ok(())
}

impl Repository {
    /// The tasks of `db`.
    #[must_use]
    pub fn new(db: Arc<Db>, clock: Arc<dyn Clock>) -> Self {
        Self { db, clock }
    }

    pub(crate) fn now(&self) -> i64 {
        unix_millis(self.clock.now())
    }

    /// Every task (subtasks included), in the manual order.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn list(&self) -> Result<Vec<Task>, AppError> {
        self.read_all(false)
    }

    /// The tasks of the trash; the subtasks deleted with their task come
    /// with it.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn trash(&self) -> Result<Vec<Task>, AppError> {
        let all = self.read_all(true)?;
        let deleted: HashMap<String, Option<i64>> =
            all.iter().map(|t| (t.id.clone(), t.deleted_at)).collect();
        let mut tasks: Vec<Task> = all
            .into_iter()
            .filter(|t| {
                t.parent_id
                    .as_ref()
                    .and_then(|p| deleted.get(p))
                    .is_none_or(|at| *at != t.deleted_at)
            })
            .collect();
        tasks.sort_by_key(|t| std::cmp::Reverse(t.deleted_at));
        Ok(tasks)
    }

    fn read_all(&self, deleted: bool) -> Result<Vec<Task>, AppError> {
        let (rows, tags) = self
            .db
            .read(|c| Ok((q::list_tasks(c, deleted).db()?, q::list_task_tags(c).db()?)))?;
        let mut by_task: HashMap<String, Vec<Tag>> = HashMap::new();
        for t in tags {
            by_task.entry(t.task_id).or_default().push(Tag {
                id: t.tag_id,
                name: t.name,
                color: t.color,
            });
        }
        let mut progress: HashMap<String, (usize, usize)> = HashMap::new();
        for row in &rows {
            if let Some(parent) = &row.parent_id {
                let p = progress.entry(parent.clone()).or_default();
                p.0 += usize::from(row.status == Status::Done.as_str());
                p.1 += 1;
            }
        }
        Ok(rows
            .into_iter()
            .map(|row| {
                let mut task = task_of(row);
                task.tags = by_task.remove(&task.id).unwrap_or_default();
                task.subtasks = progress.get(&task.id).copied().unwrap_or_default();
                task
            })
            .collect())
    }

    /// The history of a task, most recent first.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn events(&self, id: &str) -> Result<Vec<Event>, AppError> {
        Ok(self
            .db
            .read(|c| q::list_task_events(c, id).db())?
            .into_iter()
            .filter_map(|e| {
                Some(Event {
                    kind: EventKind::parse(&e.kind)?,
                    old: e.old_value,
                    new: e.new_value,
                    at: e.created_at,
                })
            })
            .collect())
    }

    /// Creates a task at the end of the manual order and returns its
    /// identifier.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (field), `NOT_FOUND` (parent), database errors.
    pub fn create(&self, new: &NewTask) -> Result<String, AppError> {
        let now = self.now();
        let title = clean_title(&new.title)?;
        let description = clean_description(&new.description)?;
        self.db.write(|tx| {
            let project_id = match &new.parent_id {
                Some(parent) => {
                    let parent = read(tx, parent)?;
                    // One level only.
                    if parent.parent_id.is_some() || parent.deleted_at.is_some() {
                        return Err(invalid("parent"));
                    }
                    parent.project_id
                }
                None => new
                    .project_id
                    .as_ref()
                    .map(|p| Id::parse(p))
                    .transpose()?
                    .map(|p| p.to_string()),
            };
            let start = match (new.start, new.due) {
                (Some(start), Some(due)) => Some(start.min(due)),
                (start, _) => start,
            };
            let row = TaskRow {
                id: Id::new().to_string(),
                project_id,
                parent_id: new.parent_id.clone(),
                title: title.clone(),
                description: description.clone(),
                status: new.status.as_str().to_string(),
                priority: new.priority.level(),
                sort_key: order::between(&q::last_task_key(tx).db()?, ""),
                start_day: start.map(|d| d.0),
                due_day: new.due.map(|d| d.0),
                completed_at: (new.status == Status::Done).then_some(now),
                created_at: now,
                updated_at: now,
                ..TaskRow::default()
            };
            q::put_task(tx, &row).db()?;
            set_tags(tx, &row.id, &new.tags)?;
            event(tx, &row.id, EventKind::Created, "", "", now)?;
            Ok(row.id)
        })
    }

    /// Changes tasks, all or none. `today` is the day of the user: what a
    /// finished recurrent task comes back after.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (field), `NOT_FOUND`, database errors.
    pub fn update(&self, ids: &[String], changes: &[Change], today: Day) -> Result<(), AppError> {
        if ids.len() > MAX_BATCH {
            return Err(invalid("ids"));
        }
        let at = Moment {
            now: self.now(),
            today,
        };
        self.db.write(|tx| {
            for id in ids {
                let mut row = read(tx, id)?;
                for change in changes {
                    apply(tx, &mut row, change, at)?;
                }
                row.updated_at = at.now;
                q::put_task(tx, &row).db()?;
            }
            Ok(())
        })
    }

    /// Puts a task in a status between two others (`None`: at the start or
    /// at the end).
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn place(
        &self,
        id: &str,
        status: Status,
        after: Option<&str>,
        before: Option<&str>,
        today: Day,
    ) -> Result<(), AppError> {
        let at = Moment {
            now: self.now(),
            today,
        };
        self.db.write(|tx| {
            let key = |id: Option<&str>| -> Result<String, AppError> {
                id.map_or(Ok(String::new()), |id| read(tx, id).map(|r| r.sort_key))
            };
            let (after, before) = (key(after)?, key(before)?);
            let mut row = read(tx, id)?;
            // Alone in its column: any key will do, the current one too.
            if !after.is_empty() || !before.is_empty() {
                row.sort_key = order::between(&after, &before);
            }
            set_status(tx, &mut row, status, at)?;
            row.updated_at = at.now;
            q::put_task(tx, &row).db()
        })
    }

    /// Puts tasks in the trash, with their subtasks.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn delete(&self, ids: &[String]) -> Result<(), AppError> {
        let now = self.now();
        self.db.write(|tx| {
            for id in ids {
                let mut row = read(tx, id)?;
                if row.deleted_at.is_some() {
                    continue;
                }
                for mut sub in q::list_subtasks(tx, id).db()? {
                    sub.deleted_at = Some(now);
                    q::put_task(tx, &sub).db()?;
                }
                row.deleted_at = Some(now);
                q::put_task(tx, &row).db()?;
            }
            Ok(())
        })
    }

    /// Takes tasks out of the trash, with the subtasks deleted with them
    /// (and the task of a subtask).
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn restore(&self, ids: &[String]) -> Result<(), AppError> {
        self.db.write(|tx| {
            for id in ids {
                let mut row = read(tx, id)?;
                let Some(at) = row.deleted_at.take() else { continue };
                if let Some(parent) = &row.parent_id {
                    let mut parent = read(tx, parent)?;
                    parent.deleted_at = None;
                    q::put_task(tx, &parent).db()?;
                }
                q::put_task(tx, &row).db()?;
                q::restore_subtasks(tx, id, at).db()?;
            }
            Ok(())
        })
    }

    /// Empties the trash.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn empty_trash(&self) -> Result<usize, AppError> {
        self.db.write(|tx| q::purge_tasks(tx, i64::MAX).db())
    }

    /// Deletes for good what has been in the trash for [`TRASH_DAYS`].
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn purge(&self) -> Result<usize, AppError> {
        let before = self.now() - TRASH_DAYS * 86_400_000;
        self.db.write(|tx| q::purge_tasks(tx, before).db())
    }

    /// The tasks not finished due by tomorrow, or late: each once. One
    /// changed after `quiet` (Unix milliseconds) is known to the user: its
    /// day to come is left for later.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn reminders(&self, today: Day, quiet: i64) -> Result<Vec<Reminder>, AppError> {
        self.db.write(|tx| {
            let mut out = Vec::new();
            for mut row in q::list_tasks_due(tx, today.plus(1).0).db()? {
                let Some(due) = row.due_day.map(Day) else { continue };
                let late = due < today;
                let mark = format!("{}:{}", if late { "late" } else { "soon" }, due.0);
                if row.notified == mark || (!late && row.updated_at > quiet) {
                    continue;
                }
                row.notified = mark;
                q::put_task(tx, &row).db()?;
                out.push(Reminder {
                    id: row.id,
                    title: row.title,
                    due,
                    late,
                });
            }
            Ok(out)
        })
    }
}
