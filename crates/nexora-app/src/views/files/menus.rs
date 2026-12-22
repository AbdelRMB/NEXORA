//! The menus of the files: a file or a folder, and what the tree shows.

use gpui::{AppContext, ClipboardItem, Context, Entity, Pixels, Point, Window};
use nexora_i18n::{Text, msg};
use nexora_widgets::IconName;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::toast::{ToastOptions, Toasts};

use super::{FilesEvent, FilesView, failed, run};
use crate::views::git::model::split_path;

fn item(id: &str, label: impl Into<Text>, icon: IconName) -> MenuItem {
    MenuItem::new(id.to_string(), label).icon(icon)
}

impl FilesView {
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
        if !folder {
            entries.push(item("editor", msg!("files-openEditor"), IconName::Code).into());
            entries.push(item("system", msg!("files-openSystem"), IconName::ExternalLink).into());
        }
        entries.push(item("reveal", msg!("files-reveal"), IconName::FolderOpen).into());
        entries.push(MenuEntry::Separator);
        if folder {
            entries.push(item("new-file", msg!("files-newFile"), IconName::FilePlus).into());
            entries.push(item("new-folder", msg!("files-newFolder"), IconName::FolderPlus).into());
        }
        entries.push(item("rename", msg!("files-rename"), IconName::Pencil).into());
        entries.push(item("duplicate", msg!("files-duplicate"), IconName::CopyPlus).into());
        entries.push(MenuEntry::Separator);
        entries.push(item("path", msg!("files-copyPath"), IconName::Copy).into());
        entries.push(item("relative", msg!("files-copyRelative"), IconName::Copy).into());
        if !folder {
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
        entries.push(MenuEntry::Separator);
        entries.push(
            item("trash", msg!("files-trash"), IconName::Trash2)
                .danger()
                .into(),
        );
        self.target = path;
        self.menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(at, window, cx);
        });
    }

    pub(super) fn on_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = self.target.clone();
        let (files, project) = (self.files.clone(), self.project.clone());
        match chosen.0.as_ref() {
            "editor" => self.edit(path, 0, cx),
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
            "new-file" => self.ask_new(path, false, window, cx),
            "new-folder" => self.ask_new(path, true, window, cx),
            "rename" => self.ask_rename(path, window, cx),
            "duplicate" => self.duplicate(path, cx),
            "trash" => self.ask_trash(path, window, cx),
            "changes" => cx.emit(FilesEvent::Changes(path)),
            "history" => cx.emit(FilesEvent::History(path)),
            _ => {}
        }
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
