//! A task as another computer reads it: its project aside, nothing in it is
//! an identifier of this one only.

use std::collections::HashMap;

use nexora_core::{AppError, ErrorCode, Id};
use nexora_db::queries::task_links as lq;
use nexora_db::queries::tasks::{self as q, TaskRow};
use nexora_db::{DbResultExt, Transaction, tags};
use serde::{Deserialize, Serialize};

use crate::links::{Link, LinkKind, row_of};
use crate::model::{EventKind, Priority, Status};
use crate::recurrence::Rule;
use crate::repository::{Repository, clean_description, clean_title, event, invalid};

/// Links of a task at most.
const MAX_LINKS: usize = 200;
/// Characters of a place in the manual order at most.
const MAX_KEY: usize = 200;
/// Days from 1970 at most: the year 9999.
const MAX_DAY: i64 = 2_932_896;

/// A link: its kind, what it leads to, its title.
pub type PortableLink = (String, String, String);

/// What a task says, and where it is filed.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub struct Portable {
    /// Title.
    pub title: String,
    /// Description, in Markdown.
    #[serde(default)]
    pub description: String,
    /// Status.
    pub status: String,
    /// Priority.
    #[serde(default)]
    pub priority: String,
    /// Its place in the manual order.
    pub place: String,
    /// The task it is a subtask of.
    #[serde(default)]
    pub parent: Option<String>,
    /// First day.
    #[serde(default)]
    pub start: Option<i64>,
    /// Last day.
    #[serde(default)]
    pub due: Option<i64>,
    /// How it comes back; empty: it does not.
    #[serde(default)]
    pub recurrence: String,
    /// Name and color of its tags, by name.
    #[serde(default)]
    pub tags: Vec<(String, String)>,
    /// What it is linked to.
    #[serde(default)]
    pub links: Vec<PortableLink>,
    /// End, Unix milliseconds.
    #[serde(default)]
    pub completed_at: Option<i64>,
    /// When it was put in the trash, Unix milliseconds.
    #[serde(default)]
    pub deleted_at: Option<i64>,
    /// Creation, Unix milliseconds.
    #[serde(default)]
    pub created_at: i64,
}

/// A task of this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outgoing {
    /// Identifier.
    pub id: String,
    /// Its project, on this computer.
    pub project_id: Option<String>,
    /// Last change, Unix milliseconds.
    pub updated_at: i64,
    /// What the others get.
    pub task: Portable,
}

fn check_days(task: &Portable) -> Result<(), AppError> {
    let wrong = |day: Option<i64>| day.is_some_and(|d| !(0..=MAX_DAY).contains(&d));
    if wrong(task.start) || wrong(task.due) {
        return Err(invalid("due"));
    }
    Ok(())
}

fn check_place(place: &str) -> Result<(), AppError> {
    let fits = !place.is_empty()
        && place.len() <= MAX_KEY
        && place.bytes().all(|b| b.is_ascii_alphanumeric())
        && !place.ends_with('0');
    if fits { Ok(()) } else { Err(invalid("place")) }
}

/// The task it goes under, checked: one level of subtasks.
fn parent(tx: &Transaction<'_>, id: &str, task: &Portable) -> Result<Option<TaskRow>, AppError> {
    let Some(parent) = &task.parent else {
        return Ok(None);
    };
    let parent = crate::repository::read(tx, Id::parse(parent)?.as_str())?;
    if parent.parent_id.is_some() || parent.id == id {
        return Err(invalid("parent"));
    }
    Ok(Some(parent))
}

fn write_links(tx: &Transaction<'_>, row: &TaskRow, links: &[PortableLink]) -> Result<(), AppError> {
    if links.len() > MAX_LINKS {
        return Err(invalid("links"));
    }
    let before = lq::list_task_links(tx, &row.id).db()?;
    let mut kept = Vec::new();
    for (kind, reference, title) in links {
        let kind = LinkKind::parse(kind).ok_or_else(|| invalid("links"))?;
        let mut link = row_of(&Link {
            kind,
            reference: reference.clone(),
            title: title.clone(),
            project_id: None,
        })?;
        // The project of a commit or of an issue is known here only.
        link.project_id = before
            .iter()
            .find(|b| b.kind == link.kind && b.reference == link.reference)
            .map_or_else(|| row.project_id.clone(), |b| b.project_id.clone());
        kept.push((link.kind.clone(), link.reference.clone()));
        match lq::put_task_link(tx, &row.id, &link, row.updated_at).db() {
            // The note is not here, or no longer.
            Err(e) if e.code() == ErrorCode::Conflict => {}
            other => other?,
        }
    }
    for gone in before
        .iter()
        .filter(|b| !kept.contains(&(b.kind.clone(), b.reference.clone())))
    {
        lq::delete_task_link(tx, &row.id, &gone.kind, &gone.reference).db()?;
    }
    Ok(())
}

impl Repository {
    /// Every task, those of the trash included, or the one asked.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn outgoing(&self, only: Option<&str>) -> Result<Vec<Outgoing>, AppError> {
        self.db.read(|c| {
            let mut tags: HashMap<String, Vec<(String, String)>> = HashMap::new();
            for t in q::list_task_tags(c).db()? {
                tags.entry(t.task_id).or_default().push((t.name, t.color));
            }
            let rows = match only.map(|id| q::get_task(c, id)) {
                Some(Err(rusqlite::Error::QueryReturnedNoRows)) => Vec::new(),
                Some(row) => vec![row.db()?],
                None => {
                    let mut rows = q::list_tasks(c, false).db()?;
                    rows.extend(q::list_tasks(c, true).db()?);
                    rows
                }
            };
            let mut found = Vec::new();
            for row in rows {
                let mut tags = tags.remove(&row.id).unwrap_or_default();
                tags.sort();
                let mut links: Vec<PortableLink> = lq::list_task_links(c, &row.id)
                    .db()?
                    .into_iter()
                    .map(|l| (l.kind, l.reference, l.title))
                    .collect();
                links.sort();
                found.push(Outgoing {
                    id: row.id,
                    project_id: row.project_id,
                    updated_at: row.updated_at,
                    task: Portable {
                        title: row.title,
                        description: row.description,
                        status: row.status,
                        priority: Priority::of_level(row.priority).as_str().to_string(),
                        place: row.sort_key,
                        parent: row.parent_id,
                        start: row.start_day,
                        due: row.due_day,
                        recurrence: row.recurrence,
                        tags,
                        links,
                        completed_at: row.completed_at,
                        deleted_at: row.deleted_at,
                        created_at: row.created_at,
                    },
                });
            }
            Ok(found)
        })
    }

    /// Writes a task that comes from another computer, changed there `at`.
    /// Finishing it there already made its next occurrence.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (field), `NOT_FOUND` when the task it is under is
    /// not here (yet), database errors.
    pub fn receive(&self, id: &str, project: Option<&str>, task: &Portable, at: i64) -> Result<(), AppError> {
        let id = Id::parse(id)?.to_string();
        let title = clean_title(&task.title)?;
        let description = clean_description(&task.description)?;
        let status = Status::parse(&task.status).ok_or_else(|| invalid("status"))?;
        let priority = Priority::parse(&task.priority).ok_or_else(|| invalid("priority"))?;
        check_days(task)?;
        check_place(&task.place)?;
        if !task.recurrence.is_empty() && Rule::parse(&task.recurrence).is_none_or(|r| !r.is_valid()) {
            return Err(invalid("recurrence"));
        }
        let now = self.now();
        self.db.write(|tx| {
            let before = match q::get_task(tx, &id) {
                Err(rusqlite::Error::QueryReturnedNoRows) => None,
                other => Some(other.db()?),
            };
            let parent = parent(tx, &id, task)?;
            if parent.is_some() && !q::list_subtasks(tx, &id).db()?.is_empty() {
                return Err(invalid("parent"));
            }
            let row = TaskRow {
                project_id: parent
                    .as_ref()
                    .map_or_else(|| project.map(ToString::to_string), |p| p.project_id.clone()),
                parent_id: parent.map(|p| p.id),
                title,
                description,
                status: status.as_str().to_string(),
                priority: priority.level(),
                sort_key: task.place.clone(),
                start_day: task.start,
                due_day: task.due,
                recurrence: task.recurrence.clone(),
                source_id: before.as_ref().and_then(|b| b.source_id.clone()),
                // A reminder already shown is not shown again.
                notified: before
                    .as_ref()
                    .filter(|b| b.due_day == task.due)
                    .map_or_default(|b| b.notified.clone()),
                completed_at: task.completed_at,
                deleted_at: task.deleted_at,
                created_at: task.created_at,
                updated_at: at,
                id: id.clone(),
            };
            q::put_task(tx, &row).db()?;
            match &before {
                None => event(tx, &row.id, EventKind::Created, "", "", now)?,
                Some(b) if b.status != row.status => {
                    event(tx, &row.id, EventKind::Status, &b.status, &row.status, now)?;
                }
                Some(_) => {}
            }
            q::clear_task_tags(tx, &row.id).db()?;
            for tag in tags::named(tx, &task.tags)? {
                q::add_task_tag(tx, &row.id, &tag).db()?;
            }
            q::set_subtasks_project(tx, &row.id, row.project_id.as_deref()).db()?;
            write_links(tx, &row, &task.links)
        })
    }

    /// Deletes for good a task another computer deleted for good, with its
    /// subtasks.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn forget(&self, id: &str) -> Result<(), AppError> {
        self.db.write(|tx| q::delete_task(tx, id).db().map(drop))
    }
}
