//! The tabs and panes of the terminals, in one place (bottom panel,
//! Terminals view, project tab).

use std::path::PathBuf;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Context, ElementId, Empty, Entity, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, div, relative,
};
use nexora_i18n::{Msg, Text, msg};
use nexora_terminal::{Options, Shell, ShellKind};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::button::{Button, ButtonSize, ButtonVariant, IconButton};
use nexora_widgets::feedback::EmptyState;
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::navigation::{TabBar, TabBarItem, TabMark};
use nexora_widgets::{Icon, IconName, IconSize};

use super::panes::{Axis, Node};
use super::workspace::{Dialog, Place, Surface, Tab, TerminalWorkspace};

/// Share moved by an arrow key on a pane border.
const KEY_STEP: f32 = 0.05;

/// Width of the list of the panes.
const PANE_LIST: f32 = 190.0;

/// The label of a shell in menus.
#[must_use]
pub fn shell_label(shell: &Shell) -> Msg {
    match shell.kind {
        ShellKind::Pwsh => msg!("terminal-shells-pwsh"),
        ShellKind::PowerShell => msg!("terminal-shells-powershell"),
        ShellKind::Cmd => msg!("terminal-shells-cmd"),
        ShellKind::GitBash => msg!("terminal-shells-gitbash"),
        ShellKind::Wsl => msg!("terminal-shells-wsl", distro = shell.distro.clone()),
        ShellKind::Custom => msg!("terminal-shells-custom"),
    }
}

/// The name of a terminal: the one given, the title the shell set, or the
/// name of the shell when that title is only its executable.
#[must_use]
pub fn tab_title(session: &nexora_terminal::Session, cx: &App) -> String {
    let title = session.title();
    let path_like = title.is_empty()
        || std::path::Path::new(&title)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    if path_like && session.name().is_empty() {
        t(&shell_label(&session.shell), cx).to_string()
    } else {
        title
    }
}

/// What the terminal commands of the window do to the terminals shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalCommand {
    /// A new terminal in a new tab.
    New,
    /// A terminal on the right of the active one.
    SplitRight,
    /// A terminal below the active one.
    SplitDown,
    /// Closes the active terminal.
    Close,
    /// Maximises the active pane, or restores the panes.
    Zoom,
    /// The next tab.
    NextTab,
    /// The previous tab.
    PreviousTab,
    /// Shows the command before.
    PreviousCommand,
    /// Shows the command after.
    NextCommand,
    /// Ask the assistant about the selection or the last command.
    Explain,
    /// The pane in a direction.
    Pane(super::panes::Direction),
}

/// Commands listed in the menu of a terminal.
const HISTORY: usize = 20;

/// A pane border being dragged: tab, split path, border index.
#[derive(Clone, Debug)]
struct BorderDrag(String, Vec<usize>, usize);

/// What follows the pointer while dragging a border: nothing.
struct NoPreview;

impl Render for NoPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// The terminals shown in one place.
pub struct TerminalArea {
    workspace: Entity<TerminalWorkspace>,
    surface: Surface,
    window: gpui::WindowId,
    project_dir: Option<PathBuf>,
    tab_menu: Entity<Menu>,
    menu_tab: Option<String>,
    new_menu: Entity<Menu>,
    /// The commands run in the active terminal.
    history_menu: Entity<Menu>,
    started: bool,
    /// The accessible name of the pane dividers, in the current language.
    divider: SharedString,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for TerminalArea {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TerminalArea")
            .field("surface", &self.surface)
            .finish_non_exhaustive()
    }
}

impl TerminalArea {
    /// The terminals of `workspace` shown as `surface`; the Terminals view
    /// and a project tab show them from now on.
    pub fn new(
        workspace: Entity<TerminalWorkspace>,
        surface: Surface,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let tab_menu = cx.new(|cx| Menu::new(msg!("terminal-tabs-label"), Vec::new(), cx));
        let new_menu = cx.new(|cx| Menu::new(msg!("terminal-new-label"), Vec::new(), cx));
        let history_menu = cx.new(|cx| Menu::new(msg!("terminal-history-label"), Vec::new(), cx));
        let subscriptions = vec![
            cx.observe_in(&workspace, window, |this, workspace, window, cx| {
                // Its last terminal closed.
                if this.surface.window().is_some() && workspace.read(cx).tabs(this.surface).is_empty() {
                    window.remove_window();
                }
                cx.notify();
            }),
            cx.subscribe_in(&tab_menu, window, Self::on_tab_menu),
            cx.subscribe_in(&new_menu, window, Self::on_new_menu),
            cx.subscribe_in(&history_menu, window, Self::on_history_menu),
        ];
        if !matches!(surface, Surface::Bottom | Surface::Window(_)) {
            let me = cx.entity().downgrade();
            workspace.update(cx, |w, cx| w.claim(surface, me, cx));
        }
        Self {
            workspace,
            surface,
            window: window.window_handle().window_id(),
            project_dir: None,
            tab_menu,
            menu_tab: None,
            new_menu,
            history_menu,
            started: false,
            divider: SharedString::default(),
            _subscriptions: subscriptions,
        }
    }

    /// The folder of new terminals (the project of a project tab).
    pub fn set_project_dir(&mut self, dir: PathBuf) {
        self.project_dir = Some(dir);
    }

    /// The place shown.
    #[must_use]
    pub fn surface(&self) -> Surface {
        self.surface
    }

    /// The window it is in.
    #[must_use]
    pub fn window(&self) -> gpui::WindowId {
        self.window
    }

    /// Shows the terminals here.
    pub fn claim(&mut self, cx: &mut Context<Self>) {
        if self.surface.window().is_some() {
            return;
        }
        let me = cx.entity().downgrade();
        let surface = self.surface;
        self.workspace.update(cx, |w, cx| w.claim(surface, me, cx));
    }

    /// Runs a terminal command of the window here.
    pub fn run(&mut self, command: TerminalCommand, window: &mut Window, cx: &mut Context<Self>) {
        let surface = self.surface;
        if command == TerminalCommand::New {
            self.new_terminal(None, window, cx);
            return;
        }
        self.workspace.update(cx, |w, cx| match command {
            TerminalCommand::New => {}
            TerminalCommand::SplitRight => w.split(surface, Axis::Row, window, cx),
            TerminalCommand::SplitDown => w.split(surface, Axis::Column, window, cx),
            TerminalCommand::Close => w.close_active(surface, window, cx),
            TerminalCommand::Zoom => w.toggle_zoom(surface, window, cx),
            TerminalCommand::NextTab => w.cycle_tab(surface, true, window, cx),
            TerminalCommand::PreviousTab => w.cycle_tab(surface, false, window, cx),
            TerminalCommand::PreviousCommand | TerminalCommand::NextCommand => {
                if let Some(view) = w.active_view(surface).cloned() {
                    let back = command == TerminalCommand::PreviousCommand;
                    view.update(cx, |v, cx| v.step_command(back, cx));
                }
            }
            TerminalCommand::Explain => {
                if let Some(view) = w.active_view(surface).cloned() {
                    view.update(cx, |v, cx| v.explain(window, cx));
                }
            }
            TerminalCommand::Pane(direction) => w.focus_neighbour(surface, direction, window, cx),
        });
    }

    fn options(&self) -> Options {
        Options {
            dir: self.project_dir.clone(),
            ..Options::default()
        }
    }

    /// Opens a terminal in a new tab, with the default shell or `shell_id`.
    pub fn new_terminal(&mut self, shell_id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let mut options = self.options();
        options.shell_id = shell_id.unwrap_or_default();
        let surface = self.surface;
        self.workspace
            .update(cx, |w, cx| w.open(surface, options, Place::Tab, window, cx));
    }

    /// The project of this area; empty outside a project.
    fn project_id(&self) -> String {
        match self.surface {
            Surface::Project(id) => id.to_string(),
            _ => String::new(),
        }
    }

    fn on_tab_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.menu_tab.take() else { return };
        let surface = self.surface;
        match chosen.0.as_ref() {
            "newWindow" => {
                let services = self.workspace.read(cx).services().clone();
                crate::windows::open_terminals(services, tab, cx);
                return;
            }
            "mainWindow" => {
                window.remove_window();
                return;
            }
            _ => {}
        }
        self.workspace.update(cx, |w, cx| {
            let Some(active) = w
                .all_tabs()
                .iter()
                .find(|t| t.id == tab)
                .map(|t| t.active.clone())
            else {
                return;
            };
            match chosen.0.as_ref() {
                "rename" => w.ask_rename(&active, window, cx),
                "duplicate" => w.duplicate(surface, &tab, window, cx),
                "splitRight" | "splitDown" => {
                    w.select_tab(&tab, window, cx);
                    let axis = if chosen.0.as_ref() == "splitRight" {
                        Axis::Row
                    } else {
                        Axis::Column
                    };
                    w.split(surface, axis, window, cx);
                }
                "exportText" => w.export(&active, super::export::Format::Text, cx),
                "exportHtml" => w.export(&active, super::export::Format::Html, cx),
                "close" => w.close_tab(&tab, window, cx),
                _ => {}
            }
        });
    }

    fn on_new_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = chosen.0.to_string();
        if let Some(profile) = id.strip_prefix("profile:") {
            let (surface, project) = (self.surface, self.project_id());
            self.workspace
                .update(cx, |w, cx| w.open_profile(surface, profile, &project, window, cx));
            return;
        }
        self.new_terminal(Some(id).filter(|s| s != "default"), window, cx);
    }

    fn open_tab_menu(
        &mut self,
        tab: &str,
        at: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu_tab = Some(tab.to_string());
        let entries = vec![
            MenuEntry::Item(
                MenuItem::new("rename", msg!("terminal-tabs-rename"))
                    .icon(IconName::Pencil)
                    .shortcut("f2"),
            ),
            MenuEntry::Item(MenuItem::new("duplicate", msg!("terminal-tabs-duplicate")).icon(IconName::Copy)),
            MenuEntry::Separator,
            MenuEntry::Item(
                MenuItem::new("splitRight", msg!("terminal-tabs-splitRight")).icon(IconName::Columns2),
            ),
            MenuEntry::Item(
                MenuItem::new("splitDown", msg!("terminal-tabs-splitDown")).icon(IconName::Rows2),
            ),
            MenuEntry::Separator,
            MenuEntry::Item(if self.surface.window().is_some() {
                MenuItem::new("mainWindow", msg!("terminal-tabs-mainWindow")).icon(IconName::SquareTerminal)
            } else {
                MenuItem::new("newWindow", msg!("terminal-tabs-newWindow")).icon(IconName::ExternalLink)
            }),
            MenuEntry::Separator,
            MenuEntry::Item(
                MenuItem::new("exportText", msg!("terminal-tabs-exportText")).icon(IconName::FileText),
            ),
            MenuEntry::Item(
                MenuItem::new("exportHtml", msg!("terminal-tabs-exportHtml")).icon(IconName::FileCode2),
            ),
            MenuEntry::Separator,
            MenuEntry::Item(
                MenuItem::new("close", msg!("terminal-tabs-close"))
                    .icon(IconName::X)
                    .danger(),
            ),
        ];
        self.tab_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(at, window, cx);
        });
    }

    fn open_new_menu(&mut self, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let shells = self.workspace.read(cx).services().terminals.shells();
        let mut entries = vec![MenuEntry::Item(
            MenuItem::new("default", msg!("terminal-new-default")).icon(IconName::SquareTerminal),
        )];
        let usable: Vec<_> = shells.iter().filter(|s| s.error.is_none()).collect();
        if !usable.is_empty() {
            entries.push(MenuEntry::Separator);
        }
        for shell in usable {
            entries.push(MenuEntry::Item(MenuItem::new(
                SharedString::from(shell.id.clone()),
                shell_label(shell),
            )));
        }
        let services = self.workspace.read(cx).services().clone();
        let profiles = services
            .terminal
            .store()
            .profiles(&self.project_id())
            .unwrap_or_default();
        if !profiles.is_empty() {
            entries.push(MenuEntry::Separator);
            entries.push(MenuEntry::Label(msg!("terminal-new-profiles").into()));
        }
        for p in profiles {
            entries.push(MenuEntry::Item(
                MenuItem::new(
                    SharedString::from(format!("profile:{}", p.id)),
                    Text::data(p.name),
                )
                .icon(IconName::SquareTerminal),
            ));
        }
        self.new_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_below(keyboard, window, cx);
        });
    }

    fn tab_item(w: &TerminalWorkspace, tab: &Tab, cx: &App) -> TabBarItem {
        let sessions: Vec<_> = tab
            .root
            .leaves()
            .into_iter()
            .filter_map(|id| w.services().terminals.get(id).ok())
            .collect();
        let active = sessions.iter().find(|s| s.id == tab.active).or(sessions.first());
        let mut label = active.map_or_default(|s| tab_title(s, cx));
        if sessions.len() > 1 {
            label = format!("{label} ({})", sessions.len());
        }
        let busy = sessions.iter().find_map(|s| w.program(&s.id).map(str::to_string));
        let mark = if let Some(program) = busy {
            Some(TabMark::Busy(
                msg!("terminal-tabs-busy", program = program).into(),
            ))
        } else if let Some(code) = active.and_then(|s| s.exit_code()) {
            Some(TabMark::Exit(
                code,
                msg!("terminal-status-exitedShort", code = code).into(),
            ))
        } else if sessions.iter().any(|s| w.is_unread(&s.id)) {
            Some(TabMark::Unread(msg!("terminal-tabs-unread").into()))
        } else {
            None
        };
        TabBarItem::new(SharedString::from(tab.id.clone()), Text::data(label))
            .icon(IconName::SquareTerminal)
            .mark(mark)
    }

    #[allow(clippy::too_many_lines, reason = "the buttons of the toolbar, left to right")]
    fn toolbar(&self, zoomed: bool, splits: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let surface = self.surface;
        let ws = self.workspace.clone();
        let button = |id: &'static str, icon: IconName, label: Msg, keys: Option<&'static str>| {
            let b = IconButton::new(id, icon, label)
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm);
            match keys.and_then(|k| crate::chrome::keys_of(k, cx)) {
                Some(keys) => b.shortcut(keys),
                None => b,
            }
        };
        let this = cx.entity().downgrade();
        let mut out = vec![
            button(
                "terminal-new",
                IconName::Plus,
                msg!("terminal-new-label"),
                Some("terminal.newTab"),
            )
            .on_click({
                let this = this.clone();
                move |_, window, cx| {
                    let _ = this.update(cx, |a, cx| a.new_terminal(None, window, cx));
                }
            })
            .into_any_element(),
            div()
                .child(
                    button(
                        "terminal-new-menu",
                        IconName::ChevronDown,
                        msg!("terminal-new-profiles"),
                        None,
                    )
                    .on_click(move |e: &gpui::ClickEvent, window, cx| {
                        let keyboard = e.is_keyboard();
                        let _ = this.update(cx, |a, cx| a.open_new_menu(keyboard, window, cx));
                    }),
                )
                .child(self.new_menu.clone())
                .into_any_element(),
            div()
                .w(px(1.0))
                .h(px(16.0))
                .mx(px(4.0))
                .bg(cx.global::<Theme>().palette.border)
                .into_any_element(),
        ];
        for (id, icon, label, axis) in [
            (
                "terminal-split-right",
                IconName::Columns2,
                msg!("terminal-tabs-splitRight"),
                Axis::Row,
            ),
            (
                "terminal-split-down",
                IconName::Rows2,
                msg!("terminal-tabs-splitDown"),
                Axis::Column,
            ),
        ] {
            let ws = ws.clone();
            out.push(
                button(
                    id,
                    icon,
                    label,
                    Some(if axis == Axis::Row {
                        "terminal.splitRight"
                    } else {
                        "terminal.splitDown"
                    }),
                )
                .on_click(move |_, window, cx| ws.update(cx, |w, cx| w.split(surface, axis, window, cx)))
                .into_any_element(),
            );
        }
        let (icon, label) = if zoomed {
            (IconName::Minimize2, msg!("terminal-tabs-restoreSize"))
        } else {
            (IconName::Maximize2, msg!("terminal-tabs-zoom"))
        };
        let zoom_ws = ws.clone();
        out.push(
            button("terminal-zoom", icon, label, Some("terminal.zoom"))
                .disabled(!splits)
                .on_click(move |_, window, cx| zoom_ws.update(cx, |w, cx| w.toggle_zoom(surface, window, cx)))
                .into_any_element(),
        );
        let asked = ws.clone();
        out.push(
            button(
                "terminal-explain",
                IconName::Sparkles,
                msg!("terminal-explain"),
                None,
            )
            .on_click(move |_, window, cx| {
                let view = asked.read(cx).active_view(surface).cloned();
                if let Some(view) = view {
                    view.update(cx, |v, cx| v.explain(window, cx));
                }
            })
            .into_any_element(),
        );
        out.push(
            button(
                "terminal-search",
                IconName::Search,
                msg!("terminal-search-open"),
                None,
            )
            .on_click(move |_, window, cx| {
                let view = ws.read(cx).active_view(surface).cloned();
                if let Some(view) = view {
                    view.update(cx, |v, cx| v.open_search(window, cx));
                }
            })
            .into_any_element(),
        );
        let tells = self.workspace.read(cx).active_view(surface).is_some_and(|v| {
            // The marks of the shell: without them there is no list.
            v.read(cx).session().tells()
        });
        if tells {
            let this = cx.entity().downgrade();
            out.push(
                div()
                    .child(
                        button(
                            "terminal-history",
                            IconName::History,
                            msg!("terminal-history-label"),
                            None,
                        )
                        .on_click(move |e: &gpui::ClickEvent, window, cx| {
                            let keyboard = e.is_keyboard();
                            let _ = this.update(cx, |a, cx| a.open_history(keyboard, window, cx));
                        }),
                    )
                    .child(self.history_menu.clone())
                    .into_any_element(),
            );
        }
        out
    }

    /// The last commands of the active terminal, newest first; one no
    /// longer in the output cannot be shown.
    fn open_history(&mut self, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.workspace.read(cx).active_view(self.surface).cloned() else {
            return;
        };
        let session = view.read(cx).session().clone();
        let kept = session.commands_kept();
        let mut entries: Vec<MenuEntry> = session
            .commands()
            .iter()
            .rev()
            .take(HISTORY)
            .map(|c| {
                let icon = match c.exit {
                    _ if c.ended.is_none() => IconName::LoaderCircle,
                    Some(code) if code != 0 => IconName::X,
                    _ => IconName::Check,
                };
                MenuEntry::Item(
                    MenuItem::new(
                        SharedString::from(c.id.to_string()),
                        super::view::command_text(c, cx),
                    )
                    .icon(icon)
                    .disabled(!kept.contains(&c.id)),
                )
            })
            .collect();
        if entries.is_empty() {
            entries.push(MenuEntry::Label(msg!("terminal-history-empty").into()));
        }
        self.history_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_below(keyboard, window, cx);
        });
    }

    fn on_history_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.workspace.read(cx).active_view(self.surface).cloned() else {
            return;
        };
        if let Ok(id) = chosen.0.parse() {
            view.update(cx, |v, cx| v.show_command(id, cx));
        }
        let handle = view.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
    }

    fn pane(
        &self,
        w: &TerminalWorkspace,
        tab: &str,
        node: &Node,
        path: Vec<usize>,
        theme: &Theme,
    ) -> AnyElement {
        match node {
            Node::Leaf(id) => {
                let ws = self.workspace.clone();
                let session = id.clone();
                div()
                    .size_full()
                    .min_w_0()
                    .min_h_0()
                    .capture_any_mouse_down(move |_, _, cx| {
                        ws.update(cx, |w, cx| w.set_active_pane(&session, cx));
                    })
                    .when_some(w.view(id).cloned(), ParentElement::child)
                    .into_any_element()
            }
            Node::Split {
                axis,
                children,
                sizes,
            } => {
                let row = *axis == Axis::Row;
                let key = format!("terminal-split-{tab}-{path:?}");
                let mut el = div()
                    .id(ElementId::Name(key.clone().into()))
                    .flex()
                    .size_full()
                    .min_w_0()
                    .min_h_0()
                    .when(!row, Styled::flex_col);
                let count = children.len();
                for (i, (child, size)) in children.iter().zip(sizes).enumerate() {
                    let mut child_path = path.clone();
                    child_path.push(i);
                    el = el.child(
                        div()
                            .flex_basis(relative(*size))
                            .flex_grow(1.0)
                            .flex_shrink(1.0)
                            .min_w_0()
                            .min_h_0()
                            .overflow_hidden()
                            .child(self.pane(w, tab, child, child_path, theme)),
                    );
                    if i + 1 < count {
                        el = el.child(self.border(tab, &path, i, row, theme));
                    }
                }
                let ws = self.workspace.clone();
                let (tab_id, own) = (tab.to_string(), path);
                el.on_drag_move::<BorderDrag>(move |event, _, cx| {
                    let BorderDrag(t, p, index) = event.drag(cx).clone();
                    if t != tab_id || p != own {
                        return;
                    }
                    let b = event.bounds;
                    let position = if row {
                        (f32::from(event.event.position.x) - f32::from(b.origin.x))
                            / f32::from(b.size.width).max(1.0)
                    } else {
                        (f32::from(event.event.position.y) - f32::from(b.origin.y))
                            / f32::from(b.size.height).max(1.0)
                    };
                    ws.update(cx, |w, cx| w.move_border(&t, &p, index, position, cx));
                })
                .into_any_element()
            }
        }
    }

    /// The panes of a split tab, on its right: one click reaches a pane, or
    /// closes it without the others.
    fn pane_list(&self, w: &TerminalWorkspace, tab: &Tab, theme: &Theme, cx: &App) -> Option<AnyElement> {
        let leaves = tab.root.leaves();
        if leaves.len() < 2 {
            return None;
        }
        let p = theme.palette;
        let rows = leaves.into_iter().filter_map(|id| {
            let session = w.services().terminals.get(id).ok()?;
            let title = tab_title(&session, cx);
            let program = w.program(id).map(str::to_string);
            let active = tab.active == id;
            let (focus, close) = (self.workspace.clone(), self.workspace.clone());
            let (shown, closed) = (id.to_string(), id.to_string());
            let name = title.clone();
            Some(
                div()
                    .id(ElementId::Name(format!("terminal-pane-{id}").into()))
                    .accessible(Role::ListItem, title.clone())
                    .aria_selected(active)
                    .tab_index(0)
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .pl(px(8.0))
                    .pr(px(4.0))
                    .h(px(30.0))
                    .cursor_pointer()
                    .text_size(text_px(text::XS.size))
                    .text_color(if active { p.text } else { p.text_muted })
                    .when(active, |d| d.bg(theme.accent_subtle()))
                    .hover(|s| s.bg(p.surface_hover))
                    .focus_visible(|s| s.bg(p.surface_hover))
                    .on_click(move |_, window, cx| {
                        focus.update(cx, |w, cx| w.focus(&shown, window, cx));
                    })
                    .child(Icon::new(IconName::SquareTerminal).size(IconSize::Sm))
                    .child(div().flex_1().min_w_0().truncate().child(title))
                    .children(program.map(|program| {
                        div()
                            .flex_none()
                            .max_w(px(60.0))
                            .truncate()
                            .text_color(p.text_faint)
                            .child(program)
                    }))
                    .child(
                        IconButton::new(
                            ElementId::Name(format!("terminal-pane-close-{id}").into()),
                            IconName::X,
                            msg!("terminal-panes-close", name = name),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Xs)
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            close.update(cx, |w, cx| w.close(&closed, window, cx));
                        }),
                    ),
            )
        });
        Some(
            div()
                .id("terminal-panes")
                .accessible(Role::List, t(&msg!("terminal-panes-label"), cx))
                .flex()
                .flex_col()
                .flex_none()
                .w(px(PANE_LIST))
                .h_full()
                .border_l_1()
                .border_color(p.border)
                .bg(p.bg_subtle)
                .overflow_y_scroll()
                .children(rows)
                .into_any_element(),
        )
    }

    fn border(&self, tab: &str, path: &[usize], index: usize, row: bool, theme: &Theme) -> AnyElement {
        let accent = theme.accent.color;
        let drag = BorderDrag(tab.to_string(), path.to_vec(), index);
        let ws = self.workspace.clone();
        let keys = drag.clone();
        div()
            .id(ElementId::Name(
                format!("terminal-border-{tab}-{path:?}-{index}").into(),
            ))
            .accessible(Role::Splitter, self.divider.clone())
            .tab_index(0)
            .relative()
            .flex_shrink_0()
            .bg(theme.palette.border)
            .map(|d| {
                if row {
                    d.w(px(1.0)).h_full()
                } else {
                    d.h(px(1.0)).w_full()
                }
            })
            .hover(move |s| s.bg(accent))
            .focus_visible(move |s| s.bg(accent))
            .on_key_down(move |event: &KeyDownEvent, _, cx| {
                let delta = match (event.keystroke.key.as_str(), row) {
                    ("left", true) | ("up", false) => -KEY_STEP,
                    ("right", true) | ("down", false) => KEY_STEP,
                    _ => return,
                };
                cx.stop_propagation();
                let BorderDrag(t, p, i) = keys.clone();
                ws.update(cx, |w, cx| {
                    let Some(tab) = w.all_tabs().iter().find(|x| x.id == t) else {
                        return;
                    };
                    let Some(Node::Split { sizes, .. }) = tab.root.at(&p) else {
                        return;
                    };
                    let border: f32 = sizes.iter().take(i + 1).sum();
                    w.move_border(&t, &p, i, border + delta, cx);
                });
            })
            .child(
                div()
                    .id("grip")
                    .absolute()
                    .map(|d| {
                        if row {
                            d.top_0().bottom_0().left(px(-3.0)).w(px(7.0)).cursor_col_resize()
                        } else {
                            d.left_0().right_0().top(px(-3.0)).h(px(7.0)).cursor_row_resize()
                        }
                    })
                    .on_drag(drag, |_, _, _, cx| cx.new(|_| NoPreview)),
            )
            .into_any_element()
    }

    fn empty(title: Msg, dialog: Option<Dialog>, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let dialog: Option<AnyElement> = match dialog {
            Some(Dialog::Confirm(c)) => Some(c.into_any_element()),
            Some(Dialog::Rename(r)) => Some(r.into_any_element()),
            Some(Dialog::Consent(c)) => Some(c.into_any_element()),
            None => None,
        };
        div()
            .flex()
            .size_full()
            .items_center()
            .justify_center()
            .child(
                EmptyState::new(IconName::SquareTerminal, title).action(
                    Button::new("terminal-empty-new", msg!("terminal-new-label"))
                        .variant(ButtonVariant::Secondary)
                        .icon(IconName::Plus)
                        .on_click(move |_, window, cx| {
                            let _ = this.update(cx, |a, cx| a.new_terminal(None, window, cx));
                        }),
                ),
            )
            .children(dialog)
            .into_any_element()
    }
}

impl Render for TerminalArea {
    #[allow(clippy::too_many_lines, reason = "the tabs, the panes and their states")]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let w = self.workspace.read(cx);
        if self.surface.window().is_none() && w.owner() != self.surface {
            let this = cx.entity().downgrade();
            return div()
                .flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(
                    EmptyState::new(IconName::SquareTerminal, msg!("terminal-elsewhere")).action(
                        Button::new("terminal-show-here", msg!("terminal-showHere"))
                            .variant(ButtonVariant::Secondary)
                            .on_click(move |_, _, cx| {
                                let _ = this.update(cx, TerminalArea::claim);
                            }),
                    ),
                )
                .into_any_element();
        }
        if w.tabs(self.surface).is_empty() {
            if self.surface == Surface::Bottom && !self.started {
                self.started = true;
                let surface = self.surface;
                self.workspace
                    .update(cx, |w, cx| w.ensure_one(surface, window, cx));
            }
            let w = self.workspace.read(cx);
            let title = w.error().map_or_else(
                || msg!("terminal-empty"),
                |e| {
                    // The manager knows no shell at all on this computer.
                    if e.code() == nexora_core::ErrorCode::UnsupportedPlatform {
                        msg!("terminal-status-noShell")
                    } else {
                        Msg::error(e)
                    }
                },
            );
            let dialog = w.dialog(window).cloned();
            return Self::empty(title, dialog, cx);
        }
        self.started = true;
        let w = self.workspace.read(cx);
        let tabs = w.tabs(self.surface);
        let items: Vec<_> = tabs.iter().map(|t| Self::tab_item(w, t, cx)).collect();
        let front = w.active_tab(self.surface).cloned();
        let dialog = w.dialog(window).cloned();
        let ws = self.workspace.clone();
        let (select, close, reorder, rename) = (ws.clone(), ws.clone(), ws.clone(), ws.clone());
        let this = cx.entity().downgrade();
        let (zoomed, splits) = front
            .as_ref()
            .map_or((false, false), |t| (t.zoomed, t.root.leaves().len() > 1));
        let mut bar = TabBar::new("terminal-tabs", msg!("terminal-tabs-label"), items)
            .active(front.as_ref().map(|t| SharedString::from(t.id.clone())))
            .on_select(move |id, window, cx| select.update(cx, |w, cx| w.select_tab(id, window, cx)))
            .on_close(move |id, window, cx| close.update(cx, |w, cx| w.close_tab(id, window, cx)))
            .on_reorder(move |order, _, cx| reorder.update(cx, |w, cx| w.reorder(&order, cx)))
            .on_rename(move |id, window, cx| {
                rename.update(cx, |w, cx| {
                    if let Some(active) = w
                        .all_tabs()
                        .iter()
                        .find(|t| t.id == id.as_ref())
                        .map(|t| t.active.clone())
                    {
                        w.ask_rename(&active, window, cx);
                    }
                });
            })
            .on_menu(move |id, at, window, cx| {
                let _ = this.update(cx, |a, cx| a.open_tab_menu(id, at, window, cx));
            });
        for el in self.toolbar(zoomed, splits, cx) {
            bar = bar.end(el);
        }
        self.divider = t(&msg!("terminal-paneDivider"), cx);
        let w = self.workspace.read(cx);
        let body = front.as_ref().map(|tab| {
            if tab.zoomed {
                self.pane(w, &tab.id, &Node::Leaf(tab.active.clone()), Vec::new(), &theme)
            } else {
                self.pane(w, &tab.id, &tab.root, Vec::new(), &theme)
            }
        });
        let list = front.as_ref().and_then(|tab| self.pane_list(w, tab, &theme, cx));
        let ended = front
            .as_ref()
            .and_then(|t| w.services().terminals.get(&t.active).ok())
            .filter(|s| s.exit_code().is_some())
            .map(|s| s.id.clone());
        div()
            .id(match self.surface {
                Surface::Bottom => "terminal-area-bottom",
                Surface::Page => "terminal-area-page",
                Surface::Project(_) => "terminal-area-project",
                Surface::Window(_) => "terminal-area-window",
            })
            .accessible(Role::Group, t(&msg!("terminal-tabs-label"), cx))
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(bar)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_hidden()
                            .when_some(body, ParentElement::child),
                    )
                    .children(list),
            )
            .when_some(ended, |d, session| {
                let ws = self.workspace.clone();
                let surface = self.surface;
                d.child(
                    div()
                        .flex()
                        .justify_end()
                        .px(px(8.0))
                        .py(px(4.0))
                        .border_t_1()
                        .border_color(theme.palette.border)
                        .child(
                            Button::new("terminal-restart", msg!("terminal-restart"))
                                .variant(ButtonVariant::Secondary)
                                .size(ButtonSize::Sm)
                                .icon(IconName::RotateCw)
                                .on_click(move |_, window, cx| {
                                    ws.update(cx, |w, cx| w.restart(surface, &session, window, cx));
                                }),
                        ),
                )
            })
            .child(self.tab_menu.clone())
            .map(|d| match dialog {
                Some(Dialog::Confirm(c)) => d.child(c),
                Some(Dialog::Rename(r)) => d.child(r),
                Some(Dialog::Consent(c)) => d.child(c),
                None => d,
            })
            .into_any_element()
    }
}
