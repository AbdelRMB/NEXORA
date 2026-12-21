//! GitHub Actions: the runs of a repository, their jobs and steps, the log
//! of a job, and running again what failed.

use std::time::Duration;

use nexora_core::AppError;
use serde::Deserialize;

use crate::client::{Client, Priority, TTL_BRANCH};
use crate::pulls::{Actor, bad, time_millis, valid_branch};
use crate::repos::repo_path;
use crate::wire;

/// How long runs and jobs are trusted: they move while they are watched.
const TTL_RUNS: Duration = Duration::from_secs(30);
/// Bytes read at most of a log.
const MAX_LOG: u64 = 32 << 20;

/// Where a run, a job or a step stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RunState {
    /// Waiting for a machine, an approval or another run.
    #[default]
    Queued,
    /// Running.
    Running,
    /// Passed.
    Success,
    /// Failed, or stopped after its time limit.
    Failure,
    /// Cancelled.
    Cancelled,
    /// Not run, or without a result.
    Skipped,
    /// Waits for someone on GitHub.
    ActionRequired,
}

impl RunState {
    /// From the `status` and the `conclusion` GitHub gives.
    #[must_use]
    pub fn of(status: &str, conclusion: Option<&str>) -> Self {
        match (status, conclusion) {
            ("completed", Some("success")) => Self::Success,
            ("completed", Some("cancelled")) => Self::Cancelled,
            ("completed", Some("skipped" | "neutral" | "stale")) => Self::Skipped,
            ("completed", Some("action_required")) => Self::ActionRequired,
            ("completed", _) => Self::Failure,
            ("in_progress", _) => Self::Running,
            _ => Self::Queued,
        }
    }

    /// The code kept in the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Success => "success",
            Self::Failure => "failure",
            Self::Cancelled => "cancelled",
            Self::Skipped => "skipped",
            Self::ActionRequired => "action_required",
        }
    }

    /// The state of a code.
    #[must_use]
    pub fn parse(code: &str) -> Option<Self> {
        [
            Self::Queued,
            Self::Running,
            Self::Success,
            Self::Failure,
            Self::Cancelled,
            Self::Skipped,
            Self::ActionRequired,
        ]
        .into_iter()
        .find(|s| s.as_str() == code)
    }

    /// Whether it may still change by itself.
    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }
}

/// Milliseconds between two dates; up to `now` while there is no end.
/// `None` when it has not started.
fn elapsed(start: &str, end: Option<&str>, now: i64) -> Option<i64> {
    let start = Some(time_millis(start)).filter(|at| *at > 0)?;
    let end = match end {
        Some(end) => Some(time_millis(end)).filter(|at| *at > 0)?,
        None => now,
    };
    Some((end - start).max(0))
}

/// A run of a workflow.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Run {
    /// Identifier.
    pub id: u64,
    /// The workflow.
    #[serde(default)]
    pub name: Option<String>,
    /// What it runs for: the commit or the pull request.
    #[serde(default)]
    pub display_title: String,
    /// Number of the run in its workflow.
    #[serde(default)]
    pub run_number: u64,
    /// Attempt, from 1.
    #[serde(default)]
    pub run_attempt: u64,
    /// What started it (`push`, `pull_request`, `schedule`…).
    #[serde(default)]
    pub event: String,
    /// `queued`, `in_progress`, `completed`…
    #[serde(default)]
    pub status: Option<String>,
    /// Its result once completed.
    #[serde(default)]
    pub conclusion: Option<String>,
    /// Branch.
    #[serde(default)]
    pub head_branch: Option<String>,
    /// Commit.
    #[serde(default)]
    pub head_sha: String,
    /// Who started it.
    #[serde(default)]
    pub actor: Option<Actor>,
    /// Creation (RFC 3339).
    #[serde(default)]
    pub created_at: String,
    /// Start of the last attempt (RFC 3339).
    #[serde(default)]
    pub run_started_at: Option<String>,
    /// Last change (RFC 3339): its end, once completed.
    #[serde(default)]
    pub updated_at: String,
    /// Page on GitHub.
    #[serde(default)]
    pub html_url: String,
    /// The repository it runs in.
    #[serde(default)]
    pub repository: Option<RunRepository>,
    /// The repository its commit comes from (a fork, for a pull request).
    #[serde(default)]
    pub head_repository: Option<RunRepository>,
}

/// A repository named by a run.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct RunRepository {
    /// Identifier.
    #[serde(default)]
    pub id: u64,
}

impl Run {
    /// Whether its commit comes from a fork: its branch is not one of the
    /// repository.
    #[must_use]
    pub fn from_fork(&self) -> bool {
        matches!((&self.repository, &self.head_repository), (Some(a), Some(b)) if a.id != b.id)
    }

    /// Where it stands.
    #[must_use]
    pub fn state(&self) -> RunState {
        RunState::of(
            self.status.as_deref().unwrap_or_default(),
            self.conclusion.as_deref(),
        )
    }

    /// The name of its workflow.
    #[must_use]
    pub fn workflow(&self) -> &str {
        self.name.as_deref().unwrap_or_default()
    }

    /// Its branch (empty for a tag deleted since, for instance).
    #[must_use]
    pub fn branch(&self) -> &str {
        self.head_branch.as_deref().unwrap_or_default()
    }

    /// Creation, Unix milliseconds (0 if unknown).
    #[must_use]
    pub fn created_millis(&self) -> i64 {
        time_millis(&self.created_at)
    }

    /// How long the last attempt took, or has been running at `now`.
    #[must_use]
    pub fn duration(&self, now: i64) -> Option<i64> {
        let start = self.run_started_at.as_deref().unwrap_or(&self.created_at);
        match self.state() {
            RunState::Queued => None,
            RunState::Running => elapsed(start, None, now),
            _ => elapsed(start, Some(&self.updated_at), now),
        }
    }
}

/// A step of a job.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Step {
    /// Number, from 1.
    #[serde(default)]
    pub number: u64,
    /// Name.
    #[serde(default)]
    pub name: String,
    /// `queued`, `in_progress`, `completed`.
    #[serde(default)]
    pub status: String,
    /// Its result once completed.
    #[serde(default)]
    pub conclusion: Option<String>,
    /// Start (RFC 3339).
    #[serde(default)]
    pub started_at: Option<String>,
    /// End (RFC 3339).
    #[serde(default)]
    pub completed_at: Option<String>,
}

impl Step {
    /// Where it stands.
    #[must_use]
    pub fn state(&self) -> RunState {
        RunState::of(&self.status, self.conclusion.as_deref())
    }

    /// How long it took, or has been running at `now`.
    #[must_use]
    pub fn duration(&self, now: i64) -> Option<i64> {
        elapsed(self.started_at.as_deref()?, self.completed_at.as_deref(), now)
    }
}

/// A job of a run.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Job {
    /// Identifier.
    pub id: u64,
    /// Name.
    #[serde(default)]
    pub name: String,
    /// `queued`, `in_progress`, `completed`…
    #[serde(default)]
    pub status: String,
    /// Its result once completed.
    #[serde(default)]
    pub conclusion: Option<String>,
    /// Start (RFC 3339).
    #[serde(default)]
    pub started_at: Option<String>,
    /// End (RFC 3339).
    #[serde(default)]
    pub completed_at: Option<String>,
    /// Its steps.
    #[serde(default)]
    pub steps: Vec<Step>,
}

impl Job {
    /// Where it stands.
    #[must_use]
    pub fn state(&self) -> RunState {
        RunState::of(&self.status, self.conclusion.as_deref())
    }

    /// How long it took, or has been running at `now`.
    #[must_use]
    pub fn duration(&self, now: i64) -> Option<i64> {
        match self.state() {
            RunState::Queued | RunState::Skipped => None,
            _ => elapsed(self.started_at.as_deref()?, self.completed_at.as_deref(), now),
        }
    }
}

/// Filters applied to a list of runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunFilter {
    /// Only those of this workflow (empty: any).
    pub workflow: String,
    /// Only those of this branch (empty: any).
    pub branch: String,
    /// Only those that stand here.
    pub status: RunStatusFilter,
}

/// Where the last commit of `branch` with runs stands, all its workflows
/// together: a failure first, then what still runs. `runs` are the most
/// recent first; `None` without any.
#[must_use]
pub fn branch_state(runs: &[Run], branch: &str) -> Option<RunState> {
    let last = runs.iter().find(|r| r.branch() == branch && !r.from_fork())?;
    let states: Vec<RunState> = runs
        .iter()
        .filter(|r| r.branch() == branch && r.head_sha == last.head_sha && !r.from_fork())
        .map(Run::state)
        .collect();
    [
        RunState::Failure,
        RunState::ActionRequired,
        RunState::Running,
        RunState::Queued,
        RunState::Success,
        RunState::Cancelled,
    ]
    .into_iter()
    .find(|s| states.contains(s))
    .or(Some(RunState::Skipped))
}

/// Which runs are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RunStatusFilter {
    /// All of them.
    #[default]
    All,
    /// Queued or running.
    Active,
    /// Failed.
    Failed,
}

impl RunFilter {
    /// Whether `run` passes the filter.
    #[must_use]
    pub fn matches(&self, run: &Run) -> bool {
        (self.workflow.is_empty() || run.workflow() == self.workflow)
            && (self.branch.is_empty() || run.branch() == self.branch)
            && match self.status {
                RunStatusFilter::All => true,
                RunStatusFilter::Active => run.state().is_active(),
                RunStatusFilter::Failed => run.state() == RunState::Failure,
            }
    }
}

/// The log of a job.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobLog {
    /// Its text, as GitHub gives it.
    pub text: String,
    /// It was too long: the end is missing.
    pub truncated: bool,
}

#[derive(Deserialize)]
struct Runs {
    #[serde(default)]
    workflow_runs: Vec<Run>,
}

#[derive(Deserialize)]
struct Jobs {
    #[serde(default)]
    jobs: Vec<Job>,
}

fn run_path(owner: &str, name: &str, run: u64) -> Result<String, AppError> {
    if run == 0 {
        return Err(bad("run"));
    }
    Ok(format!("{}/actions/runs/{run}", repo_path(owner, name)?))
}

impl Client {
    /// The last 100 runs of a repository, most recent first.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn runs(&self, p: Priority, owner: &str, name: &str, force: bool) -> Result<Vec<Run>, AppError> {
        let path = format!("{}/actions/runs?per_page=100", repo_path(owner, name)?);
        let (runs, _): (Runs, _) = self.get(p, &path, TTL_RUNS, force)?;
        Ok(runs.workflow_runs)
    }

    /// The last runs of a branch (30 at most), most recent first.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn branch_runs(
        &self,
        p: Priority,
        owner: &str,
        name: &str,
        branch: &str,
        force: bool,
    ) -> Result<Vec<Run>, AppError> {
        if !valid_branch(branch) {
            return Err(bad("branch"));
        }
        let path = format!(
            "{}/actions/runs?per_page=30&branch={}",
            repo_path(owner, name)?,
            wire::form_value(branch)
        );
        let (runs, _): (Runs, _) = self.get(p, &path, TTL_BRANCH, force)?;
        Ok(runs.workflow_runs)
    }

    /// A run.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn run(&self, p: Priority, owner: &str, name: &str, run: u64, force: bool) -> Result<Run, AppError> {
        let path = run_path(owner, name, run)?;
        self.get(p, &path, TTL_RUNS, force).map(|(run, _)| run)
    }

    /// The jobs of the last attempt of a run, with their steps (100 at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn jobs(
        &self,
        p: Priority,
        owner: &str,
        name: &str,
        run: u64,
        force: bool,
    ) -> Result<Vec<Job>, AppError> {
        let path = format!("{}/jobs?per_page=100", run_path(owner, name, run)?);
        let (jobs, _): (Jobs, _) = self.get(p, &path, TTL_RUNS, force)?;
        Ok(jobs.jobs)
    }

    /// The log of a job that ended. GitHub answers with a temporary address
    /// on another host, which never receives the token. Nothing is kept.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_NOT_FOUND` (not ready, or deleted with
    /// the parameter `gone`), `GITHUB_*`.
    pub fn job_log(&self, p: Priority, owner: &str, name: &str, job: u64) -> Result<JobLog, AppError> {
        if job == 0 {
            return Err(bad("job"));
        }
        let path = format!("{}/actions/jobs/{job}/logs", repo_path(owner, name)?);
        let (body, truncated) = self.download(p, &path, MAX_LOG)?;
        Ok(JobLog {
            text: String::from_utf8_lossy(&body).into_owned(),
            truncated,
        })
    }

    /// Runs a workflow again: all its jobs, or only those that failed.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_FORBIDDEN`, `GITHUB_*`.
    pub fn rerun(&self, owner: &str, name: &str, run: u64, failed_only: bool) -> Result<(), AppError> {
        let what = if failed_only { "rerun-failed-jobs" } else { "rerun" };
        let path = format!("{}/{what}", run_path(owner, name, run)?);
        self.write::<serde_json::Value>("POST", &path, None).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(json: serde_json::Value) -> Run {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn a_branch_stands_where_its_last_commit_does() {
        let of = |branch: &str, sha: &str, status: &str, conclusion: Option<&str>| {
            run(serde_json::json!({
                "id": 1, "head_branch": branch, "head_sha": sha, "status": status, "conclusion": conclusion,
            }))
        };
        let mut runs = vec![
            of("dev", "c", "completed", Some("failure")),
            of("main", "b", "completed", Some("success")),
            of("main", "b", "in_progress", None),
            of("main", "a", "completed", Some("failure")),
        ];
        assert_eq!(branch_state(&runs, "main"), Some(RunState::Running));
        assert_eq!(branch_state(&runs, "dev"), Some(RunState::Failure));
        assert_eq!(branch_state(&runs, "other"), None);
        // The branch of a fork may have the same name.
        runs.insert(
            0,
            run(serde_json::json!({
                "id": 2, "head_branch": "main", "head_sha": "f", "status": "completed", "conclusion": "failure",
                "repository": { "id": 1 }, "head_repository": { "id": 2 },
            })),
        );
        assert_eq!(branch_state(&runs, "main"), Some(RunState::Running));
        runs.push(of("main", "b", "completed", Some("timed_out")));
        assert_eq!(branch_state(&runs, "main"), Some(RunState::Failure));
        for s in [RunState::Queued, RunState::ActionRequired, RunState::Skipped] {
            assert_eq!(RunState::parse(s.as_str()), Some(s));
        }
    }

    #[test]
    fn states_read_the_status_then_the_conclusion() {
        let of = RunState::of;
        assert_eq!(of("queued", None), RunState::Queued);
        assert_eq!(of("waiting", None), RunState::Queued);
        assert_eq!(of("in_progress", None), RunState::Running);
        assert_eq!(of("completed", Some("success")), RunState::Success);
        assert_eq!(of("completed", Some("timed_out")), RunState::Failure);
        assert_eq!(of("completed", Some("startup_failure")), RunState::Failure);
        assert_eq!(of("completed", Some("neutral")), RunState::Skipped);
        assert_eq!(of("completed", Some("action_required")), RunState::ActionRequired);
        assert!(of("requested", None).is_active());
        assert!(!of("completed", None).is_active());
    }

    #[test]
    fn durations_follow_the_last_attempt() {
        let done = run(serde_json::json!({
            "id": 1, "status": "completed", "conclusion": "success",
            "created_at": "2026-01-01T00:00:00Z",
            "run_started_at": "2026-01-01T01:00:00Z",
            "updated_at": "2026-01-01T01:01:30Z",
        }));
        assert_eq!(done.duration(0), Some(90_000));
        let running = run(serde_json::json!({
            "id": 1, "status": "in_progress", "created_at": "2026-01-01T00:00:00Z",
        }));
        let start = running.created_millis();
        assert_eq!(running.duration(start + 5_000), Some(5_000));
        // A clock behind GitHub's gives no negative time.
        assert_eq!(running.duration(start - 5_000), Some(0));
        let queued =
            run(serde_json::json!({"id": 1, "status": "queued", "created_at": "2026-01-01T00:00:00Z"}));
        assert_eq!(queued.duration(start), None);
        assert_eq!(Step::default().duration(0), None);
    }

    #[test]
    fn filters_match_workflow_branch_and_status() {
        let failed = run(serde_json::json!({
            "id": 1, "name": "CI", "head_branch": "main", "status": "completed", "conclusion": "failure",
        }));
        let f = |workflow: &str, branch: &str, status| {
            RunFilter {
                workflow: workflow.into(),
                branch: branch.into(),
                status,
            }
            .matches(&failed)
        };
        assert!(f("", "", RunStatusFilter::All));
        assert!(f("CI", "main", RunStatusFilter::Failed));
        assert!(!f("", "", RunStatusFilter::Active));
        assert!(!f("Release", "", RunStatusFilter::All));
        assert!(!f("", "dev", RunStatusFilter::All));
    }
}
