//! The Git operations offered by the views: reads, changes announced on
//! the bus and followed by a fresh status, network commands run as visible
//! and cancellable background jobs, and the background work (status queue,
//! automatic fetch).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use nexora_core::clock::{unix_millis, utc_stamp};
use nexora_core::events::SETTINGS_CHANGED;
use nexora_core::{AppError, Bus, CancelToken, ErrorCode, EventName, Id, SystemClock};
use nexora_db::Db;
use nexora_discovery::events::{REPOSITORY_CHANGED, RepositoryChanged};
use nexora_git::{
    Branch, Commit, Diff, DiffOptions, DiffSide, EntryKind, FileDiff, Git, GitRemote, Identity, LineAction,
    LineAt, LogOptions, Operation, Priority, Progress, PullStrategy, PushOptions, Queue, Size, Stash,
    StashOptions, Status, Statuses, Version, Versions, Warning,
};
use nexora_jobs::{Manager, PRIORITY_HIGH, PRIORITY_LOW, PRIORITY_NORMAL, Scheduler, Spec, Task};
use nexora_projects::Repository;
use nexora_projects::repository::ActivityKind;
use nexora_settings::{Registry, SettingsChanged, definitions as keys};

use crate::assistant::Assistant;
use crate::folders::Folders;

/// A commit was recorded. Payload: [`CommitCreated`].
pub const COMMIT_CREATED: EventName = EventName::new("git.commitCreated");
/// A change ended, successfully or not. Payload: [`OperationCompleted`].
pub const OPERATION_COMPLETED: EventName = EventName::new("git.operationCompleted");

/// Payload of [`COMMIT_CREATED`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitCreated {
    /// The project.
    pub project_id: String,
    /// The new commit.
    pub hash: String,
    /// Its first line, 200 bytes at most.
    pub subject: String,
}

/// Payload of [`OPERATION_COMPLETED`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperationCompleted {
    /// The project.
    pub project_id: String,
    /// `stage`, `unstage`, `discard`, `commit`, `fetch`, `pull`, `push`,
    /// `switch`, `branch`, `stash` or `identity`.
    pub operation: &'static str,
    /// The error code when it failed.
    pub error: Option<ErrorCode>,
}

/// Kind of the job that reads the status of every repository.
pub const JOB_STATUS: &str = "git.status";
/// Most paths returned by [`GitService::details`].
pub const MAX_STATUS_ENTRIES: usize = 5000;
/// Most projects of one request (visible rows, fetch of a selection).
pub const MAX_REQUEST: usize = 500;
/// Most repositories fetched automatically.
const AUTO_FETCH_LIMIT: i64 = 50;
/// The size of a repository is counted again after this.
const SIZE_TTL: Duration = Duration::from_mins(10);
/// First automatic fetch after the start.
const AUTO_FETCH_FIRST: Duration = Duration::from_mins(2);
/// How often the automatic fetch checks its setting.
const AUTO_FETCH_CHECK: Duration = Duration::from_mins(1);
/// Quiet time awaited before reading the status of a project followed.
const FOLLOW_DEBOUNCE: Duration = Duration::from_millis(150);
/// How often a project whose folder tells nothing is read.
const FOLLOW_POLL: Duration = Duration::from_secs(4);
/// Git processes run at the same time.
const PROCESS_LIMIT: usize = 8;
/// Start of a stash made when leaving a branch with changes (never
/// changes, so the stashes stay recognisable).
pub const LEFT_CHANGES_PREFIX: &str = "NEXORA: changes left on ";

/// Whether git is usable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitInfo {
    /// Its version, when it was found and is recent enough.
    pub version: Option<Version>,
    /// Why it cannot be used.
    pub error: Option<ErrorCode>,
}

/// The result of a scoped thread; its panic goes on in the caller.
pub(crate) fn joined<T>(handle: std::thread::ScopedJoinHandle<'_, T>) -> T {
    handle
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// What the Git view shows besides the diff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Details {
    /// The status, [`MAX_STATUS_ENTRIES`] paths at most.
    pub status: Status,
    /// There were more paths.
    pub truncated: bool,
    /// Operation in progress.
    pub operation: Operation,
    /// Last fetch, Unix milliseconds.
    pub fetched_at: Option<i64>,
    /// Commit of `HEAD`.
    pub last_commit: Option<Commit>,
    /// Author of the next commits.
    pub identity: Identity,
    /// How they are signed.
    pub signing: nexora_git::Signing,
    /// Remotes.
    pub remotes: Vec<GitRemote>,
    /// The branch is listed in `git.protectedBranches`.
    pub protected: bool,
    /// Size of the repository.
    pub size: Size,
}

/// A commit and the files it changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitDetail {
    /// The commit.
    pub commit: Commit,
    /// Its files, compared with the first parent.
    pub files: Vec<FileDiff>,
    /// The patch was too large: some lines are missing.
    pub truncated: bool,
}

/// Extensions previewed as images. SVG is left out: it is a document.
const IMAGE_TYPES: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico"];

/// Whether `path` is previewed as an image.
#[must_use]
pub fn is_image(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, ext)| IMAGE_TYPES.contains(&ext.to_ascii_lowercase().as_str()))
}

/// The first line of a message, 200 bytes at most.
#[must_use]
pub fn subject_of(message: &str) -> String {
    let line = message.trim().lines().next().unwrap_or_default();
    let mut end = line.len().min(200);
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    line[..end].to_string()
}

/// The folder of the copies of one discard, such as
/// `20261217T120000Z-042` (UTC, then milliseconds).
#[must_use]
pub fn backup_folder(now: SystemTime) -> String {
    format!("{}-{:03}", utc_stamp(now), unix_millis(now).rem_euclid(1000))
}

fn check_project(id: &str) -> Result<(), AppError> {
    Id::parse(id).map(drop)
}

fn check_ids(ids: &[String]) -> Result<(), AppError> {
    if ids.is_empty() || ids.len() > MAX_REQUEST {
        return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "projectIds"));
    }
    ids.iter().try_for_each(|id| check_project(id))
}

/// The same error without its cause (kept in the logs of the first one).
fn copy(e: &AppError) -> AppError {
    e.params().iter().fold(AppError::new(e.code()), |copy, (k, v)| {
        copy.param(k.clone(), v.clone())
    })
}

struct Inner {
    git: Arc<Git>,
    statuses: Arc<Statuses>,
    queue: Arc<Queue>,
    jobs: Manager,
    bus: Bus,
    settings: Arc<Registry>,
    projects: Arc<Repository>,
    discovery: Arc<nexora_discovery::Service>,
    assistant: Assistant,
    discarded: PathBuf,
    folders: Folders,
    sizes: Mutex<HashMap<String, (Size, Instant)>>,
    background: Mutex<Option<(CancelToken, Vec<JoinHandle<()>>)>>,
    last_fetch: Mutex<Option<Instant>>,
    last_refresh: Mutex<Option<Duration>>,
    /// The projects followed ([`GitService::follow`]).
    followed: Mutex<HashMap<String, std::sync::Weak<Follow>>>,
}

/// A project whose status follows its files.
#[derive(Debug)]
pub struct Follow {
    _watcher: Option<nexora_files::Watcher>,
}

/// The Git operations. Clones share the same service. Every method blocks:
/// views call them from a background task.
#[derive(Clone)]
pub struct GitService {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for GitService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GitService").finish_non_exhaustive()
    }
}

/// What the service needs.
#[derive(Debug)]
pub struct Deps {
    /// The database.
    pub db: Arc<Db>,
    /// The event bus.
    pub bus: Bus,
    /// The settings.
    pub settings: Arc<Registry>,
    /// The background jobs.
    pub jobs: Manager,
    /// The catalogue (activity of the commits).
    pub projects: Arc<Repository>,
    /// Writes commit messages.
    pub assistant: Assistant,
    /// Discovery (remotes reported by git).
    pub discovery: Arc<nexora_discovery::Service>,
    /// Folder of the copies kept before a discard.
    pub discarded: PathBuf,
    /// The folders open in the editor without being projects.
    pub folders: Folders,
}

impl GitService {
    /// The service; git is the one of the `git.path` setting.
    #[must_use]
    pub fn new(deps: Deps) -> Self {
        let runner = Arc::new(nexora_process::Runner::new());
        runner.set_limit(nexora_git::PROCESS_CATEGORY, PROCESS_LIMIT);
        let git = Arc::new(Git::new(runner));
        git.set_program(&deps.settings.string(keys::GIT_PATH));
        let statuses = Arc::new(Statuses::new(
            git.clone(),
            deps.db,
            deps.bus.clone(),
            Arc::new(SystemClock),
        ));
        let queue = Arc::new(Queue::new(statuses.clone(), 0));
        Self {
            inner: Arc::new(Inner {
                git,
                statuses,
                queue,
                jobs: deps.jobs,
                bus: deps.bus,
                settings: deps.settings,
                projects: deps.projects,
                discovery: deps.discovery,
                assistant: deps.assistant,
                discarded: deps.discarded,
                folders: deps.folders,
                sizes: Mutex::new(HashMap::new()),
                background: Mutex::new(None),
                last_fetch: Mutex::new(None),
                last_refresh: Mutex::new(None),
                followed: Mutex::default(),
            }),
        }
    }

    pub(crate) fn git(&self) -> &Git {
        &self.inner.git
    }

    /// The folder of a project's repository. A folder open in the editor
    /// counts when it is itself the repository: what Git says of a part of
    /// one is told from its top.
    fn dir(&self, project_id: &str) -> Result<String, AppError> {
        check_project(project_id)?;
        if let Some(path) = self.inner.folders.path(project_id) {
            return if std::path::Path::new(&path).join(".git").exists() {
                Ok(path)
            } else {
                Err(AppError::new(ErrorCode::GitNotARepo))
            };
        }
        self.inner.statuses.dir(project_id)
    }

    /// Where git is asked about the files of a project: a folder open in the
    /// editor may be a part of a repository.
    fn files_dir(&self, project_id: &str) -> Result<String, AppError> {
        match self.inner.folders.path(project_id) {
            Some(path) => Ok(path),
            None => self.dir(project_id),
        }
    }

    /// Reads the status of a project's repository without announcing it nor
    /// saving it: for a view that reloads on [`nexora_git::STATUS_CHANGED`].
    pub(crate) fn peek_status(&self, project_id: &str) -> Result<Status, AppError> {
        let dir = self.dir(project_id)?;
        self.git().status(&dir, &CancelToken::new())
    }

    /// The files of a project's repository that git does not ignore.
    pub(crate) fn list_files(&self, project_id: &str, cancel: &CancelToken) -> Result<Vec<String>, AppError> {
        self.git().list_files(&self.files_dir(project_id)?, cancel)
    }

    /// Which of `paths` git ignores in a project's repository.
    pub(crate) fn ignored(&self, project_id: &str, paths: &[String]) -> Result<HashSet<String>, AppError> {
        self.git()
            .ignored(&self.files_dir(project_id)?, paths, &CancelToken::new())
    }

    /// The full path of a file of a project's repository.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID` (outside the repository), `NOT_FOUND`, `GIT_*`.
    pub fn file_path(&self, project_id: &str, path: &str) -> Result<PathBuf, AppError> {
        let dir = self.dir(project_id)?;
        let guard = nexora_core::pathguard::Guard::new(&[dir.as_str()])?;
        guard.join(std::path::Path::new(&dir), path)
    }

    /// Shows a file of a project in the Explorer, selected; a deleted file
    /// shows the folder it was in.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID`, `NOT_FOUND`, `GIT_*`, the errors of the shell.
    pub fn reveal_file(&self, project_id: &str, path: &str) -> Result<(), AppError> {
        let file = self.file_path(project_id, path)?;
        let dir = PathBuf::from(self.dir(project_id)?);
        let shown = file
            .ancestors()
            .find(|p| p.exists())
            .filter(|p| p.starts_with(&dir))
            .map_or(dir.clone(), std::path::Path::to_path_buf);
        nexora_platform::shell::reveal(&shown)
    }

    /// The commit a full reference points to in a project's repository;
    /// empty when it does not exist.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, `GIT_*`.
    pub(crate) fn head_of(&self, project_id: &str, reference: &str) -> Result<String, AppError> {
        let dir = self.dir(project_id)?;
        self.git().head_of(&dir, reference, &CancelToken::new())
    }

    /// The author of the next commits of a project.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, `GIT_*`.
    pub(crate) fn identity(&self, project_id: &str) -> Result<Identity, AppError> {
        let dir = self.dir(project_id)?;
        self.git().read_identity(&dir, &CancelToken::new())
    }

    /// The commits the local branches of a project point to.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, `GIT_*`.
    pub(crate) fn branch_tips(&self, project_id: &str, cancel: &CancelToken) -> Result<String, AppError> {
        self.git().branch_tips(&self.dir(project_id)?, cancel)
    }

    /// The commits of the user in a project, by day.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, `GIT_*`.
    pub(crate) fn activity(
        &self,
        project_id: &str,
        days: u32,
        mine: (&[String], &[String]),
        cancel: &CancelToken,
    ) -> Result<BTreeMap<i64, u64>, AppError> {
        self.git().activity(&self.dir(project_id)?, days, mine, cancel)
    }

    /// How long the last reading of every repository took.
    #[must_use]
    pub fn last_refresh(&self) -> Option<Duration> {
        *self
            .inner
            .last_refresh
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether git is installed and recent enough. Never fails.
    #[must_use]
    pub fn info(&self) -> GitInfo {
        match self.git().detect(&CancelToken::new()) {
            Ok(info) => GitInfo {
                version: Some(info.version),
                error: None,
            },
            Err(e) => GitInfo {
                version: None,
                error: Some(e.code()),
            },
        }
    }

    /// Reads the status of a project's repository now, saves its summary
    /// and returns it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, `GIT_*`.
    pub fn status(&self, project_id: &str) -> Result<Status, AppError> {
        check_project(project_id)?;
        self.inner.statuses.read(project_id, &CancelToken::new())
    }

    /// Reads what the Git view shows: status (read now, without announcing
    /// it: the view reloads on [`nexora_git::STATUS_CHANGED`]), operation
    /// in progress, last fetch, last commit, identity, remotes (saved when
    /// they changed), protection of the branch and size.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, `GIT_*`.
    pub fn details(&self, project_id: &str) -> Result<Details, AppError> {
        let dir = self.dir(project_id)?;
        let cancel = CancelToken::new();
        let git = self.git();
        // Each read is a process: side by side, they take the time of one.
        let (status, state, remotes, last_commit, identity, signing, size) = std::thread::scope(|s| {
            let state = s.spawn(|| git.read_state(&dir, &cancel));
            let remotes = s.spawn(|| git.remotes(&dir, &cancel).unwrap_or_default());
            let last = s.spawn(|| git.last_commit(&dir, &cancel).ok().flatten());
            let identity = s.spawn(|| git.read_identity(&dir, &cancel).unwrap_or_default());
            let signing = s.spawn(|| git.read_signing(&dir, &cancel).unwrap_or_default());
            let size = s.spawn(|| self.size(project_id, &dir));
            let status = git.status(&dir, &cancel);
            (
                status,
                joined(state),
                joined(remotes),
                joined(last),
                joined(identity),
                joined(signing),
                joined(size),
            )
        });
        let (mut status, state) = (status?, state?);
        let truncated = status.entries.len() > MAX_STATUS_ENTRIES;
        status.entries.truncate(MAX_STATUS_ENTRIES);
        if let Err(e) = self.inner.discovery.sync_remotes(project_id, &remotes) {
            tracing::debug!(error = %e, "remotes not saved");
        }
        Ok(Details {
            truncated,
            operation: state.operation,
            fetched_at: state.fetched_at.map(unix_millis),
            last_commit,
            identity,
            signing,
            remotes,
            protected: self.protected(&status.head.branch),
            size,
            status,
        })
    }

    /// The size of a repository. Counting the objects is slow: an old size
    /// is given at once and counted again meanwhile.
    fn size(&self, project_id: &str, dir: &str) -> Size {
        let known = {
            let mut sizes = self.inner.sizes.lock().unwrap_or_else(PoisonError::into_inner);
            sizes.get_mut(project_id).map(|(size, at)| {
                let old = at.elapsed() >= SIZE_TTL;
                if old {
                    // Counted once, whoever asks meanwhile.
                    *at = Instant::now();
                }
                (*size, old)
            })
        };
        let Some((size, old)) = known else {
            return self.count_size(project_id, dir);
        };
        if old {
            let (service, id, dir) = (self.clone(), project_id.to_string(), dir.to_string());
            std::thread::spawn(move || service.count_size(&id, &dir));
        }
        size
    }

    fn count_size(&self, project_id: &str, dir: &str) -> Size {
        let Ok(size) = self.git().read_size(dir, &CancelToken::new()) else {
            return Size::default();
        };
        self.inner
            .sizes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(project_id.to_string(), (size, Instant::now()));
        size
    }

    /// Whether `branch` is listed in `git.protectedBranches`.
    #[must_use]
    pub fn protected(&self, branch: &str) -> bool {
        !branch.is_empty()
            && self
                .inner
                .settings
                .string(keys::GIT_PROTECTED_BRANCHES)
                .split(',')
                .any(|b| b.trim() == branch)
    }

    /// Asks for the status of the projects shown on the screen before the
    /// others.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`.
    pub fn request_statuses(&self, project_ids: &[String]) -> Result<(), AppError> {
        if project_ids.is_empty() {
            return Ok(());
        }
        check_ids(project_ids)?;
        self.inner.queue.request(Priority::Visible, project_ids);
        Ok(())
    }

    /// Asks for the status of the project shown, before any other.
    pub fn request_active(&self, project_id: &str) {
        if check_project(project_id).is_ok() {
            self.inner.queue.request(Priority::Active, &[project_id]);
        }
    }

    /// Reads the status of a project again whenever something changes it,
    /// in NEXORA or elsewhere (a terminal, another editor), until the value
    /// returned is dropped. Those who follow the same project share it.
    /// Blocks: called from a background task.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, `GIT_NOT_A_REPO`.
    pub fn follow(&self, project_id: &str) -> Result<Arc<Follow>, AppError> {
        let dir = PathBuf::from(self.dir(project_id)?);
        let mut followed = self.inner.followed.lock().unwrap_or_else(PoisonError::into_inner);
        followed.retain(|_, f| f.strong_count() > 0);
        if let Some(known) = followed.get(project_id).and_then(std::sync::Weak::upgrade) {
            return Ok(known);
        }
        let outside: Vec<PathBuf> = self
            .inner
            .discovery
            .git_folders(project_id)?
            .into_iter()
            .filter(|folder| !folder.starts_with(&dir) && folder.is_dir())
            .collect();
        let queue = self.inner.queue.clone();
        let id = project_id.to_string();
        let ask = move || queue.request(Priority::Active, &[&id]);
        // The folders of WSL and of some networks tell nothing.
        let told = !dir.to_string_lossy().starts_with(r"\\");
        let watcher = told
            .then(|| nexora_files::Watcher::repository(&dir, &outside, FOLLOW_DEBOUNCE, ask.clone()))
            .and_then(|w| {
                w.inspect_err(|e| tracing::warn!(error = %e, "the repository is not watched"))
                    .ok()
            });
        let polled = watcher.is_none();
        let follow = Arc::new(Follow { _watcher: watcher });
        if polled {
            let alive = Arc::downgrade(&follow);
            let _ = std::thread::Builder::new()
                .name("git-poll".into())
                .spawn(move || {
                    while alive.strong_count() > 0 {
                        std::thread::sleep(FOLLOW_POLL);
                        ask();
                    }
                });
        }
        followed.insert(project_id.to_string(), Arc::downgrade(&follow));
        Ok(follow)
    }

    /// The references of a project's repository, to know whether they moved.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, `GIT_*`.
    pub(crate) fn refs(&self, project_id: &str) -> Result<String, AppError> {
        self.git().all_refs(&self.dir(project_id)?, &CancelToken::new())
    }

    /// Reads the status of every repository in a background job and
    /// returns it; a refresh already running is reused.
    ///
    /// # Errors
    ///
    /// The errors of the job manager.
    pub fn refresh(&self) -> Result<Id, AppError> {
        let (statuses, inner) = (self.inner.statuses.clone(), Arc::downgrade(&self.inner));
        let spec = Spec::new(JOB_STATUS, "all", PRIORITY_LOW, move |job| {
            let started = Instant::now();
            let done = statuses.refresh_all(
                nexora_git::DEFAULT_REFRESH_CONCURRENCY,
                job.cancel_token(),
                &|done, total| {
                    job.progress(
                        i64::try_from(done).unwrap_or(i64::MAX),
                        i64::try_from(total).unwrap_or(i64::MAX),
                        "",
                        "",
                    );
                },
            );
            if let (Ok(()), Some(inner)) = (&done, inner.upgrade()) {
                *inner.last_refresh.lock().unwrap_or_else(PoisonError::into_inner) = Some(started.elapsed());
            }
            done
        });
        match self.inner.jobs.submit(spec) {
            Err(e) if e.code() == ErrorCode::JobAlreadyRunning => self
                .inner
                .jobs
                .list()
                .into_iter()
                .find(|j| j.kind == JOB_STATUS && j.target == "all")
                .map(|j| j.id)
                .ok_or(e),
            other => other,
        }
    }

    /// The diff of a changed file.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID`, `GIT_*`.
    pub fn diff(&self, project_id: &str, options: &DiffOptions) -> Result<Diff, AppError> {
        let dir = self.dir(project_id)?;
        self.git().file_diff(&dir, options, &CancelToken::new())
    }

    /// The two versions of a changed image (before, after).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`path`) for a file that is not an image,
    /// `PATH_INVALID`, `GIT_*`.
    pub fn images(&self, project_id: &str, path: &str, staged: bool) -> Result<Versions, AppError> {
        if !is_image(path) {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "path"));
        }
        let dir = self.dir(project_id)?;
        self.git().file_versions(&dir, path, staged, &CancelToken::new())
    }

    /// A file as of the last commit; `None` without a repository or when
    /// the file is not in it.
    #[must_use]
    pub fn committed(&self, project_id: &str, path: &str) -> Option<Vec<u8>> {
        let dir = self.dir(project_id).ok()?;
        self.git()
            .file_versions(&dir, path, true, &CancelToken::new())
            .ok()?
            .0
    }

    /// Who last changed each line of a file, as it is on the disk.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID`, `GIT_*`.
    pub fn blame(&self, project_id: &str, path: &str) -> Result<Vec<nexora_git::BlameRange>, AppError> {
        let dir = self.dir(project_id)?;
        self.git().blame(&dir, path, &CancelToken::new())
    }

    /// Runs a change, announces its end and reads the status again.
    fn change<T>(
        &self,
        project_id: &str,
        operation: &'static str,
        f: impl FnOnce(&Git, &str, &CancelToken) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let dir = self.dir(project_id)?;
        let result = f(self.git(), &dir, &CancelToken::new());
        self.completed(project_id, operation, result.as_ref().err());
        result
    }

    fn completed(&self, project_id: &str, operation: &'static str, error: Option<&AppError>) {
        let code = error.map(AppError::code);
        if let Some(e) = error {
            tracing::info!(operation, error = %e, "git operation failed");
        }
        self.inner.bus.publish(
            OPERATION_COMPLETED,
            OperationCompleted {
                project_id: project_id.to_string(),
                operation,
                error: code,
            },
        );
        if self.inner.folders.path(project_id).is_some() {
            // Nothing is kept about it: only told.
            self.inner.bus.publish(
                nexora_git::STATUS_CHANGED,
                nexora_git::StatusChanged {
                    project_ids: vec![project_id.to_string()],
                },
            );
        } else if let Err(e) = self.inner.statuses.read(project_id, &CancelToken::new()) {
            tracing::debug!(error = %e, "status not read after an operation");
        }
    }

    /// Runs a command that talks to a remote in a job (shown in the status
    /// bar, cancellable, with the progress lines of git) and waits for it.
    fn network(
        &self,
        project_id: &str,
        operation: &'static str,
        f: impl FnOnce(&Git, &str, &Progress, &CancelToken) -> Result<(), AppError> + Send + 'static,
    ) -> Result<(), AppError> {
        let dir = self.dir(project_id)?;
        let (tx, rx) = std::sync::mpsc::channel();
        let git = self.inner.git.clone();
        let spec = Spec::new(
            format!("git.{operation}"),
            project_id,
            PRIORITY_HIGH,
            move |job| {
                let progress = {
                    let job = job.clone();
                    Progress::new(move |line| job.progress(0, 0, operation, line))
                };
                let result = f(&git, &dir, &progress, job.cancel_token());
                let copied = result.as_ref().map_err(copy).copied();
                let _ = tx.send(result);
                copied
            },
        );
        let result = self.inner.jobs.submit(spec).and_then(|_| {
            rx.recv()
                .unwrap_or_else(|_| Err(AppError::new(ErrorCode::Cancelled)))
        });
        self.completed(project_id, operation, result.as_ref().err());
        if operation == "fetch" && result.is_ok() {
            self.sync_remotes(project_id);
        }
        result
    }

    fn sync_remotes(&self, project_id: &str) {
        let Ok(dir) = self.dir(project_id) else {
            return;
        };
        if let Ok(remotes) = self.git().remotes(&dir, &CancelToken::new())
            && let Err(e) = self.inner.discovery.sync_remotes(project_id, &remotes)
        {
            tracing::debug!(error = %e, "remotes not saved");
        }
    }

    /// Adds files to the index.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `PATH_INVALID`, `GIT_*`.
    pub fn stage(&self, project_id: &str, paths: &[String]) -> Result<(), AppError> {
        self.change(project_id, "stage", |g, dir, c| g.stage(dir, paths, c))
    }

    /// Adds every change to the index.
    ///
    /// # Errors
    ///
    /// `GIT_*`.
    pub fn stage_all(&self, project_id: &str) -> Result<(), AppError> {
        self.change(project_id, "stage", Git::stage_all)
    }

    /// Removes files from the index.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `PATH_INVALID`, `GIT_*`.
    pub fn unstage(&self, project_id: &str, paths: &[String]) -> Result<(), AppError> {
        self.change(project_id, "unstage", |g, dir, c| g.unstage(dir, paths, c))
    }

    /// Throws away the changes of tracked files, a copy kept first in
    /// `<data>/discarded/<time>`, and moves untracked files to the recycle
    /// bin. The view asks for a confirmation first.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID`, `TRASH_FAILED`, `GIT_*`.
    pub fn discard(
        &self,
        project_id: &str,
        tracked: &[String],
        untracked: &[String],
        permanent: bool,
    ) -> Result<(), AppError> {
        let target = self.inner.discarded.join(backup_folder(SystemTime::now()));
        self.change(project_id, "discard", |g, dir, c| {
            if !tracked.is_empty() {
                nexora_git::backup(dir, tracked, &target)?;
            }
            g.discard(dir, tracked, untracked, permanent, c)
        })
    }

    /// Throws away every change, staged or not, but the conflicts; copies
    /// are kept and untracked files go to the recycle bin, as in
    /// [`Self::discard`]. The view asks for a confirmation first.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID`, `TRASH_FAILED`, `GIT_*`.
    pub fn discard_all(&self, project_id: &str) -> Result<(), AppError> {
        let target = self.inner.discarded.join(backup_folder(SystemTime::now()));
        self.change(project_id, "discard", |g, dir, c| {
            let staged: Vec<String> = g
                .status(dir, c)?
                .entries
                .into_iter()
                .filter(|e| e.kind != EntryKind::Unmerged && e.staged())
                .flat_map(|e| [e.path, e.orig_path])
                .filter(|p| !p.is_empty())
                .collect();
            if !staged.is_empty() {
                g.unstage(dir, &staged, c)?;
            }
            let (mut tracked, mut untracked) = (Vec::new(), Vec::new());
            for e in g.status(dir, c)?.entries {
                match e.kind {
                    EntryKind::Untracked => untracked.push(e.path),
                    EntryKind::Unmerged | EntryKind::Ignored => {}
                    _ => tracked.push(e.path),
                }
            }
            if !tracked.is_empty() {
                nexora_git::backup(dir, &tracked, &target)?;
            }
            g.discard(dir, &tracked, &untracked, false, c)
        })
    }

    /// Sends a tag to the remote of the repository (`origin`, else the
    /// first one), or deletes it there.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_NO_UPSTREAM` (no remote), `GIT_*`.
    pub fn push_tag(&self, project_id: &str, name: &str, delete: bool) -> Result<(), AppError> {
        let name = name.to_string();
        self.network(project_id, "push", move |g, dir, p, c| {
            let remote = tag_remote(g, dir, c)?.ok_or_else(|| AppError::new(ErrorCode::GitNoUpstream))?;
            g.push_tag(dir, &remote, &name, delete, Some(p), c)
        })
    }

    /// Sends every local tag to the remote (`origin`, otherwise the first).
    ///
    /// # Errors
    ///
    /// `GIT_NO_UPSTREAM` (no remote), `GIT_*`.
    pub fn push_all_tags(&self, project_id: &str) -> Result<(), AppError> {
        self.network(project_id, "push", move |g, dir, p, c| {
            let remote = tag_remote(g, dir, c)?.ok_or_else(|| AppError::new(ErrorCode::GitNoUpstream))?;
            g.push_tags(dir, &remote, Some(p), c)
        })
    }

    /// The local tags, most recent first.
    ///
    /// # Errors
    ///
    /// `GIT_*`.
    pub fn tags(&self, project_id: &str) -> Result<Vec<nexora_git::TagRef>, AppError> {
        let dir = self.dir(project_id)?;
        self.git().tags(&dir, &CancelToken::new())
    }

    /// The worktrees of the repository, the main one first.
    ///
    /// # Errors
    ///
    /// `GIT_*`.
    pub fn worktrees(&self, project_id: &str) -> Result<Vec<nexora_git::Worktree>, AppError> {
        let dir = self.dir(project_id)?;
        self.git().worktrees(&dir, &CancelToken::new())
    }

    /// Checks `branch` out in the new folder `parent/name`, in a job. With
    /// `create`, the branch is made first.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `INVALID_ARGUMENT`, `PATH_*`, `CONFLICT`, `GIT_*`.
    pub fn add_worktree(
        &self,
        project_id: &str,
        parent: String,
        name: String,
        branch: String,
        create: bool,
    ) -> Result<(), AppError> {
        self.network(project_id, "worktree", move |g, dir, p, c| {
            g.add_worktree(dir, (&parent, &name), &branch, create, Some(p), c)
                .map(drop)
        })
    }

    /// Moves a worktree to the recycle bin; its branch stays.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_DIRTY`, `PATH_*`, `GIT_*`.
    pub fn remove_worktree(&self, project_id: &str, path: &std::path::Path) -> Result<(), AppError> {
        self.change(project_id, "worktree", |g, dir, c| {
            g.remove_worktree(dir, path, c)
        })
    }

    /// Adds a worktree of the repository to the projects and returns the
    /// ID of that project.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` (not one of its worktrees), `GIT_*`, `PATH_*`.
    pub fn open_worktree(&self, project_id: &str, path: &std::path::Path) -> Result<String, AppError> {
        if !self.worktrees(project_id)?.iter().any(|t| t.path == path) {
            return Err(AppError::new(ErrorCode::NotFound));
        }
        self.inner.discovery.add_project(&path.to_string_lossy())
    }

    /// The submodules of the repository.
    ///
    /// # Errors
    ///
    /// `GIT_*`.
    pub fn submodules(&self, project_id: &str) -> Result<Vec<nexora_git::SubmoduleRef>, AppError> {
        let dir = self.dir(project_id)?;
        self.git().submodules(&dir, &CancelToken::new())
    }

    /// Downloads submodules, in a job, and puts them on the expected
    /// commit; all of them when `paths` is empty.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID`, `GIT_*`.
    pub fn update_submodules(&self, project_id: &str, paths: Vec<String>) -> Result<(), AppError> {
        self.network(project_id, "submodules", move |g, dir, p, c| {
            g.update_submodules(dir, &paths, Some(p), c)
        })
    }

    /// The names of the tags the remote has, asked over the network;
    /// `None` when the repository has no remote.
    ///
    /// # Errors
    ///
    /// `GIT_*` (`GIT_NETWORK`, `GIT_AUTH`…).
    pub fn remote_tags(&self, project_id: &str) -> Result<Option<Vec<String>>, AppError> {
        let dir = self.dir(project_id)?;
        let (git, cancel) = (self.git(), CancelToken::new());
        match tag_remote(git, &dir, &cancel)? {
            Some(remote) => git.remote_tags(&dir, &remote, &cancel).map(Some),
            None => Ok(None),
        }
    }

    /// Fetches the branch of a pull request and checks it out in a local
    /// branch that tracks it (`pr/<number>` for a fork, whose remote is
    /// added first).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_*` (`GIT_DIRTY`), `CANCELLED`.
    pub fn checkout_pull(&self, project_id: &str, pull: nexora_git::PullCheckout) -> Result<(), AppError> {
        self.network(project_id, "fetch", move |g, dir, p, c| {
            g.checkout_pull(dir, &pull, Some(p), c).map(drop)
        })
    }

    /// Moves the current branch back to `hash`. A hard reset keeps a copy
    /// of the changed files first, like a discard.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` when `hash` is not a commit of the branch, `GIT_*`.
    pub fn reset_to(
        &self,
        project_id: &str,
        hash: &str,
        mode: nexora_git::ResetMode,
    ) -> Result<(), AppError> {
        let target = self.inner.discarded.join(backup_folder(SystemTime::now()));
        self.change(project_id, "reset", |g, dir, c| {
            if mode == nexora_git::ResetMode::Hard {
                let changed: Vec<String> = g
                    .status(dir, c)?
                    .entries
                    .into_iter()
                    .filter(|e| {
                        !matches!(
                            e.kind,
                            EntryKind::Untracked | EntryKind::Ignored | EntryKind::Unmerged
                        )
                    })
                    .map(|e| e.path)
                    .collect();
                if !changed.is_empty() {
                    nexora_git::backup(dir, &changed, &target)?;
                }
            }
            g.reset_to(dir, hash, mode, c)
        })
    }

    /// Stages, unstages or discards some lines of the diff `shown` of a
    /// file (a copy of the file is kept before lines are discarded).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` when the lines cannot be taken alone or the file
    /// changed since, `PATH_INVALID`, `GIT_*`.
    pub fn apply_lines(
        &self,
        project_id: &str,
        path: &str,
        side: DiffSide,
        shown: &FileDiff,
        lines: &HashSet<LineAt>,
        action: LineAction,
    ) -> Result<(), AppError> {
        let target = self.inner.discarded.join(backup_folder(SystemTime::now()));
        let options = DiffOptions {
            path: path.to_string(),
            side,
            ..DiffOptions::default()
        };
        let operation = match action {
            LineAction::Stage => "stage",
            LineAction::Unstage => "unstage",
            LineAction::Discard => "discard",
        };
        self.change(project_id, operation, |g, dir, c| {
            if action == LineAction::Discard {
                nexora_git::backup(dir, std::slice::from_ref(&options.path), &target)?;
            }
            g.apply_lines(dir, &options, shown, lines, action, c)
        })
    }

    /// Records the staged changes, announces the commit, adds it to the
    /// activity of the project and returns its hash.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_*`.
    pub fn commit(&self, project_id: &str, message: &str, amend: bool) -> Result<String, AppError> {
        let hash = self.change(project_id, "commit", |g, dir, c| g.commit(dir, message, amend, c))?;
        let subject = subject_of(message);
        self.inner.bus.publish(
            COMMIT_CREATED,
            CommitCreated {
                project_id: project_id.to_string(),
                hash: hash.clone(),
                subject: subject.clone(),
            },
        );
        let params = BTreeMap::from([
            ("hash".to_string(), hash.chars().take(7).collect()),
            ("subject".to_string(), subject),
        ]);
        if let Err(e) = self
            .inner
            .projects
            .record_activity(project_id, ActivityKind::Commit, &params)
        {
            tracing::debug!(error = %e, "commit activity not recorded");
        }
        Ok(hash)
    }

    /// A commit message for the staged changes, written by Gemini with the
    /// key of the user, its description in `language` (an English language
    /// name). The files that may hold credentials are left out of what is
    /// sent.
    ///
    /// # Errors
    ///
    /// `AI_KEY_MISSING`, `AI_KEY_INVALID`, `AI_QUOTA`, `AI_UNAVAILABLE`
    /// (network, unusable answer), `INVALID_ARGUMENT` (nothing staged), `GIT_*`.
    pub fn suggest_commit_message(
        &self,
        project_id: &str,
        language: &str,
    ) -> Result<nexora_ai::CommitMessage, AppError> {
        let dir = self.dir(project_id)?;
        let patch = || self.git().staged_patch(&dir, &CancelToken::new());
        self.inner.assistant.commit_message(patch, language)
    }

    /// The assistant, to explain what a view shows.
    pub(crate) fn assistant(&self) -> Assistant {
        self.inner.assistant.clone()
    }

    /// The patch of a commit, without the files that may hold credentials.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`commit`), `GIT_*`.
    pub(crate) fn commit_patch(&self, project_id: &str, hash: &str) -> Result<String, AppError> {
        let dir = self.dir(project_id)?;
        self.git().commit_patch(&dir, hash, &CancelToken::new())
    }

    /// The staged files worth a second look before a commit.
    ///
    /// # Errors
    ///
    /// `GIT_*`.
    pub fn commit_warnings(&self, project_id: &str) -> Result<Vec<Warning>, AppError> {
        let dir = self.dir(project_id)?;
        self.git().commit_warnings(&dir, &CancelToken::new())
    }

    /// Writes the identity of the repository, or of the user (`global`).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_*`.
    pub fn set_identity(&self, project_id: &str, identity: &Identity, global: bool) -> Result<(), AppError> {
        self.change(project_id, "identity", |g, dir, c| {
            g.set_identity(dir, identity, global, c)
        })
    }

    /// Downloads the commits of a remote (empty: every remote).
    ///
    /// # Errors
    ///
    /// `GIT_*`, `CANCELLED`.
    pub fn fetch(&self, project_id: &str, remote: &str) -> Result<(), AppError> {
        let remote = remote.to_string();
        self.network(project_id, "fetch", move |g, dir, p, c| {
            g.fetch(dir, &remote, Some(p), c)
        })
    }

    /// Joins the commits of the upstream branch with the strategy of the
    /// settings; with `autostash`, local changes are put aside and
    /// restored.
    ///
    /// # Errors
    ///
    /// `GIT_*`, `CANCELLED`.
    pub fn pull(&self, project_id: &str, autostash: bool) -> Result<(), AppError> {
        let strategy = PullStrategy::from_setting(&self.inner.settings.string(keys::GIT_PULL_STRATEGY));
        self.network(project_id, "pull", move |g, dir, p, c| {
            g.pull(dir, strategy, autostash, Some(p), c)
        })
    }

    /// Sends the current branch.
    ///
    /// # Errors
    ///
    /// `GIT_*`, `CANCELLED`.
    pub fn push(&self, project_id: &str, options: PushOptions) -> Result<(), AppError> {
        self.network(project_id, "push", move |g, dir, p, c| {
            g.push(dir, &options, Some(p), c)
        })
    }

    /// Fetches several repositories in a background job, a few at a time,
    /// and returns the job. A failure does not stop the others.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, the errors of the job manager.
    pub fn fetch_many(&self, project_ids: &[String]) -> Result<Id, AppError> {
        check_ids(project_ids)?;
        let (this, ids) = (self.clone(), project_ids.to_vec());
        self.inner.jobs.submit(Spec::new(
            "git.fetchMany",
            "selection",
            PRIORITY_NORMAL,
            move |job| {
                this.fetch_all(&ids, true, job.cancel_token(), &|done, total| {
                    job.progress(done, total, "", "");
                })
            },
        ))
    }

    /// Fetches every remote of the repositories, a few at a time.
    /// `asked`: by the user, git then runs as in a terminal.
    fn fetch_all(
        &self,
        project_ids: &[String],
        asked: bool,
        cancel: &CancelToken,
        progress: &(dyn Fn(i64, i64) + Sync),
    ) -> Result<(), AppError> {
        let next = AtomicUsize::new(0);
        let done = AtomicI64::new(0);
        let total = i64::try_from(project_ids.len()).unwrap_or(i64::MAX);
        std::thread::scope(|s| {
            for _ in 0..nexora_git::DEFAULT_REFRESH_CONCURRENCY.min(project_ids.len()) {
                s.spawn(|| {
                    while !cancel.is_cancelled() {
                        let Some(id) = project_ids.get(next.fetch_add(1, Ordering::Relaxed)) else {
                            break;
                        };
                        if let Ok(dir) = self.inner.statuses.dir(id) {
                            let result = if asked {
                                self.git().fetch(&dir, "", None, cancel)
                            } else {
                                self.git().fetch_in_background(&dir, cancel)
                            };
                            if result.as_ref().is_err_and(|e| e.code() == ErrorCode::Cancelled) {
                                break;
                            }
                            self.completed(id, "fetch", result.as_ref().err());
                            if result.is_ok() {
                                self.sync_remotes(id);
                            }
                        }
                        progress(done.fetch_add(1, Ordering::Relaxed) + 1, total);
                    }
                });
            }
        });
        if cancel.is_cancelled() {
            return Err(AppError::new(ErrorCode::Cancelled));
        }
        Ok(())
    }

    /// The local and remote branches.
    ///
    /// # Errors
    ///
    /// `GIT_*`.
    pub fn branches(&self, project_id: &str) -> Result<Vec<Branch>, AppError> {
        let dir = self.dir(project_id)?;
        self.git().branches(&dir, &CancelToken::new())
    }

    /// Checks a branch out; a remote branch (`origin/x`) gets a local
    /// tracking branch. With `leave`, local changes are first stashed,
    /// marked as left on the current branch.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_DIRTY`, `GIT_*`.
    pub fn switch(&self, project_id: &str, branch: &str, remote: bool, leave: bool) -> Result<(), AppError> {
        self.change(project_id, "switch", |g, dir, c| {
            if leave {
                let current = g.status(dir, c)?.head.branch;
                let left = StashOptions {
                    message: format!("{LEFT_CHANGES_PREFIX}{current}"),
                    untracked: true,
                    staged_only: false,
                };
                match g.stash_push(dir, &left, c) {
                    Err(e) if e.code() != ErrorCode::GitNothingToCommit => return Err(e),
                    _ => {}
                }
            }
            if remote {
                g.switch_remote(dir, branch, c).map(drop)
            } else {
                g.switch(dir, branch, c)
            }
        })
    }

    /// Creates a branch at `start` (empty: `HEAD`), checked out when
    /// `checkout` is true.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_BRANCH_EXISTS`, `GIT_*`.
    pub fn create_branch(
        &self,
        project_id: &str,
        name: &str,
        start: &str,
        checkout: bool,
    ) -> Result<(), AppError> {
        self.change(project_id, "branch", |g, dir, c| {
            g.create_branch(dir, name, start, checkout, c)
        })
    }

    /// Deletes a local branch; without `force`, `GIT_BRANCH_NOT_MERGED`
    /// keeps a branch whose commits are nowhere else.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_BRANCH_NOT_MERGED`, `GIT_*`.
    pub fn delete_branch(&self, project_id: &str, name: &str, force: bool) -> Result<(), AppError> {
        self.change(project_id, "branch", |g, dir, c| {
            g.delete_branch(dir, name, force, c)
        })
    }

    /// Deletes a branch on its remote (`origin/x`).
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_*`, `CANCELLED`.
    pub fn delete_remote_branch(&self, project_id: &str, remote_branch: &str) -> Result<(), AppError> {
        let branch = remote_branch.to_string();
        self.network(project_id, "branch", move |g, dir, _, c| {
            g.delete_remote_branch(dir, &branch, c)
        })
    }

    /// Renames a local branch.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_BRANCH_EXISTS`, `GIT_*`.
    pub fn rename_branch(&self, project_id: &str, from: &str, to: &str) -> Result<(), AppError> {
        self.change(project_id, "branch", |g, dir, c| {
            g.rename_branch(dir, from, to, c)
        })
    }

    /// A page of history.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `PATH_INVALID`, `INVALID_ARGUMENT`, `GIT_*`.
    pub fn log(&self, project_id: &str, options: &LogOptions) -> Result<Vec<Commit>, AppError> {
        let dir = self.dir(project_id)?;
        self.git().log(&dir, options, &CancelToken::new())
    }

    /// A commit and the files it changed.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_*`.
    pub fn commit_detail(&self, project_id: &str, hash: &str) -> Result<CommitDetail, AppError> {
        let dir = self.dir(project_id)?;
        let cancel = CancelToken::new();
        let commit = self.git().show(&dir, hash, &cancel)?;
        let (files, truncated) = self.git().commit_diff(&dir, &commit.hash, &cancel)?;
        Ok(CommitDetail {
            commit,
            files,
            truncated,
        })
    }

    /// The stash entries.
    ///
    /// # Errors
    ///
    /// `GIT_*`.
    pub fn stashes(&self, project_id: &str) -> Result<Vec<Stash>, AppError> {
        let dir = self.dir(project_id)?;
        self.git().stashes(&dir, &CancelToken::new())
    }

    /// Puts the local changes aside.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_NOTHING_TO_COMMIT`, `GIT_*`.
    pub fn stash_push(&self, project_id: &str, options: &StashOptions) -> Result<(), AppError> {
        self.change(project_id, "stash", |g, dir, c| g.stash_push(dir, options, c))
    }

    /// The changes kept in a stash entry.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_*`.
    pub fn stash_diff(&self, project_id: &str, index: u32) -> Result<Vec<FileDiff>, AppError> {
        let dir = self.dir(project_id)?;
        self.git().stash_diff(&dir, index, &CancelToken::new())
    }

    /// Restores a stash entry; `pop` also removes it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_CONFLICT`, `GIT_*`.
    pub fn stash_apply(&self, project_id: &str, index: u32, pop: bool) -> Result<(), AppError> {
        self.change(project_id, "stash", |g, dir, c| g.stash_apply(dir, index, pop, c))
    }

    /// Deletes a stash entry. The view asks for a confirmation first.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_*`.
    pub fn stash_drop(&self, project_id: &str, index: u32) -> Result<(), AppError> {
        self.change(project_id, "stash", |g, dir, c| g.stash_drop(dir, index, c))
    }

    /// The remotes of a project's repository.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, `GIT_*`.
    pub(crate) fn remotes(&self, project_id: &str) -> Result<Vec<GitRemote>, AppError> {
        let dir = self.dir(project_id)?;
        self.git().remotes(&dir, &CancelToken::new())
    }

    /// Adds a remote and records the remotes of the project.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `INVALID_ARGUMENT`, `GIT_*`.
    pub(crate) fn add_remote(&self, project_id: &str, name: &str, url: &str) -> Result<(), AppError> {
        self.change(project_id, "remote", |g, dir, c| g.add_remote(dir, name, url, c))?;
        self.sync_remotes(project_id);
        Ok(())
    }

    /// Renames a remote and records the remotes of the project.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_*`.
    pub(crate) fn rename_remote(&self, project_id: &str, from: &str, to: &str) -> Result<(), AppError> {
        self.change(project_id, "remote", |g, dir, c| {
            g.rename_remote(dir, from, to, c)
        })?;
        self.sync_remotes(project_id);
        Ok(())
    }

    /// Changes the URL of a remote and records the remotes of the project.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `INVALID_ARGUMENT`, `GIT_*`.
    pub(crate) fn set_remote_url(&self, project_id: &str, name: &str, url: &str) -> Result<(), AppError> {
        self.change(project_id, "remote", |g, dir, c| {
            g.set_remote_url(dir, name, url, c)
        })?;
        self.sync_remotes(project_id);
        Ok(())
    }

    /// Clones `url` into `parent/name` in a job (shown in the status bar,
    /// cancellable) and returns the folder.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `PATH_*`, `CONFLICT`, `GIT_*`, `CANCELLED`.
    pub(crate) fn clone_repository(&self, url: &str, parent: &str, name: &str) -> Result<String, AppError> {
        nexora_git::validate_clone_url(url)?;
        let (tx, rx) = std::sync::mpsc::channel();
        let git = self.inner.git.clone();
        let (url, parent, folder) = (url.to_string(), parent.to_string(), name.to_string());
        let spec = Spec::new("git.clone", name, PRIORITY_HIGH, move |job| {
            let progress = {
                let job = job.clone();
                Progress::new(move |line| job.progress(0, 0, "clone", line))
            };
            let result = git
                .clone_repository(&url, &parent, &folder, Some(&progress), job.cancel_token())
                .map(|dir| dir.to_string_lossy().into_owned());
            let copied = result.as_ref().map(drop).map_err(copy);
            let _ = tx.send(result);
            copied
        });
        self.inner.jobs.submit(spec).and_then(|_| {
            rx.recv()
                .unwrap_or_else(|_| Err(AppError::new(ErrorCode::Cancelled)))
        })
    }

    /// Creates `parent/name` with an empty repository on `main`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `PATH_*`, `CONFLICT`, `GIT_*`.
    pub(crate) fn init(&self, parent: &str, name: &str) -> Result<String, AppError> {
        self.git()
            .init(parent, name, "main", &CancelToken::new())
            .map(|dir| dir.to_string_lossy().into_owned())
    }

    /// Starts the background work: the status queue (every repository
    /// read once, then those the views ask for first), the status of a
    /// watched repository read again when it changes, the `git.path`
    /// setting followed, and the automatic fetch.
    pub fn start_background(&self, scheduler: &Scheduler) {
        let cancel = CancelToken::new();
        let mut threads = Vec::new();
        let (queue, stop) = (self.inner.queue.clone(), cancel.clone());
        match std::thread::Builder::new()
            .name("git-status".into())
            .spawn(move || queue.run(&stop))
        {
            Ok(t) => threads.push(t),
            Err(e) => tracing::warn!(error = %e, "cannot start the status queue"),
        }
        if let Err(e) = self.inner.queue.request_all() {
            tracing::warn!(error = %e, "cannot queue the repositories");
        }
        let events = self.inner.bus.subscribe(
            Some(Box::new(|name| {
                name == REPOSITORY_CHANGED || name == SETTINGS_CHANGED
            })),
            64,
        );
        let (this, stop) = (self.clone(), cancel.clone());
        match std::thread::Builder::new()
            .name("git-follow".into())
            .spawn(move || {
                while !stop.is_cancelled() {
                    let Ok(event) = events.recv_timeout(Duration::from_millis(200)) else {
                        continue;
                    };
                    if let Some(change) = event.payload::<RepositoryChanged>()
                        && change.git
                    {
                        this.inner
                            .queue
                            .request(Priority::Favorite, &[&change.project_id]);
                    }
                    if let Some(changed) = event.payload::<SettingsChanged>()
                        && changed.keys.iter().any(|k| k == keys::GIT_PATH)
                    {
                        this.inner
                            .git
                            .set_program(&this.inner.settings.string(keys::GIT_PATH));
                    }
                }
            }) {
            Ok(t) => threads.push(t),
            Err(e) => tracing::warn!(error = %e, "cannot follow the repository changes"),
        }
        *self
            .inner
            .background
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some((cancel, threads));

        let (this, due) = (self.clone(), self.clone());
        scheduler.add(
            Task::new(
                "git.autoFetch",
                || AUTO_FETCH_CHECK,
                move |cancel| this.auto_fetch(cancel),
            )
            .first_delay(AUTO_FETCH_FIRST)
            .ready(move || due.auto_fetch_due()),
        );
    }

    fn auto_fetch_due(&self) -> bool {
        if !self.inner.settings.bool(keys::GIT_AUTO_FETCH) {
            return false;
        }
        let minutes =
            u64::try_from(self.inner.settings.int(keys::GIT_AUTO_FETCH_INTERVAL).max(5)).unwrap_or(5);
        self.inner
            .last_fetch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_none_or(|last| last.elapsed() >= Duration::from_mins(minutes))
    }

    /// Fetches the favourite and recently opened repositories, quietly: a
    /// failure (offline, credentials) is only logged.
    fn auto_fetch(&self, cancel: &CancelToken) -> Result<(), AppError> {
        *self
            .inner
            .last_fetch
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
        let ids: Vec<String> = self
            .inner
            .discovery
            .watch_targets(AUTO_FETCH_LIMIT)?
            .into_iter()
            .map(|t| t.project_id)
            .collect();
        if ids.is_empty() {
            return Ok(());
        }
        self.fetch_all(&ids, false, cancel, &|_, _| {})
    }

    /// Stops the background work (at the end of the application).
    pub fn stop_background(&self) {
        let taken = self
            .inner
            .background
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some((cancel, threads)) = taken {
            cancel.cancel();
            for t in threads {
                let _ = t.join();
            }
        }
    }
}

#[path = "git_desktop.rs"]
mod desktop;

pub use desktop::{InitProposal, RepositorySettings, SettingsChange};

/// The remote tags go to: `origin`, otherwise the first one.
fn tag_remote(g: &Git, dir: &str, cancel: &CancelToken) -> Result<Option<String>, AppError> {
    let remotes = g.remotes(dir, cancel)?;
    Ok(remotes
        .iter()
        .find(|r| r.name == "origin")
        .or_else(|| remotes.first())
        .map(|r| r.name.clone()))
}

#[cfg(test)]
#[path = "git_tests.rs"]
mod tests;
