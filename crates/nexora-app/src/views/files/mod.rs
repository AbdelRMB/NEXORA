//! The files of a project: its tree with the state of git, the search of a
//! name, and the file chosen beside it, edited; files and folders created,
//! renamed, copied or sent to the recycle bin.

mod changes;
mod menus;
mod preview;
mod state;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, Axis, Context, Entity, EventEmitter, Focusable, Global, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::{AppError, CancelToken, ErrorCode, Event};
use nexora_files::{Watcher, parent_of};
use nexora_git::{STATUS_CHANGED, StatusChanged};
use nexora_i18n::msg;
use nexora_ui::scale::px;
use nexora_ui::state::observe_events;
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::Theme;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{EmptyState, ErrorState, Spinner};
use nexora_widgets::input::SearchInput;
use nexora_widgets::menu::Menu;
use nexora_widgets::splitter::{PanelResized, PanelSide, PanelState, Splitter};
use nexora_widgets::tree::{TreeActivated, TreeMenu, TreeOpened, TreeSelected, TreeView};
use nexora_widgets::{ButtonSize, IconButton, IconName};

use self::preview::{FilePreview, PreviewEvent};
use self::state::{FilesState, Marks, Node, Shown, WIDTH, favorites_id, find, flat};
use super::tasks::{detail::failed, run};
use crate::files::{FILES_CHANGED, Files, FilesChanged, Folder};
use crate::startup::Services;
use crate::views::git::model::split_path;
use crate::views::projects::name_dialog::NameDialog;

/// Below this width of the window, a file takes the whole place.
const NARROW: f32 = 960.0;

/// What the files of a project looked like when they were left, for the
/// time of the session: the open folders and the file shown.
#[derive(Default)]
struct Left(HashMap<String, (Vec<SharedString>, Option<String>)>);

impl Global for Left {}

/// Asked from the project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilesEvent {
    /// Show the changes of a file in the Git tab.
    Changes(String),
    /// Show the history of a file in the Git tab.
    History(String),
}

/// The names of the files, for the search.
enum Names {
    /// Not read yet, or changed since.
    Stale,
    Loading,
    Ready(Arc<Vec<String>>),
}

/// The files of a project.
#[allow(clippy::struct_excessive_bools, reason = "independent switches")]
pub struct FilesView {
    files: Files,
    project: String,
    state_file: PathBuf,
    state: FilesState,
    /// The folders read, by path (empty: the project).
    folders: HashMap<String, Folder>,
    error: Option<AppError>,
    marks: Marks,
    reading_marks: bool,
    marks_again: bool,
    favorites: Vec<String>,
    names: Names,
    /// The results of the search; `None` without one.
    results: Option<Vec<String>>,
    searches: usize,
    /// Only the changed files.
    only_changed: bool,
    search: Entity<SearchInput>,
    tree: Entity<TreeView>,
    panel: Entity<PanelState>,
    preview: Entity<FilePreview>,
    /// A file is shown.
    shown: bool,
    menu: Entity<Menu>,
    options: Entity<Menu>,
    /// The path the menu acts on.
    target: String,
    dialog: Option<(Entity<ConfirmDialog>, Subscription)>,
    /// The name asked for a new item or a new name.
    naming: Option<(Entity<NameDialog>, Subscription)>,
    /// The row of the tree of the file shown.
    row: Option<SharedString>,
    _watcher: Option<Watcher>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for FilesView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FilesView")
            .field("folders", &self.folders.len())
            .finish_non_exhaustive()
    }
}

impl EventEmitter<FilesEvent> for FilesView {}

impl FilesView {
    /// The files of the project `project`.
    #[allow(clippy::too_many_lines, reason = "the parts of the view and their events")]
    pub fn new(
        project: String,
        services: &Arc<Services>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state_file = FilesState::file(&services.paths.data);
        let state = FilesState::load(&state_file);
        let search = cx.new(|cx| SearchInput::new(msg!("files-search"), msg!("files-search"), window, cx));
        let tree = cx.new(|cx| TreeView::new(msg!("files-label"), Vec::new(), cx));
        let panel = cx.new(|_| PanelState::new(state.width, WIDTH.1, WIDTH.2));
        let files = services.files.clone();
        let preview = cx.new(|cx| FilePreview::new(files.clone(), project.clone(), window, cx));
        let menu = cx.new(|cx| Menu::new(msg!("files-actions"), Vec::new(), cx));
        let options = cx.new(|cx| Menu::new(msg!("files-options"), Vec::new(), cx));
        let subscriptions = vec![
            cx.subscribe(&search, |this: &mut Self, _, _: &Changed, cx| this.look(cx)),
            cx.subscribe_in(
                &search,
                window,
                |this: &mut Self, _, _: &Submitted, window, cx| {
                    if let Some(first) = this.results.as_ref().and_then(|r| r.first().cloned()) {
                        this.choose(&first, None, window, cx);
                    }
                },
            ),
            cx.subscribe_in(
                &tree,
                window,
                |this: &mut Self, _, e: &TreeSelected, window, cx| {
                    if let Node::Path(path) = Node::parse(&e.0)
                        && !this.is_folder(&path)
                    {
                        this.choose(&path, Some(e.0.clone()), window, cx);
                    }
                },
            ),
            cx.subscribe(&tree, |this: &mut Self, _, e: &TreeActivated, cx| {
                if let Node::Path(path) = Node::parse(&e.0)
                    && !this.is_folder(&path)
                {
                    this.edit(path, 0, cx);
                }
            }),
            cx.subscribe(&tree, |this: &mut Self, _, e: &TreeOpened, cx| {
                this.read(vec![e.0.to_string()], cx);
            }),
            cx.subscribe_in(&tree, window, |this: &mut Self, _, e: &TreeMenu, window, cx| {
                if let Node::Path(path) = Node::parse(&e.id) {
                    this.open_menu(path, e.position, window, cx);
                }
            }),
            cx.subscribe(&panel, |this: &mut Self, _, e: &PanelResized, _| {
                this.state.width = e.size;
                this.save();
            }),
            cx.subscribe_in(&preview, window, Self::on_preview),
            cx.subscribe_in(&menu, window, Self::on_menu),
            cx.subscribe_in(&options, window, Self::on_options),
            cx.on_release(|this, cx| this.leave(cx)),
        ];
        let mine = project.clone();
        observe_events(
            cx,
            &[FILES_CHANGED, STATUS_CHANGED],
            move |this: &mut Self, event: &Event, cx| {
                if let Some(change) = event.payload::<FilesChanged>()
                    && change.project_id == mine
                {
                    this.changed(change.folders.as_deref(), cx);
                } else if event
                    .payload::<StatusChanged>()
                    .is_some_and(|s| s.project_ids.contains(&mine))
                {
                    this.read_marks(cx);
                }
            },
        );
        let mut view = Self {
            files,
            project,
            state_file,
            state,
            folders: HashMap::new(),
            error: None,
            marks: Marks::default(),
            reading_marks: false,
            marks_again: false,
            favorites: Vec::new(),
            names: Names::Stale,
            results: None,
            searches: 0,
            only_changed: false,
            search,
            tree,
            panel,
            preview,
            shown: false,
            menu,
            options,
            target: String::new(),
            dialog: None,
            naming: None,
            row: None,
            _watcher: None,
            _subscriptions: subscriptions,
        };
        view.start(cx);
        view
    }

    /// Reads the project, and what was open when it was left.
    #[allow(
        clippy::used_underscore_binding,
        reason = "kept only to be dropped with the view"
    )]
    fn start(&mut self, cx: &mut Context<Self>) {
        let left = cx.default_global::<Left>().0.get(&self.project).cloned();
        let (open, shown) = left.unwrap_or_else(|| (vec![favorites_id()], None));
        let mut folders = vec![String::new()];
        folders.extend(
            open.iter()
                .map(ToString::to_string)
                .filter(|id| *id != favorites_id()),
        );
        self.tree.update(cx, |t, cx| t.expand(open, cx));
        self.read(folders, cx);
        self.read_marks(cx);
        self.read_favorites(cx);
        if let Some(path) = shown {
            self.show(&path, cx);
        }
        let (files, project) = (self.files.clone(), self.project.clone());
        let task = cx.background_spawn(async move { files.watch(&project) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, _| match result {
                Ok(watcher) => this._watcher = Some(watcher),
                // The button reads the files again.
                Err(e) => tracing::warn!(error = %e, "the files are not watched"),
            });
        })
        .detach();
    }

    fn leave(&self, cx: &mut App) {
        let open = self.tree.read(cx).expanded().iter().cloned().collect();
        let shown = self.shown.then(|| self.preview.read(cx).path().to_string());
        cx.default_global::<Left>()
            .0
            .insert(self.project.clone(), (open, shown));
    }

    fn save(&self) {
        if let Err(e) = self.state.save(&self.state_file) {
            tracing::warn!(error = %e, "cannot save the display of the files");
        }
    }

    /// Reads folders in the background.
    fn read(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        let (files, project) = (self.files.clone(), self.project.clone());
        let task = cx.background_spawn(async move {
            paths
                .into_iter()
                .map(|path| {
                    let result = files.folder(&project, &path);
                    (path, result)
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let read = task.await;
            let _ = this.update(cx, |this, cx| this.folders_read(read, cx));
        })
        .detach();
    }

    fn folders_read(&mut self, read: Vec<(String, Result<Folder, AppError>)>, cx: &mut Context<Self>) {
        let mut failures = Vec::new();
        for (path, result) in read {
            match result {
                Ok(folder) => {
                    if path.is_empty() {
                        self.error = None;
                    }
                    self.folders.insert(path, folder);
                }
                Err(e) => {
                    self.folders.remove(&path);
                    if path.is_empty() {
                        self.error = Some(e);
                    } else if e.code() != ErrorCode::PathNotFound {
                        // Gone: its row goes with the folder it was in.
                        failures.push(SharedString::from(path));
                    }
                }
            }
        }
        self.refresh(cx);
        self.tree.update(cx, |tree, cx| {
            for id in &failures {
                tree.fail(id, cx);
            }
        });
    }

    /// Something changed on the disk, in these folders (`None`: anywhere).
    fn changed(&mut self, folders: Option<&[String]>, cx: &mut Context<Self>) {
        self.read_favorites(cx);
        if folders.is_some_and(<[String]>::is_empty) {
            return;
        }
        let known: Vec<String> = self
            .folders
            .keys()
            .filter(|path| folders.is_none_or(|f| f.contains(path)))
            .cloned()
            .collect();
        if !known.is_empty() {
            self.read(known, cx);
        }
        self.read_marks(cx);
        self.names = match std::mem::replace(&mut self.names, Names::Stale) {
            // Read once more by the search in progress.
            Names::Loading => Names::Loading,
            _ => Names::Stale,
        };
        if self.results.is_some() {
            self.look(cx);
        }
        let shown = self.preview.read(cx).path().to_string();
        if self.shown && folders.is_none_or(|f| f.iter().any(|f| f == parent_of(&shown))) {
            self.preview.update(cx, FilePreview::reload);
        }
    }

    /// Reads everything shown again.
    fn reload(&mut self, cx: &mut Context<Self>) {
        self.folders.entry(String::new()).or_default();
        self.changed(None, cx);
    }

    fn read_marks(&mut self, cx: &mut Context<Self>) {
        if self.reading_marks {
            self.marks_again = true;
            return;
        }
        self.reading_marks = true;
        let (files, project) = (self.files.clone(), self.project.clone());
        let task = cx.background_spawn(async move {
            let mut marks = Marks::of(files.status(&project).as_ref());
            marks.changed = files.without_linked(&project, marks.changed);
            marks
        });
        cx.spawn(async move |this, cx| {
            let marks = task.await;
            let _ = this.update(cx, |this, cx| {
                this.reading_marks = false;
                if marks != this.marks {
                    this.marks = marks;
                    this.refresh(cx);
                }
                if std::mem::take(&mut this.marks_again) {
                    this.read_marks(cx);
                }
            });
        })
        .detach();
    }

    fn read_favorites(&mut self, cx: &mut Context<Self>) {
        let (files, project) = (self.files.clone(), self.project.clone());
        let task = cx.background_spawn(async move { files.favorites(&project) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(favorites) if favorites != this.favorites => {
                    this.favorites = favorites;
                    this.refresh(cx);
                }
                Ok(_) => {}
                Err(e) => tracing::warn!(error = %e, "cannot read the favourite files"),
            });
        })
        .detach();
    }

    /// Whether `path` is a folder of the tree.
    fn is_folder(&self, path: &str) -> bool {
        self.folders.get(parent_of(path)).is_some_and(|f| {
            f.items
                .iter()
                .any(|i| i.entry.path == path && i.entry.kind == nexora_files::Kind::Folder)
        })
    }

    /// Builds the rows of the tree again.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let rows = if let Some(results) = &self.results {
            flat(results, &self.marks)
        } else if self.only_changed {
            flat(&self.marks.changed, &self.marks)
        } else {
            Shown {
                folders: &self.folders,
                marks: &self.marks,
                favorites: &self.favorites,
                state: &self.state,
            }
            .tree()
        };
        self.tree.update(cx, |t, cx| t.set_roots(rows, cx));
        self.sync_preview(cx);
        cx.notify();
    }

    fn sync_preview(&self, cx: &mut Context<Self>) {
        let path = self.preview.read(cx).path().to_string();
        let (letter, favorite) = (self.marks.letter(&path), self.favorites.contains(&path));
        self.preview.update(cx, |p, cx| {
            if (p.letter, p.favorite) != (letter, favorite) {
                (p.letter, p.favorite) = (letter, favorite);
                cx.notify();
            }
        });
    }

    /// Applies the text of the search field.
    fn look(&mut self, cx: &mut Context<Self>) {
        let query = self.search.read(cx).text(cx).trim().to_string();
        self.searches += 1;
        if query.is_empty() {
            self.results = None;
            self.refresh(cx);
            return;
        }
        let names = match &self.names {
            Names::Ready(names) => names.clone(),
            Names::Loading => return,
            Names::Stale => {
                self.read_names(cx);
                return;
            }
        };
        // Only the last search counts.
        let asked = self.searches;
        let pool = self.only_changed.then(|| self.marks.changed.clone());
        let task = cx.background_spawn(async move { find(pool.as_ref().unwrap_or(&names), &query) });
        cx.spawn(async move |this, cx| {
            let results = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.searches == asked {
                    this.results = Some(results);
                    this.refresh(cx);
                }
            });
        })
        .detach();
    }

    fn read_names(&mut self, cx: &mut Context<Self>) {
        self.names = Names::Loading;
        let (files, project) = (self.files.clone(), self.project.clone());
        let task = cx.background_spawn(async move { files.names(&project, &CancelToken::new()) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(names) => this.names = Names::Ready(Arc::new(names)),
                    Err(e) => {
                        tracing::warn!(error = %e, "cannot read the names of the files");
                        // Nothing found, rather than a search that never ends.
                        this.names = Names::Ready(Arc::default());
                    }
                }
                this.look(cx);
            });
        })
        .detach();
        cx.notify();
    }

    /// Puts the cursor in the search field.
    pub fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.search.focus_handle(cx);
        window.focus(&focus, cx);
    }

    /// Shows a file chosen, once the changes of the one shown are saved or
    /// given up.
    fn choose(&mut self, path: &str, row: Option<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.preview.read(cx).path().to_string();
        let modified = self.preview.read(cx).is_modified(cx);
        if shown == path && modified {
            return;
        }
        if !modified {
            self.row = row;
            self.show(path, cx);
            return;
        }
        let name = split_path(&shown).1.to_string();
        let mut spec = Confirmation::new(msg!("files-discardTitle", name = name), msg!("files-discard"));
        spec.description = Some(msg!("files-discardDescription").into());
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let path = path.to_string();
        let done = cx.subscribe(
            &dialog,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.dialog = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    this.row.clone_from(&row);
                    this.show(&path, cx);
                } else {
                    // The tree shows the file still open.
                    let id = this
                        .row
                        .clone()
                        .or_else(|| Some(SharedString::from(shown.clone())));
                    this.tree.update(cx, |t, cx| t.set_selected(id, cx));
                }
                cx.notify();
            },
        );
        self.dialog = Some((dialog, done));
        cx.notify();
    }

    /// Shows a file.
    fn show(&mut self, path: &str, cx: &mut Context<Self>) {
        self.shown = true;
        self.preview.update(cx, |p, cx| p.show(path, cx));
        self.sync_preview(cx);
        cx.notify();
    }

    /// Opens a file in the editor.
    fn edit(&self, path: String, line: u32, cx: &mut Context<Self>) {
        let (files, project) = (self.files.clone(), self.project.clone());
        run(move || files.open_in_editor(&project, &path, line), cx);
    }

    fn set_favorite(&self, path: String, cx: &mut Context<Self>) {
        let on = !self.favorites.contains(&path);
        let (files, project) = (self.files.clone(), self.project.clone());
        run(move || files.set_favorite(&project, &path, on), cx);
    }

    fn on_preview(
        &mut self,
        preview: &Entity<FilePreview>,
        event: &PreviewEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = preview.read(cx).path().to_string();
        match event {
            PreviewEvent::Editor(line) => self.edit(path, *line, cx),
            PreviewEvent::System => self.open_system(path, window, cx),
            PreviewEvent::Menu(at) => self.open_menu(path, *at, window, cx),
            PreviewEvent::Favorite => self.set_favorite(path, cx),
            PreviewEvent::Changes => cx.emit(FilesEvent::Changes(path)),
            PreviewEvent::Back => {
                self.shown = false;
                cx.notify();
            }
        }
    }

    fn toolbar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let git = self.marks.git;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.0))
            .h(px(44.0))
            .px(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(div().flex_1().min_w_0().mr(px(2.0)).child(self.search.clone()))
            .when(git, |d| {
                d.child(
                    IconButton::new("files-changed", IconName::FileDiff, msg!("files-onlyChanged"))
                        .size(ButtonSize::Sm)
                        .pressed(self.only_changed)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.only_changed = !this.only_changed;
                            this.look(cx);
                        })),
                )
            })
            .child(
                IconButton::new("files-new-file", IconName::FilePlus, msg!("files-newFile"))
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(|this, _, window, cx| {
                        let folder = this.target_folder(cx);
                        this.ask_new(folder, false, window, cx);
                    })),
            )
            .child(
                IconButton::new("files-new-folder", IconName::FolderPlus, msg!("files-newFolder"))
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(|this, _, window, cx| {
                        let folder = this.target_folder(cx);
                        this.ask_new(folder, true, window, cx);
                    })),
            )
            .child(
                IconButton::new(
                    "files-options",
                    IconName::SlidersHorizontal,
                    msg!("files-options"),
                )
                .size(ButtonSize::Sm)
                .no_tooltip()
                .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                    this.open_options(e.position(), window, cx);
                })),
            )
    }

    fn list(&self, cx: &mut Context<Self>) -> AnyElement {
        let place = |child: AnyElement| {
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(child)
                .into_any_element()
        };
        if let Some(e) = &self.error {
            return ErrorState::new("files-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.reload(cx)))
                .into_any_element();
        }
        let searching = !self.search.read(cx).text(cx).trim().is_empty();
        if searching && self.results.is_none() {
            return place(Spinner::new().into_any_element());
        }
        let empty = match &self.results {
            Some(results) => results
                .is_empty()
                .then(|| EmptyState::new(IconName::SearchX, msg!("files-noResult"))),
            None if self.only_changed => self
                .marks
                .changed
                .is_empty()
                .then(|| EmptyState::new(IconName::CircleCheck, msg!("files-noChange"))),
            None => match self.folders.get("") {
                None => return place(Spinner::new().into_any_element()),
                Some(root) => root
                    .items
                    .is_empty()
                    .then(|| EmptyState::new(IconName::FolderOpen, msg!("files-emptyFolder"))),
            },
        };
        if let Some(empty) = empty {
            return place(empty.into_any_element());
        }
        div()
            .flex_1()
            .min_h_0()
            .py(px(4.0))
            .child(self.tree.clone())
            .into_any_element()
    }
}

impl Render for FilesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let narrow = nexora_ui::scale::logical(window.viewport_size().width) < NARROW;
        self.preview.update(cx, |p, _| p.alone = narrow);
        let tree = div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(self.toolbar(&theme, cx))
            .child(self.list(cx));
        let body = if narrow {
            if self.shown {
                self.preview.clone().into_any_element()
            } else {
                tree.into_any_element()
            }
        } else {
            let right = if self.shown {
                self.preview.clone().into_any_element()
            } else {
                div()
                    .flex()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .child(
                        EmptyState::new(IconName::File, msg!("files-choose"))
                            .description(msg!("files-chooseDescription")),
                    )
                    .into_any_element()
            };
            Splitter::new(
                "files-split",
                Axis::Horizontal,
                PanelSide::Start,
                &self.panel,
                msg!("files-width"),
                tree,
                right,
            )
            .into_any_element()
        };
        div()
            .id("files-view")
            .size_full()
            .min_h_0()
            .child(body)
            .child(self.menu.clone())
            .child(self.options.clone())
            .children(self.dialog.as_ref().map(|(d, _)| d.clone()))
            .children(self.naming.as_ref().map(|(d, _)| d.clone()))
    }
}
