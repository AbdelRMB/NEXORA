//! The terminals of the window: their tabs and panes, shared by the
//! places that show them (bottom panel, Terminals view, project tab). Only
//! one place shows them at a time.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{App, AppContext, Context, Entity, Focusable, Global, Subscription, WeakEntity, Window};
use nexora_core::AppError;
use nexora_i18n::{Msg, msg};
use nexora_settings::definitions as keys;
use nexora_terminal::store::SavedSession;
use nexora_terminal::{Options, Session};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::toast::{ToastOptions, Toasts};

use super::consent::{Consent, ConsentDialog, ConsentSpec};
use super::layout::{self, SavedLayout, SavedTab};
use super::panes::{Axis, Direction, Node};
use super::{INITIAL, TerminalArea, TerminalEvent, TerminalView};
use crate::startup::Services;
use crate::terminals::{RunRequest, Runnable};
use crate::views::projects::name_dialog::{NameDialog, NameSpec, Named};

/// Wait after some output before reading the running programs.
const PROGRAMS_DELAY: std::time::Duration = std::time::Duration::from_millis(400);
/// Waited after a change of the tabs before they are saved.
const SAVE_DELAY: std::time::Duration = std::time::Duration::from_secs(1);
/// The screens of the terminals are saved this often.
const CONTENT_EVERY: std::time::Duration = std::time::Duration::from_secs(60);
/// Most bytes of output saved per terminal.
const MAX_CONTENT: usize = 500_000;
/// Most terminals saved.
const MAX_SAVED: usize = 50;

/// Longest name of a terminal, in characters.
pub const MAX_NAME: usize = 80;

/// A place that shows the terminals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Surface {
    /// The bottom panel: every terminal.
    Bottom,
    /// The Terminals view: every terminal, with their list.
    Page,
    /// The Terminals tab of a project: its terminals only.
    Project(uuid::Uuid),
    /// A window of their own: the tabs moved there.
    Window(u64),
}

impl Surface {
    /// The project whose terminals it shows, if it shows only those.
    #[must_use]
    pub fn project(self) -> Option<String> {
        match self {
            Surface::Project(id) => Some(id.to_string()),
            Surface::Bottom | Surface::Page | Surface::Window(_) => None,
        }
    }

    /// The window of its own it shows, if any.
    #[must_use]
    pub fn window(self) -> Option<u64> {
        match self {
            Surface::Window(id) => Some(id),
            _ => None,
        }
    }
}

/// A tab: one terminal, or several in splits.
#[derive(Clone, Debug)]
pub struct Tab {
    /// Identifier.
    pub id: String,
    /// Its panes.
    pub root: Node,
    /// The pane with the focus.
    pub active: String,
    /// The active pane fills the tab.
    pub zoomed: bool,
    /// Its project; empty without one.
    pub project_id: String,
    /// Its own window; `None`: the main one.
    pub window: Option<u64>,
}

/// Where a new terminal goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// A new tab.
    Tab,
    /// Next to the active pane of the surface.
    Split(Axis),
    /// Instead of this session (restart).
    Replace(String),
}

/// An open dialog of the terminals.
#[derive(Clone, Debug)]
pub enum Dialog {
    /// Close a terminal that runs a program.
    Confirm(Entity<ConfirmDialog>),
    /// Rename a terminal.
    Rename(Entity<NameDialog>),
    /// Approve a command before it runs.
    Consent(Entity<ConsentDialog>),
}

/// The terminals of the window.
pub struct TerminalWorkspace {
    services: Arc<Services>,
    tabs: Vec<Tab>,
    /// The front tab of each window (`None`: the main one).
    fronts: HashMap<Option<u64>, String>,
    /// The last window of its own made.
    last_window: u64,
    views: HashMap<String, Entity<TerminalView>>,
    unread: HashSet<String>,
    owner: Option<(Surface, WeakEntity<TerminalArea>)>,
    dialog: Option<Dialog>,
    /// The window the dialog was asked from.
    dialog_in: Option<gpui::WindowId>,
    error: Option<AppError>,
    subscriptions: HashMap<String, Subscription>,
    dialog_subscription: Option<Subscription>,
    /// What was saved last (without the screens).
    saved_key: String,
    saving: Option<gpui::Task<()>>,
    persistence: Vec<Subscription>,
    saving_content: Option<gpui::Task<()>>,
    programs: HashMap<String, String>,
    reading_programs: Option<gpui::Task<()>>,
}

impl std::fmt::Debug for TerminalWorkspace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TerminalWorkspace")
            .field("tabs", &self.tabs.len())
            .finish_non_exhaustive()
    }
}

/// The terminals of the window, for the views that show them.
#[derive(Clone, Debug)]
pub struct Terminals(pub Entity<TerminalWorkspace>);

impl Global for Terminals {}

/// The terminals of the window, created empty at the first call: the saved
/// terminals come back with [`restore_saved`].
pub fn workspace(services: &Arc<Services>, cx: &mut App) -> Entity<TerminalWorkspace> {
    if let Some(t) = cx.try_global::<Terminals>() {
        return t.0.clone();
    }
    let services = services.clone();
    let entity = cx.new(|_| TerminalWorkspace::new(services));
    cx.set_global(Terminals(entity.clone()));
    entity
}

/// Restores the saved terminals, then saves the layout as it changes. Called
/// once the first frame is shown: starting the shells does not delay it.
pub fn restore_saved(cx: &mut App) {
    let Some(entity) = cx.try_global::<Terminals>().map(|t| t.0.clone()) else {
        return;
    };
    entity.update(cx, |w, cx| {
        if w.persistence.is_empty() {
            w.restore(cx);
            w.persist(cx);
            cx.notify();
        }
    });
}

impl TerminalWorkspace {
    fn new(services: Arc<Services>) -> Self {
        Self {
            services,
            tabs: Vec::new(),
            fronts: HashMap::new(),
            last_window: 0,
            views: HashMap::new(),
            unread: HashSet::new(),
            owner: None,
            dialog: None,
            dialog_in: None,
            error: None,
            subscriptions: HashMap::new(),
            saved_key: String::new(),
            saving: None,
            persistence: Vec::new(),
            saving_content: None,
            dialog_subscription: None,
            programs: HashMap::new(),
            reading_programs: None,
        }
    }

    /// The services.
    #[must_use]
    pub fn services(&self) -> &Arc<Services> {
        &self.services
    }

    /// The place that shows the terminals: the last one that asked, while
    /// it is open; the bottom panel otherwise.
    #[must_use]
    pub fn owner(&self) -> Surface {
        match &self.owner {
            Some((surface, view)) if view.upgrade().is_some() => *surface,
            _ => Surface::Bottom,
        }
    }

    /// `view` shows the terminals from now on, as `surface`.
    pub fn claim(&mut self, surface: Surface, view: WeakEntity<TerminalArea>, cx: &mut Context<Self>) {
        if self
            .owner
            .as_ref()
            .is_some_and(|(s, v)| *s == surface && *v == view)
        {
            return;
        }
        self.owner = Some((surface, view));
        cx.notify();
    }

    /// The place that shows the terminals, unless it is the bottom panel.
    #[must_use]
    pub fn owner_area(&self) -> Option<Entity<TerminalArea>> {
        self.owner.as_ref().and_then(|(_, v)| v.upgrade())
    }

    /// The tabs `surface` shows.
    #[must_use]
    pub fn tabs(&self, surface: Surface) -> Vec<&Tab> {
        let project = surface.project();
        self.tabs
            .iter()
            .filter(|t| t.window == surface.window() && project.as_ref().is_none_or(|p| *p == t.project_id))
            .collect()
    }

    /// Every tab.
    #[must_use]
    pub fn all_tabs(&self) -> &[Tab] {
        &self.tabs
    }

    /// The tab `surface` shows in front.
    #[must_use]
    pub fn active_tab(&self, surface: Surface) -> Option<&Tab> {
        let tabs = self.tabs(surface);
        tabs.iter()
            .find(|t| self.is_front(t))
            .or_else(|| tabs.first())
            .copied()
    }

    fn is_front(&self, tab: &Tab) -> bool {
        self.fronts.get(&tab.window) == Some(&tab.id)
    }

    fn bring_front(&mut self, tab: &str) {
        if let Some(window) = self.tabs.iter().find(|t| t.id == tab).map(|t| t.window) {
            self.fronts.insert(window, tab.to_string());
        }
    }

    /// Moves `tab` to a window of its own: its number, and the name of the
    /// tab.
    pub(crate) fn move_out(&mut self, tab: &str, cx: &mut Context<Self>) -> Option<(u64, String)> {
        let index = self.tabs.iter().position(|t| t.id == tab)?;
        let session = self.services.terminals.get(&self.tabs[index].active).ok()?;
        self.last_window += 1;
        let id = self.last_window;
        self.tabs[index].window = Some(id);
        self.fronts.insert(Some(id), tab.to_string());
        cx.notify();
        Some((id, super::area::tab_title(&session, cx)))
    }

    /// The window `id` closed: its tabs come back to the main one.
    pub(crate) fn bring_back(&mut self, id: u64, cx: &mut Context<Self>) {
        for tab in self.tabs.iter_mut().filter(|t| t.window == Some(id)) {
            tab.window = None;
        }
        self.fronts.remove(&Some(id));
        cx.notify();
    }

    /// The view of a session.
    #[must_use]
    pub fn view(&self, session: &str) -> Option<&Entity<TerminalView>> {
        self.views.get(session)
    }

    /// The pane with the focus in the front tab of `surface`.
    #[must_use]
    pub fn active_view(&self, surface: Surface) -> Option<&Entity<TerminalView>> {
        self.active_tab(surface).and_then(|t| self.views.get(&t.active))
    }

    /// Whether a background session wrote since it was last shown.
    #[must_use]
    pub fn is_unread(&self, session: &str) -> bool {
        self.unread.contains(session)
    }

    /// The dialog open in a window, if any.
    #[must_use]
    pub fn dialog(&self, window: &Window) -> Option<&Dialog> {
        self.dialog
            .as_ref()
            .filter(|_| self.dialog_in == Some(window.window_handle().window_id()))
    }

    /// The error of the last terminal that did not start.
    #[must_use]
    pub fn error(&self) -> Option<&AppError> {
        self.error.as_ref()
    }

    /// Reopens the terminals saved when the application last ended: same
    /// tabs, splits, shells, folders and names; no command runs again.
    fn restore(&mut self, cx: &mut Context<Self>) {
        let settings = self.services.settings.clone();
        if !settings.bool(keys::TERMINAL_RESTORE) {
            return;
        }
        let (json, saved) = match self.services.terminal.store().layout() {
            Ok(x) => x,
            Err(e) => {
                tracing::warn!(error = %e, "terminal layout not read");
                return;
            }
        };
        let saved_layout: SavedLayout = serde_json::from_str(&json).unwrap_or_default();
        let content = settings.bool(keys::TERMINAL_RESTORE_CONTENT);
        let run_startup = settings.bool(keys::TERMINAL_RUN_STARTUP);
        let marker = nexora_ui::i18n::t(&msg!("terminal-restored"), cx);
        let mut map: HashMap<String, String> = HashMap::new();
        for s in saved.iter().filter(|s| !s.exited) {
            let (mut options, project) = self.services.terminal.restore_options(s, run_startup);
            (options.cols, options.rows) = INITIAL;
            if content && !s.content.is_empty() {
                options.restored = format!(
                    "{}{}\r\n\x1b[2m── {marker} ──\x1b[0m\r\n",
                    s.content,
                    nexora_terminal::session::RESTORED_RESET
                )
                .into_bytes();
            }
            let opened = match self.services.terminals.open(&options) {
                // The folder no longer exists: the project's, or the home.
                Err(_) if options.dir != project => {
                    options.dir = project;
                    self.services.terminals.open(&options)
                }
                other => other,
            };
            match opened {
                Ok(session) => {
                    map.insert(s.id.clone(), session.id.clone());
                    self.add_view(session, cx);
                }
                Err(e) => tracing::warn!(error = %e, "terminal not restored"),
            }
        }
        let mut placed: HashSet<String> = HashSet::new();
        for t in &saved_layout.tabs {
            let Some(root) = layout::to_node(&t.root, &|id| map.get(id).cloned()) else {
                continue;
            };
            let leaves = root.leaves();
            let Some(first) = leaves.first().map(ToString::to_string) else {
                continue;
            };
            placed.extend(leaves.iter().map(ToString::to_string));
            let active = layout::session_of(&t.root, &t.active_pane)
                .and_then(|id| map.get(&id).cloned())
                .unwrap_or_else(|| first.clone());
            self.push_tab(root, active, &first);
        }
        // Terminals the layout does not place: a tab each.
        for s in &saved {
            if let Some(id) = map.get(&s.id).filter(|id| !placed.contains(*id)) {
                self.push_tab(Node::Leaf(id.clone()), id.clone(), id);
            }
        }
        let front = self.tabs.get(saved_layout.active).or_else(|| self.tabs.first());
        if let Some(front) = front.map(|t| t.id.clone()) {
            self.bring_front(&front);
        }
    }

    fn push_tab(&mut self, root: Node, active: String, first: &str) {
        let project_id = self
            .services
            .terminals
            .get(first)
            .map_or_default(|s| s.origin.project_id.clone());
        self.tabs.push(Tab {
            id: uuid::Uuid::now_v7().to_string(),
            root,
            active,
            zoomed: false,
            project_id,
            window: None,
        });
    }

    /// Saves the tabs a moment after they change, their screens every
    /// minute and when the application quits.
    fn persist(&mut self, cx: &mut Context<Self>) {
        self.persistence.push(cx.observe_self(|this, cx| {
            if this.saving.is_some() {
                return;
            }
            this.saving = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SAVE_DELAY).await;
                let _ = this.update(cx, |this, cx| {
                    this.saving = None;
                    this.save(false, cx);
                });
            }));
        }));
        self.persistence.push(cx.on_app_quit(|this, cx| {
            let (json, sessions) = this.snapshot(true);
            tracing::debug!(sessions = sessions.len(), "terminal layout saved on quit");
            if let Err(e) = this.services.terminal.store().save_layout(&json, &sessions) {
                tracing::warn!(error = %e, "terminal layout not saved");
            }
            let _ = cx;
            async {}
        }));
        self.saving_content = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(CONTENT_EVERY).await;
                if this.update(cx, |this, cx| this.save(true, cx)).is_err() {
                    return;
                }
            }
        }));
    }

    /// Saves the tabs (with their screens) unless nothing changed.
    fn save(&mut self, with_content: bool, cx: &mut Context<Self>) {
        let (json, sessions) = self.snapshot(with_content);
        let key = format!(
            "{json}{:?}",
            sessions
                .iter()
                .map(|s| (&s.id, &s.title, &s.dir, s.exited))
                .collect::<Vec<_>>()
        );
        if !with_content && key == self.saved_key {
            return;
        }
        self.saved_key = key;
        let store = self.services.terminal.store().clone();
        cx.background_spawn(async move {
            if let Err(e) = store.save_layout(&json, &sessions) {
                tracing::warn!(error = %e, "terminal layout not saved");
            }
        })
        .detach();
    }

    /// The tabs and their terminals as saved; a terminal that runs a
    /// command is left out (it never runs again).
    fn snapshot(&self, with_content: bool) -> (String, Vec<SavedSession>) {
        let terminals = &self.services.terminals;
        let keep_content = with_content && self.services.settings.bool(keys::TERMINAL_RESTORE_CONTENT);
        let keep = |id: &str| {
            terminals
                .get(id)
                .is_ok_and(|s| !s.origin.runs_command && s.origin.command_id.is_empty())
        };
        let mut saved = SavedLayout::default();
        let mut sessions = Vec::new();
        for tab in &self.tabs {
            let Some(root) = layout::to_pane(&tab.root, &keep) else {
                continue;
            };
            if tab.window.is_none() && self.is_front(tab) {
                saved.active = saved.tabs.len();
            }
            for id in layout::leaf_ids(&root) {
                let Ok(s) = terminals.get(&id) else { continue };
                let content = if keep_content {
                    let history = s.history();
                    let from = history.len().saturating_sub(MAX_CONTENT);
                    String::from_utf8_lossy(&history[from..]).into_owned()
                } else {
                    String::new()
                };
                sessions.push(SavedSession {
                    id,
                    title: s.name(),
                    shell_id: s.shell.id.clone(),
                    profile_id: s.origin.profile_id.clone(),
                    project_id: s.origin.project_id.clone(),
                    dir: s.folder().display().to_string(),
                    exited: s.exit_code().is_some(),
                    content,
                });
            }
            saved.tabs.push(SavedTab {
                root,
                active_pane: format!("pane-{}", tab.active),
            });
        }
        sessions.truncate(MAX_SAVED);
        (serde_json::to_string(&saved).unwrap_or_default(), sessions)
    }

    /// Opens a terminal with `options` at `place` in `surface`, and focuses
    /// it.
    pub fn open(
        &mut self,
        surface: Surface,
        mut options: Options,
        place: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        if options.cols == 0 {
            (options.cols, options.rows) = INITIAL;
        }
        if let Some(project) = surface.project() {
            options.origin.project_id = project;
        }
        let session = match self.services.terminals.open(&options) {
            Ok(session) => session,
            Err(e) => {
                tracing::warn!(error = %e, "terminal not started");
                Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                self.error = Some(e);
                cx.notify();
                return None;
            }
        };
        self.error = None;
        let stats = self.services.stats.clone();
        cx.background_spawn(async move { stats.terminal_opened() })
            .detach();
        let id = session.id.clone();
        let (service, project, shell) = (
            self.services.terminal.clone(),
            session.origin.project_id.clone(),
            session.shell.id.clone(),
        );
        if !project.is_empty() {
            cx.background_spawn(async move { service.record_opened(&project, &shell) })
                .detach();
        }
        self.add_view(session, cx);
        let target = self.active_tab(surface).map(|t| (t.id.clone(), t.active.clone()));
        match (place, target) {
            (Place::Split(axis), Some((tab, pane))) => {
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab) {
                    tab.root.split(&pane, &id, axis);
                    tab.active.clone_from(&id);
                    tab.zoomed = false;
                }
            }
            (Place::Replace(old), _) if self.tab_of(&old).is_some() => {
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.root.contains(&old)) {
                    replace(&mut tab.root, &old, &id);
                    if tab.active == old {
                        tab.active.clone_from(&id);
                    }
                }
                self.drop_session(&old);
            }
            _ => {
                let tab = Tab {
                    id: uuid::Uuid::now_v7().to_string(),
                    root: Node::Leaf(id.clone()),
                    active: id.clone(),
                    zoomed: false,
                    project_id: options.origin.project_id.clone(),
                    window: surface.window(),
                };
                self.tabs.push(tab);
            }
        }
        if let Some(tab) = self.tab_of(&id).map(|t| t.id.clone()) {
            self.bring_front(&tab);
        }
        self.focus(&id, window, cx);
        cx.notify();
        Some(id)
    }

    fn add_view(&mut self, session: Arc<Session>, cx: &mut Context<Self>) {
        let id = session.id.clone();
        let services = self.services.clone();
        let view = cx.new(|cx| TerminalView::new(session, services, cx));
        let watched = id.clone();
        let subscription = cx.subscribe(&view, move |this: &mut Self, _, e: &TerminalEvent, cx| {
            if *e == TerminalEvent::Changed {
                if !this.is_shown(&watched) && this.unread.insert(watched.clone()) {
                    cx.notify();
                }
                this.read_programs(cx);
            }
        });
        self.subscriptions.insert(id.clone(), subscription);
        self.views.insert(id, view);
    }

    /// The program running in a session, if any (read after its output).
    #[must_use]
    pub fn program(&self, session: &str) -> Option<&str> {
        self.programs.get(session).map(String::as_str)
    }

    /// Reads again, a moment after some output, which programs run: the
    /// list of processes is read only when terminals write.
    fn read_programs(&mut self, cx: &mut Context<Self>) {
        if self.reading_programs.is_some() {
            return;
        }
        let sessions = self.services.terminals.list();
        self.reading_programs = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PROGRAMS_DELAY).await;
            let programs: HashMap<String, String> = cx
                .background_spawn(async move {
                    sessions
                        .iter()
                        .filter_map(|s| s.activity().map(|p| (s.id.clone(), p)))
                        .collect()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.reading_programs = None;
                if this.programs != programs {
                    this.programs = programs;
                    cx.notify();
                }
            });
        }));
    }

    /// Whether `session` is on screen: in the front tab, not hidden by a
    /// zoomed pane.
    fn is_shown(&self, session: &str) -> bool {
        self.tab_of(session)
            .is_some_and(|t| self.is_front(t) && (!t.zoomed || t.active == session))
    }

    /// The tab of a session.
    #[must_use]
    pub fn tab_of(&self, session: &str) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.root.contains(session))
    }

    /// Options to open a terminal like `session` (same shell, folder,
    /// project and profile; never its command).
    #[must_use]
    pub fn like(&self, session: &str) -> Options {
        self.services.terminals.get(session).map_or_else(
            |_| Options::default(),
            |s| Options {
                shell_id: s.shell.id.clone(),
                dir: Some(s.folder()),
                origin: nexora_terminal::Origin {
                    project_id: s.origin.project_id.clone(),
                    profile_id: s.origin.profile_id.clone(),
                    ..Default::default()
                },
                ..Options::default()
            },
        )
    }

    /// Opens a terminal next to the active pane of `surface`, like it.
    pub fn split(&mut self, surface: Surface, axis: Axis, window: &mut Window, cx: &mut Context<Self>) {
        let options = self.active_tab(surface).map_or_default(|t| self.like(&t.active));
        self.open(surface, options, Place::Split(axis), window, cx);
    }

    /// Opens a new tab like the active pane of `tab`.
    pub fn duplicate(&mut self, surface: Surface, tab: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(active) = self.tabs.iter().find(|t| t.id == tab).map(|t| t.active.clone()) else {
            return;
        };
        let options = self.like(&active);
        self.open(surface, options, Place::Tab, window, cx);
    }

    /// Opens a new session instead of an ended one, with its name.
    pub fn restart(&mut self, surface: Surface, session: &str, window: &mut Window, cx: &mut Context<Self>) {
        let mut options = self.like(session);
        if let Ok(s) = self.services.terminals.get(session) {
            options.name = s.name();
        }
        self.open(surface, options, Place::Replace(session.to_string()), window, cx);
    }

    /// Shows `tab` in front and focuses its active pane.
    pub fn select_tab(&mut self, tab: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(active) = self.tabs.iter().find(|t| t.id == tab).map(|t| t.active.clone()) else {
            return;
        };
        self.bring_front(tab);
        self.focus(&active, window, cx);
        cx.notify();
    }

    /// Shows the next (or previous) tab of `surface`.
    pub fn cycle_tab(
        &mut self,
        surface: Surface,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ids: Vec<String> = self.tabs(surface).iter().map(|t| t.id.clone()).collect();
        let Some(current) = self.active_tab(surface).map(|t| t.id.clone()) else {
            return;
        };
        let Some(i) = ids.iter().position(|id| *id == current) else {
            return;
        };
        let n = ids.len();
        let next = if forward { (i + 1) % n } else { (i + n - 1) % n };
        let id = ids[next].clone();
        self.select_tab(&id, window, cx);
    }

    /// Puts the tabs in this order (tabs not listed keep their place).
    pub fn reorder(&mut self, order: &[impl AsRef<str>], cx: &mut Context<Self>) {
        let mut slots: Vec<usize> = Vec::new();
        for (i, t) in self.tabs.iter().enumerate() {
            if order.iter().any(|o| o.as_ref() == t.id) {
                slots.push(i);
            }
        }
        let moved: Vec<Tab> = order
            .iter()
            .filter_map(|o| self.tabs.iter().find(|t| t.id == o.as_ref()).cloned())
            .collect();
        if moved.len() != slots.len() {
            return;
        }
        for (slot, tab) in slots.into_iter().zip(moved) {
            self.tabs[slot] = tab;
        }
        cx.notify();
    }

    /// Gives the focus to the terminal in front on `surface`, if there is
    /// one: what is typed goes there.
    pub fn focus_front(&self, surface: Surface, window: &mut Window, cx: &mut App) {
        if let Some(view) = self.active_view(surface) {
            let handle = view.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        }
    }

    /// Gives the focus to a session (and makes it the active pane).
    pub fn focus(&mut self, session: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.set_active_pane(session, cx);
        if let Some(view) = self.views.get(session) {
            let handle = view.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        }
    }

    /// Makes `session` the active pane of its tab, and its tab the front
    /// one.
    pub fn set_active_pane(&mut self, session: &str, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.root.contains(session)) else {
            return;
        };
        let changed = tab.active != session || self.fronts.get(&tab.window) != Some(&tab.id);
        tab.active = session.to_string();
        self.fronts.insert(tab.window, tab.id.clone());
        self.unread.remove(session);
        if changed {
            cx.notify();
        }
    }

    /// Moves the focus to the pane next to the active one.
    pub fn focus_neighbour(
        &mut self,
        surface: Surface,
        direction: Direction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.active_tab(surface) else {
            return;
        };
        if tab.zoomed {
            return;
        }
        if let Some(next) = tab.root.neighbour(&tab.active, direction) {
            self.focus(&next, window, cx);
        }
    }

    /// Maximises the active pane of `surface`, or restores the panes.
    pub fn toggle_zoom(&mut self, surface: Surface, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.active_tab(surface).map(|t| t.id.clone()) else {
            return;
        };
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return;
        };
        if tab.root.leaves().len() < 2 && !tab.zoomed {
            return;
        }
        tab.zoomed = !tab.zoomed;
        let active = tab.active.clone();
        self.focus(&active, window, cx);
        cx.notify();
    }

    /// Moves the border after child `index` of the split at `path` of
    /// `tab` to `position` (a share of the split, from its start).
    pub fn move_border(
        &mut self,
        tab: &str,
        path: &[usize],
        index: usize,
        position: f32,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab) else {
            return;
        };
        let Some(Node::Split { sizes, .. }) = tab.root.at(path) else {
            return;
        };
        let border: f32 = sizes.iter().take(index + 1).sum();
        tab.root.resize(path, index, position - border);
        cx.notify();
    }

    /// Closes the active pane of `surface`, after a confirmation when a
    /// program runs in it.
    pub fn close_active(&mut self, surface: Surface, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(active) = self.active_tab(surface).map(|t| t.active.clone()) {
            self.close(&active, window, cx);
        }
    }

    /// Closes every pane of a tab, after a confirmation when a program runs
    /// in one of them.
    pub fn close_tab(&mut self, tab: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sessions) = self
            .tabs
            .iter()
            .find(|t| t.id == tab)
            .map(|t| t.root.leaves().into_iter().map(String::from).collect::<Vec<_>>())
        else {
            return;
        };
        self.close_sessions(sessions, window, cx);
    }

    /// Closes a session, after a confirmation when a program runs in it.
    pub fn close(&mut self, session: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.close_sessions(vec![session.to_string()], window, cx);
    }

    fn close_sessions(&mut self, sessions: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let busy = sessions.iter().find_map(|s| {
            self.services
                .terminals
                .get(s)
                .ok()
                .filter(|s| s.exit_code().is_none())
                .and_then(|s| s.activity())
        });
        let Some(program) = busy else {
            for s in &sessions {
                self.remove(s, window, cx);
            }
            return;
        };
        let mut spec = Confirmation::new(
            msg!("terminal-close-sessionTitle"),
            msg!("terminal-close-confirm"),
        );
        spec.description = Some(msg!("terminal-close-sessionBusy", program = program).into());
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        self.dialog_subscription = Some(cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, window, cx| {
                this.dialog = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    for s in &sessions {
                        this.remove(s, window, cx);
                    }
                } else if let Some(s) = sessions.first() {
                    this.focus(s, window, cx);
                }
                cx.notify();
            },
        ));
        self.dialog = Some(Dialog::Confirm(dialog));
        self.dialog_in = Some(window.window_handle().window_id());
        cx.notify();
    }

    /// Asks for a new name of a session.
    pub fn ask_rename(&mut self, session: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(current) = self.services.terminals.get(session).map(|s| s.title()) else {
            return;
        };
        let spec = NameSpec {
            title: msg!("terminal-tabs-rename"),
            description: None,
            label: msg!("terminal-tabs-rename"),
            confirm: msg!("terminal-commands-save"),
            max: MAX_NAME,
            note: None,
            option: None,
            check: None,
        };
        let dialog = cx.new(|cx| {
            let mut d = NameDialog::new(spec, window, cx);
            d.set_value(&current, window, cx);
            d
        });
        let session = session.to_string();
        self.dialog_subscription = Some(cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, _, named: &Named, window, cx| {
                this.dialog = None;
                if let (Some(name), Ok(s)) = (&named.0, this.services.terminals.get(&session)) {
                    s.rename(name);
                }
                this.focus(&session, window, cx);
                cx.notify();
            },
        ));
        self.dialog = Some(Dialog::Rename(dialog));
        self.dialog_in = Some(window.window_handle().window_id());
        cx.notify();
    }

    /// Writes the content of a session in a file chosen by the user.
    pub fn export(&self, session: &str, format: super::export::Format, cx: &mut Context<Self>) {
        let Ok(session) = self.services.terminals.get(session) else {
            return;
        };
        let title = super::area::tab_title(&session, cx);
        let name = format!(
            "{}.{}",
            nexora_notes::exchange::file_stem(&title),
            format.extension()
        );
        let folder = PathBuf::from(crate::discovery::home_dir());
        let chosen = cx.prompt_for_new_path(&folder, Some(&name));
        let theme = cx.global::<nexora_ui::theme::Theme>();
        let colours = super::grid::Colours::new(theme.palette, theme.accent.color);
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(path))) = chosen.await else {
                return;
            };
            let work = async move {
                let content = {
                    let term = session.term().lock();
                    match format {
                        super::export::Format::Text => super::export::text(&term),
                        super::export::Format::Html => super::export::html(&term, &colours, &title),
                    }
                };
                std::fs::write(&path, content).map_err(|e| {
                    tracing::warn!(error = %e, "cannot export a terminal");
                    AppError::new(nexora_core::ErrorCode::Internal).param("path", path.to_string_lossy())
                })
            };
            let result = cx.background_spawn(work).await;
            cx.update(|cx| match result {
                Ok(()) => Toasts::success(msg!("terminal-tabs-exported"), ToastOptions::default(), cx),
                Err(e) => Toasts::error(Msg::error(&e), ToastOptions::default(), cx),
            });
        })
        .detach();
    }

    /// Closes a session now, and its pane.
    fn remove(&mut self, session: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.tabs.iter().position(|t| t.root.contains(session)) else {
            self.drop_session(session);
            return;
        };
        let tab = self.tabs.remove(index);
        let was_front = self.is_front(&tab);
        let place = tab.window;
        let mut next_focus = None;
        if let Some(root) = tab.root.clone().remove(session) {
            let active = if tab.active == session {
                root.leaves().first().map_or_default(|s| (*s).to_string())
            } else {
                tab.active.clone()
            };
            next_focus = Some(active.clone());
            let zoomed = tab.zoomed && root.leaves().len() > 1;
            self.tabs.insert(
                index,
                Tab {
                    root,
                    active,
                    zoomed,
                    ..tab
                },
            );
        } else if was_front {
            // The next tab of the same window, else the one before.
            let next = self
                .tabs
                .iter()
                .skip(index)
                .find(|t| t.window == place)
                .or_else(|| self.tabs.iter().take(index).rev().find(|t| t.window == place))
                .map(|t| (t.id.clone(), t.active.clone()));
            match next {
                Some((id, session)) => {
                    self.fronts.insert(place, id);
                    next_focus = Some(session);
                }
                None => {
                    self.fronts.remove(&place);
                }
            }
        }
        self.drop_session(session);
        self.programs.remove(session);
        if was_front && let Some(s) = next_focus {
            self.focus(&s, window, cx);
        }
        cx.notify();
    }

    fn drop_session(&mut self, session: &str) {
        let _ = self.services.terminals.close(session);
        self.views.remove(session);
        self.subscriptions.remove(session);
        self.unread.remove(session);
    }

    /// Opens a first terminal when none exists (the bottom panel at its
    /// first opening).
    pub fn ensure_one(&mut self, surface: Surface, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs(surface).is_empty() && self.error.is_none() {
            self.open(surface, Options::default(), Place::Tab, window, cx);
        }
    }

    /// Opens a terminal in a folder (a project), in a new tab.
    pub fn open_in(
        &mut self,
        surface: Surface,
        dir: PathBuf,
        project_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let options = Options {
            dir: Some(dir),
            origin: nexora_terminal::Origin {
                project_id,
                ..Default::default()
            },
            ..Options::default()
        };
        self.open(surface, options, Place::Tab, window, cx);
    }

    /// Opens a terminal with a profile, in a new tab.
    pub fn open_profile(
        &mut self,
        surface: Surface,
        profile_id: &str,
        project_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.services.terminal.profile_options(profile_id, project_id) {
            Ok(options) => {
                self.open(surface, options, Place::Tab, window, cx);
            }
            Err(e) => {
                Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
            }
        }
    }

    /// The name of the shell `id` (empty: the default one).
    fn shell_name(&self, id: &str) -> Msg {
        let shells = self.services.terminals.shells();
        shells
            .iter()
            .find(|s| if id.is_empty() { s.default } else { s.id == id })
            .map_or_else(|| msg!("terminal-consent-defaultShell"), super::area::shell_label)
    }

    /// Runs a saved or detected command, after asking the user unless a
    /// saved command was approved as it is.
    pub fn ask_run(
        &mut self,
        surface: Surface,
        what: Runnable,
        project_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let service = self.services.terminal.clone();
        let approved = matches!(&what, Runnable::Saved(id)
            if service.store().command(id).is_ok_and(|c| c.approved));
        let mut req = RunRequest {
            what,
            project_id,
            approve: !approved,
            remember: false,
        };
        if approved {
            self.run(surface, &req, false, window, cx);
            return;
        }
        // What would run, shown before anything does.
        let preview = match service.prepare(&req) {
            Ok(p) => p,
            Err(e) => {
                Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                return;
            }
        };
        let folder = preview.options.dir.as_ref().map_or_else(
            || std::env::var("USERPROFILE").unwrap_or_default(),
            |d| d.display().to_string(),
        );
        let can_use_active = self
            .active_tab(surface)
            .and_then(|t| self.services.terminals.get(&t.active).ok())
            .is_some_and(|s| s.exit_code().is_none());
        let spec = ConsentSpec {
            name: preview.command.name.clone(),
            command: preview.command.command.clone(),
            folder,
            shell: self.shell_name(&preview.options.shell_id),
            detected: matches!(req.what, Runnable::Detected(_)),
            can_use_active,
        };
        let dialog = cx.new(|cx| ConsentDialog::new(spec, window, cx));
        self.dialog_subscription = Some(cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, _, consent: &Consent, window, cx| {
                this.dialog = None;
                if let Consent::Run { remember, active } = *consent {
                    req.remember = remember;
                    this.run(surface, &req, active, window, cx);
                }
                cx.notify();
            },
        ));
        self.dialog = Some(Dialog::Consent(dialog));
        self.dialog_in = Some(window.window_handle().window_id());
        cx.notify();
    }

    /// Runs a command the user approved: in a new terminal named after it,
    /// or typed in the active terminal; the run is recorded.
    fn run(
        &mut self,
        surface: Surface,
        req: &RunRequest,
        active: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let service = self.services.terminal.clone();
        let prepared = match service.prepare(req) {
            Ok(p) => p,
            Err(e) => {
                Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                return;
            }
        };
        let session = if active {
            let target = self
                .active_tab(surface)
                .and_then(|t| self.services.terminals.get(&t.active).ok());
            match target.map(|s| {
                s.write(format!("{}\r", prepared.command.command).as_bytes())
                    .map(|()| s.id.clone())
            }) {
                Some(Ok(id)) => {
                    self.focus(&id, window, cx);
                    Some(id)
                }
                Some(Err(e)) => {
                    Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    None
                }
                None => None,
            }
        } else {
            self.open(surface, prepared.options.clone(), Place::Tab, window, cx)
        };
        // Recorded before the exit of the session can be (same thread).
        if let Some(session) = session {
            service.record_run(&prepared.command, &req.project_id, &session);
        }
    }

    /// The sessions that run a program (to confirm quitting).
    #[must_use]
    pub fn busy(&self) -> usize {
        self.services
            .terminals
            .list()
            .iter()
            .filter(|s| s.exit_code().is_none() && s.activity().is_some())
            .count()
    }
}

/// Puts `new` in the place of the pane `old`.
fn replace(node: &mut Node, old: &str, new: &str) {
    match node {
        Node::Leaf(id) if id == old => *id = new.to_string(),
        Node::Leaf(_) => {}
        Node::Split { children, .. } => children.iter_mut().for_each(|c| replace(c, old, new)),
    }
}
