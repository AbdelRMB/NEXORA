//! The main window and its root view: the layout (sidebar, top bar, main
//! area, bottom and details panels, status bar), the routes, the commands
//! and their shortcuts. Its parts are drawn in [`crate::chrome`].

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyView, App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, Styled, Subscription, Task, Window, WindowAppearance, WindowBackgroundAppearance,
    WindowOptions, div, prelude::FluentBuilder, size,
};
use nexora_core::events::SETTINGS_CHANGED;
use nexora_editor::Indent;
use nexora_i18n::{Text, msg};
use nexora_settings::{Registry, definitions};
use nexora_ui::layers::{self, Modals};
use nexora_ui::scale::{Density, Scale, text_px};
use nexora_ui::shortcuts::{CHORD_TIMEOUT, KeyPress, Outcome, Registry as Shortcuts, Scope};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Accent, Preference, Rgb, Theme};
use nexora_ui::window::{self as win, CloseGuard};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::editor::{EditorLook, Look};
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::splitter::{PanelResized, PanelState};
use nexora_widgets::toast::{ToastAction, ToastOptions, Toaster, Toasts};
use nexora_widgets::{IconName, Msg};

use crate::commands::{self, Action, Command, TerminalCommand, Zoom};
use crate::dialogs::{CustomizeSidebar, DialogDone, ShortcutsHelp};
use crate::keymap;
use crate::layout::{self, Layout};
use crate::nav::{History, Page, ProjectTab, Route};
use crate::palette::Palette;
use crate::placement;
use crate::startup::Services;
use crate::terminals::Runnable;
use crate::views::snippets::SnippetsView;
use crate::views::terminal::TerminalArea;
pub use crate::windows::activate_main;
use crate::windows::{self, Scene};

/// The shortcut registry of the application.
#[derive(Debug, Default)]
pub struct AppShortcuts(pub Shortcuts);

impl gpui::Global for AppShortcuts {}

/// The interface language the settings ask for (`system` follows Windows).
#[must_use]
pub fn language_from(settings: &Registry) -> nexora_i18n::Lang {
    nexora_i18n::Lang::from_setting(
        &settings.string(definitions::LANGUAGE),
        &nexora_platform::locale::user_locale(),
    )
}

/// How the settings ask the text of the editors to be drawn.
fn editor_look(settings: &Registry) -> EditorLook {
    let family = settings
        .string(definitions::EDITOR_FONT_FAMILY)
        .trim()
        .to_string();
    EditorLook(Look {
        family: (!family.is_empty()).then(|| family.into()),
        // Bounded by the settings: 8 to 32, 100 to 300.
        size: f32::from(u16::try_from(settings.int(definitions::EDITOR_FONT_SIZE)).unwrap_or(13)),
        line_height: f32::from(u16::try_from(settings.int(definitions::EDITOR_LINE_HEIGHT)).unwrap_or(150)),
        whitespace: settings.bool(definitions::EDITOR_WHITESPACE),
        guides: settings.bool(definitions::EDITOR_INDENT_GUIDES),
        wrap: settings.bool(definitions::EDITOR_WORD_WRAP),
        ligatures: settings.bool(definitions::EDITOR_LIGATURES),
        minimap: settings.bool(definitions::EDITOR_MINIMAP),
        indent: Indent {
            tabs: !settings.bool(definitions::EDITOR_INSERT_SPACES),
            size: usize::try_from(settings.int(definitions::EDITOR_TAB_SIZE)).unwrap_or(4),
        },
    })
}

/// The theme the settings ask for, for the window appearance.
#[must_use]
pub fn theme_from(settings: &Registry, appearance: WindowAppearance) -> Theme {
    let light = matches!(
        appearance,
        WindowAppearance::Light | WindowAppearance::VibrantLight
    );
    let mode = Preference::parse(&settings.string(definitions::THEME)).resolve(light);
    let accent = Rgb::parse(&settings.string(definitions::ACCENT)).map_or_else(Accent::default, Accent::new);
    Theme::new(mode, accent, settings.bool(definitions::REDUCE_MOTION))
}

/// The size of the interface the settings ask for.
#[must_use]
pub fn scale_from(settings: &Registry) -> Scale {
    Scale::from_settings(
        settings.int(definitions::SCALE),
        settings.int(definitions::FONT_SIZE),
        Density::parse(&settings.string(definitions::DENSITY)),
    )
}

/// The window backdrop the settings ask for: Mica when transparency is on
/// and Windows supports it, opaque otherwise.
#[must_use]
pub fn backdrop_from(settings: &Registry) -> WindowBackgroundAppearance {
    static MICA: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let supported = *MICA.get_or_init(|| nexora_platform::system::OsInfo::current().supports_mica());
    if supported && settings.bool(definitions::TRANSPARENCY) {
        WindowBackgroundAppearance::MicaBackdrop
    } else {
        WindowBackgroundAppearance::Opaque
    }
}

/// The files of the main window.
#[derive(Clone, Debug)]
pub struct ShellFiles {
    /// Size and position (`window.json`).
    pub window: PathBuf,
    /// Layout (`layout.json`).
    pub layout: PathBuf,
}

/// Opens the main window; the application quits if it cannot be created
/// (no graphics device…).
pub fn open(services: Arc<Services>, files: ShellFiles, cx: &mut App) {
    let saved = win::load(&files.window);
    let (min_w, min_h) = win::MIN_SIZE;
    #[allow(clippy::cast_precision_loss)]
    let options = WindowOptions {
        focus: crate::startup::takes_focus(),
        window_bounds: Some(placement::initial_bounds(saved, cx)),
        window_min_size: Some(size(gpui::px(min_w as f32), gpui::px(min_h as f32))),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some(crate::startup::APP_TITLE.into()),
            ..Default::default()
        }),
        app_id: Some(crate::startup::app_id()),
        ..Default::default()
    };
    nexora_ui::scale::set(scale_from(&services.settings));
    let opening = cx.open_window(options, move |window, cx| {
        cx.set_global(theme_from(&services.settings, window.appearance()));
        cx.set_global(editor_look(&services.settings));
        let shell = cx.new(|cx| Shell::new(services.clone(), files.clone(), window, cx));
        // The first frame is drawn when the callback of the next one runs.
        window.on_next_frame(|window, _| {
            window.on_next_frame(|_, cx| {
                let ms = u64::try_from(crate::startup::since_start().as_millis()).unwrap_or(u64::MAX);
                tracing::info!(ms, "first frame shown");
                crate::views::terminal::workspace::restore_saved(cx);
            });
        });
        shell.update(cx, Shell::watch_favorites);
        shell.update(cx, |_, cx| Shell::watch_links(window, cx));
        if let Some(route) = crate::links::take(&services.paths.data) {
            shell.update(cx, |s, cx| s.navigate(route, window, cx));
        }
        let asked = crate::links::take_files(&services.paths.data);
        if !asked.is_empty() {
            shell.update(cx, |s, cx| s.open_paths(asked, window, cx));
        }
        let state_file = files.window.clone();
        let weak = shell.downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            let may_close = cx.try_global::<CloseGuard>().is_none_or(|g| g.may_close(cx));
            if !may_close {
                return false;
            }
            let quitting = weak.upgrade().is_some_and(|s| s.read(cx).quit.confirmed);
            let busy = if quitting { 0 } else { open_terminals(&services) };
            let unsaved = if quitting {
                0
            } else {
                nexora_widgets::editor::unsaved(cx)
            };
            if busy > 0 || unsaved > 0 {
                let file = state_file.clone();
                let _ = weak.update(cx, |s, cx| s.ask_quit((busy, unsaved), file, window, cx));
                return false;
            }
            placement::save_state(window, &state_file);
            true
        });
        shell
    });
    cx.spawn(async move |cx| match opening.await {
        Ok(handle) => {
            if crate::startup::takes_focus() {
                let _ = handle.update(cx, |_, window, _| window.activate_window());
            }
        }
        Err(e) => {
            tracing::error!(error = %e, "cannot open the window");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

/// The open dialog of the shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OverlayKind {
    Palette,
    Shortcuts,
    CustomizeSidebar,
    GoToProject,
    NewTask,
    FillSnippet,
}

pub(crate) struct Overlay {
    kind: OverlayKind,
    view: AnyView,
    _done: Subscription,
}

/// Without the focus for this long, the window takes it back.
const FOCUS_GRACE: std::time::Duration = std::time::Duration::from_millis(50);

/// Favorites pinned in the sidebar, at most.
const MAX_PINNED: usize = 15;

/// Projects opened lately offered by the top bar, at most.
const MAX_RECENT: usize = 9;

/// A favorite project pinned in the sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pinned {
    pub(crate) id: uuid::Uuid,
    pub(crate) title: String,
    pub(crate) language: String,
}

/// Quitting while terminals are open.
#[derive(Default)]
struct Quit {
    /// The confirmation shown.
    dialog: Option<(Entity<ConfirmDialog>, Subscription)>,
    /// Confirmed: the window closes without asking again.
    confirmed: bool,
}

/// The panels of the window.
pub(crate) struct Panels {
    pub(crate) sidebar: Entity<PanelState>,
    pub(crate) bottom: Entity<PanelState>,
    pub(crate) right: Entity<PanelState>,
}

/// The root view.
pub struct Shell {
    /// What its window shows.
    scene: Scene,
    services: Arc<Services>,
    settings: Arc<Registry>,
    files: ShellFiles,
    focus: FocusHandle,
    toaster: Entity<Toaster>,
    layout: Layout,
    history: History,
    commands: Rc<Vec<Command>>,
    pub(crate) panels: Panels,
    nav_menu: Entity<Menu>,
    pub(crate) jobs: Entity<crate::jobs::JobsIndicator>,
    pub(crate) discovery_status: Entity<crate::discovery_status::DiscoveryStatus>,
    pub(crate) github_status: Entity<crate::views::github::status::GitHubStatusItem>,
    pub(crate) resource_status: Entity<crate::resource_status::ResourceStatus>,
    pub(crate) update_status: Entity<crate::views::update_status::UpdateStatusItem>,
    pub(crate) notifications: Entity<crate::views::notifications::NotificationCenter>,
    system_toasts: Option<SystemToasts>,
    nav_menu_page: Option<Page>,
    pub(crate) workspace_menu: Entity<Menu>,
    /// The projects to switch to, from the top bar.
    pub(crate) project_menu: Entity<Menu>,
    /// The projects opened lately, last first.
    pub(crate) recent: Vec<Pinned>,
    /// The project the window is in.
    entered: Option<uuid::Uuid>,
    /// The name dialog of the workspace selector.
    pub(crate) workspace_naming: Option<(
        Entity<crate::views::projects::name_dialog::NameDialog>,
        Subscription,
    )>,
    /// The removal confirmation of the workspace selector.
    pub(crate) workspace_confirm: Option<(Entity<ConfirmDialog>, Subscription)>,
    /// The rules dialog of the workspace selector.
    pub(crate) workspace_rules: Option<(Entity<crate::views::workspace_rules::RulesDialog>, Subscription)>,
    pub(crate) terminal_panel: Entity<TerminalArea>,
    overlay: Option<Overlay>,
    quit: Quit,
    /// The confirmation before a GitHub link opens in the browser.
    external: Option<(Entity<ConfirmDialog>, Subscription)>,
    /// The favorite projects pinned in the sidebar.
    pub(crate) favorites: Vec<Pinned>,
    /// The title of the project last opened, for the breadcrumb.
    project_title: Option<(uuid::Uuid, gpui::SharedString)>,
    pub(crate) view: AnyView,
    chord_timer: Option<Task<()>>,
    /// The backdrop the window was last given.
    backdrop: WindowBackgroundAppearance,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for Shell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shell")
            .field("route", &self.history.current())
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug)]
enum PanelSlot {
    Sidebar,
    Bottom,
    Right,
}

fn panel(
    bounds: layout::Bounds,
    saved: layout::Panel,
    collapsed_size: f32,
    cx: &mut App,
) -> Entity<PanelState> {
    cx.new(|_| {
        PanelState::new(saved.size, bounds.min, bounds.max).collapsible(collapsed_size, saved.collapsed)
    })
}

/// The commands of the application and of the extensions that are on.
fn offered(extensions: &crate::extensions::Extensions, cx: &App) -> Rc<Vec<Command>> {
    let mut all = commands::all();
    all.retain(|c| extensions.offers(nexora_plugins::Point::Command, &c.id));
    for e in extensions.list() {
        if e.origin == nexora_plugins::Origin::Installed && e.state == nexora_plugins::State::Enabled {
            let title = |id: &str| crate::views::extension_page::title_of(&e.manifest, id, cx);
            all.extend(
                crate::plugins::entries(&e.manifest)
                    .iter()
                    .map(|entry| Command::of_extension(entry, &title(&e.manifest.id), title(&entry.id))),
            );
        }
    }
    Rc::new(all)
}

impl Shell {
    /// The root view of the main window, its layout read from
    /// `files.layout`.
    pub fn new(
        services: Arc<Services>,
        files: ShellFiles,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let me = ShellRef(cx.entity().downgrade());
        cx.set_global(me);
        // Told once, in the main window.
        observe_events(
            cx,
            &[crate::notifications::NOTIFIED],
            |this: &mut Self, event, cx| {
                if let Some(n) = event.payload::<crate::notifications::Notification>() {
                    this.announce(n, cx);
                }
            },
        );
        observe_events(
            cx,
            &[crate::startup::DATABASE_DAMAGED],
            |_: &mut Self, event, cx| {
                // Persistent: the user should restore a backup (Settings, General).
                if let Some(damaged) = event.payload::<crate::startup::DatabaseDamaged>() {
                    let error = nexora_core::AppError::new(damaged.code);
                    Toasts::error(Msg::error(&error), ToastOptions::default(), cx);
                }
            },
        );
        announce_update(&services, cx);
        let system_toasts = SystemToasts::new(&services, window, cx);
        let mut shell = Self::apart(services, files, Scene::Main, window, cx);
        shell.system_toasts = system_toasts;
        shell
    }

    /// The root view of a window that shows `scene`.
    #[allow(
        clippy::too_many_lines,
        reason = "the panels, menus and subscriptions of the window"
    )]
    pub(crate) fn apart(
        services: Arc<Services>,
        files: ShellFiles,
        scene: Scene,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        if let Some(handle) = window.window_handle().downcast::<Self>() {
            windows::register(scene, handle, cx);
        }
        let kept = services.clone();
        cx.on_release(move |_, cx| windows::closed(scene, &kept, cx))
            .detach();
        observe_events(cx, &[SETTINGS_CHANGED], |this: &mut Self, _, cx| {
            nexora_ui::i18n::set_language(language_from(&this.settings), cx);
            this.refresh_theme(None, cx);
            this.refresh_editors(cx);
            this.services.code_help.read_settings();
            let changed = keymap::read(&this.settings.string(definitions::SHORTCUTS));
            keymap::apply(&this.commands, &changed, cx);
        });
        crate::extensions::share(&services.extensions, cx);
        let (handle, this) = (window.window_handle(), cx.entity().downgrade());
        observe_events(
            cx,
            &[crate::extensions::EXTENSIONS_CHANGED],
            move |_: &mut Self, _, cx| {
                let this = this.clone();
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, window, cx| {
                        let _ = this.update(cx, |this, cx| this.follow_extensions(window, cx));
                    });
                });
            },
        );
        let appearance = cx.observe_window_appearance(window, |this, window, cx| {
            this.refresh_theme(Some(window.appearance()), cx);
        });
        let layout = Layout::load(&files.layout);
        let history = History::new(match scene {
            Scene::Main => start_route(&services.settings, &layout),
            Scene::Project(id) => crate::views::projects::project::route_of(&services, &id.to_string())
                .unwrap_or(Route::of(Page::Projects)),
            Scene::Terminals(_) => Route::of(Page::Terminals),
        });
        let panels = Panels {
            sidebar: panel(layout::SIDEBAR, layout.sidebar, layout::SIDEBAR_COLLAPSED, cx),
            bottom: panel(layout::BOTTOM, layout.bottom, 0.0, cx),
            right: panel(layout::RIGHT, layout.right, 0.0, cx),
        };
        let mut subscriptions = vec![appearance];
        for (state, slot) in [
            (&panels.sidebar, PanelSlot::Sidebar),
            (&panels.bottom, PanelSlot::Bottom),
            (&panels.right, PanelSlot::Right),
        ] {
            subscriptions.push(
                cx.subscribe(state, move |this: &mut Self, _, e: &PanelResized, cx| {
                    let saved = layout::Panel {
                        size: e.size,
                        collapsed: e.collapsed,
                    };
                    this.edit_layout(
                        |l| match slot {
                            PanelSlot::Sidebar => l.sidebar = saved,
                            PanelSlot::Bottom => l.bottom = saved,
                            PanelSlot::Right => l.right = saved,
                        },
                        cx,
                    );
                }),
            );
        }
        let nav_menu = cx.new(|cx| Menu::new(msg!("shell-sidebar-label"), Vec::new(), cx));
        let jobs_manager = services.jobs.clone();
        let jobs = cx.new(|cx| crate::jobs::JobsIndicator::new(jobs_manager, cx));
        let discovery = services.discovery.clone();
        let shell = cx.entity().downgrade();
        let discovery_status =
            cx.new(|cx| crate::discovery_status::DiscoveryStatus::new(discovery, shell, cx));
        let github = services.github.clone();
        let shell = cx.entity().downgrade();
        let github_status =
            cx.new(|cx| crate::views::github::status::GitHubStatusItem::new(github, shell, cx));
        let stats = services.stats.clone();
        let resource_status = cx.new(|cx| crate::resource_status::ResourceStatus::new(stats, cx));
        let updates = services.updates.clone();
        let shell = cx.entity().downgrade();
        let update_status =
            cx.new(|cx| crate::views::update_status::UpdateStatusItem::new(updates, shell, cx));
        let shell = cx.entity().downgrade();
        let center = services.clone();
        let notifications =
            cx.new(|cx| crate::views::notifications::NotificationCenter::new(center, shell, cx));
        subscriptions.push(cx.subscribe_in(&nav_menu, window, Self::on_nav_menu));
        let workspace_menu = cx.new(|cx| Menu::new(msg!("shell-workspace-title"), Vec::new(), cx));
        subscriptions.push(cx.subscribe_in(&workspace_menu, window, Self::on_workspace_menu));
        let project_menu = cx.new(|cx| Menu::new(msg!("shell-project-menu"), Vec::new(), cx));
        subscriptions.push(cx.subscribe_in(&project_menu, window, Self::on_project_menu));
        let commands = offered(&services.extensions, cx);
        let changed = keymap::read(&services.settings.string(definitions::SHORTCUTS));
        keymap::apply(&commands, &changed, cx);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        // What had the focus is gone (a result that opened a page): without
        // it, the window would get no key, shortcuts included. What has just
        // got it (a new terminal) is given the time to be drawn.
        subscriptions.push(cx.on_focus_lost(window, |_: &mut Self, window, cx| {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(FOCUS_GRACE).await;
                let _ = this.update_in(cx, |this, window, cx| {
                    if !this.focus.contains_focused(window, cx) {
                        window.focus(&this.focus, cx);
                    }
                });
            })
            .detach();
        }));
        let view = match scene {
            Scene::Terminals(id) => {
                let workspace = crate::views::terminal::workspace::workspace(&services, cx);
                cx.new(|cx| {
                    TerminalArea::new(workspace, crate::views::terminal::Surface::Window(id), window, cx)
                })
                .into()
            }
            _ => crate::views::build(history.current(), cx.entity().downgrade(), &services, window, cx),
        };
        let terminal_panel = crate::views::terminal::bottom_panel(&services, window, cx);
        Self {
            scene,
            backdrop: WindowBackgroundAppearance::Opaque,
            settings: services.settings.clone(),
            services,
            files,
            focus,
            toaster: cx.new(|_| Toaster),
            layout,
            history,
            commands,
            panels,
            nav_menu,
            jobs,
            discovery_status,
            github_status,
            update_status,
            resource_status,
            notifications,
            system_toasts: None,
            nav_menu_page: None,
            workspace_menu,
            project_menu,
            recent: Vec::new(),
            entered: None,
            workspace_naming: None,
            workspace_confirm: None,
            workspace_rules: None,
            terminal_panel,
            overlay: None,
            quit: Quit::default(),
            external: None,
            favorites: Vec::new(),
            project_title: None,
            view,
            chord_timer: None,
            _subscriptions: subscriptions,
        }
    }

    /// Announces a notification the ways the user chose.
    fn announce(&self, n: &crate::notifications::Notification, cx: &mut Context<Self>) {
        toast(n, cx);
        let Some(system) = &self.system_toasts else {
            return;
        };
        let used = cx.active_window().is_some() && !self.settings.bool(definitions::NOTIFY_SYSTEM_ALWAYS);
        if n.system && !used {
            system.show(n, cx);
        }
        if n.sound {
            nexora_platform::toast::beep();
        }
    }

    /// Opens what a notification is about.
    pub(crate) fn open_target(
        &mut self,
        target: crate::notifications::Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::notifications::Target;
        match target {
            Target::ProjectGit(id) => {
                if let Ok(id) = uuid::Uuid::parse_str(&id) {
                    self.navigate(Route::Project(id, ProjectTab::Git), window, cx);
                }
            }
            Target::Terminal(id) => self.show_terminal(&id, window, cx),
            Target::Projects => self.navigate(Route::of(Page::Projects), window, cx),
            Target::Actions(id) => self.show_actions(id, window, cx),
            Target::MyPulls => self.show_my_pulls(window, cx),
            Target::Pull(id, number) => {
                let subject = nexora_github::Subjects::Pull(number);
                let opened = crate::views::github::notifications::OpenSubject(id, subject);
                self.show_subject(&opened, window, cx);
            }
            Target::Tasks(id) => self.show_tasks(id, window, cx),
            Target::Updates => {
                self.navigate(Route::Settings(crate::nav::SettingsSection::Updates), window, cx);
            }
            Target::Storage => {
                self.navigate(Route::Settings(crate::nav::SettingsSection::Storage), window, cx);
            }
            Target::GitHubSettings => {
                self.navigate(Route::Settings(crate::nav::SettingsSection::GitHub), window, cx);
            }
        }
    }

    /// The current layout.
    #[must_use]
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// The current route.
    #[must_use]
    pub fn route(&self) -> Route {
        self.history.current()
    }

    /// The services of the application.
    #[must_use]
    pub fn services(&self) -> &Arc<Services> {
        &self.services
    }

    /// Starts a new instance, which waits for this one to end, and quits
    /// (to restore a backup).
    pub fn restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        placement::save_state(window, &self.files.window);
        let launched = std::env::current_exe()
            .map_err(nexora_core::AppError::internal)
            .and_then(|exe| {
                let args = ["--after-pid".into(), std::process::id().to_string().into()];
                nexora_process::Runner::new().launch(&exe, &args, None)
            });
        match launched {
            Ok(()) => cx.quit(),
            Err(e) => {
                tracing::error!(error = %e, "restart failed");
                Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
            }
        }
    }

    /// The commands.
    #[must_use]
    pub fn commands(&self) -> &[Command] {
        &self.commands
    }

    /// The open dialog of the shell.
    pub(crate) fn overlay_kind(&self) -> Option<OverlayKind> {
        self.overlay.as_ref().map(|o| o.kind)
    }

    /// Puts the sidebar and the panels back to their first-start size and
    /// state (the changes are saved like any resize).
    pub fn reset_panels(&mut self, cx: &mut Context<Self>) {
        let first = Layout::default();
        for (state, saved) in [
            (&self.panels.sidebar, first.sidebar),
            (&self.panels.bottom, first.bottom),
            (&self.panels.right, first.right),
        ] {
            state.update(cx, |panel, cx| {
                panel.resize(saved.size, cx);
                panel.set_collapsed(saved.collapsed, cx);
            });
        }
    }

    /// Changes the layout and saves it.
    pub fn edit_layout(&mut self, change: impl FnOnce(&mut Layout), cx: &mut Context<Self>) {
        let before = self.layout.clone();
        change(&mut self.layout);
        if self.layout == before || self.is_apart() {
            return;
        }
        let (layout, path) = (self.layout.clone(), self.files.layout.clone());
        let workspaces = self.services.workspaces.clone();
        cx.background_spawn(async move {
            if let Err(e) = layout.save(&path) {
                tracing::warn!(error = %e, "layout not saved");
            }
            // The active workspace keeps it too, for the next switch back.
            if let Ok(json) = serde_json::to_string(&layout)
                && let Err(e) = workspaces.keep_layout(&workspaces.active_id(), &json)
            {
                tracing::warn!(error = %e, "workspace layout not kept");
            }
        })
        .detach();
        cx.notify();
    }

    /// Gives the look of the text to every editor.
    fn refresh_editors(&self, cx: &mut Context<Self>) {
        let look = editor_look(&self.settings);
        if cx.try_global::<EditorLook>() != Some(&look) {
            cx.set_global(look);
            cx.refresh_windows();
        }
    }

    fn refresh_theme(&mut self, appearance: Option<WindowAppearance>, cx: &mut Context<Self>) {
        let appearance = appearance.unwrap_or_else(|| {
            if cx.global::<Theme>().mode == nexora_ui::theme::Mode::Light {
                WindowAppearance::Light
            } else {
                WindowAppearance::Dark
            }
        });
        let theme = theme_from(&self.settings, appearance);
        let rescaled = nexora_ui::scale::set(scale_from(&self.settings));
        let backdrop = backdrop_from(&self.settings) != self.backdrop;
        if *cx.global::<Theme>() != theme {
            cx.set_global(theme);
            cx.refresh_windows();
        } else if rescaled || backdrop {
            cx.refresh_windows();
        }
    }

    /// An extension was turned on or off: its commands, its shortcuts and
    /// its page come or go.
    fn follow_extensions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commands = offered(&self.services.extensions, cx);
        let changed = keymap::read(&self.settings.string(definitions::SHORTCUTS));
        keymap::apply(&self.commands, &changed, cx);
        let route = self.history.current();
        if !self.is_apart() && !matches!(route, Route::Page(Page::Extensions) | Route::Settings(_)) {
            self.show_current(window, cx);
        }
        cx.notify();
    }

    /// Its window is not the main one.
    #[must_use]
    pub(crate) fn is_apart(&self) -> bool {
        self.scene != Scene::Main
    }

    /// The other window that shows `route`, if it is not this one.
    fn elsewhere(&self, route: Route, cx: &App) -> Option<gpui::WindowHandle<Self>> {
        let scene = windows::scene_of(route, cx);
        (scene != self.scene)
            .then(|| windows::handle_of(scene, cx))
            .flatten()
    }

    /// Opens `route` in the main area.
    pub fn navigate(&mut self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(other) = self.elsewhere(route, cx) {
            windows::act(other, cx, move |s, window, cx| s.navigate(route, window, cx));
            return;
        }
        if self.history.go(route) {
            self.show_current(window, cx);
        }
    }

    /// Shows the page the history moved to, unless another window has it.
    fn show_or_leave(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let route = self.history.current();
        let Some(other) = self.elsewhere(route, cx) else {
            self.show_current(window, cx);
            return;
        };
        if forward {
            self.history.back();
        } else {
            self.history.forward();
        }
        windows::act(other, cx, move |s, window, cx| s.navigate(route, window, cx));
    }

    /// Builds the page shown again, with what changed under it.
    pub(crate) fn redraw_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_current(window, cx);
    }

    /// On a page of terminals, what is typed goes to the one in front.
    fn focus_terminal(&self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        use crate::views::terminal::workspace::{Surface, workspace};
        let surface = match route {
            Route::Page(Page::Terminals) => Surface::Page,
            Route::Project(id, ProjectTab::Terminals) => Surface::Project(id),
            _ => return,
        };
        let workspace = workspace(&self.services, cx);
        window.defer(cx, move |window, cx| {
            workspace.update(cx, |w, cx| w.focus_front(surface, window, cx));
        });
    }

    fn show_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let route = self.history.current();
        self.view = crate::views::build(route, cx.entity().downgrade(), &self.services.clone(), window, cx);
        self.focus_terminal(route, window, cx);
        self.edit_layout(|l| l.route = route.path(), cx);
        self.load_project_title(cx);
        self.enter_project(cx);
        cx.notify();
    }

    /// Notes the project the window goes into: it comes first among the
    /// recent ones.
    fn enter_project(&mut self, cx: &mut Context<Self>) {
        let entered = match self.history.current() {
            Route::Project(id, _) => Some(id),
            _ => None,
        };
        if entered == self.entered {
            return;
        }
        self.entered = entered;
        if let Some(id) = entered {
            let projects = self.services.projects.clone();
            cx.background_spawn(async move {
                if let Err(e) = projects.opened(&id.to_string()) {
                    tracing::warn!(error = %e, "the project is not noted as opened");
                }
            })
            .detach();
        }
    }

    /// Goes back to the page shown before the projects.
    pub(crate) fn go_global(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let route = self.history.last_global();
        self.navigate(route, window, cx);
    }

    /// The title of the project shown, once read.
    pub(crate) fn project_title(&self) -> Option<gpui::SharedString> {
        match (self.history.current(), &self.project_title) {
            (Route::Project(id, _), Some((of, title))) if id == *of => Some(title.clone()),
            _ => None,
        }
    }

    fn load_project_title(&mut self, cx: &mut Context<Self>) {
        let Route::Project(id, _) = self.history.current() else {
            return;
        };
        let projects = self.services.projects.clone();
        let task = cx.background_spawn(async move { projects.repository().get(&id.to_string()) });
        cx.spawn(async move |this, cx| {
            if let Ok(project) = task.await {
                let _ = this.update(cx, |this, cx| {
                    this.project_title = Some((id, project.title().to_string().into()));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn refresh_projects(&self, cx: &mut Context<Self>) {
        if let Err(e) = self.services.discovery.start() {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
    }

    /// Runs a command.
    #[allow(clippy::too_many_lines, reason = "one arm per command")]
    pub fn run(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_apart() && for_main(action) {
            if let Some(main) = windows::handle_of(Scene::Main, cx) {
                windows::act(main, cx, move |s, window, cx| s.run(action, window, cx));
            }
            return;
        }
        match action {
            Action::GoToSymbol if self.shown_file(cx).is_none() => {
                Toasts::info(msg!("files-outline-noFile"), ToastOptions::default(), cx);
            }
            Action::GoToPlace(line, column) => {
                if let Some(files) = self.shown_file(cx) {
                    files.update(cx, |f, cx| f.go_to_place(line, column, window, cx));
                }
            }
            Action::Palette | Action::PaletteCommands | Action::GoToSymbol | Action::GoToName => {
                if self.overlay_kind() == Some(OverlayKind::Palette) {
                    self.close_overlay(window, cx);
                } else {
                    let scope = match action {
                        Action::PaletteCommands => crate::search::Scope::Commands,
                        Action::GoToSymbol | Action::GoToName => crate::search::Scope::Symbols,
                        _ => crate::search::Scope::All,
                    };
                    let mut saved = self.saved_commands();
                    saved.extend(self.workspace_commands(cx));
                    let commands = if saved.is_empty() {
                        self.commands.clone()
                    } else {
                        Rc::new(self.commands.iter().cloned().chain(saved).collect())
                    };
                    let (services, shown) = (self.services.clone(), self.shown_project());
                    let text = self.shown_file(cx).and_then(|f| f.read(cx).shown_text(cx));
                    let palette = cx.new(|cx| Palette::new(services, commands, shown, scope, window, cx));
                    if let Some((text, language)) = text {
                        palette.update(cx, |p, cx| p.read_symbols(text, language, cx));
                    }
                    self.show_overlay(OverlayKind::Palette, palette, window, cx);
                }
            }
            Action::ShortcutsHelp => {
                let commands = self.commands.clone();
                let help = cx.new(|cx| ShortcutsHelp::new(commands, window, cx));
                self.show_overlay(OverlayKind::Shortcuts, help, window, cx);
            }
            Action::CustomizeSidebar => {
                let shell = cx.entity().downgrade();
                let layout = self.layout.clone();
                let dialog = cx.new(|cx| CustomizeSidebar::new(shell, &layout, window, cx));
                self.show_overlay(OverlayKind::CustomizeSidebar, dialog, window, cx);
            }
            Action::Notifications => self
                .notifications
                .clone()
                .update(cx, |n, cx| n.toggle(window, cx)),
            Action::DoNotDisturb => self.toggle_do_not_disturb(cx),
            Action::ToggleSidebar | Action::ToggleBottom | Action::ToggleRight if self.is_apart() => {}
            Action::ToggleSidebar => self.panels.sidebar.update(cx, PanelState::toggle),
            Action::ToggleBottom => self.panels.bottom.update(cx, PanelState::toggle),
            Action::ToggleRight => self.panels.right.update(cx, PanelState::toggle),
            Action::Theme(theme) => {
                if let Err(e) = self
                    .settings
                    .set(&[(definitions::THEME, serde_json::json!(theme))])
                {
                    Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                }
            }
            Action::Zoom(zoom) => self.zoom(zoom, cx),
            Action::Go(route) => self.navigate(route, window, cx),
            Action::Terminal(command) => self.run_terminal(command, window, cx),
            Action::RunSaved(id) => self.run_saved(id, window, cx),
            Action::Workspaces => self.open_workspaces(true, window, cx),
            Action::SwitchWorkspace(id) => {
                let id = id.map_or_else(|| nexora_workspaces::ALL.to_string(), |id| id.to_string());
                self.switch_workspace(&id, window, cx);
            }
            Action::GoToProject => {
                if self.overlay_kind() == Some(OverlayKind::GoToProject) {
                    self.close_overlay(window, cx);
                } else {
                    let services = self.services.clone();
                    let dialog =
                        cx.new(|cx| crate::views::projects::go_to::GoToProject::new(services, window, cx));
                    self.show_overlay(OverlayKind::GoToProject, dialog, window, cx);
                }
            }
            Action::NewTask => {
                if self.overlay_kind() == Some(OverlayKind::NewTask) {
                    self.close_overlay(window, cx);
                } else {
                    let tasks = self.services.tasks.clone();
                    let dialog = cx.new(|cx| crate::views::tasks::quick::QuickAdd::new(tasks, window, cx));
                    self.show_overlay(OverlayKind::NewTask, dialog, window, cx);
                }
            }
            Action::NewNote => self.with_notes(crate::views::notes::NotesView::create, window, cx),
            Action::NewSnippet => self.with_snippets(SnippetsView::create, window, cx),
            Action::SnippetFromSelection => self.snippet_from_selection(window, cx),
            Action::ShowSnippet(id) => self.with_snippets(|v, cx| v.show(id.to_string(), cx), window, cx),
            Action::ShowTask(id) => self.show_tasks(Some(id.to_string()), window, cx),
            Action::Extension(key) => {
                self.navigate(Route::of(Page::Extensions), window, cx);
                let view = self.view.clone();
                if let Ok(view) = view.downcast::<crate::views::extensions::ExtensionsView>() {
                    view.update(cx, |v, cx| v.open_entry(key, window, cx));
                }
            }
            Action::ShowNote(id) => {
                self.navigate(Route::of(Page::Notes), window, cx);
                if let Ok(view) = self.view.clone().downcast::<crate::views::notes::NotesView>() {
                    view.update(cx, |v, cx| v.show(id.to_string(), cx));
                }
            }
            Action::TodayNote => self.with_notes(crate::views::notes::NotesView::today, window, cx),
            Action::RefreshProjects => self.refresh_projects(cx),
            Action::RebuildSearch => {
                let index = self.services.search.clone();
                let task = cx.background_spawn(async move { index.rebuild() });
                cx.spawn(async move |_, cx| {
                    let result = task.await;
                    cx.update(|cx| match result {
                        Ok(()) => {
                            Toasts::success(msg!("commands-search-rebuilt"), ToastOptions::default(), cx)
                        }
                        Err(e) => Toasts::error(Msg::error(&e), ToastOptions::default(), cx),
                    });
                })
                .detach();
            }
            Action::ScanFolder => Self::scan_folder(cx),
            Action::SwitchBranch => self.switch_branch(window, cx),
            Action::GoToFile => self.go_to_file(window, cx),
            Action::ProjectTerminal(id) => match self.services.terminal.project_dir(&id.to_string()) {
                Ok(Some(dir)) => self.open_terminal_in(dir, id.to_string(), window, cx),
                Ok(None) => {}
                Err(e) => {
                    Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                }
            },
            Action::Back => {
                if self.history.back() {
                    self.show_or_leave(false, window, cx);
                }
            }
            Action::Forward => {
                if self.history.forward() {
                    self.show_or_leave(true, window, cx);
                }
            }
        }
    }

    /// Turns "do not disturb" on or off, and says so.
    fn toggle_do_not_disturb(&self, cx: &mut Context<Self>) {
        let on = !self.settings.bool(definitions::DO_NOT_DISTURB);
        match self
            .settings
            .set(&[(definitions::DO_NOT_DISTURB, serde_json::json!(on))])
        {
            Ok(()) if on => Toasts::info(msg!("notifications-center-quietOn"), ToastOptions::default(), cx),
            Ok(()) => Toasts::info(msg!("notifications-center-quietOff"), ToastOptions::default(), cx),
            Err(e) => Toasts::error(Msg::error(&e), ToastOptions::default(), cx),
        };
    }

    /// Shows the confirmation of the GitHub links the views ask to open.
    fn watch_links(window: &mut Window, cx: &mut Context<Self>) {
        use crate::views::github::external::PendingLink;
        cx.set_global(PendingLink::default());
        cx.observe_global_in::<PendingLink>(window, |this, window, cx| {
            let Some(link) = PendingLink::take(cx) else {
                return;
            };
            if this.external.is_some() {
                return;
            }
            let mut spec = Confirmation::new(msg!("github-external-title"), msg!("github-external-open"));
            let url = link.url;
            spec.description = Some(link.about.into());
            spec.consequences = vec![Text::data(url.clone())];
            spec.danger = false;
            let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
            let done = cx.subscribe_in(
                &dialog,
                window,
                move |this, _, outcome: &ConfirmOutcome, _, cx| {
                    this.external = None;
                    if *outcome == ConfirmOutcome::Confirmed {
                        cx.open_url(&url);
                    }
                    cx.notify();
                },
            );
            this.external = Some((dialog, done));
            cx.notify();
        })
        .detach();
    }

    /// Reads the favorite projects, again when the catalogue changes; and
    /// follows the terminals for the status bar.
    fn watch_favorites(&mut self, cx: &mut Context<Self>) {
        observe_events(
            cx,
            &[
                crate::projects::CATALOGUE_CHANGED,
                crate::projects::PROJECT_OPENED,
            ],
            |this: &mut Self, _, cx| {
                this.load_favorites(cx);
            },
        );
        // The status bar counts the running terminals.
        observe_events(
            cx,
            &[
                nexora_terminal::SESSION_STARTED,
                nexora_terminal::SESSION_EXITED,
                nexora_terminal::SESSION_CLOSED,
            ],
            |_: &mut Self, _, cx| cx.notify(),
        );
        self.load_favorites(cx);
        self.enter_project(cx);
    }

    fn load_favorites(&mut self, cx: &mut Context<Self>) {
        self.load_project_title(cx);
        let projects = self.services.projects.clone();
        let task = cx.background_spawn(async move { projects.catalogue() });
        cx.spawn(async move |this, cx| {
            let Ok(catalogue) = task.await else { return };
            let pin = |p: &nexora_projects::Project| {
                Some(Pinned {
                    id: uuid::Uuid::parse_str(&p.id).ok()?,
                    title: p.title().to_string(),
                    language: p.language.clone(),
                })
            };
            let mut pinned: Vec<Pinned> = catalogue.iter().filter(|p| p.favorite).filter_map(pin).collect();
            let mut opened: Vec<_> = catalogue.iter().filter(|p| p.last_opened_at > 0).collect();
            opened.sort_by_key(|p| std::cmp::Reverse(p.last_opened_at));
            let recent: Vec<Pinned> = opened.into_iter().take(MAX_RECENT).filter_map(pin).collect();
            pinned.sort_by(|a, b| nexora_widgets::data::natural_cmp(&a.title, &b.title));
            pinned.truncate(MAX_PINNED);
            let _ = this.update(cx, |this, cx| {
                if this.favorites != pinned || this.recent != recent {
                    this.favorites = pinned;
                    this.recent = recent;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Opens the branch picker of the project shown, on its Git tab.
    fn switch_branch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Route::Project(id, tab) = self.history.current() else {
            Toasts::info(msg!("git-picker-noProject"), ToastOptions::default(), cx);
            return;
        };
        if tab != ProjectTab::Git {
            self.navigate(Route::Project(id, ProjectTab::Git), window, cx);
        }
        let git = self
            .view
            .clone()
            .downcast::<crate::views::projects::project::ProjectView>()
            .ok()
            .and_then(|v| v.read(cx).git_view());
        if let Some(git) = git {
            git.update(cx, |g, cx| g.open_branch_picker(window, cx));
        }
    }

    /// Opens a file of a project in its Files tab, the cursor at a line and
    /// a column (from 1) when given.
    pub(crate) fn open_in_files(
        &mut self,
        project: uuid::Uuid,
        path: &str,
        at: Option<(usize, usize)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let route = Route::Project(project, ProjectTab::Files);
        if let Some(other) = self.elsewhere(route, cx) {
            let path = path.to_string();
            windows::act(other, cx, move |s, window, cx| {
                s.open_in_files(project, &path, at, window, cx);
            });
            return;
        }
        self.navigate(route, window, cx);
        let files = self
            .view
            .clone()
            .downcast::<crate::views::projects::project::ProjectView>()
            .ok()
            .and_then(|v| v.read(cx).files_view());
        if let Some(files) = files {
            files.update(cx, |f, cx| f.open_file(path, at, window, cx));
        }
    }

    /// Opens the Git tab of a project, and acts there.
    fn with_git(
        &mut self,
        project: uuid::Uuid,
        act: impl FnOnce(&mut crate::views::git::GitView, &mut Window, &mut Context<crate::views::git::GitView>)
        + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let route = Route::Project(project, ProjectTab::Git);
        if let Some(other) = self.elsewhere(route, cx) {
            windows::act(other, cx, move |s, window, cx| s.navigate(route, window, cx));
            windows::act(other, cx, move |s, window, cx| s.in_git(act, window, cx));
            return;
        }
        self.navigate(route, window, cx);
        self.in_git(act, window, cx);
    }

    fn in_git(
        &mut self,
        act: impl FnOnce(&mut crate::views::git::GitView, &mut Window, &mut Context<crate::views::git::GitView>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let git = self
            .view
            .clone()
            .downcast::<crate::views::projects::project::ProjectView>()
            .ok()
            .and_then(|v| v.read(cx).git_view());
        if let Some(git) = git {
            git.update(cx, |g, cx| act(g, window, cx));
        }
    }

    /// Opens the files of the project shown, the cursor in their search.
    /// The files of the project shown, when one of them is edited.
    fn shown_file(&self, cx: &App) -> Option<Entity<crate::views::files::FilesView>> {
        let files = match self.history.current() {
            Route::Page(Page::Editor) => self.editor_page()?.read(cx).files_view()?,
            Route::Project(_, ProjectTab::Files) => self
                .view
                .clone()
                .downcast::<crate::views::projects::project::ProjectView>()
                .ok()?
                .read(cx)
                .files_view()?,
            _ => return None,
        };
        files.read(cx).shown_text(cx)?;
        Some(files)
    }

    /// The page *Editor*, when it is shown.
    fn editor_page(&self) -> Option<Entity<crate::views::editor_page::EditorPage>> {
        self.view.clone().downcast().ok()
    }

    /// Opens files and folders of the computer, one after the other: in the
    /// project that holds them, else in the page *Editor*.
    pub(crate) fn open_paths(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let files = self.services.files.clone();
        let task = cx.background_spawn(async move {
            paths
                .iter()
                .map(|path| files.place(path))
                .collect::<Vec<Result<crate::files::Place, nexora_core::AppError>>>()
        });
        cx.spawn_in(window, async move |this, cx| {
            let places = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                for place in places {
                    match place {
                        Ok(place) => this.open_place(place, window, cx),
                        Err(e) => {
                            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                        }
                    }
                }
            });
        })
        .detach();
    }

    fn open_place(&mut self, place: crate::files::Place, window: &mut Window, cx: &mut Context<Self>) {
        use crate::files::Place;
        match place {
            Place::Project(id, file) => {
                let Ok(project) = uuid::Uuid::parse_str(&id) else {
                    return;
                };
                match file {
                    Some(file) => self.open_in_files(project, &file, None, window, cx),
                    None => self.navigate(Route::Project(project, ProjectTab::Files), window, cx),
                }
            }
            Place::Folder(id, file) => {
                self.navigate(Route::Page(Page::Editor), window, cx);
                if let Some(page) = self.editor_page() {
                    page.update(cx, |p, cx| p.show(&id, file.as_deref(), window, cx));
                }
            }
        }
    }

    fn go_to_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(files) = self.editor_page().and_then(|p| p.read(cx).files_view()) {
            files.update(cx, |f, cx| f.focus_search(window, cx));
            return;
        }
        let Route::Project(id, tab) = self.history.current() else {
            Toasts::info(msg!("files-noProject"), ToastOptions::default(), cx);
            return;
        };
        if tab != ProjectTab::Files {
            self.navigate(Route::Project(id, ProjectTab::Files), window, cx);
        }
        let files = self
            .view
            .clone()
            .downcast::<crate::views::projects::project::ProjectView>()
            .ok()
            .and_then(|v| v.read(cx).files_view());
        if let Some(files) = files {
            files.update(cx, |f, cx| f.focus_search(window, cx));
        }
    }

    /// Opens the workflow runs of a project in the GitHub section.
    fn show_actions(&mut self, project: String, window: &mut Window, cx: &mut Context<Self>) {
        self.with_github(
            move |p, window, cx| p.show_actions(project, window, cx),
            window,
            cx,
        );
    }

    /// Opens a pull request, an issue… of a project in the GitHub section.
    pub(crate) fn show_subject(
        &mut self,
        subject: &crate::views::github::notifications::OpenSubject,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let subject = subject.clone();
        self.with_github(
            move |p, window, cx| p.show_subject(&subject, window, cx),
            window,
            cx,
        );
    }

    /// Opens the pull requests of the account in the GitHub section.
    pub(crate) fn show_my_pulls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_github(crate::views::github::page::GitHubPage::show_my_pulls, window, cx);
    }

    /// Opens the GitHub section, and acts there.
    fn with_github(
        &mut self,
        act: impl FnOnce(
            &mut crate::views::github::page::GitHubPage,
            &mut Window,
            &mut Context<crate::views::github::page::GitHubPage>,
        ) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let route = Route::of(Page::GitHub);
        if let Some(other) = self.elsewhere(route, cx) {
            windows::act(other, cx, move |s, window, cx| s.navigate(route, window, cx));
            windows::act(other, cx, move |s, window, cx| s.in_github(act, window, cx));
            return;
        }
        self.navigate(route, window, cx);
        self.in_github(act, window, cx);
    }

    fn in_github(
        &mut self,
        act: impl FnOnce(
            &mut crate::views::github::page::GitHubPage,
            &mut Window,
            &mut Context<crate::views::github::page::GitHubPage>,
        ),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Ok(page) = self
            .view
            .clone()
            .downcast::<crate::views::github::page::GitHubPage>()
        {
            page.update(cx, |p, cx| act(p, window, cx));
        }
    }

    /// Opens the notes, and acts there.
    fn with_notes(
        &mut self,
        act: fn(&mut crate::views::notes::NotesView, &mut Context<crate::views::notes::NotesView>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.navigate(Route::of(Page::Notes), window, cx);
        if let Ok(view) = self.view.clone().downcast::<crate::views::notes::NotesView>() {
            view.update(cx, act);
        }
    }

    /// Opens the snippets, and acts there.
    fn with_snippets(
        &mut self,
        act: impl FnOnce(&mut SnippetsView, &mut Context<SnippetsView>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.navigate(Route::of(Page::Snippets), window, cx);
        if let Ok(view) = self.view.clone().downcast::<SnippetsView>() {
            view.update(cx, act);
        }
    }

    /// Opens the form of a new snippet on the text selected last, for the
    /// project shown.
    fn snippet_from_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selected) = nexora_ui::selection::last(cx) else {
            Toasts::info(msg!("snippets-noSelection"), ToastOptions::default(), cx);
            return;
        };
        let draft = nexora_snippets::Draft {
            language: nexora_snippets::language::known(&selected.language)
                .unwrap_or_default()
                .to_string(),
            code: selected.text,
            project_id: match self.history.current() {
                Route::Project(id, _) => Some(id.to_string()),
                _ => None,
            },
            ..nexora_snippets::Draft::default()
        };
        self.with_snippets(|v, cx| v.create_from(draft, cx), window, cx);
    }

    /// Asks for the variables of a snippet, then copies it.
    fn fill_snippet(
        &mut self,
        snippet: nexora_snippets::Snippet,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_overlay(window, cx);
        let snippets = self.services.snippets.clone();
        let dialog =
            cx.new(|cx| crate::views::snippets::fill::FillDialog::new(snippets, snippet, window, cx));
        self.show_overlay(OverlayKind::FillSnippet, dialog, window, cx);
    }

    /// Opens the tasks, and one of them.
    fn show_tasks(&mut self, task: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate(Route::of(Page::Tasks), window, cx);
        if let Some(task) = task
            && let Ok(view) = self.view.clone().downcast::<crate::views::tasks::TasksView>()
        {
            view.update(cx, |v, cx| v.show(task, cx));
        }
    }

    /// Opens the Terminals tab of a project and runs one of its saved
    /// commands there, after the consent.
    pub(crate) fn run_saved_command(
        &mut self,
        project: uuid::Uuid,
        command: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let route = Route::Project(project, ProjectTab::Terminals);
        if let Some(other) = self.elsewhere(route, cx) {
            windows::act(other, cx, move |s, window, cx| {
                s.run_saved_command(project, command, window, cx);
            });
            return;
        }
        self.navigate(route, window, cx);
        let terminals = self
            .view
            .clone()
            .downcast::<crate::views::projects::project::ProjectView>()
            .ok()
            .and_then(|v| v.read(cx).terminals_view());
        if let Some(terminals) = terminals {
            terminals.update(cx, |t, cx| {
                t.run(Runnable::Saved(command), window, cx);
            });
        }
    }

    /// Asks for a folder or a drive, then searches it for projects.
    fn scan_folder(cx: &mut Context<Self>) {
        let prompt = msg!("commands-projects-scanFolderDialog");
        crate::views::projects::actions::choose_folder(&prompt, cx, |this: &mut Self, path, cx| {
            let discovery = this.services.discovery.clone();
            let task = cx.background_spawn(async move { discovery.scan_folder(&path) });
            cx.spawn(async move |_, cx| {
                if let Err(e) = task.await {
                    cx.update(|cx| Toasts::error(Msg::error(&e), ToastOptions::default(), cx));
                }
            })
            .detach();
        });
    }

    /// Where the terminals of this window are shown; opened when needed.
    /// `None`: another window has them.
    fn terminals_here(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<Entity<TerminalArea>> {
        if let Scene::Terminals(_) = self.scene {
            return self.view.clone().downcast::<TerminalArea>().ok();
        }
        let workspace = crate::views::terminal::workspace::workspace(&self.services, cx);
        let owner = workspace.read(cx).owner_area();
        let here = window.window_handle().window_id();
        if let Some(area) = owner.clone().filter(|a| a.read(cx).window() == here)
            && area != self.terminal_panel
        {
            return Some(area);
        }
        if self.is_apart() {
            return None;
        }
        if owner.is_some() {
            self.terminal_panel.update(cx, TerminalArea::claim);
        }
        if self.panels.bottom.read(cx).is_collapsed() {
            self.panels.bottom.update(cx, |p, cx| p.set_collapsed(false, cx));
        }
        Some(self.terminal_panel.clone())
    }

    /// Runs `act` in the main window.
    fn in_main(
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if let Some(main) = windows::handle_of(Scene::Main, cx) {
            windows::act(main, cx, act);
        }
    }

    /// Runs a terminal command in the place that shows the terminals; the
    /// bottom panel opens when it is that place.
    fn run_terminal(&mut self, command: TerminalCommand, window: &mut Window, cx: &mut Context<Self>) {
        match self.terminals_here(window, cx) {
            Some(area) => area.update(cx, |a, cx| a.run(command, window, cx)),
            None => Self::in_main(cx, move |s, window, cx| s.run_terminal(command, window, cx)),
        }
    }

    /// The project shown; empty: none.
    fn shown_project(&self) -> String {
        match self.history.current() {
            Route::Project(id, _) => id.to_string(),
            _ => String::new(),
        }
    }

    /// The user is there: the time spent on the project shown, or on the
    /// one of the terminal used, goes on. Only when they asked for it.
    fn keep_time(&self, cx: &mut Context<Self>) {
        let stats = &self.services.stats;
        if !stats.wants(crate::stats::Topic::Time) {
            return;
        }
        let project = match self.history.current() {
            Route::Page(Page::Terminals) => {
                let surface = crate::views::terminal::workspace::Surface::Page;
                let workspace = crate::views::terminal::workspace::workspace(&self.services, cx);
                let session = workspace.read(cx).active_tab(surface).map(|t| t.active.clone());
                session
                    .and_then(|id| self.services.terminals.get(&id).ok())
                    .map_or_else(String::new, |s| s.origin.project_id.clone())
            }
            _ => self.shown_project(),
        };
        if stats.touched(&project) {
            let stats = stats.clone();
            cx.background_spawn(async move {
                if let Err(e) = stats.keep_time(&project) {
                    tracing::debug!(error = %e, "time not kept");
                }
            })
            .detach();
        }
    }

    /// The saved commands of the project shown (and the global ones), for
    /// the palette.
    fn saved_commands(&self) -> Vec<Command> {
        self.services
            .terminal
            .store()
            .commands(&self.shown_project())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|c| {
                uuid::Uuid::parse_str(&c.id)
                    .ok()
                    .map(|id| Command::run_saved(id, &c.name))
            })
            .collect()
    }

    /// Runs a saved command where the terminals are shown, after asking
    /// when it is not approved.
    fn run_saved(&mut self, id: uuid::Uuid, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.shown_project();
        self.run_command(Runnable::Saved(id.to_string()), project, window, cx);
    }

    /// Runs a command of `project` where the terminals are shown, after
    /// asking when it is not approved.
    fn run_command(&mut self, what: Runnable, project: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(area) = self.terminals_here(window, cx) else {
            Self::in_main(cx, move |s, window, cx| s.run_command(what, project, window, cx));
            return;
        };
        let workspace = crate::views::terminal::workspace::workspace(&self.services, cx);
        let surface = area.read(cx).surface();
        workspace.update(cx, |w, cx| w.ask_run(surface, what, project, window, cx));
    }

    /// Opens a terminal in a project folder, where the terminals are shown.
    pub fn open_terminal_in(
        &mut self,
        dir: PathBuf,
        project_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(area) = self.terminals_here(window, cx) else {
            Self::in_main(cx, move |s, window, cx| {
                s.open_terminal_in(dir, project_id, window, cx);
            });
            return;
        };
        let workspace = crate::views::terminal::workspace::workspace(&self.services, cx);
        let surface = area.read(cx).surface();
        workspace.update(cx, |w, cx| w.open_in(surface, dir, project_id, window, cx));
    }

    /// Shows a terminal session where the terminals are shown (the bottom
    /// panel, opened if needed) and gives it the focus.
    pub(crate) fn show_terminal(&mut self, session: &str, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = crate::views::terminal::workspace::workspace(&self.services, cx);
        let apart = workspace.read(cx).tab_of(session).and_then(|t| t.window);
        if let Some(id) = apart
            && self.scene != Scene::Terminals(id)
        {
            windows::show_session(id, session.to_string(), cx);
            return;
        }
        if self.terminals_here(window, cx).is_none() {
            let session = session.to_string();
            Self::in_main(cx, move |s, window, cx| s.show_terminal(&session, window, cx));
            return;
        }
        workspace.update(cx, |w, cx| w.focus(session, window, cx));
    }

    /// Asks before quitting while `busy` terminals run a program;
    /// once confirmed the window closes.
    /// Closes the window without asking (the update installer waits for
    /// NEXORA to end, then starts it again).
    pub(crate) fn quit_for_update(&mut self, window: &mut Window, _: &mut Context<Self>) {
        self.quit.confirmed = true;
        placement::save_state(window, &self.files.window);
        window.remove_window();
    }

    /// Asks before quitting with `busy` terminals running and `unsaved`
    /// files changed.
    fn ask_quit(
        &mut self,
        (busy, unsaved): (usize, usize),
        state_file: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.quit.dialog.is_some() {
            return;
        }
        let mut spec = Confirmation::new(msg!("terminal-close-appTitle"), msg!("terminal-close-quit"));
        if busy > 0 {
            spec.consequences
                .push(msg!("terminal-close-appBusy", count = busy).into());
        }
        if unsaved > 0 {
            spec.consequences
                .push(msg!("files-quitUnsaved", count = unsaved).into());
        }
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let done = cx.subscribe_in(
            &dialog,
            window,
            move |this, _, outcome: &ConfirmOutcome, window, cx| {
                this.quit.dialog = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    this.quit.confirmed = true;
                    placement::save_state(window, &state_file);
                    window.remove_window();
                }
                cx.notify();
            },
        );
        self.quit.dialog = Some((dialog, done));
        cx.notify();
    }

    fn show_overlay<V>(
        &mut self,
        kind: OverlayKind,
        view: Entity<V>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) where
        V: Render + gpui::EventEmitter<DialogDone>,
    {
        let done = cx.subscribe_in(&view, window, |this, _, done: &DialogDone, window, cx| {
            this.overlay = None;
            if let Some(action) = done.0 {
                this.run(action, window, cx);
            }
            cx.notify();
        });
        self.overlay = Some(Overlay {
            kind,
            view: view.into(),
            _done: done,
        });
        cx.notify();
    }

    fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.take().is_some() {
            nexora_widgets::dialog::close(window, cx);
            cx.notify();
        }
    }

    /// Opens the menu of a sidebar entry at `position`.
    pub(crate) fn open_nav_menu(
        &mut self,
        page: Page,
        position: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let label = nexora_ui::i18n::t(&page.label(), cx).to_string();
        let entries = vec![
            MenuEntry::Item(
                MenuItem::new("hide", msg!("shell-sidebar-hide", item = label))
                    .icon(IconName::EyeOff)
                    .disabled(page.locked()),
            ),
            MenuEntry::Separator,
            MenuEntry::Item(
                MenuItem::new("customize", msg!("shell-sidebar-customize")).icon(IconName::SlidersHorizontal),
            ),
        ];
        self.nav_menu_page = Some(page);
        self.nav_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(position, window, cx);
        });
    }

    fn on_nav_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match (chosen.0.as_ref(), self.nav_menu_page) {
            ("hide", Some(page)) => self.edit_layout(|l| l.set_hidden(page, true), cx),
            ("customize", _) => self.run(Action::CustomizeSidebar, window, cx),
            _ => {}
        }
    }

    fn action_of(&self, id: &str) -> Option<Action> {
        self.commands.iter().find(|c| c.id == id).map(|c| c.action)
    }

    /// Sets the interface scale one step up or down, or back to 100 %; the
    /// settings change rescales every window.
    fn zoom(&mut self, zoom: Zoom, cx: &mut Context<Self>) {
        let percent = zoom.apply(self.settings.int(definitions::SCALE));
        if percent == self.settings.int(definitions::SCALE) {
            return;
        }
        if let Err(e) = self
            .settings
            .set(&[(definitions::SCALE, serde_json::json!(percent))])
        {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_time(cx);
        // A shortcut is being typed in the settings: every key goes there.
        if let Some(listener) = cx.try_global::<keymap::Capture>().and_then(|c| c.0.clone()) {
            cx.stop_propagation();
            let press = KeyPress::from_keystroke(&event.keystroke);
            // The settings may read the shell.
            window.defer(cx, move |window, cx| listener(&press, window, cx));
            return;
        }
        // Ctrl with +, - or 0 zooms everywhere, even in a terminal or a
        // dialog. Read from the typed character: the registry matches
        // physical keys, and `-` is on the 6 key of an AZERTY keyboard.
        if let Some(zoom) = Zoom::of_keystroke(&event.keystroke) {
            cx.stop_propagation();
            self.zoom(zoom, cx);
            return;
        }
        // An editor uses some keys itself (Ctrl+B, Tab in a list).
        if nexora_ui::text_input::field_takes(&event.keystroke, window, cx) {
            return;
        }
        let in_dialog = cx.try_global::<Modals>().is_some_and(Modals::any_open);
        // Tab moves the focus, and stays inside an open dialog; a terminal
        // types it, and keeps its keys except the shortcuts of the window.
        let in_terminal = !in_dialog && crate::views::terminal::terminal_focused(window, cx);
        let m = event.keystroke.modifiers;
        if event.keystroke.key == "tab" && !m.control && !m.alt && !in_terminal {
            layers::move_focus(!m.shift, window, cx);
            cx.stop_propagation();
            return;
        }
        let scopes: &[Scope] = if in_dialog {
            &[Scope::Dialog]
        } else if in_terminal {
            &[Scope::Global, Scope::View, Scope::Terminal]
        } else {
            &[Scope::Global, Scope::View]
        };
        let in_field = nexora_ui::text_input::text_field_focused(window, cx);
        let press = KeyPress::from_keystroke(&event.keystroke);
        let now = std::time::Instant::now();
        let outcome = cx.try_global::<AppShortcuts>().is_some().then(|| {
            cx.global_mut::<AppShortcuts>()
                .0
                .handle(&press, scopes, in_field, now)
        });
        match outcome {
            Some(Outcome::Run(id)) => {
                tracing::debug!(shortcut = %id, "shortcut");
                cx.stop_propagation();
                self.chord_timer = None;
                if let Some(action) = self.action_of(&id) {
                    self.run(action, window, cx);
                }
                cx.notify();
            }
            Some(Outcome::Pending) => {
                cx.stop_propagation();
                self.wait_for_chord(window, cx);
                cx.notify();
            }
            Some(o) if o.consumed() => {
                cx.stop_propagation();
                self.chord_timer = None;
                cx.notify();
            }
            _ => {}
        }
    }

    /// A chord was started: after the delay, it ends (running the shortcut
    /// it already completes, if any).
    fn wait_for_chord(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chord_timer = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(CHORD_TIMEOUT).await;
            let _ = this.update_in(cx, |this, window, cx| {
                let now = std::time::Instant::now();
                let id = cx.global_mut::<AppShortcuts>().0.timeout(now);
                if let Some(action) = id.and_then(|id| this.action_of(&id)) {
                    this.run(action, window, cx);
                }
                cx.notify();
            });
        }));
    }
}

/// The page shown at startup (`general.startPage`).
fn start_route(settings: &Registry, layout: &Layout) -> Route {
    match settings.string(definitions::START_PAGE).as_str() {
        "dashboard" => Route::of(Page::Dashboard),
        "projects" => Route::of(Page::Projects),
        _ => layout.route(),
    }
}

/// Shows a notification as a toast, with a button that opens what it is
/// about.
fn toast(n: &crate::notifications::Notification, cx: &mut App) {
    use crate::notifications::Severity;
    if !n.toast {
        return;
    }
    let action = n.draft.target.clone().map(|target| {
        let label = target.label();
        let run: nexora_widgets::toast::ToastRun = Rc::new(move |_, cx| {
            let target = target.clone();
            // The toast may be in another window than its shell.
            if let Some(main) = windows::handle_of(Scene::Main, cx) {
                windows::act(main, cx, move |shell, window, cx| {
                    shell.open_target(target, window, cx);
                });
            }
        });
        ToastAction {
            label: label.into(),
            run,
        }
    });
    let options = ToastOptions {
        description: n.draft.description.clone().map(Into::into),
        action,
        persistent: Some(n.draft.persistent),
    };
    match n.draft.severity {
        Severity::Success => Toasts::success(n.title(), options, cx),
        Severity::Error => Toasts::error(n.title(), options, cx),
        Severity::Info | Severity::Warning => Toasts::info(n.title(), options, cx),
    };
}

/// The notifications of Windows, and where their clicks go.
struct SystemToasts {
    toasts: nexora_platform::toast::Toasts,
    clicked: futures::channel::mpsc::UnboundedSender<Option<crate::notifications::Target>>,
}

impl Drop for SystemToasts {
    fn drop(&mut self) {
        if let Err(e) = self.toasts.clear() {
            tracing::debug!(error = %e, "notifications of Windows not removed");
        }
    }
}

impl SystemToasts {
    /// Those of this run, if Windows shows them. A click brings the window
    /// to the front, on what the notification is about.
    fn new(services: &Services, window: &mut Window, cx: &mut Context<Shell>) -> Option<Self> {
        use futures::StreamExt;
        let toasts = crate::startup::system_toasts(&services.paths)?;
        let (clicked, mut clicks) = futures::channel::mpsc::unbounded();
        cx.spawn_in(window, async move |shell, cx| {
            while let Some(target) = clicks.next().await {
                let _ = shell.update_in(cx, |shell, window, cx| {
                    window.activate_window();
                    if let Some(target) = target {
                        shell.open_target(target, window, cx);
                    }
                });
            }
        })
        .detach();
        Some(Self { toasts, clicked })
    }

    fn show(&self, n: &crate::notifications::Notification, cx: &App) {
        let title = nexora_ui::i18n::t(&n.title(), cx);
        let body = n
            .draft
            .description
            .as_ref()
            .map_or_default(|d| nexora_ui::i18n::t(d, cx));
        let (clicked, target) = (self.clicked.clone(), n.draft.target.clone());
        let shown = self.toasts.show(&title, &body, move || {
            let _ = clicked.unbounded_send(target.clone());
        });
        if let Err(e) = shown {
            tracing::warn!(error = %e, "notification of Windows not shown");
        }
    }
}

/// Says whether the update started before this run installed.
fn announce_update(services: &Services, cx: &mut App) {
    match services.updates.finished_update() {
        Some(Ok(version)) => {
            Toasts::success(
                msg!("shell-update-done", version = version),
                ToastOptions::default(),
                cx,
            );
        }
        Some(Err(e)) => {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
        None => {}
    }
}

/// The terminals still open (closing NEXORA stops what runs in them).
pub(crate) fn open_terminals(services: &Services) -> usize {
    services
        .terminals
        .list()
        .iter()
        .filter(|s| s.exit_code().is_none())
        .count()
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        window.set_rem_size(nexora_ui::scale::rem_size());
        let backdrop = backdrop_from(&self.settings);
        if backdrop != self.backdrop {
            window.set_background_appearance(backdrop);
            self.backdrop = backdrop;
        }
        // Under Mica the window background lets the backdrop show through.
        let background: gpui::Hsla = if backdrop == WindowBackgroundAppearance::Opaque {
            theme.palette.bg.into()
        } else {
            theme.palette.bg.alpha(0.78).into()
        };
        let apart = self.is_apart();
        let overlay = self.overlay.as_ref().map(|o| o.view.clone());
        let quit = self.quit.dialog.as_ref().map(|(d, _)| d.clone());
        let external = self.external.as_ref().map(|(d, _)| d.clone());
        let naming = self.workspace_naming.as_ref().map(|(d, _)| d.clone());
        let confirm = self.workspace_confirm.as_ref().map(|(d, _)| d.clone());
        let rules = self.workspace_rules.as_ref().map(|(d, _)| d.clone());
        div()
            .id("shell")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::on_key))
            .on_mouse_move(cx.listener(|this, _, _, cx| this.keep_time(cx)))
            .size_full()
            .flex()
            .flex_col()
            .bg(background)
            .text_color(theme.palette.text)
            .font(nexora_ui::fonts::sans())
            .text_size(text_px(nexora_ui::theme::text::SM.size))
            .map(|d| {
                if apart {
                    d.child(div().flex_1().min_h_0().child(self.content(window, cx)))
                } else {
                    d.child(self.topbar(window, cx))
                        .child(div().flex_1().min_h_0().child(self.workspace(window, cx)))
                        .child(self.status_bar(cx))
                }
            })
            .child(self.nav_menu.clone())
            .when_some(overlay, ParentElement::child)
            .when_some(quit, ParentElement::child)
            .when_some(external, ParentElement::child)
            .when_some(naming, ParentElement::child)
            .when_some(confirm, ParentElement::child)
            .when_some(rules, ParentElement::child)
            .when(!apart || window.is_window_active(), |d| {
                d.child(self.toaster.clone())
            })
    }
}

/// Whether a window apart leaves `action` to the main window.
fn for_main(action: Action) -> bool {
    matches!(
        action,
        Action::Notifications
            | Action::Workspaces
            | Action::SwitchWorkspace(_)
            | Action::CustomizeSidebar
            | Action::NewNote
            | Action::NewSnippet
            | Action::SnippetFromSelection
            | Action::ShowSnippet(_)
            | Action::ShowTask(_)
            | Action::ShowNote(_)
            | Action::TodayNote
            | Action::Extension(_)
    )
}

/// The shell of `window`; the main one for a window without.
fn shell_of(window: &Window, cx: &App) -> Option<Entity<Shell>> {
    window
        .root::<Shell>()
        .flatten()
        .or_else(|| cx.try_global::<ShellRef>().and_then(|s| s.0.upgrade()))
}

/// The main shell, for the views that have no handle on it.
pub(crate) struct ShellRef(gpui::WeakEntity<Shell>);

impl gpui::Global for ShellRef {}

/// Opens the Git tab of a project, from anywhere: once the view asking is
/// done.
pub(crate) fn open_git_of(project: &str, window: &mut Window, cx: &mut App) {
    let (Ok(project), Some(shell)) = (uuid::Uuid::parse_str(project), shell_of(window, cx)) else {
        return;
    };
    window.defer(cx, move |window, cx| {
        shell.update(cx, |s, cx| {
            s.navigate(Route::Project(project, ProjectTab::Git), window, cx);
        });
    });
}

/// Opens files and folders of the computer, from anywhere: once the view
/// asking is done.
pub(crate) fn open_paths(paths: Vec<PathBuf>, window: &mut Window, cx: &mut App) {
    let Some(shell) = shell_of(window, cx) else {
        return;
    };
    window.defer(cx, move |window, cx| {
        shell.update(cx, |s, cx| s.open_paths(paths, window, cx));
    });
}

/// Opens a file of a project in its Files tab, from anywhere: once the view
/// asking is done.
pub(crate) fn open_in_files(
    project: &str,
    path: String,
    at: Option<(usize, usize)>,
    window: &mut Window,
    cx: &mut App,
) {
    let Ok(project) = uuid::Uuid::parse_str(project) else {
        return;
    };
    let Some(shell) = shell_of(window, cx) else {
        return;
    };
    window.defer(cx, move |window, cx| {
        shell.update(cx, |s, cx| s.open_in_files(project, &path, at, window, cx));
    });
}

/// Opens a file, a commit or a branch found by the palette, once the
/// palette is closed.
pub(crate) fn open_found(found: &crate::deep::Found, window: &mut Window, cx: &mut App) {
    use crate::deep::Target;
    let target = found.target.clone();
    match &target {
        Target::File(path) => {
            open_in_files(&found.place.id, path.clone(), None, window, cx);
            return;
        }
        Target::Name(path, line, column) => {
            open_in_files(&found.place.id, path.clone(), Some((*line, *column)), window, cx);
            return;
        }
        Target::Tool(_) => {
            run_action(Action::Go(Route::of(Page::Environments)), window, cx);
            return;
        }
        Target::Pull(number, url) | Target::Issue(number, url) => {
            // Not on this computer: on GitHub.
            if found.place.id.is_empty() {
                crate::views::github::external::open(url, cx);
                return;
            }
            let subject = if matches!(target, Target::Pull(..)) {
                nexora_github::Subjects::Pull(*number)
            } else {
                nexora_github::Subjects::Issue(*number)
            };
            let subject = crate::views::github::notifications::OpenSubject(found.place.id.clone(), subject);
            let Some(shell) = shell_of(window, cx) else {
                return;
            };
            window.defer(cx, move |window, cx| {
                shell.update(cx, |s, cx| s.show_subject(&subject, window, cx));
            });
            return;
        }
        Target::Commit(_) | Target::Branch(_) => {}
    }
    open_in_git(&found.place.id, target, window, cx);
}

/// Shows a commit or a branch in the Git tab of a project.
pub(crate) fn open_in_git(project: &str, target: crate::deep::Target, window: &mut Window, cx: &mut App) {
    use crate::deep::Target;
    let Ok(project) = uuid::Uuid::parse_str(project) else {
        return;
    };
    let Some(shell) = shell_of(window, cx) else {
        return;
    };
    window.defer(cx, move |window, cx| {
        shell.update(cx, |s, cx| {
            s.with_git(
                project,
                move |git, window, cx| match &target {
                    Target::Commit(hash) => git.show_commit(hash, window, cx),
                    Target::Branch(name) => git.show_branch(name, window, cx),
                    _ => {}
                },
                window,
                cx,
            );
        });
    });
}

/// Opens what a task is linked to.
pub(crate) fn open_link(link: &nexora_tasks::Link, window: &mut Window, cx: &mut App) {
    use crate::deep::{Found, Place, Target};
    use nexora_tasks::LinkKind;
    let number = nexora_tasks::links::number_of(&link.reference).unwrap_or_default();
    let target = match link.kind {
        LinkKind::Note => {
            if let Ok(id) = uuid::Uuid::parse_str(&link.reference) {
                run_action(Action::ShowNote(id), window, cx);
            }
            return;
        }
        LinkKind::Commit if link.project_id.is_none() => {
            Toasts::error(msg!("tasks-linkNoProject"), ToastOptions::default(), cx);
            return;
        }
        LinkKind::Commit => Target::Commit(link.reference.clone()),
        LinkKind::Issue => Target::Issue(number, link.reference.clone()),
        LinkKind::Pull => Target::Pull(number, link.reference.clone()),
    };
    let found = Found {
        place: Place {
            id: link.project_id.clone().unwrap_or_default(),
            title: String::new(),
        },
        target,
        title: link.title.clone(),
        detail: String::new(),
        at: 0,
    };
    open_found(&found, window, cx);
}

/// Creates the task about something, unless one is linked to it, and offers
/// to show it.
pub(crate) fn task_about(link: nexora_tasks::Link, cx: &mut App) {
    let Some(shell) = cx.try_global::<ShellRef>().and_then(|s| s.0.upgrade()) else {
        return;
    };
    let tasks = shell.read(cx).services.tasks.clone();
    let task = cx.background_spawn(async move { tasks.about(&link) });
    cx.spawn(async move |cx| {
        let result = task.await;
        cx.update(|cx| match result {
            Ok((id, created)) => {
                let action = uuid::Uuid::parse_str(&id).ok().map(|id| ToastAction {
                    label: msg!("tasks-showTask").into(),
                    run: Rc::new(move |window, cx| run_action(Action::ShowTask(id), window, cx)),
                });
                let options = ToastOptions {
                    action,
                    ..ToastOptions::default()
                };
                if created {
                    Toasts::success(msg!("tasks-created"), options, cx);
                } else {
                    Toasts::info(msg!("tasks-alreadyLinked"), options, cx);
                }
            }
            Err(e) => crate::views::tasks::detail::failed(&e, cx),
        });
    })
    .detach();
}

/// Runs a command, once the view asking is done.
pub(crate) fn run_action(action: Action, window: &mut Window, cx: &mut App) {
    let Some(shell) = shell_of(window, cx) else {
        return;
    };
    window.defer(cx, move |window, cx| {
        shell.update(cx, |s, cx| s.run(action, window, cx));
    });
}

/// Asks for the variables of a snippet, once the view asking is done.
pub(crate) fn fill_snippet(snippet: nexora_snippets::Snippet, window: &mut Window, cx: &mut App) {
    let Some(shell) = shell_of(window, cx) else {
        return;
    };
    window.defer(cx, move |window, cx| {
        shell.update(cx, |s, cx| s.fill_snippet(snippet, window, cx));
    });
}

/// Opens a terminal of NEXORA in the folder `dir` of `project`.
pub(crate) fn open_terminal_at(project: &str, dir: PathBuf, window: &mut Window, cx: &mut App) {
    let Some(shell) = shell_of(window, cx) else {
        return;
    };
    let project = project.to_string();
    window.defer(cx, move |window, cx| {
        shell.update(cx, |s, cx| s.open_terminal_in(dir, project, window, cx));
    });
}

/// Runs a command of `project` in a terminal of NEXORA, after asking when
/// it is not approved.
pub(crate) fn run_in_terminal(project: &str, what: Runnable, window: &mut Window, cx: &mut App) {
    let Some(shell) = shell_of(window, cx) else {
        return;
    };
    let project = project.to_string();
    window.defer(cx, move |window, cx| {
        shell.update(cx, |s, cx| s.run_command(what, project, window, cx));
    });
}
