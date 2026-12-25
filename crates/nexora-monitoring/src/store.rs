//! What is kept in the database: commits by day, terminals opened by day,
//! time spent.

use std::collections::BTreeMap;
use std::sync::Arc;

use nexora_core::{AppError, Id};
use nexora_db::queries::stats as q;
use nexora_db::{Db, DbResultExt};

use crate::usage::Session;

/// The counter of the terminals opened.
const TERMINALS: &str = "terminals";

/// The statistics kept in a database.
#[derive(Clone, Debug)]
pub struct Store {
    db: Arc<Db>,
}

fn unsigned(n: i64) -> u64 {
    u64::try_from(n).unwrap_or(0)
}

fn days(rows: Vec<(i64, i64)>) -> BTreeMap<i64, u64> {
    rows.into_iter().map(|(day, n)| (day, unsigned(n))).collect()
}

fn named(rows: Vec<(String, i64)>) -> Vec<(String, u64)> {
    rows.into_iter().map(|(name, n)| (name, unsigned(n))).collect()
}

/// A short name for what the commits of a repository were counted from:
/// the addresses themselves are not kept.
#[must_use]
pub fn state_of(parts: &[&str]) -> String {
    use std::fmt::Write as _;

    use sha2::{Digest, Sha256};
    let mut out = String::new();
    for byte in Sha256::digest(parts.join("\n").as_bytes()) {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

impl Store {
    /// The statistics of `db`.
    #[must_use]
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }

    /// The state in which the commits of a project were counted; `None`:
    /// never.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn counted_state(&self, project: &str) -> Result<Option<String>, AppError> {
        self.db.read(|c| q::get_commit_state(c, project).db())
    }

    /// Replaces the commits by day of a project, counted in `state`.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn keep_commits(
        &self,
        project: &str,
        state: &str,
        days: &BTreeMap<i64, u64>,
    ) -> Result<(), AppError> {
        self.db.write(|tx| {
            q::delete_commit_days(tx, project).db()?;
            for (day, n) in days {
                q::insert_commit_day(tx, project, *day, i64::try_from(*n).unwrap_or(i64::MAX)).db()?;
            }
            q::set_commit_state(tx, project, state).db()
        })
    }

    /// The commits by day and by project from `first` on. Copies of the
    /// same repository are told apart by nobody: the caller keeps one.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn commits(&self, first: i64) -> Result<Vec<CommitDay>, AppError> {
        let rows = self.db.read(|c| q::list_commit_days(c, first).db())?;
        Ok(rows
            .into_iter()
            .map(|r| CommitDay {
                project: r.project_id,
                repository: r.repository,
                day: r.day,
                commits: unsigned(r.commits),
            })
            .collect())
    }

    /// Forgets the commits counted.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn clear_commits(&self) -> Result<(), AppError> {
        self.db.write(|tx| {
            q::clear_commit_days(tx).db()?;
            q::clear_commit_states(tx).db()
        })
    }

    /// A terminal was opened on `day`.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn terminal_opened(&self, day: i64) -> Result<(), AppError> {
        self.db.write(|tx| q::count_day(tx, TERMINALS, day).db())
    }

    /// The terminals opened by day from `first` on.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn terminals(&self, first: i64) -> Result<BTreeMap<i64, u64>, AppError> {
        self.db
            .read(|c| q::list_day_counts(c, TERMINALS, first).db())
            .map(days)
    }

    /// The saved commands run the most since `since` (Unix milliseconds).
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn commands(&self, since: i64, max: i64) -> Result<Vec<(String, u64)>, AppError> {
        self.db
            .read(|c| q::list_top_commands(c, since, max).db())
            .map(named)
    }

    /// Forgets the terminals counted.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn clear_terminals(&self) -> Result<(), AppError> {
        self.db.write(|tx| q::clear_day_counts(tx, TERMINALS).db())
    }

    /// Writes a session of time, new or longer.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn keep_usage(&self, session: &Session) -> Result<(), AppError> {
        self.db.write(|tx| {
            let longer = q::extend_usage(tx, &session.project, session.start, session.end).db()?;
            if longer == 0 {
                let id = Id::new();
                q::insert_usage(tx, id.as_str(), &session.project, session.start, session.end).db()?;
            }
            Ok(())
        })
    }

    /// The milliseconds spent on each project since `since` (Unix
    /// milliseconds), the most first.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn time(&self, since: i64) -> Result<Vec<(String, u64)>, AppError> {
        self.db.read(|c| q::list_usage(c, since).db()).map(named)
    }

    /// Forgets the time spent.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn clear_time(&self) -> Result<(), AppError> {
        self.db.write(|tx| q::clear_usage(tx).db())
    }

    /// Forgets what is older than `day`.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn purge(&self, day: i64) -> Result<(), AppError> {
        self.db.write(|tx| {
            q::purge_day_counts(tx, day).db()?;
            q::purge_usage(tx, day.saturating_mul(86_400_000)).db()
        })
    }
}

/// The commits of a project on a day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitDay {
    /// The project.
    pub project: String,
    /// What two copies of the same repository share.
    pub repository: String,
    /// Days since 1970.
    pub day: i64,
    /// Commits of the user.
    pub commits: u64,
}

/// The commits by day, a repository copied several times counted once a
/// day (the copy with the most).
#[must_use]
pub fn by_day(rows: &[CommitDay]) -> BTreeMap<i64, u64> {
    let mut most: BTreeMap<(i64, &str), u64> = BTreeMap::new();
    for r in rows {
        let n = most.entry((r.day, &r.repository)).or_default();
        *n = (*n).max(r.commits);
    }
    let mut out = BTreeMap::new();
    for ((day, _), n) in most {
        *out.entry(day).or_default() += n;
    }
    out
}

/// The commits by project, the most first.
#[must_use]
pub fn by_project(rows: &[CommitDay]) -> Vec<(String, u64)> {
    let mut sums: BTreeMap<&str, u64> = BTreeMap::new();
    for r in rows {
        *sums.entry(&r.project).or_default() += r.commits;
    }
    let mut out: Vec<(String, u64)> = sums.into_iter().map(|(p, n)| (p.to_string(), n)).collect();
    out.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(project: &str, repository: &str, day: i64, commits: u64) -> CommitDay {
        CommitDay {
            project: project.into(),
            repository: repository.into(),
            day,
            commits,
        }
    }

    #[test]
    fn copies_of_a_repository_count_once() {
        let rows = [
            row("a", "r", 1, 3),
            row("b", "r", 1, 2),
            row("c", "s", 1, 1),
            row("a", "r", 2, 4),
        ];
        assert_eq!(by_day(&rows), BTreeMap::from([(1, 4), (2, 4)]));
        assert_eq!(
            by_project(&rows),
            [("a".into(), 7), ("b".into(), 2), ("c".into(), 1)]
        );
    }
}
