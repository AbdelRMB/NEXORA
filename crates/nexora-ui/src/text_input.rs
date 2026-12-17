//! A one-line text field connected to the platform input: typing, input
//! methods (IME), clipboard, mouse selection, and the keys of Windows text
//! fields. The editing rules live in [`crate::text_edit`].
//!
//! The drawing element is adapted from the `input` example of GPUI 0.3.0
//! (Apache-2.0, Zed Industries).

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, InteractiveElement,
    IntoElement, KeyDownEvent, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, PaintQuad,
    ParentElement, Pixels, Point, Render, Role, ShapedLine, SharedString, StatefulInteractiveElement, Style,
    Styled, TextRun, UTF16Selection, UnderlineStyle, WeakFocusHandle, Window, div, fill, point, px, relative,
    size,
};

use crate::a11y::Accessible;
use crate::text_edit::{EditKind, EditState, History, Unit};
use crate::theme::Theme;

/// The text changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed(pub String);

/// Enter was pressed.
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

/// A one-line text field.
pub struct TextInput {
    focus: FocusHandle,
    edit: EditState,
    history: History,
    name: SharedString,
    placeholder: SharedString,
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    selecting: bool,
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
    /// A field with its accessible `name` and `placeholder` (both translated).
    pub fn new(
        name: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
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
        }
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

    /// Replaces the whole text, cursor at the end.
    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.history.record(&self.edit, EditKind::Other, text);
        self.edit.select_all();
        self.edit.replace(None, text);
        self.changed(window, cx);
    }

    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.emit(Changed(self.edit.text().to_string()));
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn moved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.history.break_group();
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn copy(&self, cx: &mut Context<Self>) {
        if !self.edit.selection().is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.edit.selected_text().to_string()));
        }
    }

    /// The keys of a Windows text field. Typed characters do not come here:
    /// they arrive through the input handler (and the input method).
    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = event.keystroke.modifiers;
        let unit = if m.control { Unit::Word } else { Unit::Grapheme };
        let handled = match (event.keystroke.key.as_str(), m.control, m.shift) {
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

    fn index_at(&self, position: Point<Pixels>) -> usize {
        let (Some(bounds), Some(line)) = (self.last_bounds, self.last_layout.as_ref()) else {
            return 0;
        };
        if self.edit.text().is_empty() || position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return self.edit.text().len();
        }
        line.closest_index_for_x(position.x - bounds.left())
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.selecting = true;
        window.focus(&self.focus, cx);
        let at = self.index_at(event.position);
        if event.modifiers.shift {
            self.edit.select_to(at);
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
        let line = self.last_layout.as_ref()?;
        let bytes = self.edit.range_from_utf16(&range);
        Some(Bounds::from_corners(
            point(bounds.left() + line.x_for_index(bytes.start), bounds.top()),
            point(bounds.left() + line.x_for_index(bytes.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let local = self.last_bounds?.localize(&position)?;
        let index = self.last_layout.as_ref()?.closest_index_for_x(local.x);
        Some(self.edit.to_utf16(index))
    }
}

struct TextElement {
    input: Entity<TextInput>,
}

struct Prepaint {
    line: Option<ShapedLine>,
    cursor: Option<PaintQuad>,
    selection: Option<PaintQuad>,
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
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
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
        let input = self.input.read(cx);
        let style = window.text_style();
        let text: SharedString = input.edit.text().to_string().into();
        let (shown, color) = if text.is_empty() {
            (input.placeholder.clone(), theme.palette.text_faint.into())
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
        let selection = input.edit.selection();
        let (selection, cursor) = if selection.is_empty() {
            let x = line.x_for_index(input.edit.cursor().min(input.edit.text().len()));
            let caret = Bounds::new(
                point(bounds.left() + x, bounds.top()),
                size(px(1.5), bounds.size.height),
            );
            (None, Some(fill(caret, gpui::Hsla::from(theme.palette.text))))
        } else {
            let area = Bounds::from_corners(
                point(bounds.left() + line.x_for_index(selection.start), bounds.top()),
                point(bounds.left() + line.x_for_index(selection.end), bounds.bottom()),
            );
            (Some(fill(area, theme.accent.color.alpha(0.30))), None)
        };
        Prepaint {
            line: Some(line),
            cursor,
            selection,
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
        if let Some(selection) = prepaint.selection.take() {
            window.paint_quad(selection);
        }
        let Some(line) = prepaint.line.take() else { return };
        if let Err(e) = line.paint(
            bounds.origin,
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
        self.input.update(cx, |input, _| {
            input.last_layout = Some(line);
            input.last_bounds = Some(bounds);
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id(ElementId::Name(self.name.clone()))
            .accessible(Role::TextInput, self.name.clone())
            .aria_value(SharedString::from(self.edit.text().to_string()))
            .aria_placeholder(self.placeholder.clone())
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
            .w_full()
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
        cx.update(|cx| cx.set_global(Theme::default()));
        let (view, cx) = cx.add_window_view(|window, cx| {
            let input = cx.new(|cx| TextInput::new("Search", "Type to search", cx));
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
}
