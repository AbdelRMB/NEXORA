//! The statistics: computed on this computer from the catalogue, the
//! repositories, the tasks and the terminals. Nothing is ever sent.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Bus, CancelToken, Clock, ErrorCode, EventName, SystemClock};
use nexora_db::Db;
use nexora_jobs::{Scheduler, Task};
use nexora_monitoring::resources::{Root, Sampler, Use};
use nexora_monitoring::servers::{Place, Server, Shell};
use nexora_monitoring::store::{by_day, by_project, state_of};
use nexora_monitoring::tasks::TaskStats;
use nexora_monitoring::usage::Tracker;
use nexora_monitoring::{Inventory, Period, Store, inventory};
use nexora_projects::Project;
use nexora_settings::{Registry, definitions as keys};

use crate::git::{COMMIT_CREATED, CommitCreated, GitService};
use crate::github::GitHubService;
use crate::projects::Projects;
use crate::tasks::Tasks;
use crate::workspaces::WorkspaceService;

/// Statistics were counted again or forgotten.
pub const STATS_CHANGED: EventName = EventName::new("stats.changed");

/// Days of commits kept: a year and the week it starts in.
const KEPT: u32 = 372;
/// The commits are not counted again before this, unless asked.
const FRESH: Duration = Duration::from_mins(5);
/// How often they are counted in the background.
const COUNT_EVERY: Duration = Duration::from_hours(1);
const COUNT_FIRST: Duration = Duration::from_mins(3);
/// Projects, commands and technologies listed, at most.
pub const MAX_LISTED: usize = 10;
/// A sign of the user is written at most this often, in milliseconds.
const TOUCH_EVERY: i64 = 20_000;

/// A kind of statistic the user can turn off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Topic {
    /// Commits by day.
    Commits,
    /// Tasks finished.
    Tasks,
    /// Terminals and commands.
    Terminals,
    /// Time by project.
    Time,
}

impl Topic {
    /// Every kind.
    pub const ALL: [Topic; 4] = [Topic::Commits, Topic::Tasks, Topic::Terminals, Topic::Time];

    /// Its setting.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Topic::Commits => keys::STATS_COMMITS,
            Topic::Tasks => keys::STATS_TASKS,
            Topic::Terminals => keys::STATS_TERMINALS,
            Topic::Time => keys::STATS_TIME,
        }
    }
}

/// A project and a number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Counted {
    /// The project.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Commits, or milliseconds.
    pub value: u64,
}

/// The commits of the period.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommitStats {
    /// By day.
    pub days: BTreeMap<i64, u64>,
    /// By project, the most first.
    pub projects: Vec<Counted>,
}

/// The terminals of the period.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TerminalStats {
    /// Opened by day.
    pub days: BTreeMap<i64, u64>,
    /// Saved commands run the most.
    pub commands: Vec<(String, u64)>,
}

/// Everything the page shows. A topic turned off is `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The period.
    pub period: Period,
    /// The last day of the period.
    pub today: i64,
    /// The catalogue.
    pub inventory: Inventory,
    /// The commits.
    pub commits: Option<CommitStats>,
    /// The tasks.
    pub tasks: Option<TaskStats>,
    /// The terminals.
    pub terminals: Option<TerminalStats>,
    /// Milliseconds by project, the most first.
    pub time: Option<Vec<Counted>>,
}

/// What the statistics read.
#[derive(Clone, Debug)]
pub struct Deps {
    /// The database.
    pub db: Arc<Db>,
    /// Where changes are told.
    pub bus: Bus,
    /// What the user turned off.
    pub settings: Arc<Registry>,
    /// The catalogue.
    pub projects: Projects,
    /// The projects shown.
    pub workspaces: WorkspaceService,
    /// The repositories.
    pub git: GitService,
    /// The logins of the user.
    pub github: GitHubService,
    /// The tasks.
    pub tasks: Tasks,
    /// The terminals open.
    pub terminals: Arc<nexora_terminal::Manager>,
    /// Whether the statistics are on.
    pub extensions: crate::extensions::Extensions,
}

#[derive(Debug, Default)]
struct Shared {
    /// When the commits were last counted, and the addresses found then.
    counted: Mutex<Option<(Instant, Vec<String>)>>,
    /// One count at a time.
    counting: Mutex<()>,
    tracker: Mutex<(Tracker, String, i64)>,
}

/// The statistics. Clones share the same service; every method blocks.
#[derive(Clone, Debug)]
pub struct Stats {
    deps: Deps,
    store: Store,
    shared: Arc<Shared>,
}

fn now_millis() -> i64 {
    unix_millis(SystemClock.now())
}

fn forget(store: &Store, shared: &Shared, bus: &Bus, topic: Topic) -> Result<(), AppError> {
    match topic {
        Topic::Commits => {
            let _one = shared.counting.lock().unwrap_or_else(PoisonError::into_inner);
            store.clear_commits()?;
            *shared.counted.lock().unwrap_or_else(PoisonError::into_inner) = None;
        }
        // Read from the tasks themselves: nothing is kept.
        Topic::Tasks => {}
        Topic::Terminals => store.clear_terminals()?,
        Topic::Time => {
            let mut tracker = shared.tracker.lock().unwrap_or_else(PoisonError::into_inner);
            tracker.0.stop();
            tracker.1.clear();
            store.clear_time()?;
        }
    }
    bus.publish(STATS_CHANGED, ());
    Ok(())
}

/// The start of a day of the computer, Unix milliseconds.
fn start_of(day: i64) -> i64 {
    day * 86_400_000 - i64::from(nexora_platform::locale::utc_offset_minutes()) * 60_000
}

/// A value of a CSV file: quoted when needed, and never read as a formula
/// by a spreadsheet.
fn csv(value: &str) -> String {
    let safe = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{value}")
    } else {
        value.to_string()
    };
    if safe.contains([',', '"', '\n', '\r', ';']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

/// `YYYY-MM-DD`.
fn iso(day: i64) -> String {
    let (y, m, d) = nexora_core::clock::civil_from_days(day);
    format!("{y:04}-{m:02}-{d:02}")
}

impl Report {
    /// The report as a CSV file: `statistic,name,value`, days as
    /// `YYYY-MM-DD`, times in minutes.
    #[must_use]
    pub fn csv(&self) -> String {
        let mut out = String::from("statistic,name,value\r\n");
        let mut row = |kind: &str, name: &str, value: u64| {
            let _ = write!(out, "{kind},{},{value}\r\n", csv(name));
        };
        let i = &self.inventory;
        for (name, n) in [
            ("projects", i.projects),
            ("repositories", i.repositories),
            ("github", i.github),
            ("active", i.active),
        ] {
            row("inventory", name, n);
        }
        for (kind, rows) in [
            ("disk", &i.disks),
            ("language", &i.languages),
            ("technology", &i.technologies),
        ] {
            for (name, n) in rows {
                row(kind, name, *n);
            }
        }
        if let Some(c) = &self.commits {
            for (day, n) in &c.days {
                row("commits_by_day", &iso(*day), *n);
            }
            for p in &c.projects {
                row("commits_by_project", &p.title, p.value);
            }
        }
        if let Some(t) = &self.tasks {
            for (day, n) in &t.done {
                row("tasks_finished_by_day", &iso(*day), *n);
            }
            row("tasks", "open", t.open);
            row("tasks", "late", t.late);
        }
        if let Some(t) = &self.terminals {
            for (day, n) in &t.days {
                row("terminals_by_day", &iso(*day), *n);
            }
            for (name, n) in &t.commands {
                row("commands", name, *n);
            }
        }
        for p in self.time.iter().flatten() {
            row("minutes_by_project", &p.title, p.value / 60_000);
        }
        out
    }
}

impl Stats {
    /// The statistics.
    #[must_use]
    pub fn new(deps: Deps) -> Self {
        let this = Self {
            store: Store::new(deps.db.clone()),
            deps,
            shared: Arc::default(),
        };
        this.forget_when_off();
        this
    }

    /// A statistic turned off, wherever it is, loses what was counted.
    fn forget_when_off(&self) {
        let (store, shared, bus) = (self.store.clone(), self.shared.clone(), self.deps.bus.clone());
        let settings = Arc::downgrade(&self.deps.settings);
        self.deps.settings.on_change(move |changed| {
            let Some(settings) = settings.upgrade() else {
                return;
            };
            let off: Vec<Topic> = Topic::ALL
                .into_iter()
                .filter(|t| changed.iter().any(|k| k == t.key()) && !settings.bool(t.key()))
                .collect();
            if off.is_empty() {
                return;
            }
            let (store, shared, bus) = (store.clone(), shared.clone(), bus.clone());
            // A count may be running: the interface does not wait for it.
            std::thread::spawn(move || {
                for topic in off {
                    if let Err(e) = forget(&store, &shared, &bus, topic) {
                        tracing::warn!(error = %e, "cannot forget a statistic");
                    }
                }
            });
        });
    }

    /// Whether the user wants this statistic.
    #[must_use]
    pub fn wants(&self, topic: Topic) -> bool {
        self.deps.extensions.enabled(crate::extensions::ids::STATISTICS) && self.kept(topic)
    }

    /// Whether the user lets this statistic be kept: turned off, it is
    /// forgotten, unlike when the whole extension is off.
    fn kept(&self, topic: Topic) -> bool {
        self.deps.settings.bool(topic.key())
    }

    fn changed(&self) {
        self.deps.bus.publish(STATS_CHANGED, ());
    }

    /// The statistics of `period`, for the projects of the active
    /// workspace.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn report(&self, period: Period) -> Result<Report, AppError> {
        let today = crate::tasks::today();
        let first = period.first_day(today.0);
        let mut projects = self.deps.projects.catalogue()?;
        let members = self.deps.workspaces.members(&projects);
        if let Some(members) = &members {
            projects.retain(|p| members.contains(&p.id));
        }
        projects.retain(inventory::counted);
        let titles: HashMap<&str, &str> = projects.iter().map(|p| (p.id.as_str(), p.title())).collect();
        let named = |rows: Vec<(String, u64)>| -> Vec<Counted> {
            rows.into_iter()
                .filter_map(|(id, value)| {
                    let title = (*titles.get(id.as_str())?).to_string();
                    (value > 0).then_some(Counted { id, title, value })
                })
                .collect()
        };
        let commits = if self.wants(Topic::Commits) {
            let mut rows = self.store.commits(first)?;
            rows.retain(|r| titles.contains_key(r.project.as_str()));
            Some(CommitStats {
                days: by_day(&rows),
                projects: named(by_project(&rows)),
            })
        } else {
            None
        };
        let tasks = if self.wants(Topic::Tasks) {
            let mut all = self.deps.tasks.catalogue()?.tasks;
            if members.is_some() {
                all.retain(|t| t.project_id.as_deref().is_none_or(|id| titles.contains_key(id)));
            }
            let offset = nexora_platform::locale::utc_offset_minutes();
            Some(nexora_monitoring::tasks::count(&all, first, today, offset))
        } else {
            None
        };
        let terminals = if self.wants(Topic::Terminals) {
            Some(TerminalStats {
                days: self.store.terminals(first)?,
                commands: self
                    .store
                    .commands(start_of(first), i64::try_from(MAX_LISTED).unwrap_or(10))?,
            })
        } else {
            None
        };
        let time = if self.wants(Topic::Time) {
            Some(named(self.store.time(start_of(first))?))
        } else {
            None
        };
        Ok(Report {
            period,
            today: today.0,
            inventory: Inventory::of(&projects, now_millis()),
            commits,
            tasks,
            terminals,
            time,
        })
    }

    /// The commits of the last seven days, for the dashboard.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn week_of(&self, projects: &[Project]) -> Result<Option<CommitStats>, AppError> {
        if !self.wants(Topic::Commits) {
            return Ok(None);
        }
        let first = Period::Week.first_day(crate::tasks::today().0);
        let mut rows = self.store.commits(first)?;
        rows.retain(|r| projects.iter().any(|p| p.id == r.project));
        Ok(Some(CommitStats {
            days: by_day(&rows),
            projects: Vec::new(),
        }))
    }

    /// Counts the commits of the repositories whose branches changed;
    /// nothing when it was done lately, unless `force`.
    ///
    /// # Errors
    ///
    /// Database errors. A repository that cannot be read keeps what was
    /// counted before.
    pub fn count_commits(&self, force: bool) -> Result<(), AppError> {
        if !self.wants(Topic::Commits) {
            return Ok(());
        }
        let _one = self
            .shared
            .counting
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let fresh = |s: &Self| {
            let counted = s.shared.counted.lock().unwrap_or_else(PoisonError::into_inner);
            counted.as_ref().is_some_and(|(at, _)| at.elapsed() < FRESH)
        };
        if !force && fresh(self) {
            return Ok(());
        }
        let started = Instant::now();
        let projects: Vec<Project> = self
            .deps
            .projects
            .catalogue()?
            .into_iter()
            .filter(|p| p.is_git && p.status == nexora_projects::Status::Active)
            .collect();
        let mut emails = BTreeSet::new();
        for p in &projects {
            if let Ok(identity) = self.deps.git.identity(&p.id)
                && !identity.email.is_empty()
            {
                emails.insert(identity.email.to_lowercase());
            }
        }
        let emails: Vec<String> = emails.into_iter().collect();
        let mut counted = 0;
        for p in &projects {
            // Turned off meanwhile: nothing more is written.
            if !self.wants(Topic::Commits) {
                return Ok(());
            }
            match self.count_one(&p.id, &emails) {
                Ok(new) => counted += usize::from(new),
                Err(e) => tracing::debug!(error = %e, "commits not counted"),
            }
        }
        *self.shared.counted.lock().unwrap_or_else(PoisonError::into_inner) = Some((Instant::now(), emails));
        tracing::debug!(
            repositories = projects.len(),
            counted,
            duration_ms = started.elapsed().as_millis(),
            "commits counted"
        );
        if counted > 0 {
            self.changed();
        }
        Ok(())
    }

    /// Counts the commits of a project if its branches changed; whether
    /// they did.
    fn count_one(&self, project: &str, emails: &[String]) -> Result<bool, AppError> {
        let logins: Vec<String> = self
            .deps
            .github
            .accounts()
            .unwrap_or_default()
            .into_iter()
            .map(|a| a.login)
            .collect();
        let cancel = CancelToken::new();
        let tips = self.deps.git.branch_tips(project, &cancel)?;
        let state = state_of(&[&tips, &emails.join(","), &logins.join(",")]);
        if self.store.counted_state(project)?.as_deref() == Some(&state) {
            return Ok(false);
        }
        let days = if tips.is_empty() {
            BTreeMap::new()
        } else {
            self.deps
                .git
                .activity(project, KEPT, (emails, &logins), &cancel)?
        };
        self.store.keep_commits(project, &state, &days)?;
        Ok(true)
    }

    /// A commit was made: its project is counted again.
    fn recount(&self, project: &str) {
        let emails = {
            let counted = self.shared.counted.lock().unwrap_or_else(PoisonError::into_inner);
            counted.as_ref().map(|(_, emails)| emails.clone())
        };
        // Never counted yet: the first count will do it.
        let Some(emails) = emails.filter(|_| self.wants(Topic::Commits)) else {
            return;
        };
        match self.count_one(project, &emails) {
            Ok(true) => self.changed(),
            Ok(false) => {}
            Err(e) => tracing::debug!(error = %e, "commits not counted"),
        }
    }

    /// Counts the commits from time to time, and after each one made here.
    pub fn start_background(&self, scheduler: &Scheduler) {
        let this = self.clone();
        scheduler.add(
            Task::new(
                "stats.commits",
                || COUNT_EVERY,
                move |_| {
                    let old = crate::tasks::today().0 - i64::from(KEPT);
                    this.store.purge(old)?;
                    this.count_commits(false)
                },
            )
            .first_delay(COUNT_FIRST),
        );
        let events = self
            .deps
            .bus
            .subscribe(nexora_core::events::names(&[COMMIT_CREATED]), 64);
        let this = self.clone();
        let spawned = std::thread::Builder::new().name("stats".into()).spawn(move || {
            loop {
                match events.recv_timeout(Duration::from_millis(500)) {
                    Ok(event) => {
                        if let Some(commit) = event.payload::<CommitCreated>() {
                            this.recount(&commit.project_id);
                        }
                    }
                    Err(_) if events.is_ended() => break,
                    Err(_) => {}
                }
            }
        });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "cannot follow the commits");
        }
    }

    /// The user opened a terminal.
    pub fn terminal_opened(&self) {
        if !self.wants(Topic::Terminals) {
            return;
        }
        if let Err(e) = self.store.terminal_opened(crate::tasks::today().0) {
            tracing::warn!(error = %e, "cannot count a terminal");
        }
    }

    /// The user typed or pointed at something while `project` was shown.
    /// Whether [`Stats::keep_time`] has something to write.
    #[must_use]
    pub fn touched(&self, project: &str) -> bool {
        if project.is_empty() || !self.wants(Topic::Time) {
            return false;
        }
        let now = now_millis();
        let mut tracker = self.shared.tracker.lock().unwrap_or_else(PoisonError::into_inner);
        let (_, last, at) = &mut *tracker;
        // A clock put back does not stop the count.
        if last == project && (0..TOUCH_EVERY).contains(&(now - *at)) {
            return false;
        }
        *last = project.to_string();
        *at = now;
        true
    }

    /// Writes the time spent on `project` until now.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn keep_time(&self, project: &str) -> Result<(), AppError> {
        let mut tracker = self.shared.tracker.lock().unwrap_or_else(PoisonError::into_inner);
        // Turned off meanwhile: nothing more is written.
        if !self.wants(Topic::Time) {
            return Ok(());
        }
        let session = tracker.0.touch(project, now_millis());
        self.store.keep_usage(&session)
    }

    /// Forgets what was counted for `topic`.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn forget(&self, topic: Topic) -> Result<(), AppError> {
        forget(&self.store, &self.shared, &self.deps.bus, topic)
    }

    /// What the application, its terminals and the programs it started
    /// use, measured by `sampler`.
    ///
    /// # Errors
    ///
    /// `INTERNAL` if the processes cannot be listed.
    pub fn resources(&self, sampler: &mut Sampler) -> Result<Vec<Use>, AppError> {
        let terminals: Vec<Root> = self
            .deps
            .terminals
            .list()
            .iter()
            .filter(|s| s.exit_code().is_none())
            .map(|s| Root {
                pid: s.pid(),
                name: s.title(),
            })
            .collect();
        sampler.sample(std::process::id(), &terminals)
    }

    /// The programs that listen to a port, with the project of each one.
    ///
    /// # Errors
    ///
    /// `INTERNAL` if the ports or the processes cannot be listed, database
    /// errors.
    pub fn servers(&self) -> Result<Vec<Server>, AppError> {
        let projects = self.deps.projects.catalogue()?;
        let places: Vec<Place> = projects
            .into_iter()
            .map(|p| Place {
                project: if p.display_name.is_empty() {
                    p.name
                } else {
                    p.display_name
                },
                path: p.path,
            })
            .collect();
        let shells: Vec<Shell> = self
            .deps
            .terminals
            .list()
            .iter()
            .filter(|s| s.exit_code().is_none())
            .map(|s| Shell {
                pid: s.pid(),
                name: s.title(),
                folder: s.folder().to_string_lossy().into_owned(),
            })
            .collect();
        nexora_monitoring::servers::find(std::process::id(), &places, &shells)
    }

    /// Ends the server `pid` that started at `started`.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` (it ended), `PERMISSION_DENIED`.
    pub fn stop_server(&self, pid: u32, started: u64) -> Result<(), AppError> {
        // Only what is listed: never another process.
        if !self
            .servers()?
            .iter()
            .any(|s| s.pid == pid && s.started == Some(started))
        {
            return Err(AppError::new(ErrorCode::NotFound));
        }
        nexora_platform::procs::stop(pid, started)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_csv_value_is_never_a_formula() {
        assert_eq!(csv("demo"), "demo");
        assert_eq!(csv("a,\"b\""), "\"a,\"\"b\"\"\"");
        assert_eq!(csv("=HYPERLINK(1)"), "'=HYPERLINK(1)");
        assert_eq!(csv("@x;y"), "\"'@x;y\"");
    }

    #[test]
    fn a_report_is_written_as_csv() {
        let report = Report {
            inventory: Inventory {
                projects: 2,
                languages: vec![("Rust".into(), 2)],
                ..Inventory::default()
            },
            commits: Some(CommitStats {
                days: BTreeMap::from([(0, 3)]),
                projects: vec![Counted {
                    id: "1".into(),
                    title: "a, b".into(),
                    value: 3,
                }],
            }),
            time: Some(vec![Counted {
                id: "1".into(),
                title: "a, b".into(),
                value: 120_000,
            }]),
            ..Report::default()
        };
        let text = report.csv();
        for line in [
            "inventory,projects,2",
            "language,Rust,2",
            "commits_by_day,1970-01-01,3",
            "commits_by_project,\"a, b\",3",
            "minutes_by_project,\"a, b\",2",
        ] {
            assert!(text.contains(&format!("{line}\r\n")), "{line}: {text}");
        }
    }
}
