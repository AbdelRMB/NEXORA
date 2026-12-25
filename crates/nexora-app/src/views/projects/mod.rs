//! The Projects view: the catalogue of the computer, searched, filtered,
//! sorted and grouped in memory, shown as a list or as cards, with the
//! actions of each project (menu, shortcuts, several at once).

pub(crate) mod actions;
pub mod catalog;
pub(crate) mod cells;
mod dependencies;
pub mod environment;
pub mod go_to;
pub(crate) mod menus;
pub(crate) mod name_dialog;
pub mod project;
pub mod state;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, SharedString, Styled, Subscription, WeakEntity, Window, div,
    prelude::FluentBuilder, uniform_list,
};
use nexora_core::{AppError, Event};
use nexora_discovery::events as discovery_events;
use nexora_i18n::{Msg, Text, msg};
use nexora_projects::{Project, TagInfo};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::data::{DataList, RowActivated, RowMenu, SelectionChanged, now_millis};
use nexora_widgets::dialog::ConfirmDialog;
use nexora_widgets::feedback::{EmptyState, ErrorState, Spinner};
use nexora_widgets::input::SearchInput;
use nexora_widgets::menu::Menu;
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use self::catalog::{
    Criteria, GroupKey, ProjectMatch, SortKey, StatusView, filter_projects, group_of, sort_rows,
};
use self::state::{Layout, ListState};
use crate::nav::{ProjectTab, Route};
use crate::projects::{CATALOGUE_CHANGED, PROJECT_OPENED, Projects};
use crate::shell::Shell;
use crate::startup::Services;

/// The events after which the catalogue is read again.
pub(crate) const RELOAD_ON: &[nexora_core::EventName] = &[
    discovery_events::PROJECTS_DISCOVERED,
    discovery_events::PROJECTS_MISSING,
    discovery_events::PROJECTS_VERIFIED,
    discovery_events::LANGUAGES_DETECTED,
    discovery_events::REPOSITORY_CHANGED,
    discovery_events::COMPLETED,
    PROJECT_OPENED,
    CATALOGUE_CHANGED,
    crate::github::REPOSITORIES_CHANGED,
    crate::workspaces::WORKSPACE_SWITCHED,
    crate::workspaces::WORKSPACES_CHANGED,
];

/// The events of a scan, for the header.
const SCAN_EVENTS: &[nexora_core::EventName] = &[
    discovery_events::STARTED,
    discovery_events::PROGRESS,
    discovery_events::COMPLETED,
    discovery_events::FAILED,
];

/// Cards per line in the card layout.
const GRID_COLUMNS: usize = 3;

/// The file of the list state, next to the layout of the window.
#[must_use]
pub fn state_file(data: &std::path::Path) -> PathBuf {
    data.join("projects-list.json")
}

/// A shown project.
#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub project: Rc<Project>,
    pub id: SharedString,
    pub matched: Rc<ProjectMatch>,
    pub group: SharedString,
    /// Where the last runs of its branch stand on GitHub.
    pub ci: Option<nexora_github::RunState>,
}

/// The status is asked for the projects shown first, this many at most.
const VISIBLE_REQUEST: usize = 200;

/// How the catalogue was read.
#[derive(Debug)]
enum Loaded {
    Loading,
    Ready,
    Failed(AppError),
}

/// The Projects view.
pub struct ProjectsView {
    shell: WeakEntity<Shell>,
    actions: Projects,
    services: Arc<Services>,
    state_file: PathBuf,
    state: ListState,
    catalogue: Vec<Rc<Project>>,
    /// The projects of the active workspace; `None` when it holds them all.
    members: Option<HashSet<String>>,
    /// Every project shown despite the workspace ("Show all").
    show_all: bool,
    tags: Vec<TagInfo>,
    /// Missing projects that seem to be somewhere else now.
    moves: Vec<nexora_discovery::FoundMove>,
    /// Where the last runs stand, by project.
    ci: HashMap<String, nexora_github::RunState>,
    loaded: Loaded,
    loading: bool,
    reload: bool,
    items: Vec<Item>,
    list: Entity<DataList<Item>>,
    search: Entity<SearchInput>,
    sort: Entity<Select>,
    group: Entity<Select>,
    views_menu: Entity<Menu>,
    filters_menu: Entity<Menu>,
    row_menu: Entity<Menu>,
    menu_targets: Vec<Rc<Project>>,
    /// The projects whose Git status was asked for.
    requested: Vec<String>,
    selection: HashSet<SharedString>,
    confirm: Option<Entity<ConfirmDialog>>,
    naming: Option<Entity<name_dialog::NameDialog>>,
    scan: Option<i64>,
    subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for ProjectsView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjectsView")
            .field("projects", &self.catalogue.len())
            .finish_non_exhaustive()
    }
}

fn sort_options() -> Vec<SelectOption> {
    SortKey::ALL
        .into_iter()
        .map(|k| {
            SelectOption::new(
                k.as_str(),
                Msg::dynamic(nexora_i18n::msg_prefix!("projects-sort-"), k.as_str()),
            )
        })
        .collect()
}

fn group_options() -> Vec<SelectOption> {
    GroupKey::ALL
        .into_iter()
        .map(|k| {
            SelectOption::new(
                k.as_str(),
                Msg::dynamic(nexora_i18n::msg_prefix!("projects-group-"), k.as_str()),
            )
        })
        .collect()
}

impl ProjectsView {
    /// The view, reading the catalogue in the background.
    #[allow(clippy::too_many_lines, reason = "builds every control of the view")]
    pub fn new(
        shell: WeakEntity<Shell>,
        services: Arc<Services>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state_file = state_file(&services.paths.data);
        let state = ListState::load(&state_file);
        let this = cx.entity().downgrade();
        let list = cx.new(|cx| {
            DataList::new(
                msg!("projects-label"),
                cells::columns(&this),
                |item: &Item| item.id.clone(),
                cx,
            )
            .row_name(|item: &Item| item.project.title().to_string().into())
            .on_row_key({
                let this = this.clone();
                move |item, event, window, cx| {
                    this.update(cx, |view, cx| view.row_key(item, event, window, cx))
                        .unwrap_or(false)
                }
            })
        });
        let search = cx.new(|cx| {
            SearchInput::new(
                msg!("projects-toolbar-search"),
                msg!("projects-toolbar-search"),
                window,
                cx,
            )
        });
        let sort = cx.new(|cx| {
            Select::new(
                "projects-sort",
                msg!("projects-sort-label"),
                sort_options(),
                Some(state.sort.key.as_str().into()),
                cx,
            )
        });
        let group = cx.new(|cx| {
            Select::new(
                "projects-group",
                msg!("projects-group-label"),
                group_options(),
                Some(state.group.as_str().into()),
                cx,
            )
        });
        let views_menu = cx.new(|cx| Menu::new(msg!("projects-views-label"), Vec::new(), cx));
        let filters_menu = cx.new(|cx| Menu::new(msg!("projects-filters-label"), Vec::new(), cx));
        let row_menu = cx.new(|cx| Menu::new(msg!("projects-actions", name = ""), Vec::new(), cx));
        let subscriptions = vec![
            cx.subscribe(&search, |this: &mut Self, _, e: &Changed, cx| {
                this.state.criteria.text.clone_from(&e.0);
                this.refresh_rows(cx);
            }),
            cx.subscribe(&sort, |this: &mut Self, _, e: &SelectChanged, cx| {
                if let Some(key) = SortKey::ALL.into_iter().find(|k| k.as_str() == e.0.as_ref()) {
                    this.state.sort.key = key;
                    this.changed(cx);
                }
            }),
            cx.subscribe(&group, |this: &mut Self, _, e: &SelectChanged, cx| {
                if let Some(key) = GroupKey::ALL.into_iter().find(|k| k.as_str() == e.0.as_ref()) {
                    this.state.group = key;
                    this.changed(cx);
                }
            }),
            cx.subscribe(&list, |this: &mut Self, _, e: &SelectionChanged, cx| {
                this.selection.clone_from(&e.0);
                cx.notify();
            }),
            cx.subscribe_in(
                &list,
                window,
                |this: &mut Self, _, e: &RowActivated, window, cx| {
                    if let Some(project) = this.project(&e.0) {
                        this.activate(&project, window, cx);
                    }
                },
            ),
            cx.subscribe_in(&list, window, |this: &mut Self, _, e: &RowMenu, window, cx| {
                let targets = this.targets_for(&e.id);
                this.open_row_menu(targets, e.position, window, cx);
            }),
            cx.subscribe_in(&views_menu, window, Self::on_views_menu),
            cx.subscribe_in(&filters_menu, window, Self::on_filters_menu),
            cx.subscribe_in(&row_menu, window, Self::on_row_menu),
        ];
        observe_events(cx, RELOAD_ON, |this: &mut Self, _: &Event, cx| this.load(cx));
        observe_events(cx, SCAN_EVENTS, |this: &mut Self, _: &Event, cx| {
            this.scan = this.scan_progress();
            cx.notify();
        });
        let mut view = Self {
            shell,
            actions: services.projects.clone(),
            services,
            state_file,
            state,
            catalogue: Vec::new(),
            members: None,
            show_all: false,
            tags: Vec::new(),
            moves: Vec::new(),
            ci: HashMap::new(),
            loaded: Loaded::Loading,
            loading: false,
            reload: false,
            items: Vec::new(),
            list,
            search,
            sort,
            group,
            views_menu,
            filters_menu,
            row_menu,
            menu_targets: Vec::new(),
            requested: Vec::new(),
            selection: HashSet::new(),
            confirm: None,
            naming: None,
            scan: None,
            subscriptions,
        };
        view.scan = view.scan_progress();
        view.load(cx);
        view
    }

    /// Folders read by the running scan; `None` when no scan runs.
    fn scan_progress(&self) -> Option<i64> {
        let discovery = &self.services.discovery;
        discovery
            .is_running()
            .then(|| discovery.progress().map_or(0, |p| p.totals.visited))
    }

    /// Reads the catalogue and the tags in the background; a request during
    /// a read is kept for after it.
    fn load(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            self.reload = true;
            return;
        }
        self.loading = true;
        let (actions, github) = (self.actions.clone(), self.services.github.clone());
        let workspaces = self.services.workspaces.clone();
        let task = cx.background_spawn(async move {
            let projects = actions.catalogue()?;
            // Only an icon of the list: it never hides the projects.
            let ci = github.ci_states().unwrap_or_default();
            let members = workspaces.members(&projects);
            let moves = actions.found_moves().unwrap_or_else(|e| {
                tracing::warn!(error = %e, "cannot look for moved projects");
                Vec::new()
            });
            Ok::<_, AppError>((projects, actions.tags()?, ci, members, moves))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match result {
                    Ok((projects, tags, ci, members, moves)) => {
                        this.moves = moves;
                        if members.is_none() {
                            this.show_all = false;
                        }
                        this.members = members;
                        this.ci = ci;
                        this.catalogue = projects.into_iter().map(Rc::new).collect();
                        this.tags = tags;
                        this.loaded = Loaded::Ready;
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "cannot read the projects");
                        this.loaded = Loaded::Failed(e);
                    }
                }
                this.refresh_rows(cx);
                if std::mem::take(&mut this.reload) {
                    this.load(cx);
                }
            });
        })
        .detach();
    }

    /// Saves the list state and applies it.
    fn changed(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = self.state.save(&self.state_file) {
            tracing::warn!(error = %e, "cannot save the projects list state");
        }
        self.refresh_rows(cx);
    }

    /// Filters, sorts and groups the catalogue into the list.
    fn refresh_rows(&mut self, cx: &mut Context<Self>) {
        let projects: Vec<Project> = self.catalogue.iter().map(|p| (**p).clone()).collect();
        let mut rows = filter_projects(&projects, &self.state.criteria, now_millis());
        if let (Some(members), false) = (&self.members, self.show_all) {
            rows.retain(|row| members.contains(&projects[row.index].id));
        }
        let searching = !self.state.criteria.text.trim().is_empty();
        sort_rows(&mut rows, &projects, self.state.sort, searching);
        let group = self.state.group;
        self.items = rows
            .into_iter()
            .map(|row| {
                let project = self.catalogue[row.index].clone();
                let key = group_of(&project, group);
                let label = group_label(&key, cx);
                let ci = self.ci.get(&project.id).copied();
                Item {
                    id: project.id.clone().into(),
                    project,
                    matched: Rc::new(row.matched),
                    group: label,
                    ci,
                }
            })
            .collect();
        self.request_statuses();
        let items = self.items.clone();
        let grouped = group != GroupKey::None;
        self.list.update(cx, |list, cx| {
            list.set_group_by(
                grouped.then(|| {
                    Rc::new(|item: &Item| item.group.clone()) as nexora_widgets::data::GroupFn<Item>
                }),
                cx,
            );
            list.set_rows(items, cx);
        });
        let ids: HashSet<SharedString> = self.items.iter().map(|i| i.id.clone()).collect();
        self.selection.retain(|id| ids.contains(id));
        cx.notify();
    }

    /// Asks for the Git status of the first projects shown.
    fn request_statuses(&mut self) {
        let shown: Vec<String> = self
            .items
            .iter()
            .filter(|i| crate::views::git::repositories::has_status(&i.project))
            .take(VISIBLE_REQUEST)
            .map(|i| i.project.id.clone())
            .collect();
        if shown != self.requested {
            if let Err(e) = self.services.git.request_statuses(&shown) {
                tracing::debug!(error = %e, "statuses not requested");
            }
            self.requested = shown;
        }
    }

    fn project(&self, id: &str) -> Option<Rc<Project>> {
        self.catalogue.iter().find(|p| p.id == id).cloned()
    }

    /// The projects a menu opened on `id` acts on: the selection when the
    /// row is part of it, else the row alone.
    fn targets_for(&self, id: &SharedString) -> Vec<Rc<Project>> {
        if self.selection.len() > 1 && self.selection.contains(id) {
            self.selected()
        } else {
            self.project(id).into_iter().collect()
        }
    }

    fn selected(&self) -> Vec<Rc<Project>> {
        self.items
            .iter()
            .filter(|i| self.selection.contains(&i.id))
            .map(|i| i.project.clone())
            .collect()
    }

    /// Enter or double click: opens the project view on its last tab.
    fn activate(&mut self, project: &Project, window: &mut Window, cx: &mut Context<Self>) {
        let Some(route) = project::route_of(&self.services, &project.id) else {
            return;
        };
        if let Some(shell) = self.shell.upgrade() {
            shell.update(cx, |s, cx| s.navigate(route, window, cx));
        }
    }

    /// Keys on the active row: F (favorite), Ctrl+Enter (editor), ``Ctrl+` ``
    /// (terminal).
    fn row_key(
        &mut self,
        item: &Item,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let k = &event.keystroke;
        let m = k.modifiers;
        match k.key.as_str() {
            "f" if !m.modified() => {
                let p = item.project.clone();
                self.set_favorites(std::slice::from_ref(&p), !p.favorite, cx);
                true
            }
            "enter" if m.control && !m.shift && !m.alt => {
                if let Ok(id) = uuid::Uuid::parse_str(&item.project.id) {
                    let route = Route::Project(id, ProjectTab::Files);
                    let _ = self.shell.update(cx, |s, cx| s.navigate(route, window, cx));
                }
                true
            }
            "`" if m.control && !m.shift && !m.alt => {
                let p = item.project.clone();
                if !matches!(
                    p.status,
                    nexora_projects::Status::Missing | nexora_projects::Status::VolumeUnavailable
                ) {
                    actions::open_terminal(self, &p, window, cx);
                }
                true
            }
            _ => false,
        }
    }

    pub(crate) fn set_favorites(&mut self, projects: &[Rc<Project>], favorite: bool, cx: &mut Context<Self>) {
        actions::set_favorites(self, projects, favorite, cx);
    }

    fn add_folder(cx: &mut Context<Self>) {
        actions::choose_folder(
            &msg!("projects-add-dialogTitle"),
            cx,
            |this: &mut Self, path, cx| {
                let projects = this.services.projects.clone();
                let task = cx.background_spawn(async move { projects.add_folder(&path) });
                cx.spawn(async move |_, cx| {
                    let result = task.await;
                    cx.update(|cx| match result {
                        Ok(_) => {
                            Toasts::success(msg!("projects-add-done"), ToastOptions::default(), cx);
                        }
                        Err(e) => {
                            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                        }
                    });
                })
                .detach();
            },
        );
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = self.services.discovery.start() {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
        self.scan = self.scan_progress().or(Some(0));
        cx.notify();
    }

    fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.selection.clear();
        self.list.update(cx, |l, cx| l.set_selection(HashSet::new(), cx));
        cx.notify();
    }

    fn set_criteria(&mut self, change: impl FnOnce(&mut Criteria), cx: &mut Context<Self>) {
        change(&mut self.state.criteria);
        self.changed(cx);
    }

    fn set_layout(&mut self, layout: Layout, cx: &mut Context<Self>) {
        self.state.layout = layout;
        self.changed(cx);
    }

    /// After a saved view: the selects show its sort and grouping.
    fn sync_controls(&mut self, cx: &mut Context<Self>) {
        let (sort, group) = (self.state.sort.key.as_str(), self.state.group.as_str());
        self.sort.update(cx, |s, cx| s.set_value(Some(sort.into()), cx));
        self.group.update(cx, |s, cx| s.set_value(Some(group.into()), cx));
    }
}

/// The text of a group key (`~none`, `~status:…` are translated).
fn group_label(key: &str, cx: &App) -> SharedString {
    if key == "~none" {
        return t(&msg!("projects-group-none_value"), cx);
    }
    if let Some(status) = key.strip_prefix("~status:") {
        return t(
            &Msg::dynamic(nexora_i18n::msg_prefix!("projects-status-"), status),
            cx,
        );
    }
    nexora_widgets::tech_icon::TechLogo::of(key).map_or_else(
        || SharedString::from(key.to_string()),
        |_| nexora_widgets::tech_icon::tech_name(key).into(),
    )
}

impl Render for ProjectsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let body = match &self.loaded {
            Loaded::Loading => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(Spinner::new())
                .into_any_element(),
            Loaded::Failed(e) => ErrorState::new("projects-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.load(cx)))
                .into_any_element(),
            Loaded::Ready if self.items.is_empty() => self.empty_state(cx).into_any_element(),
            Loaded::Ready => match self.state.layout {
                Layout::List => div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.list.clone())
                    .into_any_element(),
                Layout::Grid => self.grid(cx).into_any_element(),
            },
        };
        div()
            .id("projects-view")
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(self.header(cx))
            .child(self.toolbar(&theme, cx))
            .when(self.selection.len() > 1, |d| {
                d.child(self.selection_bar(&theme, cx))
            })
            .when_some(self.moves.first(), |d, found| {
                d.child(Self::move_bar(found, &theme, cx))
            })
            .child(body)
            .child(self.row_menu.clone())
            .when_some(self.confirm.clone(), ParentElement::child)
            .when_some(self.naming.clone(), ParentElement::child)
    }
}

impl ProjectsView {
    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let scanning = self.scan.is_some();
        let status = self
            .scan
            .map(|folders| msg!("projects-scanning", folders = folders));
        let count = if self.state.criteria.is_filtering() {
            msg!("projects-countFiltered", count = self.items.len())
        } else {
            msg!("projects-count", count = self.items.len())
        };
        let filtered = self.members.is_some();
        let show_all = self.show_all;
        let actions = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(text_px(text::XS.size))
                    .text_color(cx.global::<Theme>().palette.text_faint)
                    .child(t(status.as_ref().unwrap_or(&count), cx)),
            )
            .when(filtered, |d| {
                d.child(
                    Button::new(
                        "projects-show-all",
                        if show_all {
                            msg!("projects-workspaces-onlyWorkspace")
                        } else {
                            msg!("projects-workspaces-showAll")
                        },
                    )
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .icon(IconName::Layers)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_all = !this.show_all;
                        this.refresh_rows(cx);
                    })),
                )
            })
            .child(
                Button::new(
                    "projects-refresh",
                    if scanning {
                        msg!("projects-refreshing")
                    } else {
                        msg!("projects-refresh")
                    },
                )
                .size(ButtonSize::Sm)
                .icon(IconName::RefreshCw)
                .loading(scanning)
                .disabled(scanning)
                .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            )
            .child(
                Button::new("projects-git", msg!("projects-gitOverview"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .icon(IconName::GitBranch)
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(shell) = this.shell.upgrade() {
                            shell.update(cx, |s, cx| s.navigate(Route::Repositories, window, cx));
                        }
                    })),
            )
            .child(
                Button::new("projects-add", msg!("projects-add-action"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Primary)
                    .icon(IconName::FolderPlus)
                    .on_click(cx.listener(|_, _, _, cx| Self::add_folder(cx))),
            );
        ViewHeader::new(IconName::FolderGit2, msg!("projects-label")).action(actions)
    }

    #[allow(clippy::too_many_lines, reason = "every control of the toolbar")]
    fn toolbar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let filters = self.state.criteria.active_filters();
        let view = self.state.criteria.view;
        let descending = self.state.sort.descending;
        let layout = match self.state.layout {
            Layout::List => "list",
            Layout::Grid => "grid",
        };
        let this = cx.entity().downgrade();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(div().w(px(260.0)).child(self.search.clone()))
            .child(
                div()
                    .child(
                        Button::new(
                            "projects-views",
                            Msg::dynamic(nexora_i18n::msg_prefix!("projects-views-"), view.as_str()),
                        )
                        .size(ButtonSize::Sm)
                        .icon(IconName::Layers)
                        .on_click(cx.listener(
                            |this, e: &gpui::ClickEvent, window, cx| {
                                this.open_views_menu(e.is_keyboard(), window, cx);
                            },
                        )),
                    )
                    .child(self.views_menu.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        Button::new("projects-filters", msg!("projects-filters-label"))
                            .size(ButtonSize::Sm)
                            .icon(IconName::SlidersHorizontal)
                            .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                                this.open_filters_menu(e.is_keyboard(), window, cx);
                            })),
                    )
                    .when(filters > 0, |d| {
                        d.child(
                            nexora_widgets::feedback::Badge::new(Text::data(filters.to_string()))
                                .tone(nexora_widgets::feedback::Tone::Accent),
                        )
                    })
                    .child(self.filters_menu.clone()),
            )
            .when(filters > 0, |d| {
                d.child(
                    Button::new("projects-filters-clear", msg!("projects-filters-clear"))
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.clear_filters();
                            this.changed(cx);
                        })),
                )
            })
            .child(div().flex_1())
            .child(div().w(px(150.0)).child(self.sort.clone()))
            .child(
                IconButton::new(
                    "projects-sort-direction",
                    if descending {
                        IconName::ArrowDown
                    } else {
                        IconName::ArrowUp
                    },
                    if descending {
                        msg!("projects-sort-descending")
                    } else {
                        msg!("projects-sort-ascending")
                    },
                )
                .size(ButtonSize::Sm)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.sort.descending = !this.state.sort.descending;
                    this.changed(cx);
                })),
            )
            .child(div().w(px(180.0)).child(self.group.clone()))
            .child(
                SegmentedControl::new(
                    "projects-layout",
                    msg!("projects-layout-label"),
                    vec![
                        Choice::new("list", msg!("projects-layout-list")),
                        Choice::new("grid", msg!("projects-layout-grid")),
                    ],
                    layout,
                )
                .on_change(move |value, _, cx| {
                    let layout = if value.as_ref() == "grid" {
                        Layout::Grid
                    } else {
                        Layout::List
                    };
                    let _ = this.update(cx, |this, cx| this.set_layout(layout, cx));
                }),
            )
    }

    fn selection_bar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("projects-selection")
            .accessible(gpui::Role::Toolbar, t(&msg!("projects-bulk-label"), cx))
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(6.0))
            .bg(theme.palette.bg_subtle)
            .border_b_1()
            .border_color(theme.palette.border)
            .child(
                div()
                    .text_size(text_px(text::SM.size))
                    .font_weight(FontWeight::MEDIUM)
                    .child(t(
                        &msg!("projects-bulk-selected", count = self.selection.len()),
                        cx,
                    )),
            )
            .child(
                Button::new("projects-bulk-actions", msg!("projects-bulk-actions"))
                    .size(ButtonSize::Sm)
                    .icon(IconName::MoreHorizontal)
                    .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                        let targets = this.selected();
                        let position = e.position();
                        this.open_row_menu(targets, position, window, cx);
                    })),
            )
            .child(
                Button::new("projects-bulk-clear", msg!("projects-bulk-clear"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|this, _, _, cx| this.clear_selection(cx))),
            )
    }

    /// "Was this project moved?", one project at a time.
    fn move_bar(
        found: &nexora_discovery::FoundMove,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let answer = |id: &'static str, label: Msg, moved: bool| {
            let found = found.clone();
            Button::new(id, label)
                .size(ButtonSize::Sm)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let found = found.clone();
                    // Answered: hidden at once, a second click has no target.
                    this.moves.retain(|m| *m != found);
                    actions::run(
                        this,
                        move |a| a.answer_move(&found, moved),
                        moved.then(|| msg!("projects-locate-done")),
                        cx,
                    );
                    cx.notify();
                }))
        };
        let title = t(&msg!("projects-moved-title", name = found.name.clone()), cx);
        div()
            .id("projects-moved")
            .accessible(gpui::Role::Group, title.clone())
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(8.0))
            .bg(theme.palette.bg_subtle)
            .border_b_1()
            .border_color(theme.palette.border)
            .child(nexora_widgets::Icon::new(IconName::FolderGit2).size(nexora_widgets::IconSize::Sm))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(text_px(text::SM.size))
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_muted)
                            .truncate()
                            .child(t(
                                &msg!(
                                    "projects-moved-paths",
                                    old = found.old_path.clone(),
                                    new = found.new_path.clone()
                                ),
                                cx,
                            )),
                    ),
            )
            .child(
                answer("projects-moved-no", msg!("projects-moved-no"), false).variant(ButtonVariant::Ghost),
            )
            .child(
                answer("projects-moved-yes", msg!("projects-moved-yes"), true)
                    .variant(ButtonVariant::Primary),
            )
    }

    fn empty_state(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.state.criteria.view;
        let state = if self.state.criteria.is_filtering() {
            EmptyState::new(IconName::SearchX, msg!("projects-noResult"))
                .description(msg!("projects-noResultDescription"))
                .action(
                    Button::new("projects-empty-clear", msg!("projects-filters-clear"))
                        .size(ButtonSize::Sm)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.state.clear_filters();
                            this.state.criteria.text.clear();
                            this.search.update(cx, |s, cx| s.clear(window, cx));
                            this.changed(cx);
                        })),
                )
        } else if matches!(
            view,
            StatusView::Archived | StatusView::Hidden | StatusView::Missing
        ) {
            EmptyState::new(
                IconName::Inbox,
                Msg::dynamic(nexora_i18n::msg_prefix!("projects-emptyView-"), view.as_str()),
            )
        } else if self.scan.is_some() {
            EmptyState::new(IconName::LoaderCircle, msg!("projects-emptyScanning"))
        } else {
            EmptyState::new(IconName::FolderGit2, msg!("projects-empty"))
                .description(msg!("projects-emptyDescription"))
        };
        div().flex().flex_1().items_center().justify_center().child(state)
    }

    fn grid(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let items = Rc::new(self.items.clone());
        let lines = items.len().div_ceil(GRID_COLUMNS);
        let this = cx.entity().downgrade();
        let selection = self.selection.clone();
        uniform_list("projects-grid", lines, move |range, window, cx| {
            range
                .map(|line| {
                    let start = line * GRID_COLUMNS;
                    let end = (start + GRID_COLUMNS).min(items.len());
                    div()
                        .flex()
                        .w_full()
                        .gap(px(12.0))
                        .px(px(16.0))
                        .pb(px(12.0))
                        .children(
                            items[start..end].iter().map(|item| {
                                cells::card(item, selection.contains(&item.id), &this, window, cx)
                            }),
                        )
                        .children((end - start..GRID_COLUMNS).map(|_| div().flex_1()))
                        .into_any_element()
                })
                .collect()
        })
        .pt(px(12.0))
        .flex_1()
        .rounded(px(radius::MD))
        .scrollbar()
    }
}

impl actions::ActionHost for ProjectsView {
    fn projects(&self) -> &Projects {
        &self.actions
    }

    fn set_confirm(&mut self, dialog: Option<Entity<ConfirmDialog>>) {
        self.confirm = dialog;
    }

    fn keep(&mut self, subscription: Subscription) {
        self.subscriptions.push(subscription);
    }

    fn shell(&self) -> WeakEntity<Shell> {
        self.shell.clone()
    }

    fn set_naming(&mut self, dialog: Option<Entity<name_dialog::NameDialog>>) {
        self.naming = dialog;
    }
}
