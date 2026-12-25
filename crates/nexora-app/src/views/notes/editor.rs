//! An open note: its title, its text saved as it is typed, its preview,
//! where it is filed and the notes around it.

use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Task, Window, div, prelude::FluentBuilder,
};
use nexora_core::{AppError, ErrorCode};
use nexora_i18n::{Msg, Text, msg};
use nexora_notes::links::{Entity as Leads, entity, key};
use nexora_notes::{Change, Note};
use nexora_projects::TagInfo;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{Rgb, Theme, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::feedback::{Spinner, Tag};
use nexora_widgets::input::TextField;
use nexora_widgets::markdown::{Markdown, NOTE_LINK, NoteExists, parse_with};
use nexora_widgets::markdown_editor::{EditorEvent, MarkdownEditor};
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastAction, ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::history::{Closed, History};
use super::state::{Mode, paths};
use crate::notes::{Catalogue, Links, Notes};
use crate::views::projects::name_dialog::{NameDialog, NameSpec, Named};
use crate::views::tasks::{detail::failed, run};

/// Longest wait before what is typed is saved.
const SAVE_AFTER: Duration = Duration::from_secs(1);
/// Wait before the preview follows the text.
const PREVIEW_AFTER: Duration = Duration::from_millis(150);
/// Longest tag name, in characters.
const MAX_TAG_NAME: usize = 40;

/// What an open note asks its view for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NoteEvent {
    /// Close it.
    Close,
    /// Open the note with this title, or create it.
    Follow(String),
    /// Open the note with this identifier.
    Open(String),
    /// Its actions, below the button.
    Menu(gpui::Point<gpui::Pixels>),
    /// Show the text another way.
    Mode(Mode),
}

/// Where the text typed is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Saved,
    /// Not written yet.
    Typed,
    Saving,
    /// Another window changed the note: nothing is written before a choice.
    Conflict,
}

/// An open note.
pub(crate) struct NoteEditor {
    window: gpui::AnyWindowHandle,
    notes: Notes,
    /// As it is in the database.
    note: Note,
    title: Entity<TextField>,
    body: Entity<MarkdownEditor>,
    mode: Mode,
    /// It hides the folders or the list: a button closes it.
    alone: bool,
    preview: Option<Entity<Markdown>>,
    preview_scroll: ScrollHandle,
    /// Scroll of the source and of the preview when they last agreed.
    synced: (f32, f32),
    project: Option<Entity<Select>>,
    folder: Entity<Select>,
    tag_menu: Entity<Menu>,
    all_tags: Vec<TagInfo>,
    naming: Option<(Entity<NameDialog>, Subscription)>,
    history: Option<(Entity<History>, Subscription)>,
    links: Links,
    /// What links look for: the titles of the notes.
    titles: Rc<HashSet<String>>,
    /// The title the other notes link to.
    linked: String,
    status: Status,
    save_timer: Option<Task<()>>,
    preview_timer: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for NoteEditor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NoteEditor")
            .field("note", &self.note.id)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<NoteEvent> for NoteEditor {}

fn project_options(catalogue: &Catalogue) -> Vec<SelectOption> {
    std::iter::once(SelectOption::new("", msg!("notes-noProject")))
        .chain(
            catalogue
                .projects
                .iter()
                .map(|(id, title)| SelectOption::new(id.clone(), Text::data(title.clone()))),
        )
        .collect()
}

fn folder_options(catalogue: &Catalogue) -> Vec<SelectOption> {
    std::iter::once(SelectOption::new("", msg!("notes-noFolder")))
        .chain(
            paths(&catalogue.folders)
                .into_iter()
                .map(|(id, path)| SelectOption::new(id, Text::data(path)).icon(IconName::Folder)),
        )
        .collect()
}

fn titles_of(catalogue: &Catalogue) -> Rc<HashSet<String>> {
    let notes = catalogue.notes.iter().map(|n| key(&n.title));
    Rc::new(notes.chain(named(catalogue).map(|t| key(&t))).collect())
}

/// The tasks and the projects, as a link names them.
fn named(catalogue: &Catalogue) -> impl Iterator<Item = String> {
    let tasks = catalogue.tasks.iter().map(|(_, title)| format!("task:{title}"));
    tasks.chain(
        catalogue
            .projects
            .iter()
            .map(|(_, title)| format!("project:{title}")),
    )
}

/// Whether a link leads somewhere. A commit is only looked for once it is
/// opened: its project is enough.
fn leads(titles: &HashSet<String>, title: &str, in_project: bool) -> bool {
    titles.contains(&key(title))
        || match entity(title) {
            Some(Leads::Task(name)) => titles.contains(&key(&format!("task:{name}"))),
            Some(
                Leads::Project(name)
                | Leads::Commit {
                    project: Some(name), ..
                },
            ) => titles.contains(&key(&format!("project:{name}"))),
            Some(Leads::Commit { project: None, .. }) => in_project,
            None => false,
        }
}

/// The titles a link can have, in the order of the notes.
fn names_of(catalogue: &Catalogue, note: &Note) -> Vec<SharedString> {
    // Not the note itself.
    let mut seen = HashSet::from([key(&note.title)]);
    let titles = catalogue.notes.iter().map(|n| &n.title);
    titles
        .cloned()
        .chain(named(catalogue))
        .filter(|t| nexora_notes::links::linkable(t) && seen.insert(key(t)))
        .map(SharedString::from)
        .collect()
}

impl NoteEditor {
    /// Opens `note`, read with its whole text. In the tab of a project, its
    /// project is not shown.
    pub(crate) fn new(
        notes: Notes,
        note: Note,
        catalogue: &Catalogue,
        mode: Mode,
        in_project: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let title = cx.new(|cx| TextField::growing(msg!("notes-title"), msg!("notes-title"), 3, window, cx));
        title.update(cx, |f, cx| f.load_text(&note.title, window, cx));
        let body = cx.new(|cx| MarkdownEditor::new(msg!("notes-text"), msg!("notes-textHint"), cx));
        body.update(cx, |b, cx| {
            b.load_text(&note.body, window, cx);
            b.suggest(names_of(catalogue, &note));
        });
        let project = (!in_project).then(|| {
            let value = note.project_id.clone().unwrap_or_default();
            cx.new(|cx| {
                Select::new(
                    "note-project",
                    msg!("notes-project"),
                    project_options(catalogue),
                    Some(value.into()),
                    cx,
                )
                .searchable()
            })
        });
        let folder = cx.new(|cx| {
            let value = note.folder_id.clone().unwrap_or_default();
            Select::new(
                "note-folder",
                msg!("notes-folder"),
                folder_options(catalogue),
                Some(value.into()),
                cx,
            )
            .searchable()
        });
        let tag_menu = cx.new(|cx| Menu::new(msg!("notes-addTag"), Vec::new(), cx));
        let mut subscriptions = vec![
            cx.subscribe(&title, |this: &mut Self, _, _: &Changed, cx| this.typed(cx)),
            cx.subscribe_in(&title, window, |this: &mut Self, _, _: &Submitted, window, cx| {
                window.focus(&this.body.focus_handle(cx), cx);
            }),
            cx.on_blur(&title.focus_handle(cx), window, |this, _, cx| this.renamed(cx)),
            cx.subscribe(&body, |this: &mut Self, _, _: &Changed, cx| {
                this.typed(cx);
                this.preview_later(cx);
            }),
            cx.subscribe(&body, |_: &mut Self, _, e: &EditorEvent, cx| match e {
                EditorEvent::ImageRefused => {
                    Toasts::info(msg!("notes-imageRefused"), ToastOptions::default(), cx);
                }
                EditorEvent::Follow(title) => cx.emit(NoteEvent::Follow(title.clone())),
                // Only the fields of GitHub mention people.
                EditorEvent::Mentioning => {}
            }),
            cx.subscribe(&folder, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.file(Change::Folder((!e.0.is_empty()).then(|| e.0.to_string())), cx);
            }),
            cx.subscribe_in(&tag_menu, window, Self::on_tag_menu),
            // Closed while typing: nothing is lost.
            cx.on_release(|this, cx| this.save_now(cx)),
            cx.on_app_quit(|this, cx| {
                this.save_now(cx);
                async {}
            }),
        ];
        subscriptions.extend(project.as_ref().map(|project| {
            cx.subscribe(project, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.file(Change::Project((!e.0.is_empty()).then(|| e.0.to_string())), cx);
            })
        }));
        let mut this = Self {
            window: window.window_handle(),
            notes,
            linked: note.title.clone(),
            note,
            title,
            body,
            mode,
            alone: false,
            preview: None,
            preview_scroll: ScrollHandle::new(),
            synced: (0.0, 0.0),
            project,
            folder,
            tag_menu,
            all_tags: catalogue.tags.clone(),
            naming: None,
            history: None,
            links: Links::default(),
            titles: titles_of(catalogue),
            status: Status::Saved,
            save_timer: None,
            preview_timer: None,
            _subscriptions: subscriptions,
        };
        this.read_links(cx);
        this.preview_now(cx);
        this
    }

    /// The note shown.
    pub(crate) fn note(&self) -> &Note {
        &self.note
    }

    /// Selects the title, to type another (a new note).
    pub(crate) fn name_it(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.title.focus_handle(cx), cx);
        let input = self.title.read(cx).input().clone();
        input.update(cx, nexora_ui::text_input::TextInput::select_all);
    }

    /// Puts the cursor in the text.
    pub(crate) fn focus_text(&self, window: &mut Window, cx: &mut App) {
        if self.mode != Mode::Preview {
            window.focus(&self.body.focus_handle(cx), cx);
        }
    }

    pub(crate) fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.mode = mode;
        self.preview_now(cx);
        cx.notify();
    }

    /// Shows the earlier texts in place of the text.
    pub(crate) fn show_history(&mut self, cx: &mut Context<Self>) {
        self.save(cx);
        let (notes, id) = (self.notes.clone(), self.note.id.clone());
        let now = self.body.read(cx).text(cx).to_string();
        let history = cx.new(|cx| History::new(notes, id, now, cx));
        let closed = cx.subscribe(&history, |this: &mut Self, _, _: &Closed, cx| {
            this.history = None;
            cx.notify();
        });
        self.history = Some((history, closed));
        cx.notify();
    }

    pub(crate) fn set_alone(&mut self, alone: bool, cx: &mut Context<Self>) {
        if self.alone != alone {
            self.alone = alone;
            cx.notify();
        }
    }

    /// Shows the note as it is now; a text being typed is left alone.
    pub(crate) fn sync(&mut self, now: &Note, catalogue: &Catalogue, cx: &mut Context<Self>) {
        self.note.favorite = now.favorite;
        self.note.pinned = now.pinned;
        self.note.tags.clone_from(&now.tags);
        self.note.project_id.clone_from(&now.project_id);
        self.note.folder_id.clone_from(&now.folder_id);
        self.all_tags.clone_from(&catalogue.tags);
        let titles = titles_of(catalogue);
        if titles != self.titles {
            self.titles = titles;
            let names = names_of(catalogue, now);
            self.body.update(cx, |b, _| b.suggest(names));
            self.preview_now(cx);
        }
        let folder = now.folder_id.clone().unwrap_or_default();
        self.folder.update(cx, |s, cx| {
            s.set_options(folder_options(catalogue), cx);
            s.set_value(Some(folder.into()), cx);
        });
        if let Some(project) = &self.project {
            let value = now.project_id.clone().unwrap_or_default();
            project.update(cx, |s, cx| {
                s.set_options(project_options(catalogue), cx);
                s.set_value(Some(value.into()), cx);
            });
        }
        self.read_links(cx);
        if now.version > self.note.version && self.status == Status::Saved {
            self.reload(cx);
        }
        cx.notify();
    }

    /// Reads the note again: another window, a revision or a renamed link
    /// changed it.
    fn reload(&mut self, cx: &mut Context<Self>) {
        let (notes, id) = (self.notes.clone(), self.note.id.clone());
        let task = cx.background_spawn(async move { notes.get(&id) });
        let window = self.window;
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = window.update(cx, |_, window, cx| {
                let _ = this.update(cx, |this, cx| match result {
                    Ok(note) if matches!(this.status, Status::Saved | Status::Conflict) => {
                        this.show(note, window, cx);
                    }
                    Ok(_) => {}
                    Err(e) => failed(&e, cx),
                });
            });
        })
        .detach();
    }

    fn show(&mut self, note: Note, window: &mut Window, cx: &mut Context<Self>) {
        self.linked.clone_from(&note.title);
        self.note = note;
        let (title, body) = (self.note.title.clone(), self.note.body.clone());
        if self.title.read(cx).text(cx) != title {
            self.title.update(cx, |f, cx| f.load_text(&title, window, cx));
        }
        if self.body.read(cx).text(cx) != body {
            self.body.update(cx, |b, cx| b.load_text(&body, window, cx));
        }
        self.status = Status::Saved;
        self.save_timer = None;
        self.preview_now(cx);
        self.read_links(cx);
        cx.notify();
    }

    /// The title and the text as they are typed. An empty title is not one.
    fn current(&self, cx: &App) -> (String, String) {
        let title = self.title.read(cx).text(cx);
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        let title = if title.is_empty() {
            self.note.title.clone()
        } else {
            title
        };
        (title, self.body.read(cx).text(cx).to_string())
    }

    fn is_changed(&self, cx: &App) -> bool {
        let (title, body) = self.current(cx);
        title != self.note.title || body != self.note.body
    }

    /// Something was typed: it is saved a second later, even when the
    /// typing goes on.
    fn typed(&mut self, cx: &mut Context<Self>) {
        if self.status != Status::Saved && self.status != Status::Typed {
            return;
        }
        if !self.is_changed(cx) {
            return;
        }
        self.status = Status::Typed;
        cx.notify();
        if self.save_timer.is_none() {
            self.save_timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SAVE_AFTER).await;
                let _ = this.update(cx, |this, cx| {
                    this.save_timer = None;
                    this.save(cx);
                });
            }));
        }
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if matches!(self.status, Status::Saving | Status::Conflict) {
            return;
        }
        if !self.is_changed(cx) {
            self.status = Status::Saved;
            cx.notify();
            return;
        }
        let (title, body) = self.current(cx);
        let (notes, id, version) = (self.notes.clone(), self.note.id.clone(), self.note.version);
        self.write(
            title,
            body,
            move |title, body| notes.save(&id, title, body, version),
            cx,
        );
    }

    fn write(
        &mut self,
        title: String,
        body: String,
        work: impl FnOnce(&str, &str) -> Result<nexora_notes::Saved, AppError> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.status = Status::Saving;
        self.save_timer = None;
        let task = cx.background_spawn(async move {
            let result = work(&title, &body);
            (title, body, result)
        });
        cx.spawn(async move |this, cx| {
            let (title, body, result) = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(saved) => {
                        this.note.title = title;
                        this.note.body = body;
                        this.note.version = saved.version;
                        this.note.updated_at = saved.updated_at;
                        this.status = Status::Saved;
                        this.read_links(cx);
                        // Typed during the write.
                        this.typed(cx);
                    }
                    Err(e) if e.code() == ErrorCode::Conflict => this.status = Status::Conflict,
                    Err(e) => {
                        // Written again after the next key.
                        this.status = Status::Typed;
                        failed(&e, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Writes what is left, before the note closes. In a conflict, the text
    /// typed here is kept too: the other one becomes a revision.
    fn save_now(&mut self, cx: &App) {
        if !self.is_changed(cx) {
            return;
        }
        let (title, body) = self.current(cx);
        let id = &self.note.id;
        let result = match self.status {
            Status::Saved | Status::Typed => self.notes.save(id, &title, &body, self.note.version),
            // The write under way changes the version.
            Status::Saving | Status::Conflict => self.notes.save_over(id, &title, &body),
        };
        match result {
            Err(e) if e.code() == ErrorCode::Conflict => {
                if let Err(e) = self.notes.save_over(id, &title, &body) {
                    tracing::warn!(error = %e, "last changes of the note not saved");
                }
            }
            Err(e) if e.code() == ErrorCode::NotFound => {}
            Err(e) => tracing::warn!(error = %e, "last changes of the note not saved"),
            Ok(_) => {}
        }
        self.status = Status::Saved;
    }

    /// Writes what is typed now, for a read that follows.
    pub(super) fn write_typed(&mut self, cx: &mut Context<Self>) {
        if self.status != Status::Typed || !self.is_changed(cx) {
            return;
        }
        let (title, body) = self.current(cx);
        // Otherwise the usual save says why.
        if let Ok(saved) = self.notes.save(&self.note.id, &title, &body, self.note.version) {
            self.note.title = title;
            self.note.body = body;
            self.note.version = saved.version;
            self.note.updated_at = saved.updated_at;
            self.save_timer = None;
            self.status = Status::Saved;
            cx.notify();
        }
    }

    fn keep_mine(&mut self, cx: &mut Context<Self>) {
        let (title, body) = self.current(cx);
        let (notes, id) = (self.notes.clone(), self.note.id.clone());
        self.write(
            title,
            body,
            move |title, body| notes.save_over(&id, title, body),
            cx,
        );
    }

    /// The title was left: the notes that link to the old one are offered
    /// to follow.
    fn renamed(&mut self, cx: &mut Context<Self>) {
        self.save(cx);
        let (new, _) = self.current(cx);
        let old = std::mem::replace(&mut self.linked, new.clone());
        if key(&old) == key(&new) || !nexora_notes::links::linkable(&new) {
            return;
        }
        let notes = self.notes.clone();
        let id = self.note.id.clone();
        let found = old.clone();
        let task = cx.background_spawn(async move { notes.links(&id, &found) });
        let notes = self.notes.clone();
        cx.spawn(async move |_, cx| {
            let count = task.await.map_or(0, |l| l.back.len());
            if count == 0 {
                return;
            }
            cx.update(|cx| {
                let action = ToastAction {
                    label: msg!("notes-updateLinks").into(),
                    run: Rc::new(move |_, cx| {
                        if let Err(e) = notes.rename_links(&old, &new) {
                            failed(&e, cx);
                        }
                    }),
                };
                let options = ToastOptions {
                    action: Some(action),
                    persistent: Some(true),
                    ..ToastOptions::default()
                };
                Toasts::info(msg!("notes-linksToOldTitle", count = count), options, cx);
            });
        })
        .detach();
    }

    fn read_links(&self, cx: &mut Context<Self>) {
        let (notes, id, title) = (self.notes.clone(), self.note.id.clone(), self.note.title.clone());
        let task = cx.background_spawn(async move { notes.links(&id, &title) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(mut links) => {
                    links.back.retain(|b| b.id != this.note.id);
                    this.links = links;
                    cx.notify();
                }
                Err(e) => tracing::warn!(error = %e, "links of the note not read"),
            });
        })
        .detach();
    }

    fn preview_later(&mut self, cx: &mut Context<Self>) {
        if self.mode == Mode::Edit {
            return;
        }
        self.preview_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PREVIEW_AFTER).await;
            let _ = this.update(cx, Self::preview_now);
        }));
    }

    /// Reads the Markdown in the background, then shows it.
    fn preview_now(&mut self, cx: &mut Context<Self>) {
        if self.mode == Mode::Edit {
            self.preview = None;
            return;
        }
        let text = self.body.read(cx).text(cx).to_string();
        let task = cx.background_spawn(async move { parse_with(&text, true) });
        self.preview_timer = Some(cx.spawn(async move |this, cx| {
            let blocks = task.await;
            let _ = this.update(cx, |this, cx| {
                let titles = this.titles.clone();
                let in_project = this.note.project_id.is_some();
                let exists: NoteExists = Rc::new(move |title| leads(&titles, title, in_project));
                if let Some(preview) = &this.preview {
                    preview.update(cx, |p, cx| p.replace(blocks, Some(exists), cx));
                    return;
                }
                let (links, boxes) = (cx.entity().downgrade(), this.body.clone());
                let scroll = this.preview_scroll.clone();
                this.preview = Some(cx.new(|cx| {
                    Markdown::of(blocks, cx)
                        .windowed(scroll)
                        .notes(exists)
                        .on_task(move |at, window, cx| {
                            boxes.update(cx, |b, cx| b.toggle_task(at, window, cx));
                        })
                        .on_link(move |target, _, cx| match target.strip_prefix(NOTE_LINK) {
                            Some(title) => {
                                let title = title.to_string();
                                let _ = links.update(cx, |_, cx| cx.emit(NoteEvent::Follow(title)));
                            }
                            None => crate::views::github::external::open(target, cx),
                        })
                }));
                cx.notify();
            });
        }));
    }

    /// Side by side, the source and the preview scroll together.
    fn sync_scroll(&mut self, cx: &mut Context<Self>) {
        let input = self.body.read(cx).input().clone();
        let source = input.read(cx).scrolled().unwrap_or(0.0);
        let hidden = self.preview_scroll.max_offset().y;
        let shown = if hidden > gpui::px(1.0) {
            (-self.preview_scroll.offset().y / hidden).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let moved = |a: f32, b: f32| (a - b).abs() > 0.002;
        if moved(source, self.synced.0) {
            let mut offset = self.preview_scroll.offset();
            offset.y = -hidden * source;
            self.preview_scroll.set_offset(offset);
            self.synced = (source, if hidden > gpui::px(1.0) { source } else { 0.0 });
        } else if moved(shown, self.synced.1) {
            let fits = input.read(cx).scrolled().is_none();
            input.update(cx, |i, cx| i.scroll_to(shown, cx));
            self.synced = (if fits { 0.0 } else { shown }, shown);
        }
    }

    fn file(&mut self, change: Change, cx: &mut Context<Self>) {
        let (notes, id) = (self.notes.clone(), self.note.id.clone());
        run(move || notes.update(&[id], &[change]), cx);
    }

    fn tag_ids(&self) -> Vec<String> {
        self.note.tags.iter().map(|t| t.id.clone()).collect()
    }

    fn open_tag_menu(&mut self, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let given = self.tag_ids();
        let mut entries: Vec<MenuEntry> = self
            .all_tags
            .iter()
            .filter(|t| !given.contains(&t.tag.id))
            .map(|t| {
                MenuItem::new(t.tag.id.clone(), Text::data(t.tag.name.clone()))
                    .icon(IconName::Tag)
                    .into()
            })
            .collect();
        if !entries.is_empty() {
            entries.push(MenuEntry::Separator);
        }
        entries.push(
            MenuItem::new("new", msg!("notes-newTag"))
                .icon(IconName::Plus)
                .into(),
        );
        self.tag_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_below(keyboard, window, cx);
        });
    }

    fn on_tag_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if chosen.0 != "new" {
            let mut tags = self.tag_ids();
            tags.push(chosen.0.to_string());
            self.file(Change::Tags(tags), cx);
            return;
        }
        let spec = NameSpec {
            title: msg!("notes-newTag"),
            description: None,
            label: msg!("notes-tagName"),
            confirm: msg!("notes-add"),
            max: MAX_TAG_NAME,
            note: None,
            option: None,
            check: None,
        };
        let dialog = cx.new(|cx| NameDialog::new(spec, window, cx));
        let done = cx.subscribe(&dialog, |this: &mut Self, _, named: &Named, cx| {
            this.naming = None;
            if let Some(name) = named.0.clone() {
                let (notes, id, mut tags) = (this.notes.clone(), this.note.id.clone(), this.tag_ids());
                run(
                    move || {
                        let tag = notes.create_tag(&name)?;
                        if !tags.contains(&tag) {
                            tags.push(tag);
                        }
                        notes.update(&[id], &[Change::Tags(tags)])
                    },
                    cx,
                );
            }
            cx.notify();
        });
        self.naming = Some((dialog, done));
        cx.notify();
    }
}

impl NoteEditor {
    fn head(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (favorite, pinned) = (self.note.favorite, self.note.pinned);
        let on = |icon: IconButton, on: bool, color: Rgb| if on { icon.color(color.into()) } else { icon };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .when(self.alone, |d| {
                d.child(
                    IconButton::new("note-back", IconName::ArrowLeft, msg!("notes-back"))
                        .size(ButtonSize::Sm)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(NoteEvent::Close))),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(self.title.clone()),
            )
            .child(
                on(
                    IconButton::new(
                        "note-favorite",
                        IconName::Star,
                        if favorite {
                            msg!("notes-unfavorite")
                        } else {
                            msg!("notes-favorite")
                        },
                    ),
                    favorite,
                    theme.palette.warning,
                )
                .size(ButtonSize::Sm)
                .pressed(favorite)
                .on_click(cx.listener(move |this, _, _, cx| this.file(Change::Favorite(!favorite), cx))),
            )
            .child(
                on(
                    IconButton::new(
                        "note-pin",
                        IconName::Pin,
                        if pinned {
                            msg!("notes-unpin")
                        } else {
                            msg!("notes-pin")
                        },
                    ),
                    pinned,
                    theme.accent_text(),
                )
                .size(ButtonSize::Sm)
                .pressed(pinned)
                .on_click(cx.listener(move |this, _, _, cx| this.file(Change::Pinned(!pinned), cx))),
            )
            .child(
                IconButton::new("note-more", IconName::MoreHorizontal, msg!("notes-actions"))
                    .size(ButtonSize::Sm)
                    // It would cover the menu.
                    .no_tooltip()
                    .on_click(cx.listener(|_, e: &gpui::ClickEvent, _, cx| {
                        cx.emit(NoteEvent::Menu(e.position()));
                    })),
            )
    }

    fn filing(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let chips: Vec<_> = self
            .note
            .tags
            .iter()
            .map(|tag| {
                let id = tag.id.clone();
                Tag::new(
                    SharedString::from(format!("note-tag-{id}")),
                    Text::data(tag.name.clone()),
                )
                .color(Rgb::parse(&tag.color))
                .on_remove(cx.listener(move |this, _, _, cx| {
                    let mut tags = this.tag_ids();
                    tags.retain(|t| *t != id);
                    this.file(Change::Tags(tags), cx);
                }))
            })
            .collect();
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .child(div().w(px(150.0)).child(self.folder.clone()))
            .children(self.project.clone().map(|p| div().w(px(150.0)).child(p)))
            .children(chips)
            .child(
                div()
                    .child(
                        Button::new("note-add-tag", msg!("notes-addTag"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .icon(IconName::Plus)
                            .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                                this.open_tag_menu(e.is_keyboard(), window, cx);
                            })),
                    )
                    .child(self.tag_menu.clone()),
            )
    }

    fn bar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        let choices = Mode::ALL
            .into_iter()
            .map(|m| {
                let label = Msg::dynamic(nexora_i18n::msg_prefix!("notes-mode-"), m.as_str());
                Choice::new(m.as_str(), label)
            })
            .collect();
        let modes = SegmentedControl::new("notes-mode", msg!("notes-mode"), choices, self.mode.as_str())
            .on_change(move |value, _, cx| {
                if let Some(mode) = Mode::parse(&value) {
                    let _ = this.update(cx, |_, cx| cx.emit(NoteEvent::Mode(mode)));
                }
            });
        let commands = (self.mode != Mode::Preview).then(|| {
            self.body
                .update(cx, |_, cx| MarkdownEditor::bar(cx).into_any_element())
        });
        let status = match self.status {
            Status::Saved => msg!("notes-saved"),
            Status::Typed | Status::Saving => msg!("notes-saving"),
            Status::Conflict => msg!("notes-notSaved"),
        };
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .children(commands)
            .child(div().flex_1())
            .child(
                div()
                    .id("note-status")
                    .text_size(text_px(text::XS.size))
                    .text_color(if self.status == Status::Conflict {
                        theme.palette.danger
                    } else {
                        theme.palette.text_faint
                    })
                    .child(t(&status, cx)),
            )
            .child(modes)
    }

    fn conflict(theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .id("note-conflict")
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(8.0))
            .bg(theme.palette.warning.alpha(0.12))
            .text_size(text_px(text::SM.size))
            .child(
                div()
                    .flex_1()
                    .min_w(px(180.0))
                    .child(t(&msg!("notes-conflict"), cx)),
            )
            .child(
                Button::new("note-theirs", msg!("notes-takeOther"))
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(|this, _, _, cx| this.reload(cx))),
            )
            .child(
                Button::new("note-mine", msg!("notes-keepMine"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Primary)
                    .on_click(cx.listener(|this, _, _, cx| this.keep_mine(cx))),
            )
    }

    /// The notes that link here, and the links that lead nowhere.
    fn around(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let missing: Vec<String> = self
            .links
            .targets
            .iter()
            .filter(|t| t.note.is_none() && entity(&t.title).is_none())
            .map(|t| t.title.clone())
            .collect();
        if self.links.back.is_empty() && self.links.tasks.is_empty() && missing.is_empty() {
            return None;
        }
        let row = |label: &Msg, cx: &App| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(4.0))
                .child(div().mr(px(4.0)).child(t(label, cx)))
        };
        let back = (!self.links.back.is_empty()).then(|| {
            let links: Vec<_> = self
                .links
                .back
                .iter()
                .map(|b| {
                    let id = b.id.clone();
                    Button::new(
                        SharedString::from(format!("back-{id}")),
                        Text::data(b.title.clone()),
                    )
                    .size(ButtonSize::Xs)
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(NoteEvent::Open(id.clone()))))
                })
                .collect();
            row(&msg!("notes-backlinks"), cx).children(links)
        });
        let tasks = (!self.links.tasks.is_empty()).then(|| {
            let links: Vec<_> = self
                .links
                .tasks
                .iter()
                .map(|(id, title)| {
                    let task = uuid::Uuid::parse_str(id).ok();
                    Button::new(
                        SharedString::from(format!("note-task-{id}")),
                        Text::data(title.clone()),
                    )
                    .size(ButtonSize::Xs)
                    .icon(IconName::ListTodo)
                    .on_click(move |_, window, cx| {
                        if let Some(task) = task {
                            crate::shell::run_action(crate::commands::Action::ShowTask(task), window, cx);
                        }
                    })
                })
                .collect();
            row(&msg!("notes-linkedTasks"), cx).children(links)
        });
        let missing = (!missing.is_empty()).then(|| {
            let links: Vec<_> = missing
                .into_iter()
                .map(|title| {
                    Button::new(
                        SharedString::from(format!("missing-{title}")),
                        Text::data(title.clone()),
                    )
                    .size(ButtonSize::Xs)
                    .icon(IconName::Plus)
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(NoteEvent::Follow(title.clone()))))
                })
                .collect();
            row(&msg!("notes-missingLinks"), cx).children(links)
        });
        Some(
            div()
                .id("note-links")
                .flex()
                .flex_col()
                .flex_none()
                .max_h(px(96.0))
                .overflow_y_scroll()
                .gap(px(4.0))
                .px(px(16.0))
                .py(px(8.0))
                .border_t_1()
                .border_color(theme.palette.border)
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_muted)
                .children(back)
                .children(tasks)
                .children(missing)
                .into_any_element(),
        )
    }

    fn texts(&self, theme: &Theme) -> impl IntoElement + use<> {
        let source = (self.mode != Mode::Preview).then(|| {
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .pl(px(16.0))
                .pr(px(6.0))
                .py(px(12.0))
                .child(self.body.clone())
        });
        let preview = (self.mode != Mode::Edit).then(|| {
            let content = match &self.preview {
                Some(preview) => preview.clone().into_any_element(),
                None => Spinner::new().into_any_element(),
            };
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .when(self.mode == Mode::Split, |d| {
                    d.border_l_1().border_color(theme.palette.border)
                })
                .child(
                    div()
                        .id("note-preview")
                        .size_full()
                        .px(px(16.0))
                        .py(px(12.0))
                        .overflow_y_scroll()
                        .child(content)
                        .scrollbar_for(&self.preview_scroll),
                )
        });
        div().flex().flex_1().min_h_0().children(source).children(preview)
    }
}

impl Render for NoteEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        if self.mode == Mode::Split {
            self.sync_scroll(cx);
        }
        let head = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(self.head(&theme, cx));
        if let Some((history, _)) = &self.history {
            return div()
                .id("note")
                .flex()
                .flex_col()
                .size_full()
                .child(head)
                .child(div().flex_1().min_h_0().child(history.clone()));
        }
        let head = head.child(self.filing(cx)).child(self.bar(&theme, cx));
        div()
            .id("note")
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(head)
            .when(self.status == Status::Conflict, |d| {
                d.child(Self::conflict(&theme, cx))
            })
            .child(self.texts(&theme))
            .children(self.around(&theme, cx))
            .children(self.naming.as_ref().map(|(d, _)| d.clone()))
    }
}
