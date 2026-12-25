//! Menus: a dropdown menu opened by a button, and a context menu opened at
//! the pointer. Keyboard: Up and Down (wrapping), Home, End, Enter or Space
//! to run, Escape to close, a letter jumps to the next item starting with
//! it. The focus returns to where it was when the menu closes.

use crate::scroll::Scrollable as _;
use gpui::{
    Anchor, App, Context, EventEmitter, FocusHandle, Focusable, Global, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Pixels, Point, Render, Role, SharedString, StatefulInteractiveElement,
    Styled, WeakEntity, Window, anchored, deferred, div, prelude::FluentBuilder,
};
use nexora_i18n::Text;
use nexora_ui::a11y::Accessible;
use nexora_ui::fonts;
use nexora_ui::layers::dropdown_priority;
use nexora_ui::scale::px;
use nexora_ui::theme::{radius, text};

use crate::IconName;
use crate::icon::{Icon, IconSize};
use crate::kbd::KbdSequence;
use crate::style::{text_size, theme, tr};

/// An entry of a menu.
#[derive(Clone, Debug)]
pub enum MenuEntry {
    /// An action.
    Item(MenuItem),
    /// A line between groups.
    Separator,
    /// The title of the next group.
    Label(Text),
}

/// An action of a menu.
#[derive(Clone, Debug)]
pub struct MenuItem {
    /// Given back when chosen.
    pub id: SharedString,
    /// Its label.
    pub label: Text,
    /// An icon before the label.
    pub icon: Option<IconName>,
    /// An emoji before the label, in place of the icon.
    pub emoji: Option<&'static str>,
    /// The shortcut shown on the right (`Mod+Shift+P`).
    pub shortcut: Option<SharedString>,
    /// Destructive (red).
    pub danger: bool,
    /// Shown but not runnable.
    pub disabled: bool,
}

impl MenuItem {
    /// An item `id` labelled `label`.
    #[must_use]
    pub fn new(id: impl Into<SharedString>, label: impl Into<Text>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            emoji: None,
            shortcut: None,
            danger: false,
            disabled: false,
        }
    }

    /// An emoji.
    #[must_use]
    pub fn emoji(mut self, emoji: &'static str) -> Self {
        self.emoji = Some(emoji);
        self
    }

    /// An icon.
    #[must_use]
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The shortcut shown.
    #[must_use]
    pub fn shortcut(mut self, keys: impl Into<SharedString>) -> Self {
        self.shortcut = Some(keys.into());
        self
    }

    /// Destructive.
    #[must_use]
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// Not runnable.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl From<MenuItem> for MenuEntry {
    fn from(item: MenuItem) -> Self {
        MenuEntry::Item(item)
    }
}

/// An item was chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuChosen(pub SharedString);

/// The menu closed (chosen or dismissed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuClosed;

/// Where the menu shows.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Placement {
    /// Below its place in the layout (dropdown).
    Below,
    /// At a point of the window (context menu).
    At(Point<Pixels>),
}

/// The index of the next runnable item after `from` (wrapping), or before.
#[must_use]
pub fn next_item(entries: &[MenuEntry], from: Option<usize>, forward: bool) -> Option<usize> {
    let runnable: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| matches!(e, MenuEntry::Item(i) if !i.disabled))
        .map(|(i, _)| i)
        .collect();
    let (first, last) = (*runnable.first()?, *runnable.last()?);
    Some(match (from, forward) {
        (None, true) => first,
        (None, false) => last,
        (Some(at), true) => runnable.iter().copied().find(|&i| i > at).unwrap_or(first),
        (Some(at), false) => runnable.iter().rev().copied().find(|&i| i < at).unwrap_or(last),
    })
}

/// A menu. Place it next to the button that opens it (dropdown) or anywhere
/// in the view (context menu); it draws nothing while closed.
pub struct Menu {
    label: Text,
    entries: Vec<MenuEntry>,
    open: Option<Placement>,
    highlighted: Option<usize>,
    focus: FocusHandle,
    restore: Option<FocusHandle>,
}

impl std::fmt::Debug for Menu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Menu")
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

/// The last menu opened: the pointer rests on the button that opened it, its
/// tooltip must not cover the menu.
struct LastMenu(WeakEntity<Menu>);

impl Global for LastMenu {}

/// Whether a menu is open in the application.
pub(crate) fn any_open(cx: &App) -> bool {
    cx.try_global::<LastMenu>()
        .and_then(|m| m.0.upgrade())
        .is_some_and(|m| m.read(cx).is_open())
}

impl EventEmitter<MenuChosen> for Menu {}
impl EventEmitter<MenuClosed> for Menu {}

impl Menu {
    /// A closed menu named `label` (for screen readers).
    pub fn new(label: impl Into<Text>, entries: Vec<MenuEntry>, cx: &mut Context<Self>) -> Self {
        Self {
            label: label.into(),
            entries,
            open: None,
            highlighted: None,
            focus: cx.focus_handle(),
            restore: None,
        }
    }

    /// Whether it is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Replaces the entries.
    pub fn set_entries(&mut self, entries: Vec<MenuEntry>, cx: &mut Context<Self>) {
        self.entries = entries;
        self.highlighted = None;
        cx.notify();
    }

    /// Opens below its place in the layout (dropdown); the first item is
    /// highlighted when opened from the keyboard.
    pub fn open_below(&mut self, from_keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.show(Placement::Below, from_keyboard, window, cx);
    }

    /// Opens at `position` in the window (context menu).
    pub fn open_at(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.show(Placement::At(position), false, window, cx);
    }

    /// Opens or closes the dropdown.
    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_open() {
            self.close(window, cx);
        } else {
            self.open_below(false, window, cx);
        }
    }

    fn show(&mut self, placement: Placement, highlight: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_open() {
            self.restore = window.focused(cx);
        }
        self.open = Some(placement);
        let this = cx.entity().downgrade();
        cx.set_global(LastMenu(this));
        self.highlighted = if highlight {
            next_item(&self.entries, None, true)
        } else {
            None
        };
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Closes and gives the focus back.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open.take().is_none() {
            return;
        }
        if let Some(restore) = self.restore.take() {
            window.focus(&restore, cx);
        }
        cx.emit(MenuClosed);
        cx.notify();
    }

    fn run(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(MenuEntry::Item(item)) = self.entries.get(index) else {
            return;
        };
        if item.disabled {
            return;
        }
        let id = item.id.clone();
        self.close(window, cx);
        cx.emit(MenuChosen(id));
    }

    fn jump_to_letter(&mut self, letter: &str, cx: &mut Context<Self>) {
        let letter = letter.to_lowercase();
        let n = self.entries.len();
        let start = self.highlighted.map_or(0, |i| i + 1);
        let found = (0..n).map(|k| (start + k) % n).find(|&i| {
            matches!(&self.entries[i], MenuEntry::Item(item)
                if !item.disabled && tr(&item.label, cx).to_lowercase().starts_with(&letter))
        });
        if found.is_some() {
            self.highlighted = found;
            cx.notify();
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_open() {
            return;
        }
        let key = event.keystroke.key.as_str();
        match key {
            "down" | "up" => {
                self.highlighted = next_item(&self.entries, self.highlighted, key == "down");
                cx.notify();
            }
            "home" => {
                self.highlighted = next_item(&self.entries, None, true);
                cx.notify();
            }
            "end" => {
                self.highlighted = next_item(&self.entries, None, false);
                cx.notify();
            }
            "enter" | "space" => {
                if let Some(i) = self.highlighted {
                    self.run(i, window, cx);
                }
            }
            "escape" | "tab" => self.close(window, cx),
            _ if key.chars().count() == 1 && !event.keystroke.modifiers.control => {
                self.jump_to_letter(key, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Focusable for Menu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Menu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(placement) = self.open else {
            return div().into_any_element();
        };
        let theme = theme(cx);
        let mut items = self.entries.iter();
        let icons = items.any(|e| matches!(e, MenuEntry::Item(i) if i.icon.is_some()));
        let rows: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .map(|(i, entry)| match entry {
                MenuEntry::Separator => div()
                    .my(px(4.0))
                    .h(px(1.0))
                    .bg(theme.palette.border)
                    .into_any_element(),
                MenuEntry::Label(label) => text_size(div(), text::XS2)
                    .px(px(8.0))
                    .pt(px(6.0))
                    .pb(px(2.0))
                    .text_color(theme.palette.text_faint)
                    .child(tr(label, cx))
                    .into_any_element(),
                MenuEntry::Item(item) => {
                    let label = tr(&item.label, cx);
                    let highlighted = self.highlighted == Some(i);
                    let color = if item.danger {
                        theme.palette.danger
                    } else {
                        theme.palette.text
                    };
                    text_size(
                        div()
                            .id(i)
                            .accessible(Role::MenuItem, label.clone())
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .h(px(nexora_ui::scale::row(28.0)))
                            .px(px(8.0))
                            .rounded(px(radius::SM))
                            .text_color(color)
                            .when(item.disabled, |d| d.opacity(0.5))
                            .when(highlighted, |d| d.bg(theme.palette.surface_hover))
                            .when(!item.disabled, |d| {
                                d.cursor_pointer()
                                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                                        if this.highlighted != Some(i) {
                                            this.highlighted = Some(i);
                                            cx.notify();
                                        }
                                    }))
                                    .on_click(cx.listener(move |this, _, window, cx| this.run(i, window, cx)))
                            }),
                        text::SM,
                    )
                    .children(match (item.icon, item.emoji) {
                        (Some(icon), _) => {
                            Some(Icon::new(icon).size(IconSize::Sm).color(color).into_any_element())
                        }
                        (None, Some(emoji)) => {
                            Some(div().font_family(fonts::EMOJI).child(emoji).into_any_element())
                        }
                        // Aligned with those that have one.
                        (None, None) => icons.then(|| div().w(px(14.0)).into_any_element()),
                    })
                    .child(div().flex_1().child(label))
                    .when_some(item.shortcut.clone(), |d, keys| d.child(KbdSequence::new(keys)))
                    .into_any_element()
                }
            })
            .collect();
        let panel = div()
            .id("menu")
            .accessible(Role::Menu, tr(&self.label, cx))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .occlude()
            .min_w(px(200.0))
            .max_h(px(420.0))
            .overflow_y_scroll()
            .p(px(4.0))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(theme.palette.border)
            .bg(theme.palette.bg_elevated)
            .shadow_lg()
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .children(rows)
            .scrollbar();
        let anchor = match placement {
            Placement::Below => anchored().anchor(Anchor::TopLeft),
            Placement::At(position) => anchored().position(position).anchor(Anchor::TopLeft),
        };
        deferred(
            anchor
                .snap_to_window_with_margin(px(8.0))
                .child(div().mt(px(4.0)).child(panel)),
        )
        .with_priority(dropdown_priority(cx))
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries() -> Vec<MenuEntry> {
        vec![
            MenuEntry::Label(Text::data("Group")),
            MenuItem::new("a", Text::data("Open")).into(),
            MenuEntry::Separator,
            MenuItem::new("b", Text::data("Rename")).disabled(true).into(),
            MenuItem::new("c", Text::data("Delete")).danger().into(),
        ]
    }

    #[test]
    fn arrows_skip_labels_separators_and_disabled_items_and_wrap() {
        let e = entries();
        assert_eq!(next_item(&e, None, true), Some(1));
        assert_eq!(next_item(&e, Some(1), true), Some(4));
        assert_eq!(next_item(&e, Some(4), true), Some(1), "wraps");
        assert_eq!(next_item(&e, Some(1), false), Some(4));
        assert_eq!(next_item(&e, None, false), Some(4));
        assert_eq!(next_item(&[MenuEntry::Separator], None, true), None);
    }
}
