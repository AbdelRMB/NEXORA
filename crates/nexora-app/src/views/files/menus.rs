//! The menus of the files: a file or a folder, and what the tree shows.

use gpui::{AppContext, ClipboardItem, Context, Entity, Pixels, Point, Window};
use nexora_i18n::{Text, msg};
use nexora_widgets::IconName;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::toast::{ToastOptions, Toasts};

use super::run::file_command;
use super::{FilesEvent, FilesView, failed, run};
use crate::views::git::model::split_path;

fn item(id: &str, label: impl Into<Text>, icon: IconName) -> MenuItem {
    MenuItem::new(id.to_string(), label).icon(icon)
}

/// Where a file is, outside the tree.
fn place_entries() -> [MenuEntry; 2] {
    [
        item("reveal", msg!("files-reveal"), IconName::FolderOpen).into(),
        item("terminal", msg!("files-openTerminal"), IconName::SquareTerminal).into(),
    ]
}

fn path_entries() -> [MenuEntry; 2] {
    [
        item("path", msg!("files-copyPath"), IconName::Copy).into(),
        item("relative", msg!("files-copyRelative"), IconName::Copy).into(),
    ]
}

impl FilesView {
    /// The menu of a file or a folder.
    pub(super) fn open_menu(
        &mut self,
        path: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folder = self.is_folder(&path);
        let letter = self.marks.letter(&path);
        let mut entries: Vec<MenuEntry> = Vec::new();
        entries.push(item("new-file", msg!("files-newFile"), IconName::FilePlus).into());
        entries.push(item("new-folder", msg!("files-newFolder"), IconName::FolderPlus).into());
        entries.push(MenuEntry::Separator);
        if !folder {
            entries.push(item("system", msg!("files-openSystem"), IconName::ExternalLink).into());
            if !self.apart && file_command(&path).is_some() {
                let name = split_path(&path).1.to_string();
                entries.push(item("run", msg!("files-runFile", name = name), IconName::Play).into());
            }
        }
        entries.extend(place_entries());
        if folder {
            entries.push(item("search", msg!("files-searchIn"), IconName::FolderSearch).into());
        }
        entries.push(MenuEntry::Separator);
        entries.push(
            item("cut", msg!("files-cut"), IconName::Scissors)
                .shortcut("Ctrl+X")
                .into(),
        );
        entries.push(
            item("copy", msg!("files-copyItem"), IconName::Copy)
                .shortcut("Ctrl+C")
                .into(),
        );
        entries.push(self.paste_entry(cx));
        entries.push(item("duplicate", msg!("files-duplicate"), IconName::CopyPlus).into());
        entries.push(MenuEntry::Separator);
        entries.extend(path_entries());
        if !folder && !self.apart {
            entries.push(MenuEntry::Separator);
            let favorite = if self.favorites.contains(&path) {
                msg!("files-unfavorite")
            } else {
                msg!("files-favorite")
            };
            entries.push(item("favorite", favorite, IconName::Star).into());
        }
        if self.marks.git && !folder {
            entries.push(MenuEntry::Separator);
            // These two are in the Git tab of a project.
            if !self.apart {
                entries.push(
                    item("changes", msg!("files-showChanges"), IconName::FileDiff)
                        .disabled(letter.is_none())
                        .into(),
                );
                // A new file has no history yet.
                entries.push(
                    item("history", msg!("files-showHistory"), IconName::History)
                        .disabled(letter == Some('?'))
                        .into(),
                );
            }
            entries.push(
                item("blame", msg!("files-showBlame"), IconName::GitCommitHorizontal)
                    .disabled(matches!(letter, Some('?' | 'A' | 'D')))
                    .into(),
            );
        }
        entries.push(MenuEntry::Separator);
        entries.push(
            item("rename", msg!("files-rename"), IconName::Pencil)
                .shortcut("F2")
                .into(),
        );
        entries.push(
            item("trash", msg!("files-trash"), IconName::Trash2)
                .shortcut("Delete")
                .danger()
                .into(),
        );
        self.show_menu(path, entries, at, window, cx);
    }

    /// The menu of the project itself: a right click where no file is.
    pub(super) fn open_blank_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let mut entries: Vec<MenuEntry> = vec![
            item("new-file", msg!("files-newFile"), IconName::FilePlus).into(),
            item("new-folder", msg!("files-newFolder"), IconName::FolderPlus).into(),
            self.paste_entry(cx),
            MenuEntry::Separator,
        ];
        entries.extend(place_entries());
        entries.push(item("search", msg!("files-searchIn"), IconName::FolderSearch).into());
        entries.push(MenuEntry::Separator);
        entries.push(item("path", msg!("files-copyPath"), IconName::Copy).into());
        entries.push(MenuEntry::Separator);
        entries.extend(self.display_entries());
        self.show_menu(String::new(), entries, at, window, cx);
    }

    fn show_menu(
        &mut self,
        path: String,
        entries: Vec<MenuEntry>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.target = path;
        self.menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(at, window, cx);
        });
    }

    fn paste_entry(&self, cx: &gpui::App) -> MenuEntry {
        item("paste", msg!("files-paste"), IconName::ClipboardPaste)
            .shortcut("Ctrl+V")
            .disabled(!self.can_paste(cx))
            .into()
    }

    /// What the tree shows, and reading it again.
    fn display_entries(&self) -> Vec<MenuEntry> {
        let shown = |id, label, on: bool| item(id, label, if on { IconName::Eye } else { IconName::EyeOff });
        let mut entries: Vec<MenuEntry> =
            vec![shown("hidden", msg!("files-showHidden"), self.state.hidden).into()];
        if self.marks.git {
            entries.push(shown("ignored", msg!("files-showIgnored"), self.state.ignored).into());
        }
        entries.extend([
            MenuEntry::Separator,
            item("collapse", msg!("files-collapse"), IconName::Folder).into(),
            item("reload", msg!("files-reload"), IconName::RefreshCw).into(),
        ]);
        entries
    }

    pub(super) fn on_menu(
        &mut self,
        menu: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = self.target.clone();
        let (files, project) = (self.files.clone(), self.project.clone());
        match chosen.0.as_ref() {
            "system" => self.open_system(path, window, cx),
            "reveal" => run(move || files.reveal(&project, &path), cx),
            "path" => {
                let task = cx.background_spawn(async move { files.full_path(&project, &path) });
                cx.spawn(async move |_, cx| {
                    let result = task.await;
                    cx.update(|cx| match result {
                        Ok(full) => copied(full.to_string_lossy().into_owned(), cx),
                        Err(e) => failed(&e, cx),
                    });
                })
                .detach();
            }
            "relative" => copied(path, cx),
            "favorite" => self.set_favorite(path, cx),
            "new-file" => self.ask_new(self.folder_for(&path), false, window, cx),
            "new-folder" => self.ask_new(self.folder_for(&path), true, window, cx),
            "cut" => self.take(path, true, cx),
            "copy" => self.take(path, false, cx),
            "paste" => self.paste(self.folder_for(&path), cx),
            "search" => self.search_in(&path, window, cx),
            "terminal" => self.open_terminal(self.folder_for(&path), window, cx),
            "run" => self.run_file(&path, window, cx),
            "rename" => self.ask_rename(path, window, cx),
            "duplicate" => self.duplicate(path, cx),
            "trash" => self.ask_trash(path, window, cx),
            "changes" => cx.emit(FilesEvent::Changes(path)),
            "history" => cx.emit(FilesEvent::History(path)),
            "blame" => {
                self.open(&path, false, None, window, cx);
                if let Some(tab) = self.tabs.get(self.active) {
                    tab.preview.update(cx, super::preview::FilePreview::show_blame);
                }
            }
            _ => self.on_options(menu, chosen, window, cx),
        }
    }

    /// Opens a terminal of NEXORA in a folder of the project.
    fn open_terminal(&self, folder: String, window: &mut Window, cx: &mut Context<Self>) {
        let (files, project) = (self.files.clone(), self.project.clone());
        // A terminal of no project, outside of them.
        let id = if self.apart {
            String::new()
        } else {
            project.clone()
        };
        let task = cx.background_spawn(async move { files.full_path(&project, &folder) });
        cx.spawn_in(window, async move |_, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| match result {
                Ok(dir) => crate::shell::open_terminal_at(&id, dir, window, cx),
                Err(e) => failed(&e, cx),
            });
        })
        .detach();
    }

    /// Opens a file with the application of Windows; what may run asks
    /// first.
    pub(super) fn open_system(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let (files, project) = (self.files.clone(), self.project.clone());
        let asked = path.clone();
        let task = cx.background_spawn(async move { files.open_default(&project, &path, false) });
        cx.spawn_in(window, async move |this, cx| {
            let Err(e) = task.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                if e.params().get("field").is_some_and(|f| f == "program") {
                    this.ask_run(asked, window, cx);
                } else {
                    failed(&e, cx);
                }
            });
        })
        .detach();
    }

    fn ask_run(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let name = split_path(&path).1.to_string();
        let mut spec = Confirmation::new(msg!("files-runTitle", name = name), msg!("files-run"));
        spec.description = Some(msg!("files-runDescription").into());
        spec.consequences = vec![Text::data(path.clone())];
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let done = cx.subscribe(
            &dialog,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.dialog = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    let (files, project, path) = (this.files.clone(), this.project.clone(), path.clone());
                    run(move || files.open_default(&project, &path, true), cx);
                }
                cx.notify();
            },
        );
        self.dialog = Some((dialog, done));
        cx.notify();
    }

    pub(super) fn open_options(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let entries = self.display_entries();
        self.options.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(at, window, cx);
        });
    }

    pub(super) fn on_options(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match chosen.0.as_ref() {
            "hidden" => self.state.hidden = !self.state.hidden,
            "ignored" => self.state.ignored = !self.state.ignored,
            "collapse" => {
                self.tree.update(cx, nexora_widgets::tree::TreeView::collapse_all);
                return;
            }
            "reload" => {
                self.reload(cx);
                return;
            }
            _ => return,
        }
        self.save();
        self.refresh(cx);
    }
}

fn copied(text: String, cx: &mut gpui::App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    Toasts::success(msg!("files-pathCopied"), ToastOptions::default(), cx);
}
