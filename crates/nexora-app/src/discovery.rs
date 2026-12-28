//! Discovery in the application: scans run as background jobs with the
//! settings of the user, regulated (paused on battery, slowed down on a
//! busy computer), and the periodic work (verification of the known
//! projects, languages, watch of the repositories, scheduled scan).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use nexora_core::{AppError, Bus, ErrorCode, Id, pathguard};
use nexora_discovery::events::{Progress, REPOSITORY_CHANGED, RepositoryChanged};
use nexora_discovery::{Mode, Moved, Options, Service, Watcher};
use nexora_jobs::{Info, Manager, PRIORITY_HIGH, PRIORITY_LOW, Scheduler, Spec, State, Task};
use nexora_platform::power::{Activity, CpuSampler, current_activity};
use nexora_settings::{Registry, definitions as keys};

/// The kind of the background job of a scan.
pub const JOB_KIND: &str = "discovery.scan";

/// The kind of the background job of a move.
pub const MOVE_KIND: &str = "projects.move";

/// What became of the projects to move.
#[derive(Debug, Default)]
pub struct MoveReport {
    /// Projects moved.
    pub moved: usize,
    /// Of these, how many originals are still on their drive.
    pub left: usize,
    /// The first error.
    pub error: Option<AppError>,
}

/// Where a move is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MoveStep {
    /// The folder being moved.
    pub name: String,
    /// Its place among the folders to move, from 1.
    pub index: usize,
    /// Folders to move.
    pub count: usize,
    /// Bytes copied.
    pub done: u64,
    /// Bytes to copy; 0 before they are counted, and on the same drive.
    pub total: u64,
}

/// The step of a running move, read by the window while it runs.
#[derive(Clone, Debug, Default)]
pub struct MoveProgress(Arc<Mutex<MoveStep>>);

impl MoveProgress {
    /// Where the move is.
    #[must_use]
    pub fn step(&self) -> MoveStep {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn update(&self, change: impl FnOnce(&mut MoveStep)) {
        change(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

/// Inactivity needed by a scheduled scan.
const RESCAN_IDLE: Duration = Duration::from_mins(5);
/// A busy computer: the user acted recently and the processors are loaded.
const BUSY_IDLE: Duration = Duration::from_secs(30);
const BUSY_LOAD: f64 = 0.7;
/// How often the running scan is regulated.
const REGULATE_INTERVAL: Duration = Duration::from_secs(30);
/// How often the list of watched repositories is refreshed.
const WATCH_SYNC_INTERVAL: Duration = Duration::from_mins(1);
/// The wait before the first verification after startup.
const VERIFY_DELAY: Duration = Duration::from_secs(30);
/// On a busy computer, each folder waits this long.
const BUSY_PAUSE: Duration = Duration::from_millis(2);
/// Pace of the detection of languages.
const LANGUAGE_INTERVAL: Duration = Duration::from_mins(5);
const LANGUAGE_FIRST: Duration = Duration::from_mins(1);
const LANGUAGE_BATCH: i64 = 100;

/// Whether a scheduled scan may start now.
fn rescan_ready(activity: Activity, need_idle: bool, need_power: bool, scanning: bool) -> bool {
    if scanning || (need_idle && activity.idle < RESCAN_IDLE) {
        return false;
    }
    !need_power || !activity.on_battery()
}

/// What a running scan should do: stop until mains power is back (`pause`),
/// or slow down (`slow`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Regulation {
    pause: bool,
    slow: bool,
}

fn regulation(activity: Activity, load: f64, pause_on_battery: bool, throttle: bool) -> Regulation {
    Regulation {
        pause: pause_on_battery && activity.on_battery(),
        slow: throttle && activity.idle < BUSY_IDLE && load >= BUSY_LOAD,
    }
}

/// Discovery for the interface and the periodic work.
pub struct Discovery {
    service: Arc<Service>,
    jobs: Manager,
    settings: Arc<Registry>,
    bus: Bus,
    /// The job of the last scan submitted.
    job: Mutex<Option<Id>>,
    /// The scan is one the user waits for: asked for, or the very first.
    awaited: AtomicBool,
    /// Set while the computer is busy: each folder waits a little.
    slow: Arc<AtomicBool>,
    /// The scan paused because of the battery.
    auto_paused: Mutex<Option<Id>>,
    cpu: Mutex<CpuSampler>,
    watcher: Mutex<Option<Watcher>>,
    /// The folders being moved: watching them would keep them in place.
    moving: Mutex<Vec<PathBuf>>,
    /// Reads the power source and the inactivity; replaced in tests.
    activity: Box<dyn Fn() -> Activity + Send + Sync>,
}

impl std::fmt::Debug for Discovery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Discovery").finish_non_exhaustive()
    }
}

impl Discovery {
    /// Discovery over `service`.
    #[must_use]
    pub fn new(service: Arc<Service>, jobs: Manager, settings: Arc<Registry>, bus: Bus) -> Self {
        Self {
            service,
            jobs,
            settings,
            bus,
            job: Mutex::new(None),
            awaited: AtomicBool::new(false),
            slow: Arc::new(AtomicBool::new(false)),
            auto_paused: Mutex::new(None),
            cpu: Mutex::new(CpuSampler::default()),
            watcher: Mutex::new(None),
            moving: Mutex::new(Vec::new()),
            activity: Box::new(current_activity),
        }
    }

    /// The discovery service.
    #[must_use]
    pub fn service(&self) -> &Arc<Service> {
        &self.service
    }

    /// The scan options from the settings.
    fn options(&self) -> Options {
        let s = &self.settings;
        let int = |key| usize::try_from(s.int(key)).unwrap_or(0);
        Options {
            mode: Mode::parse(&s.string(keys::DISCOVERY_MODE)).unwrap_or_default(),
            // NEXORA lists the GitHub repositories of the computer only.
            github_only: true,
            nested_repositories: s.bool(keys::DISCOVERY_NESTED),
            follow_symlinks: s.bool(keys::DISCOVERY_FOLLOW_LINKS),
            include_bare: s.bool(keys::DISCOVERY_BARE),
            concurrency: int(keys::DISCOVERY_CONCURRENCY),
            max_depth: int(keys::DISCOVERY_MAX_DEPTH),
            submodules_as_projects: s.bool(keys::DISCOVERY_SUBMODULES),
            ..Options::default()
        }
    }

    /// Runs a scan of every folder in the background with the current
    /// settings and returns the id of its job. A scan that runs behind the
    /// scenes is shown from now on instead.
    ///
    /// # Errors
    ///
    /// `DISCOVERY_ALREADY_RUNNING`.
    pub fn start(&self) -> Result<Id, AppError> {
        if !self.awaited.load(Ordering::Relaxed)
            && let Some(job) = self.active_job()
        {
            self.awaited.store(true, Ordering::Relaxed);
            return Ok(job.id);
        }
        let id = self.submit(self.options(), "computer".to_string())?;
        self.awaited.store(true, Ordering::Relaxed);
        Ok(id)
    }

    /// The same without the folders known to hold nothing new: the scans
    /// nobody asked for.
    ///
    /// # Errors
    ///
    /// `DISCOVERY_ALREADY_RUNNING`.
    pub fn start_quick(&self) -> Result<Id, AppError> {
        let mut options = self.options();
        options.reuse_leaves = true;
        let first = self.service.runs(1).is_ok_and(|runs| runs.is_empty());
        let id = self.submit(options, "computer".to_string())?;
        self.awaited.store(first, Ordering::Relaxed);
        Ok(id)
    }

    /// Searches one drive or folder now (after copying projects to it, for
    /// example), with the other settings of the search.
    ///
    /// # Errors
    ///
    /// `PATH_NOT_FOUND`, the errors of `pathguard::clean`,
    /// `DISCOVERY_ALREADY_RUNNING`.
    pub fn scan_folder(&self, path: &str) -> Result<Id, AppError> {
        let clean = pathguard::clean(path)?;
        if !std::fs::metadata(&clean).is_ok_and(|m| m.is_dir()) {
            return Err(AppError::new(ErrorCode::PathNotFound).param("path", clean.display().to_string()));
        }
        let target = clean.display().to_string();
        let mut options = self.options();
        options.mode = Mode::Targeted;
        options.targets = vec![target.clone()];
        let id = self.submit(options, target)?;
        self.awaited.store(true, Ordering::Relaxed);
        Ok(id)
    }

    fn submit(&self, options: Options, target: String) -> Result<Id, AppError> {
        let service = self.service.clone();
        let slow = self.slow.clone();
        let id = self
            .jobs
            .submit(Spec::new(JOB_KIND, target, PRIORITY_LOW, move |job| {
                let gate = || {
                    if slow.load(Ordering::Relaxed) {
                        std::thread::sleep(BUSY_PAUSE);
                    }
                    job.checkpoint()
                };
                let report = |visited: i64| job.progress(visited, 0, "", "");
                service.run(&options, &gate, Some(&report)).map(|_| ())
            }))
            .map_err(|e| {
                if e.code() == ErrorCode::JobAlreadyRunning {
                    AppError::new(ErrorCode::DiscoveryAlreadyRunning).with_cause(e)
                } else {
                    e
                }
            })?;
        *self.job.lock().unwrap_or_else(PoisonError::into_inner) = Some(id.clone());
        Ok(id)
    }

    /// The job of the running scan, if any.
    #[must_use]
    pub fn active_job(&self) -> Option<Info> {
        let id = self.job.lock().unwrap_or_else(PoisonError::into_inner).clone()?;
        self.jobs
            .list()
            .into_iter()
            .find(|j| j.id == id && matches!(j.state, State::Queued | State::Running | State::Paused))
    }

    /// The progress of the running scan, if any.
    #[must_use]
    pub fn progress(&self) -> Option<Progress> {
        self.service.status()
    }

    /// Whether a scan runs or waits.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.service.is_running() || self.active_job().is_some()
    }

    /// Whether a scan the user waits for runs: the others are not shown,
    /// the projects known are already there.
    #[must_use]
    pub fn is_awaited(&self) -> bool {
        self.awaited.load(Ordering::Relaxed) && self.is_running()
    }

    fn control(&self, action: impl FnOnce(&Id) -> Result<(), AppError>) -> Result<(), AppError> {
        let job = self
            .active_job()
            .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
        action(&job.id)
    }

    /// Suspends the running scan.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` when no scan runs.
    pub fn pause(&self) -> Result<(), AppError> {
        self.control(|id| self.jobs.pause(id))
    }

    /// Restarts a paused scan.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` when no scan runs.
    pub fn resume(&self) -> Result<(), AppError> {
        self.control(|id| self.jobs.resume(id))
    }

    /// Stops the running scan; what was found is kept.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` when no scan runs.
    pub fn cancel(&self) -> Result<(), AppError> {
        self.control(|id| self.jobs.cancel(id))
    }

    /// Pauses the running scan on battery (and resumes it on mains power),
    /// and slows it down while the computer is busy.
    pub fn regulate(&self) {
        let load = self.cpu.lock().unwrap_or_else(PoisonError::into_inner).sample();
        let reg = regulation(
            (self.activity)(),
            load,
            self.settings.bool(keys::DISCOVERY_PAUSE_ON_BATTERY),
            self.settings.bool(keys::DISCOVERY_THROTTLE),
        );
        self.slow.store(reg.slow, Ordering::Relaxed);
        let job = self.active_job();
        let mut paused = self.auto_paused.lock().unwrap_or_else(PoisonError::into_inner);
        if reg.pause {
            if let Some(job) = job.filter(|j| j.state == State::Running)
                && self.jobs.pause(&job.id).is_ok()
            {
                *paused = Some(job.id);
                tracing::info!("scan paused on battery");
            }
        } else if let Some(id) = paused.take()
            && job.is_some_and(|j| j.id == id && j.state == State::Paused)
            && self.jobs.resume(&id).is_ok()
        {
            tracing::info!("scan resumed on mains power");
        }
    }

    /// Watches the favourite and recently opened repositories.
    pub(crate) fn sync_watch(&self) {
        let mut watcher = self.watcher.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(watcher) = watcher.as_mut() else {
            return;
        };
        match self
            .service
            .watch_targets(self.settings.int(keys::DISCOVERY_WATCH_LIMIT))
        {
            Ok(mut targets) => {
                let moving = self.moving.lock().unwrap_or_else(PoisonError::into_inner);
                targets.retain(|t| !moving.iter().any(|m| pathguard::within(m, Path::new(&t.path))));
                drop(moving);
                watcher.sync(&targets);
            }
            Err(e) => tracing::info!(error = %e, "cannot list the repositories to watch"),
        }
    }

    /// Folders watched.
    #[cfg(test)]
    pub(crate) fn watched(&self) -> usize {
        let watcher = self.watcher.lock().unwrap_or_else(PoisonError::into_inner);
        watcher.as_ref().map_or(0, Watcher::watched)
    }

    /// Moves the folders of projects into `parent` in a background job, one
    /// after the other: one that cannot move does not stop the others.
    /// `progress` follows the move.
    #[must_use]
    pub fn move_projects(
        self: &Arc<Self>,
        ids: &[String],
        parent: &Path,
        progress: &MoveProgress,
    ) -> MoveReport {
        let mut report = MoveReport::default();
        for (i, id) in ids.iter().enumerate() {
            progress.update(|step| {
                *step = MoveStep {
                    index: i + 1,
                    count: ids.len(),
                    ..MoveStep::default()
                };
            });
            match self.move_one(id, parent, progress) {
                Ok(moved) => {
                    report.moved += 1;
                    if moved.original_left {
                        report.left += 1;
                    }
                }
                Err(e) => {
                    let cancelled = e.code() == ErrorCode::Cancelled;
                    report.error.get_or_insert(e);
                    if cancelled {
                        break;
                    }
                }
            }
        }
        report
    }

    fn move_one(
        self: &Arc<Self>,
        id: &str,
        parent: &Path,
        progress: &MoveProgress,
    ) -> Result<Moved, AppError> {
        let folder = self.service.project_folder(id)?;
        let name = folder
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        progress.update(|step| step.name.clone_from(&name));
        let progress = progress.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let (this, id, parent) = (self.clone(), id.to_string(), parent.to_path_buf());
        self.jobs
            .submit(Spec::new(MOVE_KIND, name, PRIORITY_HIGH, move |job| {
                let moving = || this.moving.lock().unwrap_or_else(PoisonError::into_inner);
                moving().push(folder.clone());
                this.sync_watch();
                let result = this
                    .service
                    .move_project(&id, &parent, &|| job.checkpoint(), &|done, total| {
                        progress.update(|step| (step.done, step.total) = (done, total));
                        let units = |bytes| i64::try_from(bytes).unwrap_or(i64::MAX);
                        job.progress(units(done), units(total), "", "");
                    });
                moving().retain(|m| *m != folder);
                this.sync_watch();
                let _ = tx.send(result);
                Ok(())
            }))
            .and_then(|_| {
                rx.recv()
                    .unwrap_or_else(|_| Err(AppError::new(ErrorCode::Cancelled)))
            })
    }

    /// Starts the periodic work: verification, languages, watch of the
    /// repositories, scheduled scan and regulation. `scanning` tells that a
    /// scan was started at startup: the scheduled scan then waits for its
    /// full interval.
    pub fn start_background(self: &Arc<Self>, scheduler: &Scheduler, scanning: bool) {
        match Watcher::new(self.bus.clone(), nexora_discovery::WATCH_DEBOUNCE) {
            Ok(w) => *self.watcher.lock().unwrap_or_else(PoisonError::into_inner) = Some(w),
            Err(e) => tracing::warn!(error = %e, "cannot watch the repositories"),
        }
        self.follow_repository_changes();
        let settings = self.settings.clone();
        let minutes = move |key: &'static str| {
            let settings = settings.clone();
            move || Duration::from_mins(u64::try_from(settings.int(key)).unwrap_or(0))
        };
        let hours = {
            let settings = self.settings.clone();
            move || {
                Duration::from_hours(
                    u64::try_from(settings.int(keys::DISCOVERY_RESCAN_INTERVAL)).unwrap_or(0),
                )
            }
        };

        let (this, idle) = (self.clone(), self.clone());
        scheduler.add(
            Task::new(
                "discovery.verify",
                minutes(keys::DISCOVERY_VERIFY_INTERVAL),
                move |_| this.service.verify().map(|_| ()),
            )
            .first_delay(VERIFY_DELAY)
            // A scan already checks everything.
            .ready(move || !idle.is_running()),
        );
        let (this, idle) = (self.clone(), self.clone());
        scheduler.add(
            Task::new(
                "discovery.languages",
                || LANGUAGE_INTERVAL,
                move |cancel| {
                    this.service
                        .detect_languages(LANGUAGE_BATCH, &|| !cancel.is_cancelled())
                        .map(|_| ())
                },
            )
            .first_delay(LANGUAGE_FIRST)
            .ready(move || !idle.is_running()),
        );
        let this = self.clone();
        scheduler.add(Task::new(
            "discovery.watch",
            || WATCH_SYNC_INTERVAL,
            move |_| {
                this.sync_watch();
                Ok(())
            },
        ));
        let (this, ready) = (self.clone(), self.clone());
        let first = if scanning { hours() } else { Duration::ZERO };
        scheduler.add(
            Task::new("discovery.rescan", hours, move |_| this.start_quick().map(|_| ()))
                .first_delay(first)
                .ready(move || {
                    rescan_ready(
                        (ready.activity)(),
                        ready.settings.bool(keys::DISCOVERY_RESCAN_IDLE),
                        ready.settings.bool(keys::DISCOVERY_RESCAN_ON_POWER),
                        ready.is_running(),
                    )
                }),
        );
        let this = self.clone();
        scheduler.add(Task::new(
            "discovery.regulate",
            || REGULATE_INTERVAL,
            move |_| {
                this.regulate();
                Ok(())
            },
        ));
    }

    /// Detects a project again when one of its markers changed. (Reading
    /// the Git status again comes with the Git module.)
    fn follow_repository_changes(self: &Arc<Self>) {
        let events = self
            .bus
            .subscribe(Some(Box::new(|name| name == REPOSITORY_CHANGED)), 64);
        let service = self.service.clone();
        let spawned = std::thread::Builder::new()
            .name("discovery-changes".into())
            .spawn(move || {
                while let Some(event) = events.recv() {
                    let Some(change) = event.payload::<RepositoryChanged>() else {
                        continue;
                    };
                    if change.markers
                        && let Err(e) = service.verify_project(&change.project_id)
                    {
                        tracing::info!(error = %e, "cannot detect the project again");
                    }
                }
            });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "cannot follow the repository changes");
        }
    }

    /// Stops watching the repositories (at the end of the application).
    pub fn stop_background(&self) {
        if let Some(mut watcher) = self.watcher.lock().unwrap_or_else(PoisonError::into_inner).take() {
            watcher.close();
        }
    }
}

/// The folder of the user, scanned first.
#[must_use]
pub fn home_dir() -> String {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var(var).unwrap_or_default()
}

/// NEXORA's own folders, never scanned nor deleted.
#[must_use]
pub fn app_dirs(paths: &nexora_platform::paths::AppPaths) -> Vec<String> {
    [&paths.data, &paths.backups, &paths.logs, &paths.cache]
        .iter()
        .map(|p| Path::new(p).display().to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use nexora_platform::power::PowerSource;

    use super::*;

    fn activity(power: PowerSource, idle_secs: u64) -> Activity {
        Activity {
            power,
            idle: Duration::from_secs(idle_secs),
        }
    }

    #[test]
    fn a_scheduled_scan_waits_for_an_idle_computer_on_mains_power() {
        let idle = activity(PowerSource::Ac, 600);
        assert!(rescan_ready(idle, true, true, false));
        assert!(!rescan_ready(idle, true, true, true));
        assert!(!rescan_ready(activity(PowerSource::Ac, 10), true, true, false));
        assert!(rescan_ready(activity(PowerSource::Ac, 10), false, true, false));
        assert!(!rescan_ready(
            activity(PowerSource::Battery, 600),
            true,
            true,
            false
        ));
        assert!(rescan_ready(
            activity(PowerSource::Battery, 600),
            true,
            false,
            false
        ));
    }

    #[test]
    fn a_running_scan_pauses_on_battery_and_slows_down_when_busy() {
        let busy = activity(PowerSource::Ac, 5);
        assert_eq!(
            regulation(busy, 0.9, true, true),
            Regulation {
                pause: false,
                slow: true
            }
        );
        assert!(!regulation(busy, 0.9, true, false).slow);
        assert!(!regulation(busy, 0.2, true, true).slow);
        assert!(!regulation(activity(PowerSource::Ac, 60), 0.9, true, true).slow);
        assert!(regulation(activity(PowerSource::Battery, 60), 0.0, true, true).pause);
        assert!(!regulation(activity(PowerSource::Battery, 60), 0.0, false, true).pause);
    }

    #[test]
    fn a_folder_is_scanned_as_a_background_job() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("data").display().to_string();
        let getenv = |key: &str| (key == "NEXORA_DATA_DIR").then(|| root.clone());
        let services =
            crate::startup::start(nexora_platform::paths::AppPaths::resolve(getenv).unwrap()).unwrap();
        let discovery = &services.discovery;
        assert_eq!(discovery.pause().unwrap_err().code(), ErrorCode::NotFound);

        let code = dir.path().join("code").join("app");
        std::fs::create_dir_all(code.join(".git").join("objects")).unwrap();
        std::fs::write(code.join(".git").join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(
            code.join(".git").join("config"),
            "[remote \"origin\"]\n\turl = https://github.com/owner/app.git\n",
        )
        .unwrap();
        let absent = dir.path().join("absent").display().to_string();
        assert_eq!(
            discovery.scan_folder(&absent).unwrap_err().code(),
            ErrorCode::PathNotFound
        );
        discovery
            .scan_folder(&dir.path().join("code").display().to_string())
            .unwrap();
        // Reading the volumes of Windows waits while other tests query the
        // system: seconds, not a fraction, when the whole suite runs.
        let start = std::time::Instant::now();
        while discovery.is_running() && start.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!discovery.is_running() && !discovery.is_awaited());
        let runs = discovery.service().runs(5).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].status, "completed");
        assert_eq!(runs[0].github_found, 1);

        // A scan nobody asked for is not shown, until somebody asks.
        let quiet = discovery.start_quick().unwrap();
        assert!(!discovery.is_awaited());
        if let Ok(asked) = discovery.start()
            && asked == quiet
        {
            assert!(discovery.awaited.load(Ordering::Relaxed));
        }
        let _ = discovery.cancel();
        while discovery.is_running() && start.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
