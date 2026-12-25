//! One scan: plan, parallel walk of the volumes, merge into the catalogue,
//! progress and completion events.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, ErrorCode, Id};
use nexora_db::DbResultExt;
use nexora_db::queries::discovery as q;
use tracing::{debug, error, info};

use crate::events::{
    COMPLETED, Completed, FAILED, Failed, PROGRESS, Progress, ROOT_COMPLETED, RootCompleted, RootProgress,
    RootState, STARTED, Started,
};
use crate::exclusions::Matcher;
use crate::leaves::Leaves;
use crate::plan::{PlanInput, Root, VolumeState, build_plan};
use crate::reconcile::Reconciler;
use crate::service::Service;
use crate::types::{Candidate, Counters, Mode, Options, Totals};
use crate::walker::Walker;

/// How often a running scan publishes its progress.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);
/// Candidates waiting to be written.
const FOUND_BUFFER: usize = 256;

/// Blocks while the scan is paused; an error once it is cancelled.
pub type Gate<'a> = &'a (dyn Fn() -> Result<(), AppError> + Sync);

/// The live state of a scan.
#[derive(Debug)]
pub(crate) struct RunState {
    id: String,
    mode: Mode,
    started: SystemTime,
    roots: Vec<RootRun>,
}

#[derive(Debug)]
struct RootRun {
    root: Root,
    stats: Counters,
    state: Mutex<RootState>,
    /// Unix milliseconds, 0 before the walk.
    started: AtomicI64,
}

impl RootRun {
    fn state(&self) -> RootState {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set_state(&self, state: RootState) {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner) = state;
    }
}

impl RunState {
    #[allow(clippy::cast_precision_loss, reason = "a rate for display")]
    fn progress(&self, now: SystemTime) -> Progress {
        let now_ms = unix_millis(now);
        let mut totals = Totals::default();
        let roots = self
            .roots
            .iter()
            .map(|r| {
                let state = r.state();
                let snapshot = r.stats.snapshot();
                totals.add(snapshot);
                let start = r.started.load(Ordering::Relaxed);
                let seconds = (now_ms - start) as f64 / 1000.0;
                RootProgress {
                    path: r.root.path.clone(),
                    state,
                    totals: snapshot,
                    current: if state == RootState::Running {
                        r.stats.current()
                    } else {
                        String::new()
                    },
                    per_second: if start > 0 && state != RootState::Pending && seconds > 0.0 {
                        snapshot.visited as f64 / seconds
                    } else {
                        0.0
                    },
                }
            })
            .collect();
        Progress {
            run_id: self.id.clone(),
            mode: self.mode,
            started_at: unix_millis(self.started),
            elapsed_ms: now_ms - unix_millis(self.started),
            roots,
            totals,
        }
    }

    fn totals(&self) -> Totals {
        let mut totals = Totals::default();
        for r in &self.roots {
            totals.add(r.stats.snapshot());
        }
        totals
    }
}

/// Clears the running flag and the live state when a scan ends.
struct Running<'a>(&'a Service);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        *self.0.current.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.0.running.store(false, Ordering::Release);
    }
}

impl Service {
    /// The progress of the running scan, if any.
    #[must_use]
    pub fn status(&self) -> Option<Progress> {
        let run = self
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        run.map(|r| r.progress(self.cfg.clock.now()))
    }

    /// Whether a scan is running.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    /// Performs a scan. `gate` is called regularly by the workers: it
    /// blocks while the scan is paused and returns an error once it is
    /// cancelled; a cancelled scan keeps what it found. `report` receives
    /// the number of folders listed so far.
    ///
    /// # Errors
    ///
    /// `DISCOVERY_ALREADY_RUNNING`, `DISCOVERY_NO_ROOTS`, database errors.
    #[allow(clippy::too_many_lines, reason = "the steps of one scan, in order")]
    pub fn run(
        &self,
        options: &Options,
        gate: Gate<'_>,
        report: Option<&(dyn Fn(i64) + Sync)>,
    ) -> Result<Completed, AppError> {
        if self
            .running
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(AppError::new(ErrorCode::DiscoveryAlreadyRunning));
        }
        let _running = Running(self);

        let volumes = self.volumes()?;
        let rules = self.rules(&volumes)?;
        let matcher = Matcher::new(&rules);
        let mut options = options.clone();
        let selected: Vec<String> = if let Some(dev) = &self.cfg.dev_roots {
            options.mode = Mode::SelectedRoots;
            std::env::split_paths(dev)
                .map(|p| p.display().to_string())
                .collect()
        } else {
            match options.mode {
                Mode::Targeted => options.targets.clone(),
                Mode::SelectedRoots => self
                    .roots()?
                    .into_iter()
                    .filter(|r| r.enabled == 1)
                    .map(|r| r.path)
                    .collect(),
                Mode::FullComputer => Vec::new(),
            }
        };
        let plan = build_plan(&PlanInput {
            options: &options,
            volumes: &volumes,
            selected: &selected,
            profile: &self.cfg.home,
            matcher: &matcher,
        })?;
        // Every walker skips the folders walked as other roots.
        let skip: Vec<String> = plan
            .roots
            .iter()
            .flat_map(|r| r.skip.iter().cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let run = Arc::new(RunState {
            id: Id::new().to_string(),
            mode: plan.mode,
            started: self.cfg.clock.now(),
            roots: plan
                .roots
                .iter()
                .map(|r| RootRun {
                    root: r.clone(),
                    stats: Counters::default(),
                    state: Mutex::new(RootState::Pending),
                    started: AtomicI64::new(0),
                })
                .collect(),
        });
        self.start_run(&run, &volumes)?;
        *self.current.lock().unwrap_or_else(PoisonError::into_inner) = Some(run.clone());

        let ignored = match self.cfg.db.read(|conn| q::list_ignored_path_keys(conn).db()) {
            Ok(keys) => keys,
            Err(e) => return Err(self.fail(&run, e)),
        };
        let mut reconciler = Reconciler::new(
            self.cfg.db.clone(),
            self.cfg.bus.clone(),
            self.cfg.clock.clone(),
            run.id.clone(),
            nexora_projects::Source::Discovered.as_str(),
        );
        reconciler.ignored = ignored.into_iter().collect();
        let cancelled = match self.execute(
            &run,
            &options,
            &matcher,
            &skip,
            &format!("{rules:?}"),
            gate,
            report,
            &mut reconciler,
        ) {
            Ok(cancelled) => cancelled,
            Err(e) => return Err(self.fail(&run, e)),
        };
        let completed: Vec<Root> = run
            .roots
            .iter()
            .filter(|r| r.state() == RootState::Done)
            .map(|r| r.root.clone())
            .collect();
        let missing = match reconciler.mark_missing(&completed) {
            Ok(missing) => missing,
            Err(e) => return Err(self.fail(&run, e)),
        };
        let totals = run.totals();
        let status = if cancelled { "cancelled" } else { "completed" };
        self.finish_run(&run, status, totals, None)?;
        let duration = self
            .cfg
            .clock
            .now()
            .duration_since(run.started)
            .unwrap_or_default();
        let done = Completed {
            run_id: run.id.clone(),
            totals,
            new: reconciler.added,
            missing: i64::try_from(missing.len()).unwrap_or(i64::MAX),
            duration_ms: i64::try_from(duration.as_millis()).unwrap_or(i64::MAX),
            cancelled,
        };
        self.cfg.bus.publish(COMPLETED, done.clone());
        info!(
            status,
            duration_ms = done.duration_ms,
            visited = totals.visited,
            pruned = totals.pruned,
            denied = totals.denied,
            repos = totals.repos,
            github = totals.github,
            projects = totals.projects,
            new = done.new,
            "scan finished"
        );
        Ok(done)
    }

    /// Records the run and marks the projects of absent volumes.
    fn start_run(&self, run: &RunState, volumes: &[VolumeState]) -> Result<(), AppError> {
        let now = self.now();
        self.cfg.db.write(|tx| {
            q::insert_run(
                tx,
                &q::InsertRunParams {
                    id: run.id.clone(),
                    mode: run.mode.as_str().to_string(),
                    started_at: unix_millis(run.started),
                },
            )
            .db()?;
            for v in volumes.iter().filter(|v| !v.present) {
                q::mark_volume_projects_unavailable(
                    tx,
                    &q::MarkVolumeProjectsUnavailableParams {
                        updated_at: now,
                        volume_id: Some(v.id.clone()),
                    },
                )
                .db()?;
            }
            Ok(())
        })?;
        let roots: Vec<String> = run.roots.iter().map(|r| r.root.path.clone()).collect();
        info!(mode = run.mode.as_str(), roots = roots.len(), "scan started");
        self.cfg.bus.publish(
            STARTED,
            Started {
                run_id: run.id.clone(),
                mode: run.mode,
                roots,
            },
        );
        Ok(())
    }

    /// Walks the roots: volumes in parallel, the roots of one volume one
    /// after the other. Returns whether the scan was cancelled.
    #[allow(clippy::too_many_arguments, reason = "the parts of one scan")]
    fn execute(
        &self,
        run: &Arc<RunState>,
        options: &Options,
        matcher: &Matcher,
        skip: &[String],
        depends_on: &str,
        gate: Gate<'_>,
        report: Option<&(dyn Fn(i64) + Sync)>,
        reconciler: &mut Reconciler,
    ) -> Result<bool, AppError> {
        // Set when writing fails: the walk stops.
        let failed = AtomicBool::new(false);
        let cancelled = AtomicBool::new(false);
        let walk_gate = || {
            if failed.load(Ordering::Relaxed) {
                return Err(AppError::new(ErrorCode::Cancelled));
            }
            gate().inspect_err(|_| cancelled.store(true, Ordering::Relaxed))
        };
        let mut groups: Vec<Vec<&RootRun>> = Vec::new();
        let mut group_of: HashMap<String, usize> = HashMap::new();
        for r in &run.roots {
            let key = if r.root.volume_id.is_empty() {
                format!("path:{}", r.root.path)
            } else {
                r.root.volume_id.clone()
            };
            let index = *group_of.entry(key).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[index].push(r);
        }
        let (found, input) = mpsc::sync_channel::<Candidate>(FOUND_BUFFER);
        let (stop_progress, progress_stopped) = mpsc::channel::<()>();
        let result = std::thread::scope(|scope| {
            let failed = &failed;
            let writer = scope.spawn(move || {
                let result = reconciler.consume(&input);
                if result.is_err() {
                    failed.store(true, Ordering::Relaxed);
                }
                result
            });
            scope.spawn(move || {
                while let Err(mpsc::RecvTimeoutError::Timeout) =
                    progress_stopped.recv_timeout(PROGRESS_INTERVAL)
                {
                    let p = run.progress(self.cfg.clock.now());
                    if let Some(report) = report {
                        report(p.totals.visited);
                    }
                    self.cfg.bus.publish(PROGRESS, p);
                }
            });
            let walkers: Vec<_> = groups
                .iter()
                .map(|group| {
                    let found = found.clone();
                    let walk_gate = &walk_gate;
                    scope.spawn(move || {
                        let emit = move |c: Candidate| {
                            let _ = found.send(c);
                        };
                        for r in group {
                            self.walk_root(run, r, options, matcher, skip, depends_on, walk_gate, &emit);
                        }
                    })
                })
                .collect();
            drop(found);
            for w in walkers {
                let _ = w.join();
            }
            let result = writer
                .join()
                .unwrap_or_else(|_| Err(AppError::new(ErrorCode::Internal)));
            let _ = stop_progress.send(());
            result
        });
        self.cfg.bus.publish(PROGRESS, run.progress(self.cfg.clock.now()));
        result.map(|()| cancelled.load(Ordering::Relaxed))
    }

    #[allow(clippy::too_many_arguments, reason = "the parts of one scan")]
    fn walk_root(
        &self,
        run: &RunState,
        r: &RootRun,
        options: &Options,
        matcher: &Matcher,
        skip: &[String],
        depends_on: &str,
        gate: &(dyn Fn() -> Result<(), AppError> + Sync),
        emit: &(dyn Fn(Candidate) + Sync),
    ) {
        if gate().is_err() {
            r.set_state(RootState::Cancelled);
            return;
        }
        r.set_state(RootState::Running);
        r.started.store(self.now(), Ordering::Relaxed);
        let mut root = r.root.clone();
        root.skip = skip.to_vec();
        let leaves = self.leaves(&root, options, depends_on);
        let mut walker = Walker::new(options, matcher, &root, &r.stats, emit, gate);
        walker.leaves = leaves.as_ref();
        let state = if walker.walk().is_err() {
            RootState::Cancelled
        } else if walker.lost.load(Ordering::Relaxed) {
            info!(root = %r.root.path, "drive lost during the scan");
            RootState::Unavailable
        } else {
            RootState::Done
        };
        r.set_state(state);
        if state == RootState::Done
            && let Some(Err(e)) = leaves.map(Leaves::save)
        {
            debug!(error = %e, "unchanged folders not kept");
        }
        let samples = r.stats.error_samples();
        if !samples.is_empty() {
            debug!(root = %r.root.path, sample = ?samples, "folders not read");
        }
        let path = Path::new(&r.root.path);
        let whole_volume =
            r.root.skip.is_empty() && (path.parent().is_none() || crate::wsl_distribution(path).is_some());
        if state == RootState::Done && !r.root.volume_id.is_empty() && whole_volume {
            let now = self.now();
            let _ = self.cfg.db.write(|tx| {
                q::set_volume_scanned(
                    tx,
                    &q::SetVolumeScannedParams {
                        last_scanned_at: Some(now),
                        id: r.root.volume_id.clone(),
                    },
                )
                .db()
            });
        }
        self.cfg.bus.publish(
            ROOT_COMPLETED,
            RootCompleted {
                run_id: run.id.clone(),
                path: r.root.path.clone(),
                totals: r.stats.snapshot(),
                cancelled: state == RootState::Cancelled,
            },
        );
    }

    /// The folders of `root` that need not be listed again.
    fn leaves(&self, root: &Root, options: &Options, rules: &str) -> Option<Leaves> {
        // Links are followed once each: which one is met first may change.
        let cache = self
            .cfg
            .cache
            .as_ref()
            .filter(|_| root.times && !options.follow_symlinks)?;
        let depends_on = format!(
            "{} {:?} {rules} {:?}",
            root.volume_id,
            root.skip,
            Options {
                reuse_leaves: false,
                ..options.clone()
            }
        );
        Some(Leaves::open(
            cache,
            &root.path,
            &depends_on,
            options.reuse_leaves,
            self.cfg.clock.now(),
        ))
    }

    fn finish_run(
        &self,
        run: &RunState,
        status: &str,
        totals: Totals,
        code: Option<ErrorCode>,
    ) -> Result<(), AppError> {
        let now = self.now();
        self.cfg.db.write(|tx| {
            q::finish_run(
                tx,
                &q::FinishRunParams {
                    status: status.to_string(),
                    finished_at: Some(now),
                    dirs_visited: totals.visited,
                    dirs_pruned: totals.pruned,
                    access_denied: totals.denied,
                    repos_found: totals.repos,
                    github_found: totals.github,
                    projects_found: totals.projects,
                    error_code: code.map(|c| c.as_str().to_string()),
                    id: run.id.clone(),
                },
            )
            .db()
        })
    }

    fn fail(&self, run: &RunState, e: AppError) -> AppError {
        let code = e.code();
        if let Err(finish) = self.finish_run(run, "failed", run.totals(), Some(code)) {
            error!(error = %finish, "cannot record failed scan");
        }
        self.cfg.bus.publish(
            FAILED,
            Failed {
                run_id: run.id.clone(),
                code,
            },
        );
        error!(error = %e, "scan failed");
        e
    }
}
