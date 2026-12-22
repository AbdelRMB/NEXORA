//! The filters and orders shared by every view of the tasks.

use std::cmp::Ordering;

use crate::day::Day;
use crate::model::{Priority, Status, Task};

/// Which last days are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Due {
    /// All.
    #[default]
    Any,
    /// Before today, not finished.
    Late,
    /// Today or before, not finished: the tasks of the day.
    Today,
    /// In the seven days to come or before, not finished.
    Week,
    /// Without any.
    Never,
}

impl Due {
    /// Every choice.
    pub const ALL: [Self; 5] = [Self::Any, Self::Late, Self::Today, Self::Week, Self::Never];

    /// Its code.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::Late => "late",
            Self::Today => "today",
            Self::Week => "week",
            Self::Never => "never",
        }
    }

    /// The choice of a code.
    #[must_use]
    pub fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|d| d.as_str() == code)
    }
}

/// Which tasks are shown. An empty list lets everything through.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    /// Projects; an empty identifier is "no project".
    pub projects: Vec<String>,
    /// Statuses.
    pub statuses: Vec<Status>,
    /// Priorities.
    pub priorities: Vec<Priority>,
    /// Tags, one of them being enough.
    pub tags: Vec<String>,
    /// Last day.
    pub due: Due,
    /// Words, all of them in the title, the description or the tags.
    pub text: String,
}

impl Filter {
    /// Whether `task` is shown on `today`.
    #[must_use]
    pub fn matches(&self, task: &Task, today: Day) -> bool {
        let project = task.project_id.as_deref().unwrap_or_default();
        let until = |last: Day| !task.is_done() && task.due.is_some_and(|d| d <= last);
        (self.projects.is_empty() || self.projects.iter().any(|p| p == project))
            && (self.statuses.is_empty() || self.statuses.contains(&task.status))
            && (self.priorities.is_empty() || self.priorities.contains(&task.priority))
            && (self.tags.is_empty() || task.tags.iter().any(|t| self.tags.contains(&t.id)))
            && match self.due {
                Due::Any => true,
                Due::Late => task.is_late(today),
                Due::Today => until(today),
                Due::Week => until(today.plus(7)),
                Due::Never => task.due.is_none(),
            }
            && self.has_words(task)
    }

    fn has_words(&self, task: &Task) -> bool {
        if self.text.trim().is_empty() {
            return true;
        }
        let mut text = format!("{}\n{}", task.title, task.description).to_lowercase();
        for tag in &task.tags {
            text.push('\n');
            text.push_str(&tag.name.to_lowercase());
        }
        self.text
            .to_lowercase()
            .split_whitespace()
            .all(|word| text.contains(word))
    }

    /// Choices made, besides the words.
    #[must_use]
    pub fn count(&self) -> usize {
        [
            !self.projects.is_empty(),
            !self.statuses.is_empty(),
            !self.priorities.is_empty(),
            !self.tags.is_empty(),
            self.due != Due::Any,
        ]
        .into_iter()
        .filter(|on| *on)
        .count()
    }
}

/// The order of a list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Sort {
    /// The order chosen by hand.
    #[default]
    Manual,
    /// Most urgent first.
    Priority,
    /// Closest last day first, those without any at the end.
    Due,
    /// By title.
    Title,
    /// Most recent first.
    Created,
}

impl Sort {
    /// Every order.
    pub const ALL: [Self; 5] = [
        Self::Manual,
        Self::Priority,
        Self::Due,
        Self::Title,
        Self::Created,
    ];

    /// Its code.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Priority => "priority",
            Self::Due => "due",
            Self::Title => "title",
            Self::Created => "created",
        }
    }

    /// The order of a code.
    #[must_use]
    pub fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == code)
    }

    /// Compares two tasks; the manual order decides between equals.
    #[must_use]
    pub fn compare(self, a: &Task, b: &Task) -> Ordering {
        let order = match self {
            Self::Manual => Ordering::Equal,
            Self::Priority => b.priority.cmp(&a.priority),
            Self::Due => (a.due.is_none(), a.due).cmp(&(b.due.is_none(), b.due)),
            Self::Title => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
            Self::Created => b.created_at.cmp(&a.created_at),
        };
        order
            .then_with(|| a.sort_key.cmp(&b.sort_key))
            .then_with(|| a.id.cmp(&b.id))
    }
}
