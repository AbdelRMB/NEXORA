//! The tasks for the views: every change goes through here, so that the
//! views shown are told ([`TASKS_CHANGED`]).

use std::sync::Arc;

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Bus, Clock, EventName, SystemClock};
use nexora_db::Db;
use nexora_projects::TagInfo;
use nexora_tasks::quick::{self, Quick};
use nexora_tasks::{Change, Day, Event, Link, LinkKind, NewTask, Repository, Status, Task};

use crate::projects::Projects;

/// The tasks changed.
pub const TASKS_CHANGED: EventName = EventName::new("tasks.changed");

/// Tasks are due, or late. Payload: [`TasksDue`].
pub const TASKS_DUE: EventName = EventName::new("tasks.due");
/// A task changed this recently is not announced: the user has just seen it.
const JUST_SEEN: i64 = 8 * 60 * 60 * 1000;

/// When tasks are due.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Before today.
    Late,
    /// Today.
    Today,
    /// Tomorrow.
    Tomorrow,
}

/// Payload of [`TASKS_DUE`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TasksDue {
    /// When.
    pub when: When,
    /// Identifier and title of the tasks, at least one.
    pub tasks: Vec<(String, String)>,
}

/// What the views show.
#[derive(Clone, Debug, Default)]
pub struct Catalogue {
    /// Every task, in the manual order.
    pub tasks: Vec<Task>,
    /// Identifier and title of the projects.
    pub projects: Vec<(String, String)>,
    /// The tags.
    pub tags: Vec<TagInfo>,
}

/// The tasks.
#[derive(Clone, Debug)]
pub struct Tasks {
    repo: Repository,
    projects: Projects,
    bus: Bus,
}

/// The day of the user.
#[must_use]
pub fn today() -> Day {
    Day::from_millis(
        unix_millis(SystemClock.now()),
        nexora_platform::locale::utc_offset_minutes(),
    )
}

impl Tasks {
    /// The tasks of `db`.
    #[must_use]
    pub fn new(db: Arc<Db>, projects: Projects, bus: Bus) -> Self {
        Self {
            repo: Repository::new(db, Arc::new(SystemClock)),
            projects,
            bus,
        }
    }

    fn changed<T>(&self, result: Result<T, AppError>) -> Result<T, AppError> {
        if result.is_ok() {
            self.bus.publish(TASKS_CHANGED, ());
        }
        result
    }

    /// The tasks, the projects and the tags.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn catalogue(&self) -> Result<Catalogue, AppError> {
        Ok(Catalogue {
            tasks: self.repo.list()?,
            projects: self.projects.names()?,
            tags: self.projects.tags()?,
        })
    }

    /// Identifier and title of every project, by title.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn project_names(&self) -> Result<Vec<(String, String)>, AppError> {
        self.projects.names()
    }

    /// The tasks of the trash.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn trash(&self) -> Result<Vec<Task>, AppError> {
        self.repo.trash()
    }

    /// The history of a task.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn events(&self, id: &str) -> Result<Vec<Event>, AppError> {
        self.repo.events(id)
    }

    /// What a task is linked to.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn links(&self, id: &str) -> Result<Vec<Link>, AppError> {
        self.repo.links(id)
    }

    /// Links a task.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, database errors.
    pub fn link(&self, id: &str, link: &Link) -> Result<(), AppError> {
        self.changed(self.repo.link(id, link))
    }

    /// Removes a link of a task.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn unlink(&self, id: &str, kind: LinkKind, reference: &str) -> Result<(), AppError> {
        self.changed(self.repo.unlink(id, kind, reference))
    }

    /// The task about something: the one already linked to it, or a new one
    /// (`true`), with its title and its project.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn about(&self, link: &Link) -> Result<(String, bool), AppError> {
        if let Some((id, _)) = self
            .repo
            .linked_to(link.kind, &link.reference)?
            .into_iter()
            .next()
        {
            return Ok((id, false));
        }
        let new = NewTask {
            title: link
                .title
                .chars()
                .take(nexora_tasks::repository::MAX_TITLE)
                .collect(),
            project_id: link.project_id.clone(),
            ..NewTask::default()
        };
        let id = self.repo.create(&new)?;
        self.link(&id, link)?;
        Ok((id, true))
    }

    /// Creates a task and returns its identifier.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn create(&self, new: &NewTask) -> Result<String, AppError> {
        self.changed(self.repo.create(new))
    }

    /// Creates the task of a quick entry; what it does not say is taken
    /// from `base`. A tag that does not exist is created; a project that is
    /// not found stays in the title.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (no title), database errors.
    pub fn create_quick(&self, entry: Quick, base: NewTask) -> Result<String, AppError> {
        let mut new = NewTask {
            title: entry.title,
            priority: entry.priority.unwrap_or(base.priority),
            due: entry.due.or(base.due),
            ..base
        };
        if let Some(name) = entry.project {
            match quick::project(&name, &self.projects.names()?) {
                Some(id) => new.project_id = Some(id.to_string()),
                None => new.title = format!("{} @{name}", new.title),
            }
        }
        if new.title.trim().is_empty() {
            return Err(AppError::new(nexora_core::ErrorCode::InvalidArgument).param("field", "title"));
        }
        for tag in entry.tags {
            let id = self.projects.repository().create_tag(&tag, "")?.id;
            if !new.tags.contains(&id) {
                new.tags.push(id);
            }
        }
        self.create(&new)
    }

    /// Creates a tag, or takes the one with this name; returns its
    /// identifier.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn create_tag(&self, name: &str) -> Result<String, AppError> {
        Ok(self.projects.create_tag(name, &[])?.id)
    }

    /// Changes tasks, all or none.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, database errors.
    pub fn update(&self, ids: &[String], changes: &[Change]) -> Result<(), AppError> {
        self.changed(self.repo.update(ids, changes, today()))
    }

    /// Puts a task in a status between two others.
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
    ) -> Result<(), AppError> {
        self.changed(self.repo.place(id, status, after, before, today()))
    }

    /// Puts tasks in the trash, with their subtasks.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn delete(&self, ids: &[String]) -> Result<(), AppError> {
        self.changed(self.repo.delete(ids))
    }

    /// Takes tasks out of the trash.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn restore(&self, ids: &[String]) -> Result<(), AppError> {
        self.changed(self.repo.restore(ids))
    }

    /// Empties the trash.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn empty_trash(&self) -> Result<usize, AppError> {
        self.changed(self.repo.empty_trash())
    }

    /// Announces the tasks that are due or late, each once: one event for
    /// today, one for tomorrow, one for the late ones.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn remind(&self) -> Result<(), AppError> {
        let today = today();
        let quiet = unix_millis(SystemClock.now()) - JUST_SEEN;
        let found = self.repo.reminders(today, quiet)?;
        for when in [When::Late, When::Today, When::Tomorrow] {
            let tasks: Vec<(String, String)> = found
                .iter()
                .filter(|r| {
                    when == match r.due.cmp(&today) {
                        std::cmp::Ordering::Less => When::Late,
                        std::cmp::Ordering::Equal => When::Today,
                        std::cmp::Ordering::Greater => When::Tomorrow,
                    }
                })
                .map(|r| (r.id.clone(), r.title.clone()))
                .collect();
            if !tasks.is_empty() {
                self.bus.publish(TASKS_DUE, TasksDue { when, tasks });
            }
        }
        Ok(())
    }

    /// Deletes for good what stayed long enough in the trash.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn purge(&self) -> Result<usize, AppError> {
        self.repo.purge()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quick_entry_creates_its_tags_and_tells_the_views() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().display().to_string();
        let paths =
            nexora_platform::paths::AppPaths::resolve(|key| (key == "NEXORA_DATA_DIR").then(|| root.clone()));
        let services = crate::startup::start(paths.unwrap()).unwrap();
        let told = services
            .bus
            .subscribe(nexora_core::events::names(&[TASKS_CHANGED]), 16);
        let tasks = &services.tasks;
        let entry = quick::parse("Relire !urgente #Docs @nowhere demain", today());
        tasks.create_quick(entry, NewTask::default()).unwrap();
        let all = tasks.catalogue().unwrap();
        assert_eq!(all.tasks[0].title, "Relire @nowhere", "no such project");
        assert_eq!(all.tasks[0].priority, nexora_tasks::Priority::Urgent);
        assert_eq!(all.tasks[0].tags[0].name, "Docs");
        assert_eq!(all.tags.len(), 1);
        let empty = quick::parse("#Docs", today());
        assert!(tasks.create_quick(empty, NewTask::default()).is_err());
        tasks.delete(&[all.tasks[0].id.clone()]).unwrap();
        assert_eq!(tasks.trash().unwrap().len(), 1);
        assert_eq!(tasks.empty_trash().unwrap(), 1);
        assert_eq!(told.len(), 3);
    }
}
