//! The notes: all of them, or those of a project. The folders, the list of
//! the place chosen, and the note open beside it.

mod editor;
mod history;
mod list;
mod menus;
mod state;

use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription,
    UniformListScrollHandle, Window, div, prelude::FluentBuilder,
};
use nexora_core::{AppError, Event, EventName};
use nexora_i18n::{Text, msg};
use nexora_notes::links::{Entity as Named, entity, key};
use nexora_notes::{Folder, NewNote, Note};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::data::{RelativeTime, now_millis};
use nexora_widgets::dialog::ConfirmDialog;
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tone};
use nexora_widgets::input::SearchInput;
use nexora_widgets::menu::Menu;
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastAction, ToastOptions, Toasts};
use nexora_widgets::tree::{TreeItem, TreeMenu, TreeSelected, TreeView};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use self::editor::{NoteEditor, NoteEvent};
use self::state::{NotesState, Place, free_title, within};
use super::projects::name_dialog::NameDialog;
use super::tasks::{detail::failed, run};
use crate::notes::{Catalogue, NOTES_CHANGED, Notes};
use crate::startup::Services;

/// The events after which the notes are read again.
const RELOAD_ON: &[EventName] = &[
    NOTES_CHANGED,
    crate::tasks::TASKS_CHANGED,
    crate::projects::CATALOGUE_CHANGED,
    crate::workspaces::WORKSPACE_SWITCHED,
];
/// Width of the folders and of the list.
const TREE_WIDTH: f32 = 190.0;
const LIST_WIDTH: f32 = 260.0;
/// Below this width of the window, an open note hides the folders.
const MEDIUM: f32 = 1200.0;
/// Below this one, it takes the whole place.
const NARROW: f32 = 960.0;

/// What has the focus once a note is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    /// What had it.
    Stay,
    /// Its text.
    Text,
    /// Its title, selected to be typed.
    Title,
    /// Its earlier texts are shown.
    History,
}

/// What to do once the notes are read.
#[derive(Clone, Debug)]
enum Wish {
    Create,
    Follow(String),
}

#[derive(Debug)]
enum Loaded {
    Loading,
    Ready,
    Failed(AppError),
}

/// What the menu of choices does with the folder chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Pick {
    /// Moves these notes there.
    Notes(Vec<String>),
    /// Moves this folder there.
    Folder(String),
    /// Filters by a tag.
    Tag,
}

/// The notes.
#[allow(clippy::struct_excessive_bools, reason = "independent states of the view")]
pub struct NotesView {
    sync: crate::sync::Sync,
    window: gpui::AnyWindowHandle,
    notes: Notes,
    /// The project whose notes are shown; `None`: all.
    project: Option<String>,
    state_file: PathBuf,
    state: NotesState,
    /// Only the notes with this tag.
    tag: Option<String>,
    catalogue: Catalogue,
    loaded: Loaded,
    loading: bool,
    workspaces: crate::workspaces::WorkspaceService,
    /// The active workspace hides some notes.
    filtered: bool,
    /// Every note shown despite the workspace.
    show_all: bool,
    reload: bool,
    trash: Vec<Note>,
    /// The notes shown, in order.
    shown: Vec<Rc<Note>>,
    search: Entity<SearchInput>,
    /// The notes found for the text searched.
    found: Option<HashSet<String>>,
    tree: Entity<TreeView>,
    list_focus: FocusHandle,
    list_scroll: UniformListScrollHandle,
    folder_menu: Entity<Menu>,
    page_menu: Entity<Menu>,
    note_menu: Entity<Menu>,
    pick_menu: Entity<Menu>,
    pick: Pick,
    /// The folder or the note a menu acts on.
    target: String,
    menu_at: gpui::Point<gpui::Pixels>,
    /// The note to open once the notes are read.
    wanted: Option<(String, Focus)>,
    wish: Option<Wish>,
    /// The note being read.
    opening: Option<String>,
    editor: Option<(Entity<NoteEditor>, Subscription)>,
    dialog: Option<(Entity<ConfirmDialog>, Subscription)>,
    naming: Option<(Entity<NameDialog>, Subscription)>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for NotesView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NotesView")
            .field("notes", &self.catalogue.notes.len())
            .finish_non_exhaustive()
    }
}

impl NotesView {
    /// The notes of `project`, or all of them.
    pub fn new(
        project: Option<String>,
        services: &Arc<Services>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state_file = NotesState::file(&services.paths.data, project.is_some());
        let mut state = NotesState::load(&state_file);
        if project.is_some() {
            // Its tab has no folders.
            state.place = Place::All;
        }
        let search = cx.new(|cx| SearchInput::new(msg!("notes-search"), msg!("notes-search"), window, cx));
        let tree = cx.new(|cx| TreeView::new(msg!("notes-folders"), Vec::new(), cx));
        let menu = |cx: &mut Context<Self>| cx.new(|cx| Menu::new(msg!("notes-actions"), Vec::new(), cx));
        let (folder_menu, note_menu, pick_menu) = (menu(cx), menu(cx), menu(cx));
        let page_menu = menu(cx);
        let subscriptions = vec![
            cx.subscribe(&search, |this: &mut Self, _, _: &Changed, cx| this.look_for(cx)),
            cx.subscribe(&tree, |this: &mut Self, _, e: &TreeSelected, cx| {
                this.go(Place::parse(&e.0), cx);
            }),
            cx.subscribe_in(&tree, window, |this: &mut Self, _, e: &TreeMenu, window, cx| {
                if let Place::Folder(id) = Place::parse(&e.id) {
                    this.open_folder_menu(id, e.position, window, cx);
                }
            }),
            cx.subscribe_in(&folder_menu, window, Self::on_folder_menu),
            cx.subscribe_in(&note_menu, window, Self::on_note_menu),
            cx.subscribe_in(&pick_menu, window, Self::on_pick_menu),
            cx.subscribe_in(&page_menu, window, Self::on_page_menu),
        ];
        observe_events(cx, RELOAD_ON, |this: &mut Self, _: &Event, cx| this.load(cx));
        let mut view = Self {
            window: window.window_handle(),
            notes: services.notes.clone(),
            sync: services.sync.clone(),
            workspaces: services.workspaces.clone(),
            filtered: false,
            show_all: false,
            project,
            state_file,
            state,
            tag: None,
            catalogue: Catalogue::default(),
            loaded: Loaded::Loading,
            loading: false,
            reload: false,
            trash: Vec::new(),
            shown: Vec::new(),
            search,
            found: None,
            tree,
            list_focus: cx.focus_handle(),
            list_scroll: UniformListScrollHandle::new(),
            folder_menu,
            page_menu,
            note_menu,
            pick_menu,
            pick: Pick::Tag,
            target: String::new(),
            menu_at: gpui::Point::default(),
            wanted: None,
            wish: None,
            opening: None,
            editor: None,
            dialog: None,
            naming: None,
            _subscriptions: subscriptions,
        };
        view.load(cx);
        view
    }

    /// Reads the notes in the background; a request during a read is kept
    /// for after it.
    fn load(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            self.reload = true;
            return;
        }
        self.loading = true;
        let notes = self.notes.clone();
        let searched = self.search.read(cx).text(cx).trim().to_string();
        let (workspaces, global, show_all) = (self.workspaces.clone(), self.project.is_none(), self.show_all);
        let task = cx.background_spawn(async move {
            let found = if searched.is_empty() {
                None
            } else {
                Some(notes.search(&searched)?)
            };
            let mut catalogue = notes.catalogue()?;
            // The workspace keeps the notes of its projects, and those of none.
            let visible = if global { workspaces.visible()? } else { None };
            let filtered = visible.is_some();
            if let (Some(visible), false) = (visible, show_all) {
                catalogue
                    .notes
                    .retain(|n| n.project_id.as_ref().is_none_or(|p| visible.contains(p)));
            }
            Ok::<_, AppError>((catalogue, notes.trash()?, found, filtered))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match result {
                    Ok((catalogue, trash, found, filtered)) => {
                        this.filtered = filtered;
                        this.catalogue = catalogue;
                        this.trash = trash;
                        this.found = found;
                        this.loaded = Loaded::Ready;
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "cannot read the notes");
                        this.loaded = Loaded::Failed(e);
                    }
                }
                this.refresh(cx);
                this.open_wanted(cx);
                if std::mem::take(&mut this.reload) {
                    this.load(cx);
                }
            });
        })
        .detach();
    }

    /// Finds the notes of the text searched, in their title and their text.
    fn look_for(&mut self, cx: &mut Context<Self>) {
        let text = self.search.read(cx).text(cx).trim().to_string();
        if text.is_empty() {
            self.found = None;
            self.refresh(cx);
            return;
        }
        let (notes, searched) = (self.notes.clone(), text.clone());
        let task = cx.background_spawn(async move { notes.search(&searched) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                // Another text was typed since.
                if this.search.read(cx).text(cx).trim() != text {
                    return;
                }
                match result {
                    Ok(found) => {
                        this.found = Some(found);
                        this.refresh(cx);
                    }
                    Err(e) => failed(&e, cx),
                }
            });
        })
        .detach();
    }

    fn of_project(&self, note: &Note) -> bool {
        self.project.is_none() || note.project_id == self.project
    }

    fn in_place(&self, note: &Note, place: &Place) -> bool {
        match place {
            Place::All => true,
            Place::Favorites => note.favorite,
            Place::Folder(root) => note
                .folder_id
                .as_ref()
                .is_some_and(|id| within(&self.catalogue.folders, id, root)),
            Place::Trash => false,
        }
    }

    /// Applies the place, the tag and the text to the list, and what
    /// changed to the folders and the open note.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Place::Folder(id) = &self.state.place
            && matches!(self.loaded, Loaded::Ready)
            && !self.catalogue.folders.iter().any(|f| f.id == *id)
        {
            self.state.place = Place::All;
        }
        if let Some(tag) = &self.tag
            && !self.catalogue.tags.iter().any(|t| t.tag.id == *tag)
        {
            self.tag = None;
        }
        self.shown = self
            .catalogue
            .notes
            .iter()
            .filter(|n| self.of_project(n) && self.in_place(n, &self.state.place))
            .filter(|n| {
                self.tag
                    .as_ref()
                    .is_none_or(|tag| n.tags.iter().any(|t| t.id == *tag))
            })
            .filter(|n| self.found.as_ref().is_none_or(|found| found.contains(&n.id)))
            .map(|n| Rc::new(n.clone()))
            .collect();
        self.refresh_tree(cx);
        self.refresh_editor(cx);
        cx.notify();
    }

    fn refresh_tree(&self, cx: &mut Context<Self>) {
        fn branch(view: &NotesView, folder: &Folder) -> TreeItem {
            let place = Place::Folder(folder.id.clone());
            let id = place.id();
            let children: Vec<TreeItem> = view
                .catalogue
                .folders
                .iter()
                .filter(|f| f.parent_id.as_ref() == Some(&folder.id))
                .map(|f| branch(view, f))
                .collect();
            let name = Text::data(folder.name.clone());
            let item = if children.is_empty() {
                TreeItem::leaf(id, name)
            } else {
                TreeItem::branch(id, name, children)
            };
            item.icon(IconName::Folder).detail(view.count(&place))
        }
        let mut roots = vec![
            TreeItem::leaf(Place::All.id(), msg!("notes-all"))
                .icon(IconName::NotebookPen)
                .detail(self.count(&Place::All)),
            TreeItem::leaf(Place::Favorites.id(), msg!("notes-favorites"))
                .icon(IconName::Star)
                .detail(self.count(&Place::Favorites)),
        ];
        roots.extend(
            self.catalogue
                .folders
                .iter()
                .filter(|f| f.parent_id.is_none())
                .map(|f| branch(self, f)),
        );
        let trash = TreeItem::leaf(Place::Trash.id(), msg!("notes-trash")).icon(IconName::Trash2);
        roots.push(if self.trash.is_empty() {
            trash
        } else {
            trash.detail(self.trash.len().to_string())
        });
        let selected = SharedString::from(self.state.place.id());
        self.tree.update(cx, |tree, cx| {
            tree.set_roots(roots, cx);
            tree.set_selected(Some(selected), cx);
        });
    }

    /// How many notes a place has; empty for none.
    fn count(&self, place: &Place) -> String {
        let count = self
            .catalogue
            .notes
            .iter()
            .filter(|n| self.of_project(n) && self.in_place(n, place))
            .count();
        if count == 0 {
            String::new()
        } else {
            count.to_string()
        }
    }

    /// The open note shows what it is now, or closes with it.
    fn refresh_editor(&mut self, cx: &mut Context<Self>) {
        let Some((editor, _)) = &self.editor else {
            return;
        };
        let id = editor.read(cx).note().id.clone();
        let now = self.catalogue.notes.iter().find(|n| n.id == id).cloned();
        match now {
            Some(now) => {
                let editor = editor.clone();
                let catalogue = self.catalogue.clone();
                editor.update(cx, |e, cx| e.sync(&now, &catalogue, cx));
            }
            None if matches!(self.loaded, Loaded::Ready) => self.editor = None,
            None => {}
        }
    }

    fn save_state(&self) {
        if let Err(e) = self.state.save(&self.state_file) {
            tracing::warn!(error = %e, "cannot save the state of the notes");
        }
    }

    /// Lists another place.
    fn go(&mut self, place: Place, cx: &mut Context<Self>) {
        if self.state.place == place {
            return;
        }
        if place == Place::Trash {
            self.editor = None;
        }
        self.state.place = place;
        self.save_state();
        self.refresh(cx);
    }

    fn open_wanted(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.loaded, Loaded::Ready) {
            return;
        }
        match self.wish.take() {
            Some(Wish::Create) => self.create(cx),
            Some(Wish::Follow(title)) => self.follow(&title, cx),
            None => {}
        }
        if let Some((id, focus)) = self.wanted.take() {
            let (window, view) = (self.window, cx.entity());
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, cx| {
                    view.update(cx, |v, cx| v.open(&id, focus, window, cx));
                });
            });
        }
    }

    fn opened(&self, cx: &App) -> Option<String> {
        self.editor.as_ref().map(|(e, _)| e.read(cx).note().id.clone())
    }

    /// Opens a note.
    fn open(&mut self, id: &str, focus: Focus, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((editor, _)) = self.editor.as_ref().filter(|(e, _)| e.read(cx).note().id == id) {
            if focus == Focus::History {
                editor.update(cx, NoteEditor::show_history);
            }
            return;
        }
        // The note left is written before this one is read.
        self.editor = None;
        self.opening = Some(id.to_string());
        cx.notify();
        let (notes, id) = (self.notes.clone(), id.to_string());
        let task = cx.background_spawn(async move { notes.get(&id) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                // Another one was asked for since.
                Ok(note) if this.opening.as_ref() != Some(&note.id) => {}
                Ok(note) => this.set_editor(note, focus, window, cx),
                Err(e) => failed(&e, cx),
            });
        })
        .detach();
    }

    fn set_editor(&mut self, note: Note, focus: Focus, window: &mut Window, cx: &mut Context<Self>) {
        self.opening = None;
        let (notes, mode) = (self.notes.clone(), self.state.mode);
        let catalogue = self.catalogue.clone();
        let in_project = self.project.is_some();
        let editor = cx.new(|cx| NoteEditor::new(notes, note, &catalogue, mode, in_project, window, cx));
        let events = cx.subscribe_in(
            &editor,
            window,
            |this: &mut Self, editor, e: &NoteEvent, window, cx| match e {
                NoteEvent::Close => {
                    this.editor = None;
                    cx.notify();
                }
                NoteEvent::Open(id) => this.open(id, Focus::Text, window, cx),
                NoteEvent::Follow(title) => this.follow(title, cx),
                NoteEvent::Mode(mode) => {
                    this.state.mode = *mode;
                    this.save_state();
                    editor.update(cx, |e, cx| e.set_mode(*mode, cx));
                }
                NoteEvent::Menu(at) => {
                    let id = editor.read(cx).note().id.clone();
                    this.open_note_menu(id, *at, window, cx);
                }
            },
        );
        editor.update(cx, |e, cx| match focus {
            Focus::Stay => {}
            Focus::Text => e.focus_text(window, cx),
            Focus::Title => e.name_it(window, cx),
            Focus::History => e.show_history(cx),
        });
        self.editor = Some((editor, events));
        cx.notify();
    }

    /// Creates a note where one is looking, and opens it.
    pub(crate) fn create(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.loaded, Loaded::Ready) {
            // Its title depends on the others.
            self.wish = Some(Wish::Create);
            return;
        }
        let title = t(&msg!("notes-untitled"), cx).to_string();
        let title = free_title(&title, &self.catalogue.notes);
        self.create_named(title, Focus::Title, cx);
    }

    fn create_named(&mut self, title: String, focus: Focus, cx: &mut Context<Self>) {
        let new = NewNote {
            title,
            project_id: self.project.clone(),
            folder_id: self.state.place.folder(),
            ..NewNote::default()
        };
        // A new note is in none of these.
        if matches!(self.state.place, Place::Favorites | Place::Trash) {
            self.go(Place::All, cx);
        }
        self.tag = None;
        let notes = self.notes.clone();
        let task = cx.background_spawn(async move { notes.create(&new) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(id) => {
                    this.wanted = Some((id, focus));
                    this.open_wanted(cx);
                }
                Err(e) => failed(&e, cx),
            });
        })
        .detach();
    }

    /// Opens the note with this title, or creates it.
    fn follow(&mut self, title: &str, cx: &mut Context<Self>) {
        if !matches!(self.loaded, Loaded::Ready) {
            self.wish = Some(Wish::Follow(title.to_string()));
            return;
        }
        let wanted = key(title);
        // The oldest one, as the links are resolved.
        let found = self
            .catalogue
            .notes
            .iter()
            .filter(|n| key(&n.title) == wanted)
            .min_by_key(|n| (n.created_at, n.id.clone()))
            .map(|n| n.id.clone());
        match found {
            Some(id) => {
                self.wanted = Some((id, Focus::Text));
                self.open_wanted(cx);
            }
            None => match entity(title) {
                Some(named) => self.go_to(named, cx),
                None => self.create_named(title.to_string(), Focus::Text, cx),
            },
        }
    }

    /// Opens the task, the project or the commit a link names.
    fn go_to(&self, named: Named<'_>, cx: &mut Context<Self>) {
        use crate::commands::Action;
        use crate::nav::{ProjectTab, Route};
        let id_of = |list: &[(String, String)], name: &str| {
            let found = list.iter().find(|(_, title)| key(title) == key(name));
            found.and_then(|(id, _)| uuid::Uuid::parse_str(id).ok())
        };
        let window = self.window;
        let project = match named {
            Named::Task(name) => {
                let Some(task) = id_of(&self.catalogue.tasks, name) else {
                    Toasts::error(msg!("notes-linkNotFound"), ToastOptions::default(), cx);
                    return;
                };
                cx.defer(move |cx| {
                    let _ = window.update(cx, |_, window, cx| {
                        crate::shell::run_action(Action::ShowTask(task), window, cx);
                    });
                });
                return;
            }
            Named::Project(name)
            | Named::Commit {
                project: Some(name), ..
            } => id_of(&self.catalogue.projects, name),
            Named::Commit { project: None, .. } => {
                let note = self.editor.as_ref().map(|(e, _)| e.read(cx).note().id.clone());
                let note = self.catalogue.notes.iter().find(|n| Some(&n.id) == note.as_ref());
                note.and_then(|n| uuid::Uuid::parse_str(n.project_id.as_deref()?).ok())
            }
        };
        let Some(project) = project else {
            Toasts::error(msg!("notes-linkNotFound"), ToastOptions::default(), cx);
            return;
        };
        let commit = match named {
            Named::Commit { hash, .. } => Some(nexora_tasks::Link {
                kind: nexora_tasks::LinkKind::Commit,
                reference: hash.to_string(),
                title: String::new(),
                project_id: Some(project.to_string()),
            }),
            _ => None,
        };
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, cx| match commit {
                Some(link) => crate::shell::open_link(&link, window, cx),
                None => crate::shell::run_action(
                    Action::Go(Route::Project(project, ProjectTab::Overview)),
                    window,
                    cx,
                ),
            });
        });
    }

    /// Opens a note (from the palette), once the notes are read.
    pub(crate) fn show(&mut self, id: String, cx: &mut Context<Self>) {
        self.wanted = Some((id, Focus::Text));
        self.open_wanted(cx);
    }

    /// Opens the note of the day, named by its date.
    pub(crate) fn today(&mut self, cx: &mut Context<Self>) {
        self.follow(&crate::tasks::today().iso(), cx);
    }

    /// Puts notes in the trash; the toast takes them out again.
    fn delete(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        if self.opened(cx).is_some_and(|id| ids.contains(&id)) {
            // It is written first: the trash keeps the last words.
            self.editor = None;
        }
        let notes = self.notes.clone();
        let undo = (notes.clone(), ids.clone());
        let task = cx.background_spawn(async move { notes.delete(&ids) });
        cx.spawn(async move |_, cx| {
            let result = task.await;
            cx.update(|cx| match result {
                Ok(()) => {
                    let action = ToastAction {
                        label: msg!("notes-undo").into(),
                        run: Rc::new(move |_, cx| {
                            if let Err(e) = undo.0.restore(&undo.1) {
                                failed(&e, cx);
                            }
                        }),
                    };
                    let options = ToastOptions {
                        action: Some(action),
                        ..ToastOptions::default()
                    };
                    Toasts::success(msg!("notes-deleted"), options, cx);
                }
                Err(e) => failed(&e, cx),
            });
        })
        .detach();
        cx.notify();
    }

    fn clear_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tag = None;
        self.found = None;
        self.search.update(cx, |s, cx| s.clear(window, cx));
        self.refresh(cx);
    }
}

impl NotesView {
    fn tree_column(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let folder = match &self.state.place {
            Place::Folder(id) => Some(id.clone()),
            _ => None,
        };
        let more = folder.map(|id| {
            IconButton::new(
                "notes-folder-menu",
                IconName::MoreHorizontal,
                msg!("notes-folderActions"),
            )
            .size(ButtonSize::Xs)
            .on_click(cx.listener(move |this, e: &gpui::ClickEvent, window, cx| {
                let at = e.position();
                this.open_folder_menu(id.clone(), at, window, cx);
            }))
        });
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(TREE_WIDTH))
            .h_full()
            .min_h_0()
            .border_r_1()
            .border_color(theme.palette.border)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(2.0))
                    .h(px(44.0))
                    .pl(px(12.0))
                    .pr(px(8.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .child(
                        div()
                            .flex_1()
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_muted)
                            .child(t(&msg!("notes-folders"), cx)),
                    )
                    .children(more)
                    .child(
                        IconButton::new("notes-new-folder", IconName::FolderPlus, msg!("notes-newFolder"))
                            .size(ButtonSize::Xs)
                            .on_click(cx.listener(|this, _, window, cx| {
                                let parent = this.state.place.folder();
                                this.ask_folder(parent, window, cx);
                            })),
                    ),
            )
            .child(div().flex_1().min_h_0().child(self.tree.clone()))
    }

    fn list_column(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tag = self.tag.as_ref().and_then(|id| {
            let found = self.catalogue.tags.iter().find(|t| t.tag.id == *id)?;
            Some(found.tag.name.clone())
        });
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .h(px(44.0))
            .px(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(div().flex_1().min_w_0().child(self.search.clone()))
            .child(
                IconButton::new("notes-tags", IconName::Tag, msg!("notes-filterTag"))
                    .size(ButtonSize::Sm)
                    .pressed(tag.is_some())
                    .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                        let at = e.position();
                        this.open_tag_filter(at, window, cx);
                    })),
            )
            .child(
                IconButton::new("notes-new", IconName::Plus, msg!("notes-new"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Primary)
                    .on_click(cx.listener(|this, _, _, cx| this.create(cx))),
            );
        let filter = tag.map(|name| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.0))
                .px(px(12.0))
                .py(px(4.0))
                .border_b_1()
                .border_color(theme.palette.border)
                .child(Badge::new(Text::data(name)).tone(Tone::Accent).shrink())
                .child(
                    IconButton::new("notes-tag-clear", IconName::X, msg!("notes-clearFilters"))
                        .size(ButtonSize::Xs)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.tag = None;
                            this.refresh(cx);
                        })),
                )
        });
        let content = if self.shown.is_empty() {
            self.empty(cx)
        } else {
            self.list(theme, cx)
        };
        div()
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .flex_none()
            .w(px(LIST_WIDTH))
            .border_r_1()
            .border_color(theme.palette.border)
            .child(head)
            .children(filter)
            .child(content)
    }

    fn empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let filtering = self.found.is_some() || self.tag.is_some();
        let state = if filtering {
            EmptyState::new(IconName::SearchX, msg!("notes-noResult")).action(
                Button::new("notes-empty-clear", msg!("notes-clearFilters"))
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(|this, _, window, cx| this.clear_filters(window, cx))),
            )
        } else if self.state.place == Place::Favorites {
            EmptyState::new(IconName::Star, msg!("notes-noFavorite"))
        } else {
            EmptyState::new(IconName::NotebookPen, msg!("notes-empty")).action(
                Button::new("notes-empty-new", msg!("notes-new"))
                    .size(ButtonSize::Sm)
                    .icon(IconName::Plus)
                    .on_click(cx.listener(|this, _, _, cx| this.create(cx))),
            )
        };
        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .child(state)
            .into_any_element()
    }

    fn trash_column(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let now = now_millis();
        let rows: Vec<_> = self
            .trash
            .iter()
            .map(|note| {
                let id = note.id.clone();
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(16.0))
                    .py(px(6.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .text_size(text_px(text::SM.size))
                    .child(div().flex_1().min_w_0().truncate().child(note.title.clone()))
                    .child(
                        div().flex_none().text_color(theme.palette.text_faint).child(
                            RelativeTime::new(
                                SharedString::from(format!("deleted-{id}")),
                                note.deleted_at.unwrap_or(now),
                            )
                            .now(now),
                        ),
                    )
                    .child(
                        Button::new(SharedString::from(format!("restore-{id}")), msg!("notes-restore"))
                            .size(ButtonSize::Sm)
                            .icon(IconName::Undo2)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let (notes, id) = (this.notes.clone(), id.clone());
                                run(move || notes.restore(&[id]), cx);
                            })),
                    )
            })
            .collect();
        let empty = rows.is_empty();
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .min_h(px(44.0))
            .px(px(16.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(
                div()
                    .flex_1()
                    .text_size(text_px(text::SM.size))
                    .text_color(theme.palette.text_muted)
                    .child(t(&msg!("notes-trashHelp", days = nexora_notes::TRASH_DAYS), cx)),
            )
            .when(!empty, |d| {
                d.child(
                    Button::new("notes-trash-empty", msg!("notes-emptyTrash"))
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Danger)
                        .on_click(cx.listener(|this, _, window, cx| this.ask_empty_trash(window, cx))),
                )
            });
        let content = if empty {
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(EmptyState::new(IconName::Trash2, msg!("notes-trashEmpty")))
                .into_any_element()
        } else {
            div()
                .id("notes-trash-list")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(rows)
                .scrollbar()
                .into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .child(head)
            .child(content)
    }

    fn body(&self, theme: &Theme, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let width = nexora_ui::scale::logical(window.viewport_size().width);
        let editor = self.editor.as_ref().map(|(e, _)| e.clone());
        let alone = editor.is_some() && width < NARROW;
        let tree = self.project.is_none() && (editor.is_none() || width >= MEDIUM);
        if let Some(editor) = &editor {
            // A button goes back to what is hidden.
            let hides = alone || (self.project.is_none() && !tree);
            editor.update(cx, |e, cx| e.set_alone(hides, cx));
        }
        let trash = self.state.place == Place::Trash;
        let right = if trash {
            self.trash_column(theme, cx).into_any_element()
        } else if let Some(editor) = editor {
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .min_h_0()
                .child(editor)
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .justify_center()
                .child(
                    EmptyState::new(IconName::NotebookPen, msg!("notes-choose"))
                        .description(msg!("notes-chooseDescription")),
                )
                .into_any_element()
        };
        let list = !trash && !alone;
        // Read very fast: nothing flickers in its place.
        let right = if self.opening.is_some() && !trash {
            div().flex_1().into_any_element()
        } else {
            right
        };
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .when(tree || trash, |d| d.child(self.tree_column(theme, cx)))
            .when(list, |d| d.child(self.list_column(theme, cx)))
            .child(right)
            .into_any_element()
    }
}

impl Render for NotesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let body = match &self.loaded {
            Loaded::Loading => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(Spinner::new())
                .into_any_element(),
            Loaded::Failed(e) => ErrorState::new("notes-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.load(cx)))
                .into_any_element(),
            Loaded::Ready => self.body(&theme, window, cx),
        };
        let header = self.project.is_none().then(|| {
            let count = div()
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_faint)
                .child(t(&msg!("notes-count", count = self.catalogue.notes.len()), cx));
            let (filtered, show_all) = (self.filtered, self.show_all);
            ViewHeader::new(IconName::NotebookPen, msg!("notes-label")).action(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(count)
                    .when(filtered, |d| {
                        d.child(
                            crate::views::workspace_toggle("notes-show-all", show_all).on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.show_all = !this.show_all;
                                    this.load(cx);
                                },
                            )),
                        )
                    })
                    .child(
                        IconButton::new("notes-more", IconName::MoreHorizontal, msg!("notes-actions"))
                            .size(ButtonSize::Sm)
                            .no_tooltip()
                            .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                                this.open_page_menu(e.position(), window, cx);
                            })),
                    ),
            )
        });
        div()
            .id("notes-view")
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .children(header)
            .child(body)
            .child(self.folder_menu.clone())
            .child(self.page_menu.clone())
            .child(self.note_menu.clone())
            .child(self.pick_menu.clone())
            .children(self.dialog.as_ref().map(|(d, _)| d.clone()))
            .children(self.naming.as_ref().map(|(d, _)| d.clone()))
    }
}
