//! Files and folders cut, copied, pasted and dragged in the tree, or
//! brought from the Explorer, and the keys of the tree. A move by the mouse
//! is confirmed: a drag slips easily.

use std::path::PathBuf;

use gpui::{AppContext, ClipboardEntry, ClipboardItem, Context, KeyDownEvent, SharedString, Window};
use nexora_core::AppError;
use nexora_files::parent_of;
use nexora_i18n::{Text, msg};
use nexora_ui::dnd::dropped_paths;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};

use super::FilesView;
use super::state::Node;
use crate::views::git::model::split_path;
use crate::views::tasks::detail::failed;

/// What was cut or copied in the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Clip {
    path: String,
    cut: bool,
}

/// What a paste brings.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Pasted {
    /// Copied in the Explorer.
    Files(Vec<PathBuf>),
    Clip(Clip),
}

impl FilesView {
    /// The folder where what is done on `path` goes: itself, or the one it
    /// is in.
    pub(super) fn folder_for(&self, path: &str) -> String {
        if path.is_empty() || self.is_folder(path) {
            path.to_string()
        } else {
            parent_of(path).to_string()
        }
    }

    pub(super) fn take(&mut self, path: String, cut: bool, cx: &mut Context<Self>) {
        // Replaces files copied in the Explorer: the last copy is pasted.
        cx.write_to_clipboard(ClipboardItem::new_string(path.clone()));
        self.clip = Some(Clip { path, cut });
    }

    fn pasted(&self, cx: &gpui::App) -> Option<Pasted> {
        let files = cx.read_from_clipboard().and_then(|item| {
            item.entries().iter().find_map(|entry| match entry {
                ClipboardEntry::ExternalPaths(paths) => Some(dropped_paths(paths)),
                _ => None,
            })
        });
        match files.filter(|f| !f.is_empty()) {
            Some(files) => Some(Pasted::Files(files)),
            None => self.clip.clone().map(Pasted::Clip),
        }
    }

    pub(super) fn can_paste(&self, cx: &gpui::App) -> bool {
        self.pasted(cx).is_some()
    }

    pub(super) fn paste(&mut self, folder: String, cx: &mut Context<Self>) {
        match self.pasted(cx) {
            Some(Pasted::Files(paths)) => self.import(paths, folder, cx),
            Some(Pasted::Clip(Clip { path, cut: true })) => self.move_into(path, folder, cx),
            Some(Pasted::Clip(Clip { path, cut: false })) => {
                let (files, project) = (self.files.clone(), self.project.clone());
                let into = folder.clone();
                bring(
                    folder,
                    move || files.copy_into(&project, &path, &into).map(Some),
                    cx,
                );
            }
            None => {}
        }
    }

    pub(super) fn import(&mut self, paths: Vec<PathBuf>, folder: String, cx: &mut Context<Self>) {
        let (files, project) = (self.files.clone(), self.project.clone());
        let into = folder.clone();
        bring(folder, move || files.import(&project, &paths, &into), cx);
    }

    fn move_into(&mut self, path: String, folder: String, cx: &mut Context<Self>) {
        let (files, project) = (self.files.clone(), self.project.clone());
        let (old, into) = (path.clone(), folder.clone());
        let task = cx.background_spawn(async move { files.move_into(&project, &path, &into) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(new) => {
                    this.clip = None;
                    this.renamed(&old, &new, cx);
                    this.reveal_row(&folder, new, cx);
                }
                Err(e) => failed(&e, cx),
            });
        })
        .detach();
    }

    fn reveal_row(&mut self, folder: &str, path: String, cx: &mut Context<Self>) {
        self.open_folder(folder, cx);
        let id = SharedString::from(path);
        self.tree.update(cx, |t, cx| t.set_selected(Some(id), cx));
    }

    /// The folder under what is dropped; `None` where nothing goes.
    pub(super) fn drop_folder(&self, onto: Option<&SharedString>) -> Option<String> {
        match onto.map(|id| Node::parse(id)) {
            None => Some(String::new()),
            Some(Node::Path(path)) => Some(self.folder_for(&path)),
            Some(Node::Title) => None,
        }
    }

    /// Asks before moving a row dropped on another.
    pub(super) fn ask_move(
        &mut self,
        id: &SharedString,
        onto: Option<&SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Node::Path(path), Some(folder)) = (Node::parse(id), self.drop_folder(onto)) else {
            return;
        };
        if parent_of(&path) == folder || path == folder {
            return;
        }
        let name = split_path(&path).1.to_string();
        let mut spec = Confirmation::new(msg!("files-moveTitle", name = name), msg!("files-move"));
        spec.description = Some(
            if folder.is_empty() {
                msg!("files-inProject")
            } else {
                msg!("files-inFolder", folder = folder.clone())
            }
            .into(),
        );
        spec.consequences = vec![Text::data(path.clone())];
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let done = cx.subscribe(
            &dialog,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.dialog = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    this.move_into(path.clone(), folder.clone(), cx);
                }
                cx.notify();
            },
        );
        self.dialog = Some((dialog, done));
        cx.notify();
    }

    /// The keys of the tree, as in VS Code: F2, Delete, Ctrl+C, X and V.
    pub(super) fn on_tree_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = event.keystroke.modifiers;
        if m.alt || m.shift || m.platform {
            return;
        }
        let path = match self.tree.read(cx).focused().map(|id| Node::parse(id)) {
            Some(Node::Path(path)) => Some(path),
            _ => None,
        };
        match (event.keystroke.key.as_str(), m.control, path) {
            ("f2", false, Some(path)) => self.ask_rename(path, window, cx),
            ("delete", false, Some(path)) => self.ask_trash(path, window, cx),
            ("c", true, Some(path)) => self.take(path, false, cx),
            ("x", true, Some(path)) => self.take(path, true, cx),
            ("v", true, path) => {
                let folder = self.folder_for(&path.unwrap_or_default());
                self.paste(folder, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}

/// Runs a copy into `folder`, then selects what it gives.
fn bring(
    folder: String,
    work: impl FnOnce() -> Result<Option<String>, AppError> + Send + 'static,
    cx: &mut Context<FilesView>,
) {
    let task = cx.background_spawn(async move { work() });
    cx.spawn(async move |this, cx| {
        let result = task.await;
        let _ = this.update(cx, |this, cx| match result {
            Ok(Some(path)) => this.reveal_row(&folder, path, cx),
            Ok(None) => {}
            Err(e) => failed(&e, cx),
        });
    })
    .detach();
}
