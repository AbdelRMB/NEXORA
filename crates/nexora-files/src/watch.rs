//! Watches the whole folder of one project (the one shown) and tells which
//! folders changed.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use nexora_core::AppError;
use notify::event::{EventKind, ModifyKind};
use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};

use crate::list::{Root, is_heavy, parent_of};

/// Quiet time awaited before telling: a checkout writes many files.
pub const WATCH_DEBOUNCE: Duration = Duration::from_millis(300);

/// Longest wait while the changes go on.
const LONGEST_WAIT: u32 = 10;

/// Watches until it is dropped.
pub struct Watcher {
    _fs: RecommendedWatcher,
}

impl std::fmt::Debug for Watcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watcher").finish_non_exhaustive()
    }
}

/// The path of `path` in `root`, `/`-separated; `None` when it does not
/// matter: `.git`, dependencies and builds.
fn relative(root: &Path, path: &Path) -> Option<String> {
    let mut parts = Vec::new();
    for part in path.strip_prefix(root).ok()?.components() {
        let name = part.as_os_str().to_str()?;
        if name.eq_ignore_ascii_case(".git") {
            return None;
        }
        parts.push(name);
    }
    // The folder itself may appear or go; what is inside is ignored.
    let inside = parts.split_last().map_or(&[][..], |(_, folders)| folders);
    (!inside.iter().any(|name| is_heavy(name))).then(|| parts.join("/"))
}

impl Watcher {
    /// Calls `changed` with the folders whose content changed (empty path:
    /// the project itself), once the project has been quiet for `debounce`.
    /// `None` instead of the folders: too much changed, read everything.
    ///
    /// # Errors
    ///
    /// `INTERNAL` when the system refuses.
    pub fn new(
        root: &Root,
        debounce: Duration,
        changed: impl Fn(Option<BTreeSet<String>>) + Send + 'static,
    ) -> Result<Self, AppError> {
        let folder = root.path().to_path_buf();
        let (tx, rx) = mpsc::channel::<Option<String>>();
        let mut fs = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            let Ok(event) = event else {
                let _ = tx.send(None);
                return;
            };
            if event.need_rescan() {
                let _ = tx.send(None);
            }
            if matches!(
                event.kind,
                EventKind::Access(_) | EventKind::Modify(ModifyKind::Metadata(_))
            ) {
                return;
            }
            for path in event.paths.iter().filter_map(|p| relative(&folder, p)) {
                let parent = parent_of(&path);
                // What git ignores may have changed in every folder below.
                let rules = path.rsplit('/').next() == Some(".gitignore");
                let _ = tx.send((!rules).then(|| parent.to_string()));
            }
        })
        .map_err(AppError::internal)?;
        fs.watch(root.path(), RecursiveMode::Recursive)
            .map_err(AppError::internal)?;
        // Ends with the system watcher, which owns the only sender.
        std::thread::Builder::new()
            .name("files-watch".into())
            .spawn(move || tell(&rx, debounce, &changed))
            .map_err(AppError::internal)?;
        Ok(Self { _fs: fs })
    }
}

/// Whether `name` is a lock Git holds for a moment.
fn is_lock(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("lock"))
}

/// What matters in the folder of a repository: where it is, what is
/// staged, its branches (those of the remotes too) and an operation begun.
fn git_matters(inside: &[&str]) -> bool {
    match inside {
        [] => false,
        [name] => {
            !is_lock(name)
                && (name.ends_with("HEAD") || matches!(*name, "index" | "config" | "packed-refs" | "shallow"))
        }
        [first, .., last] => {
            !is_lock(last)
                && match *first {
                    "refs" | "rebase-merge" | "rebase-apply" => true,
                    // The folder of another working tree.
                    "worktrees" | "modules" => git_matters(&inside[2..]),
                    _ => false,
                }
        }
    }
}

fn names(parts: &[String]) -> Vec<&str> {
    parts.iter().map(String::as_str).collect()
}

/// Whether a change of `path` may change the Git status of the repository.
fn matters(tree: &Path, git: &[PathBuf], path: &Path) -> bool {
    let parts = |root: &Path| -> Option<Vec<String>> {
        let rest = path.strip_prefix(root).ok()?;
        Some(rest.iter().map(|p| p.to_string_lossy().into_owned()).collect())
    };
    for dir in git {
        if let Some(inside) = parts(dir) {
            return git_matters(&names(&inside));
        }
    }
    let Some(inside) = parts(tree) else {
        return false;
    };
    match inside.split_first() {
        Some((first, rest)) if first.eq_ignore_ascii_case(".git") => git_matters(&names(rest)),
        _ => !inside.iter().any(|name| is_heavy(name)),
    }
}

impl Watcher {
    /// Calls `changed` when the Git status of the repository at `tree` may
    /// have changed: its files, what is staged, its commits and branches,
    /// whoever changed them. `git`: its Git folders outside `tree` (another
    /// working tree).
    ///
    /// # Errors
    ///
    /// `INTERNAL` when the system refuses.
    pub fn repository(
        tree: &Path,
        git: &[PathBuf],
        debounce: Duration,
        changed: impl Fn() + Send + 'static,
    ) -> Result<Self, AppError> {
        let (root, folders) = (tree.to_path_buf(), git.to_vec());
        let (tx, rx) = mpsc::channel::<Option<String>>();
        let mut fs = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            let told = match &event {
                Err(_) => true,
                Ok(e) if e.need_rescan() => true,
                Ok(e) => {
                    !matches!(
                        e.kind,
                        EventKind::Access(_) | EventKind::Modify(ModifyKind::Metadata(_))
                    ) && e.paths.iter().any(|p| matters(&root, &folders, p))
                }
            };
            if told {
                let _ = tx.send(None);
            }
        })
        .map_err(AppError::internal)?;
        for folder in std::iter::once(tree).chain(git.iter().map(PathBuf::as_path)) {
            fs.watch(folder, RecursiveMode::Recursive)
                .map_err(AppError::internal)?;
        }
        std::thread::Builder::new()
            .name("git-watch".into())
            .spawn(move || tell(&rx, debounce, &move |_| changed()))
            .map_err(AppError::internal)?;
        Ok(Self { _fs: fs })
    }
}

fn tell(rx: &mpsc::Receiver<Option<String>>, debounce: Duration, changed: &dyn Fn(Option<BTreeSet<String>>)) {
    while let Ok(first) = rx.recv() {
        let limit = Instant::now() + debounce * LONGEST_WAIT;
        let mut folders = BTreeSet::new();
        let mut everything = false;
        let mut add = |change: Option<String>| match change {
            Some(folder) => {
                folders.insert(folder);
            }
            None => everything = true,
        };
        add(first);
        loop {
            let left = limit.saturating_duration_since(Instant::now());
            match rx.recv_timeout(debounce.min(left)) {
                Ok(change) => add(change),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if left.is_zero() {
                break;
            }
        }
        changed((!everything).then_some(folders));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_changes_the_status_matters() {
        let tree = Path::new(r"C:\code\app");
        let other = [PathBuf::from(r"D:\main\.git")];
        let told = |path: &str| matters(tree, &other, Path::new(path));
        for path in [
            r"C:\code\app\src\main.rs",
            r"C:\code\app\.git\index",
            r"C:\code\app\.git\HEAD",
            r"C:\code\app\.git\FETCH_HEAD",
            r"C:\code\app\.git\refs\heads\main",
            r"C:\code\app\.git\refs\remotes\origin\main",
            r"D:\main\.git\worktrees\app\index",
        ] {
            assert!(told(path), "{path}");
        }
        for path in [
            r"C:\code\app\.git\index.lock",
            r"C:\code\app\.git\objects\ab\cdef",
            r"C:\code\app\.git\logs\HEAD",
            r"C:\code\app\.git\refs\heads\main.lock",
            r"C:\code\app\node_modules\x\index.js",
            r"C:\code\other\file",
        ] {
            assert!(!told(path), "{path}");
        }
    }

    #[test]
    fn a_change_made_elsewhere_is_told() {
        let dir = tempfile::tempdir().unwrap();
        let refs = dir.path().join(".git/refs/remotes/origin");
        std::fs::create_dir_all(&refs).unwrap();
        let (tx, rx) = mpsc::channel();
        let _watcher = Watcher::repository(dir.path(), &[], Duration::from_millis(50), move || {
            let _ = tx.send(());
        })
        .unwrap();
        std::fs::write(refs.join("main"), "abc").unwrap();
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
    }

    #[test]
    fn a_folder_followed_can_be_moved() {
        let root = tempfile::tempdir().unwrap();
        let (tree, moved) = (root.path().join("demo"), root.path().join("moved"));
        std::fs::create_dir_all(tree.join(".git").join("refs")).unwrap();
        let _watcher = Watcher::repository(&tree, &[], Duration::from_millis(10), || {}).unwrap();
        std::fs::rename(&tree, &moved).unwrap();
        assert!(moved.join(".git").is_dir());
    }
}
