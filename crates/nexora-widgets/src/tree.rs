//! A virtualised tree (files, folders), its children loaded the first time
//! a node opens. Keyboard: Up, Down, Home, End; Right opens a node or goes
//! to its first child, Left closes it or goes to its parent; Space selects,
//! Enter selects and activates (also a double click).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::scroll::Scrollable as _;
use gpui::{
    App, AppContext as _, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, Role, ScrollStrategy, SharedString, StatefulInteractiveElement,
    Styled, Task, UniformListScrollHandle, Window, div, prelude::FluentBuilder, uniform_list,
};
use nexora_core::AppError;
use nexora_i18n::{Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::scale::px;
use nexora_ui::theme::{Theme, text};

use crate::IconName;
use crate::feedback::Spinner;
use crate::icon::{Icon, IconSize};
use crate::style::{ring, text_size, theme, tr};

/// Indentation of one level, in pixels.
const INDENT: f32 = 12.0;
/// Height of a row, in pixels, before the density.
const ROW: f32 = 26.0;

/// The Git state a row is coloured for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeTint {
    /// New.
    Added,
    /// Changed.
    Modified,
    /// Removed.
    Deleted,
    /// Moved.
    Renamed,
    /// In conflict.
    Conflict,
}

impl TreeTint {
    fn color(self, theme: &Theme) -> gpui::Hsla {
        let p = theme.palette;
        match self {
            Self::Added => p.git_added,
            Self::Modified => p.git_modified,
            Self::Deleted => p.git_deleted,
            Self::Renamed => p.git_renamed,
            Self::Conflict => p.git_conflict,
        }
        .into()
    }
}

/// A node of a tree.
#[derive(Clone, Debug)]
pub struct TreeItem {
    /// Stable identifier (a path).
    pub id: SharedString,
    /// Its label.
    pub label: Text,
    /// An icon.
    pub icon: Option<IconName>,
    /// A short text at the end of the row (a count).
    pub detail: Option<SharedString>,
    /// A pale text after the label, cut when there is no room (a folder).
    pub hint: Option<SharedString>,
    /// Colours the label and the detail.
    pub tint: Option<TreeTint>,
    /// Drawn pale: there, but of little interest.
    pub pale: bool,
    /// Known children; `None` with `has_children` loads them when opened.
    pub children: Option<Vec<TreeItem>>,
    /// Has children to load.
    pub has_children: bool,
}

impl TreeItem {
    /// A leaf.
    #[must_use]
    pub fn leaf(id: impl Into<SharedString>, label: impl Into<Text>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            detail: None,
            hint: None,
            tint: None,
            pale: false,
            children: None,
            has_children: false,
        }
    }

    /// A node whose children are known.
    #[must_use]
    pub fn branch(id: impl Into<SharedString>, label: impl Into<Text>, children: Vec<TreeItem>) -> Self {
        Self {
            children: Some(children),
            ..Self::leaf(id, label)
        }
    }

    /// A node whose children load when it opens.
    #[must_use]
    pub fn lazy(id: impl Into<SharedString>, label: impl Into<Text>) -> Self {
        Self {
            has_children: true,
            ..Self::leaf(id, label)
        }
    }

    /// A short text at the end of the row.
    #[must_use]
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// A pale text after the label.
    #[must_use]
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Colours the label and the detail.
    #[must_use]
    pub fn tint(mut self, tint: TreeTint) -> Self {
        self.tint = Some(tint);
        self
    }

    /// Draws the row pale.
    #[must_use]
    pub fn pale(mut self, pale: bool) -> Self {
        self.pale = pale;
        self
    }

    /// An icon.
    #[must_use]
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    fn expandable(&self) -> bool {
        self.children
            .as_ref()
            .map_or(self.has_children, |c| !c.is_empty())
    }
}

/// The children of a node, run on the background pool.
pub type LoadChildren = Rc<dyn Fn(&TreeItem) -> Box<dyn FnOnce() -> Result<Vec<TreeItem>, AppError> + Send>>;

/// Loaded children of lazy nodes.
#[derive(Debug)]
enum Loaded {
    Loading,
    Ready(Vec<TreeItem>),
    Failed,
}

/// The loading of the children of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowLoad {
    Idle,
    Loading,
    Failed,
}

/// A visible row.
#[derive(Clone, Debug)]
struct Row {
    item: TreeItem,
    depth: usize,
    parent: Option<SharedString>,
    expandable: bool,
    expanded: bool,
    load: RowLoad,
    position: usize,
    set_size: usize,
}

/// A node was selected (click, Space, Enter).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeSelected(pub SharedString);

/// A node was activated (Enter, double click).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeActivated(pub SharedString);

/// A lazy node was opened in a tree without loader: its owner gives its
/// children with [`TreeView::set_roots`], or calls [`TreeView::fail`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeOpened(pub SharedString);

/// The menu of a node is asked for (right click).
#[derive(Clone, Debug, PartialEq)]
pub struct TreeMenu {
    /// The node.
    pub id: SharedString,
    /// Where, in the window.
    pub position: gpui::Point<gpui::Pixels>,
}

/// The space below the last row was double clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreeBlankActivated;

/// The menu of the tree itself is asked for (right click below the rows).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreeBlankMenu {
    /// Where, in the window.
    pub position: gpui::Point<gpui::Pixels>,
}

/// A node dropped on another, in a tree made with [`TreeView::droppable`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeMoved {
    /// The node dragged.
    pub id: SharedString,
    /// The node under it; `None` below the rows.
    pub onto: Option<SharedString>,
}

/// Files of the computer dropped on a tree made with
/// [`TreeView::droppable`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeFilesDropped {
    /// Their absolute paths.
    pub paths: Vec<std::path::PathBuf>,
    /// The node under them; `None` below the rows.
    pub onto: Option<SharedString>,
}

/// A node being dragged, and the tree it comes from.
#[derive(Clone, Debug)]
struct DraggedNode {
    tree: gpui::EntityId,
    id: SharedString,
    label: SharedString,
}

/// A virtualised tree.
pub struct TreeView {
    label: Text,
    roots: Vec<TreeItem>,
    expanded: HashSet<SharedString>,
    loaded: HashMap<SharedString, Loaded>,
    load_children: Option<LoadChildren>,
    selected: Option<SharedString>,
    focused: Option<SharedString>,
    rows: Vec<Row>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    tasks: Vec<Task<()>>,
    droppable: bool,
}

impl std::fmt::Debug for TreeView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TreeView")
            .field("rows", &self.rows.len())
            .finish_non_exhaustive()
    }
}

impl EventEmitter<TreeSelected> for TreeView {}
impl EventEmitter<TreeActivated> for TreeView {}
impl EventEmitter<TreeMenu> for TreeView {}
impl EventEmitter<TreeOpened> for TreeView {}
impl EventEmitter<TreeBlankActivated> for TreeView {}
impl EventEmitter<TreeBlankMenu> for TreeView {}
impl EventEmitter<TreeMoved> for TreeView {}
impl EventEmitter<TreeFilesDropped> for TreeView {}

impl TreeView {
    /// A tree named `label` (for screen readers).
    pub fn new(label: impl Into<Text>, roots: Vec<TreeItem>, cx: &mut Context<Self>) -> Self {
        let mut tree = Self {
            label: label.into(),
            focused: roots.first().map(|r| r.id.clone()),
            roots,
            expanded: HashSet::new(),
            loaded: HashMap::new(),
            load_children: None,
            selected: None,
            rows: Vec::new(),
            focus: cx.focus_handle().tab_stop(true),
            scroll: UniformListScrollHandle::new(),
            tasks: Vec::new(),
            droppable: false,
        };
        tree.rebuild();
        tree
    }

    /// How the children of lazy nodes are loaded.
    #[must_use]
    pub fn with_loader(
        mut self,
        load: impl Fn(&TreeItem) -> Box<dyn FnOnce() -> Result<Vec<TreeItem>, AppError> + Send> + 'static,
    ) -> Self {
        self.load_children = Some(Rc::new(load));
        self
    }

    /// Nodes are dragged onto others ([`TreeMoved`]), and files of the
    /// computer dropped on them ([`TreeFilesDropped`]).
    #[must_use]
    pub fn droppable(mut self) -> Self {
        self.droppable = true;
        self
    }

    /// Nodes open from the start.
    #[must_use]
    pub fn with_expanded(mut self, ids: impl IntoIterator<Item = SharedString>) -> Self {
        self.expanded.extend(ids);
        self.rebuild();
        self
    }

    /// Replaces the roots (the open nodes stay open).
    pub fn set_roots(&mut self, roots: Vec<TreeItem>, cx: &mut Context<Self>) {
        self.roots = roots;
        if self.load_children.is_some() {
            self.loaded.clear();
        }
        self.rebuild();
        cx.notify();
    }

    /// The children of a node could not be read.
    pub fn fail(&mut self, id: &SharedString, cx: &mut Context<Self>) {
        self.loaded.insert(id.clone(), Loaded::Failed);
        self.rebuild();
        cx.notify();
    }

    /// The open nodes.
    #[must_use]
    pub fn expanded(&self) -> &HashSet<SharedString> {
        &self.expanded
    }

    /// Opens nodes (without event).
    pub fn expand(&mut self, ids: impl IntoIterator<Item = SharedString>, cx: &mut Context<Self>) {
        self.expanded.extend(ids);
        self.rebuild();
        cx.notify();
    }

    /// Closes every node.
    pub fn collapse_all(&mut self, cx: &mut Context<Self>) {
        self.expanded.clear();
        self.rebuild();
        cx.notify();
    }

    /// The selected node.
    #[must_use]
    pub fn selected(&self) -> Option<&SharedString> {
        self.selected.as_ref()
    }

    /// The node the keys act on.
    #[must_use]
    pub fn focused(&self) -> Option<&SharedString> {
        self.focused.as_ref()
    }

    /// Whether `position` is below the last row.
    fn is_blank(&self, position: gpui::Point<gpui::Pixels>) -> bool {
        let scroll = self.scroll.0.borrow();
        let (bounds, offset) = (scroll.base_handle.bounds(), scroll.base_handle.offset());
        #[allow(clippy::cast_precision_loss, reason = "a number of rows")]
        let rows = px(nexora_ui::scale::row(ROW) * self.rows.len() as f32);
        position.y >= bounds.origin.y + offset.y + rows
    }

    /// Selects nothing: what is created next goes to the root.
    fn clear(&mut self, cx: &mut Context<Self>) {
        self.selected = None;
        self.focused = None;
        cx.notify();
    }

    /// Selects a node (without event); the keys act on it.
    pub fn set_selected(&mut self, id: Option<SharedString>, cx: &mut Context<Self>) {
        if id.is_some() {
            self.focused.clone_from(&id);
        }
        self.selected = id;
        cx.notify();
    }

    /// The labels of the visible rows, indented by depth (for tests).
    #[must_use]
    pub fn visible(&self) -> Vec<(usize, SharedString)> {
        self.rows.iter().map(|r| (r.depth, r.item.id.clone())).collect()
    }

    fn rebuild(&mut self) {
        fn walk(
            tree: &TreeView,
            nodes: &[TreeItem],
            depth: usize,
            parent: Option<&SharedString>,
            out: &mut Vec<Row>,
        ) {
            for (i, item) in nodes.iter().enumerate() {
                let expandable = item.expandable();
                let expanded = expandable && tree.expanded.contains(&item.id);
                let loaded = tree.loaded.get(&item.id);
                out.push(Row {
                    // Without its children, which have their own rows.
                    item: TreeItem {
                        children: item.children.as_ref().map(|_| Vec::new()),
                        id: item.id.clone(),
                        label: item.label.clone(),
                        detail: item.detail.clone(),
                        hint: item.hint.clone(),
                        ..*item
                    },
                    depth,
                    parent: parent.cloned(),
                    expandable,
                    expanded,
                    load: match loaded.filter(|_| item.children.is_none()) {
                        Some(Loaded::Loading) => RowLoad::Loading,
                        Some(Loaded::Failed) => RowLoad::Failed,
                        _ => RowLoad::Idle,
                    },
                    position: i + 1,
                    set_size: nodes.len(),
                });
                if expanded {
                    let children = item.children.as_deref().or(match loaded {
                        Some(Loaded::Ready(c)) => Some(c.as_slice()),
                        _ => None,
                    });
                    if let Some(children) = children {
                        walk(tree, children, depth + 1, Some(&item.id), out);
                    }
                }
            }
        }
        let mut rows = Vec::new();
        walk(self, &self.roots, 1, None, &mut rows);
        self.rows = rows;
    }

    fn index_of(&self, id: Option<&SharedString>) -> Option<usize> {
        id.and_then(|id| self.rows.iter().position(|r| r.item.id == *id))
    }

    fn set_open(&mut self, index: usize, open: bool, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(index).cloned() else {
            return;
        };
        if !row.expandable {
            return;
        }
        if open {
            self.expanded.insert(row.item.id.clone());
            self.load(&row.item, cx);
        } else {
            self.expanded.remove(&row.item.id);
        }
        self.rebuild();
        cx.notify();
    }

    fn load(&mut self, item: &TreeItem, cx: &mut Context<Self>) {
        let known = matches!(
            self.loaded.get(&item.id),
            Some(Loaded::Loading | Loaded::Ready(_))
        );
        if item.children.is_some() || (known && self.load_children.is_some()) {
            return;
        }
        let Some(loader) = &self.load_children else {
            self.loaded.insert(item.id.clone(), Loaded::Loading);
            cx.emit(TreeOpened(item.id.clone()));
            return;
        };
        let work = loader(item);
        let id = item.id.clone();
        self.loaded.insert(id.clone(), Loaded::Loading);
        let running = cx.background_spawn(async move { work() });
        self.tasks.push(cx.spawn(async move |tree, cx| {
            let result = running.await;
            let _ = tree.update(cx, |tree, cx| {
                if let Err(e) = &result {
                    tracing::warn!(code = %e.code(), "tree children not loaded");
                }
                let children = result.map_or(Loaded::Failed, Loaded::Ready);
                tree.loaded.insert(id, children);
                tree.rebuild();
                cx.notify();
            });
        }));
    }

    fn focus_row(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return;
        };
        let index = index.min(last);
        self.focused = Some(self.rows[index].item.id.clone());
        self.scroll.scroll_to_item(index, ScrollStrategy::Top);
        cx.notify();
    }

    fn select(&mut self, index: usize, activate: bool, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(index) else {
            return;
        };
        let id = row.item.id.clone();
        self.focused = Some(id.clone());
        self.selected = Some(id.clone());
        cx.emit(TreeSelected(id.clone()));
        if activate {
            cx.emit(TreeActivated(id));
        }
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let index = self.index_of(self.focused.as_ref()).unwrap_or(0);
        let row = self.rows[index].clone();
        match event.keystroke.key.as_str() {
            "down" => self.focus_row(index + 1, cx),
            "up" => self.focus_row(index.saturating_sub(1), cx),
            "home" => self.focus_row(0, cx),
            "end" => self.focus_row(usize::MAX, cx),
            "right" if row.expandable && !row.expanded => self.set_open(index, true, cx),
            "right" if row.expanded => self.focus_row(index + 1, cx),
            "left" if row.expanded => self.set_open(index, false, cx),
            "left" => {
                if let Some(parent) = self.index_of(row.parent.as_ref()) {
                    self.focus_row(parent, cx);
                }
            }
            "space" => self.select(index, false, cx),
            "enter" => {
                self.select(index, true, cx);
                self.set_open(index, !row.expanded, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}

fn node_dropped(node: &DraggedNode, onto: Option<SharedString>, cx: &mut Context<TreeView>) {
    if node.tree == cx.entity_id() && onto.as_ref() != Some(&node.id) {
        cx.emit(TreeMoved {
            id: node.id.clone(),
            onto,
        });
    }
}

fn files_dropped(paths: &gpui::ExternalPaths, onto: Option<SharedString>, cx: &mut Context<TreeView>) {
    let paths = nexora_ui::dnd::dropped_paths(paths);
    if !paths.is_empty() {
        cx.emit(TreeFilesDropped { paths, onto });
    }
}

impl Focusable for TreeView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TreeView {
    #[allow(clippy::too_many_lines, reason = "one row with its keys and mouse")]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let ring = ring(&theme);
        let focused_tree = self.focus.is_focused(window);
        div()
            .id("tree")
            .accessible(Role::Tree, tr(&self.label, cx))
            .track_focus(&self.focus)
            .tab_index(0)
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_down(
                gpui::MouseButton::Right,
                cx.listener(|tree, event: &gpui::MouseDownEvent, _, cx| {
                    if tree.is_blank(event.position) {
                        tree.clear(cx);
                        cx.emit(TreeBlankMenu {
                            position: event.position,
                        });
                    }
                }),
            )
            .on_click(cx.listener(|tree, event: &gpui::ClickEvent, _, cx| {
                if event.mouse_position().is_some_and(|at| tree.is_blank(at)) {
                    tree.clear(cx);
                    if event.click_count() == 2 {
                        cx.emit(TreeBlankActivated);
                    }
                }
            }))
            .when(self.droppable, |d| {
                d.on_drop(cx.listener(|_, node: &DraggedNode, _, cx| node_dropped(node, None, cx)))
                    .on_drop(cx.listener(|_, paths: &gpui::ExternalPaths, _, cx| {
                        files_dropped(paths, None, cx);
                    }))
            })
            .size_full()
            .child(
                uniform_list(
                    "tree-rows",
                    self.rows.len(),
                    cx.processor(move |tree, range: std::ops::Range<usize>, _, cx| {
                        range
                            .map(|index| {
                                let row = &tree.rows[index];
                                let id = row.item.id.clone();
                                let label = tr(&row.item.label, cx);
                                let tint = row.item.tint.map(|t| t.color(&theme));
                                let selected = tree.selected.as_ref() == Some(&id);
                                let focused = tree.focused.as_ref() == Some(&id);
                                let chevron = if row.load == RowLoad::Loading {
                                    Spinner::new().size(IconSize::Xs).into_any_element()
                                } else if row.expandable {
                                    Icon::new(if row.expanded {
                                        IconName::ChevronDown
                                    } else {
                                        IconName::ChevronRight
                                    })
                                    .size(IconSize::Xs)
                                    .into_any_element()
                                } else {
                                    div().into_any_element()
                                };
                                text_size(
                                    div()
                                        .id(index)
                                        .accessible(Role::TreeItem, label.clone())
                                        .aria_level(row.depth)
                                        .aria_position_in_set(row.position)
                                        .aria_size_of_set(row.set_size)
                                        .aria_selected(selected)
                                        .when(row.expandable, |d| d.aria_expanded(row.expanded))
                                        .when(focused, StatefulInteractiveElement::aria_active_descendant)
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .w_full()
                                        .h(px(nexora_ui::scale::row(ROW)))
                                        .pr(px(8.0))
                                        .pl(px(f32::from(u16::try_from(row.depth - 1).unwrap_or(u16::MAX))
                                            * INDENT
                                            + 4.0))
                                        .map(|d| {
                                            if selected {
                                                d.bg(theme.accent_subtle()).text_color(theme.palette.text)
                                            } else if row.item.pale {
                                                d.text_color(theme.palette.git_ignored)
                                                    .hover(|s| s.bg(theme.palette.surface_hover))
                                            } else {
                                                d.text_color(theme.palette.text_muted).hover(|s| {
                                                    s.bg(theme.palette.surface_hover)
                                                        .text_color(theme.palette.text)
                                                })
                                            }
                                        })
                                        .when(focused && focused_tree, |d| d.border_1().border_color(ring))
                                        .when(tree.droppable, |d| {
                                            let over = theme.accent_subtle();
                                            let dragged = DraggedNode {
                                                tree: cx.entity_id(),
                                                id: id.clone(),
                                                label: label.clone(),
                                            };
                                            let (onto, under) = (id.clone(), id.clone());
                                            d.on_drag(
                                                dragged,
                                                nexora_ui::dnd::label_preview(|n: &DraggedNode| {
                                                    n.label.clone()
                                                }),
                                            )
                                            .drag_over::<DraggedNode>(move |s, _, _, _| s.bg(over))
                                            .drag_over::<gpui::ExternalPaths>(move |s, _, _, _| s.bg(over))
                                            .on_drop(cx.listener(move |_, node: &DraggedNode, _, cx| {
                                                node_dropped(node, Some(onto.clone()), cx);
                                            }))
                                            .on_drop(
                                                cx.listener(move |_, paths: &gpui::ExternalPaths, _, cx| {
                                                    files_dropped(paths, Some(under.clone()), cx);
                                                }),
                                            )
                                        })
                                        .on_mouse_down(
                                            gpui::MouseButton::Right,
                                            cx.listener({
                                                let id = id.clone();
                                                move |tree, event: &gpui::MouseDownEvent, _, cx| {
                                                    tree.focused = Some(id.clone());
                                                    cx.notify();
                                                    cx.emit(TreeMenu {
                                                        id: id.clone(),
                                                        position: event.position,
                                                    });
                                                }
                                            }),
                                        )
                                        .on_click(cx.listener(
                                            move |tree, event: &gpui::ClickEvent, _, cx| {
                                                let Some(index) = tree.index_of(Some(&id)) else {
                                                    return;
                                                };
                                                if event.click_count() >= 2 {
                                                    tree.select(index, true, cx);
                                                    return;
                                                }
                                                tree.select(index, false, cx);
                                                let open = !tree.rows[index].expanded;
                                                tree.set_open(index, open, cx);
                                            },
                                        )),
                                    text::SM,
                                )
                                .child(
                                    div()
                                        .w(px(14.0))
                                        .flex_none()
                                        .flex()
                                        .justify_center()
                                        .child(chevron),
                                )
                                .when_some(row.item.icon, |d, icon| {
                                    d.child(div().flex_none().child(Icon::new(icon).size(IconSize::Sm)))
                                })
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .map(|d| {
                                            if row.item.hint.is_some() {
                                                d.flex_shrink(1.0)
                                            } else {
                                                d.flex_1()
                                            }
                                        })
                                        .when_some(tint, Styled::text_color)
                                        .child(label),
                                )
                                .when_some(row.item.hint.clone(), |d, hint| {
                                    d.child(
                                        text_size(div(), text::XS)
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_color(theme.palette.text_faint)
                                            .child(hint),
                                    )
                                })
                                .when_some(row.item.detail.clone(), |d, detail| {
                                    d.child(
                                        text_size(div(), text::XS)
                                            .flex_none()
                                            .text_color(tint.unwrap_or(theme.palette.text_faint.into()))
                                            .child(detail),
                                    )
                                })
                                .when(row.load == RowLoad::Failed, |d| {
                                    d.child(
                                        text_size(div(), text::XS)
                                            .text_color(theme.palette.danger)
                                            .child(tr(&msg!("ui-tree-loadError").into(), cx)),
                                    )
                                })
                            })
                            .collect()
                    }),
                )
                .size_full()
                .scrollbar_for(&self.scroll),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

    fn sample() -> Vec<TreeItem> {
        vec![
            TreeItem::branch(
                "src",
                Text::data("src"),
                vec![
                    TreeItem::leaf("src/main.rs", Text::data("main.rs")),
                    TreeItem::lazy("src/ui", Text::data("ui")),
                ],
            ),
            TreeItem::leaf("README.md", Text::data("README.md")),
        ]
    }

    fn ids(tree: &TreeView) -> Vec<String> {
        tree.visible()
            .into_iter()
            .map(|(d, id)| format!("{d}:{id}"))
            .collect()
    }

    #[gpui::test]
    fn nodes_open_close_and_load_their_children(cx: &mut TestAppContext) {
        let tree = cx.new(|cx| {
            TreeView::new(Text::data("Files"), sample(), cx).with_loader(|item| {
                let id = item.id.to_string();
                Box::new(move || {
                    Ok(vec![TreeItem::leaf(
                        format!("{id}/view.rs"),
                        Text::data("view.rs"),
                    )])
                })
            })
        });
        tree.update(cx, |t, cx| {
            assert_eq!(ids(t), ["1:src", "1:README.md"]);
            t.set_open(0, true, cx);
            assert_eq!(ids(t), ["1:src", "2:src/main.rs", "2:src/ui", "1:README.md"]);
            t.set_open(2, true, cx);
        });
        cx.run_until_parked();
        tree.update(cx, |t, cx| {
            assert_eq!(
                ids(t),
                [
                    "1:src",
                    "2:src/main.rs",
                    "2:src/ui",
                    "3:src/ui/view.rs",
                    "1:README.md"
                ]
            );
            t.set_open(0, false, cx);
            assert_eq!(ids(t), ["1:src", "1:README.md"]);
        });
    }

    #[gpui::test]
    fn a_failed_load_is_marked_and_retried_on_the_next_opening(cx: &mut TestAppContext) {
        let tree = cx.new(|cx| {
            TreeView::new(
                Text::data("Files"),
                vec![TreeItem::lazy("a", Text::data("a"))],
                cx,
            )
            .with_loader(|_| Box::new(|| Err(AppError::new(nexora_core::ErrorCode::Internal))))
        });
        tree.update(cx, |t, cx| t.set_open(0, true, cx));
        cx.run_until_parked();
        tree.update(cx, |t, cx| {
            assert_eq!(t.rows[0].load, RowLoad::Failed);
            t.set_open(0, false, cx);
            t.set_open(0, true, cx);
            assert_eq!(t.rows[0].load, RowLoad::Loading, "retried");
        });
    }
}
