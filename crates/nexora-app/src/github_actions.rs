//! GitHub Actions for the views: the runs of a repository, their jobs, the
//! log of a job, running again; and, after a push, the runs it started
//! followed until they end ([`WORKFLOW_COMPLETED`]).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use nexora_core::{AppError, CancelToken, EventName};
use nexora_db::DbResultExt as _;
use nexora_db::queries::github as q;
use nexora_github::{
    Job, LogLine, Priority, Run, RunState, Workflow, WorkflowInput, branch_state, key, log_lines,
};
use nexora_jobs::{Scheduler, Task};

use super::{GitHubService, REPOSITORIES_CHANGED, Repo, RepositoriesChanged};
use crate::git::joined;
use crate::github::lock;

/// A run started by a push of the user ended. Payload: [`WorkflowCompleted`].
pub const WORKFLOW_COMPLETED: EventName = EventName::new("github.workflowCompleted");

/// How often the runs followed are read, in the background and in the
/// views (an unchanged answer costs nothing of the quota).
pub const FOLLOW_EVERY: Duration = Duration::from_secs(30);
/// A push that started nothing is forgotten after this.
const START_WITHIN: i64 = 3 * 60 * 1000;
/// Runs are followed this long at most.
const FOLLOW_FOR: i64 = 2 * 3600 * 1000;
/// The clock of this computer may be ahead of GitHub's.
const CLOCK_MARGIN: i64 = 60 * 1000;

/// Payload of [`WORKFLOW_COMPLETED`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkflowCompleted {
    /// The project.
    pub project_id: String,
    /// The run.
    pub run: u64,
    /// Its workflow.
    pub workflow: String,
    /// Its branch.
    pub branch: String,
    /// Its result.
    pub state: RunState,
}

/// What the detail of a run shows.
#[derive(Clone, Debug, Default)]
pub struct RunDetail {
    /// The run.
    pub run: Run,
    /// The jobs of its last attempt.
    pub jobs: Vec<Job>,
}

/// The log of a job, ready to be shown.
#[derive(Clone, Debug, Default)]
pub struct LogView {
    /// Its lines.
    pub lines: Vec<LogLine>,
    /// The log was too long: its end is missing.
    pub end_missing: bool,
    /// Its first lines are left out.
    pub start_missing: bool,
}

/// What can be started by hand in a repository.
#[derive(Clone, Debug, Default)]
pub struct WorkflowChoices {
    /// Its workflows, by name; GitHub's own are left out.
    pub workflows: Vec<Workflow>,
    /// Its branches on GitHub.
    pub branches: Vec<String>,
    /// The branch to start with: the current one when GitHub has it.
    pub branch: String,
}

/// A push whose runs are followed.
#[derive(Clone, Debug, Default)]
struct Watch {
    /// When it was made, Unix milliseconds.
    since: i64,
    /// Runs already announced.
    announced: HashSet<u64>,
}

/// The pushes followed, by project.
#[derive(Debug, Default)]
pub(super) struct Watches(HashMap<String, Watch>);

impl Watches {
    fn pushed(&mut self, project: &str, now: i64) {
        self.0.entry(project.to_string()).or_default().since = now;
    }

    /// Takes the runs of `project` just read; returns those `login` started
    /// since the push that ended and were not announced. Stops following
    /// when nothing runs any more.
    fn take(&mut self, project: &str, login: &str, runs: &[Run], now: i64) -> Vec<Run> {
        let Some(watch) = self.0.get_mut(project) else {
            return Vec::new();
        };
        let since = watch.since - CLOCK_MARGIN;
        let mine: Vec<&Run> = runs
            .iter()
            .filter(|r| r.created_millis() >= since)
            .filter(|r| {
                r.actor
                    .as_ref()
                    .is_some_and(|a| a.login.eq_ignore_ascii_case(login))
            })
            .collect();
        let ended = mine
            .iter()
            .filter(|r| !r.state().is_active() && watch.announced.insert(r.id))
            .map(|r| (*r).clone())
            .collect();
        let age = now - watch.since;
        let running = mine.iter().any(|r| r.state().is_active());
        if age > FOLLOW_FOR || (!running && age > START_WITHIN) {
            self.0.remove(project);
        }
        ended
    }
}

impl GitHubService {
    /// The last runs of a project's repository, most recent first.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` (not a GitHub repository), `GITHUB_*`.
    pub fn runs(&self, project_id: &str, force: bool) -> Result<Vec<Run>, AppError> {
        let item = self.project(project_id)?;
        let runs = self
            .inner
            .client
            .runs(Priority::View, &item.owner, &item.name, force)?;
        // Without a run of the branch among them, nothing is known.
        if let Some(state) = branch_state(&runs, &item.branch) {
            self.keep_ci(&item, Some(state), true);
        }
        Ok(runs)
    }

    /// Reads where the runs of the current branch of `item` stand. A
    /// repository without Actions, or whose runs are refused, is left alone.
    pub(super) fn read_ci(&self, p: Priority, item: &Repo, force: bool) {
        if item.detached || item.branch.is_empty() {
            return;
        }
        match self
            .inner
            .client
            .branch_runs(p, &item.owner, &item.name, &item.branch, force)
        {
            Ok(runs) => self.keep_ci(item, branch_state(&runs, &item.branch), false),
            Err(e) => tracing::debug!(project = %item.project_id, error = %e, "runs not read"),
        }
    }

    /// Keeps where the runs of the current branch of `item` stand; tells
    /// the views when it changed and `announce` is set.
    fn keep_ci(&self, item: &Repo, state: Option<RunState>, announce: bool) {
        if state == item.ci || item.detached {
            return;
        }
        let ci = q::GithubCi {
            repo_key: key(&item.owner, &item.name),
            branch: item.branch.clone(),
            state: state.map_or_default(|s| s.as_str().to_string()),
        };
        let now = self.now();
        let kept = self.inner.db.write(|tx| match state {
            Some(_) => q::set_github_ci(tx, &ci, now).db(),
            None => q::delete_github_ci(tx, &ci.repo_key, &ci.branch).db(),
        });
        match kept {
            Ok(()) if announce => self.inner.bus.publish(
                REPOSITORIES_CHANGED,
                RepositoriesChanged {
                    project_ids: vec![item.project_id.clone()],
                },
            ),
            Ok(()) => {}
            Err(e) => tracing::warn!(error = %e, "state of the runs not kept"),
        }
    }

    /// Where the runs of the current branch of each project stand.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn ci_states(&self) -> Result<HashMap<String, RunState>, AppError> {
        Ok(self
            .items()?
            .into_iter()
            .filter_map(|i| Some((i.project_id, i.ci?)))
            .collect())
    }

    /// A run and its jobs.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn run(&self, project_id: &str, run: u64, force: bool) -> Result<RunDetail, AppError> {
        let item = self.project(project_id)?;
        let (owner, name, c, p) = (&item.owner, &item.name, &self.inner.client, Priority::View);
        std::thread::scope(|s| {
            let jobs = s.spawn(|| c.jobs(p, owner, name, run, force));
            let run = c.run(p, owner, name, run, force)?;
            Ok(RunDetail {
                run,
                jobs: joined(jobs)?,
            })
        })
    }

    /// The log of a job that ended. Kept nowhere on the disk.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_NOT_FOUND` (not ready, or deleted), `GITHUB_*`.
    pub fn job_log(&self, project_id: &str, job: u64) -> Result<LogView, AppError> {
        let item = self.project(project_id)?;
        let log = self
            .inner
            .client
            .job_log(Priority::User, &item.owner, &item.name, job)?;
        let (lines, start_missing) = log_lines(&log.text);
        Ok(LogView {
            lines,
            end_missing: log.truncated,
            start_missing,
        })
    }

    /// Runs a workflow again: every job, or only those that failed.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_FORBIDDEN`, `GITHUB_*`.
    pub fn rerun(&self, project_id: &str, run: u64, failed_only: bool) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner.client.rerun(&item.owner, &item.name, run, failed_only)
    }

    /// Cancels a run.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_FORBIDDEN`, `GITHUB_*`.
    pub fn cancel_run(&self, project_id: &str, run: u64) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner.client.cancel_run(&item.owner, &item.name, run)
    }

    /// The workflows and branches of a project's repository.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_*`.
    pub fn workflow_choices(&self, project_id: &str) -> Result<WorkflowChoices, AppError> {
        let item = self.project(project_id)?;
        let (owner, name, c, p) = (&item.owner, &item.name, &self.inner.client, Priority::User);
        let (workflows, branches) = std::thread::scope(|s| {
            let branches = s.spawn(|| c.branches(p, owner, name));
            (c.workflows(p, owner, name, true), joined(branches))
        });
        let (mut workflows, mut branches) = (workflows?, branches?);
        workflows.retain(Workflow::has_file);
        workflows.sort_by_key(|w| w.name.to_lowercase());
        // The default branch may be past the first hundred.
        let default = item.default_branch;
        if !default.is_empty() && !branches.contains(&default) {
            branches.insert(0, default.clone());
        }
        let branch = [item.branch, default]
            .into_iter()
            .find(|b| branches.contains(b))
            .or_else(|| branches.first().cloned())
            .unwrap_or_default();
        Ok(WorkflowChoices {
            workflows,
            branches,
            branch,
        })
    }

    /// The inputs of a workflow on a branch; `None`: not started by hand.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_NOT_FOUND` (not on this branch), `GITHUB_*`.
    pub fn workflow_inputs(
        &self,
        project_id: &str,
        workflow: &Workflow,
        branch: &str,
    ) -> Result<Option<Vec<WorkflowInput>>, AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .workflow_inputs(Priority::User, &item.owner, &item.name, workflow, branch)
    }

    /// Starts a workflow on a branch, and follows it until it ends.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_FORBIDDEN`, `GITHUB_VALIDATION`, `GITHUB_*`.
    pub fn start_workflow(
        &self,
        project_id: &str,
        workflow: u64,
        branch: &str,
        inputs: &BTreeMap<String, String>,
    ) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .dispatch(&item.owner, &item.name, workflow, branch, inputs)?;
        self.follow_push(project_id);
        Ok(())
    }

    /// Turns a workflow on or off.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_FORBIDDEN`, `GITHUB_*`.
    pub fn enable_workflow(&self, project_id: &str, workflow: u64, on: bool) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .enable_workflow(&item.owner, &item.name, workflow, on)
    }

    /// Follows the runs a push just made may start.
    pub(super) fn follow_push(&self, project_id: &str) {
        let now = self.now();
        lock(&self.inner.watches).pushed(project_id, now);
    }

    /// Reads the runs of the repositories just pushed, and announces those
    /// that ended.
    pub(super) fn follow_runs(&self, cancel: &CancelToken) {
        let projects: Vec<String> = lock(&self.inner.watches).0.keys().cloned().collect();
        for project in projects {
            if cancel.is_cancelled() {
                break;
            }
            let Some(login) = self.login_of(&project).ok().flatten() else {
                continue;
            };
            let runs = self.project(&project).and_then(|item| {
                let runs = self
                    .inner
                    .client
                    .runs(Priority::Background, &item.owner, &item.name, true)?;
                if let Some(state) = branch_state(&runs, &item.branch) {
                    self.keep_ci(&item, Some(state), true);
                }
                Ok(runs)
            });
            // Without an answer, the age of the push still ends the wait.
            let runs = runs.unwrap_or_else(|e| {
                tracing::debug!(error = %e, "runs not followed");
                Vec::new()
            });
            let now = self.now();
            let ended = lock(&self.inner.watches).take(&project, &login, &runs, now);
            for run in ended {
                self.inner.bus.publish(
                    WORKFLOW_COMPLETED,
                    WorkflowCompleted {
                        project_id: project.clone(),
                        run: run.id,
                        workflow: run.workflow().to_string(),
                        branch: run.branch().to_string(),
                        state: run.state(),
                    },
                );
            }
        }
    }

    /// The task that follows the runs: it does nothing without a push.
    pub(super) fn schedule_runs(&self, scheduler: &Scheduler) {
        let (this, due) = (self.clone(), self.clone());
        scheduler.add(
            Task::new(
                "github.runs",
                || FOLLOW_EVERY,
                move |cancel| {
                    this.follow_runs(cancel);
                    Ok(())
                },
            )
            .first_delay(FOLLOW_EVERY)
            .ready(move || {
                !lock(&due.inner.watches).0.is_empty() && due.inner.client.online() && due.connected()
            }),
        );
    }
}

#[cfg(test)]
mod tests {
    use nexora_github::Actor;

    use super::*;

    const START: &str = "2026-01-01T00:00:00Z";

    fn run(id: u64, login: &str, status: &str, created: &str) -> Run {
        Run {
            id,
            status: Some(status.into()),
            conclusion: (status == "completed").then(|| "success".into()),
            created_at: created.into(),
            actor: Some(Actor {
                login: login.into(),
                ..Actor::default()
            }),
            ..Run::default()
        }
    }

    fn ids(runs: &[Run]) -> Vec<u64> {
        runs.iter().map(|r| r.id).collect()
    }

    #[test]
    fn a_run_is_announced_once_when_it_ends() {
        let now = run(0, "", "", START).created_millis();
        let mut w = Watches::default();
        w.pushed("p", now);
        let old = run(1, "octo", "completed", "2025-12-31T23:00:00Z");
        let other = run(2, "ann", "completed", START);
        let mine = |status: &str| run(3, "Octo", status, START);
        let running = [mine("in_progress"), other.clone(), old.clone()];
        assert_eq!(ids(&w.take("p", "octo", &running, now + 30_000)), [0; 0]);
        // Still followed long after the push while it runs.
        assert_eq!(
            ids(&w.take("p", "octo", &running, now + 2 * START_WITHIN)),
            [0; 0]
        );
        let done = [mine("completed"), other, old];
        assert_eq!(ids(&w.take("p", "octo", &done, now + 2 * START_WITHIN)), [3]);
        assert_eq!(w.0.len(), 0);
    }

    #[test]
    fn a_push_that_starts_nothing_is_forgotten() {
        let mut w = Watches::default();
        w.pushed("p", 0);
        w.take("p", "octo", &[], START_WITHIN);
        assert_eq!(w.0.len(), 1);
        w.take("p", "octo", &[], START_WITHIN + 1);
        assert_eq!(w.0.len(), 0);
    }

    #[test]
    fn a_second_push_does_not_announce_the_same_run_again() {
        let now = run(0, "", "", START).created_millis();
        let mut w = Watches::default();
        w.pushed("p", now);
        let done = [run(1, "octo", "completed", START)];
        assert_eq!(ids(&w.take("p", "octo", &done, now)), [1]);
        w.pushed("p", now + 1_000);
        assert_eq!(ids(&w.take("p", "octo", &done, now + 1_000)), [0; 0]);
    }
}
