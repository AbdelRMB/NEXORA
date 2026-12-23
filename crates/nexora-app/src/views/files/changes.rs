//! What changes the tree: a new file or folder, a new name, a copy, the
//! recycle bin. A name is asked, the recycle bin is confirmed, and the file
//! shown follows its new name.

use gpui::{AppContext, Context, SharedString, Window};
use nexora_core::ErrorCode;
use nexora_files::parent_of;
use nexora_i18n::{Msg, Text, msg};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};

use super::FilesView;
use super::state::Node;
use crate::views::git::model::split_path;
use crate::views::projects::name_dialog::{NameDialog, NameSpec, Named};
use crate::views::tasks::detail::failed;

/// Longest name typed, in characters (the longest Windows accepts).
const MAX_NAME: usize = 255;

/// What a name is asked for.
#[derive(Clone, Debug)]
enum Naming {
    /// A new file (`false`) or folder (`true`) in this folder.
    New(String, bool),
    /// Another name for this file or folder.
    Rename(String),
}

/// Whether `path` may be typed for a new item: names Windows accepts, with
/// the folders to create before the last one.
fn valid_path(path: &str) -> bool {
    path.split(['/', '\\'])
        .all(|name| !name.is_empty() && name != "." && valid_name(name))
}

/// Whether a name may be given to a file on Windows: what the domain checks
/// again, said as it is typed.
fn valid_name(name: &str) -> bool {
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
        "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let base = name.split('.').next().unwrap_or(name).trim_end();
    !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !name.ends_with('.')
        && name != ".."
        && !name.eq_ignore_ascii_case(".git")
        && !RESERVED.contains(&base.to_uppercase().as_str())
}

impl FilesView {
    /// The folder where a new item goes: the one selected, or the folder
    /// of the file selected, or the project.
    pub(super) fn target_folder(&self, cx: &gpui::App) -> String {
        match self.tree.read(cx).selected().map(|id| Node::parse(id)) {
            Some(Node::Path(path)) if self.is_folder(&path) => path,
            Some(Node::Path(path)) => parent_of(&path).to_string(),
            _ => String::new(),
        }
    }

    /// Asks for the name of a new file or folder in `folder`.
    pub(super) fn ask_new(
        &mut self,
        folder: String,
        is_folder: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = if is_folder {
            msg!("files-newFolder")
        } else {
            msg!("files-newFile")
        };
        let place = match (folder.is_empty(), is_folder) {
            (true, true) => msg!("files-inProject"),
            (false, true) => msg!("files-inFolder", folder = folder.clone()),
            (true, false) => msg!("files-newInProject"),
            (false, false) => msg!("files-newInFolder", folder = folder.clone()),
        };
        self.ask_name(
            Naming::New(folder, is_folder),
            title,
            Some(place),
            msg!("files-create"),
            None,
            window,
            cx,
        );
    }

    /// Asks for another name for `path`.
    pub(super) fn ask_rename(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let name = split_path(&path).1.to_string();
        self.ask_name(
            Naming::Rename(path),
            msg!("files-renameTitle", name = name.clone()),
            None,
            msg!("files-renameConfirm"),
            Some(name),
            window,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments, reason = "the parts of the dialog")]
    fn ask_name(
        &mut self,
        naming: Naming,
        title: Msg,
        description: Option<Msg>,
        confirm: Msg,
        value: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let spec = NameSpec {
            title,
            description,
            label: msg!("files-name"),
            confirm,
            max: MAX_NAME,
            note: None,
            option: None,
            check: Some(match &naming {
                Naming::New(..) => (valid_path, msg!("files-pathInvalid")),
                Naming::Rename(_) => (valid_name, msg!("files-nameInvalid")),
            }),
        };
        let dialog = cx.new(|cx| NameDialog::new(spec, window, cx));
        if let Some(value) = value {
            dialog.update(cx, |d, cx| d.set_value(&value, window, cx));
        }
        let done = cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, _, named: &Named, window, cx| {
                this.naming = None;
                if let Some(name) = named.0.clone() {
                    this.apply(naming.clone(), name, window, cx);
                }
                cx.notify();
            },
        );
        self.naming = Some((dialog, done));
        cx.notify();
    }

    fn apply(&mut self, naming: Naming, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let (files, project) = (self.files.clone(), self.project.clone());
        let work = naming.clone();
        let task = cx.background_spawn(async move {
            match work {
                Naming::New(folder, is_folder) => files.create(&project, &folder, &name, is_folder),
                Naming::Rename(path) => files.rename(&project, &path, &name),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(path) => match naming {
                    Naming::New(_, is_folder) => this.created(&path, is_folder, window, cx),
                    Naming::Rename(old) => this.renamed(&old, &path, cx),
                },
                Err(e) => failed(&e, cx),
            });
        })
        .detach();
    }

    /// Opens the folder of what was created, and shows a new file.
    fn created(&mut self, path: &str, is_folder: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.open_folder(parent_of(path), cx);
        let id = SharedString::from(path.to_string());
        self.tree.update(cx, |t, cx| t.set_selected(Some(id.clone()), cx));
        if is_folder {
            self.tree.update(cx, |t, cx| t.expand([id], cx));
            self.read(vec![path.to_string()], cx);
        } else {
            self.open(path, true, None, window, cx);
        }
    }

    /// The files open follow their new name, or the one of their folder.
    pub(super) fn renamed(&mut self, old: &str, new: &str, cx: &mut Context<Self>) {
        if old != new {
            // What was read under the old name is not there any more.
            self.folders.retain(|path, _| moved(path, old).is_none());
        }
        let id = SharedString::from(new.to_string());
        self.tree.update(cx, |t, cx| t.set_selected(Some(id), cx));
        for tab in &self.tabs {
            let preview = tab.preview.read(cx);
            // Text typed and not saved stays on screen, under the old name.
            if let Some(rest) = moved(preview.path(), old)
                && !preview.is_modified(cx)
            {
                let path = format!("{new}{rest}");
                tab.preview.update(cx, |p, cx| p.show(&path, cx));
            }
        }
        cx.notify();
    }

    /// Makes sure `folder` and those it is in are open and read.
    pub(super) fn open_folder(&mut self, folder: &str, cx: &mut Context<Self>) {
        let mut ids = Vec::new();
        let mut at = folder;
        while !at.is_empty() {
            ids.push(SharedString::from(at.to_string()));
            at = parent_of(at);
        }
        let unread: Vec<String> = ids
            .iter()
            .map(ToString::to_string)
            .filter(|path| !self.folders.contains_key(path))
            .collect();
        self.tree.update(cx, |t, cx| t.expand(ids, cx));
        if !unread.is_empty() {
            self.read(unread, cx);
        }
    }

    /// Copies a file or a folder beside it.
    pub(super) fn duplicate(&mut self, path: String, cx: &mut Context<Self>) {
        let (files, project) = (self.files.clone(), self.project.clone());
        let task = cx.background_spawn(async move { files.duplicate(&project, &path) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(copy) => {
                    let id = SharedString::from(copy);
                    this.tree.update(cx, |t, cx| t.set_selected(Some(id), cx));
                }
                Err(e) => failed(&e, cx),
            });
        })
        .detach();
    }

    /// Asks before sending a file or a folder to the recycle bin.
    pub(super) fn ask_trash(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let is_folder = self.is_folder(&path);
        let name = split_path(&path).1.to_string();
        let mut spec = Confirmation::new(
            if is_folder {
                msg!("files-trashFolderTitle", name = name)
            } else {
                msg!("files-trashFileTitle", name = name)
            },
            msg!("files-trash"),
        );
        spec.description = Some(msg!("files-trashDescription").into());
        spec.consequences = vec![Text::data(path.clone())];
        spec.danger = true;
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let done = cx.subscribe(
            &dialog,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.dialog = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    this.trash(path.clone(), cx);
                }
                cx.notify();
            },
        );
        self.dialog = Some((dialog, done));
        cx.notify();
    }

    fn trash(&mut self, path: String, cx: &mut Context<Self>) {
        let (files, project) = (self.files.clone(), self.project.clone());
        let gone = path.clone();
        let task = cx.background_spawn(async move { files.trash(&project, &path) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| match result {
                // Its tabs close: the file is gone.
                Ok(()) => {
                    while let Some(index) = this
                        .tabs
                        .iter()
                        .position(|t| moved(t.preview.read(cx).path(), &gone).is_some())
                    {
                        this.close(index, cx);
                    }
                }
                // Declined in the warning of Windows.
                Err(e) if e.code() == ErrorCode::Cancelled => {}
                Err(e) => failed(&e, cx),
            });
        })
        .detach();
    }
}

/// What follows `old` in `path` when `path` is `old` or inside it.
fn moved<'a>(path: &'a str, old: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(old)?;
    (rest.is_empty() || rest.starts_with('/')).then_some(rest)
}

#[cfg(test)]
mod tests {
    use super::{moved, valid_name, valid_path};

    #[test]
    fn names_windows_refuses_are_told() {
        for ok in ["a.txt", ".env", "Dockerfile", "console.log", "a b"] {
            assert!(valid_name(ok), "{ok}");
        }
        for bad in [
            "a/b", r"a\b", "a:b", "a?", "a.", "..", "CON", "nul.txt", "con.d", ".git",
        ] {
            assert!(!valid_name(bad), "{bad}");
        }
    }

    #[test]
    fn a_new_item_may_be_typed_with_its_folders() {
        for ok in ["a.ts", "ui/button.ts", r"ui\button.ts", ".github/a.yml"] {
            assert!(valid_path(ok), "{ok}");
        }
        for bad in ["/a", "a/", "a//b", "../a", "a/./b", "con/a", "a?/b"] {
            assert!(!valid_path(bad), "{bad}");
        }
    }

    #[test]
    fn what_is_inside_a_renamed_folder_follows_it() {
        assert_eq!(moved("src/a.rs", "src"), Some("/a.rs"));
        assert_eq!(moved("src", "src"), Some(""));
        assert_eq!(moved("srcs/a.rs", "src"), None);
    }
}
