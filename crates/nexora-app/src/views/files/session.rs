//! What stays of the files open once NEXORA ends: the tabs of each project
//! with their cursor, and a copy of the changes not saved, given back at the
//! next start. Everything is written in `<data>/files-sessions/<project>`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{AppContext, Context, Window};
use serde::{Deserialize, Serialize};

use super::FilesView;

/// Typing pauses this long before the changes are copied.
const DELAY: Duration = Duration::from_secs(1);

/// A tab kept.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct SavedTab {
    pub(super) path: String,
    pub(super) pinned: bool,
    /// The cursor, from 1.
    pub(super) line: usize,
    pub(super) column: usize,
    /// In the second pane.
    #[serde(default)]
    pub(super) second: bool,
}

/// The tabs of a project.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Session {
    pub(super) tabs: Vec<SavedTab>,
    pub(super) active: usize,
    /// Two panes; true: one above the other.
    #[serde(default)]
    pub(super) down: Option<bool>,
    /// The tab shown in the pane that is not active.
    #[serde(default)]
    pub(super) beside: Option<usize>,
}

/// The changes not saved of a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Unsaved {
    pub(super) path: String,
    pub(super) text: String,
}

/// The folder of the sessions, in the data folder.
pub(crate) const DIR: &str = "files-sessions";
const SESSION: &str = "session.json";
const UNSAVED: &str = "unsaved-";

/// The folder of the session of a project.
#[derive(Clone, Debug)]
pub(super) struct Store {
    folder: PathBuf,
}

/// A stable name for the copy of a file: FNV-1a of its path.
fn name_of(path: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in path.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{UNSAVED}{hash:016x}.json")
}

fn write(path: &Path, value: &impl Serialize) -> std::io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(value)?)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

impl Store {
    /// The store of the project `project` (an identifier, nothing else
    /// makes a folder name).
    pub(super) fn new(data: &Path, project: &str) -> Option<Self> {
        nexora_core::Id::parse(project).ok()?;
        Some(Self {
            folder: data.join(DIR).join(project),
        })
    }

    /// The tabs and the changes kept; nothing when unreadable.
    pub(super) fn load(&self) -> (Session, Vec<Unsaved>) {
        let read = |path: &Path| std::fs::read(path).ok();
        let session = read(&self.folder.join(SESSION))
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        let mut unsaved: Vec<Unsaved> = std::fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(UNSAVED))
            .filter_map(|e| read(&e.path()))
            .filter_map(|data| serde_json::from_slice(&data).ok())
            .collect();
        unsaved.sort_by(|a, b| a.path.cmp(&b.path));
        (session, unsaved)
    }

    /// Writes the tabs and the changes; the copies of the files saved
    /// since are removed.
    pub(super) fn save(&self, session: &Session, unsaved: &[Unsaved]) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.folder)?;
        write(&self.folder.join(SESSION), session)?;
        let kept: Vec<String> = unsaved.iter().map(|u| name_of(&u.path)).collect();
        for (u, name) in unsaved.iter().zip(&kept) {
            write(&self.folder.join(name), u)?;
        }
        for entry in std::fs::read_dir(&self.folder)?.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(UNSAVED) && !kept.contains(&name) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        Ok(())
    }
}

impl FilesView {
    /// Writes the tabs and the changes not saved, once typing pauses.
    pub(super) fn persist_later(&mut self, cx: &mut Context<Self>) {
        let Some(store) = self.store.clone() else {
            return;
        };
        self.persisting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DELAY).await;
            let Ok((session, unsaved)) = this.update(cx, |this, cx| this.snapshot(cx)) else {
                return;
            };
            let written = cx
                .background_spawn(async move { store.save(&session, &unsaved) })
                .await;
            if let Err(e) = written {
                tracing::warn!(error = %e, "cannot keep the files open");
            }
        }));
    }

    /// The project goes to another window: what is open and not saved is
    /// written now, for the view made there.
    pub(crate) fn release(project: &str, cx: &mut gpui::App) {
        let Some(view) = cx.default_global::<super::Kept>().take(project) else {
            return;
        };
        view.update(cx, |this, cx| {
            this.persisting = None;
            let Some(store) = this.store.take().filter(|_| this.restored) else {
                return;
            };
            let (session, unsaved) = this.snapshot(cx);
            if let Err(e) = store.save(&session, &unsaved) {
                tracing::warn!(error = %e, "cannot keep the files open");
            }
        });
    }

    /// Lets go of a folder closed in the editor: its tabs are not kept.
    pub(crate) fn forget(folder: &str, data: &Path, cx: &mut gpui::App) {
        if let Some(view) = cx.default_global::<super::Kept>().take(folder) {
            view.update(cx, |this, _| {
                this.persisting = None;
                this.store = None;
            });
        }
        if let Some(store) = Store::new(data, folder)
            && let Err(e) = std::fs::remove_dir_all(&store.folder)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(error = %e, "the tabs of a folder closed are left");
        }
    }

    fn snapshot(&self, cx: &gpui::App) -> (Session, Vec<Unsaved>) {
        let mut unsaved = Vec::new();
        let tabs = self
            .tabs
            .iter()
            .map(|tab| {
                let preview = tab.preview.read(cx);
                let path = preview.path().to_string();
                if let Some(text) = preview.unsaved_text(cx) {
                    unsaved.push(Unsaved {
                        path: path.clone(),
                        text,
                    });
                }
                let (line, column) = preview.cursor(cx);
                SavedTab {
                    path,
                    pinned: tab.pinned,
                    line,
                    column,
                    second: tab.second,
                }
            })
            .collect();
        (
            Session {
                tabs,
                active: self.active,
                down: self.split.as_ref().map(|s| s.down),
                beside: self.split.as_ref().and_then(|_| self.shown_in(!self.side())),
            },
            unsaved,
        )
    }

    /// Opens the tabs left when NEXORA ended, with their changes.
    pub(super) fn restore_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(store) = self.store.clone() else {
            return;
        };
        let task = cx.background_spawn(async move { store.load() });
        cx.spawn_in(window, async move |this, cx| {
            let (session, unsaved) = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                // A file asked for meanwhile stays in front, where it is.
                let asked = this.active_preview().map(|p| p.read(cx).path().to_string());
                for tab in &session.tabs {
                    if this.tab_of(&tab.path, cx).is_some() {
                        continue;
                    }
                    let at = Some((tab.line.max(1), tab.column.max(1)));
                    // Pinned until all are open: the next one would replace it.
                    this.open(&tab.path, true, at, window, cx);
                }
                for tab in &session.tabs {
                    if let Some(index) = this.tab_of(&tab.path, cx) {
                        let asked = asked.as_ref() == Some(&tab.path);
                        this.tabs[index].second = tab.second;
                        this.tabs[index].pinned = tab.pinned || asked;
                    }
                }
                let active = session
                    .tabs
                    .get(session.active)
                    .and_then(|tab| this.tab_of(&tab.path, cx))
                    .unwrap_or_default();
                if let Some(down) = session.down {
                    this.active = active;
                    let beside = session
                        .beside
                        .and_then(|i| session.tabs.get(i))
                        .and_then(|tab| this.tab_of(&tab.path, cx));
                    this.restore_split(down, beside, cx);
                }
                for change in unsaved {
                    let index = if let Some(index) = this.tab_of(&change.path, cx) {
                        index
                    } else {
                        this.open(&change.path, true, None, window, cx);
                        this.active
                    };
                    this.tabs[index].pinned = true;
                    this.tabs[index]
                        .preview
                        .update(cx, |p, _| p.restore_later(change.text));
                }
                let active = asked.and_then(|path| this.tab_of(&path, cx)).unwrap_or(active);
                if !this.tabs.is_empty() {
                    this.activate(active, cx);
                }
                this.restored = true;
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_and_changes_come_back_and_saved_files_leave() {
        let dir = tempfile::tempdir().unwrap();
        let project = nexora_core::Id::new().to_string();
        assert!(Store::new(dir.path(), "../x").is_none());
        let store = Store::new(dir.path(), &project).unwrap();
        assert_eq!(store.load(), (Session::default(), Vec::new()));
        let session = Session {
            tabs: vec![SavedTab {
                path: "src/a.rs".into(),
                pinned: true,
                line: 3,
                column: 2,
                second: true,
            }],
            active: 0,
            down: Some(true),
            beside: Some(0),
        };
        let changes = |paths: &[&str]| -> Vec<Unsaved> {
            paths
                .iter()
                .map(|p| Unsaved {
                    path: (*p).into(),
                    text: format!("text of {p}"),
                })
                .collect()
        };
        store.save(&session, &changes(&["a.rs", "b.rs"])).unwrap();
        assert_eq!(store.load(), (session.clone(), changes(&["a.rs", "b.rs"])));
        store.save(&session, &changes(&["b.rs"])).unwrap();
        assert_eq!(store.load().1, changes(&["b.rs"]));
        assert_ne!(name_of("a.rs"), name_of("b.rs"));
        // Written before the panes.
        let old = r#"{"tabs":[{"path":"a","pinned":false,"line":1,"column":1}],"active":0}"#;
        let old: Session = serde_json::from_str(old).unwrap();
        assert!(old.down.is_none() && !old.tabs[0].second);
    }
}
