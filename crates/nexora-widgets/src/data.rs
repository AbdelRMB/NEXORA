//! Data display: a virtualised list with columns (sorting, multiple
//! selection, resizable columns, grouping) and relative times.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::scroll::Scrollable as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Empty, EventEmitter, FocusHandle, Focusable, FontWeight,
    Global, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Pixels, Point, Render,
    RenderOnce, Role, ScrollStrategy, SharedString, StatefulInteractiveElement, Styled,
    UniformListScrollHandle, Window, div, prelude::FluentBuilder, uniform_list,
};
use nexora_i18n::{Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::Format;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::text;

use crate::IconName;
use crate::icon::{Icon, IconSize};
use crate::style::{text_size, theme, tr};
use crate::tooltip::tooltip;

/// Height of a row and of a group header.
pub const ROW_HEIGHT: f32 = 28.0;
/// The height of one line of text in rows of several lines: the same for
/// every cell, whatever its text size, so their lines are level.
const LINE: f32 = 18.0;

/// A value to sort by.
#[derive(Clone, Debug, PartialEq)]
pub enum SortKey {
    /// Compared naturally: case ignored, numbers by value (`file2` < `file10`).
    Text(String),
    /// Compared by value.
    Number(f64),
}

impl From<&str> for SortKey {
    fn from(value: &str) -> Self {
        Self::Text(value.to_string())
    }
}

impl From<String> for SortKey {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<f64> for SortKey {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

impl From<i64> for SortKey {
    #[allow(clippy::cast_precision_loss, reason = "sorting only")]
    fn from(value: i64) -> Self {
        Self::Number(value as f64)
    }
}

/// Compares two texts like `Intl.Collator(numeric, sensitivity: base)`:
/// case ignored, runs of digits compared by value.
#[must_use]
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars<'_>>| {
                    let mut digits = String::new();
                    while let Some(c) = it.next_if(char::is_ascii_digit) {
                        digits.push(c);
                    }
                    digits
                };
                let (da, db) = (take(&mut a), take(&mut b));
                let (ta, tb) = (da.trim_start_matches('0'), db.trim_start_matches('0'));
                let order = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

fn compare(a: &SortKey, b: &SortKey) -> Ordering {
    match (a, b) {
        (SortKey::Number(x), SortKey::Number(y)) => x.total_cmp(y),
        (SortKey::Text(x), SortKey::Text(y)) => natural_cmp(x, y),
        (SortKey::Number(_), SortKey::Text(_)) => Ordering::Less,
        (SortKey::Text(_), SortKey::Number(_)) => Ordering::Greater,
    }
}

/// Space before the first column and after the last one: the one of the
/// headers and toolbars above the list.
const EDGE: f32 = 16.0;

/// How a cell is drawn.
pub type CellFn<T> = Rc<dyn Fn(&T, &mut Window, &mut App) -> AnyElement>;
/// The value a column sorts by.
pub type SortFn<T> = Rc<dyn Fn(&T) -> SortKey>;

/// A column of a [`DataList`].
pub struct Column<T> {
    /// Its identifier.
    pub id: SharedString,
    /// Its header.
    pub header: Text,
    /// The header is only read by screen readers (narrow icon columns).
    pub hide_header: bool,
    /// Initial width, in pixels.
    pub width: f32,
    /// Minimum width (default 48).
    pub min_width: f32,
    /// Aligned to the end (numbers).
    pub align_end: bool,
    /// Makes the column sortable.
    pub sort: Option<SortFn<T>>,
    /// Draws a cell.
    pub cell: CellFn<T>,
}

impl<T> Clone for Column<T> {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),
            header: self.header.clone(),
            hide_header: self.hide_header,
            width: self.width,
            min_width: self.min_width,
            align_end: self.align_end,
            sort: self.sort.clone(),
            cell: self.cell.clone(),
        }
    }
}

impl<T> std::fmt::Debug for Column<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Column")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl<T> Column<T> {
    /// A column `id` titled `header`, `width` pixels wide.
    #[must_use]
    pub fn new(
        id: impl Into<SharedString>,
        header: impl Into<Text>,
        width: f32,
        cell: impl Fn(&T, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            header: header.into(),
            hide_header: false,
            width,
            min_width: 48.0,
            align_end: false,
            sort: None,
            cell: Rc::new(cell),
        }
    }

    /// Sortable by `key`.
    #[must_use]
    pub fn sort_by(mut self, key: impl Fn(&T) -> SortKey + 'static) -> Self {
        self.sort = Some(Rc::new(key));
        self
    }

    /// The minimum width.
    #[must_use]
    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = width;
        self
    }

    /// Aligned to the end.
    #[must_use]
    pub fn align_end(mut self) -> Self {
        self.align_end = true;
        self
    }

    /// Header for screen readers only.
    #[must_use]
    pub fn hide_header(mut self) -> Self {
        self.hide_header = true;
        self
    }
}

/// The sort of a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SortState {
    /// The column.
    pub column: SharedString,
    /// Ascending.
    pub ascending: bool,
}

/// The selection changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionChanged(pub HashSet<SharedString>);

/// A row was activated (Enter, double click).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowActivated(pub SharedString);

/// The menu of a row is asked (right click, Menu key, Shift+F10).
#[derive(Clone, Debug, PartialEq)]
pub struct RowMenu {
    /// The row.
    pub id: SharedString,
    /// Where to open it, in the window.
    pub position: Point<Pixels>,
}

/// A key on the active row, before the list; returns true when handled.
pub type RowKeyFn<T> = Rc<dyn Fn(&T, &KeyDownEvent, &mut Window, &mut App) -> bool>;

/// A line of the list: a group header or a row.
#[derive(Clone, Debug)]
enum Line {
    Group { name: SharedString, count: usize },
    Row(usize),
}

/// A column being resized.
#[derive(Debug)]
struct ColumnResize {
    list: gpui::EntityId,
    column: usize,
}

/// What follows the pointer while resizing a column: nothing.
#[derive(Debug)]
struct NoPreview;

impl Render for NoPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// How rows are grouped.
pub type GroupFn<T> = Rc<dyn Fn(&T) -> SharedString>;
/// The accessible name of a row.
pub type RowName<T> = Rc<dyn Fn(&T) -> SharedString>;

/// A virtualised list with columns.
pub struct DataList<T: 'static> {
    label: Text,
    row_height: f32,
    columns: Vec<Column<T>>,
    rows: Vec<T>,
    row_id: Rc<dyn Fn(&T) -> SharedString>,
    group_by: Option<GroupFn<T>>,
    row_key: Option<RowKeyFn<T>>,
    empty: Option<Text>,
    /// Groups in the order of their first row, not by name.
    groups_in_order: bool,
    multi: bool,
    /// Indices into `rows`, sorted and grouped.
    order: Vec<usize>,
    lines: Vec<Line>,
    line_of: Vec<usize>,
    sort: Option<SortState>,
    widths: HashMap<SharedString, f32>,
    selection: HashSet<SharedString>,
    active: usize,
    anchor: usize,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    row_name: Option<RowName<T>>,
}

impl<T> std::fmt::Debug for DataList<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DataList")
            .field("rows", &self.rows.len())
            .finish_non_exhaustive()
    }
}

impl<T: 'static> EventEmitter<SelectionChanged> for DataList<T> {}
impl<T: 'static> EventEmitter<RowActivated> for DataList<T> {}
impl<T: 'static> EventEmitter<RowMenu> for DataList<T> {}

impl<T: 'static> DataList<T> {
    /// A list named `label`, its rows identified by `row_id`.
    pub fn new(
        label: impl Into<Text>,
        columns: Vec<Column<T>>,
        row_id: impl Fn(&T) -> SharedString + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            label: label.into(),
            row_height: ROW_HEIGHT,
            columns,
            rows: Vec::new(),
            row_id: Rc::new(row_id),
            group_by: None,
            row_key: None,
            empty: None,
            groups_in_order: false,
            multi: true,
            order: Vec::new(),
            lines: Vec::new(),
            line_of: Vec::new(),
            sort: None,
            widths: HashMap::new(),
            selection: HashSet::new(),
            active: 0,
            anchor: 0,
            focus: cx.focus_handle().tab_stop(true),
            scroll: UniformListScrollHandle::new(),
            row_name: None,
        }
    }

    /// The name screen readers give each row (by default the text of the
    /// first column sorted by text, or the row's id).
    #[must_use]
    pub fn row_name(mut self, name: impl Fn(&T) -> SharedString + 'static) -> Self {
        self.row_name = Some(Rc::new(name));
        self
    }

    /// The height of every row, for cells of more than one line
    /// ([`ROW_HEIGHT`] by default).
    #[must_use]
    pub fn row_height(mut self, height: f32) -> Self {
        self.row_height = height.max(ROW_HEIGHT);
        self
    }

    /// The initial sort.
    #[must_use]
    pub fn sorted_by(mut self, column: impl Into<SharedString>, ascending: bool) -> Self {
        self.sort = Some(SortState {
            column: column.into(),
            ascending,
        });
        self
    }

    /// Groups the rows under headers.
    #[must_use]
    pub fn grouped_by(mut self, group: impl Fn(&T) -> SharedString + 'static) -> Self {
        self.group_by = Some(Rc::new(group));
        self
    }

    /// Groups follow the order of their first row instead of their name.
    #[must_use]
    pub fn groups_in_order(mut self) -> Self {
        self.groups_in_order = true;
        self
    }

    /// Changes how rows are grouped (`None`: no groups).
    pub fn set_group_by(&mut self, group: Option<GroupFn<T>>, cx: &mut Context<Self>) {
        self.group_by = group;
        self.rebuild();
        cx.notify();
    }

    /// Keys on the active row, before the list handles them.
    #[must_use]
    pub fn on_row_key(
        mut self,
        handler: impl Fn(&T, &KeyDownEvent, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.row_key = Some(Rc::new(handler));
        self
    }

    /// What is shown when there is no row.
    #[must_use]
    pub fn empty_text(mut self, text: impl Into<Text>) -> Self {
        self.empty = Some(text.into());
        self
    }

    /// One row at most is selected.
    #[must_use]
    pub fn single_selection(mut self) -> Self {
        self.multi = false;
        self
    }

    /// Replaces the columns; the sort and the widths are kept by identifier.
    pub fn set_columns(&mut self, columns: Vec<Column<T>>, cx: &mut Context<Self>) {
        self.columns = columns;
        cx.notify();
    }

    /// Replaces the rows; the selection keeps the rows still present.
    pub fn set_rows(&mut self, rows: Vec<T>, cx: &mut Context<Self>) {
        self.rows = rows;
        let ids: HashSet<SharedString> = self.rows.iter().map(|r| (self.row_id)(r)).collect();
        self.selection.retain(|id| ids.contains(id));
        self.rebuild();
        cx.notify();
    }

    /// The rows, in the order shown.
    pub fn shown(&self) -> impl Iterator<Item = &T> {
        self.order.iter().map(|&i| &self.rows[i])
    }

    /// The selected rows.
    #[must_use]
    pub fn selection(&self) -> &HashSet<SharedString> {
        &self.selection
    }

    /// Replaces the selection (without event).
    pub fn set_selection(&mut self, selection: HashSet<SharedString>, cx: &mut Context<Self>) {
        self.selection = selection;
        cx.notify();
    }

    /// The current sort.
    #[must_use]
    pub fn sort(&self) -> Option<&SortState> {
        self.sort.as_ref()
    }

    fn width_of(&self, column: &Column<T>) -> f32 {
        self.widths.get(&column.id).copied().unwrap_or(column.width)
    }

    fn rebuild(&mut self) {
        let mut order: Vec<usize> = (0..self.rows.len()).collect();
        let key = self.sort.as_ref().and_then(|s| {
            self.columns
                .iter()
                .find(|c| c.id == s.column)
                .and_then(|c| c.sort.clone())
                .map(|k| (k, s.ascending))
        });
        if let Some((key, ascending)) = key {
            let keys: Vec<SortKey> = self.rows.iter().map(|r| key(r)).collect();
            order.sort_by(|&a, &b| {
                let o = compare(&keys[a], &keys[b]);
                if ascending { o } else { o.reverse() }
            });
        }
        let mut lines = Vec::with_capacity(order.len());
        if let Some(group) = &self.group_by {
            let names: Vec<SharedString> = self.rows.iter().map(|r| group(r)).collect();
            if self.groups_in_order {
                let mut first: HashMap<&SharedString, usize> = HashMap::new();
                for &i in &order {
                    let next = first.len();
                    first.entry(&names[i]).or_insert(next);
                }
                order.sort_by_key(|&i| first[&names[i]]);
            } else {
                order.sort_by(|&a, &b| natural_cmp(&names[a], &names[b]));
            }
            let mut start = 0;
            while start < order.len() {
                let name = names[order[start]].clone();
                let end = order[start..]
                    .iter()
                    .position(|&i| names[i] != name)
                    .map_or(order.len(), |n| start + n);
                lines.push(Line::Group {
                    name,
                    count: end - start,
                });
                lines.extend((start..end).map(Line::Row));
                start = end;
            }
        } else {
            lines.extend((0..order.len()).map(Line::Row));
        }
        self.line_of = vec![0; order.len()];
        for (i, line) in lines.iter().enumerate() {
            if let Line::Row(r) = line {
                self.line_of[*r] = i;
            }
        }
        self.order = order;
        self.lines = lines;
        self.active = self.active.min(self.order.len().saturating_sub(1));
    }

    fn id_at(&self, index: usize) -> Option<SharedString> {
        self.order.get(index).map(|&i| (self.row_id)(&self.rows[i]))
    }

    /// Sorts by a column; again on the same column reverses the direction.
    pub fn toggle_sort(&mut self, column: &SharedString, cx: &mut Context<Self>) {
        if !self.columns.iter().any(|c| c.id == *column && c.sort.is_some()) {
            return;
        }
        let ascending = !matches!(&self.sort, Some(s) if s.column == *column && s.ascending);
        self.sort = Some(SortState {
            column: column.clone(),
            ascending,
        });
        self.rebuild();
        cx.notify();
    }

    fn select(&mut self, index: usize, mode: SelectMode, cx: &mut Context<Self>) {
        let Some(id) = self.id_at(index) else {
            return;
        };
        let mode = if self.multi { mode } else { SelectMode::Single };
        match mode {
            SelectMode::Toggle => {
                if !self.selection.remove(&id) {
                    self.selection.insert(id);
                }
                self.anchor = index;
            }
            SelectMode::Range => {
                let (from, to) = (self.anchor.min(index), self.anchor.max(index));
                self.selection = (from..=to).filter_map(|i| self.id_at(i)).collect();
            }
            SelectMode::Single => {
                self.anchor = index;
                self.selection = HashSet::from([id]);
            }
        }
        cx.emit(SelectionChanged(self.selection.clone()));
        cx.notify();
    }

    fn move_to(&mut self, index: usize, extend: bool, cx: &mut Context<Self>) {
        let Some(last) = self.order.len().checked_sub(1) else {
            return;
        };
        self.active = index.min(last);
        self.scroll
            .scroll_to_item(self.line_of[self.active], ScrollStrategy::Top);
        self.select(
            self.active,
            if extend {
                SelectMode::Range
            } else {
                SelectMode::Single
            },
            cx,
        );
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.order.is_empty() {
            return;
        }
        if let Some(handler) = self.row_key.clone()
            && handler(&self.rows[self.order[self.active]], event, window, cx)
        {
            cx.stop_propagation();
            return;
        }
        let m = event.keystroke.modifiers;
        let viewport = nexora_ui::scale::logical(self.scroll.0.borrow().base_handle.bounds().size.height);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a small positive count"
        )]
        let page = ((viewport / nexora_ui::scale::row(self.row_height)).floor() as usize)
            .saturating_sub(1)
            .max(1);
        let a = self.active;
        let target = match event.keystroke.key.as_str() {
            "down" => Some(a + 1),
            "up" => Some(a.saturating_sub(1)),
            "pagedown" => Some(a + page),
            "pageup" => Some(a.saturating_sub(page)),
            "home" => Some(0),
            "end" => Some(usize::MAX),
            _ => None,
        };
        if let Some(target) = target {
            self.move_to(target, m.shift, cx);
        } else {
            match event.keystroke.key.as_str() {
                "space" => self.select(a, SelectMode::Toggle, cx),
                "enter" => {
                    if let Some(id) = self.id_at(a) {
                        cx.emit(RowActivated(id));
                    }
                }
                "a" if m.control && self.multi => {
                    self.selection = (0..self.order.len()).filter_map(|i| self.id_at(i)).collect();
                    cx.emit(SelectionChanged(self.selection.clone()));
                    cx.notify();
                }
                "menu" | "f10" if event.keystroke.key == "menu" || m.shift => {
                    let line = self.line_of[a];
                    let bounds = self.scroll.0.borrow().base_handle.bounds_for_item(line);
                    let position = bounds.map_or_else(|| window.mouse_position(), |b| b.bottom_left());
                    if let Some(id) = self.id_at(a) {
                        cx.emit(RowMenu { id, position });
                    }
                }
                _ => return,
            }
        }
        cx.stop_propagation();
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<T> {
        let theme = theme(cx);
        let list = cx.entity().entity_id();
        let cells: Vec<_> = self
            .columns
            .iter()
            .enumerate()
            .map(|(i, column)| {
                let header = tr(&column.header, cx);
                let sorting = self
                    .sort
                    .as_ref()
                    .filter(|s| s.column == column.id)
                    .map(|s| s.ascending);
                let is_last = i + 1 == self.columns.len();
                let id = column.id.clone();
                text_size(
                    div()
                        .id(("header", i))
                        .accessible(Role::ColumnHeader, header.clone())
                        .relative()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .h_full()
                        .pl(px(if i == 0 { EDGE } else { 8.0 }))
                        .pr(px(if is_last { EDGE } else { 8.0 }))
                        .flex_shrink_0()
                        .when(is_last, |d| d.flex_grow(1.0))
                        .w(px(self.width_of(column)))
                        .when(column.align_end, Styled::justify_end)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.palette.text_muted)
                        .when(column.sort.is_some(), |d| {
                            d.cursor_pointer()
                                .hover(|s| s.text_color(theme.palette.text))
                                .on_click(cx.listener(move |this, _, _, cx| this.toggle_sort(&id, cx)))
                        }),
                    text::XS,
                )
                .when(!column.hide_header, |d| {
                    d.child(div().min_w_0().truncate().child(header))
                })
                .when_some(sorting, |d, ascending| {
                    d.child(
                        Icon::new(if ascending {
                            IconName::ArrowUp
                        } else {
                            IconName::ArrowDown
                        })
                        .size(IconSize::Xs),
                    )
                })
                .when(!is_last, |d| {
                    d.child(
                        div()
                            .id(("resize", i))
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .right(px(-3.0))
                            .w(px(6.0))
                            .cursor_col_resize()
                            .on_drag(ColumnResize { list, column: i }, |_, _, _, cx| {
                                cx.new(|_| NoPreview)
                            })
                            .on_click(|_, _, cx| cx.stop_propagation()),
                    )
                })
            })
            .collect();
        div()
            .id("header-row")
            .accessible(Role::Row, tr(&self.label, cx))
            .flex()
            .flex_shrink_0()
            .h(px(nexora_ui::scale::row(ROW_HEIGHT)))
            .border_b_1()
            .border_color(theme.palette.border)
            .bg(theme.palette.bg_subtle)
            .on_drag_move::<ColumnResize>(cx.listener(
                move |this, event: &gpui::DragMoveEvent<ColumnResize>, _, cx| {
                    let drag = event.drag(cx);
                    if drag.list != list {
                        return;
                    }
                    let column = drag.column;
                    let left: f32 = this.columns[..column].iter().map(|c| this.width_of(c)).sum();
                    let width = (nexora_ui::scale::logical(event.event.position.x - event.bounds.origin.x)
                        - left)
                        .max(this.columns[column].min_width);
                    this.widths.insert(this.columns[column].id.clone(), width);
                    cx.notify();
                },
            ))
            .children(cells)
    }

    #[allow(clippy::too_many_lines, reason = "a row with its cells, selection and menu")]
    fn line(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = theme(cx);
        match &self.lines[index] {
            Line::Group { name, count } => text_size(div(), text::XS)
                .id(("group", index))
                .flex()
                .items_center()
                .gap(px(6.0))
                .h(px(nexora_ui::scale::row(self.row_height)))
                .px(px(EDGE))
                .border_b_1()
                .border_color(theme.palette.border)
                .bg(theme.palette.bg_subtle)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.palette.text_muted)
                .child(name.clone())
                .child(
                    div()
                        .text_color(theme.palette.text_faint)
                        .child(Format::of(cx).number(f64::from(u32::try_from(*count).unwrap_or(u32::MAX)))),
                )
                .into_any_element(),
            Line::Row(r) => {
                let row = &self.rows[self.order[*r]];
                let r = *r;
                let id = (self.row_id)(row);
                let selected = self.selection.contains(&id);
                let active = r == self.active;
                let focused = self.focus.is_focused(window);
                // Rows of several lines align every cell on its first line,
                // so a one-line cell is level with the first line of the
                // others; one-line rows centre their cells.
                let top =
                    (self.row_height > ROW_HEIGHT).then(|| ((self.row_height - 2.0 * LINE) / 2.0).max(4.0));
                let cells: Vec<_> = self
                    .columns
                    .iter()
                    .enumerate()
                    .map(|(i, column)| {
                        div()
                            .flex()
                            .map(|d| match top {
                                Some(top) => d.items_start().pt(px(top)).line_height(text_px(LINE)),
                                None => d.items_center(),
                            })
                            .h_full()
                            .pl(px(if i == 0 { EDGE } else { 8.0 }))
                            .pr(px(if i + 1 == self.columns.len() { EDGE } else { 8.0 }))
                            .flex_shrink_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .w(px(self.width_of(column)))
                            .when(i + 1 == self.columns.len(), |d| d.flex_grow(1.0))
                            .when(column.align_end, Styled::justify_end)
                            .child((column.cell)(row, window, cx))
                    })
                    .collect();
                let name = match &self.row_name {
                    Some(name) => name(row),
                    None => self
                        .columns
                        .iter()
                        .filter_map(|c| c.sort.as_ref())
                        .find_map(|key| match key(row) {
                            SortKey::Text(t) => Some(t.into()),
                            SortKey::Number(_) => None,
                        })
                        .unwrap_or_else(|| id.clone()),
                };
                text_size(
                    div()
                        .id(("row", r))
                        .accessible(Role::Row, name)
                        .aria_selected(selected)
                        .aria_row_index(r + 2)
                        .when(active, StatefulInteractiveElement::aria_active_descendant)
                        .flex()
                        .w_full()
                        .h(px(nexora_ui::scale::row(self.row_height)))
                        .border_b_1()
                        .border_color(theme.palette.border)
                        .text_color(theme.palette.text)
                        .map(|d| {
                            if selected {
                                d.bg(theme.accent_subtle())
                            } else {
                                d.hover(|s| s.bg(theme.palette.surface_hover))
                            }
                        })
                        .when(active && focused, |d| {
                            d.border_1().border_color(theme.focus_ring())
                        })
                        .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                            this.active = r;
                            if event.click_count() >= 2 {
                                if let Some(id) = this.id_at(r) {
                                    cx.emit(RowActivated(id));
                                }
                                return;
                            }
                            let m = event.modifiers();
                            let mode = if m.shift {
                                SelectMode::Range
                            } else if m.control {
                                SelectMode::Toggle
                            } else {
                                SelectMode::Single
                            };
                            this.select(r, mode, cx);
                        }))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                                this.active = r;
                                let Some(id) = this.id_at(r) else {
                                    return;
                                };
                                if !this.selection.contains(&id) {
                                    this.select(r, SelectMode::Single, cx);
                                }
                                cx.emit(RowMenu {
                                    id,
                                    position: event.position,
                                });
                            }),
                        ),
                    text::SM,
                )
                .children(cells)
                .into_any_element()
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SelectMode {
    Single,
    Toggle,
    Range,
}

impl<T: 'static> Focusable for DataList<T> {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl<T: 'static> Render for DataList<T> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let header = self.header(cx);
        let body = if self.rows.is_empty() {
            let empty = self
                .empty
                .clone()
                .unwrap_or_else(|| msg!("ui-dataList-empty").into());
            text_size(div(), text::SM)
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .text_color(theme.palette.text_faint)
                .child(tr(&empty, cx))
                .into_any_element()
        } else {
            uniform_list(
                "data-lines",
                self.lines.len(),
                cx.processor(|this, range: std::ops::Range<usize>, window, cx| {
                    range.map(|i| this.line(i, window, cx)).collect()
                }),
            )
            .flex_1()
            .scrollbar_for(&self.scroll)
            .into_any_element()
        };
        div()
            .id("data-list")
            .accessible(Role::Grid, tr(&self.label, cx))
            .aria_row_count(self.order.len() + 1)
            .track_focus(&self.focus)
            .tab_index(0)
            .on_key_down(cx.listener(Self::on_key))
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .child(header)
            .child(body)
    }
}

/// Milliseconds since the Unix epoch.
#[must_use]
pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

/// Redraws the windows every 30 seconds while relative times are shown.
#[derive(Debug, Default)]
struct RelativeClock {
    running: bool,
    drawn: bool,
}

impl Global for RelativeClock {}

const REFRESH: Duration = Duration::from_secs(30);

fn keep_fresh(cx: &mut App) {
    let clock = cx.default_global::<RelativeClock>();
    clock.drawn = true;
    if clock.running {
        return;
    }
    clock.running = true;
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(REFRESH).await;
            let keep = cx.update(|cx| {
                let clock = cx.default_global::<RelativeClock>();
                // Nothing drawn since the last tick: stop until the next one.
                let keep = std::mem::take(&mut clock.drawn);
                clock.running = keep;
                if keep {
                    cx.refresh_windows();
                }
                keep
            });
            if !keep {
                break;
            }
        }
    })
    .detach();
}

/// "3 minutes ago", refreshed every 30 seconds; the tooltip shows the date.
#[derive(IntoElement, Debug)]
pub struct RelativeTime {
    id: gpui::ElementId,
    at_millis: i64,
    now_millis: Option<i64>,
}

impl RelativeTime {
    /// The time `at_millis` (Unix milliseconds) relative to now.
    #[must_use]
    pub fn new(id: impl Into<gpui::ElementId>, at_millis: i64) -> Self {
        Self {
            id: id.into(),
            at_millis,
            now_millis: None,
        }
    }

    /// A fixed "now" (tests).
    #[must_use]
    pub fn now(mut self, now_millis: i64) -> Self {
        self.now_millis = Some(now_millis);
        self
    }
}

impl RenderOnce for RelativeTime {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.now_millis.is_none() {
            keep_fresh(cx);
        }
        let format = Format::of(cx);
        let label = format.relative(self.at_millis, self.now_millis.unwrap_or_else(now_millis));
        let full = format.date_time(self.at_millis);
        div()
            .id(self.id)
            // Not a Tab stop: screen readers read the full date in its name,
            // and a table of dates would take a Tab per row.
            .accessible(Role::Time, SharedString::from(full.clone()))
            .tooltip(tooltip(Text::data(full), None))
            .child(label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_sort_naturally_without_case() {
        let mut names = vec!["file10", "File2", "file1", "alpha", "Beta"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, ["alpha", "Beta", "file1", "File2", "file10"]);
        assert_eq!(natural_cmp("v007", "v7"), Ordering::Equal);
    }
}
