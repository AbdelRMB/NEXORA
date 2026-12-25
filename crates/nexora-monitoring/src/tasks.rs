//! What became of the tasks.

use std::collections::BTreeMap;

use nexora_tasks::{Day, Task};

/// The tasks, counted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskStats {
    /// Tasks finished by day.
    pub done: BTreeMap<i64, u64>,
    /// Milliseconds between the creation and the end of those finished
    /// since the first day, on average; `None` when none is.
    pub average: Option<i64>,
    /// Tasks not finished whose day is over.
    pub late: u64,
    /// Tasks not finished.
    pub open: u64,
}

/// Counts `tasks` from `first` on; `offset` is the one of the computer, in
/// minutes.
#[must_use]
pub fn count(tasks: &[Task], first: i64, today: Day, offset: i32) -> TaskStats {
    let mut out = TaskStats::default();
    let mut waits: Vec<i64> = Vec::new();
    for task in tasks {
        if !task.is_done() {
            out.open += 1;
            out.late += u64::from(task.is_late(today));
            continue;
        }
        let Some(end) = task.completed_at else { continue };
        let day = Day::from_millis(end, offset).0;
        if day >= first {
            *out.done.entry(day).or_default() += 1;
            waits.push((end - task.created_at).max(0));
        }
    }
    let count = i64::try_from(waits.len()).unwrap_or(i64::MAX);
    out.average = (count > 0).then(|| waits.iter().sum::<i64>() / count);
    out
}
