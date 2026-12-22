//! Notifications: rules turn some events of the bus into notifications,
//! grouped ("3 pushes done") and limited per category, kept 30 days and
//! shown as toasts by the shell ([`NOTIFIED`]).
//!
//! The rules (default, no preferences yet):
//! - Git: fetch, pull, push and commit done (discreet, grouped) or failed
//!   (persistent); conflicts appearing in a repository (persistent).
//! - GitHub: the connection expired (persistent); the request quota is low
//!   (once per hour); a workflow started by a push ended (persistent when
//!   it failed).
//! - Terminals: a command started by NEXORA failed, or ran more than
//!   30 seconds and ended.
//! - Tasks: due today or tomorrow, or late, each once (persistent, except
//!   for tomorrow); several at once are told together.
//! - Discovery: new projects found, many folders refused, search failed.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use nexora_core::{AppError, Bus, ErrorCode, Event, EventName, Id};
use nexora_db::Db;
use nexora_i18n::{Arg, Msg, msg};

/// A notification was made. Payload: [`Notification`].
pub const NOTIFIED: EventName = EventName::new("notifications.created");

/// How long notifications are kept.
pub const RETENTION: Duration = Duration::from_hours(30 * 24);

/// Successes of the same kind within this time are shown as one.
pub const GROUP_WINDOW: i64 = 2_000;
/// The same failure again within this time is not shown again.
pub const DUPLICATE_WINDOW: i64 = 10_000;
/// Toasts of one category within [`RATE_WINDOW`], at most.
pub const RATE_LIMIT: usize = 4;
/// See [`RATE_LIMIT`].
pub const RATE_WINDOW: i64 = 10_000;
/// The quota warning of GitHub is shown at most once in this time.
const QUOTA_WINDOW: i64 = 60 * 60 * 1000;
/// A command that ran longer is announced when it ends.
const LONG_COMMAND: i64 = 30_000;
/// More folders refused than this in a search is announced.
const MANY_DENIED: i64 = 100;

/// The events the rules read.
pub const RULE_EVENTS: &[EventName] = &[
    crate::git::OPERATION_COMPLETED,
    nexora_git::CONFLICT_DETECTED,
    nexora_github::ACCOUNT_CHANGED,
    nexora_github::RATE_LIMITED,
    crate::github::WORKFLOW_COMPLETED,
    nexora_terminal::manager::SESSION_EXITED,
    nexora_discovery::events::COMPLETED,
    nexora_discovery::events::FAILED,
    crate::tasks::TASKS_DUE,
];

/// What a notification is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    /// Git operations of the repositories.
    Git,
    /// The GitHub account and its quota.
    GitHub,
    /// Commands run in the terminals.
    Terminal,
    /// The search for projects.
    Discovery,
    /// The tasks.
    Tasks,
}

impl Category {
    const fn as_str(self) -> &'static str {
        match self {
            Category::Git => "git",
            Category::GitHub => "github",
            Category::Terminal => "terminal",
            Category::Discovery => "discovery",
            Category::Tasks => "tasks",
        }
    }
}

/// How important it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// For information.
    Info,
    /// Something worked.
    Success,
    /// Something needs attention.
    Warning,
    /// Something failed.
    Error,
}

impl Severity {
    const fn as_str(self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Success => "success",
            Severity::Warning => "warning",
            Severity::Error => "error",
        }
    }
}

/// What the action of a notification opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The Git tab of a project.
    ProjectGit(String),
    /// A terminal session.
    Terminal(String),
    /// The Projects view.
    Projects,
    /// Settings › GitHub.
    GitHubSettings,
    /// The workflow runs of a project.
    Actions(String),
    /// The tasks, and one of them.
    Tasks(Option<String>),
}

impl Target {
    fn as_string(&self) -> String {
        match self {
            Target::ProjectGit(id) => format!("project:{id}:git"),
            Target::Terminal(id) => format!("terminal:{id}"),
            Target::Projects => "projects".into(),
            Target::GitHubSettings => "settings:github".into(),
            Target::Actions(id) => format!("project:{id}:actions"),
            Target::Tasks(None) => "tasks".into(),
            Target::Tasks(Some(id)) => format!("task:{id}"),
        }
    }
}

/// A notification before grouping.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    /// Same key: grouped (successes) or deduplicated (failures).
    pub key: String,
    /// Its category.
    pub category: Category,
    /// Its severity.
    pub severity: Severity,
    /// The message of one.
    pub message: Msg,
    /// The message of several, given `count`; `None`: never grouped.
    pub many: Option<Msg>,
    /// Details.
    pub description: Option<Msg>,
    /// What its action opens.
    pub target: Option<Target>,
    /// Stays until dismissed.
    pub persistent: bool,
    /// The event that made it.
    pub source: EventName,
}

/// A notification.
#[derive(Clone, Debug, PartialEq)]
pub struct Notification {
    /// Identifier.
    pub id: String,
    /// What it says.
    pub draft: Draft,
    /// Events it stands for.
    pub count: usize,
    /// Shown as a toast (false past the rate limit).
    pub toast: bool,
    /// Unix milliseconds.
    pub created_at: i64,
}

impl Notification {
    /// Its title: the grouped message when it stands for several events.
    #[must_use]
    pub fn title(&self) -> Msg {
        match (&self.draft.many, self.count) {
            (Some(many), count) if count > 1 => many
                .clone()
                .arg("count", i64::try_from(count).unwrap_or(i64::MAX)),
            _ => self.draft.message.clone(),
        }
    }
}

/// What the rules look up.
pub trait Lookup {
    /// The name shown of a project.
    fn project_title(&self, id: &str) -> Option<String>;
    /// A session: its name, whether NEXORA started a command in it, and
    /// when it started (Unix milliseconds).
    fn session(&self, id: &str) -> Option<(String, bool, i64)>;
}

/// The notification of `event`, if any.
pub fn draft_of(event: &Event, now: i64, lookup: &dyn Lookup) -> Option<Draft> {
    let name = event.name;
    if name == crate::git::OPERATION_COMPLETED {
        git_operation(event.payload()?, lookup)
    } else if name == nexora_git::CONFLICT_DETECTED {
        Some(conflict_detected(event.payload()?, lookup))
    } else if name == nexora_github::ACCOUNT_CHANGED {
        let account: &nexora_github::AccountChanged = event.payload()?;
        (account.status == "expired").then(|| Draft {
            key: "github.expired".into(),
            category: Category::GitHub,
            severity: Severity::Error,
            message: msg!("notifications-github-expired"),
            many: None,
            description: Some(msg!("notifications-github-expiredDescription")),
            target: Some(Target::GitHubSettings),
            persistent: true,
            source: name,
        })
    } else if name == nexora_github::RATE_LIMITED {
        Some(Draft {
            key: "github.quota".into(),
            category: Category::GitHub,
            severity: Severity::Warning,
            message: msg!("notifications-github-quota"),
            many: None,
            description: Some(msg!("notifications-github-quotaDescription")),
            target: None,
            persistent: false,
            source: name,
        })
    } else if name == crate::github::WORKFLOW_COMPLETED {
        workflow_completed(event.payload()?, lookup)
    } else if name == nexora_terminal::manager::SESSION_EXITED {
        terminal_exit(event.payload()?, now, lookup)
    } else if name == crate::tasks::TASKS_DUE {
        tasks_due(event.payload()?)
    } else if name == nexora_discovery::events::COMPLETED {
        discovery_done(event.payload()?)
    } else if name == nexora_discovery::events::FAILED {
        let failed: &nexora_discovery::events::Failed = event.payload()?;
        Some(Draft {
            key: "discovery.failed".into(),
            category: Category::Discovery,
            severity: Severity::Error,
            message: msg!("notifications-discovery-failed"),
            many: None,
            description: Some(error_message(failed.code)),
            target: Some(Target::Projects),
            persistent: true,
            source: name,
        })
    } else {
        None
    }
}

fn tasks_due(due: &crate::tasks::TasksDue) -> Option<Draft> {
    use crate::tasks::When;
    let (id, title) = due.tasks.first()?.clone();
    let count = i64::try_from(due.tasks.len()).unwrap_or(i64::MAX);
    let one = count == 1;
    let (code, message) = match (due.when, one) {
        (When::Late, true) => ("late", msg!("notifications-tasks-late", title = title)),
        (When::Late, false) => ("late", msg!("notifications-tasks-lateMany", count = count)),
        (When::Today, true) => ("today", msg!("notifications-tasks-today", title = title)),
        (When::Today, false) => ("today", msg!("notifications-tasks-todayMany", count = count)),
        (When::Tomorrow, true) => ("tomorrow", msg!("notifications-tasks-tomorrow", title = title)),
        (When::Tomorrow, false) => (
            "tomorrow",
            msg!("notifications-tasks-tomorrowMany", count = count),
        ),
    };
    Some(Draft {
        key: format!("tasks.{code}.{id}"),
        category: Category::Tasks,
        severity: if due.when == When::Late {
            Severity::Warning
        } else {
            Severity::Info
        },
        message,
        many: None,
        description: None,
        target: Some(Target::Tasks(one.then_some(id))),
        persistent: due.when != When::Tomorrow,
        source: crate::tasks::TASKS_DUE,
    })
}

fn conflict_detected(detected: &nexora_git::ConflictDetected, lookup: &dyn Lookup) -> Draft {
    let id = detected.project_id.clone();
    let project = lookup.project_title(&id).unwrap_or_default();
    let count = i64::try_from(detected.files).unwrap_or(i64::MAX);
    Draft {
        key: format!("git.conflicts.{id}"),
        category: Category::Git,
        severity: Severity::Warning,
        message: msg!("notifications-git-conflicts", project = project, count = count),
        many: None,
        description: None,
        target: Some(Target::ProjectGit(id)),
        persistent: true,
        source: nexora_git::CONFLICT_DETECTED,
    }
}

fn workflow_completed(done: &crate::github::WorkflowCompleted, lookup: &dyn Lookup) -> Option<Draft> {
    use nexora_github::RunState;
    let project = lookup.project_title(&done.project_id).unwrap_or_default();
    let workflow = done.workflow.clone();
    let (severity, message) = match done.state {
        RunState::Success => (
            Severity::Success,
            msg!(
                "notifications-github-runPassed",
                workflow = workflow,
                project = project
            ),
        ),
        RunState::Failure => (
            Severity::Error,
            msg!(
                "notifications-github-runFailed",
                workflow = workflow,
                project = project
            ),
        ),
        RunState::ActionRequired => (
            Severity::Warning,
            msg!(
                "notifications-github-runWaits",
                workflow = workflow,
                project = project
            ),
        ),
        // Cancelled by someone, or nothing to run.
        _ => return None,
    };
    Some(Draft {
        key: format!("github.run.{}", done.run),
        category: Category::GitHub,
        severity,
        message,
        many: None,
        description: (!done.branch.is_empty())
            .then(|| msg!("notifications-github-runBranch", branch = done.branch.clone())),
        target: Some(Target::Actions(done.project_id.clone())),
        persistent: severity != Severity::Success,
        source: crate::github::WORKFLOW_COMPLETED,
    })
}

fn error_message(code: ErrorCode) -> Msg {
    Msg::error(&AppError::new(code))
}

fn git_operation(done: &crate::git::OperationCompleted, lookup: &dyn Lookup) -> Option<Draft> {
    let (one, many) = match done.operation {
        "fetch" => (
            msg!("notifications-git-fetched"),
            msg!("notifications-git-fetchedMany"),
        ),
        "pull" => (
            msg!("notifications-git-pulled"),
            msg!("notifications-git-pulledMany"),
        ),
        "push" => (
            msg!("notifications-git-pushed"),
            msg!("notifications-git-pushedMany"),
        ),
        "commit" => (
            msg!("notifications-git-committed"),
            msg!("notifications-git-committedMany"),
        ),
        _ => return None,
    };
    let project = lookup.project_title(&done.project_id).unwrap_or_default();
    let target = Some(Target::ProjectGit(done.project_id.clone()));
    Some(match done.error {
        // Cancelled by the user, or answered by a dialog of the Git view.
        Some(ErrorCode::Cancelled | ErrorCode::GitDirty | ErrorCode::GitNonFastForward) => return None,
        Some(code) => Draft {
            key: format!("git.{}.failed.{}", done.operation, done.project_id),
            category: Category::Git,
            severity: Severity::Error,
            message: msg!(
                "notifications-git-failed",
                operation = done.operation,
                project = project
            ),
            many: None,
            description: Some(error_message(code)),
            target,
            persistent: true,
            source: crate::git::OPERATION_COMPLETED,
        },
        None => Draft {
            key: format!("git.{}.done", done.operation),
            category: Category::Git,
            severity: Severity::Success,
            message: one.arg("project", project),
            many: Some(many),
            description: None,
            target,
            persistent: false,
            source: crate::git::OPERATION_COMPLETED,
        },
    })
}

fn terminal_exit(
    exit: &nexora_terminal::manager::SessionEvent,
    now: i64,
    lookup: &dyn Lookup,
) -> Option<Draft> {
    let code = exit.exit_code?;
    let (name, runs_command, started) = lookup.session(&exit.id)?;
    if !runs_command {
        return None;
    }
    let target = Some(Target::Terminal(exit.id.clone()));
    if code != 0 {
        Some(Draft {
            key: format!("terminal.failed.{}", exit.id),
            category: Category::Terminal,
            severity: Severity::Error,
            message: msg!("notifications-terminal-failed", command = name, code = code),
            many: None,
            description: None,
            target,
            persistent: true,
            source: nexora_terminal::manager::SESSION_EXITED,
        })
    } else if now - started >= LONG_COMMAND {
        Some(Draft {
            key: format!("terminal.done.{}", exit.id),
            category: Category::Terminal,
            severity: Severity::Success,
            message: msg!("notifications-terminal-done", command = name),
            many: None,
            description: None,
            target,
            persistent: false,
            source: nexora_terminal::manager::SESSION_EXITED,
        })
    } else {
        None
    }
}

fn discovery_done(done: &nexora_discovery::events::Completed) -> Option<Draft> {
    if done.cancelled {
        return None;
    }
    let base = |key: &str, severity, message: Msg| Draft {
        key: key.into(),
        category: Category::Discovery,
        severity,
        message,
        many: None,
        description: None,
        target: Some(Target::Projects),
        persistent: false,
        source: nexora_discovery::events::COMPLETED,
    };
    if done.totals.denied > MANY_DENIED {
        Some(base(
            "discovery.denied",
            Severity::Warning,
            msg!("notifications-discovery-denied", count = done.totals.denied),
        ))
    } else if done.new > 0 {
        Some(base(
            "discovery.new",
            Severity::Info,
            msg!("notifications-discovery-new", count = done.new),
        ))
    } else {
        None
    }
}

/// Groups and limits the drafts. Successes wait [`GROUP_WINDOW`] for
/// others of the same kind; the rest goes out at once, a duplicate within
/// [`DUPLICATE_WINDOW`] dropped; past [`RATE_LIMIT`] toasts of a category
/// in [`RATE_WINDOW`], notifications are kept without a toast.
#[derive(Debug, Default)]
pub struct Batcher {
    waiting: Vec<(Draft, usize, i64)>,
    last_sent: HashMap<String, i64>,
    toasts: Vec<(Category, i64)>,
}

impl Batcher {
    /// Takes a draft; returns what goes out now.
    pub fn push(&mut self, draft: Draft, now: i64) -> Vec<Notification> {
        if draft.many.is_some() {
            match self.waiting.iter_mut().find(|(d, _, _)| d.key == draft.key) {
                Some((_, count, _)) => *count += 1,
                None => self.waiting.push((draft, 1, now)),
            }
            return Vec::new();
        }
        let window = if draft.key == "github.quota" {
            QUOTA_WINDOW
        } else {
            DUPLICATE_WINDOW
        };
        if self.last_sent.get(&draft.key).is_some_and(|at| now - at < window) {
            return Vec::new();
        }
        vec![self.send(draft, 1, now)]
    }

    /// What has waited long enough.
    pub fn flush(&mut self, now: i64) -> Vec<Notification> {
        let (due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.waiting)
            .into_iter()
            .partition(|(_, _, at)| now - at >= GROUP_WINDOW);
        self.waiting = waiting;
        due.into_iter()
            .map(|(draft, count, _)| self.send(draft, count, now))
            .collect()
    }

    fn send(&mut self, draft: Draft, count: usize, now: i64) -> Notification {
        self.last_sent.insert(draft.key.clone(), now);
        self.toasts.retain(|(_, at)| now - at < RATE_WINDOW);
        let shown = self.toasts.iter().filter(|(c, _)| *c == draft.category).count();
        let toast = shown < RATE_LIMIT;
        if toast {
            self.toasts.push((draft.category, now));
        }
        Notification {
            id: Id::new().to_string(),
            draft,
            count,
            toast,
            created_at: now,
        }
    }
}

/// The lookups of the running application.
struct AppLookup {
    projects: Arc<nexora_projects::Repository>,
    terminals: Arc<nexora_terminal::Manager>,
}

impl Lookup for AppLookup {
    fn project_title(&self, id: &str) -> Option<String> {
        self.projects.get(id).ok().map(|p| p.title().to_string())
    }

    fn session(&self, id: &str) -> Option<(String, bool, i64)> {
        let s = self.terminals.get(id).ok()?;
        Some((s.name(), s.origin.runs_command, s.created_at))
    }
}

fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn params_json(msg: &Msg) -> String {
    let map: BTreeMap<&str, serde_json::Value> = msg
        .args()
        .map(|(k, v)| {
            let value = match v {
                Arg::Text(t) => serde_json::Value::from(t.clone()),
                Arg::Number(n) => serde_json::Value::from(*n),
            };
            (k, value)
        })
        .collect();
    serde_json::to_string(&map).unwrap_or_else(|_| "{}".into())
}

/// Keeps a notification.
///
/// # Errors
///
/// Database errors.
pub fn store(db: &Db, n: &Notification) -> Result<(), AppError> {
    use nexora_db::DbResultExt;
    let title = n.title();
    let params = nexora_db::queries::notifications::InsertNotificationParams {
        id: n.id.clone(),
        category: n.draft.category.as_str().into(),
        severity: n.draft.severity.as_str().into(),
        message_key: title.key().to_string(),
        params_json: params_json(&title),
        source: n.draft.source.as_str().to_string(),
        target: n
            .draft
            .target
            .as_ref()
            .map_or_else(String::new, Target::as_string),
        count: i64::try_from(n.count).unwrap_or(i64::MAX),
        created_at: n.created_at,
    };
    db.write(|tx| nexora_db::queries::notifications::insert_notification(tx, &params).db())
}

/// Removes the notifications older than [`RETENTION`].
///
/// # Errors
///
/// Database errors.
pub fn purge(db: &Db, now: i64) -> Result<usize, AppError> {
    use nexora_db::DbResultExt;
    let before = now - i64::try_from(RETENTION.as_millis()).unwrap_or(i64::MAX);
    db.write(|tx| nexora_db::queries::notifications::purge_notifications(tx, before).db())
}

/// Removes every notification (Settings › Privacy).
///
/// # Errors
///
/// Database errors.
pub fn clear(db: &Db) -> Result<usize, AppError> {
    use nexora_db::DbResultExt;
    db.write(|tx| nexora_db::queries::notifications::delete_notifications(tx).db())
}

/// Starts the rules on a thread of their own, until the bus closes.
pub fn start(
    bus: &Bus,
    db: Arc<Db>,
    projects: Arc<nexora_projects::Repository>,
    terminals: Arc<nexora_terminal::Manager>,
) {
    if let Err(e) = purge(&db, now_millis()) {
        tracing::warn!(error = %e, "cannot purge the notifications");
    }
    let events = bus.subscribe(nexora_core::events::names(RULE_EVENTS), 256);
    let bus = bus.clone();
    let lookup = AppLookup { projects, terminals };
    let spawned = std::thread::Builder::new()
        .name("notifications".into())
        .spawn(move || {
            let mut batcher = Batcher::default();
            loop {
                let mut out = Vec::new();
                match events.recv_timeout(Duration::from_millis(250)) {
                    Ok(event) => {
                        let now = now_millis();
                        if let Some(draft) = draft_of(&event, now, &lookup) {
                            out.extend(batcher.push(draft, now));
                        }
                    }
                    Err(_) if events.is_ended() => break,
                    Err(_) => {}
                }
                out.extend(batcher.flush(now_millis()));
                for n in out {
                    if let Err(e) = store(&db, &n) {
                        tracing::warn!(error = %e, "cannot keep a notification");
                    }
                    bus.publish(NOTIFIED, n);
                }
            }
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "cannot start the notifications");
    }
}

#[cfg(test)]
#[path = "notifications_tests.rs"]
mod tests;
