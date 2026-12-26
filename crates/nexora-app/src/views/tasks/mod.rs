//! The tasks: all of them, or those of a project. Searched, filtered,
//! sorted and grouped in memory; one task opens in a panel beside them.

mod board;
mod calendar;
pub(crate) mod detail;
mod link_picker;
mod list;
pub(crate) mod look;
mod menus;
pub mod quick;
mod state;

use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::{AppError, Event, EventName};
use nexora_i18n::{Msg, Text, msg};
use nexora_tasks::{Change, Day, Due, Filter, NewTask, Sort, Status, Task};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::data::{
    DataList, GroupFn, RelativeTime, RowActivated, RowMenu, SelectionChanged, now_millis,
};
use nexora_widgets::dialog::ConfirmDialog;
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tone};
use nexora_widgets::input::{SearchInput, TextField};
use nexora_widgets::menu::Menu;
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastAction, ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use self::detail::{DetailEvent, TaskDetail};
use self::state::{Group, Mode, TasksState, due_bucket};
use super::projects::name_dialog::NameDialog;
use crate::startup::Services;
use crate::tasks::{Catalogue, TASKS_CHANGED, Tasks, today};

/// The events after which the tasks are read again.
const RELOAD_ON: &[EventName] = &[
    TASKS_CHANGED,
    crate::projects::CATALOGUE_CHANGED,
    crate::workspaces::WORKSPACE_SWITCHED,
];
/// Width of the panel of a task.
const DETAIL_WIDTH: f32 = 380.0;
/// Below this width, the panel takes the place of the list.
const NARROW: f32 = 1000.0;

/// What a menu of a cell changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pick {
    Status,
    Priority,
    Due,
    /// The limit of a column of the board.
    Limit(Status),
}

/// A task shown.
#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub(crate) id: SharedString,
    pub(crate) task: Rc<Task>,
    /// Title of the task it is a subtask of.
    pub(crate) parent: Option<String>,
    /// Name of its project, empty without one.
    pub(crate) project: String,
    pub(crate) today: Day,
    group: SharedString,
}

#[derive(Debug)]
enum Loaded {
    Loading,
    Ready,
    Failed(AppError),
}

/// Runs a change in the background; an error is told, a success shows by
/// the event of the change.
pub(crate) fn run<V: 'static>(
    work: impl FnOnce() -> Result<(), AppError> + Send + 'static,
    cx: &mut Context<V>,
) {
    let task = cx.background_spawn(async move { work() });
    cx.spawn(async move |_, cx| {
        if let Err(e) = task.await {
            cx.update(|cx| detail::failed(&e, cx));
        }
    })
    .detach();
}

/// The tasks.
#[allow(clippy::struct_excessive_bools, reason = "independent states of the view")]
pub struct TasksView {
    window: gpui::AnyWindowHandle,
    services: Arc<Services>,
    tasks: Tasks,
    /// The project whose tasks are shown; `None`: all.
    project: Option<String>,
    state_file: PathBuf,
    state: TasksState,
    catalogue: Catalogue,
    projects: Rc<Vec<(String, String)>>,
    loaded: Loaded,
    loading: bool,
    workspaces: crate::workspaces::WorkspaceService,
    /// The active workspace hides some tasks.
    filtered: bool,
    /// Every task shown despite the workspace.
    show_all: bool,
    reload: bool,
    items: Vec<Item>,
    /// The tasks deleted, while they are shown.
    trash: Option<Vec<Task>>,
    list: Entity<DataList<Item>>,
    search: Entity<SearchInput>,
    entry: Entity<TextField>,
    sort: Entity<Select>,
    group: Entity<Select>,
    views_menu: Entity<Menu>,
    filters_menu: Entity<Menu>,
    row_menu: Entity<Menu>,
    pick_menu: Entity<Menu>,
    pick: Pick,
    targets: Vec<String>,
    menu_at: gpui::Point<gpui::Pixels>,
    selection: HashSet<SharedString>,
    /// The day the calendar is on.
    day: Day,
    /// Cards drawn in a column of the board.
    cards: usize,
    /// The task to open once the tasks are read.
    wanted: Option<String>,
    detail: Option<(Entity<TaskDetail>, Subscription)>,
    dialog: Option<(Entity<ConfirmDialog>, Subscription)>,
    naming: Option<(Entity<NameDialog>, Subscription)>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for TasksView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TasksView")
            .field("tasks", &self.catalogue.tasks.len())
            .finish_non_exhaustive()
    }
}

impl TasksView {
    /// The tasks of `project`, or all of them.
    #[allow(clippy::too_many_lines, reason = "builds every control of the view")]
    pub fn new(
        project: Option<String>,
        services: &Arc<Services>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state_file = TasksState::file(&services.paths.data, project.is_some());
        let mut state = TasksState::load(&state_file);
        if project.is_some() {
            state.filter.projects.clear();
            if state.group == Group::Project {
                state.group = Group::Status;
            }
        }
        let this = cx.entity().downgrade();
        let list = cx.new(|cx| {
            DataList::new(
                msg!("tasks-label"),
                list::columns(&this, project.is_none()),
                |item: &Item| item.id.clone(),
                cx,
            )
            .row_name(|item: &Item| item.task.title.clone().into())
            .groups_in_order()
            .on_row_key(move |item, event, _, cx| {
                this.update(cx, |view, cx| view.row_key(item, event, cx))
                    .unwrap_or(false)
            })
        });
        let search = cx.new(|cx| SearchInput::new(msg!("tasks-search"), msg!("tasks-search"), window, cx));
        let entry =
            cx.new(|cx| TextField::new(msg!("tasks-new"), msg!("tasks-quickPlaceholder"), window, cx));
        let sort = cx.new(|cx| {
            let options = Sort::ALL
                .into_iter()
                .map(|s| SelectOption::new(s.as_str(), sort_label(s)))
                .collect();
            let value = Some(state.sort.as_str().into());
            Select::new("tasks-sort", msg!("tasks-sort"), options, value, cx)
        });
        let group = cx.new(|cx| {
            let options = Group::ALL
                .into_iter()
                .filter(|g| project.is_none() || *g != Group::Project)
                .map(|g| SelectOption::new(g.as_str(), group_label(g)))
                .collect();
            let value = Some(state.group.as_str().into());
            Select::new("tasks-group", msg!("tasks-group"), options, value, cx)
        });
        let menu = |label: Msg, cx: &mut Context<Self>| cx.new(|cx| Menu::new(label, Vec::new(), cx));
        let views_menu = menu(msg!("tasks-views"), cx);
        let filters_menu = menu(msg!("tasks-filters"), cx);
        let row_menu = menu(msg!("tasks-actions"), cx);
        let pick_menu = menu(msg!("tasks-actions"), cx);
        let subscriptions = vec![
            cx.subscribe(&search, |this: &mut Self, _, e: &Changed, cx| {
                this.state.filter.text.clone_from(&e.0);
                this.refresh_rows(cx);
            }),
            cx.subscribe(&entry, |_, _, _: &Changed, cx| cx.notify()),
            cx.subscribe_in(&entry, window, |this: &mut Self, _, _: &Submitted, window, cx| {
                this.create(window, cx);
            }),
            cx.subscribe(&sort, |this: &mut Self, _, e: &SelectChanged, cx| {
                if let Some(sort) = Sort::parse(&e.0) {
                    this.state.sort = sort;
                    this.changed(cx);
                }
            }),
            cx.subscribe(&group, |this: &mut Self, _, e: &SelectChanged, cx| {
                if let Some(group) = Group::parse(&e.0) {
                    this.state.group = group;
                    this.changed(cx);
                }
            }),
            cx.subscribe_in(
                &list,
                window,
                |this: &mut Self, _, e: &SelectionChanged, window, cx| {
                    this.selection.clone_from(&e.0);
                    // An open panel follows the selection.
                    if this.detail.is_some()
                        && e.0.len() == 1
                        && let Some(id) = e.0.iter().next()
                    {
                        this.open(id, window, cx);
                    }
                    cx.notify();
                },
            ),
            cx.subscribe_in(
                &list,
                window,
                |this: &mut Self, _, e: &RowActivated, window, cx| {
                    this.open(&e.0, window, cx);
                },
            ),
            cx.subscribe_in(&list, window, |this: &mut Self, _, e: &RowMenu, window, cx| {
                let targets = this.targets_for(&e.id);
                this.open_row_menu(targets, e.position, window, cx);
            }),
            cx.subscribe_in(&views_menu, window, Self::on_views_menu),
            cx.subscribe_in(&filters_menu, window, Self::on_filters_menu),
            cx.subscribe_in(&row_menu, window, Self::on_row_menu),
            cx.subscribe_in(&pick_menu, window, Self::on_pick_menu),
        ];
        observe_events(cx, RELOAD_ON, |this: &mut Self, _: &Event, cx| this.load(cx));
        let mut view = Self {
            window: window.window_handle(),
            services: services.clone(),
            tasks: services.tasks.clone(),
            workspaces: services.workspaces.clone(),
            filtered: false,
            show_all: false,
            project,
            state_file,
            state,
            catalogue: Catalogue::default(),
            projects: Rc::default(),
            loaded: Loaded::Loading,
            loading: false,
            reload: false,
            items: Vec::new(),
            trash: None,
            list,
            search,
            entry,
            sort,
            group,
            views_menu,
            filters_menu,
            row_menu,
            pick_menu,
            pick: Pick::Status,
            targets: Vec::new(),
            menu_at: gpui::Point::default(),
            selection: HashSet::new(),
            day: today(),
            cards: board::CARDS,
            wanted: None,
            detail: None,
            dialog: None,
            naming: None,
            _subscriptions: subscriptions,
        };
        view.load(cx);
        view
    }

    /// Reads the tasks in the background; a request during a read is kept
    /// for after it.
    fn load(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            self.reload = true;
            return;
        }
        self.loading = true;
        let tasks = self.tasks.clone();
        let with_trash = self.trash.is_some();
        let (workspaces, global, show_all) = (self.workspaces.clone(), self.project.is_none(), self.show_all);
        let task = cx.background_spawn(async move {
            let mut catalogue = tasks.catalogue()?;
            let trash = with_trash.then(|| tasks.trash()).transpose()?;
            // The workspace keeps the tasks of its projects, and those of none.
            let visible = if global { workspaces.visible()? } else { None };
            let filtered = visible.is_some();
            if let (Some(visible), false) = (visible, show_all) {
                catalogue
                    .tasks
                    .retain(|t| t.project_id.as_ref().is_none_or(|p| visible.contains(p)));
            }
            Ok::<_, AppError>((catalogue, trash, filtered))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match result {
                    Ok((catalogue, trash, filtered)) => {
                        this.filtered = filtered;
                        this.projects = Rc::new(catalogue.projects.clone());
                        this.catalogue = catalogue;
                        if this.trash.is_some() && trash.is_some() {
                            this.trash = trash;
                        }
                        this.loaded = Loaded::Ready;
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "cannot read the tasks");
                        this.loaded = Loaded::Failed(e);
                    }
                }
                this.refresh_rows(cx);
                this.refresh_detail(cx);
                this.open_wanted(cx);
                if std::mem::take(&mut this.reload) {
                    this.load(cx);
                }
            });
        })
        .detach();
    }

    /// Opens the panel of a task, now or once the tasks are read.
    pub(crate) fn show(&mut self, id: String, cx: &mut Context<Self>) {
        self.trash = None;
        self.wanted = Some(id);
        self.open_wanted(cx);
    }

    fn open_wanted(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.loaded, Loaded::Ready) {
            return;
        }
        if let Some(id) = self.wanted.take() {
            let (window, view) = (self.window, cx.entity());
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, cx| {
                    view.update(cx, |v, cx| v.open(&id, window, cx));
                });
            });
        }
    }

    /// The panel shows the task as it is now, or closes with it.
    fn refresh_detail(&mut self, cx: &mut Context<Self>) {
        let Some((panel, _)) = &self.detail else {
            return;
        };
        let panel = panel.clone();
        let id = panel.read(cx).id().to_string();
        let Some(task) = self.task(&id) else {
            self.detail = None;
            cx.notify();
            return;
        };
        let (catalogue, projects) = (self.catalogue.clone(), self.projects.clone());
        // The fields need the window to change their text.
        let window = self.window;
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, cx| {
                panel.update(cx, |p, cx| p.sync(task, &catalogue, projects, window, cx));
            });
        });
    }

    /// Saves the state and applies it.
    fn changed(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = self.state.save(&self.state_file) {
            tracing::warn!(error = %e, "cannot save the state of the tasks");
        }
        self.refresh_rows(cx);
    }

    /// Filters or a text: subtasks are then shown on their own.
    fn filtering(&self) -> bool {
        self.state.filter.count() > 0 || !self.state.filter.text.trim().is_empty()
    }

    fn shows(&self, task: &Task, filter: &Filter, today: Day) -> bool {
        let mode = self.state.mode;
        // The board has a column for them.
        let done = self.state.done || mode == Mode::Board || filter.statuses.contains(&Status::Done);
        // A subtask with a day of its own has its place in the calendar.
        let dated = mode == Mode::Calendar && task.due.is_some();
        (done || !task.is_done())
            && (self.filtering() || dated || task.parent_id.is_none())
            && filter.matches(task, today)
    }

    /// Only the list has groups.
    fn grouping(&self) -> Group {
        match self.state.mode {
            Mode::List => self.state.group,
            Mode::Board | Mode::Calendar => Group::None,
        }
    }

    fn group_of(&self, task: &Task, today: Day, cx: &App) -> (usize, SharedString) {
        match self.grouping() {
            Group::None => (0, SharedString::default()),
            Group::Status => {
                // What is being done first, what waits last.
                let rank = match task.status {
                    Status::InProgress => 0,
                    Status::Review => 1,
                    Status::Todo => 2,
                    Status::Backlog => 3,
                    Status::Done => 4,
                };
                (rank, t(&look::status_label(task.status), cx))
            }
            Group::Priority => {
                let rank = nexora_tasks::Priority::ALL
                    .iter()
                    .position(|p| *p == task.priority)
                    .unwrap_or_default();
                (usize::MAX - rank, t(&look::priority_label(task.priority), cx))
            }
            Group::Due => {
                let (rank, code) = due_bucket(task, today);
                let label = Msg::dynamic(nexora_i18n::msg_prefix!("tasks-bucket-"), code);
                (rank, t(&label, cx))
            }
            Group::Project => match self.project_of(task) {
                Some((rank, title)) => (rank, title.to_string().into()),
                None => (usize::MAX, t(&msg!("tasks-noProject"), cx)),
            },
        }
    }

    fn project_of(&self, task: &Task) -> Option<(usize, &str)> {
        let id = task.project_id.as_ref()?;
        let at = self.projects.iter().position(|(p, _)| p == id)?;
        Some((at, &self.projects[at].1))
    }

    /// Filters, sorts and groups the tasks into the list.
    fn refresh_rows(&mut self, cx: &mut Context<Self>) {
        let today = today();
        let mut filter = self.state.filter.clone();
        if let Some(project) = &self.project {
            filter.projects = vec![project.clone()];
        }
        let mut shown: Vec<(usize, Item)> = self
            .catalogue
            .tasks
            .iter()
            .filter(|t| self.shows(t, &filter, today))
            .map(|task| {
                let (rank, group) = self.group_of(task, today, cx);
                let parent = task.parent_id.as_ref().and_then(|id| {
                    let parent = self.catalogue.tasks.iter().find(|t| t.id == *id)?;
                    Some(parent.title.clone())
                });
                let item = Item {
                    id: task.id.clone().into(),
                    parent,
                    project: self.project_of(task).map_or_default(|(_, t)| t.to_string()),
                    task: Rc::new(task.clone()),
                    today,
                    group,
                };
                (rank, item)
            })
            .collect();
        let sort = self.state.sort;
        shown.sort_by(|(ra, a), (rb, b)| ra.cmp(rb).then_with(|| sort.compare(&a.task, &b.task)));
        self.items = shown.into_iter().map(|(_, item)| item).collect();
        let items = self.items.clone();
        let grouped = self.grouping() != Group::None;
        self.list.update(cx, |list, cx| {
            let group = grouped.then(|| Rc::new(|item: &Item| item.group.clone()) as GroupFn<Item>);
            list.set_group_by(group, cx);
            list.set_rows(items, cx);
        });
        let ids: HashSet<SharedString> = self.items.iter().map(|i| i.id.clone()).collect();
        self.selection.retain(|id| ids.contains(id));
        cx.notify();
    }

    fn task(&self, id: &str) -> Option<Rc<Task>> {
        self.catalogue
            .tasks
            .iter()
            .find(|t| t.id == id)
            .map(|t| Rc::new(t.clone()))
    }

    /// The tasks a menu opened on `id` acts on: the selection when the row
    /// is part of it, else the row alone.
    pub(crate) fn targets_for(&self, id: &SharedString) -> Vec<String> {
        if self.selection.len() > 1 && self.selection.contains(id) {
            self.selected()
        } else {
            vec![id.to_string()]
        }
    }

    fn selected(&self) -> Vec<String> {
        self.items
            .iter()
            .filter(|i| self.selection.contains(&i.id))
            .map(|i| i.id.to_string())
            .collect()
    }

    /// Opens the panel of a task.
    pub(crate) fn open(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.detail.as_ref().is_some_and(|(p, _)| p.read(cx).id() == id) {
            return;
        }
        let Some(task) = self.task(id) else {
            return;
        };
        let (services, projects) = (self.services.clone(), self.projects.clone());
        let catalogue = &self.catalogue;
        let panel = cx.new(|cx| TaskDetail::new(services, task, catalogue, projects, window, cx));
        let events = cx.subscribe_in(
            &panel,
            window,
            |this: &mut Self, _, e: &DetailEvent, window, cx| match e {
                DetailEvent::Close => {
                    this.detail = None;
                    cx.notify();
                }
                DetailEvent::Open(id) => this.open(id, window, cx),
                DetailEvent::Delete(id) => this.delete(vec![id.clone()], cx),
            },
        );
        self.detail = Some((panel, events));
        cx.notify();
    }

    fn row_key(&mut self, item: &Item, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let k = &event.keystroke;
        let targets = self.targets_for(&item.id);
        match k.key.as_str() {
            "delete" if !k.modifiers.modified() => self.delete(targets, cx),
            "enter" if k.modifiers.control && !k.modifiers.shift && !k.modifiers.alt => {
                let next = if item.task.is_done() {
                    Status::Todo
                } else {
                    Status::Done
                };
                self.set_status(targets, next, cx);
            }
            _ => return false,
        }
        true
    }

    fn update_tasks(&mut self, ids: Vec<String>, change: Change, cx: &mut Context<Self>) {
        let tasks = self.tasks.clone();
        run(move || tasks.update(&ids, &[change]), cx);
    }

    pub(crate) fn set_status(&mut self, ids: Vec<String>, status: Status, cx: &mut Context<Self>) {
        self.update_tasks(ids, Change::Status(status), cx);
    }

    /// Puts tasks in the trash; the toast takes them out again.
    fn delete(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        if ids.is_empty() {
            return;
        }
        let tasks = self.tasks.clone();
        let count = ids.len();
        let undo = (tasks.clone(), ids.clone());
        let task = cx.background_spawn(async move { tasks.delete(&ids) });
        cx.spawn(async move |_, cx| {
            let result = task.await;
            cx.update(|cx| match result {
                Ok(()) => {
                    let action = ToastAction {
                        label: msg!("tasks-undo").into(),
                        run: Rc::new(move |_, cx| {
                            if let Err(e) = undo.0.restore(&undo.1) {
                                detail::failed(&e, cx);
                            }
                        }),
                    };
                    let options = ToastOptions {
                        action: Some(action),
                        ..ToastOptions::default()
                    };
                    Toasts::success(msg!("tasks-deleted", count = count), options, cx);
                }
                Err(e) => detail::failed(&e, cx),
            });
        })
        .detach();
    }

    /// What a task created here takes from the filters, to stay in sight.
    fn base(&self) -> NewTask {
        fn only<T: Clone>(list: &[T]) -> Option<T> {
            match list {
                [one] => Some(one.clone()),
                _ => None,
            }
        }
        let filter = &self.state.filter;
        NewTask {
            project_id: self
                .project
                .clone()
                .or_else(|| only(&filter.projects))
                .filter(|p| !p.is_empty()),
            status: only(&filter.statuses)
                .filter(|s| *s != Status::Done)
                .unwrap_or_default(),
            priority: only(&filter.priorities).unwrap_or_default(),
            due: if self.state.mode == Mode::Calendar {
                Some(self.day)
            } else {
                matches!(filter.due, Due::Today | Due::Week).then(today)
            },
            tags: only(&filter.tags).into_iter().collect(),
            ..NewTask::default()
        }
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entry = nexora_tasks::quick::parse(self.entry.read(cx).text(cx), today());
        if entry.title.is_empty() {
            return;
        }
        let typed = self.entry.read(cx).text(cx).to_string();
        self.entry.update(cx, |f, cx| f.set_text("", window, cx));
        let (tasks, base) = (self.tasks.clone(), self.base());
        let task = cx.background_spawn(async move { tasks.create_quick(entry, base) });
        cx.spawn_in(window, async move |this, cx| {
            let Err(e) = task.await else {
                return;
            };
            // Not created: the text comes back.
            let _ = this.update_in(cx, |this, window, cx| {
                detail::failed(&e, cx);
                if this.entry.read(cx).text(cx).is_empty() {
                    this.entry.update(cx, |f, cx| f.set_text(&typed, window, cx));
                }
            });
        })
        .detach();
    }

    fn clear_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.filter = Filter::default();
        self.search.update(cx, |s, cx| s.clear(window, cx));
        self.changed(cx);
    }

    fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.selection.clear();
        self.list.update(cx, |l, cx| l.set_selection(HashSet::new(), cx));
        cx.notify();
    }

    /// The selects show the order and the grouping of the state.
    fn sync_controls(&mut self, cx: &mut Context<Self>) {
        let (sort, group) = (self.state.sort.as_str(), self.state.group.as_str());
        self.sort.update(cx, |s, cx| s.set_value(Some(sort.into()), cx));
        self.group.update(cx, |s, cx| s.set_value(Some(group.into()), cx));
    }
}

fn sort_label(sort: Sort) -> Msg {
    Msg::dynamic(nexora_i18n::msg_prefix!("tasks-sort-"), sort.as_str())
}

fn group_label(group: Group) -> Msg {
    Msg::dynamic(nexora_i18n::msg_prefix!("tasks-group-"), group.as_str())
}

impl TasksView {
    /// Opens a menu from its button, by the mouse or the keyboard.
    fn clicked(
        open: fn(&mut Self, bool, &mut Window, &mut Context<Self>),
        cx: &Context<Self>,
    ) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static + use<> {
        let this = cx.entity().downgrade();
        move |e, window, cx| {
            let _ = this.update(cx, |this, cx| open(this, e.is_keyboard(), window, cx));
        }
    }

    fn toolbar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let filters = self.state.filter.count();
        let done = self.state.done;
        let mode = self.state.mode;
        bar(theme)
            .child(self.modes(cx))
            .child(div().w(px(200.0)).child(self.search.clone()))
            .child(
                div()
                    .child(
                        Button::new("tasks-views", msg!("tasks-views"))
                            .size(ButtonSize::Sm)
                            .icon(IconName::Layers)
                            .on_click(Self::clicked(Self::open_views_menu, cx)),
                    )
                    .child(self.views_menu.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        Button::new("tasks-filters", msg!("tasks-filters"))
                            .size(ButtonSize::Sm)
                            .icon(IconName::SlidersHorizontal)
                            .on_click(Self::clicked(Self::open_filters_menu, cx)),
                    )
                    .when(filters > 0, |d| {
                        d.child(Badge::new(Text::data(filters.to_string())).tone(Tone::Accent))
                    })
                    .child(self.filters_menu.clone()),
            )
            .when(filters > 0, |d| {
                d.child(
                    Button::new("tasks-filters-clear", msg!("tasks-clearFilters"))
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, window, cx| this.clear_filters(window, cx))),
                )
            })
            .when(mode != Mode::Board, |d| {
                d.child(
                    IconButton::new(
                        "tasks-show-done",
                        if done { IconName::EyeOff } else { IconName::Eye },
                        if done {
                            msg!("tasks-hideDone")
                        } else {
                            msg!("tasks-showDone")
                        },
                    )
                    .size(ButtonSize::Sm)
                    .pressed(done)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.done = !this.state.done;
                        this.changed(cx);
                    })),
                )
            })
            .child(
                IconButton::new("tasks-trash", IconName::Trash2, msg!("tasks-trash"))
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.detail = None;
                        this.trash = Some(Vec::new());
                        this.load(cx);
                        cx.notify();
                    })),
            )
            .child(div().flex_1())
            .when(mode != Mode::Calendar, |d| {
                d.child(div().w(px(150.0)).child(self.sort.clone()))
            })
            .when(mode == Mode::List, |d| {
                d.child(div().w(px(140.0)).child(self.group.clone()))
            })
    }

    /// List, board or calendar.
    fn modes(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        let choices = Mode::ALL
            .into_iter()
            .map(|m| {
                let label = Msg::dynamic(nexora_i18n::msg_prefix!("tasks-mode-"), m.as_str());
                Choice::new(m.as_str(), label)
            })
            .collect();
        SegmentedControl::new(
            "tasks-mode",
            msg!("tasks-mode"),
            choices,
            self.state.mode.as_str(),
        )
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.state.mode = Mode::parse(&value).unwrap_or_default();
                this.clear_selection(cx);
                this.changed(cx);
            });
        })
    }

    fn entry_row(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let typed = self.entry.read(cx).text(cx);
        let mut entry = nexora_tasks::quick::parse(typed, today());
        if self.state.mode == Mode::Calendar && !entry.title.is_empty() {
            entry.due = entry.due.or(Some(self.day));
        }
        let read = quick::reading(&entry, &self.projects, cx);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(6.0))
            .px(px(16.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(self.entry.clone())
            .children(read)
    }

    fn selection_bar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        bar(theme)
            .id("tasks-selection")
            .accessible(gpui::Role::Toolbar, t(&msg!("tasks-actions"), cx))
            .bg(theme.palette.bg_subtle)
            .child(
                div()
                    .text_size(text_px(text::SM.size))
                    .font_weight(FontWeight::MEDIUM)
                    .child(t(&msg!("tasks-selected", count = self.selection.len()), cx)),
            )
            .child(
                Button::new("tasks-bulk", msg!("tasks-actions"))
                    .size(ButtonSize::Sm)
                    .icon(IconName::MoreHorizontal)
                    .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                        let targets = this.selected();
                        let position = e.position();
                        this.open_row_menu(targets, position, window, cx);
                    })),
            )
            .child(
                Button::new("tasks-bulk-clear", msg!("tasks-clearSelection"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|this, _, _, cx| this.clear_selection(cx))),
            )
    }

    fn empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let any = self
            .catalogue
            .tasks
            .iter()
            .any(|t| self.project.is_none() || t.project_id == self.project);
        let state = if self.filtering() {
            EmptyState::new(IconName::SearchX, msg!("tasks-noResult")).action(
                Button::new("tasks-empty-clear", msg!("tasks-clearFilters"))
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(|this, _, window, cx| this.clear_filters(window, cx))),
            )
        } else if any {
            EmptyState::new(IconName::CircleCheck, msg!("tasks-allDone"))
                .description(msg!("tasks-allDoneDescription"))
        } else {
            EmptyState::new(IconName::ListTodo, msg!("tasks-empty"))
                .description(msg!("tasks-emptyDescription"))
        };
        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .child(state)
            .into_any_element()
    }

    fn trash_view(trash: &[Task], theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let now = now_millis();
        let rows: Vec<_> = trash
            .iter()
            .map(|task| {
                let id = task.id.clone();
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
                    .child(
                        div()
                            .id(SharedString::from(format!("title-{id}")))
                            .accessible(gpui::Role::Label, task.title.clone())
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(task.title.clone()),
                    )
                    .child(
                        div().flex_none().text_color(theme.palette.text_faint).child(
                            RelativeTime::new(
                                SharedString::from(format!("deleted-{id}")),
                                task.deleted_at.unwrap_or(now),
                            )
                            .now(now),
                        ),
                    )
                    .child(
                        Button::new(SharedString::from(format!("restore-{id}")), msg!("tasks-restore"))
                            .size(ButtonSize::Sm)
                            .icon(IconName::Undo2)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let (tasks, id) = (this.tasks.clone(), id.clone());
                                run(move || tasks.restore(&[id]), cx);
                            })),
                    )
            })
            .collect();
        let empty = rows.is_empty();
        let head = bar(theme)
            .child(
                Button::new("tasks-trash-back", msg!("tasks-trashBack"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .icon(IconName::ArrowLeft)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.trash = None;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(text_px(text::SM.size))
                    .text_color(theme.palette.text_muted)
                    .child(t(&msg!("tasks-trashHelp", days = nexora_tasks::TRASH_DAYS), cx)),
            )
            .when(!empty, |d| {
                d.child(
                    Button::new("tasks-trash-empty", msg!("tasks-emptyTrash"))
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Danger)
                        .on_click(cx.listener(|this, _, window, cx| this.ask_empty_trash(window, cx))),
                )
            });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(head)
            .child(if empty {
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .child(EmptyState::new(IconName::Trash2, msg!("tasks-trashEmpty")))
                    .into_any_element()
            } else {
                div()
                    .id("tasks-trash-list")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows)
                    .scrollbar()
                    .into_any_element()
            })
    }

    fn body(&self, theme: &Theme, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(trash) = &self.trash {
            return Self::trash_view(trash, theme, cx).into_any_element();
        }
        let content = match self.state.mode {
            Mode::Calendar => self.calendar(theme, window, cx),
            _ if self.items.is_empty() => self.empty(cx),
            Mode::Board => self.board(theme, cx),
            Mode::List => self.list.clone().into_any_element(),
        };
        let detail = self.detail.as_ref().map(|(panel, _)| panel.clone());
        let narrow = nexora_ui::scale::logical(window.viewport_size().width) < NARROW;
        let alone = narrow && detail.is_some();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(self.toolbar(theme, cx))
            .when(!alone, |d| d.child(self.entry_row(theme, cx)))
            .when(self.selection.len() > 1 && !alone, |d| {
                d.child(self.selection_bar(theme, cx))
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(!alone, |d| {
                        d.child(div().flex().flex_1().min_w_0().min_h_0().child(content))
                    })
                    .when_some(detail, |d, panel| {
                        d.child(
                            div()
                                .h_full()
                                .min_h_0()
                                .map(|d| {
                                    if narrow {
                                        d.flex_1().min_w_0()
                                    } else {
                                        d.flex_none()
                                            .w(px(DETAIL_WIDTH))
                                            .border_l_1()
                                            .border_color(theme.palette.border)
                                    }
                                })
                                .child(panel),
                        )
                    }),
            )
            .into_any_element()
    }
}

/// A line of controls.
fn bar(theme: &Theme) -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .px(px(16.0))
        .py(px(8.0))
        .border_b_1()
        .border_color(theme.palette.border)
}

impl Render for TasksView {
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
            Loaded::Failed(e) => ErrorState::new("tasks-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.load(cx)))
                .into_any_element(),
            Loaded::Ready => self.body(&theme, window, cx),
        };
        let header = self.project.is_none().then(|| {
            let all = self.trash.is_none();
            let count = div()
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_faint)
                .child(t(&msg!("tasks-count", count = self.items.len()), cx));
            let filtered = self.filtered;
            let show_all = self.show_all;
            ViewHeader::new(IconName::ListTodo, msg!("tasks-label")).action(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .when(all, |d| d.child(count))
                    .when(filtered, |d| {
                        d.child(
                            crate::views::workspace_toggle("tasks-show-all", show_all).on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.show_all = !this.show_all;
                                    this.load(cx);
                                },
                            )),
                        )
                    }),
            )
        });
        div()
            .id("tasks-view")
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .children(header)
            .child(body)
            .child(self.row_menu.clone())
            .child(self.pick_menu.clone())
            .children(self.dialog.as_ref().map(|(d, _)| d.clone()))
            .children(self.naming.as_ref().map(|(d, _)| d.clone()))
    }
}
