//! Notifications: rules turn some events of the bus into notifications,
//! grouped ("3 pushes done") and limited per category, kept 30 days and
//! shown by the shell ([`NOTIFIED`]) as the user chose for each category
//! ([`Preferences`]): a toast in the window, the notification centre
//! ([`Center`]), a notification of Windows, a sound.
//!
//! The rules:
//! - Git: fetch, pull, push and commit done (discreet, grouped) or failed
//!   (persistent); conflicts appearing in a repository (persistent).
//! - GitHub: the connection expired (persistent); the request quota is low
//!   (once per hour); a workflow started by a push ended (persistent when
//!   it failed); a review, a comment or the checks of a pull request
//!   followed (persistent when something is expected from the user).
//! - Terminals: a command started by NEXORA failed, or ran more than
//!   30 seconds and ended.
//! - Tasks: due today or tomorrow, or late, each once (persistent, except
//!   for tomorrow); several at once are told together.
//! - Extensions: what those the user added have to say.
//! - NEXORA itself: a newer version is ready, the daily backup failed, the
//!   disk of its data is nearly full (persistent).
//! - Discovery: new projects found, many folders refused, search failed.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use nexora_core::{AppError, Bus, ErrorCode, Event, EventName, Id};
use nexora_db::Db;
use nexora_i18n::{Arg, Msg, msg};
use nexora_settings::{Registry, definitions};

/// A notification was made. Payload: [`Notification`].
pub const NOTIFIED: EventName = EventName::new("notifications.created");

/// The notifications kept changed: read, removed.
pub const CENTER_CHANGED: EventName = EventName::new("notifications.centerChanged");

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
/// The end of a command is on screen within this time, if it is shown.
const DRAWN_WITHIN: Duration = Duration::from_millis(300);
/// More folders refused than this in a search is announced.
const MANY_DENIED: i64 = 100;

/// The events the rules read.
pub const RULE_EVENTS: &[EventName] = &[
    crate::git::OPERATION_COMPLETED,
    nexora_git::CONFLICT_DETECTED,
    nexora_github::ACCOUNT_CHANGED,
    nexora_github::RATE_LIMITED,
    crate::github::WORKFLOW_COMPLETED,
    crate::github::PULL_NEWS,
    nexora_terminal::manager::SESSION_EXITED,
    nexora_terminal::COMMAND_ENDED,
    nexora_discovery::events::COMPLETED,
    nexora_discovery::events::FAILED,
    crate::tasks::TASKS_DUE,
    crate::plugins::PLUGIN_NOTIFIED,
    crate::updates::UPDATE_READY,
    crate::startup::BACKUP_FAILED,
    crate::storage::DISK_LOW,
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
    /// NEXORA itself: its updates, its backups, its disk.
    System,
    /// The extensions the user added.
    Extensions,
}

impl Category {
    /// Every category, in the order of the settings.
    pub const ALL: [Category; 7] = [
        Category::Git,
        Category::GitHub,
        Category::Terminal,
        Category::Tasks,
        Category::Discovery,
        Category::System,
        Category::Extensions,
    ];

    /// The setting that says how it is announced.
    #[must_use]
    pub const fn setting(self) -> &'static str {
        match self {
            Category::Git => definitions::NOTIFY_GIT,
            Category::GitHub => definitions::NOTIFY_GITHUB,
            Category::Terminal => definitions::NOTIFY_TERMINAL,
            Category::Tasks => definitions::NOTIFY_TASKS,
            Category::System => definitions::NOTIFY_SYSTEM,
            Category::Extensions => definitions::NOTIFY_EXTENSIONS,
            Category::Discovery => definitions::NOTIFY_DISCOVERY,
        }
    }

    /// Its name.
    #[must_use]
    pub fn label(self) -> Msg {
        match self {
            Category::Git => msg!("notifications-categories-git"),
            Category::GitHub => msg!("notifications-categories-github"),
            Category::Terminal => msg!("notifications-categories-terminal"),
            Category::Tasks => msg!("notifications-categories-tasks"),
            Category::System => msg!("notifications-categories-system"),
            Category::Extensions => msg!("notifications-categories-extensions"),
            Category::Discovery => msg!("notifications-categories-discovery"),
        }
    }

    fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.as_str() == key)
    }

    /// Its stable identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Category::Git => "git",
            Category::GitHub => "github",
            Category::Terminal => "terminal",
            Category::Discovery => "discovery",
            Category::Tasks => "tasks",
            Category::System => "system",
            Category::Extensions => "extensions",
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
    fn parse(key: &str) -> Self {
        [Severity::Success, Severity::Warning, Severity::Error]
            .into_iter()
            .find(|s| s.as_str() == key)
            .unwrap_or(Severity::Info)
    }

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
    /// A pull request of a project.
    Pull(String, u64),
    /// The pull requests of the account.
    MyPulls,
    /// The tasks, and one of them.
    Tasks(Option<String>),
    /// Settings › Updates.
    Updates,
    /// Settings › Storage.
    Storage,
}

impl Target {
    fn as_string(&self) -> String {
        match self {
            Target::ProjectGit(id) => format!("project:{id}:git"),
            Target::Terminal(id) => format!("terminal:{id}"),
            Target::Projects => "projects".into(),
            Target::GitHubSettings => "settings:github".into(),
            Target::Actions(id) => format!("project:{id}:actions"),
            Target::Pull(id, number) => format!("pull:{id}:{number}"),
            Target::MyPulls => "pulls".into(),
            Target::Tasks(None) => "tasks".into(),
            Target::Updates => "settings:updates".into(),
            Target::Storage => "settings:storage".into(),
            Target::Tasks(Some(id)) => format!("task:{id}"),
        }
    }

    /// Reads what [`Target::as_string`] wrote.
    fn parse(text: &str) -> Option<Self> {
        match text {
            "projects" => return Some(Target::Projects),
            "settings:github" => return Some(Target::GitHubSettings),
            "settings:updates" => return Some(Target::Updates),
            "settings:storage" => return Some(Target::Storage),
            "tasks" => return Some(Target::Tasks(None)),
            "pulls" => return Some(Target::MyPulls),
            _ => {}
        }
        let (kind, rest) = text.split_once(':')?;
        match (kind, rest.split_once(':')) {
            ("project", Some((id, "git"))) => Some(Target::ProjectGit(id.into())),
            ("project", Some((id, "actions"))) => Some(Target::Actions(id.into())),
            ("pull", Some((id, number))) => Some(Target::Pull(id.into(), number.parse().ok()?)),
            ("terminal", None) => Some(Target::Terminal(rest.into())),
            ("task", None) => Some(Target::Tasks(Some(rest.into()))),
            _ => None,
        }
    }

    /// What the button that opens it says.
    #[must_use]
    pub fn label(&self) -> Msg {
        match self {
            Target::ProjectGit(_) => msg!("notifications-actions-git"),
            Target::Terminal(_) => msg!("notifications-actions-terminal"),
            Target::Projects => msg!("notifications-actions-projects"),
            Target::GitHubSettings => msg!("notifications-actions-github"),
            Target::Actions(_) => msg!("notifications-actions-runs"),
            Target::Pull(..) => msg!("notifications-actions-pull"),
            Target::MyPulls => msg!("notifications-actions-pulls"),
            Target::Tasks(None) => msg!("notifications-actions-tasks"),
            Target::Tasks(Some(_)) => msg!("notifications-actions-task"),
            Target::Updates => msg!("notifications-actions-updates"),
            Target::Storage => msg!("notifications-actions-storage"),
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
#[allow(clippy::struct_excessive_bools, reason = "one switch per channel")]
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
    /// Kept in the notification centre.
    pub center: bool,
    /// Given to Windows when the window is not used.
    pub system: bool,
    /// Heard.
    pub sound: bool,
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

/// How the notifications of a category are announced.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "one switch per channel")]
pub struct Channels {
    /// A toast in the window.
    pub toast: bool,
    /// Kept in the notification centre.
    pub center: bool,
    /// A notification of Windows.
    pub system: bool,
    /// A sound.
    pub sound: bool,
}

impl Channels {
    /// Reads a setting of [`Category::setting`].
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let has = |name: &str| text.split(',').any(|c| c == name);
        Self {
            toast: has("toast"),
            center: has("center"),
            system: has("system"),
            sound: has("sound"),
        }
    }

    /// The setting that says it.
    #[must_use]
    pub fn to_setting(self) -> String {
        [
            (self.toast, "toast"),
            (self.center, "center"),
            (self.system, "system"),
            (self.sound, "sound"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect::<Vec<_>>()
        .join(",")
    }
}

/// Minutes since midnight of `HH:MM`.
fn minutes(time: &str) -> Option<i64> {
    let (h, m) = time.split_once(':')?;
    Some(h.parse::<i64>().ok()? * 60 + m.parse::<i64>().ok()?)
}

/// What the user chose, read again for each notification.
#[derive(Clone, Copy, Debug)]
pub struct Preferences<'a>(pub &'a Registry);

impl Preferences<'_> {
    /// Whether not to disturb at `minute` (since midnight, local time).
    #[must_use]
    pub fn quiet(&self, minute: i64) -> bool {
        if self.0.bool(definitions::DO_NOT_DISTURB) {
            return true;
        }
        if !self.0.bool(definitions::QUIET_HOURS) {
            return false;
        }
        let at = |key| minutes(&self.0.string(key)).unwrap_or(0);
        let (from, to) = (at(definitions::QUIET_FROM), at(definitions::QUIET_TO));
        if from <= to {
            (from..to).contains(&minute)
        } else {
            minute >= from || minute < to
        }
    }

    /// Keeps of `n` the channels wanted at `minute`; `None`: none is.
    #[must_use]
    pub fn apply(&self, mut n: Notification, minute: i64) -> Option<Notification> {
        let wanted = Channels::parse(&self.0.string(n.draft.category.setting()));
        let silent = self.quiet(minute)
            && !(n.draft.severity == Severity::Error && self.0.bool(definitions::QUIET_LETS_ERRORS));
        n.center = wanted.center;
        n.toast &= wanted.toast && !silent;
        n.system &= wanted.system && !silent;
        n.sound &= wanted.sound && !silent;
        (n.center || n.toast || n.system || n.sound).then_some(n)
    }
}

/// What the rules look up.
pub trait Lookup {
    /// The name shown of a project.
    fn project_title(&self, id: &str) -> Option<String>;
    /// A session: its name, whether NEXORA started a command in it, and
    /// when it started (Unix milliseconds).
    fn session(&self, id: &str) -> Option<(String, bool, i64)>;
    /// The user looks at a session.
    fn watched(&self, id: &str) -> bool;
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
    } else if name == crate::github::PULL_NEWS {
        Some(pull_news(event.payload()?))
    } else if name == nexora_terminal::manager::SESSION_EXITED {
        terminal_exit(event.payload()?, now, lookup)
    } else if name == nexora_terminal::COMMAND_ENDED {
        command_ended(event.payload()?, lookup)
    } else if name == crate::tasks::TASKS_DUE {
        tasks_due(event.payload()?)
    } else if name == crate::plugins::PLUGIN_NOTIFIED {
        let said: &crate::plugins::PluginNotified = event.payload()?;
        Some(Draft {
            key: format!("plugin.{}.{}", said.name, said.text),
            category: Category::Extensions,
            severity: Severity::Info,
            message: msg!("notifications-extensions-said", text = said.text.clone()),
            many: None,
            description: Some(msg!("notifications-extensions-from", name = said.name.clone())),
            target: None,
            persistent: false,
            source: name,
        })
    } else if name == crate::updates::UPDATE_READY {
        let ready: &crate::updates::UpdateReady = event.payload()?;
        Some(Draft {
            description: Some(msg!("notifications-system-updateDescription")),
            target: Some(Target::Updates),
            ..system(
                name,
                Severity::Info,
                msg!("notifications-system-update", version = ready.version.clone()),
            )
        })
    } else if name == crate::startup::BACKUP_FAILED {
        let failed: &crate::startup::BackupFailed = event.payload()?;
        Some(Draft {
            description: Some(error_message(failed.code)),
            ..system(name, Severity::Error, msg!("notifications-system-backupFailed"))
        })
    } else if name == crate::storage::DISK_LOW {
        Some(Draft {
            description: Some(msg!("notifications-system-diskLowDescription")),
            ..system(name, Severity::Warning, msg!("notifications-system-diskLow"))
        })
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

/// What NEXORA says about itself; it opens Settings › Storage.
fn system(source: EventName, severity: Severity, message: Msg) -> Draft {
    Draft {
        key: source.as_str().to_string(),
        category: Category::System,
        severity,
        message,
        many: None,
        description: None,
        target: Some(Target::Storage),
        persistent: true,
        source,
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

fn pull_news(change: &crate::github::PullChange) -> Draft {
    use nexora_github::PullNews;
    let pull = format!("{}#{}", change.repository, change.number);
    let (severity, kind, message) = match &change.news {
        PullNews::ReviewAsked => (
            Severity::Info,
            "asked",
            msg!("notifications-github-reviewAsked", pull = pull.clone()),
        ),
        PullNews::Approved(who) => (
            Severity::Success,
            "approved",
            msg!(
                "notifications-github-approved",
                pull = pull.clone(),
                name = who.clone()
            ),
        ),
        PullNews::ChangesAsked(who) => (
            Severity::Warning,
            "changes",
            msg!(
                "notifications-github-changesAsked",
                pull = pull.clone(),
                name = who.clone()
            ),
        ),
        PullNews::Commented(who) => (
            Severity::Info,
            "comment",
            msg!(
                "notifications-github-commented",
                pull = pull.clone(),
                name = who.clone()
            ),
        ),
        PullNews::ChecksPassed => (
            Severity::Success,
            "passed",
            msg!("notifications-github-checksPassed", pull = pull.clone()),
        ),
        PullNews::ChecksFailed => (
            Severity::Error,
            "failed",
            msg!("notifications-github-checksFailed", pull = pull.clone()),
        ),
    };
    Draft {
        key: format!("github.pull.{pull}.{kind}"),
        category: Category::GitHub,
        severity,
        message,
        many: None,
        description: Some(msg!(
            "notifications-github-pullTitle",
            title = change.title.clone()
        )),
        target: Some(match &change.project_id {
            Some(project) => Target::Pull(project.clone(), change.number),
            None => Target::MyPulls,
        }),
        persistent: matches!(
            change.news,
            PullNews::ReviewAsked | PullNews::ChangesAsked(_) | PullNews::ChecksFailed
        ),
        source: crate::github::PULL_NEWS,
    }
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

/// A long command typed in a terminal nobody looks at.
fn command_ended(ended: &nexora_terminal::CommandEnded, lookup: &dyn Lookup) -> Option<Draft> {
    if ended.duration < LONG_COMMAND || ended.program.is_empty() || lookup.watched(&ended.id) {
        return None;
    }
    let name = ended.program.clone();
    let failed = ended.exit.filter(|code| *code != 0);
    Some(Draft {
        key: format!("terminal.command.{}", ended.id),
        category: Category::Terminal,
        severity: if failed.is_some() {
            Severity::Error
        } else {
            Severity::Success
        },
        message: match failed {
            Some(code) => msg!("notifications-terminal-failed", command = name, code = code),
            None => msg!("notifications-terminal-done", command = name),
        },
        many: None,
        description: None,
        target: Some(Target::Terminal(ended.id.clone())),
        persistent: false,
        source: nexora_terminal::COMMAND_ENDED,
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
            center: true,
            // Past the limit, Windows is left alone too.
            system: toast,
            sound: toast,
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

    fn watched(&self, id: &str) -> bool {
        // The time for the interface to draw the end of the command.
        std::thread::sleep(DRAWN_WITHIN);
        self.terminals.get(id).is_ok_and(|s| s.is_watched())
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

/// The message kept under `key`; `None` for a key that is not one of the
/// notifications, or an unreadable row.
fn stored_msg(key: String, params: &str) -> Option<Msg> {
    if !key.starts_with("notifications-") && !key.starts_with("common-errors-") {
        return None;
    }
    let params: BTreeMap<String, serde_json::Value> = serde_json::from_str(params).ok()?;
    Some(Msg::stored(
        key,
        params.into_iter().filter_map(|(k, v)| {
            let arg = match v {
                serde_json::Value::String(s) => Arg::Text(s),
                other => Arg::Number(other.as_f64()?),
            };
            Some((k, arg))
        }),
    ))
}

/// A notification of the centre.
#[derive(Clone, Debug, PartialEq)]
pub struct Stored {
    /// Identifier.
    pub id: String,
    /// Its category.
    pub category: Category,
    /// Its severity.
    pub severity: Severity,
    /// What it says.
    pub title: Msg,
    /// Details.
    pub description: Option<Msg>,
    /// What it opens.
    pub target: Option<Target>,
    /// Already seen.
    pub read: bool,
    /// Unix milliseconds.
    pub created_at: i64,
}

impl Stored {
    fn of_row(row: nexora_db::queries::notifications::NotificationRow) -> Option<Self> {
        Some(Self {
            category: Category::parse(&row.category)?,
            severity: Severity::parse(&row.severity),
            title: stored_msg(row.message_key, &row.params_json)?,
            description: stored_msg(row.description_key, &row.description_params_json),
            target: Target::parse(&row.target),
            read: row.is_read,
            created_at: row.created_at,
            id: row.id,
        })
    }
}

/// The notification centre: what was announced in the last 30 days.
#[derive(Clone, Debug)]
pub struct Center {
    db: Arc<Db>,
    bus: Bus,
}

impl Center {
    /// The notifications kept in `db`.
    #[must_use]
    pub const fn new(db: Arc<Db>, bus: Bus) -> Self {
        Self { db, bus }
    }

    /// The last `limit` notifications, the newest first: those of a
    /// category, those not read.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn list(
        &self,
        category: Option<Category>,
        unread: bool,
        limit: usize,
    ) -> Result<Vec<Stored>, AppError> {
        use nexora_db::DbResultExt;
        let category = category.map_or("", Category::as_str);
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = self.db.read(|c| {
            nexora_db::queries::notifications::list_notifications(c, category, unread, limit).db()
        })?;
        Ok(rows.into_iter().filter_map(Stored::of_row).collect())
    }

    /// How many are not read.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn unread(&self) -> Result<usize, AppError> {
        use nexora_db::DbResultExt;
        let count = self
            .db
            .read(|c| nexora_db::queries::notifications::count_unread_notifications(c).db())?;
        Ok(usize::try_from(count).unwrap_or(0))
    }

    fn changed(&self, result: Result<usize, AppError>) -> Result<(), AppError> {
        if result? > 0 {
            self.bus.publish(CENTER_CHANGED, ());
        }
        Ok(())
    }

    /// Marks one as read, or not.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn set_read(&self, id: &str, read: bool) -> Result<(), AppError> {
        use nexora_db::DbResultExt;
        self.changed(
            self.db
                .write(|tx| nexora_db::queries::notifications::set_notification_read(tx, id, read).db()),
        )
    }

    /// Marks all those of a category (`None`: all) as read.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn read_all(&self, category: Option<Category>) -> Result<(), AppError> {
        use nexora_db::DbResultExt;
        let category = category.map_or("", Category::as_str);
        self.changed(
            self.db
                .write(|tx| nexora_db::queries::notifications::read_notifications(tx, category).db()),
        )
    }

    /// Removes one.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn delete(&self, id: &str) -> Result<(), AppError> {
        use nexora_db::DbResultExt;
        self.changed(
            self.db
                .write(|tx| nexora_db::queries::notifications::delete_notification(tx, id).db()),
        )
    }

    /// Removes them all (Settings › Privacy).
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn clear(&self) -> Result<(), AppError> {
        use nexora_db::DbResultExt;
        self.changed(
            self.db
                .write(|tx| nexora_db::queries::notifications::delete_notifications(tx).db()),
        )
    }
}

/// A cell of a CSV file. Quoted always; a text a spreadsheet would take for
/// a formula is made a plain one.
fn csv_cell(text: &str) -> String {
    let formula = text.starts_with(['=', '+', '-', '@', '\t', '\r']);
    format!(
        "\"{}{}\"",
        if formula { "'" } else { "" },
        text.replace('"', "\"\"")
    )
}

/// `rows` as a CSV file, with the mark spreadsheets expect from UTF-8.
#[must_use]
pub fn csv(rows: &[Vec<String>]) -> String {
    let mut out = String::from("\u{feff}");
    for row in rows {
        let cells: Vec<String> = row.iter().map(|c| csv_cell(c)).collect();
        out.push_str(&cells.join(","));
        out.push_str("\r\n");
    }
    out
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
        description_key: n
            .draft
            .description
            .as_ref()
            .map_or_else(String::new, |d| d.key().to_string()),
        description_params_json: n
            .draft
            .description
            .as_ref()
            .map_or_else(|| "{}".into(), params_json),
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

/// Minutes since midnight at `now` (Unix milliseconds), local time.
fn local_minute(now: i64) -> i64 {
    let offset = i64::from(nexora_platform::locale::utc_offset_minutes());
    (now.div_euclid(60_000) + offset).rem_euclid(24 * 60)
}

/// Starts the rules on a thread of their own, until the bus closes.
pub fn start(
    bus: &Bus,
    db: Arc<Db>,
    projects: Arc<nexora_projects::Repository>,
    terminals: Arc<nexora_terminal::Manager>,
    settings: Arc<Registry>,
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
                let minute = local_minute(now_millis());
                for n in out {
                    let Some(n) = Preferences(&settings).apply(n, minute) else {
                        continue;
                    };
                    if n.center
                        && let Err(e) = store(&db, &n)
                    {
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
