//! The dashboard: a grid of widgets that answers "where are my projects?"
//! and "what should I do?". Widgets are chosen, moved and resized in edit
//! mode; the layout is saved in `dashboard.json`.

pub mod data;
mod gallery;
pub mod layout;
mod widgets;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AppContext, Context, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Task,
    WeakEntity, Window, div, prelude::FluentBuilder, relative,
};
use nexora_core::{AppError, EventName};
use nexora_db::queries::models::DiscoveryRun;
use nexora_i18n::msg;
use nexora_projects::Project;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastAction, ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use self::layout::{Kind, Layout, Preset};
use crate::github::MyPull;
use crate::nav::Page;
use crate::shell::Shell;
use crate::startup::Services;
use crate::views::instant;
use crate::views::prompt::{Prompt, PromptAnswer, PromptDialog};

/// Version of the application.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Commit the application was built from, given by the release build
/// (`NEXORA_COMMIT`); `unknown` otherwise.
pub const COMMIT: &str = match option_env!("NEXORA_COMMIT") {
    Some(commit) => commit,
    None => "unknown",
};

/// Operating system and processor, such as `windows · x86_64`.
#[must_use]
pub fn platform() -> String {
    format!("{} · {}", std::env::consts::OS, std::env::consts::ARCH)
}

/// Height of one row of the grid, in pixels.
const ROW: f32 = 138.0;
/// The smallest height of a widget: its header and a short message.
const MIN_HEIGHT: f32 = 104.0;
/// Space between widgets.
const GAP: f32 = 12.0;
/// Wait after a change before reading the catalogue again.
const RELOAD_DELAY: Duration = Duration::from_millis(400);

/// The events after which the data is read again.
const RELOAD_ON: &[EventName] = &[
    nexora_discovery::events::PROJECTS_DISCOVERED,
    nexora_discovery::events::PROJECTS_MISSING,
    nexora_discovery::events::PROJECTS_VERIFIED,
    nexora_discovery::events::REPOSITORY_CHANGED,
    nexora_discovery::events::COMPLETED,
    nexora_discovery::events::FAILED,
    crate::projects::PROJECT_OPENED,
    crate::projects::CATALOGUE_CHANGED,
    nexora_discovery::events::LANGUAGES_DETECTED,
    nexora_git::STATUS_CHANGED,
    crate::git::COMMIT_CREATED,
    crate::git::OPERATION_COMPLETED,
    crate::workspaces::WORKSPACE_SWITCHED,
    crate::tasks::TASKS_CHANGED,
    crate::notes::NOTES_CHANGED,
    crate::notifications::NOTIFIED,
    crate::notifications::CENTER_CHANGED,
    crate::github::WORKFLOW_COMPLETED,
    crate::stats::STATS_CHANGED,
];

/// The events that only change what is drawn.
const REDRAW_ON: &[EventName] = &[
    nexora_terminal::manager::SESSION_STARTED,
    nexora_terminal::manager::SESSION_EXITED,
    nexora_terminal::manager::SESSION_CLOSED,
    nexora_discovery::events::STARTED,
    nexora_discovery::events::PROGRESS,
];

/// What the widgets show, read in the background.
#[derive(Debug, Default)]
pub(crate) struct Snapshot {
    /// The catalogue.
    pub projects: Vec<Project>,
    /// The last search for projects.
    pub last_run: Option<DiscoveryRun>,
    /// `user.name` of Git, for "only my commits".
    pub author: Option<String>,
    /// Saved commands that are not tied to a project.
    pub commands: Vec<nexora_terminal::store::Command>,
    /// Tasks late, due today or in progress.
    pub tasks: Vec<nexora_tasks::Task>,
    /// Pinned notes.
    pub notes: Vec<nexora_notes::Note>,
    /// The identifier and title of every note, the pinned ones first.
    pub note_titles: Vec<(String, String)>,
    /// The last notifications.
    pub notifications: Vec<crate::notifications::Stored>,
    /// The commits of the last seven days; `None`: turned off.
    pub commits: Option<crate::stats::CommitStats>,
    /// The projects, counted.
    pub inventory: nexora_monitoring::Inventory,
    /// Projects whose last runs failed on their current branch.
    pub failing: Vec<String>,
}

/// The pull requests of the account, asked to GitHub on their own: the
/// other widgets never wait for the network.
#[derive(Debug, Default)]
pub(crate) enum Pulls {
    /// Not asked, or the first answer is awaited.
    #[default]
    Waiting,
    /// The last answer.
    Ready(Vec<MyPull>),
    /// No answer.
    Failed(AppError),
}

/// A widget being dragged.
#[derive(Clone, Copy, Debug)]
struct DraggedWidget(Kind);

/// The dashboard.
pub struct Dashboard {
    shell: WeakEntity<Shell>,
    services: Arc<Services>,
    layout: Layout,
    file: PathBuf,
    editing: bool,
    data: Option<Arc<Snapshot>>,
    error: Option<AppError>,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    pending: Option<Task<()>>,
    pulls: Pulls,
    /// Raised by each request: an older answer is ignored.
    asked: u64,
    /// The user asked again.
    asking: bool,
    /// The gallery of widgets is open (edit mode).
    gallery: bool,
    grips: HashMap<Kind, FocusHandle>,
    preset_menu: Entity<Menu>,
    shortcut_menu: Entity<Menu>,
    /// The dialog that asks for the address of a shortcut.
    asking_url: Option<(Entity<PromptDialog>, Subscription)>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for Dashboard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Dashboard")
            .field("editing", &self.editing)
            .finish_non_exhaustive()
    }
}

impl Dashboard {
    /// The dashboard of `shell`.
    pub fn new(
        shell: WeakEntity<Shell>,
        services: Arc<Services>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let file = services
            .workspaces
            .dashboard_file(&services.workspaces.active_id());
        let preset_menu = cx.new(|cx| Menu::new(msg!("views-dashboard-presets"), preset_entries(), cx));
        let shortcut_menu = cx.new(|cx| Menu::new(msg!("views-dashboard-shortcuts-add"), Vec::new(), cx));
        let subscriptions = vec![
            cx.subscribe_in(
                &preset_menu,
                window,
                |this: &mut Self, _, chosen: &MenuChosen, _, cx| {
                    let preset = Preset::ALL.into_iter().find(|p| p.id() == chosen.0.as_ref());
                    this.replace(
                        |l| match preset {
                            Some(preset) => l.apply(preset),
                            None => *l = Layout::default(),
                        },
                        cx,
                    );
                },
            ),
            cx.subscribe_in(
                &shortcut_menu,
                window,
                |this: &mut Self, _, chosen: &MenuChosen, window, cx| {
                    if chosen.0.as_ref() == widgets::ASK_URL {
                        this.ask_url(window, cx);
                    } else if let Some(shortcut) = widgets::shortcut_of(&chosen.0) {
                        this.edit(|l| l.add_shortcut(shortcut), cx);
                    }
                },
            ),
        ];
        observe_events(cx, RELOAD_ON, |this: &mut Self, _, cx| this.reload_soon(cx));
        observe_events(cx, &[nexora_github::ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            // Nothing of the previous account stays on screen.
            this.pulls = Pulls::Waiting;
            this.load_pulls(false, cx);
        });
        observe_events(
            cx,
            &[crate::workspaces::WORKSPACE_SWITCHED],
            |this: &mut Self, _, cx| {
                // Each workspace has its dashboard.
                let file = this
                    .services
                    .workspaces
                    .dashboard_file(&this.services.workspaces.active_id());
                if file != this.file {
                    this.layout = Layout::load(&file);
                    this.file = file;
                    cx.notify();
                }
            },
        );
        observe_events(cx, REDRAW_ON, |_: &mut Self, _, cx| cx.notify());
        let mut view = Self {
            shell,
            services,
            layout: Layout::load(&file),
            file,
            editing: false,
            data: None,
            error: None,
            reading: 0,
            pending: None,
            pulls: Pulls::Waiting,
            asked: 0,
            asking: false,
            gallery: false,
            grips: HashMap::new(),
            preset_menu,
            shortcut_menu,
            asking_url: None,
            _subscriptions: subscriptions,
        };
        view.load(cx);
        view.load_pulls(false, cx);
        view
    }

    /// Asks GitHub for the pull requests of the account, when the widget is
    /// shown; the previous ones stay meanwhile.
    fn load_pulls(&mut self, force: bool, cx: &mut Context<Self>) {
        if !self.layout.contains(Kind::GitHub) {
            return;
        }
        let github = self.services.github.clone();
        let first = !force && matches!(self.pulls, Pulls::Waiting);
        self.asked += 1;
        self.asking = force;
        let asked = self.asked;
        instant::github(
            self,
            &github,
            first,
            cx,
            move |github| github.my_pulls(force),
            move |this, result, _| {
                // Only the last answer is shown.
                if this.asked != asked {
                    return;
                }
                this.pulls = match result {
                    Ok(list) => Pulls::Ready(list),
                    Err(e) => Pulls::Failed(e),
                };
                this.asking = false;
            },
        );
        cx.notify();
    }

    /// Reads what the widgets show, in the background; the widgets keep
    /// the previous data meanwhile.
    fn load(&mut self, cx: &mut Context<Self>) {
        let services = self.services.clone();
        let mine = self.layout.get(Kind::GitActivity).is_some_and(|p| p.mine);
        let work = cx.background_spawn(async move { snapshot(&services, mine) });
        self.reading += 1;
        let (first, reading) = (self.data.is_none(), self.reading);
        instant::settle(self, work, first, cx, move |this, result, _| {
            // Only the last answer is shown.
            if this.reading != reading {
                return;
            }
            match result {
                Ok(snapshot) => {
                    this.data = Some(Arc::new(snapshot));
                    this.error = None;
                }
                Err(e) => this.error = Some(e),
            }
        });
        cx.notify();
    }

    /// Reads the data again shortly, once for a burst of changes.
    fn reload_soon(&mut self, cx: &mut Context<Self>) {
        if self.pending.is_some() {
            return;
        }
        self.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RELOAD_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                this.pending = None;
                this.load(cx);
            });
        }));
    }

    /// Changes the layout, saves it and redraws.
    fn edit(&mut self, change: impl FnOnce(&mut Layout), cx: &mut Context<Self>) {
        let was_mine = self.layout.get(Kind::GitActivity).is_some_and(|p| p.mine);
        let had_github = self.layout.contains(Kind::GitHub);
        change(&mut self.layout);
        let layout = self.layout.clone();
        let file = self.file.clone();
        cx.background_spawn(async move {
            if let Err(e) = layout.save(&file) {
                tracing::warn!(error = %e, "cannot save the dashboard layout");
            }
        })
        .detach();
        if self.layout.get(Kind::GitActivity).is_some_and(|p| p.mine) != was_mine {
            self.load(cx);
        }
        if !had_github {
            self.load_pulls(false, cx);
        }
        cx.notify();
    }

    /// Replaces the whole layout, with a way back.
    fn replace(&mut self, change: impl FnOnce(&mut Layout), cx: &mut Context<Self>) {
        let before = self.layout.clone();
        self.edit(change, cx);
        if self.layout == before {
            return;
        }
        let this = cx.entity().downgrade();
        let options = ToastOptions {
            action: Some(ToastAction {
                label: msg!("views-dashboard-undo").into(),
                run: std::rc::Rc::new(move |_, cx| {
                    let before = before.clone();
                    let _ = this.update(cx, |this, cx| this.edit(|l| *l = before, cx));
                }),
            }),
            ..ToastOptions::default()
        };
        Toasts::success(msg!("views-dashboard-replaced"), options, cx);
    }

    fn grip(&mut self, kind: Kind, cx: &mut Context<Self>) -> FocusHandle {
        self.grips
            .entry(kind)
            .or_insert_with(|| cx.focus_handle())
            .clone()
    }

    fn open_shortcut_menu(&mut self, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let entries = widgets::shortcut_entries(self.data.as_deref(), self.layout.shortcuts());
        self.shortcut_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_below(keyboard, window, cx);
        });
    }

    /// Asks for the address of a new shortcut.
    fn ask_url(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = Prompt {
            title: msg!("views-dashboard-shortcuts-urlTitle").into(),
            description: None,
            label: msg!("views-dashboard-shortcuts-urlLabel").into(),
            hint: nexora_i18n::Text::data("https://example.com"),
            confirm: msg!("views-dashboard-shortcuts-urlAdd").into(),
        };
        let dialog = cx.new(|cx| PromptDialog::new(prompt, window, cx));
        let done = cx.subscribe(&dialog, |this: &mut Self, _, answer: &PromptAnswer, cx| {
            this.asking_url = None;
            if let Some(typed) = &answer.0 {
                let url = if typed.contains("://") {
                    typed.clone()
                } else {
                    format!("https://{typed}")
                };
                if let Some(shortcut) = layout::Shortcut::parse("url", &url) {
                    this.edit(|l| l.add_shortcut(shortcut), cx);
                } else {
                    Toasts::error(
                        msg!("views-dashboard-shortcuts-urlInvalid"),
                        ToastOptions::default(),
                        cx,
                    );
                }
            }
            cx.notify();
        });
        self.asking_url = Some((dialog, done));
        cx.notify();
    }

    /// The buttons above the grid.
    fn toolbar(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        if !self.editing {
            return div().flex().gap(px(8.0)).child(
                Button::new("dashboard-customize", msg!("views-dashboard-customize"))
                    .size(ButtonSize::Sm)
                    .icon(IconName::Pencil)
                    .on_click(move |_, _, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.editing = true;
                            cx.notify();
                        });
                    }),
            );
        }
        let (add, done, menu) = (this.clone(), this, self.preset_menu.clone());
        let open = self.gallery;
        div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("dashboard-add", msg!("views-dashboard-add"))
                    .size(ButtonSize::Sm)
                    .icon(IconName::Plus)
                    .on_click(move |_, _, cx| {
                        let _ = add.update(cx, |this, cx| {
                            this.gallery = !open;
                            cx.notify();
                        });
                    }),
            )
            .child(
                div()
                    .child(
                        Button::new("dashboard-presets", msg!("views-dashboard-presets"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .icon(IconName::LayoutDashboard)
                            .on_click(move |event, window, cx| {
                                let keyboard = event.is_keyboard();
                                menu.update(cx, |m, cx| m.open_below(keyboard, window, cx));
                            }),
                    )
                    .child(self.preset_menu.clone()),
            )
            .child(
                Button::new("dashboard-done", msg!("views-dashboard-done"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Primary)
                    .icon(IconName::Check)
                    .on_click(move |_, _, cx| {
                        let _ = done.update(cx, |this, cx| {
                            this.editing = false;
                            this.gallery = false;
                            cx.notify();
                        });
                    }),
            )
    }

    /// The controls of a widget in edit mode: handle, sizes, removal.
    fn edit_controls(&mut self, kind: Kind, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.global::<Theme>().clone();
        let title = t(&kind.title(), cx);
        let grip = self.grip(kind, cx);
        let placement = self
            .layout
            .get(kind)
            .cloned()
            .unwrap_or_else(|| layout::Placement::new(kind));
        let spec = kind.spec();
        let this = cx.entity().downgrade();
        let button = |id: &'static str,
                      icon: IconName,
                      label: nexora_i18n::Msg,
                      enabled: bool,
                      change: fn(&mut Layout, Kind)| {
            let this = this.clone();
            IconButton::new(SharedString::from(format!("{id}-{}", kind.id())), icon, label)
                .size(ButtonSize::Xs)
                .variant(ButtonVariant::Ghost)
                .disabled(!enabled)
                .on_click(move |_, _, cx| {
                    let _ = this.update(cx, |this, cx| this.edit(|l| change(l, kind), cx));
                })
        };
        let grip_focus = grip.clone();
        div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .child(
                div()
                    .id(SharedString::from(format!("grip-{}", kind.id())))
                    .accessible(
                        Role::Button,
                        t(&msg!("views-dashboard-move", widget = title.to_string()), cx),
                    )
                    .track_focus(&grip)
                    .cursor_grab()
                    .p(px(2.0))
                    .rounded(px(radius::SM))
                    .text_color(theme.palette.text_faint)
                    .hover(|s| s.text_color(theme.palette.text))
                    .focus_visible(|s| s.bg(theme.palette.surface_hover))
                    .child(Icon::new(IconName::GripVertical).size(IconSize::Sm))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        let step = match event.keystroke.key.as_str() {
                            "left" | "up" => -1,
                            "right" | "down" => 1,
                            _ => return,
                        };
                        cx.stop_propagation();
                        this.edit(|l| l.shift(kind, step), cx);
                        window.focus(&grip_focus, cx);
                    })),
            )
            .child(button(
                "narrower",
                IconName::ChevronLeft,
                msg!("views-dashboard-narrower"),
                placement.span > spec.min_span,
                |l, k| l.resize(k, -1),
            ))
            .child(button(
                "wider",
                IconName::ChevronRight,
                msg!("views-dashboard-wider"),
                placement.span < spec.max_span,
                |l, k| l.resize(k, 1),
            ))
            .child(button(
                "shorter",
                IconName::ChevronUp,
                msg!("views-dashboard-shorter"),
                placement.rows > 1,
                |l, k| l.grow(k, -1),
            ))
            .child(button(
                "taller",
                IconName::ChevronDown,
                msg!("views-dashboard-taller"),
                placement.rows < layout::MAX_ROWS,
                |l, k| l.grow(k, 1),
            ))
            .child(button(
                "remove",
                IconName::X,
                msg!("views-dashboard-remove"),
                true,
                Layout::remove,
            ))
    }

    /// A widget: header (icon, title, actions) and its content.
    fn frame(
        &mut self,
        kind: Kind,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.global::<Theme>().clone();
        let placement = self
            .layout
            .get(kind)
            .cloned()
            .unwrap_or_else(|| layout::Placement::new(kind));
        let span = layout::effective_span(placement.span, width);
        let height = f32::from(placement.rows) * ROW + f32::from(placement.rows - 1) * GAP;
        let title = t(&kind.title(), cx);
        let actions = if self.editing {
            self.edit_controls(kind, cx).into_any_element()
        } else {
            widgets::actions(self, kind, &placement, cx)
        };
        let body = widgets::body(self, kind, &placement, window, cx);
        let editing = self.editing;
        let preview = title.clone();
        let accent = theme.accent.color;
        div()
            .flex()
            .flex_col()
            .w(relative(f32::from(span) / f32::from(layout::COLUMNS)))
            .min_w_0()
            .p(px(GAP / 2.0))
            .child(
                div()
                    .id(SharedString::from(format!("widget-{}", kind.id())))
                    .accessible(Role::Group, title.clone())
                    // As tall as its content, up to the rows chosen; the
                    // widgets of a line share the tallest height. The whole
                    // size shows while it is being changed.
                    .map(|d| {
                        if editing {
                            d.h(px(height))
                        } else {
                            d.flex_1().min_h(px(MIN_HEIGHT)).max_h(px(height))
                        }
                    })
                    .flex()
                    .flex_col()
                    .rounded(px(radius::LG))
                    .border_1()
                    .border_color(if editing {
                        theme.palette.border_strong
                    } else {
                        theme.palette.border
                    })
                    .bg(theme.palette.bg_subtle)
                    .overflow_hidden()
                    .when(editing, |d| {
                        d.on_drag(
                            DraggedWidget(kind),
                            nexora_ui::dnd::label_preview(move |_: &DraggedWidget| preview.clone()),
                        )
                        .drag_over::<DraggedWidget>(move |s, _, _, _| s.border_color(accent))
                        .on_drop(cx.listener(
                            move |this, dragged: &DraggedWidget, _, cx| {
                                cx.stop_propagation();
                                this.edit(|l| l.put_at(dragged.0, kind), cx);
                            },
                        ))
                    })
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap(px(8.0))
                            .h(px(36.0))
                            .pl(px(12.0))
                            .pr(px(6.0))
                            .border_b_1()
                            .border_color(theme.palette.border)
                            .child(
                                Icon::new(kind.icon())
                                    .size(IconSize::Sm)
                                    .color(theme.palette.text_muted),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("title-{}", kind.id())))
                                    .accessible(Role::Heading, title.clone())
                                    .aria_level(2)
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(text_px(text::SM.size))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(actions),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("body-{}", kind.id())))
                            .min_h_0()
                            .py(px(4.0))
                            .overflow_y_scroll()
                            .child(body)
                            .scrollbar(),
                    ),
            )
    }
}

/// The entries of the menu of layouts: the presets, then the first layout.
fn preset_entries() -> Vec<MenuEntry> {
    Preset::ALL
        .into_iter()
        .map(|p| MenuEntry::Item(MenuItem::new(p.id(), p.title()).icon(p.icon())))
        .chain([
            MenuEntry::Separator,
            MenuEntry::Item(
                MenuItem::new("default", msg!("views-dashboard-reset")).icon(IconName::RotateCcw),
            ),
        ])
        .collect()
}

/// Reads the data of the widgets.
fn snapshot(services: &Services, mine: bool) -> Result<Snapshot, AppError> {
    let mut projects = services.projects.catalogue()?;
    let mut tasks = services.tasks.catalogue()?.tasks;
    let mut notes = services.notes.catalogue()?.notes;
    notes.sort_by_key(|n| !n.pinned);
    let note_titles = notes.iter().map(|n| (n.id.clone(), n.title.clone())).collect();
    notes.retain(|n| n.pinned);
    // The widgets show the projects of the active workspace, and the tasks
    // and notes of those projects or of none.
    if let Some(members) = services.workspaces.members(&projects) {
        let visible = |id: &Option<String>| id.as_ref().is_none_or(|id| members.contains(id));
        projects.retain(|p| members.contains(&p.id));
        tasks.retain(|t| visible(&t.project_id));
        notes.retain(|n| visible(&n.project_id));
    }
    let tasks = data::tasks(tasks, crate::tasks::today());
    notes.truncate(data::MAX_ROWS);
    let notifications = services.notifications.list(None, false, data::MAX_ROWS)?;
    let last_run = services.discovery.service().runs(1)?.into_iter().next();
    let author = if mine {
        projects
            .iter()
            .find(|p| p.is_git && p.status == nexora_projects::Status::Active)
            .and_then(|p| services.git.identity(&p.id).ok())
            .map(|i| i.name)
            .filter(|n| !n.is_empty())
    } else {
        None
    };
    let mut failing: Vec<String> = services
        .github
        .ci_states()
        .unwrap_or_default()
        .into_iter()
        .filter(|(id, state)| {
            *state == nexora_github::RunState::Failure && projects.iter().any(|p| p.id == *id)
        })
        .map(|(id, _)| id)
        .collect();
    failing.sort();
    let commands = services.terminal.store().commands("").unwrap_or_default();
    let commits = services.stats.week_of(&projects)?;
    let inventory = nexora_monitoring::Inventory::of(&projects, nexora_widgets::data::now_millis());
    Ok(Snapshot {
        commits,
        inventory,
        projects,
        last_run,
        author,
        commands: commands.into_iter().filter(|c| c.project_id.is_empty()).collect(),
        tasks,
        notes,
        note_titles,
        notifications,
        failing,
    })
}

impl Render for Dashboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The grid is the window less the sidebar, about.
        let mut width = nexora_ui::scale::logical(window.viewport_size().width) - 240.0;
        let gallery = (self.editing && self.gallery).then(|| self.gallery(cx).into_any_element());
        if gallery.is_some() {
            width -= gallery::WIDTH;
        }
        let shown: Vec<_> = self
            .layout
            .widgets
            .iter()
            .filter(|p| crate::extensions::offers(nexora_plugins::Point::Widget, p.kind.id(), cx))
            .collect();
        let kinds: Vec<Kind> = shown.iter().map(|p| p.kind).collect();
        let spans: Vec<u8> = shown
            .iter()
            .map(|p| layout::effective_span(p.span, width))
            .collect();
        let empty = kinds.is_empty();
        let mut frames = kinds
            .into_iter()
            .map(|kind| self.frame(kind, width, window, cx).into_any_element())
            .collect::<Vec<_>>()
            .into_iter();
        let lines: Vec<_> = layout::lines(&spans)
            .into_iter()
            .map(|count| {
                div()
                    .flex()
                    .children(frames.by_ref().take(count).collect::<Vec<_>>())
            })
            .collect();
        let toolbar = self.toolbar(cx);
        let theme = cx.global::<Theme>().clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                ViewHeader::new(Page::Dashboard.icon(), Page::Dashboard.label())
                    .description(msg!("views-dashboard-description"))
                    .action(toolbar),
            )
            .when(self.editing, |d| {
                d.child(
                    div()
                        .px(px(16.0))
                        .pt(px(8.0))
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_muted)
                        .child(t(&msg!("views-dashboard-editHint"), cx)),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("dashboard-grid")
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_y_scroll()
                            .p(px(16.0 - GAP / 2.0))
                            .when(empty, |d| {
                                d.child(
                                    nexora_widgets::feedback::EmptyState::new(
                                        IconName::LayoutDashboard,
                                        msg!("views-dashboard-emptyTitle"),
                                    )
                                    .description(msg!("views-dashboard-emptyDescription")),
                                )
                            })
                            .child(div().flex().flex_col().children(lines))
                            .when(self.editing, |d| {
                                // Dropped beside the widgets: at the end.
                                d.on_drop(cx.listener(|this, dragged: &DraggedWidget, _, cx| {
                                    this.edit(|l| l.add(dragged.0), cx);
                                }))
                            })
                            .scrollbar(),
                    )
                    .children(gallery),
            )
            .children(self.asking_url.as_ref().map(|(dialog, _)| dialog.clone()))
    }
}
