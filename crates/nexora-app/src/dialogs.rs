//! The dialogs of the shell: command palette, keyboard shortcuts and the
//! customisation of the sidebar.

use std::rc::Rc;

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Role, ScrollHandle, StatefulInteractiveElement, Styled,
    Subscription, WeakEntity, Window, div, prelude::FluentBuilder, px,
};
use nexora_i18n::msg;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::shortcuts::Scope;
use nexora_ui::text_input::{Changed, TextInput};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::choice::Switch;
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::kbd::KbdSequence;
use nexora_widgets::{Button, ButtonVariant, IconName};

use crate::commands::{Action, Command, rank};
use crate::layout::Layout;
use crate::nav::Page;
use crate::shell::AppShortcuts;

/// A dialog of the shell closed, optionally asking for an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DialogDone(pub Option<Action>);

pub(crate) fn scrim(theme: &Theme) -> gpui::Hsla {
    gpui::black().opacity(if theme.mode == nexora_ui::theme::Mode::Dark {
        0.6
    } else {
        0.35
    })
}

/// The command palette (Ctrl+K): every command, filtered by the text typed.
pub struct Palette {
    input: Entity<TextInput>,
    commands: Rc<Vec<Command>>,
    results: Vec<usize>,
    active: usize,
    scroll: ScrollHandle,
    _changed: Subscription,
}

impl std::fmt::Debug for Palette {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Palette")
            .field("results", &self.results)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<DialogDone> for Palette {}

impl Palette {
    /// Opens the palette over `commands`, the focus in its search field.
    pub fn new(commands: Rc<Vec<Command>>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            TextInput::new(
                msg!("commands-palette-label"),
                msg!("commands-palette-placeholder"),
                cx,
            )
        });
        let changed = cx.subscribe(&input, |this: &mut Self, _, _: &Changed, cx| {
            this.refilter(cx);
        });
        dialog::open(vec![input.focus_handle(cx)], window, cx);
        let results = (0..commands.len()).collect();
        Self {
            input,
            commands,
            results,
            active: 0,
            scroll: ScrollHandle::new(),
            _changed: changed,
        }
    }

    /// The commands shown, best first.
    #[must_use]
    pub fn results(&self) -> &[usize] {
        &self.results
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        let query = self.input.read(cx).text().to_string();
        let texts: Vec<String> = self
            .commands
            .iter()
            .map(|c| {
                let mut text = t(&c.title, cx).to_string();
                for word in c.keywords {
                    text.push(' ');
                    text.push_str(word);
                }
                text
            })
            .collect();
        self.results = rank(&texts, &query);
        self.active = 0;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    fn finish(action: Option<Action>, window: &mut Window, cx: &mut Context<Self>) {
        dialog::close(window, cx);
        cx.emit(DialogDone(action));
    }

    fn run(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let action = self
            .results
            .get(index)
            .and_then(|i| self.commands.get(*i))
            .map(|c| c.action);
        if action.is_some() {
            Self::finish(action, window, cx);
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.results.len();
        let step = |active: usize, forward: bool| {
            if count == 0 {
                0
            } else if forward {
                (active + 1) % count
            } else {
                (active + count - 1) % count
            }
        };
        match event.keystroke.key.as_str() {
            "down" => self.active = step(self.active, true),
            "up" => self.active = step(self.active, false),
            "pagedown" => self.active = (self.active + 8).min(count.saturating_sub(1)),
            "pageup" => self.active = self.active.saturating_sub(8),
            "enter" => {
                cx.stop_propagation();
                self.run(self.active, window, cx);
                return;
            }
            "escape" => {
                cx.stop_propagation();
                Self::finish(None, window, cx);
                return;
            }
            _ => return,
        }
        cx.stop_propagation();
        self.scroll.scroll_to_item(self.active);
        cx.notify();
    }
}

fn shortcut_of(id: &str, cx: &App) -> Option<String> {
    cx.try_global::<AppShortcuts>()
        .and_then(|s| s.0.get(id))
        .map(|s| s.keys.clone())
}

impl Render for Palette {
    #[allow(clippy::too_many_lines, reason = "one tree: search field, groups and rows")]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let label = t(&msg!("commands-palette-label"), cx);
        let grouped = self.input.read(cx).text().trim().is_empty();
        let mut rows: Vec<gpui::AnyElement> = Vec::new();
        let mut last_group: Option<&str> = None;
        for (position, index) in self.results.iter().enumerate() {
            let Some(command) = self.commands.get(*index) else {
                continue;
            };
            if grouped && last_group != Some(command.group.key()) {
                last_group = Some(command.group.key());
                rows.push(
                    div()
                        .px(px(8.0))
                        .pt(px(8.0))
                        .pb(px(4.0))
                        .text_size(px(text::XS.size))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.palette.text_faint)
                        .child(t(&command.group, cx))
                        .into_any_element(),
                );
            }
            let active = position == self.active;
            let title = t(&command.title, cx);
            let keys = shortcut_of(&command.id, cx);
            rows.push(
                div()
                    .id(("command", position))
                    .accessible(Role::ListBoxOption, title.clone())
                    .aria_selected(active)
                    .when(active, StatefulInteractiveElement::aria_active_descendant)
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .h(px(32.0))
                    .px(px(8.0))
                    .rounded(px(radius::MD))
                    .when(active, |d| d.bg(theme.palette.surface_hover))
                    .hover(|s| s.bg(theme.palette.surface_hover))
                    .child(
                        Icon::new(command.icon)
                            .size(IconSize::Sm)
                            .color(theme.palette.text_muted),
                    )
                    .child(div().flex_1().truncate().child(title))
                    .when_some(keys, |d, keys| d.child(KbdSequence::new(keys)))
                    .on_click(cx.listener(move |this, _, window, cx| this.run(position, window, cx)))
                    .into_any_element(),
            );
        }
        let empty = rows.is_empty();
        let panel = div()
            .id("palette")
            .accessible(Role::Dialog, label.clone())
            .occlude()
            .self_start()
            .mt(px(72.0))
            .w(px(640.0))
            .max_w_full()
            .flex()
            .flex_col()
            .rounded(px(radius::LG))
            .border_1()
            .border_color(theme.palette.border)
            .bg(theme.palette.bg_elevated)
            .shadow_xl()
            .text_color(theme.palette.text)
            .text_size(px(text::SM.size))
            .capture_key_down(cx.listener(Self::on_key))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(44.0))
                    .px(px(12.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .text_size(px(text::BASE.size))
                    .child(
                        Icon::new(IconName::Search)
                            .size(IconSize::Md)
                            .color(theme.palette.text_faint),
                    )
                    .child(div().flex_1().child(self.input.clone())),
            )
            .child(
                div()
                    .id("palette-list")
                    .accessible(Role::ListBox, label)
                    .track_scroll(&self.scroll)
                    .overflow_y_scroll()
                    .max_h(px(420.0))
                    .p(px(4.0))
                    .when(empty, |d| {
                        d.child(
                            div()
                                .py(px(24.0))
                                .flex()
                                .justify_center()
                                .text_color(theme.palette.text_faint)
                                .child(t(&msg!("commands-palette-empty"), cx)),
                        )
                    })
                    .children(rows),
            );
        nexora_ui::layers::modal(window, scrim(&theme), panel)
    }
}

/// Every registered shortcut, by scope.
pub struct ShortcutsHelp {
    close: FocusHandle,
    commands: Rc<Vec<Command>>,
}

impl std::fmt::Debug for ShortcutsHelp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShortcutsHelp").finish_non_exhaustive()
    }
}

impl EventEmitter<DialogDone> for ShortcutsHelp {}

impl ShortcutsHelp {
    /// Opens the list; the shortcuts are named after their command.
    pub fn new(commands: Rc<Vec<Command>>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let close = cx.focus_handle();
        dialog::open(vec![close.clone()], window, cx);
        Self { close, commands }
    }
}

impl Render for ShortcutsHelp {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let scopes = [
            (Scope::Global, msg!("shell-shortcutsHelp-global")),
            (Scope::View, msg!("shell-shortcutsHelp-view")),
            (Scope::Terminal, msg!("shell-shortcutsHelp-terminal")),
            (Scope::Dialog, msg!("shell-shortcutsHelp-dialog")),
        ];
        let list: Vec<(Scope, String, String)> = cx.try_global::<AppShortcuts>().map_or_default(|s| {
            s.0.list()
                .iter()
                .map(|s| {
                    let label = self
                        .commands
                        .iter()
                        .find(|c| c.id == s.id)
                        .map_or_else(|| s.id.clone(), |c| t(&c.title, cx).to_string());
                    (s.scope, label, s.keys.clone())
                })
                .collect()
        });
        let mut body = div().flex().flex_col().gap(px(16.0));
        for (scope, title) in scopes {
            let mut entries: Vec<&(Scope, String, String)> = list.iter().filter(|e| e.0 == scope).collect();
            if entries.is_empty() {
                continue;
            }
            entries.sort_by(|a, b| a.1.cmp(&b.1));
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .mb(px(4.0))
                            .text_size(px(text::XS.size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.palette.text_faint)
                            .child(t(&title, cx)),
                    )
                    .children(entries.into_iter().map(|(_, label, keys)| {
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(16.0))
                            .h(px(32.0))
                            .border_b_1()
                            .border_color(theme.palette.border)
                            .child(label.clone())
                            .child(KbdSequence::new(keys.clone()))
                    })),
            );
        }
        let this = cx.entity().downgrade();
        Dialog::new(msg!("shell-shortcutsHelp-title"))
            .size(DialogSize::Md)
            .close_button(&self.close)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |_, cx| {
                    dialog::close(window, cx);
                    cx.emit(DialogDone(None));
                });
            })
            .body(body)
    }
}

/// An entry of the sidebar being dragged in [`CustomizeSidebar`].
#[derive(Clone, Copy, Debug)]
struct DraggedEntry(Page);

/// Focus handles of an entry of [`CustomizeSidebar`].
#[derive(Debug)]
struct EntryFocus {
    grip: FocusHandle,
    switch: FocusHandle,
}

/// Reorders (drag, or the arrows on the handle) and hides the sidebar
/// entries; changes apply at once.
pub struct CustomizeSidebar {
    shell: WeakEntity<crate::shell::Shell>,
    focus: Vec<(Page, EntryFocus)>,
    reset: FocusHandle,
    done: FocusHandle,
}

impl std::fmt::Debug for CustomizeSidebar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CustomizeSidebar").finish_non_exhaustive()
    }
}

impl EventEmitter<DialogDone> for CustomizeSidebar {}

impl CustomizeSidebar {
    /// Opens the dialog over the layout of `shell`.
    pub fn new(
        shell: WeakEntity<crate::shell::Shell>,
        layout: &Layout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = Page::ALL
            .iter()
            .map(|p| {
                (
                    *p,
                    EntryFocus {
                        grip: cx.focus_handle(),
                        switch: cx.focus_handle(),
                    },
                )
            })
            .collect();
        let this = Self {
            shell,
            focus,
            reset: cx.focus_handle(),
            done: cx.focus_handle(),
        };
        dialog::open(this.focus_order_of(layout), window, cx);
        // The first handle (a grip) gets the focus; the switches are the
        // usual entry point.
        if let Some(first) = this.focus.first() {
            window.focus(&first.1.switch, cx);
        }
        this
    }

    fn layout(&self, cx: &App) -> Layout {
        self.shell
            .upgrade()
            .map_or_default(|s| s.read(cx).layout().clone())
    }

    fn handles(&self, page: Page) -> Option<&EntryFocus> {
        self.focus.iter().find(|(p, _)| *p == page).map(|(_, f)| f)
    }

    fn focus_order(&self, cx: &App) -> Vec<FocusHandle> {
        self.focus_order_of(&self.layout(cx))
    }

    fn focus_order_of(&self, layout: &Layout) -> Vec<FocusHandle> {
        let mut handles = Vec::new();
        for page in layout.entries() {
            if let Some(f) = self.handles(page) {
                handles.push(f.grip.clone());
                if !page.locked() {
                    handles.push(f.switch.clone());
                }
            }
        }
        handles.extend([self.reset.clone(), self.done.clone()]);
        handles
    }

    fn edit(&mut self, change: impl FnOnce(&mut Layout), cx: &mut Context<Self>) {
        if let Some(shell) = self.shell.upgrade() {
            shell.update(cx, |s, cx| s.edit_layout(change, cx));
        }
        dialog::set_focus_order(self.focus_order(cx), cx);
        cx.notify();
    }

    fn finish(window: &mut Window, cx: &mut Context<Self>) {
        dialog::close(window, cx);
        cx.emit(DialogDone(None));
    }
}

impl Render for CustomizeSidebar {
    #[allow(
        clippy::too_many_lines,
        reason = "one tree: rows with handle and switch, footer"
    )]
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let layout = self.layout(cx);
        let rows = layout.entries().into_iter().filter_map(|page| {
            let focus = self.handles(page)?;
            let label = t(&page.label(), cx);
            let hidden = layout.is_hidden(page);
            let move_label = t(&msg!("shell-customizeSidebar-move", item = label.to_string()), cx);
            let preview = label.clone();
            Some(
                div()
                    .id(("entry", page as usize))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(36.0))
                    .px(px(6.0))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(theme.palette.border)
                    .bg(theme.palette.bg_elevated)
                    .on_drag(
                        DraggedEntry(page),
                        nexora_ui::dnd::label_preview(move |_: &DraggedEntry| preview.clone()),
                    )
                    .drag_over::<DraggedEntry>(move |s, _, _, _| s.border_color(theme.accent.color))
                    .on_drop(cx.listener(move |this, dragged: &DraggedEntry, _, cx| {
                        this.edit(|l| l.move_entry(dragged.0, page), cx);
                    }))
                    .child(
                        div()
                            .id(("grip", page as usize))
                            .accessible(Role::Button, move_label)
                            .track_focus(&focus.grip)
                            .cursor_grab()
                            .p(px(2.0))
                            .rounded(px(radius::SM))
                            .text_color(theme.palette.text_faint)
                            .hover(|s| s.text_color(theme.palette.text))
                            .focus_visible(|s| s.bg(theme.palette.surface_hover))
                            .child(Icon::new(IconName::GripVertical).size(IconSize::Sm))
                            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                                let step = match event.keystroke.key.as_str() {
                                    "up" => -1,
                                    "down" => 1,
                                    _ => return,
                                };
                                cx.stop_propagation();
                                this.edit(|l| l.shift_entry(page, step), cx);
                                // The handle keeps the focus as the row moves.
                                if let Some(f) = this.handles(page) {
                                    window.focus(&f.grip, cx);
                                }
                            })),
                    )
                    .child(
                        Icon::new(page.icon())
                            .size(IconSize::Sm)
                            .color(theme.palette.text_muted),
                    )
                    .child(
                        div().flex_1().child(
                            Switch::new(("switch", page as usize), page.label(), !hidden)
                                .track_focus(&focus.switch)
                                .disabled(page.locked())
                                .on_change({
                                    let this = cx.entity().downgrade();
                                    move |visible, _, cx| {
                                        let _ = this.update(cx, |this, cx| {
                                            this.edit(|l| l.set_hidden(page, !visible), cx);
                                        });
                                    }
                                }),
                        ),
                    ),
            )
        });
        let this = cx.entity().downgrade();
        let footer = div()
            .flex()
            .w_full()
            .gap(px(8.0))
            .child(
                Button::new("reset", msg!("shell-customizeSidebar-reset"))
                    .variant(ButtonVariant::Ghost)
                    .track_focus(&self.reset)
                    .on_click(cx.listener(|this, _, _, cx| this.edit(Layout::reset_sidebar, cx))),
            )
            .child(div().flex_1())
            .child(
                Button::new("done", msg!("shell-customizeSidebar-done"))
                    .variant(ButtonVariant::Primary)
                    .track_focus(&self.done)
                    .on_click(cx.listener(|_, _, window, cx| Self::finish(window, cx))),
            );
        Dialog::new(msg!("shell-customizeSidebar-title"))
            .description(msg!("shell-customizeSidebar-description"))
            .size(DialogSize::Sm)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |_, cx| Self::finish(window, cx));
            })
            .body(div().flex().flex_col().gap(px(4.0)).children(rows))
            .footer(footer)
    }
}
