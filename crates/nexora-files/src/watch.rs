//! Watches the whole folder of one project (the one shown) and tells which
//! folders changed.

use std::collections::BTreeSet;
use std::path::Path;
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
                let _ = tx.send(Some(parent_of(&path).to_string()));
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
