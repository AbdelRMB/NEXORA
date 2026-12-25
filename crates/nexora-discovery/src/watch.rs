//! Watches the key files of a few repositories (not their whole tree:
//! large trees would be costly) and announces their changes, grouped per
//! repository.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use nexora_core::{AppError, Bus, pathguard};
use nexora_db::DbResultExt;
use nexora_db::queries::git as gq;
use notify::event::{EventKind, ModifyKind};
use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};
use tracing::debug;

use crate::events::{REPOSITORY_CHANGED, RepositoryChanged};
use crate::service::Service;

/// Groups the events of one repository: an operation such as a commit
/// writes several files.
pub const WATCH_DEBOUNCE: Duration = Duration::from_millis(300);

/// Repositories watched by default.
pub const DEFAULT_WATCH_LIMIT: i64 = 100;

/// A repository to watch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchTarget {
    /// Project.
    pub project_id: String,
    /// Working tree.
    pub path: String,
    /// `.git` folder, or the worktree's folder in the main repository.
    pub git_dir: String,
    /// Shared folder of a worktree; empty: `git_dir`.
    pub common_dir: String,
}

impl Service {
    /// The repositories to watch: favourites, then the ones opened most
    /// recently, `limit` at most.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn watch_targets(&self, limit: i64) -> Result<Vec<WatchTarget>, AppError> {
        if limit <= 0 {
            return Ok(Vec::new());
        }
        let rows = self
            .cfg
            .db
            .read(|conn| gq::list_watch_targets(conn, limit).db())?;
        Ok(rows
            .into_iter()
            .map(|r| WatchTarget {
                project_id: r.id,
                path: r.path,
                git_dir: r.git_dir,
                common_dir: r.common_dir.unwrap_or_default(),
            })
            .collect())
    }
}

impl Service {
    /// The Git folders of a project: its own and, for another working tree,
    /// the shared one.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn git_folders(&self, project_id: &str) -> Result<Vec<PathBuf>, AppError> {
        let row = self
            .cfg
            .db
            .read(|conn| gq::get_git_folders(conn, project_id).db())?;
        Ok([Some(row.git_dir), row.common_dir]
            .into_iter()
            .flatten()
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .collect())
    }
}

/// What a watched folder holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DirKind {
    /// Project root: markers.
    WorkTree,
    /// `HEAD`, index, configuration…
    Git,
    /// `refs/heads`: branches.
    Refs,
}

/// A folder to start watching: key, path, project and kind.
type NewDir = (String, PathBuf, String, DirKind);

/// What the worker receives.
enum Message {
    Change(RepositoryChanged),
    Stop,
}

/// Files of the Git folder whose change matters.
const GIT_FILES: &[&str] = &[
    "HEAD",
    "index",
    "config",
    "packed-refs",
    "FETCH_HEAD",
    "MERGE_HEAD",
    "ORIG_HEAD",
];

#[derive(Debug, Default)]
struct Watched {
    /// Folder key → project and kind.
    dirs: HashMap<String, (String, DirKind)>,
    /// Folder key → folder as added.
    paths: HashMap<String, PathBuf>,
}

/// Watches repositories and publishes [`REPOSITORY_CHANGED`], debounced per
/// repository.
pub struct Watcher {
    fs: Option<RecommendedWatcher>,
    watched: Arc<Mutex<Watched>>,
    worker: Option<JoinHandle<()>>,
    stop: mpsc::Sender<Message>,
}

impl std::fmt::Debug for Watcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watcher")
            .field("watched", &self.watched())
            .finish_non_exhaustive()
    }
}

impl Watcher {
    /// A watcher with nothing to watch.
    ///
    /// # Errors
    ///
    /// `INTERNAL` when the system refuses.
    pub fn new(bus: Bus, debounce: Duration) -> Result<Self, AppError> {
        let watched = Arc::new(Mutex::new(Watched::default()));
        let (tx, rx) = mpsc::channel::<Message>();
        let stop = tx.clone();
        let handler_watched = watched.clone();
        let fs = notify::recommended_watcher(move |result: notify::Result<notify::Event>| match result {
            Ok(event) => {
                for change in classify(&handler_watched, &event) {
                    let _ = tx.send(Message::Change(change));
                }
            }
            Err(e) => debug!(error = %e, "watch error"),
        })
        .map_err(AppError::internal)?;
        let worker = std::thread::Builder::new()
            .name("discovery-watch".into())
            .spawn(move || debounce_loop(&rx, &bus, debounce))
            .map_err(AppError::internal)?;
        Ok(Self {
            fs: Some(fs),
            stop,
            watched,
            worker: Some(worker),
        })
    }

    /// Watches exactly the folders of `targets`: new ones are added, the
    /// others removed. A folder that cannot be watched is skipped.
    pub fn sync(&mut self, targets: &[WatchTarget]) {
        let mut want: HashMap<String, (PathBuf, String, DirKind)> = HashMap::new();
        let mut add = |dir: &str, id: &str, kind: DirKind| {
            if dir.is_empty() {
                return;
            }
            if let Ok(clean) = pathguard::clean(dir) {
                want.entry(pathguard::key(&clean))
                    .or_insert_with(|| (clean, id.to_string(), kind));
            }
        };
        for t in targets {
            let common = if t.common_dir.is_empty() {
                &t.git_dir
            } else {
                &t.common_dir
            };
            add(&t.path, &t.project_id, DirKind::WorkTree);
            add(&t.git_dir, &t.project_id, DirKind::Git);
            add(common, &t.project_id, DirKind::Git);
            let refs = Path::new(common).join("refs").join("heads");
            add(&refs.display().to_string(), &t.project_id, DirKind::Refs);
        }
        let Some(fs) = self.fs.as_mut() else {
            return;
        };
        // The lock is never held during a system call: the handler of the
        // system watcher takes it, and unwatching waits for that handler.
        let (stale, new): (Vec<PathBuf>, Vec<NewDir>) = {
            let mut watched = self.watched.lock().unwrap_or_else(PoisonError::into_inner);
            let stale_keys: Vec<String> = watched
                .paths
                .keys()
                .filter(|k| !want.contains_key(*k))
                .cloned()
                .collect();
            let stale = stale_keys
                .iter()
                .filter_map(|key| {
                    watched.dirs.remove(key);
                    watched.paths.remove(key)
                })
                .collect();
            let mut new = Vec::new();
            for (key, (path, id, kind)) in want {
                match watched.dirs.get_mut(&key) {
                    Some(entry) => *entry = (id, kind),
                    None => new.push((key, path, id, kind)),
                }
            }
            (stale, new)
        };
        for path in stale {
            let _ = fs.unwatch(&path);
        }
        // Gone, or no access: skipped.
        let added: Vec<_> = new
            .into_iter()
            .filter(|(_, path, _, _)| fs.watch(path, RecursiveMode::NonRecursive).is_ok())
            .collect();
        let mut watched = self.watched.lock().unwrap_or_else(PoisonError::into_inner);
        for (key, path, id, kind) in added {
            watched.dirs.insert(key.clone(), (id, kind));
            watched.paths.insert(key, path);
        }
    }

    /// Folders watched.
    #[must_use]
    pub fn watched(&self) -> usize {
        self.watched
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .dirs
            .len()
    }

    /// Stops watching; pending changes are dropped.
    pub fn close(&mut self) {
        self.fs = None;
        let _ = self.stop.send(Message::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.close();
    }
}

/// The repository changes an event means.
fn classify(watched: &Mutex<Watched>, event: &notify::Event) -> Vec<RepositoryChanged> {
    if matches!(
        event.kind,
        EventKind::Access(_) | EventKind::Modify(ModifyKind::Metadata(_))
    ) {
        return Vec::new();
    }
    let watched = watched.lock().unwrap_or_else(PoisonError::into_inner);
    event
        .paths
        .iter()
        .filter_map(|path| {
            let (dir, name) = (path.parent()?, path.file_name()?.to_string_lossy());
            let (id, kind) = watched.dirs.get(&pathguard::key(dir))?;
            let (git, markers) = match kind {
                DirKind::WorkTree => (false, nexora_projects::markers::match_marker(&name).is_some()),
                DirKind::Git => (GIT_FILES.contains(&name.as_ref()), false),
                DirKind::Refs => (true, false),
            };
            (git || markers).then(|| RepositoryChanged {
                project_id: id.clone(),
                git,
                markers,
            })
        })
        .collect()
}

/// Publishes the changes of a repository once it has been quiet for
/// `debounce`.
fn debounce_loop(rx: &mpsc::Receiver<Message>, bus: &Bus, debounce: Duration) {
    let mut pending: HashMap<String, (RepositoryChanged, Instant)> = HashMap::new();
    loop {
        let next = pending.values().map(|(_, deadline)| *deadline).min();
        let message = match next {
            Some(deadline) => rx.recv_timeout(deadline.saturating_duration_since(Instant::now())),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match message {
            Ok(Message::Change(change)) => {
                let deadline = Instant::now() + debounce;
                let entry = pending
                    .entry(change.project_id.clone())
                    .or_insert_with(|| (RepositoryChanged::default(), deadline));
                entry.0.project_id = change.project_id;
                entry.0.git |= change.git;
                entry.0.markers |= change.markers;
                entry.1 = deadline;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => return,
        }
        let now = Instant::now();
        let ready: Vec<String> = pending
            .iter()
            .filter(|(_, (_, deadline))| *deadline <= now)
            .map(|(id, _)| id.clone())
            .collect();
        for id in ready {
            if let Some((change, _)) = pending.remove(&id) {
                bus.publish(REPOSITORY_CHANGED, change);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::REPOSITORY_CHANGED;

    #[test]
    fn changes_of_a_repository_are_grouped_and_published() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("app");
        std::fs::create_dir_all(root.join(".git").join("refs").join("heads")).unwrap();
        let bus = Bus::default();
        let events = bus.subscribe(Some(Box::new(|n| n == REPOSITORY_CHANGED)), 0);
        let mut watcher = Watcher::new(bus, Duration::from_millis(100)).unwrap();
        let target = WatchTarget {
            project_id: "p1".into(),
            path: root.display().to_string(),
            git_dir: root.join(".git").display().to_string(),
            common_dir: String::new(),
        };
        watcher.sync(std::slice::from_ref(&target));
        assert_eq!(watcher.watched(), 3);
        std::fs::write(root.join(".git").join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(root.join(".git").join("index"), "x").unwrap();
        std::fs::write(root.join("package.json"), "{}").unwrap();
        std::fs::write(root.join("notes.txt"), "x").unwrap();
        let event = events.recv_timeout(Duration::from_secs(5)).unwrap();
        let change = event.payload::<RepositoryChanged>().unwrap();
        assert_eq!(change.project_id, "p1");
        assert!(change.git);
        assert!(change.markers);
        assert!(events.recv_timeout(Duration::from_millis(400)).is_err());
        watcher.sync(&[]);
        assert_eq!(watcher.watched(), 0);
        watcher.close();
    }
}
