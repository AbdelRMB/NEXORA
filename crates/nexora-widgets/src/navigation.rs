//! Navigation and structure: content tabs, the editor-like tab strip, the
//! header of a view and scrollbars.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Axis, Bounds, ElementId, Empty, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ListState, MouseButton, ParentElement, Pixels, Point, Render, RenderOnce, Role,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, div, point,
    prelude::FluentBuilder,
};
use nexora_i18n::{Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::scale::px;
use nexora_ui::theme::{radius, text};

use crate::IconName;
use crate::button::{ButtonSize, ButtonVariant, IconButton};
use crate::icon::{Icon, IconSize};
use crate::style::{ring, text_size, theme, tr};

/// A selection by value (tabs).
pub type OnSelect = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// A tab.
#[derive(Clone, Debug)]
pub struct TabItem {
    /// Given back when chosen.
    pub value: SharedString,
    /// Its label.
    pub label: Text,
    /// An icon before it.
    pub icon: Option<IconName>,
}

impl TabItem {
    /// A tab `value` labelled `label`.
    #[must_use]
    pub fn new(value: impl Into<SharedString>, label: impl Into<Text>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            icon: None,
        }
    }

    /// An icon.
    #[must_use]
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// The look of [`Tabs`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabsVariant {
    /// Underlined, on a bottom border.
    #[default]
    Line,
    /// Filled pills.
    Pill,
}

/// The index reached by a navigation key in a row of `len` items, wrapping.
#[must_use]
pub fn tab_target(key: &str, index: usize, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    match key {
        "right" => Some((index + 1) % len),
        "left" => Some((index + len - 1) % len),
        "home" => Some(0),
        "end" => Some(len - 1),
        _ => None,
    }
}

/// Content tabs (settings pages, project views); the arrow keys move
/// between them. The view draws the content of the selected one.
#[derive(IntoElement)]
pub struct Tabs {
    id: ElementId,
    label: Text,
    items: Vec<TabItem>,
    value: SharedString,
    variant: TabsVariant,
    on_select: Option<OnSelect>,
}

impl std::fmt::Debug for Tabs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tabs")
            .field("value", &self.value)
            .finish_non_exhaustive()
    }
}

impl Tabs {
    /// Tabs named `label` (for screen readers), `value` selected.
    #[must_use]
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<Text>,
        items: Vec<TabItem>,
        value: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            items,
            value: value.into(),
            variant: TabsVariant::Line,
            on_select: None,
        }
    }

    /// The look.
    #[must_use]
    pub fn variant(mut self, variant: TabsVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Called with the value of the chosen tab.
    #[must_use]
    pub fn on_select(mut self, handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Tabs {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let ring = ring(&theme);
        let line = self.variant == TabsVariant::Line;
        let values: Rc<[SharedString]> = self.items.iter().map(|i| i.value.clone()).collect();
        let current = values.iter().position(|v| *v == self.value).unwrap_or(0);
        let tabs: Vec<_> = self
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let active = item.value == self.value;
                let label = tr(&item.label, cx);
                let (select, keys) = (self.on_select.clone(), self.on_select.clone());
                let (value, values) = (item.value.clone(), values.clone());
                text_size(
                    div()
                        .id(i)
                        .accessible(Role::Tab, label.clone())
                        .aria_selected(active)
                        .tab_index(if active { 0 } else { -1 })
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(8.0))
                        .font_weight(FontWeight::MEDIUM)
                        .cursor_pointer()
                        .text_color(if active {
                            theme.palette.text
                        } else {
                            theme.palette.text_muted
                        })
                        .hover(|s| s.text_color(theme.palette.text))
                        .map(|d| {
                            if line {
                                d.h(px(32.0)).border_b_2().border_color(if active {
                                    theme.accent.color.into()
                                } else {
                                    gpui::transparent_black()
                                })
                            } else {
                                d.h(px(24.0))
                                    .rounded(px(radius::MD))
                                    .when(active, |d| d.bg(theme.palette.surface))
                            }
                        })
                        .focus_visible(move |s| s.border_color(ring).bg(ring.opacity(0.15)))
                        .on_click(move |_, window, cx| {
                            if let Some(select) = &select {
                                select(&value, window, cx);
                            }
                        })
                        .on_key_down(move |event: &KeyDownEvent, window, cx| {
                            let target = tab_target(&event.keystroke.key, current, values.len());
                            if let (Some(target), Some(keys)) = (target, &keys) {
                                cx.stop_propagation();
                                keys(&values[target], window, cx);
                            }
                        }),
                    text::SM,
                )
                .when_some(item.icon, |d, icon| d.child(Icon::new(icon).size(IconSize::Sm)))
                .child(label)
            })
            .collect();
        div()
            .id(self.id)
            .accessible(Role::TabList, tr(&self.label, cx))
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(4.0))
            .overflow_x_scroll()
            .map(|d| {
                if line {
                    d.px(px(8.0)).border_b_1().border_color(theme.palette.border)
                } else {
                    d.p(px(4.0))
                }
            })
            .children(tabs)
    }
}

/// A tab of a [`TabBar`].
#[derive(Clone, Debug)]
pub struct TabBarItem {
    /// Its identifier.
    pub id: SharedString,
    /// Its label (often data: a file or a terminal name).
    pub label: Text,
    /// An icon before it.
    pub icon: Option<IconName>,
    /// Can be closed (default true).
    pub closable: bool,
    /// A state shown after the label.
    pub mark: Option<TabMark>,
    /// Shown in italics: a preview, replaced by the next one.
    pub italic: bool,
}

/// A state shown after the label of a [`TabBarItem`].
#[derive(Clone, Debug, PartialEq)]
pub enum TabMark {
    /// Something runs: an accent dot, the text in its tooltip.
    Busy(Text),
    /// Ended with this code: green for 0, red otherwise.
    Exit(i32, Text),
    /// New content in the background: a blue dot, the text in its tooltip.
    Unread(Text),
    /// Changes not saved: an orange dot, the text in its tooltip.
    Modified(Text),
}

impl TabBarItem {
    /// A closable tab.
    #[must_use]
    pub fn new(id: impl Into<SharedString>, label: impl Into<Text>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            closable: true,
            mark: None,
            italic: false,
        }
    }

    /// Whether it is shown in italics.
    #[must_use]
    pub fn italic(mut self, italic: bool) -> Self {
        self.italic = italic;
        self
    }

    /// An icon.
    #[must_use]
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Whether it can be closed.
    #[must_use]
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// A state after the label.
    #[must_use]
    pub fn mark(mut self, mark: Option<TabMark>) -> Self {
        self.mark = mark;
        self
    }
}

/// The order of `ids` after moving `from` to the place of `to`.
#[must_use]
pub fn reordered(ids: &[SharedString], from: &SharedString, to: &SharedString) -> Option<Vec<SharedString>> {
    let a = ids.iter().position(|i| i == from)?;
    let b = ids.iter().position(|i| i == to)?;
    if a == b {
        return None;
    }
    let mut out = ids.to_vec();
    let moved = out.remove(a);
    out.insert(b, moved);
    Some(out)
}

/// A tab being dragged in a [`TabBar`].
#[derive(Clone, Debug)]
pub struct DraggedTab {
    bar: ElementId,
    id: SharedString,
}

impl DraggedTab {
    /// The identifier of the tab.
    #[must_use]
    pub fn id(&self) -> &SharedString {
        &self.id
    }
}

/// A new order of tabs.
pub type OnReorder = Rc<dyn Fn(Vec<SharedString>, &mut Window, &mut App)>;

/// The context menu of a tab is asked for, at a position of the window.
pub type OnTabMenu = Rc<dyn Fn(&SharedString, Point<Pixels>, &mut Window, &mut App)>;

/// An editor-like tab strip (terminals, files): close with the button, a
/// middle click or Delete; reorder by dragging, or Ctrl+Shift+arrows.
#[derive(IntoElement)]
pub struct TabBar {
    id: ElementId,
    label: Text,
    items: Vec<TabBarItem>,
    active: Option<SharedString>,
    on_select: Option<OnSelect>,
    on_close: Option<OnSelect>,
    on_reorder: Option<OnReorder>,
    on_rename: Option<OnSelect>,
    on_menu: Option<OnTabMenu>,
    on_receive: Option<OnSelect>,
    end: Vec<AnyElement>,
}

impl std::fmt::Debug for TabBar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TabBar")
            .field("active", &self.active)
            .finish_non_exhaustive()
    }
}

impl TabBar {
    /// A tab strip named `label`.
    #[must_use]
    pub fn new(id: impl Into<ElementId>, label: impl Into<Text>, items: Vec<TabBarItem>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            items,
            active: None,
            on_select: None,
            on_close: None,
            on_reorder: None,
            on_rename: None,
            on_menu: None,
            on_receive: None,
            end: Vec::new(),
        }
    }

    /// A tab is double-clicked (or F2 is pressed on it): rename it.
    #[must_use]
    pub fn on_rename(mut self, handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_rename = Some(Rc::new(handler));
        self
    }

    /// A tab is right-clicked (or Shift+F10 is pressed on it).
    #[must_use]
    pub fn on_menu(
        mut self,
        handler: impl Fn(&SharedString, Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_menu = Some(Rc::new(handler));
        self
    }

    /// A tab dragged from another strip is dropped on this one.
    #[must_use]
    pub fn on_receive(mut self, handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_receive = Some(Rc::new(handler));
        self
    }

    /// Buttons after the tabs, on the right of the strip.
    #[must_use]
    pub fn end(mut self, element: impl IntoElement) -> Self {
        self.end.push(element.into_any_element());
        self
    }

    /// The active tab.
    #[must_use]
    pub fn active(mut self, id: Option<SharedString>) -> Self {
        self.active = id;
        self
    }

    /// A tab is chosen.
    #[must_use]
    pub fn on_select(mut self, handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }

    /// A tab is closed.
    #[must_use]
    pub fn on_close(mut self, handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }

    /// The tabs are reordered (omit to disable reordering).
    #[must_use]
    pub fn on_reorder(
        mut self,
        handler: impl Fn(Vec<SharedString>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_reorder = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for TabBar {
    #[allow(clippy::too_many_lines, reason = "one tab with its keys, mouse and drag")]
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let ring = ring(&theme);
        let ids: Rc<[SharedString]> = self.items.iter().map(|i| i.id.clone()).collect();
        let tabs: Vec<_> = self
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let active = self.active.as_ref() == Some(&item.id);
                let label = tr(&item.label, cx);
                let id = item.id.clone();
                let close = self.on_close.clone().filter(|_| item.closable);
                let select = self.on_select.clone();
                let reorder = self.on_reorder.clone();
                let ids = ids.clone();
                let bar = self.id.clone();
                let close_button = close.clone().map(|close| {
                    let id = id.clone();
                    IconButton::new(
                        ("tab-close", index),
                        IconName::X,
                        msg!("ui-tabs-close", label = label.to_string()),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Xs)
                    .no_tooltip()
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        close(&id, window, cx);
                    })
                });
                text_size(
                    div()
                        .id(("tab", index))
                        .accessible(Role::Tab, label.clone())
                        .aria_selected(active)
                        .tab_index(if active { 0 } else { -1 })
                        .group("tab")
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(px(6.0))
                        .h(px(32.0))
                        .pl(px(12.0))
                        .pr(px(4.0))
                        .border_r_1()
                        .border_color(theme.palette.border)
                        .text_color(theme.palette.text_muted)
                        .hover(|s| s.text_color(theme.palette.text))
                        .when(active, |d| {
                            d.bg(theme.palette.bg)
                                .text_color(theme.palette.text)
                                .border_t_2()
                                .border_color(theme.accent.color)
                        })
                        .focus_visible(move |s| s.bg(ring.opacity(0.15)))
                        .on_click({
                            let (select, id) = (select.clone(), id.clone());
                            let rename = self.on_rename.clone();
                            move |event, window, cx| {
                                if event.click_count() == 2
                                    && let Some(rename) = &rename
                                {
                                    rename(&id, window, cx);
                                } else if let Some(select) = &select {
                                    select(&id, window, cx);
                                }
                            }
                        })
                        .when_some(self.on_menu.clone(), |d, menu| {
                            let id = id.clone();
                            d.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                                cx.stop_propagation();
                                menu(&id, event.position, window, cx);
                            })
                        })
                        .when_some(close.clone(), |d, close| {
                            let id = id.clone();
                            d.on_mouse_up(MouseButton::Middle, move |_, window, cx| close(&id, window, cx))
                        })
                        .on_key_down({
                            let (ids, id) = (ids.clone(), id.clone());
                            let (rename, menu) = (self.on_rename.clone(), self.on_menu.clone());
                            move |event: &KeyDownEvent, window, cx| {
                                let key = event.keystroke.key.as_str();
                                let m = event.keystroke.modifiers;
                                if m.control && m.shift && matches!(key, "left" | "right") {
                                    let target = tab_target(key, index, ids.len());
                                    if let (Some(reorder), Some(target)) = (&reorder, target)
                                        && let Some(order) = reordered(&ids, &id, &ids[target])
                                    {
                                        cx.stop_propagation();
                                        reorder(order, window, cx);
                                    }
                                } else if key == "f2" && !m.control && !m.alt {
                                    if let Some(rename) = &rename {
                                        cx.stop_propagation();
                                        rename(&id, window, cx);
                                    }
                                } else if key == "f10" && m.shift && !m.control {
                                    if let Some(menu) = &menu {
                                        cx.stop_propagation();
                                        menu(&id, window.mouse_position(), window, cx);
                                    }
                                } else if key == "delete" {
                                    if let Some(close) = &close {
                                        cx.stop_propagation();
                                        close(&id, window, cx);
                                    }
                                } else if let (Some(target), Some(select)) =
                                    (tab_target(key, index, ids.len()), &select)
                                {
                                    cx.stop_propagation();
                                    select(&ids[target], window, cx);
                                }
                            }
                        })
                        .when(self.on_reorder.is_some(), |d| {
                            let reorder = self.on_reorder.clone();
                            let (ids, target) = (ids.clone(), id.clone());
                            let bar_id = bar.clone();
                            let receive = self.on_receive.clone();
                            d.on_drag(
                                DraggedTab {
                                    bar: bar.clone(),
                                    id: id.clone(),
                                },
                                nexora_ui::dnd::label_preview({
                                    let label = label.clone();
                                    move |_: &DraggedTab| label.clone()
                                }),
                            )
                            .drag_over::<DraggedTab>(move |s, _, _, _| s.bg(theme.palette.surface_hover))
                            .on_drop(move |dragged: &DraggedTab, window, cx| {
                                if dragged.bar != bar_id {
                                    if let Some(receive) = &receive {
                                        receive(&dragged.id, window, cx);
                                    }
                                    return;
                                }
                                if let (Some(reorder), Some(order)) =
                                    (&reorder, reordered(&ids, &dragged.id, &target))
                                {
                                    reorder(order, window, cx);
                                }
                            })
                        }),
                    text::SM,
                )
                .when_some(item.icon, |d, icon| d.child(Icon::new(icon).size(IconSize::Sm)))
                .child(
                    div()
                        .max_w(px(192.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .when(item.italic, Styled::italic)
                        .child(label),
                )
                .when_some(item.mark.clone(), |d, mark| {
                    d.child(tab_mark(index, &mark, &theme, cx))
                })
                .map(|d| match close_button {
                    Some(button) => d.child(
                        div()
                            .when(!active, |b| {
                                b.invisible().group_hover("tab", gpui::StyleRefinement::visible)
                            })
                            .child(button),
                    ),
                    None => d.child(div().w(px(4.0))),
                })
            })
            .collect();
        div()
            .id(self.id.clone())
            .accessible(Role::TabList, tr(&self.label, cx))
            .flex()
            .flex_shrink_0()
            .items_center()
            .overflow_x_scroll()
            .bg(theme.palette.bg_subtle)
            .border_b_1()
            .border_color(theme.palette.border)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .when_some(self.on_receive, |d, receive| {
                        let bar = self.id.clone();
                        d.on_drop(move |dragged: &DraggedTab, window, cx| {
                            if dragged.bar != bar {
                                receive(&dragged.id, window, cx);
                            }
                        })
                    })
                    .children(tabs),
            )
            .when(!self.end.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(px(2.0))
                        .px(px(4.0))
                        .children(self.end),
                )
            })
    }
}

/// The state shown after the label of a tab.
fn tab_mark(index: usize, mark: &TabMark, theme: &nexora_ui::theme::Theme, cx: &mut App) -> AnyElement {
    match mark {
        TabMark::Busy(tip) | TabMark::Unread(tip) | TabMark::Modified(tip) => {
            let colour = match mark {
                TabMark::Busy(_) => theme.accent.color,
                TabMark::Modified(_) => theme.palette.warning,
                _ => theme.palette.info,
            };
            div()
                .id(("tab-mark", index))
                .accessible(Role::Status, tr(tip, cx))
                .flex_shrink_0()
                .size(px(7.0))
                .rounded_full()
                .bg(colour)
                .tooltip(crate::tooltip::tooltip(tip.clone(), None))
                .into_any_element()
        }
        TabMark::Exit(code, tip) => text_size(
            div()
                .id(("tab-mark", index))
                .accessible(Role::Status, tr(tip, cx))
                .flex_shrink_0()
                .text_color(if *code == 0 {
                    theme.palette.success
                } else {
                    theme.palette.danger
                })
                .tooltip(crate::tooltip::tooltip(tip.clone(), None))
                .child(code.to_string()),
            text::XS,
        )
        .into_any_element(),
    }
}

/// The header of a view: icon, title, description and actions.
#[derive(IntoElement)]
pub struct ViewHeader {
    icon: IconName,
    title: Text,
    description: Option<Text>,
    actions: Vec<AnyElement>,
}

impl std::fmt::Debug for ViewHeader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ViewHeader")
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

impl ViewHeader {
    /// A header with an icon and a title.
    #[must_use]
    pub fn new(icon: IconName, title: impl Into<Text>) -> Self {
        Self {
            icon,
            title: title.into(),
            description: None,
            actions: Vec::new(),
        }
    }

    /// A line below the title.
    #[must_use]
    pub fn description(mut self, description: impl Into<Text>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// An action on the right.
    #[must_use]
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

impl RenderOnce for ViewHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let title = tr(&self.title, cx);
        div()
            .id("view-header")
            .accessible(Role::Banner, title.clone())
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(12.0))
            .h(px(48.0))
            .px(px(16.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(
                Icon::new(self.icon)
                    .size(IconSize::Md)
                    .color(theme.palette.text_muted),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        text_size(div(), text::BASE)
                            .id("view-title")
                            .accessible(Role::Heading, title.clone())
                            .aria_level(1)
                            .font_weight(FontWeight::SEMIBOLD)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(title),
                    )
                    .when_some(self.description, |d, desc| {
                        let desc = tr(&desc, cx);
                        d.child(
                            text_size(div(), text::XS)
                                .id("view-description")
                                .accessible(Role::Label, desc.clone())
                                .aria_value(desc.clone())
                                .text_color(theme.palette.text_faint)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(desc),
                        )
                    }),
            )
            .children(self.actions)
    }
}

/// Something that scrolls: a `div` with a [`ScrollHandle`], or a [`ListState`].
#[derive(Clone, Debug)]
pub enum ScrollSource {
    /// `overflow_*_scroll` with `track_scroll`.
    Handle(ScrollHandle),
    /// A `list`.
    List(ListState),
    /// Content that is not laid out (the lines of a terminal).
    Lines(Lines),
}

/// The position of content that scrolls by itself, as measured when drawn.
#[derive(Clone)]
pub struct Lines {
    /// Where it is shown.
    pub viewport: Bounds<Pixels>,
    /// How far it is scrolled from its start (positive).
    pub offset: Pixels,
    /// How far it can be.
    pub max: Pixels,
    /// Scrolls it to a distance from its start.
    pub scroll_to: Rc<dyn Fn(Pixels)>,
}

impl std::fmt::Debug for Lines {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Lines")
            .field("offset", &self.offset)
            .field("max", &self.max)
            .finish_non_exhaustive()
    }
}

impl ScrollSource {
    fn viewport(&self) -> Bounds<Pixels> {
        match self {
            Self::Handle(h) => h.bounds(),
            Self::List(l) => l.viewport_bounds(),
            Self::Lines(l) => l.viewport,
        }
    }

    fn offset(&self) -> Point<Pixels> {
        match self {
            Self::Handle(h) => h.offset(),
            Self::List(l) => l.scroll_px_offset_for_scrollbar(),
            Self::Lines(l) => point(Pixels::ZERO, -l.offset),
        }
    }

    fn max_offset(&self) -> Point<Pixels> {
        match self {
            Self::Handle(h) => h.max_offset(),
            Self::List(l) => l.max_offset_for_scrollbar(),
            Self::Lines(l) => point(Pixels::ZERO, l.max),
        }
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        match self {
            Self::Handle(h) => h.set_offset(offset),
            Self::List(l) => l.set_offset_from_scrollbar(offset),
            Self::Lines(l) => (l.scroll_to)(-offset.y),
        }
    }
}

/// Where the thumb of a scrollbar is: start and length along the track, or
/// `None` when everything fits.
#[must_use]
pub fn thumb(viewport: f32, max_offset: f32, offset: f32) -> Option<(f32, f32)> {
    if max_offset <= 0.5 || viewport <= 0.0 {
        return None;
    }
    let content = viewport + max_offset;
    let length = (viewport * viewport / content).max(24.0_f32.min(viewport));
    let start = (offset.abs().min(max_offset) / max_offset) * (viewport - length);
    Some((start, length))
}

/// The thumb of a scrollbar being dragged.
#[derive(Debug)]
struct ThumbDrag {
    bar: ElementId,
    /// Where the pointer took the thumb, from its start (set when the drag starts).
    grab: Rc<std::cell::Cell<f32>>,
}

/// A thin scrollbar laid over the right (or bottom) edge of its parent,
/// which must be `relative`. The wheel still scrolls the content; the thumb
/// can be dragged and the track clicked.
#[derive(IntoElement)]
pub struct Scrollbar {
    id: ElementId,
    source: ScrollSource,
    axis: Axis,
}

impl std::fmt::Debug for Scrollbar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scrollbar")
            .field("axis", &self.axis)
            .finish_non_exhaustive()
    }
}

impl Scrollbar {
    /// A vertical scrollbar.
    #[must_use]
    pub fn vertical(id: impl Into<ElementId>, source: ScrollSource) -> Self {
        Self {
            id: id.into(),
            source,
            axis: Axis::Vertical,
        }
    }

    /// A horizontal scrollbar.
    #[must_use]
    pub fn horizontal(id: impl Into<ElementId>, source: ScrollSource) -> Self {
        Self {
            id: id.into(),
            source,
            axis: Axis::Horizontal,
        }
    }
}

fn along(axis: Axis, p: Point<Pixels>) -> f32 {
    f32::from(match axis {
        Axis::Vertical => p.y,
        Axis::Horizontal => p.x,
    })
}

fn at(axis: Axis, value: f32, keep: Point<Pixels>) -> Point<Pixels> {
    match axis {
        Axis::Vertical => point(keep.x, gpui::px(value)),
        Axis::Horizontal => point(gpui::px(value), keep.y),
    }
}

/// Scrolls `source` so that the thumb starts at `start` on a track of `track` px.
fn scroll_to_thumb(source: &ScrollSource, axis: Axis, start: f32, track: f32, length: f32) {
    let max = along(axis, source.max_offset());
    let free = (track - length).max(1.0);
    let offset = -(start.clamp(0.0, free) / free) * max;
    source.set_offset(at(axis, offset, source.offset()));
}

impl RenderOnce for Scrollbar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        // Scrolling notifies the view that draws the content, and this bar with
        // it. Measured sizes already have the scale of the interface: `gpui::px`.
        let axis = self.axis;
        let viewport = self.source.viewport();
        let track = f32::from(match axis {
            Axis::Vertical => viewport.size.height,
            Axis::Horizontal => viewport.size.width,
        });
        let Some((start, length)) = thumb(
            track,
            along(axis, self.source.max_offset()),
            along(axis, self.source.offset()),
        ) else {
            return Empty.into_any_element();
        };
        let theme = theme(cx);
        let color = theme.palette.text_faint;
        let (source, drag_source) = (self.source.clone(), self.source);
        let (bar, drag_bar) = (self.id.clone(), self.id.clone());
        div()
            .id(self.id.clone())
            .absolute()
            .map(|d| match axis {
                Axis::Vertical => d.top_0().right_0().bottom_0().w(px(10.0)),
                Axis::Horizontal => d.left_0().right_0().bottom_0().h(px(10.0)),
            })
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                // A click on the track centres the thumb there.
                let pos = along(axis, event.position - viewport.origin);
                scroll_to_thumb(&source, axis, pos - length / 2.0, track, length);
                cx.stop_propagation();
                window.refresh();
            })
            .on_drag_move::<ThumbDrag>(move |event, window, cx| {
                let drag = event.drag(cx);
                if drag.bar != drag_bar {
                    return;
                }
                let pos = along(axis, event.event.position - viewport.origin);
                scroll_to_thumb(&drag_source, axis, pos - drag.grab.get(), track, length);
                window.refresh();
            })
            .child(
                div()
                    .id("thumb")
                    .absolute()
                    .map(|d| match axis {
                        Axis::Vertical => d
                            .top(gpui::px(start))
                            .h(gpui::px(length))
                            .right(px(2.0))
                            .w(px(6.0)),
                        Axis::Horizontal => d
                            .left(gpui::px(start))
                            .w(gpui::px(length))
                            .bottom(px(2.0))
                            .h(px(6.0)),
                    })
                    .rounded(px(3.0))
                    .bg(color.alpha(0.45))
                    .hover(move |s| s.bg(color.alpha(0.7)))
                    .on_drag(
                        ThumbDrag {
                            bar,
                            grab: Rc::default(),
                        },
                        move |drag: &ThumbDrag, offset, _, cx| {
                            // `offset`: where the thumb was taken, inside it.
                            drag.grab.set(along(axis, offset));
                            cx.new(|_| ThumbGrab)
                        },
                    )
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
            )
            .into_any_element()
    }
}

/// The (invisible) drag preview of a scrollbar thumb.
#[derive(Debug)]
struct ThumbGrab;

impl Render for ThumbGrab {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        Empty
    }
}

use gpui::AppContext as _;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_keys_wrap_home_and_end_jump() {
        assert_eq!(tab_target("right", 2, 3), Some(0));
        assert_eq!(tab_target("left", 0, 3), Some(2));
        assert_eq!(tab_target("home", 2, 3), Some(0));
        assert_eq!(tab_target("end", 0, 3), Some(2));
        assert_eq!(tab_target("up", 0, 3), None);
        assert_eq!(tab_target("right", 0, 0), None);
    }

    #[test]
    fn a_tab_moves_to_the_place_of_another() {
        let ids: Vec<SharedString> = ["a", "b", "c"].map(SharedString::from).to_vec();
        let order = |from: &str, to: &str| reordered(&ids, &from.into(), &to.into());
        assert_eq!(
            order("a", "c"),
            Some(["b", "c", "a"].map(SharedString::from).to_vec())
        );
        assert_eq!(
            order("c", "a"),
            Some(["c", "a", "b"].map(SharedString::from).to_vec())
        );
        assert_eq!(order("b", "b"), None);
    }

    #[test]
    fn the_thumb_is_proportional_and_never_too_small() {
        assert_eq!(thumb(100.0, 0.0, 0.0), None, "everything fits");
        assert_eq!(thumb(100.0, 100.0, 0.0), Some((0.0, 50.0)));
        assert_eq!(thumb(100.0, 100.0, -100.0), Some((50.0, 50.0)));
        let (start, length) = thumb(100.0, 100_000.0, -100_000.0).unwrap_or_default();
        assert!((length - 24.0).abs() < f32::EPSILON && (start - 76.0).abs() < 0.01);
    }
}
