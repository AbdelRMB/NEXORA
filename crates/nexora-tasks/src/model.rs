//! What a task is.

use crate::day::Day;
use crate::recurrence::Rule;

/// Where a task stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Status {
    /// Not planned yet.
    Backlog,
    /// To do.
    #[default]
    Todo,
    /// Being done.
    InProgress,
    /// To check.
    Review,
    /// Finished.
    Done,
}

impl Status {
    /// Every status, in the order of the columns.
    pub const ALL: [Self; 5] = [
        Self::Backlog,
        Self::Todo,
        Self::InProgress,
        Self::Review,
        Self::Done,
    ];

    /// The code kept in the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Backlog => "backlog",
            Self::Todo => "todo",
            Self::InProgress => "in_progress",
            Self::Review => "review",
            Self::Done => "done",
        }
    }

    /// The status of a code.
    #[must_use]
    pub fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == code)
    }
}

/// How much a task matters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Priority {
    /// Not set.
    #[default]
    None,
    /// Low.
    Low,
    /// Medium.
    Medium,
    /// High.
    High,
    /// Urgent.
    Urgent,
}

impl Priority {
    /// Every priority, from the lowest.
    pub const ALL: [Self; 5] = [Self::None, Self::Low, Self::Medium, Self::High, Self::Urgent];

    /// Its code (menus, history, quick entry).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Urgent => "urgent",
        }
    }

    /// The priority of a code.
    #[must_use]
    pub fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == code)
    }

    /// The number kept in the database, 0 to 4.
    #[must_use]
    pub const fn level(self) -> i64 {
        self as i64
    }

    /// The priority of a number (none if unknown).
    #[must_use]
    pub fn of_level(level: i64) -> Self {
        Self::ALL
            .into_iter()
            .find(|p| p.level() == level)
            .unwrap_or_default()
    }
}

/// A tag, shared with the projects.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tag {
    /// Identifier.
    pub id: String,
    /// Name.
    pub name: String,
    /// `#rrggbb`, or empty.
    pub color: String,
}

/// A task.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Task {
    /// Identifier.
    pub id: String,
    /// Its project (`None`: global).
    pub project_id: Option<String>,
    /// The task it is a subtask of.
    pub parent_id: Option<String>,
    /// Title, on one line.
    pub title: String,
    /// Description, in Markdown.
    pub description: String,
    /// Status.
    pub status: Status,
    /// Priority.
    pub priority: Priority,
    /// Its place in the manual order.
    pub sort_key: String,
    /// First day.
    pub start: Option<Day>,
    /// Last day.
    pub due: Option<Day>,
    /// How it comes back.
    pub recurrence: Option<Rule>,
    /// Its tags, by name.
    pub tags: Vec<Tag>,
    /// Subtasks finished, and in all.
    pub subtasks: (usize, usize),
    /// End, Unix milliseconds.
    pub completed_at: Option<i64>,
    /// When it was put in the trash, Unix milliseconds.
    pub deleted_at: Option<i64>,
    /// Creation, Unix milliseconds.
    pub created_at: i64,
    /// Last change, Unix milliseconds.
    pub updated_at: i64,
}

impl Task {
    /// Finished.
    #[must_use]
    pub fn is_done(&self) -> bool {
        self.status == Status::Done
    }

    /// Late on `today`.
    #[must_use]
    pub fn is_late(&self, today: Day) -> bool {
        !self.is_done() && self.due.is_some_and(|d| d < today)
    }
}

/// A task to create.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewTask {
    /// Title.
    pub title: String,
    /// Description.
    pub description: String,
    /// Project.
    pub project_id: Option<String>,
    /// The task it is a subtask of: it takes its project.
    pub parent_id: Option<String>,
    /// Status.
    pub status: Status,
    /// Priority.
    pub priority: Priority,
    /// First day.
    pub start: Option<Day>,
    /// Last day.
    pub due: Option<Day>,
    /// Identifiers of its tags.
    pub tags: Vec<String>,
}

/// A change of a task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// The title.
    Title(String),
    /// The description.
    Description(String),
    /// The status.
    Status(Status),
    /// The priority.
    Priority(Priority),
    /// The first day.
    Start(Option<Day>),
    /// The last day.
    Due(Option<Day>),
    /// The project, with its subtasks.
    Project(Option<String>),
    /// The recurrence.
    Recurrence(Option<Rule>),
    /// The tags, by identifier: these ones only.
    Tags(Vec<String>),
}

/// What an event of the history says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EventKind {
    /// Created.
    Created,
    /// Status: codes.
    Status,
    /// Priority: codes.
    Priority,
    /// Last day: `YYYY-MM-DD`, or empty.
    Due,
    /// Title.
    Title,
    /// Project: identifiers, or empty.
    Project,
}

impl EventKind {
    const ALL: [Self; 6] = [
        Self::Created,
        Self::Status,
        Self::Priority,
        Self::Due,
        Self::Title,
        Self::Project,
    ];

    /// The code kept in the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Status => "status",
            Self::Priority => "priority",
            Self::Due => "due",
            Self::Title => "title",
            Self::Project => "project",
        }
    }

    /// The kind of a code.
    #[must_use]
    pub fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == code)
    }
}

/// An event of the history of a task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    /// What changed.
    pub kind: EventKind,
    /// Before.
    pub old: String,
    /// After.
    pub new: String,
    /// When, Unix milliseconds.
    pub at: i64,
}
