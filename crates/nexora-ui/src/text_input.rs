//! A text field connected to the platform input: typing, input methods
//! (IME), clipboard, mouse selection, and the keys of Windows text fields.
//! One line, or several (wrapped, scrolled; Enter breaks the line and
//! Ctrl+Enter submits). The editing rules live in [`crate::text_edit`].
//!
//! The drawing element is adapted from the `input` example of GPUI 0.3.0
//! (Apache-2.0, Zed Industries).

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use crate::scale::px;
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, HighlightStyle,
    InteractiveElement, IntoElement, KeyDownEvent, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    PaintQuad, ParentElement, Pixels, Point, Render, Role, ScrollEvent, ShapedLine, SharedString,
    StatefulInteractiveElement, Style, Styled, TextRun, UTF16Selection, UnderlineStyle, WeakFocusHandle,
    Window, WrappedLine, div, fill, point, prelude::FluentBuilder, relative, size,
};

use crate::a11y::Accessible;
use crate::spoken::{SpokenLines, SpokenText};
use crate::text_edit::{EditKind, EditState, History, Unit};
use crate::theme::Theme;
use nexora_i18n::Text;

/// The text changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed(pub String);

/// Enter was pressed (Ctrl+Enter in a multi-line field).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Submitted(pub String);

/// The text fields of the application, so that shortcuts know when a field
/// has the focus (plain keys are then typed, not run).
#[derive(Default)]
pub struct TextFields(Vec<WeakFocusHandle>);

impl gpui::Global for TextFields {}

impl std::fmt::Debug for TextFields {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("TextFields").field(&self.0.len()).finish()
    }
}

/// Whether a text field has the focus.
#[must_use]
pub fn text_field_focused(window: &Window, cx: &App) -> bool {
    cx.try_global::<TextFields>().is_some_and(|f| {
        f.0.iter()
            .filter_map(WeakFocusHandle::upgrade)
            .any(|h| h.is_focused(window))
    })
}

/// Counts `focus` as a text field: while it has the focus, the shortcuts of
/// one key leave the keys to it (an editor drawn without [`TextInput`]).
pub fn count_as_field(focus: &FocusHandle, cx: &mut App) {
    let fields = cx.default_global::<TextFields>();
    fields.0.retain(|h| h.upgrade().is_some());
    fields.0.push(focus.downgrade());
}

/// Whether a field uses a key itself, asked before the shortcuts of the
/// window.
type TakesKey = Rc<dyn Fn(&gpui::Keystroke, &App) -> bool>;

/// The fields that keep some keys for themselves (Ctrl+B in an editor).
#[derive(Default)]
struct OwnKeys(Vec<(WeakFocusHandle, TakesKey)>);

impl gpui::Global for OwnKeys {}

/// Keeps for the field `focus` the keys `takes` answers for: the shortcuts
/// of the window leave them to it while it has the focus.
pub fn keep_keys(
    focus: &FocusHandle,
    takes: impl Fn(&gpui::Keystroke, &App) -> bool + 'static,
    cx: &mut App,
) {
    let fields = cx.default_global::<OwnKeys>();
    fields.0.retain(|(h, _)| h.upgrade().is_some());
    fields.0.push((focus.downgrade(), Rc::new(takes)));
}

/// Whether the focused field uses `key` itself.
#[must_use]
pub fn field_takes(key: &gpui::Keystroke, window: &Window, cx: &App) -> bool {
    let takes = cx.try_global::<OwnKeys>().and_then(|fields| {
        fields.0.iter().find_map(|(handle, takes)| {
            let focused = handle.upgrade().is_some_and(|h| h.is_focused(window));
            focused.then(|| takes.clone())
        })
    });
    takes.is_some_and(|takes| takes(key, cx))
}

/// The colours of a text: styled byte ranges, in order and apart from each
/// other.
pub type Styler = Rc<dyn Fn(&str, &Theme) -> Vec<(Range<usize>, HighlightStyle)>>;

/// A line break-separated paragraph of a multi-line field, as laid out.
struct Paragraph {
    /// Its first byte in the text.
    start: usize,
    /// Of its text and styles: the same again is not laid out again.
    hash: u64,
    line: WrappedLine,
    /// Its top, from the top of the content.
    top: Pixels,
}

/// The rows of a field as high as its container.
const FILLS: usize = 0;

/// A text field.
pub struct TextInput {
    focus: FocusHandle,
    edit: EditState,
    history: History,
    name: Text,
    placeholder: Text,
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    selecting: bool,
    /// Visible lines of a multi-line field.
    rows: Option<usize>,
    /// Most lines of a one-line text that wraps: the field grows with it.
    grows: Option<usize>,
    paragraphs: Vec<Paragraph>,
    line_height: Pixels,
    content_height: Pixels,
    scroll_y: Pixels,
    /// How far a one-line text longer than its field is scrolled.
    scroll_x: Pixels,
    reveal_cursor: bool,
    /// A secret: drawn as `*`, never copied, not exposed to assistive tools.
    masked: bool,
    styler: Option<Styler>,
    /// Grows with each change of the text.
    revision: u64,
    /// What the paragraphs were laid out for.
    laid: Option<Laid>,
}

/// What a layout depends on, besides the lines themselves.
#[derive(Clone, Debug, PartialEq)]
struct Laid {
    revision: u64,
    marked: Option<Range<usize>>,
    theme: Theme,
    metrics: Metrics,
}

/// What every line is laid out with.
#[derive(Clone, Debug, PartialEq)]
struct Metrics {
    width: Pixels,
    font_size: Pixels,
    font: gpui::Font,
}

impl std::fmt::Debug for TextInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextInput")
            .field("edit", &self.edit)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<Changed> for TextInput {}
impl EventEmitter<Submitted> for TextInput {}

impl TextInput {
    /// A field with its accessible `name` and `placeholder`, translated each
    /// time the field is drawn so that a change of language reaches them.
    pub fn new(name: impl Into<Text>, placeholder: impl Into<Text>, cx: &mut Context<Self>) -> Self {
        // A handle given to `track_focus` keeps its own Tab settings: the
        // element's `tab_stop` does not reach it.
        let focus = cx.focus_handle().tab_stop(true);
        let fields = cx.default_global::<TextFields>();
        fields.0.retain(|h| h.upgrade().is_some());
        fields.0.push(focus.downgrade());
        Self {
            focus,
            edit: EditState::default(),
            history: History::default(),
            name: name.into(),
            placeholder: placeholder.into(),
            last_layout: None,
            last_bounds: None,
            selecting: false,
            rows: None,
            grows: None,
            paragraphs: Vec::new(),
            line_height: px(20.0),
            content_height: Pixels::ZERO,
            scroll_y: Pixels::ZERO,
            scroll_x: Pixels::ZERO,
            reveal_cursor: false,
            masked: false,
            styler: None,
            revision: 0,
            laid: None,
        }
    }

    /// A multi-line field as high as its container.
    #[must_use]
    pub fn filling(self) -> Self {
        let mut field = self.multiline(1);
        field.rows = Some(FILLS);
        field
    }

    /// Colours the text (multi-line fields).
    #[must_use]
    pub fn styled_by(mut self, styler: Styler) -> Self {
        self.styler = Some(styler);
        self
    }

    /// A multi-line field showing `rows` lines (it scrolls past them).
    #[must_use]
    pub fn multiline(mut self, rows: usize) -> Self {
        self.rows = Some(rows.max(1));
        self.edit = self.edit.clone().with_multiline();
        self
    }

    /// A one-line text (no line break, Enter submits) that wraps at the edge
    /// of the field, which grows up to `max_rows` lines, then scrolls.
    #[must_use]
    pub fn growing(mut self, max_rows: usize) -> Self {
        self.rows = Some(1);
        self.grows = Some(max_rows.max(1));
        self
    }

    /// A secret (a token): one `*` per byte, so every offset of the text
    /// stays valid in the drawing; copy and cut do nothing.
    #[must_use]
    pub fn masked(mut self) -> Self {
        self.masked = true;
        self
    }

    /// Whether it is drawn on several lines.
    #[must_use]
    pub fn is_multiline(&self) -> bool {
        self.rows.is_some()
    }

    /// Limits the text to `max` characters.
    #[must_use]
    pub fn max_len(mut self, max: usize) -> Self {
        self.edit = self.edit.clone().with_max_len(max);
        self
    }

    /// The text.
    #[must_use]
    pub fn text(&self) -> &str {
        self.edit.text()
    }

    /// The editing state (selection, composition).
    #[must_use]
    pub fn state(&self) -> &EditState {
        &self.edit
    }

    /// Selects the whole text.
    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.edit.select_all();
        self.history.break_group();
        cx.notify();
    }

    /// Replaces the whole text, cursor at the end.
    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.history.record(&self.edit, EditKind::Other, text);
        self.edit.select_all();
        self.edit.replace(None, text);
        self.changed(window, cx);
    }

    /// Replaces `range` by `text`, then selects `selection` (bytes of the
    /// new text): one step of the undo history.
    pub fn edit(
        &mut self,
        range: Range<usize>,
        text: &str,
        selection: &Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.history.record(&self.edit, EditKind::Other, text);
        self.edit.replace(Some(range), text);
        self.edit.collapse(selection.start);
        if !selection.is_empty() {
            self.edit.select_to(selection.end);
        }
        self.changed(window, cx);
    }

    /// The byte drawn at `position` (of the window); `None` outside the
    /// lines.
    #[must_use]
    pub fn offset_at(&self, position: Point<Pixels>) -> Option<usize> {
        let bounds = self.last_bounds.filter(|b| b.contains(&position))?;
        let below = position.y - bounds.top() + self.scroll_y > self.content_height;
        (!below).then(|| self.index_at(position))
    }

    /// Where `offset` is drawn in the window (multi-line).
    #[must_use]
    pub fn position_of(&self, offset: usize) -> Option<Bounds<Pixels>> {
        let origin = self.last_bounds?.origin - point(Pixels::ZERO, self.scroll_y);
        let at = self.point_for(offset)?;
        Some(Bounds::new(origin + at, size(px(1.5), self.line_height)))
    }

    /// How far the text is scrolled, from 0 to 1; `None` when it fits.
    #[must_use]
    pub fn scrolled(&self) -> Option<f32> {
        let hidden = self.content_height - self.last_bounds?.size.height;
        (hidden > px(1.0)).then(|| (self.scroll_y / hidden).clamp(0.0, 1.0))
    }

    /// Scrolls the text, from 0 to 1.
    pub fn scroll_to(&mut self, fraction: f32, cx: &mut Context<Self>) {
        if let Some(bounds) = self.last_bounds {
            let hidden = (self.content_height - bounds.size.height).max(Pixels::ZERO);
            self.scroll_y = hidden * fraction.clamp(0.0, 1.0);
            cx.notify();
        }
    }

    /// Puts the cursor before the first character and shows the start of
    /// the text: a long text just loaded is read from its beginning.
    pub fn move_to_start(&mut self, cx: &mut Context<Self>) {
        self.edit.collapse(0);
        self.scroll_y = Pixels::ZERO;
        self.scroll_x = Pixels::ZERO;
        self.reveal_cursor = true;
        cx.notify();
    }

    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reveal_cursor = true;
        self.revision += 1;
        cx.emit(Changed(self.edit.text().to_string()));
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn moved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reveal_cursor = true;
        self.history.break_group();
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn copy(&self, cx: &mut Context<Self>) {
        if !self.masked && !self.edit.selection().is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.edit.selected_text().to_string()));
        }
    }

    /// The keys that differ in a multi-line field; returns true when handled.
    fn on_multiline_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.is_multiline() {
            return false;
        }
        let m = event.keystroke.modifiers;
        match (event.keystroke.key.as_str(), m.control, m.shift) {
            ("up" | "down", false, _) => {
                self.move_vertically(event.keystroke.key == "down", m.shift);
                self.moved(window, cx);
                true
            }
            ("pageup" | "pagedown", false, _) => {
                let height = self.last_bounds.map_or(Pixels::ZERO, |b| b.size.height);
                let mut left = height - self.line_height;
                while left > Pixels::ZERO {
                    self.move_vertically(event.keystroke.key == "pagedown", m.shift);
                    left -= self.line_height;
                }
                self.moved(window, cx);
                true
            }
            ("home" | "end", false, _) => {
                let line = self.edit.line_bounds(self.edit.cursor());
                let to = if event.keystroke.key == "end" {
                    line.end
                } else {
                    line.start
                };
                if m.shift {
                    self.edit.select_to(to);
                } else {
                    self.edit.collapse(to);
                }
                self.moved(window, cx);
                true
            }
            // Submits, as in a one-line field.
            ("enter", _, _) if !self.edit.is_multiline() => false,
            ("enter", false, false) => {
                self.history.record(&self.edit, EditKind::Typing, "\n");
                self.edit.replace(None, "\n");
                self.changed(window, cx);
                true
            }
            ("enter", true, false) => {
                cx.emit(Submitted(self.edit.text().to_string()));
                true
            }
            _ => false,
        }
    }

    /// The keys of a Windows text field. Typed characters do not come here:
    /// they arrive through the input handler (and the input method).
    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = event.keystroke.modifiers;
        let unit = if m.control { Unit::Word } else { Unit::Grapheme };
        let handled = self.on_multiline_key(event, window, cx)
            || match (event.keystroke.key.as_str(), m.control, m.shift) {
                ("left" | "right", _, _) => {
                    self.edit
                        .move_cursor(event.keystroke.key == "right", unit, m.shift);
                    self.moved(window, cx);
                    true
                }
                ("home" | "end", _, _) => {
                    self.edit
                        .move_cursor(event.keystroke.key == "end", Unit::All, m.shift);
                    self.moved(window, cx);
                    true
                }
                ("backspace" | "delete", _, _) => {
                    let before = self.edit.clone();
                    let done = if event.keystroke.key == "delete" {
                        self.edit.delete(unit)
                    } else {
                        self.edit.backspace(unit)
                    };
                    if done {
                        self.history.record(&before, EditKind::Deleting, "");
                        self.changed(window, cx);
                    } else {
                        window.play_system_bell();
                    }
                    true
                }
                ("a", true, false) => {
                    self.edit.select_all();
                    self.moved(window, cx);
                    true
                }
                ("c", true, false) => {
                    self.copy(cx);
                    true
                }
                ("x", true, false) => {
                    self.copy(cx);
                    if !self.edit.selection().is_empty() {
                        self.history.record(&self.edit, EditKind::Other, "");
                        self.edit.replace(None, "");
                        self.changed(window, cx);
                    }
                    true
                }
                ("v", true, false) => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        self.history.record(&self.edit, EditKind::Other, &text);
                        self.edit.replace(None, &text);
                        self.changed(window, cx);
                    }
                    true
                }
                ("z" | "y", true, false) | ("z", true, true) => {
                    let redo = event.keystroke.key == "y" || m.shift;
                    let done = if redo {
                        self.history.redo(&mut self.edit)
                    } else {
                        self.history.undo(&mut self.edit)
                    };
                    if done {
                        self.changed(window, cx);
                    } else {
                        window.play_system_bell();
                    }
                    true
                }
                ("enter", false, false) => {
                    cx.emit(Submitted(self.edit.text().to_string()));
                    true
                }
                _ => false,
            };
        if handled {
            cx.stop_propagation();
        }
    }

    /// Where `offset` is drawn, from the top left of the content (multi-line).
    fn point_for(&self, offset: usize) -> Option<Point<Pixels>> {
        let p = self.paragraphs.iter().rev().find(|p| p.start <= offset)?;
        let local = (offset - p.start).min(p.line.len());
        let at = p.line.position_for_index(local, self.line_height)?;
        Some(point(at.x, p.top + at.y))
    }

    /// The offset closest to `at`, from the top left of the content (multi-line).
    fn offset_for(&self, at: Point<Pixels>) -> usize {
        let Some(p) = self
            .paragraphs
            .iter()
            .rev()
            .find(|p| p.top <= at.y)
            .or_else(|| self.paragraphs.first())
        else {
            return 0;
        };
        let height = p.line.size(self.line_height).height;
        let y = (at.y - p.top)
            .max(Pixels::ZERO)
            .min(height - px(1.0))
            .max(Pixels::ZERO);
        let local = p
            .line
            .closest_index_for_position(point(at.x, y), self.line_height)
            .unwrap_or_else(|i| i);
        (p.start + local).min(self.edit.text().len())
    }

    /// Up or Down in a multi-line field: the same x, one row away.
    fn move_vertically(&mut self, down: bool, extend: bool) {
        let cursor = self.edit.cursor();
        let target = match self.point_for(cursor) {
            Some(at) if !down && at.y < self.line_height / 2.0 => 0,
            Some(at) if down && at.y + self.line_height >= self.content_height => self.edit.text().len(),
            Some(at) => {
                let dy = if down { self.line_height } else { -self.line_height };
                self.offset_for(point(at.x, at.y + dy + self.line_height / 2.0))
            }
            None => cursor,
        };
        if extend {
            self.edit.select_to(target);
        } else {
            self.edit.collapse(target);
        }
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(bounds) = self.last_bounds.filter(|_| self.is_multiline()) else {
            return;
        };
        let max = (self.content_height - bounds.size.height).max(Pixels::ZERO);
        let delta = event.delta.pixel_delta(self.line_height).y;
        if max > Pixels::ZERO {
            // The text scrolls: the page around it does not, even at its ends.
            cx.stop_propagation();
        }
        let next = (self.scroll_y - delta).max(Pixels::ZERO).min(max);
        if next != self.scroll_y {
            self.scroll_y = next;
            cx.notify();
        }
    }

    fn index_at(&self, position: Point<Pixels>) -> usize {
        if self.is_multiline() {
            let Some(bounds) = self.last_bounds else {
                return 0;
            };
            let at = position - bounds.origin;
            return self.offset_for(point(at.x, at.y + self.scroll_y));
        }
        let (Some(bounds), Some(line)) = (self.last_bounds, self.last_layout.as_ref()) else {
            return 0;
        };
        if self.edit.text().is_empty() || position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return self.edit.text().len();
        }
        line.closest_index_for_x(position.x - bounds.left() + self.scroll_x)
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.selecting = true;
        window.focus(&self.focus, cx);
        let at = self.index_at(event.position);
        if event.modifiers.shift {
            self.edit.select_to(at);
        } else if event.click_count == 2 && self.edit.is_multiline() {
            let word = word_at(self.edit.text(), at);
            self.edit.collapse(word.start);
            self.edit.select_to(word.end);
        } else if event.click_count == 3 && self.edit.is_multiline() {
            let line = self.edit.line_bounds(at);
            self.edit.collapse(line.start);
            self.edit.select_to(line.end);
        } else if event.click_count >= 2 {
            self.edit.select_all();
        } else {
            self.edit.collapse(at);
        }
        self.moved(window, cx);
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.selecting && event.dragging() {
            self.edit.select_to(self.index_at(event.position));
            self.moved(window, cx);
        }
    }
}

/// The word at `at`, or the run of other characters.
fn word_at(text: &str, at: usize) -> Range<usize> {
    let kind = |c: char| (c.is_alphanumeric() || c == '_', c.is_whitespace(), c == '\n');
    let after = text[at..].chars().next().filter(|c| *c != '\n');
    let Some(kept) = after.or_else(|| text[..at].chars().next_back()).map(kind) else {
        return at..at;
    };
    let end = text[at..]
        .char_indices()
        .find(|(_, c)| kind(*c) != kept)
        .map_or(text.len(), |(i, _)| at + i);
    let start = text[..at]
        .char_indices()
        .rev()
        .find(|(_, c)| kind(*c) != kept)
        .map_or(0, |(i, c)| i + c.len_utf8());
    start..end
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let bytes = self.edit.range_from_utf16(&range);
        actual.replace(self.edit.range_to_utf16(&bytes));
        Some(self.edit.text()[bytes].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let selection = self.edit.selection();
        Some(UTF16Selection {
            range: self.edit.range_to_utf16(&selection),
            reversed: self.edit.cursor() == selection.start && !selection.is_empty(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.edit.marked().map(|r| self.edit.range_to_utf16(&r))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.edit.unmark();
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.edit.marked().is_none() {
            self.history.record(&self.edit, EditKind::Typing, text);
        }
        let range = range.map(|r| self.edit.range_from_utf16(&r));
        self.edit.replace(range, text);
        self.changed(window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|r| self.edit.range_from_utf16(&r));
        // `selected` counts UTF-16 units inside `text`.
        let selected = selected.map(|r| {
            let to_bytes = |units: usize| {
                let mut count = 0;
                text.char_indices()
                    .find(|(_, ch)| {
                        count += ch.len_utf16();
                        count > units
                    })
                    .map_or(text.len(), |(i, _)| i)
            };
            to_bytes(r.start)..to_bytes(r.end)
        });
        if self.edit.marked().is_none() {
            self.history.record(&self.edit, EditKind::Typing, text);
        }
        self.edit.replace_and_mark(range, text, selected);
        self.changed(window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let bytes = self.edit.range_from_utf16(&range);
        if self.is_multiline() {
            let (start, end) = (self.point_for(bytes.start)?, self.point_for(bytes.end)?);
            let origin = bounds.origin - point(Pixels::ZERO, self.scroll_y);
            let end = if end.y > start.y {
                point(start.x, start.y)
            } else {
                end
            };
            return Some(Bounds::from_corners(
                origin + start,
                origin + point(end.x, end.y + self.line_height),
            ));
        }
        let line = self.last_layout.as_ref()?;
        let left = bounds.left() - self.scroll_x;
        Some(Bounds::from_corners(
            point(left + line.x_for_index(bytes.start), bounds.top()),
            point(left + line.x_for_index(bytes.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let local = self.last_bounds?.localize(&position)?;
        let index = if self.is_multiline() {
            self.offset_for(point(local.x, local.y + self.scroll_y))
        } else {
            self.last_layout
                .as_ref()?
                .closest_index_for_x(local.x + self.scroll_x)
        };
        Some(self.edit.to_utf16(index))
    }
}

struct TextElement {
    input: Entity<TextInput>,
}

struct Prepaint {
    line: Option<ShapedLine>,
    paragraphs: Vec<Paragraph>,
    laid: Option<Laid>,
    cursor: Option<PaintQuad>,
    selection: Vec<PaintQuad>,
    scroll_y: Pixels,
    scroll_x: Pixels,
    content_height: Pixels,
    line_height: Pixels,
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let input = self.input.read(cx);
        let rows = input.rows.unwrap_or(1);
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        if let Some(max_rows) = input.grows {
            return (grown_layout(input, max_rows, style, window, cx), ());
        }
        #[allow(clippy::cast_precision_loss, reason = "a few rows")]
        let height = window.line_height() * rows as f32;
        style.size.height = if rows == FILLS {
            relative(1.).into()
        } else {
            height.into()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let theme = cx.try_global::<Theme>().cloned().unwrap_or_default();
        let style = window.text_style();
        if self.input.read(cx).rows.is_some() {
            let old = self.input.update(cx, |input, _| {
                (std::mem::take(&mut input.paragraphs), input.laid.take())
            });
            let input = self.input.read(cx);
            let (paragraphs, laid) = lay_out(input, old, &style, bounds.size.width, &theme, window, cx);
            return multi_prepaint(input, paragraphs, laid, bounds, &theme, window.line_height());
        }
        let input = self.input.read(cx);
        let text: SharedString = if input.masked {
            "*".repeat(input.edit.text().len()).into()
        } else {
            input.edit.text().to_string().into()
        };
        let (shown, color) = if text.is_empty() {
            (
                crate::i18n::text(&input.placeholder, cx),
                theme.palette.text_faint.into(),
            )
        } else {
            (text, style.color)
        };
        let run = TextRun {
            len: shown.len(),
            font: style.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        // The text being composed is underlined.
        let runs: Vec<TextRun> = match input.edit.marked().filter(|_| !input.edit.text().is_empty()) {
            Some(marked) => [
                TextRun {
                    len: marked.start,
                    ..run.clone()
                },
                TextRun {
                    len: marked.end - marked.start,
                    underline: Some(UnderlineStyle {
                        color: Some(color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: shown.len() - marked.end,
                    ..run
                },
            ]
            .into_iter()
            .filter(|r| r.len > 0)
            .collect(),
            None => vec![run],
        };
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window.text_system().shape_line(shown, font_size, &runs, None);
        let scroll_x = horizontal_scroll(
            input.scroll_x,
            line.x_for_index(input.edit.cursor().min(input.edit.text().len())),
            line.width,
            bounds.size.width,
        );
        let bounds = Bounds::new(point(bounds.left() - scroll_x, bounds.top()), bounds.size);
        let selection = input.edit.selection();
        let (selection, cursor) = if selection.is_empty() {
            let x = line.x_for_index(input.edit.cursor().min(input.edit.text().len()));
            let caret = Bounds::new(
                point(bounds.left() + x, bounds.top()),
                size(px(1.5), bounds.size.height),
            );
            (
                Vec::new(),
                Some(fill(caret, gpui::Hsla::from(theme.palette.text))),
            )
        } else {
            let area = Bounds::from_corners(
                point(bounds.left() + line.x_for_index(selection.start), bounds.top()),
                point(bounds.left() + line.x_for_index(selection.end), bounds.bottom()),
            );
            (vec![fill(area, theme.accent.color.alpha(0.30))], None)
        };
        Prepaint {
            line: Some(line),
            paragraphs: Vec::new(),
            laid: None,
            cursor,
            selection,
            scroll_y: Pixels::ZERO,
            scroll_x,
            content_height: window.line_height(),
            line_height: window.line_height(),
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.input.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.input.clone()), cx);
        if prepaint.line.is_none() {
            multi_paint(&self.input, bounds, prepaint, window, cx);
            return;
        }
        let Some(line) = prepaint.line.take() else { return };
        let scroll_x = prepaint.scroll_x;
        // A text longer than the field is clipped to it, scrolled to the cursor.
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            for selection in prepaint.selection.drain(..) {
                window.paint_quad(selection);
            }
            if let Err(e) = line.paint(
                point(bounds.left() - scroll_x, bounds.top()),
                window.line_height(),
                gpui::TextAlign::Left,
                None,
                window,
                cx,
            ) {
                tracing::warn!(error = %e, "text field not painted");
            }
            if focus.is_focused(window)
                && let Some(cursor) = prepaint.cursor.take()
            {
                window.paint_quad(cursor);
            }
        });
        self.input.update(cx, |input, _| {
            input.last_layout = Some(line);
            input.last_bounds = Some(bounds);
            input.scroll_x = scroll_x;
        });
    }
}

/// The scroll of a one-line field: unchanged while the cursor stays
/// visible, else just enough to show it; none when the text fits.
fn horizontal_scroll(current: Pixels, cursor_x: Pixels, text_width: Pixels, width: Pixels) -> Pixels {
    // Room for the caret after the last character.
    let room = width - px(2.0);
    if text_width <= room || room <= Pixels::ZERO {
        return Pixels::ZERO;
    }
    let mut scroll = current.min(text_width - room).max(Pixels::ZERO);
    if cursor_x < scroll {
        scroll = cursor_x;
    } else if cursor_x > scroll + room {
        scroll = cursor_x - room;
    }
    scroll
}

/// The layout of a field as high as its wrapped text, `max_rows` lines at
/// most: measured once its width is known.
fn grown_layout(input: &TextInput, max_rows: usize, style: Style, window: &mut Window, cx: &App) -> LayoutId {
    let shown: SharedString = if input.edit.text().is_empty() {
        crate::i18n::text(&input.placeholder, cx)
    } else {
        input.edit.text().to_string().into()
    };
    let text_style = window.text_style();
    let font_size = text_style.font_size.to_pixels(window.rem_size());
    let line_height = window.line_height();
    let run = TextRun {
        len: shown.len(),
        font: text_style.font(),
        color: text_style.color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window.request_measured_layout(style, move |known, available, window, _| {
        let width = known.width.or(match available.width {
            gpui::AvailableSpace::Definite(width) => Some(width),
            _ => None,
        });
        let text_height = window
            .text_system()
            .shape_text(shown.clone(), font_size, std::slice::from_ref(&run), width, None)
            .unwrap_or_default()
            .iter()
            .map(|line| line.size(line_height).height)
            .fold(Pixels::ZERO, |sum, height| sum + height);
        #[allow(clippy::cast_precision_loss, reason = "a few rows")]
        let most = line_height * max_rows as f32;
        size(width.unwrap_or_default(), text_height.max(line_height).min(most))
    })
}

impl Paragraph {
    fn height(&self, line_height: Pixels) -> Pixels {
        self.line.size(line_height).height.max(line_height)
    }
}

/// The runs of a line starting at `start`: the styles that touch it (the
/// first ones of `styles` may be before it), and the text being composed.
fn line_runs(
    base: &TextRun,
    len: usize,
    start: usize,
    styles: &[(Range<usize>, HighlightStyle)],
    marked: Option<&Range<usize>>,
) -> Vec<TextRun> {
    let mut runs: Vec<TextRun> = Vec::new();
    let mut at = 0;
    let mut push = |end: usize, run: &TextRun, at: &mut usize| {
        if end > *at {
            runs.push(TextRun {
                len: end - *at,
                ..run.clone()
            });
            *at = end;
        }
    };
    for (range, style) in styles {
        if range.start >= start + len {
            break;
        }
        let from = range.start.saturating_sub(start).min(len);
        let to = range.end.saturating_sub(start).min(len);
        if to <= at {
            continue;
        }
        push(from, base, &mut at);
        let mut run = base.clone();
        run.font.weight = style.font_weight.unwrap_or(run.font.weight);
        run.font.style = style.font_style.unwrap_or(run.font.style);
        run.color = style.color.unwrap_or(run.color);
        run.background_color = style.background_color;
        run.underline = style.underline;
        run.strikethrough = style.strikethrough;
        push(to, &run, &mut at);
    }
    push(len, base, &mut at);
    match marked {
        Some(m) if m.start < start + len && m.end > start => {
            underlined(runs, m.start.saturating_sub(start)..(m.end - start).min(len))
        }
        _ => runs,
    }
}

/// `runs` with `range` underlined.
fn underlined(runs: Vec<TextRun>, range: Range<usize>) -> Vec<TextRun> {
    let mut out = Vec::with_capacity(runs.len() + 2);
    let mut start = 0;
    for run in runs {
        let end = start + run.len;
        let cuts = [
            start,
            range.start.clamp(start, end),
            range.end.clamp(start, end),
            end,
        ];
        for (i, pair) in cuts.windows(2).enumerate() {
            if pair[1] > pair[0] {
                out.push(TextRun {
                    len: pair[1] - pair[0],
                    underline: if i == 1 {
                        Some(UnderlineStyle {
                            color: Some(run.color),
                            thickness: px(1.0),
                            wavy: false,
                        })
                    } else {
                        run.underline
                    },
                    ..run.clone()
                });
            }
        }
        start = end;
    }
    out
}

fn line_hash(text: &str, runs: &[TextRun]) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    for run in runs {
        run.len.hash(&mut hasher);
        run.font.hash(&mut hasher);
        run.color.hash(&mut hasher);
        run.background_color.hash(&mut hasher);
        run.underline.is_some().hash(&mut hasher);
        run.strikethrough.is_some().hash(&mut hasher);
    }
    hasher.finish()
}

/// The paragraphs of a multi-line field. The lines that did not change since
/// the last time are taken from `old`: a long text stays quick to edit.
fn lay_out(
    input: &TextInput,
    (old, old_laid): (Vec<Paragraph>, Option<Laid>),
    style: &gpui::TextStyle,
    width: Pixels,
    theme: &Theme,
    window: &mut Window,
    cx: &App,
) -> (Vec<Paragraph>, Option<Laid>) {
    let text = input.edit.text();
    let font_size = style.font_size.to_pixels(window.rem_size());
    let line_height = window.line_height();
    let laid = Laid {
        revision: input.revision,
        marked: input.edit.marked(),
        theme: theme.clone(),
        metrics: Metrics {
            width,
            font_size,
            font: style.font(),
        },
    };
    // The placeholder changes with the language, not with the text.
    if !text.is_empty() && !input.masked && old_laid.as_ref() == Some(&laid) && !old.is_empty() {
        return (old, Some(laid));
    }
    let mut known: HashMap<u64, Vec<WrappedLine>> = HashMap::new();
    if old_laid.is_some_and(|l| l.metrics == laid.metrics) {
        for p in old {
            known.entry(p.hash).or_default().push(p.line);
        }
    }
    let placeholder;
    let (shown, color): (&str, gpui::Hsla) = if text.is_empty() {
        placeholder = crate::i18n::text(&input.placeholder, cx);
        (&placeholder, theme.palette.text_faint.into())
    } else {
        (text, style.color)
    };
    let base = TextRun {
        len: 0,
        font: style.font(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let styles = match &input.styler {
        Some(styler) if !text.is_empty() => styler(text, theme),
        _ => Vec::new(),
    };
    let marked = laid.marked.as_ref().filter(|_| !text.is_empty());
    let mut paragraphs = Vec::new();
    let (mut start, mut top, mut first) = (0, Pixels::ZERO, 0);
    for line in shown.split('\n') {
        while styles.get(first).is_some_and(|(r, _)| r.end <= start) {
            first += 1;
        }
        let runs = line_runs(&base, line.len(), start, &styles[first..], marked);
        let hash = line_hash(line, &runs);
        let shaped = known.get_mut(&hash).and_then(Vec::pop).or_else(|| {
            window
                .text_system()
                .shape_text(line.to_string().into(), font_size, &runs, Some(width), None)
                .ok()?
                .into_iter()
                .next()
        });
        let paragraph = Paragraph {
            start,
            hash,
            line: shaped.unwrap_or_default(),
            top,
        };
        top += paragraph.height(line_height);
        start += line.len() + 1;
        paragraphs.push(paragraph);
    }
    (paragraphs, Some(laid))
}

/// Places what is over a multi-line field: cursor, selection, and
/// the scroll that keeps the cursor visible after a move or an edit.
fn multi_prepaint(
    input: &TextInput,
    paragraphs: Vec<Paragraph>,
    laid: Option<Laid>,
    bounds: Bounds<Pixels>,
    theme: &Theme,
    line_height: Pixels,
) -> Prepaint {
    let caret = gpui::Hsla::from(theme.palette.text);
    let selected = gpui::Hsla::from(theme.accent.color.alpha(0.30));
    let empty = input.edit.text().is_empty();
    let content_height = paragraphs
        .last()
        .map_or(line_height, |p| p.top + p.height(line_height));
    let at = |offset: usize| -> Option<Point<Pixels>> {
        if empty {
            return Some(point(Pixels::ZERO, Pixels::ZERO));
        }
        let p = paragraphs.iter().rev().find(|p| p.start <= offset)?;
        let local = (offset - p.start).min(p.line.len());
        let pos = p.line.position_for_index(local, line_height)?;
        Some(point(pos.x, p.top + pos.y))
    };
    let cursor_at = at(input.edit.cursor()).unwrap_or_default();
    // Keep the cursor visible after a move or an edit; the wheel scrolls freely.
    let max_scroll = (content_height - bounds.size.height).max(Pixels::ZERO);
    let mut scroll_y = input.scroll_y.min(max_scroll);
    if input.reveal_cursor {
        if cursor_at.y < scroll_y {
            scroll_y = cursor_at.y;
        } else if cursor_at.y + line_height > scroll_y + bounds.size.height {
            scroll_y = cursor_at.y + line_height - bounds.size.height;
        }
    }
    let origin = bounds.origin - point(Pixels::ZERO, scroll_y);
    let selection = input.edit.selection();
    let mut quads = Vec::new();
    let (mut cursor, width) = (None, bounds.size.width);
    if selection.is_empty() {
        let quad = Bounds::new(origin + cursor_at, size(px(1.5), line_height));
        cursor = Some(fill(quad, caret));
    } else if let (Some(a), Some(b)) = (at(selection.start), at(selection.end)) {
        let row = |x0: Pixels, x1: Pixels, y: Pixels| {
            fill(
                Bounds::from_corners(origin + point(x0, y), origin + point(x1, y + line_height)),
                selected,
            )
        };
        if a.y == b.y {
            quads.push(row(a.x, b.x, a.y));
        } else {
            quads.push(row(a.x, width, a.y));
            let mut y = a.y + line_height;
            // Only the rows in sight.
            if y + line_height < scroll_y {
                y += line_height * ((scroll_y - y) / line_height).floor();
            }
            while y < b.y.min(scroll_y + bounds.size.height) {
                quads.push(row(Pixels::ZERO, width, y));
                y += line_height;
            }
            quads.push(row(Pixels::ZERO, b.x, b.y));
        }
    }
    Prepaint {
        line: None,
        paragraphs,
        laid,
        cursor,
        selection: quads,
        scroll_y,
        scroll_x: Pixels::ZERO,
        content_height,
        line_height,
    }
}

/// Where the text shown is in a field with more lines than its height.
fn thumb(bounds: Bounds<Pixels>, content: Pixels, scroll_y: Pixels) -> Option<Bounds<Pixels>> {
    let (height, width) = (bounds.size.height, px(4.0));
    let hidden = content - height;
    if hidden <= gpui::px(0.5) || height <= Pixels::ZERO {
        return None;
    }
    let length = (height * (height / content)).max(px(16.0)).min(height);
    let top = (height - length) * (scroll_y / hidden).clamp(0.0, 1.0);
    let origin = point(bounds.right() - width, bounds.top() + top);
    Some(Bounds::new(origin, size(width, length)))
}

/// Paints a multi-line field, clipped to its bounds.
fn multi_paint(
    input: &Entity<TextInput>,
    bounds: Bounds<Pixels>,
    prepaint: &mut Prepaint,
    window: &mut Window,
    cx: &mut App,
) {
    let focus = input.read(cx).focus.clone();
    window.handle_input(&focus, ElementInputHandler::new(bounds, input.clone()), cx);
    let paragraphs = std::mem::take(&mut prepaint.paragraphs);
    let laid = prepaint.laid.take();
    let (line_height, scroll_y) = (prepaint.line_height, prepaint.scroll_y);
    window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
        for selection in prepaint.selection.drain(..) {
            window.paint_quad(selection);
        }
        for p in &paragraphs {
            // Only the lines in sight.
            if p.top > scroll_y + bounds.size.height {
                break;
            }
            if p.top + p.height(line_height) < scroll_y {
                continue;
            }
            let origin = point(bounds.left(), bounds.top() + p.top - scroll_y);
            if let Err(e) = p
                .line
                .paint(origin, line_height, gpui::TextAlign::Left, None, window, cx)
            {
                tracing::warn!(error = %e, "text field not painted");
            }
        }
        if focus.is_focused(window)
            && let Some(cursor) = prepaint.cursor.take()
        {
            window.paint_quad(cursor);
        }
        if let Some(thumb) = thumb(bounds, prepaint.content_height, scroll_y) {
            let theme = cx.try_global::<Theme>().cloned().unwrap_or_default();
            let color = theme.palette.text_faint.alpha(0.45);
            window.paint_quad(fill(thumb, color).corner_radii(thumb.size.width / 2.0));
        }
    });
    let content_height = prepaint.content_height;
    input.update(cx, |input, _| {
        input.paragraphs = paragraphs;
        input.laid = laid;
        input.line_height = line_height;
        input.content_height = content_height;
        input.scroll_y = scroll_y;
        input.reveal_cursor = false;
        input.last_bounds = Some(bounds);
    });
}

impl TextInput {
    /// The lines and the selection, for a screen reader.
    fn spoken(&self) -> SpokenText {
        let text = self.edit.text();
        let place = |at: usize| {
            let before = &text[..at];
            let start = before.rfind('\n').map_or(0, |i| i + 1);
            (before.matches('\n').count(), at - start)
        };
        let lines: Vec<&str> = text.split('\n').collect();
        let selection = self.edit.selection();
        SpokenText::new(&lines, place(selection.start), place(selection.end))
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = crate::i18n::text(&self.name, cx);
        let spoken = (window.is_a11y_active() && !self.masked).then(|| self.spoken());
        let role = if self.edit.is_multiline() {
            Role::MultilineTextInput
        } else {
            Role::TextInput
        };
        div()
            .id(("text-input", cx.entity_id()))
            .accessible(role, name)
            .when(!self.masked, |d| {
                d.aria_value(SharedString::from(self.edit.text().to_string()))
            })
            .when_some(spoken, |d, spoken| {
                d.a11y_synthetic_children(move |tree| spoken.describe(&SpokenLines::default(), tree))
            })
            .aria_placeholder(crate::i18n::text(&self.placeholder, cx))
            .track_focus(&self.focus)
            .tab_stop(true)
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.selecting = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.selecting = false),
            )
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll(cx.listener(Self::on_scroll))
            .w_full()
            .when(self.rows == Some(FILLS), Styled::h_full)
            .child(TextElement { input: cx.entity() })
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext, TestAppContext, VisualTestContext};

    struct Form {
        input: Entity<TextInput>,
        submitted: Vec<String>,
        _subscription: gpui::Subscription,
    }

    impl Render for Form {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.input.clone())
        }
    }

    fn form(cx: &mut TestAppContext) -> (Entity<Form>, &mut VisualTestContext) {
        form_with(cx, None)
    }

    fn form_with(cx: &mut TestAppContext, rows: Option<usize>) -> (Entity<Form>, &mut VisualTestContext) {
        form_built(cx, move |input| match rows {
            Some(rows) => input.multiline(rows),
            None => input,
        })
    }

    fn form_built(
        cx: &mut TestAppContext,
        build: impl FnOnce(TextInput) -> TextInput + 'static,
    ) -> (Entity<Form>, &mut VisualTestContext) {
        cx.update(|cx| cx.set_global(Theme::default()));
        let (view, cx) = cx.add_window_view(|window, cx| {
            let input = cx.new(|cx| {
                build(TextInput::new(
                    Text::data("Search"),
                    Text::data("Type to search"),
                    cx,
                ))
            });
            let subscription = cx.subscribe(&input, |this: &mut Form, _, event: &Submitted, _| {
                this.submitted.push(event.0.clone());
            });
            window.focus(&input.focus_handle(cx), cx);
            Form {
                input,
                submitted: Vec::new(),
                _subscription: subscription,
            }
        });
        cx.run_until_parked();
        (view, cx)
    }

    fn text(view: &Entity<Form>, cx: &mut VisualTestContext) -> String {
        let input = view.read_with(cx, |f, _| f.input.clone());
        input.read_with(cx, |i, _| i.text().to_string())
    }

    #[gpui::test]
    fn typing_editing_keys_and_clipboard(cx: &mut TestAppContext) {
        let (view, cx) = form(cx);
        assert!(cx.update(|window, cx| text_field_focused(window, cx)));
        cx.simulate_input("héllo wörld");
        assert_eq!(text(&view, cx), "héllo wörld");
        cx.simulate_keystrokes("ctrl-backspace");
        assert_eq!(text(&view, cx), "héllo ");
        cx.simulate_keystrokes("backspace home delete");
        assert_eq!(text(&view, cx), "éllo");
        cx.simulate_keystrokes("ctrl-a ctrl-x");
        assert_eq!(text(&view, cx), "");
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
            Some("éllo")
        );
        cx.simulate_keystrokes("ctrl-v ctrl-v");
        assert_eq!(text(&view, cx), "élloéllo");
        cx.simulate_keystrokes("ctrl-z");
        assert_eq!(text(&view, cx), "éllo", "the paste is undone");
        cx.simulate_keystrokes("ctrl-y");
        assert_eq!(text(&view, cx), "élloéllo");
        cx.simulate_keystrokes("enter");
        assert_eq!(view.read_with(cx, |f, _| f.submitted.clone()), ["élloéllo"]);
        let tree = crate::testing::Tree::capture(cx);
        let field = tree.find(Role::TextInput, "Search").cloned().unwrap();
        assert_eq!(field.aria["value"], "élloéllo");
    }

    #[gpui::test]
    fn a_masked_field_hides_its_text(cx: &mut TestAppContext) {
        let (view, cx) = form_built(cx, TextInput::masked);
        cx.simulate_input("ghp_secret");
        assert_eq!(text(&view, cx), "ghp_secret");
        cx.write_to_clipboard(ClipboardItem::new_string("before".into()));
        cx.simulate_keystrokes("ctrl-a ctrl-c");
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
            Some("before"),
            "a secret is never copied"
        );
        let tree = crate::testing::Tree::capture(cx);
        let field = tree.find(Role::TextInput, "Search").cloned().unwrap();
        assert!(field.aria.get("value").is_none(), "{:?}", field.aria);
    }

    #[gpui::test]
    fn the_input_method_composes_then_commits(cx: &mut TestAppContext) {
        let (view, cx) = form(cx);
        let input = view.read_with(cx, |f, _| f.input.clone());
        input.update_in(cx, |i, window, cx| {
            i.replace_and_mark_text_in_range(None, "にほん", Some(3..3), window, cx);
            assert_eq!(i.marked_text_range(window, cx), Some(0..3));
            i.replace_text_in_range(None, "日本", window, cx);
            assert_eq!(i.marked_text_range(window, cx), None);
        });
        assert_eq!(text(&view, cx), "日本");
    }

    #[gpui::test]
    fn a_multiline_field_breaks_lines_and_moves_between_them(cx: &mut TestAppContext) {
        let (view, cx) = form_with(cx, Some(3));
        cx.simulate_input("first");
        cx.simulate_keystrokes("enter");
        cx.simulate_input("second line");
        assert_eq!(text(&view, cx), "first\nsecond line");
        assert!(
            view.read_with(cx, |f, _| f.submitted.is_empty()),
            "Enter breaks the line"
        );
        let cursor = |view: &Entity<Form>, cx: &mut VisualTestContext| {
            let input = view.read_with(cx, |f, _| f.input.clone());
            input.read_with(cx, |i, _| i.state().cursor())
        };
        cx.simulate_keystrokes("up");
        assert!(cursor(&view, cx) <= 5, "on the first line: {}", cursor(&view, cx));
        cx.simulate_keystrokes("end");
        assert_eq!(cursor(&view, cx), 5, "end of the first line");
        cx.simulate_keystrokes("down home");
        assert_eq!(cursor(&view, cx), 6, "start of the second line");
        cx.simulate_keystrokes("ctrl-enter");
        assert_eq!(
            view.read_with(cx, |f, _| f.submitted.clone()),
            ["first\nsecond line"]
        );
        let tree = crate::testing::Tree::capture(cx);
        assert!(tree.find(Role::MultilineTextInput, "Search").is_some());
    }

    #[gpui::test]
    fn a_styled_field_lays_out_only_what_changed(cx: &mut TestAppContext) {
        let styler: Styler = Rc::new(|text, _| {
            let bold = HighlightStyle {
                font_weight: Some(gpui::FontWeight::BOLD),
                ..HighlightStyle::default()
            };
            text.match_indices("bold")
                .map(|(i, m)| (i..i + m.len(), bold))
                .collect()
        });
        let (view, cx) = form_built(cx, |input| input.filling().styled_by(styler));
        let input = view.read_with(cx, |f, _| f.input.clone());
        cx.update(|window, cx| {
            input.update(cx, |i, cx| i.set_text("a bold\n\nlast bold line", window, cx));
        });
        cx.run_until_parked();
        let lines = |cx: &mut VisualTestContext| {
            input.read_with(cx, |i, _| {
                i.paragraphs.iter().map(|p| (p.start, p.hash)).collect::<Vec<_>>()
            })
        };
        let before = lines(cx);
        assert_eq!(before.iter().map(|l| l.0).collect::<Vec<_>>(), [0, 7, 8]);
        cx.update(|window, cx| {
            input.update(cx, |i, cx| i.edit(0..1, "one", &(4..8), window, cx));
        });
        cx.run_until_parked();
        let after = lines(cx);
        assert_eq!(text(&view, cx), "one bold\n\nlast bold line");
        assert_ne!(before[0].1, after[0].1);
        assert_eq!(before[2].1, after[2].1);
        input.read_with(cx, |i, _| {
            assert_eq!(i.state().selected_text(), "bold");
            assert!(
                i.last_bounds.unwrap().size.height > i.line_height * 3.0,
                "it fills"
            );
            assert_eq!(i.scrolled(), None);
            let at = i.position_of(9).unwrap();
            assert_eq!(i.offset_at(at.origin + point(px(0.0), px(2.0))), Some(9));
        });
        cx.simulate_keystrokes("ctrl-z");
        assert_eq!(text(&view, cx), "a bold\n\nlast bold line");
    }

    #[test]
    fn runs_cover_the_line_and_underline_the_composition() {
        let base = TextRun::default();
        let bold = HighlightStyle {
            font_weight: Some(gpui::FontWeight::BOLD),
            ..HighlightStyle::default()
        };
        let styles = [(0..3, bold), (8..20, bold)];
        let lens = |runs: Vec<TextRun>| runs.iter().map(|r| r.len).collect::<Vec<_>>();
        assert_eq!(lens(line_runs(&base, 10, 2, &styles, None)), [1, 5, 4]);
        let marked = line_runs(&base, 10, 2, &styles, Some(&(7..10)));
        assert_eq!(marked.iter().map(|r| r.len).sum::<usize>(), 10);
        assert_eq!(
            marked
                .iter()
                .filter(|r| r.underline.is_some())
                .map(|r| r.len)
                .sum::<usize>(),
            3
        );
        assert_eq!(lens(line_runs(&base, 0, 5, &styles, None)), Vec::<usize>::new());
        assert_eq!(word_at("un mot, là", 4), 3..6);
        assert_eq!(word_at("un mot", 6), 3..6);
        assert_eq!(word_at("a\n", 2), 1..2);
        assert_eq!(word_at("", 0), 0..0);
    }

    #[gpui::test]
    fn a_growing_field_wraps_and_enter_still_submits(cx: &mut TestAppContext) {
        let (view, cx) = form_built(cx, |input| input.growing(3));
        let height = |view: &Entity<Form>, cx: &mut VisualTestContext| {
            cx.run_until_parked();
            let input = view.read_with(cx, |f, _| f.input.clone());
            input.read_with(cx, |i, _| {
                (i.last_bounds.unwrap().size.height / i.line_height).round()
            })
        };
        assert!((height(&view, cx) - 1.0).abs() < 0.1, "one line while empty");
        cx.simulate_input("short");
        assert!((height(&view, cx) - 1.0).abs() < 0.1);
        cx.simulate_input(&" and a good deal longer".repeat(12));
        assert!(height(&view, cx) > 1.5, "it grows with its text");
        cx.simulate_input(&" and a good deal longer".repeat(60));
        assert!((height(&view, cx) - 3.0).abs() < 0.1, "three lines at most");
        assert!(!text(&view, cx).contains('\n'));
        cx.simulate_keystrokes("enter");
        assert_eq!(view.read_with(cx, |f, _| f.submitted.len()), 1, "Enter submits");
        let input = view.read_with(cx, |f, _| f.input.clone());
        cx.update(|window, cx| input.update(cx, |i, cx| i.set_text("a\nb", window, cx)));
        assert_eq!(text(&view, cx), "a b", "no line break in the text");
        assert!((height(&view, cx) - 1.0).abs() < 0.1, "it shrinks again");
    }

    #[test]
    fn a_long_line_scrolls_to_its_cursor() {
        // A text that fits is never scrolled.
        assert_eq!(
            horizontal_scroll(px(30.0), px(50.0), px(80.0), px(100.0)),
            px(0.0)
        );
        // The cursor at the end of a long text shows that end.
        assert_eq!(
            horizontal_scroll(px(0.0), px(300.0), px(300.0), px(102.0)),
            px(200.0)
        );
        // Back at the start, the text scrolls back.
        assert_eq!(
            horizontal_scroll(px(200.0), px(0.0), px(300.0), px(102.0)),
            px(0.0)
        );
        // A cursor still visible keeps the scroll as it is.
        assert_eq!(
            horizontal_scroll(px(120.0), px(150.0), px(300.0), px(102.0)),
            px(120.0)
        );
    }
}
