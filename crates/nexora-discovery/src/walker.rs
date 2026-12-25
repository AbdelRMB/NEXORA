//! Walks one root with several workers, depth first, read only, at low
//! priority, and reports the repositories and projects it meets.

use std::collections::HashSet;
use std::fs::DirEntry;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use nexora_core::{AppError, pathguard};
use nexora_platform::files::{self, FileId};
use nexora_platform::priority::run_in_background;

use crate::detect::{
    self, detect_bare, detect_repository, folder_name, last_activity, technologies, workspace_of,
};
use crate::exclusions::{IGNORE_FILE, Matcher};
use crate::leaves::Leaves;
use crate::plan::Root;
use crate::types::{Candidate, Counters, Kind, Options};

/// Folders a worker lists between two pause checks.
const GATE_EVERY: usize = 32;

/// Longest read of one folder on a network drive.
pub const NETWORK_READ_TIMEOUT: Duration = Duration::from_secs(10);

/// Reads in a row that may time out before the drive is considered lost.
const MAX_TIMEOUTS: u32 = 3;

#[derive(Clone, Debug)]
struct Item {
    path: PathBuf,
    depth: usize,
    /// Inside a project: repositories only.
    repos_only: bool,
    /// The parent is a project or repository: build outputs are skipped.
    in_project: bool,
}

#[derive(Debug, Default)]
struct QueueState {
    items: Vec<Item>,
    active: usize,
    closed: bool,
}

/// A LIFO stack of folders shared by the workers of one root. Depth-first
/// order keeps it small on deep trees.
#[derive(Debug, Default)]
struct Queue {
    state: Mutex<QueueState>,
    changed: Condvar,
}

impl Queue {
    fn lock(&self) -> std::sync::MutexGuard<'_, QueueState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn push(&self, items: Vec<Item>) {
        if items.is_empty() {
            return;
        }
        self.lock().items.extend(items);
        self.changed.notify_all();
    }

    /// The next folder, waiting while other workers may still add some.
    /// `None` when the walk is over or closed.
    fn pop(&self) -> Option<Item> {
        let mut state = self.lock();
        while state.items.is_empty() && state.active > 0 && !state.closed {
            state = self.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
        if state.closed {
            return None;
        }
        let item = state.items.pop()?;
        state.active += 1;
        Some(item)
    }

    fn done(&self) {
        let mut state = self.lock();
        state.active -= 1;
        let finished = state.active == 0 && state.items.is_empty();
        drop(state);
        if finished {
            self.changed.notify_all();
        }
    }

    fn close(&self) {
        self.lock().closed = true;
        self.changed.notify_all();
    }
}

/// Walks one root.
pub(crate) struct Walker<'a> {
    pub options: &'a Options,
    pub matcher: &'a Matcher,
    pub root: &'a Root,
    pub stats: &'a Counters,
    /// Receives each repository or project found.
    pub emit: &'a (dyn Fn(Candidate) + Sync),
    /// Blocks while the scan is paused; an error once it is cancelled.
    pub gate: &'a (dyn Fn() -> Result<(), AppError> + Sync),
    /// Set when the drive of the root disappeared.
    pub lost: AtomicBool,
    /// The folders that need not be listed again.
    pub leaves: Option<&'a Leaves>,
    skip: HashSet<String>,
    visited: Mutex<HashSet<FileId>>,
    timeouts: AtomicU32,
    queue: Queue,
}

impl std::fmt::Debug for Walker<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Walker")
            .field("root", &self.root.path)
            .finish_non_exhaustive()
    }
}

impl<'a> Walker<'a> {
    pub fn new(
        options: &'a Options,
        matcher: &'a Matcher,
        root: &'a Root,
        stats: &'a Counters,
        emit: &'a (dyn Fn(Candidate) + Sync),
        gate: &'a (dyn Fn() -> Result<(), AppError> + Sync),
    ) -> Self {
        Self {
            options,
            matcher,
            root,
            stats,
            emit,
            gate,
            lost: AtomicBool::new(false),
            leaves: None,
            skip: root.skip.iter().cloned().collect(),
            visited: Mutex::new(HashSet::new()),
            timeouts: AtomicU32::new(0),
            queue: Queue::default(),
        }
    }

    /// Lists the root and everything below it.
    ///
    /// # Errors
    ///
    /// The error of the gate when the scan is cancelled.
    pub fn walk(&self) -> Result<(), AppError> {
        self.queue.push(vec![Item {
            path: PathBuf::from(&self.root.path),
            depth: 0,
            repos_only: false,
            in_project: false,
        }]);
        let failure: Mutex<Option<AppError>> = Mutex::new(None);
        std::thread::scope(|scope| {
            for _ in 0..self.root.concurrency.max(1) {
                scope.spawn(|| {
                    run_in_background(|| {
                        if let Err(e) = self.work() {
                            failure
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .get_or_insert(e);
                        }
                    });
                });
            }
        });
        failure
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner)
            .map_or(Ok(()), Err)
    }

    fn work(&self) -> Result<(), AppError> {
        for n in 0.. {
            // Checked before the first folder too, so that a paused scan
            // does not start listing.
            if n % GATE_EVERY == 0
                && let Err(e) = (self.gate)()
            {
                self.queue.close();
                return Err(e);
            }
            let Some(item) = self.queue.pop() else {
                return Ok(());
            };
            self.visit(&item);
            self.queue.done();
        }
        Ok(())
    }

    fn read_dir(&self, path: &Path) -> io::Result<Vec<DirEntry>> {
        let list = |p: PathBuf| std::fs::read_dir(p).and_then(Iterator::collect::<io::Result<Vec<_>>>);
        if !self.root.network {
            return list(path.to_path_buf());
        }
        // A read that times out keeps running until the system answers.
        let (tx, rx) = std::sync::mpsc::channel();
        let owned = path.to_path_buf();
        std::thread::spawn(move || {
            let _ = tx.send(list(owned));
        });
        rx.recv_timeout(NETWORK_READ_TIMEOUT)
            .unwrap_or_else(|_| Err(io::Error::new(io::ErrorKind::TimedOut, "folder read timed out")))
    }

    /// Lists one folder, reports what it is and queues its subfolders.
    fn visit(&self, item: &Item) {
        let path_text = item.path.display().to_string();
        self.stats.set_current(&path_text);
        let leaves = self.leaves.filter(|_| item.depth > 0);
        if leaves.is_some_and(|l| l.is_unchanged(&item.path, item.repos_only)) {
            Counters::bump(&self.stats.visited);
            return;
        }
        let entries = match self.read_dir(&item.path) {
            Ok(entries) => entries,
            Err(e) => {
                self.read_error(&path_text, &e);
                return;
            }
        };
        self.timeouts.store(0, Ordering::Relaxed);
        Counters::bump(&self.stats.visited);
        if item.depth > 0 && entries.iter().any(|e| e.file_name() == IGNORE_FILE) {
            Counters::bump(&self.stats.pruned);
            return;
        }
        let (is_repo, is_plain_project) = self.detect(item, &entries);
        if is_repo && !self.options.nested_repositories {
            return;
        }
        let in_project = is_repo || is_plain_project;
        let child = Item {
            path: PathBuf::new(),
            depth: item.depth + 1,
            repos_only: item.repos_only || in_project,
            in_project,
        };
        let next: Vec<Item> = entries
            .iter()
            .filter(|e| e.file_name() != ".git")
            .filter(|e| self.descend(e, &child))
            .map(|e| Item {
                path: e.path(),
                ..child.clone()
            })
            .collect();
        if let Some(leaves) = leaves
            && next.is_empty()
            && !in_project
        {
            leaves.add(&item.path, item.repos_only);
        }
        self.queue.push(next);
    }

    /// Whether a folder entry is walked.
    fn descend(&self, entry: &DirEntry, child: &Item) -> bool {
        let Ok(kind) = entry.file_type() else {
            return false;
        };
        let link = kind.is_symlink();
        if !link && !kind.is_dir() {
            return false;
        }
        let path = entry.path();
        if link && !self.options.follow_symlinks {
            Counters::bump(&self.stats.pruned);
            return false;
        }
        if child.depth > self.options.max_depth() || self.skip.contains(&pathguard::key(&path)) {
            Counters::bump(&self.stats.pruned);
            return false;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let path_text = path.display().to_string();
        if self
            .matcher
            .match_dir(&path_text, &name, child.in_project)
            .is_some()
        {
            Counters::bump(&self.stats.pruned);
            return false;
        }
        if self.options.follow_symlinks {
            if link && !std::fs::metadata(&path).is_ok_and(|m| m.is_dir()) {
                return false;
            }
            // Every folder is identified so that a link back to a parent
            // is recognised.
            let Ok(id) = files::identify(&path) else {
                self.read_error(&path_text, &io::Error::other("cannot identify"));
                return false;
            };
            let first = self
                .visited
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(id);
            if !first {
                Counters::bump(&self.stats.pruned);
                return false;
            }
        }
        true
    }

    /// The repository or project at the folder, if any.
    fn detect(&self, item: &Item, entries: &[DirEntry]) -> (bool, bool) {
        let dot_git = entries
            .iter()
            .find(|e| e.file_name() == ".git")
            .and_then(|e| e.file_type().ok());
        let mut found = dot_git.and_then(|t| detect_repository(&item.path, t));
        if found.is_none() && self.options.include_bare {
            found = detect_bare(&item.path, entries).map(|info| (info, Kind::Bare));
        }
        let files: Vec<&DirEntry> = entries
            .iter()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .collect();
        if let Some((info, kind)) = found {
            Counters::bump(&self.stats.repos);
            let github = info.is_github();
            if github {
                Counters::bump(&self.stats.github);
            }
            // A repository is never descended into, kept or not. Its
            // submodules, read from .gitmodules, come with it.
            if !self.options.github_only || github {
                let mut c = self.candidate(&item.path, kind, &files);
                c.last_activity = last_activity(&info);
                c.git = Some(info);
                (self.emit)(c);
                if kind != Kind::Bare && entries.iter().any(|e| e.file_name() == ".gitmodules") {
                    for mut sub in detect::submodules(&item.path) {
                        sub.volume_id.clone_from(&self.root.volume_id);
                        if !self.options.submodules_as_projects {
                            sub.parent = item.path.display().to_string();
                        }
                        Counters::bump(&self.stats.repos);
                        (self.emit)(sub);
                    }
                }
            }
            return (true, false);
        }
        let volume_root = item.depth == 0 && item.path.parent().is_none();
        if item.repos_only || !self.options.detect_non_git || self.options.github_only || volume_root {
            return (false, false);
        }
        let c = self.candidate(&item.path, Kind::Project, &files);
        if !nexora_projects::markers::is_project(&c.technologies) {
            return (false, false);
        }
        Counters::bump(&self.stats.projects);
        (self.emit)(c);
        (false, true)
    }

    fn candidate(&self, path: &Path, kind: Kind, files: &[&DirEntry]) -> Candidate {
        let names: Vec<String> = files
            .iter()
            .map(|f| f.file_name().to_string_lossy().into_owned())
            .collect();
        Candidate {
            path: path.display().to_string(),
            name: folder_name(path),
            kind,
            git: None,
            technologies: technologies(path, files),
            last_activity: None,
            volume_id: self.root.volume_id.clone(),
            parent: String::new(),
            workspace: workspace_of(path, &names),
        }
    }

    /// Counts a folder that could not be listed. Nothing is ever retried
    /// with more privileges.
    fn read_error(&self, path: &str, error: &io::Error) {
        let denied = error.kind() == io::ErrorKind::PermissionDenied;
        Counters::bump(if denied {
            &self.stats.denied
        } else {
            &self.stats.errors
        });
        self.stats.sample(path);
        // The drive may have gone: unplugged, or network lost.
        let timed_out = error.kind() == io::ErrorKind::TimedOut;
        let mut lost = timed_out && self.timeouts.fetch_add(1, Ordering::Relaxed) + 1 >= MAX_TIMEOUTS;
        if !lost && !denied && !timed_out {
            lost = std::fs::metadata(&self.root.path).is_err();
        }
        if lost && !self.lost.swap(true, Ordering::Relaxed) {
            self.queue.close();
        }
    }
}

#[cfg(test)]
mod tests;
