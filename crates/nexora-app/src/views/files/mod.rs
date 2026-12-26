//! The files of a project: its tree with the state of git, the search of a
//! name, and the file chosen beside it, edited; files and folders created,
//! renamed, copied or sent to the recycle bin.

mod assist;
mod authors;
mod changes;
mod clash;
mod coding;
mod content;
mod menus;
mod moves;
pub(crate) mod outline;
mod places;
mod preview;
mod refactor;
mod run;
pub(crate) mod session;
mod split;
mod state;
mod tabs;
mod workflow;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, Axis, Context, Entity, EventEmitter, Focusable, Global, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Window, div, prelude::FluentBuilder,
};
use nexora_core::{AppError, CancelToken, ErrorCode, Event};
use nexora_files::{Watcher, parent_of};
use nexora_git::{STATUS_CHANGED, StatusChanged};
use nexora_i18n::msg;
use nexora_ui::scale::px;
use nexora_ui::state::observe_events;
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::Theme;
use nexora_widgets::dialog::ConfirmDialog;
use nexora_widgets::feedback::{EmptyState, ErrorState, Spinner};
use nexora_widgets::input::SearchInput;
use nexora_widgets::menu::Menu;
use nexora_widgets::splitter::{PanelResized, PanelSide, PanelState, Splitter};
use nexora_widgets::tree::{
    TreeActivated, TreeBlankActivated, TreeBlankMenu, TreeFilesDropped, TreeMenu, TreeMoved, TreeOpened,
    TreeSelected, TreeView,
};
use nexora_widgets::{ButtonSize, IconButton, IconName};

use self::preview::{FilePreview, PreviewEvent};
pub(crate) use self::preview::{format_of, language_of};
use self::state::{FilesState, Marks, Node, Shown, WIDTH, favorites_id, flat};
pub(crate) use self::state::{find, icon_of};
use super::tasks::{detail::failed, run};
use crate::files::{FILES_CHANGED, Files, FilesChanged, Folder};
use crate::startup::Services;
use crate::views::projects::name_dialog::NameDialog;

/// Below this width of the window, a file takes the whole place.
const NARROW: f32 = 960.0;

/// The files of the projects seen, kept for the session: leaving the tab
/// loses neither the files open nor what was typed in them. The last one
/// asked for comes last.
#[derive(Default)]
struct Kept(Vec<(String, Entity<FilesView>)>);

impl Kept {
    fn take(&mut self, project: &str) -> Option<Entity<FilesView>> {
        let at = self.0.iter().position(|(p, _)| p == project)?;
        Some(self.0.remove(at).1)
    }
}

/// Projects whose files stay in memory; the tabs of the others are read
/// again from the disk.
const MAX_KEPT: usize = 8;

impl Global for Kept {}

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
    settings: Arc<nexora_settings::Registry>,
    project: String,
    /// A folder open in the editor, not a project: no Git tab, no command
    /// to run, no favourites.
    apart: bool,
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
    code_help: crate::code_help::CodeHelp,
    /// The panel under the files.
    places: Option<places::Places>,
    /// The files open.
    tabs: Vec<tabs::Tab>,
    /// The tab on screen, in the active pane.
    active: usize,
    /// The second pane, when there is one.
    split: Option<split::Split>,
    /// The tabs are on screen (a narrow window shows the tree or them).
    shown: bool,
    menu: Entity<Menu>,
    options: Entity<Menu>,
    /// The search in the content of the files.
    content: content::ContentSearch,
    /// What can run, and the menu that lists it.
    terminal: crate::terminals::TerminalService,
    run_menu: Entity<Menu>,
    runs: Vec<crate::terminals::Runnable>,
    /// The path the menu acts on.
    target: String,
    /// What was cut or copied in the tree.
    clip: Option<moves::Clip>,
    dialog: Option<(Entity<ConfirmDialog>, Subscription)>,
    /// Where the tabs and the changes not saved are kept.
    store: Option<session::Store>,
    /// What was kept is open again.
    restored: bool,
    persisting: Option<gpui::Task<()>>,
    /// The name asked for a new item or a new name.
    naming: Option<(Entity<NameDialog>, Subscription)>,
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
    /// The files of the project `project`, as they were left.
    pub fn kept(
        project: String,
        services: &Arc<Services>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let view = match cx.default_global::<Kept>().take(&project) {
            Some(view) => view,
            None => cx.new(|cx| Self::new(project.clone(), services, window, cx)),
        };
        cx.default_global::<Kept>().0.push((project, view.clone()));
        Self::forget_old(cx);
        view
    }

    /// The projects whose files are in memory.
    #[cfg(test)]
    pub(crate) fn kept_projects(cx: &mut App) -> Vec<String> {
        let kept = &cx.default_global::<Kept>().0;
        kept.iter().map(|(project, _)| project.clone()).collect()
    }

    /// Lets go of the projects seen long ago: neither those with changes
    /// not saved, nor those shown in their own window.
    fn forget_old(cx: &mut App) {
        let kept = &cx.default_global::<Kept>().0;
        let Some(over) = kept.len().checked_sub(MAX_KEPT).filter(|n| *n > 0) else {
            return;
        };
        let candidates = kept[..kept.len() - 1].to_vec();
        let old: Vec<String> = candidates
            .into_iter()
            .filter(|(project, view)| {
                let apart = project.parse().is_ok_and(|id| {
                    crate::windows::handle_of(crate::windows::Scene::Project(id), cx).is_some()
                });
                !apart && view.read(cx).unsaved(cx) == 0
            })
            .take(over)
            .map(|(project, _)| project)
            .collect();
        for project in old {
            Self::release(&project, cx);
        }
    }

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
        let tree = cx.new(|cx| TreeView::new(msg!("files-label"), Vec::new(), cx).droppable());
        let panel = cx.new(|_| PanelState::new(state.width, WIDTH.1, WIDTH.2));
        let files = services.files.clone();
        let menu = cx.new(|cx| Menu::new(msg!("files-actions"), Vec::new(), cx));
        let options = cx.new(|cx| Menu::new(msg!("files-options"), Vec::new(), cx));
        let run_menu = cx.new(|cx| Menu::new(msg!("files-runMenu"), Vec::new(), cx));
        let subscriptions = vec![
            cx.subscribe(&search, |this: &mut Self, _, _: &Changed, cx| {
                if this.content.on {
                    this.search_content(cx);
                } else {
                    this.look(cx);
                }
            }),
            cx.subscribe_in(
                &search,
                window,
                |this: &mut Self, _, _: &Submitted, window, cx| {
                    if let Some(first) = this.results.as_ref().and_then(|r| r.first().cloned()) {
                        this.choose(&first, window, cx);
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
                        this.choose(&path, window, cx);
                    }
                },
            ),
            // Enter or a double click: the file stays open.
            cx.subscribe_in(
                &tree,
                window,
                |this: &mut Self, _, e: &TreeActivated, window, cx| {
                    if let Node::Path(path) = Node::parse(&e.0)
                        && !this.is_folder(&path)
                    {
                        this.open(&path, true, None, window, cx);
                    }
                },
            ),
            cx.subscribe(&tree, |this: &mut Self, _, e: &TreeOpened, cx| {
                this.read(vec![e.0.to_string()], cx);
            }),
            cx.subscribe_in(&tree, window, |this: &mut Self, _, e: &TreeMenu, window, cx| {
                if let Node::Path(path) = Node::parse(&e.id) {
                    this.open_menu(path, e.position, window, cx);
                }
            }),
            // Where no file is: a new one, or the menu of the project.
            cx.subscribe_in(
                &tree,
                window,
                |this: &mut Self, _, _: &TreeBlankActivated, window, cx| {
                    this.ask_new(String::new(), false, window, cx);
                },
            ),
            cx.subscribe_in(
                &tree,
                window,
                |this: &mut Self, _, e: &TreeBlankMenu, window, cx| {
                    this.open_blank_menu(e.position, window, cx);
                },
            ),
            cx.subscribe_in(&tree, window, |this: &mut Self, _, e: &TreeMoved, window, cx| {
                this.ask_move(&e.id, e.onto.as_ref(), window, cx);
            }),
            cx.subscribe(&tree, |this: &mut Self, _, e: &TreeFilesDropped, cx| {
                if let Some(folder) = this.drop_folder(e.onto.as_ref()) {
                    this.import(e.paths.clone(), folder, cx);
                }
            }),
            cx.subscribe(&panel, |this: &mut Self, _, e: &PanelResized, _| {
                this.state.width = e.size;
                this.save();
            }),
            cx.subscribe_in(&menu, window, Self::on_menu),
            cx.subscribe_in(&options, window, Self::on_options),
            cx.subscribe_in(&run_menu, window, Self::on_run),
        ];
        let mine = project.clone();
        observe_events(
            cx,
            &[FILES_CHANGED, STATUS_CHANGED, crate::code_help::CODE_CHANGED],
            move |this: &mut Self, event: &Event, cx| {
                if let Some(change) = event.payload::<nexora_lsp::Changed>() {
                    if change.project == mine {
                        this.refresh_problems(cx);
                    }
                    return;
                }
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
        let store = session::Store::new(&services.paths.data, &project);
        let mut view = Self {
            apart: files.is_apart(&project),
            files,
            settings: services.settings.clone(),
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
            code_help: services.code_help.clone(),
            places: None,
            tabs: Vec::new(),
            active: 0,
            split: None,
            shown: false,
            menu,
            options,
            content: content::ContentSearch::new(window, cx),
            terminal: services.terminal.clone(),
            run_menu,
            runs: Vec::new(),
            target: String::new(),
            clip: None,
            dialog: None,
            naming: None,
            restored: false,
            store,
            persisting: None,
            _watcher: None,
            _subscriptions: subscriptions,
        };
        view.start(cx);
        view.restore_session(window, cx);
        view
    }

    /// Reads the project.
    #[allow(
        clippy::used_underscore_binding,
        reason = "kept only to be dropped with the view"
    )]
    fn start(&mut self, cx: &mut Context<Self>) {
        self.tree.update(cx, |t, cx| t.expand([favorites_id()], cx));
        self.read(vec![String::new()], cx);
        self.read_marks(cx);
        self.read_favorites(cx);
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
        for tab in &self.tabs {
            let path = tab.preview.read(cx).path().to_string();
            if folders.is_none_or(|f| f.iter().any(|f| f == parent_of(&path))) {
                tab.preview.update(cx, FilePreview::reload);
            }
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
        for tab in &self.tabs {
            let path = tab.preview.read(cx).path().to_string();
            let (letter, favorite) = (self.marks.letter(&path), self.favorites.contains(&path));
            tab.preview.update(cx, |p, cx| {
                if (p.letter, p.favorite) != (letter, favorite) {
                    (p.letter, p.favorite) = (letter, favorite);
                    cx.notify();
                }
            });
        }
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

    /// Shows a file chosen: in the preview tab, unless it is open already.
    fn choose(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open(path, false, None, window, cx);
    }

    /// Opens a file of the project at a line and a column (from 1), its tab
    /// kept: from the Git tab, a terminal, the palette.
    pub fn open_file(
        &mut self,
        path: &str,
        at: Option<(usize, usize)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open(path, true, at, window, cx);
        let id = SharedString::from(path.to_string());
        self.tree.update(cx, |t, cx| t.set_selected(Some(id), cx));
    }

    /// The text of the file shown and its language, to read its symbols.
    pub(crate) fn shown_text(&self, cx: &App) -> Option<(String, String)> {
        self.active_preview()?.read(cx).readable(cx)
    }

    /// Puts the cursor in the file shown, at a line and a column (from 1).
    pub(crate) fn go_to_place(
        &mut self,
        line: usize,
        column: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(preview) = self.active_preview() {
            preview.update(cx, |p, cx| {
                p.go_to(line, column, cx);
                p.focus_text(window, cx);
            });
        }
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
            PreviewEvent::System => self.open_system(path, window, cx),
            PreviewEvent::Menu(at) => self.open_menu(path, *at, window, cx),
            PreviewEvent::Favorite => self.set_favorite(path, cx),
            PreviewEvent::Changes => cx.emit(FilesEvent::Changes(path)),
            PreviewEvent::Problems => self.toggle_problems(cx),
            PreviewEvent::Found { name, uses, found } => self.found(name.clone(), *uses, found, window, cx),
            PreviewEvent::RenameName(name, at) => self.ask_name_of(name.clone(), *at, window, cx),
            PreviewEvent::Edits(changes) => self.apply_changes(changes.clone(), cx),
            PreviewEvent::Commit(_) if self.apart => {
                nexora_widgets::toast::Toasts::info(
                    msg!("files-page-noGit"),
                    nexora_widgets::toast::ToastOptions::default(),
                    cx,
                );
            }
            PreviewEvent::Commit(hash) => {
                let target = crate::deep::Target::Commit(hash.clone());
                crate::shell::open_in_git(&self.project, target, window, cx);
            }
            PreviewEvent::Back => {
                self.shown = false;
                cx.notify();
            }
        }
    }

    fn toolbar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let git = self.marks.git;
        let buttons = div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .child(
                IconButton::new(
                    "files-in-content",
                    IconName::FolderSearch,
                    msg!("files-content-toggle"),
                )
                .size(ButtonSize::Sm)
                .pressed(self.content.on)
                .on_click(cx.listener(|this, _, window, cx| {
                    let on = !this.content.on;
                    this.toggle_content(on, window, cx);
                })),
            )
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
            .when(!self.apart, |d| {
                d.child(
                    IconButton::new("files-run", IconName::Play, msg!("files-runMenu"))
                        .size(ButtonSize::Sm)
                        .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                            this.open_runs(e.position(), window, cx);
                        })),
                )
            })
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
            );
        // Two lines: the panel can be too narrow for the field and them.
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(6.0))
            .p(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(self.search.clone())
            .child(buttons)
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
            let project = self.results.is_none() && !self.only_changed;
            return div()
                .id("files-empty")
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(empty)
                // An empty project takes its first files as the tree does.
                .when(project, |d| {
                    d.on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                        if e.click_count() == 2 {
                            this.ask_new(String::new(), false, window, cx);
                        }
                    }))
                    .on_mouse_down(
                        gpui::MouseButton::Right,
                        cx.listener(|this, e: &gpui::MouseDownEvent, window, cx| {
                            this.open_blank_menu(e.position, window, cx);
                        }),
                    )
                    .on_drop(cx.listener(
                        |this, paths: &gpui::ExternalPaths, _, cx| {
                            let paths = nexora_ui::dnd::dropped_paths(paths);
                            this.import(paths, String::new(), cx);
                        },
                    ))
                })
                .into_any_element();
        }
        div()
            .on_key_down(cx.listener(Self::on_tree_key))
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
        for tab in &self.tabs {
            tab.preview.update(cx, |p, _| p.alone = narrow);
        }
        let open = self.panes(narrow, cx);
        let tree = div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(self.toolbar(&theme, cx))
            .when(self.content.on, |d| {
                d.child(self.content_options(&theme, cx))
                    .child(self.content_results(cx))
            })
            .when(!self.content.on, |d| d.child(self.list(cx)));
        let body = if narrow {
            if let Some(open) = open.filter(|_| self.shown) {
                open
            } else {
                tree.into_any_element()
            }
        } else {
            let right = if let Some(open) = open {
                open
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
            .on_key_down(cx.listener(Self::on_tab_key))
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(div().flex_1().min_h_0().child(body))
            .children(self.places_panel(&theme, cx))
            .child(self.menu.clone())
            .child(self.options.clone())
            .child(self.run_menu.clone())
            .children(self.dialog.as_ref().map(|(d, _)| d.clone()))
            .children(self.naming.as_ref().map(|(d, _)| d.clone()))
    }
}
