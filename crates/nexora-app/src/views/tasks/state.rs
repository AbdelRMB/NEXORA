//! What the tasks keep between sessions, in `tasks-view.json`: filters (not
//! the text), order, grouping and saved views. A missing or damaged file
//! gives the defaults; an unknown code is ignored.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use nexora_tasks::{Day, Due, Filter, Priority, Sort, Status, Task};

/// Longest name of a saved view, in characters.
pub(crate) const MAX_VIEW_NAME: usize = 60;

/// How the tasks are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    List,
    Board,
    Calendar,
}

impl Mode {
    pub(crate) const ALL: [Self; 3] = [Self::List, Self::Board, Self::Calendar];

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Board => "board",
            Self::Calendar => "calendar",
        }
    }

    pub(crate) fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.as_str() == code)
    }
}

/// How the list is grouped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Group {
    None,
    #[default]
    Status,
    Project,
    Priority,
    Due,
}

impl Group {
    pub(crate) const ALL: [Self; 5] = [Self::None, Self::Status, Self::Project, Self::Priority, Self::Due];

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Status => "status",
            Self::Project => "project",
            Self::Priority => "priority",
            Self::Due => "due",
        }
    }

    pub(crate) fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|g| g.as_str() == code)
    }
}

/// When a task is due, for the groups: a rank and a code.
pub(crate) fn due_bucket(task: &Task, today: Day) -> (usize, &'static str) {
    match task.due {
        None => (4, "never"),
        Some(d) if d < today => (0, "late"),
        Some(d) if d == today => (1, "today"),
        Some(d) if d <= today.plus(7) => (2, "week"),
        Some(_) => (3, "later"),
    }
}

/// Filters, as codes.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct SavedFilter {
    projects: Vec<String>,
    statuses: Vec<String>,
    priorities: Vec<String>,
    tags: Vec<String>,
    due: String,
}

impl SavedFilter {
    fn of(filter: &Filter) -> Self {
        Self {
            projects: filter.projects.clone(),
            statuses: filter.statuses.iter().map(|s| s.as_str().into()).collect(),
            priorities: filter.priorities.iter().map(|p| p.as_str().into()).collect(),
            tags: filter.tags.clone(),
            due: filter.due.as_str().into(),
        }
    }

    fn filter(&self) -> Filter {
        Filter {
            projects: self.projects.clone(),
            statuses: self.statuses.iter().filter_map(|s| Status::parse(s)).collect(),
            priorities: self
                .priorities
                .iter()
                .filter_map(|p| Priority::parse(p))
                .collect(),
            tags: self.tags.clone(),
            due: Due::parse(&self.due).unwrap_or_default(),
            text: String::new(),
        }
    }
}

/// A named combination of filters, order and grouping.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct SavedView {
    pub(crate) id: String,
    pub(crate) name: String,
    filter: SavedFilter,
    sort: String,
    group: String,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Saved {
    mode: String,
    week: bool,
    limits: BTreeMap<String, usize>,
    filter: SavedFilter,
    sort: String,
    group: String,
    done: bool,
    views: Vec<SavedView>,
}

/// The state of the tasks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TasksState {
    pub(crate) mode: Mode,
    /// The calendar shows a week instead of a month.
    pub(crate) week: bool,
    /// Cards wanted at most in a column of the board, by status.
    limits: BTreeMap<String, usize>,
    pub(crate) filter: Filter,
    pub(crate) sort: Sort,
    pub(crate) group: Group,
    /// Finished tasks are listed too.
    pub(crate) done: bool,
    pub(crate) views: Vec<SavedView>,
}

impl TasksState {
    /// The file, in the data folder; the tab of the projects has its own.
    pub(crate) fn file(data: &Path, project: bool) -> PathBuf {
        data.join(if project {
            "tasks-project-view.json"
        } else {
            "tasks-view.json"
        })
    }

    /// The state saved in `path`, or the defaults.
    pub(crate) fn load(path: &Path) -> Self {
        let saved: Saved = std::fs::read(path)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        Self {
            mode: Mode::parse(&saved.mode).unwrap_or_default(),
            week: saved.week,
            limits: saved.limits,
            filter: saved.filter.filter(),
            sort: Sort::parse(&saved.sort).unwrap_or_default(),
            group: Group::parse(&saved.group).unwrap_or_default(),
            done: saved.done,
            views: saved.views,
        }
    }

    /// Writes the state atomically; the text searched is not kept.
    pub(crate) fn save(&self, path: &Path) -> std::io::Result<()> {
        let data = serde_json::to_vec_pretty(&Saved {
            mode: self.mode.as_str().into(),
            week: self.week,
            limits: self.limits.clone(),
            filter: SavedFilter::of(&self.filter),
            sort: self.sort.as_str().into(),
            group: self.group.as_str().into(),
            done: self.done,
            views: self.views.clone(),
        })?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, data)?;
        std::fs::rename(&tmp, path).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }

    /// The limit of a column of the board; 0: none.
    pub(crate) fn limit(&self, status: Status) -> usize {
        self.limits.get(status.as_str()).copied().unwrap_or_default()
    }

    /// Changes the limit of a column; 0 takes it away.
    pub(crate) fn set_limit(&mut self, status: Status, limit: usize) {
        if limit == 0 {
            self.limits.remove(status.as_str());
        } else {
            self.limits.insert(status.as_str().into(), limit);
        }
    }

    /// Replaces the filters, keeping the text.
    pub(crate) fn set_filter(&mut self, filter: Filter) {
        self.filter = Filter {
            text: std::mem::take(&mut self.filter.text),
            ..filter
        };
    }

    /// Saves the filters, the order and the grouping under `name`, in place
    /// of a view of the same name.
    pub(crate) fn save_view(&mut self, name: &str, id: String) {
        let name: String = name.trim().chars().take(MAX_VIEW_NAME).collect();
        if name.is_empty() {
            return;
        }
        self.views.retain(|v| v.name != name);
        self.views.push(SavedView {
            id,
            name,
            filter: SavedFilter::of(&self.filter),
            sort: self.sort.as_str().into(),
            group: self.group.as_str().into(),
        });
    }

    /// Applies a saved view.
    pub(crate) fn apply_view(&mut self, id: &str) {
        if let Some(view) = self.views.iter().find(|v| v.id == id).cloned() {
            self.set_filter(view.filter.filter());
            self.sort = Sort::parse(&view.sort).unwrap_or_default();
            self.group = Group::parse(&view.group).unwrap_or_default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_state_reads_back_without_the_text() {
        let dir = tempfile::tempdir().unwrap();
        let file = TasksState::file(dir.path(), false);
        assert_eq!(TasksState::load(&file), TasksState::default());
        let mut state = TasksState {
            filter: Filter {
                priorities: vec![Priority::High],
                due: Due::Week,
                text: "abc".into(),
                ..Filter::default()
            },
            sort: Sort::Due,
            group: Group::Project,
            mode: Mode::Board,
            ..TasksState::default()
        };
        state.set_limit(Status::InProgress, 3);
        state.set_limit(Status::Review, 2);
        state.set_limit(Status::Review, 0);
        state.save_view(" Semaine ", "v1".into());
        state.set_filter(Filter::default());
        assert_eq!(state.filter.text, "abc");
        state.save(&file).unwrap();
        let mut read = TasksState::load(&file);
        assert_eq!((read.sort, read.group), (Sort::Due, Group::Project));
        assert_eq!((read.mode, read.limit(Status::InProgress)), (Mode::Board, 3));
        assert_eq!(read.limit(Status::Review), 0);
        assert_eq!((read.filter.count(), read.filter.text.as_str()), (0, ""));
        read.apply_view("v1");
        assert_eq!(read.filter.due, Due::Week);
        assert_eq!(read.views[0].name, "Semaine");
        std::fs::write(&file, "{").unwrap();
        assert_eq!(TasksState::load(&file), TasksState::default());
    }
}
