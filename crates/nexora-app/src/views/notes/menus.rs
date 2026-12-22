//! The menus and dialogs of the notes: a folder, a note, where to move
//! them, the filter by tag.

use gpui::{AppContext, Context, Entity, Pixels, Point, Window};
use nexora_core::{AppError, ErrorCode};
use nexora_i18n::{Text, msg};
use nexora_notes::Change;
use nexora_widgets::IconName;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::toast::{ToastOptions, Toasts};

use super::state::{Place, paths, within};
use super::{Focus, NotesView, Pick, failed, run};
use crate::views::projects::name_dialog::{NameDialog, NameSpec, Named};

/// Longest name of a folder, in characters.
const MAX_FOLDER: usize = 100;

fn item(id: &str, label: impl Into<Text>, icon: IconName) -> MenuItem {
    MenuItem::new(id.to_string(), label).icon(icon)
}

/// Changes folders in the background; a name already used is told so.
fn run_folder(work: impl FnOnce() -> Result<(), AppError> + Send + 'static, cx: &mut Context<NotesView>) {
    let task = cx.background_spawn(async move { work() });
    cx.spawn(async move |_, cx| {
        if let Err(e) = task.await {
            cx.update(|cx| {
                if e.code() == ErrorCode::Conflict {
                    Toasts::error(msg!("notes-folderTaken"), ToastOptions::default(), cx);
                } else {
                    failed(&e, cx);
                }
            });
        }
    })
    .detach();
}

impl NotesView {
    pub(super) fn open_folder_menu(
        &mut self,
        id: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.target = id;
        self.menu_at = at;
        let entries = vec![
            item("note", msg!("notes-new"), IconName::Plus).into(),
            item("folder", msg!("notes-newSubfolder"), IconName::FolderPlus).into(),
            MenuEntry::Separator,
            item("rename", msg!("notes-rename"), IconName::Pencil).into(),
            item("move", msg!("notes-move"), IconName::Folder).into(),
            MenuEntry::Separator,
            item("delete", msg!("notes-deleteFolder"), IconName::Trash2)
                .danger()
                .into(),
        ];
        self.folder_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(at, window, cx);
        });
    }

    pub(super) fn on_folder_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = self.target.clone();
        match chosen.0.as_ref() {
            "note" => {
                self.go(Place::Folder(id), cx);
                self.create(cx);
            }
            "folder" => self.ask_folder(Some(id), window, cx),
            "rename" => self.ask_folder_name(id, window, cx),
            "move" => self.open_folders(Pick::Folder(id), window, cx),
            "delete" => self.ask_delete_folder(id, window, cx),
            _ => {}
        }
    }

    pub(super) fn open_note_menu(
        &mut self,
        id: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(note) = self.catalogue.notes.iter().find(|n| n.id == id) else {
            return;
        };
        let favorite = if note.favorite {
            msg!("notes-unfavorite")
        } else {
            msg!("notes-favorite")
        };
        let pin = if note.pinned {
            msg!("notes-unpin")
        } else {
            msg!("notes-pin")
        };
        let entries = vec![
            item("favorite", favorite, IconName::Star).into(),
            item("pin", pin, IconName::Pin).into(),
            item("move", msg!("notes-move"), IconName::Folder).into(),
            item("link", msg!("notes-copyLink"), IconName::Link).into(),
            item("history", msg!("notes-history"), IconName::History).into(),
            MenuEntry::Separator,
            item("delete", msg!("notes-delete"), IconName::Trash2)
                .danger()
                .into(),
        ];
        self.target = id;
        self.menu_at = at;
        self.note_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(at, window, cx);
        });
    }

    pub(super) fn on_note_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = self.target.clone();
        let Some(note) = self.catalogue.notes.iter().find(|n| n.id == id) else {
            return;
        };
        let change = match chosen.0.as_ref() {
            "favorite" => Change::Favorite(!note.favorite),
            "pin" => Change::Pinned(!note.pinned),
            "link" => {
                let link = format!("[[{}]]", note.title);
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(link));
                Toasts::success(msg!("notes-linkCopied"), ToastOptions::default(), cx);
                return;
            }
            "history" => {
                self.open(&id, Focus::History, window, cx);
                return;
            }
            "move" => {
                self.open_folders(Pick::Notes(vec![id]), window, cx);
                return;
            }
            _ => {
                self.delete(vec![id], cx);
                return;
            }
        };
        let notes = self.notes.clone();
        run(move || notes.update(&[id], &[change]), cx);
    }

    /// The folders where `pick` can go.
    fn open_folders(&mut self, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        let folders = &self.catalogue.folders;
        let mut entries: Vec<MenuEntry> = vec![item("", msg!("notes-noFolder"), IconName::Inbox).into()];
        entries.extend(
            paths(folders)
                .into_iter()
                .filter(|(id, _)| match &pick {
                    // Not into itself.
                    Pick::Folder(moved) => !within(folders, id, moved),
                    _ => true,
                })
                .map(|(id, path)| item(&id, Text::data(path), IconName::Folder).into()),
        );
        self.pick = pick;
        let at = self.menu_at;
        self.pick_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(at, window, cx);
        });
    }

    pub(super) fn open_tag_filter(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let mut entries: Vec<MenuEntry> = vec![
            item(
                "",
                msg!("notes-anyTag"),
                if self.tag.is_none() {
                    IconName::Check
                } else {
                    IconName::Tag
                },
            )
            .into(),
        ];
        // Only the tags the notes have.
        entries.extend(
            self.catalogue
                .tags
                .iter()
                .filter(|t| {
                    self.catalogue
                        .notes
                        .iter()
                        .any(|n| self.of_project(n) && n.tags.iter().any(|g| g.id == t.tag.id))
                })
                .map(|t| {
                    let icon = if self.tag.as_ref() == Some(&t.tag.id) {
                        IconName::Check
                    } else {
                        IconName::Tag
                    };
                    item(&t.tag.id, Text::data(t.tag.name.clone()), icon).into()
                }),
        );
        self.pick = Pick::Tag;
        self.pick_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(at, window, cx);
        });
    }

    pub(super) fn on_pick_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = (!chosen.0.is_empty()).then(|| chosen.0.to_string());
        let notes = self.notes.clone();
        match self.pick.clone() {
            Pick::Tag => {
                self.tag = id;
                self.refresh(cx);
            }
            Pick::Notes(moved) => run(move || notes.update(&moved, &[Change::Folder(id)]), cx),
            Pick::Folder(moved) => run_folder(move || notes.move_folder(&moved, id.as_deref()), cx),
        }
    }

    fn folder_spec(title: nexora_i18n::Msg, confirm: nexora_i18n::Msg) -> NameSpec {
        NameSpec {
            title,
            description: None,
            label: msg!("notes-folderName"),
            confirm,
            max: MAX_FOLDER,
            note: None,
            option: None,
            check: None,
        }
    }

    /// Asks for the name of a new folder, in `parent`.
    pub(super) fn ask_folder(&mut self, parent: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let title = if parent.is_some() {
            msg!("notes-newSubfolder")
        } else {
            msg!("notes-newFolder")
        };
        let spec = Self::folder_spec(title, msg!("notes-create"));
        let dialog = cx.new(|cx| NameDialog::new(spec, window, cx));
        let done = cx.subscribe(&dialog, move |this: &mut Self, _, named: &Named, cx| {
            this.naming = None;
            if let Some(name) = named.0.clone() {
                let (notes, parent) = (this.notes.clone(), parent.clone());
                run_folder(
                    move || notes.create_folder(&name, parent.as_deref()).map(drop),
                    cx,
                );
            }
            cx.notify();
        });
        self.naming = Some((dialog, done));
        cx.notify();
    }

    fn ask_folder_name(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.catalogue.folders.iter().find(|f| f.id == id) else {
            return;
        };
        let name = folder.name.clone();
        let spec = Self::folder_spec(msg!("notes-renameFolder"), msg!("notes-renameConfirm"));
        let dialog = cx.new(|cx| NameDialog::new(spec, window, cx));
        dialog.update(cx, |d, cx| d.set_value(&name, window, cx));
        let done = cx.subscribe(&dialog, move |this: &mut Self, _, named: &Named, cx| {
            this.naming = None;
            if let Some(name) = named.0.clone() {
                let (notes, id) = (this.notes.clone(), id.clone());
                run_folder(move || notes.rename_folder(&id, &name), cx);
            }
            cx.notify();
        });
        self.naming = Some((dialog, done));
        cx.notify();
    }

    fn ask_delete_folder(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.catalogue.folders.iter().find(|f| f.id == id) else {
            return;
        };
        let place = Place::Folder(id.clone());
        let count = self
            .catalogue
            .notes
            .iter()
            .filter(|n| self.in_place(n, &place))
            .count();
        let mut spec = Confirmation::new(
            msg!("notes-deleteFolderTitle", name = folder.name.clone()),
            msg!("notes-deleteFolder"),
        );
        if count > 0 {
            spec.description = Some(msg!("notes-deleteFolderDescription", count = count).into());
            spec.option = Some((msg!("notes-deleteFolderNotes").into(), false));
        }
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let done = cx.subscribe(
            &dialog,
            move |this: &mut Self, dialog, outcome: &ConfirmOutcome, cx| {
                let with_notes = dialog.read(cx).option_checked();
                this.dialog = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    let (notes, id) = (this.notes.clone(), id.clone());
                    run(move || notes.delete_folder(&id, with_notes), cx);
                }
                cx.notify();
            },
        );
        self.dialog = Some((dialog, done));
        cx.notify();
    }

    pub(super) fn ask_empty_trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(msg!("notes-emptyTrashTitle"), msg!("notes-emptyTrash"));
        spec.description = Some(msg!("notes-emptyTrashDescription", count = self.trash.len()).into());
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let done = cx.subscribe(&dialog, |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
            this.dialog = None;
            if *outcome == ConfirmOutcome::Confirmed {
                let notes = this.notes.clone();
                run(move || notes.empty_trash().map(drop), cx);
            }
            cx.notify();
        });
        self.dialog = Some((dialog, done));
        cx.notify();
    }
}
