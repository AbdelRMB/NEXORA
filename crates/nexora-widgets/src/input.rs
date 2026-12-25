//! Text fields: the framed field, the search field (Escape clears it) and
//! the number field (arrows and buttons step, bounds kept). The editing
//! itself (IME, clipboard, undo) is `nexora_ui::text_input::TextInput`.

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_i18n::{Text, msg};
use nexora_ui::scale::px;
use nexora_ui::text_input::{Changed, Submitted, TextInput};
use nexora_ui::theme::{Theme, radius, text};

use crate::IconName;
use crate::button::{ButtonSize, IconButton};
use crate::icon::{Icon, IconSize};
use crate::style::{text_size, theme};

/// Height of a field of one line.
const FIELD_HEIGHT: f32 = 28.0;

/// The frame of a field: border, background, focus ring when focused,
/// red border when invalid.
pub(crate) fn frame(theme: &Theme, focused: bool, invalid: bool) -> gpui::Div {
    let border = if invalid {
        theme.palette.danger.into()
    } else if focused {
        theme.focus_ring().into()
    } else {
        gpui::Hsla::from(theme.palette.border)
    };
    text_size(
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .h(px(FIELD_HEIGHT))
            .px(px(8.0))
            .w_full()
            .rounded(px(radius::MD))
            .border_1()
            .border_color(border)
            .bg(theme.palette.bg)
            .text_color(theme.palette.text),
        text::SM,
    )
}

/// Redraws `this` when `focus` gains or loses the focus (for the ring).
pub(crate) fn watch_focus<T: 'static>(
    focus: &FocusHandle,
    window: &mut Window,
    cx: &mut Context<T>,
) -> [Subscription; 2] {
    [
        cx.on_focus(focus, window, |_, _, cx| cx.notify()),
        cx.on_blur(focus, window, |_, _, cx| cx.notify()),
    ]
}

/// How a [`TextField`] shows its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Line,
    Masked,
    /// A text area of that many lines.
    Area(usize),
    /// One line of text, wrapped on that many lines at most.
    Growing(usize),
}

/// A framed text field, one line or several (a text area).
pub struct TextField {
    input: Entity<TextInput>,
    invalid: bool,
    shape: Shape,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for TextField {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextField")
            .field("invalid", &self.invalid)
            .finish_non_exhaustive()
    }
}

impl TextField {
    /// A field named `name` showing `placeholder` while empty.
    pub fn new(
        name: impl Into<Text>,
        placeholder: impl Into<Text>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::build(&name.into(), &placeholder.into(), Shape::Line, window, cx)
    }

    /// A one-line text that wraps at the edge of the field, which grows up
    /// to `max_rows` lines. Enter submits.
    pub fn growing(
        name: impl Into<Text>,
        placeholder: impl Into<Text>,
        max_rows: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::build(
            &name.into(),
            &placeholder.into(),
            Shape::Growing(max_rows),
            window,
            cx,
        )
    }

    /// A text area of `rows` visible lines: Enter breaks the line, Ctrl+Enter
    /// submits, and it scrolls past its rows.
    pub fn multiline(
        name: impl Into<Text>,
        placeholder: impl Into<Text>,
        rows: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::build(&name.into(), &placeholder.into(), Shape::Area(rows), window, cx)
    }

    /// A field for a secret (a token): its text is drawn as `*` and never
    /// copied.
    pub fn masked(
        name: impl Into<Text>,
        placeholder: impl Into<Text>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::build(&name.into(), &placeholder.into(), Shape::Masked, window, cx)
    }

    fn build(
        name: &Text,
        placeholder: &Text,
        shape: Shape,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            let input = TextInput::new(name.clone(), placeholder.clone(), cx);
            match shape {
                Shape::Line => input,
                Shape::Masked => input.masked(),
                Shape::Area(rows) => input.multiline(rows),
                Shape::Growing(max_rows) => input.growing(max_rows),
            }
        });
        let focus = input.focus_handle(cx);
        let mut subscriptions = Vec::from(watch_focus(&focus, window, cx));
        subscriptions.push(cx.subscribe(&input, |_, _, e: &Changed, cx| cx.emit(e.clone())));
        subscriptions.push(cx.subscribe(&input, |_, _, e: &Submitted, cx| cx.emit(e.clone())));
        Self {
            input,
            invalid: false,
            shape,
            _subscriptions: subscriptions,
        }
    }

    /// The editing entity (text, selection).
    #[must_use]
    pub fn input(&self) -> &Entity<TextInput> {
        &self.input
    }

    /// The text.
    #[must_use]
    pub fn text<'a>(&self, cx: &'a App) -> &'a str {
        self.input.read(cx).text()
    }

    /// Replaces the text.
    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |i, cx| i.set_text(text, window, cx));
    }

    /// Replaces the text and shows it from its start, cursor first.
    pub fn load_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |i, cx| {
            i.set_text(text, window, cx);
            i.move_to_start(cx);
        });
    }

    /// Shows the field as invalid (red border).
    pub fn set_invalid(&mut self, invalid: bool, cx: &mut Context<Self>) {
        self.invalid = invalid;
        cx.notify();
    }
}

impl EventEmitter<Changed> for TextField {}
impl EventEmitter<Submitted> for TextField {}

impl Focusable for TextField {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for TextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let focused = self.input.focus_handle(cx).is_focused(window);
        frame(&theme, focused, self.invalid)
            .when(matches!(self.shape, Shape::Area(_)), |d| {
                d.h_auto().items_start().py(px(4.0))
            })
            // As high as the other fields with one line.
            .when(matches!(self.shape, Shape::Growing(_)), |d| {
                d.h_auto().min_h(px(FIELD_HEIGHT)).py(px(4.0))
            })
            .child(self.input.clone())
    }
}

/// A search field: magnifier, clear button, and Escape clears a non-empty
/// text (an empty field lets Escape through, to close a panel).
pub struct SearchInput {
    input: Entity<TextInput>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for SearchInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SearchInput").finish_non_exhaustive()
    }
}

impl SearchInput {
    /// A search field named `name`.
    pub fn new(
        name: impl Into<Text>,
        placeholder: impl Into<Text>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (name, placeholder) = (name.into(), placeholder.into());
        let input = cx.new(|cx| TextInput::new(name, placeholder, cx));
        let focus = input.focus_handle(cx);
        let mut subscriptions = Vec::from(watch_focus(&focus, window, cx));
        subscriptions.push(cx.subscribe(&input, |_, _, e: &Changed, cx| {
            cx.emit(e.clone());
            cx.notify();
        }));
        subscriptions.push(cx.subscribe(&input, |_, _, e: &Submitted, cx| cx.emit(e.clone())));
        Self {
            input,
            _subscriptions: subscriptions,
        }
    }

    /// The editing entity.
    #[must_use]
    pub fn input(&self) -> &Entity<TextInput> {
        &self.input
    }

    /// The query.
    #[must_use]
    pub fn text<'a>(&self, cx: &'a App) -> &'a str {
        self.input.read(cx).text()
    }

    /// Empties the field.
    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |i, cx| i.set_text("", window, cx));
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" && !self.input.read(cx).text().is_empty() {
            self.clear(window, cx);
            cx.stop_propagation();
        }
    }
}

impl EventEmitter<Changed> for SearchInput {}
impl EventEmitter<Submitted> for SearchInput {}

impl Focusable for SearchInput {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for SearchInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let focused = self.input.focus_handle(cx).is_focused(window);
        let empty = self.input.read(cx).text().is_empty();
        let this = cx.entity().downgrade();
        frame(&theme, focused, false)
            .id("search-input")
            .pr(px(2.0))
            .capture_key_down(cx.listener(Self::on_key))
            .child(
                Icon::new(IconName::Search)
                    .size(IconSize::Sm)
                    .color(theme.palette.text_faint),
            )
            .child(div().flex_1().min_w_0().child(self.input.clone()))
            .when(!empty, |d| {
                d.child(
                    IconButton::new("search-clear", IconName::X, msg!("ui-searchInput-clear"))
                        .size(ButtonSize::Xs)
                        .no_tooltip()
                        .on_click(move |_, window, cx| {
                            let _ = this.update(cx, |s, cx| s.clear(window, cx));
                        }),
                )
            })
    }
}

/// The number of a number field changed (`None`: empty).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumberChanged(pub Option<f64>);

/// A number field: digits typed, Up and Down or the buttons step, the value
/// is kept between `min` and `max` when the field is left or submitted.
pub struct NumberInput {
    input: Entity<TextInput>,
    value: Option<f64>,
    min: f64,
    max: f64,
    step: f64,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for NumberInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NumberInput")
            .field("value", &self.value)
            .finish_non_exhaustive()
    }
}

/// Reads a number typed with a dot or a comma; `None` when empty or invalid.
#[must_use]
pub fn parse_number(text: &str) -> Option<f64> {
    let text = text
        .trim()
        .replace([' ', '\u{a0}', '\u{202f}'], "")
        .replace(',', ".");
    if text.is_empty() {
        return None;
    }
    text.parse::<f64>().ok().filter(|n| n.is_finite())
}

/// A number as typed in the field (no grouping, the decimal mark of the language).
fn editable(value: f64, lang: nexora_i18n::Lang) -> String {
    let text = nexora_i18n::format::number_with(value, nexora_i18n::Lang::En, 6).replace(',', "");
    if lang.base() == nexora_i18n::Lang::Fr {
        text.replace('.', ",")
    } else {
        text
    }
}

impl NumberInput {
    /// A number field named `name`, holding `value`.
    pub fn new(
        name: impl Into<Text>,
        value: Option<f64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let lang = nexora_ui::i18n::language(cx);
        let input = cx.new(|cx| TextInput::new(name, Text::data(""), cx));
        if let Some(v) = value {
            input.update(cx, |i, cx| i.set_text(&editable(v, lang), window, cx));
        }
        let focus = input.focus_handle(cx);
        let mut subscriptions = Vec::from(watch_focus(&focus, window, cx));
        subscriptions.push(cx.on_blur(&focus, window, |this: &mut Self, window, cx| {
            this.commit(window, cx);
        }));
        subscriptions.push(cx.subscribe(&input, |this: &mut Self, _, e: &Changed, cx| {
            this.value = parse_number(&e.0);
            cx.emit(NumberChanged(this.value));
            cx.notify();
        }));
        subscriptions.push(cx.subscribe_in(
            &input,
            window,
            |this: &mut Self, _, _: &Submitted, window, cx| {
                this.commit(window, cx);
            },
        ));
        Self {
            input,
            value,
            min: f64::NEG_INFINITY,
            max: f64::INFINITY,
            step: 1.0,
            _subscriptions: subscriptions,
        }
    }

    /// The bounds.
    #[must_use]
    pub fn range(mut self, min: f64, max: f64) -> Self {
        self.min = min;
        self.max = max;
        self
    }

    /// The step of the arrows and buttons.
    #[must_use]
    pub fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }

    /// The value.
    #[must_use]
    pub fn value(&self) -> Option<f64> {
        self.value
    }

    /// Sets the value (kept within the bounds).
    pub fn set_value(&mut self, value: Option<f64>, window: &mut Window, cx: &mut Context<Self>) {
        let value = value.map(|v| v.clamp(self.min, self.max));
        self.value = value;
        let lang = nexora_ui::i18n::language(cx);
        let text = value.map_or_else(String::new, |v| editable(v, lang));
        self.input.update(cx, |i, cx| i.set_text(&text, window, cx));
        cx.emit(NumberChanged(value));
        cx.notify();
    }

    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(v) = self.value
            && (v < self.min || v > self.max)
        {
            self.set_value(Some(v), window, cx);
        }
    }

    fn step_by(&mut self, direction: f64, window: &mut Window, cx: &mut Context<Self>) {
        let next = self.value.unwrap_or(0.0) + direction * self.step;
        self.set_value(Some(next), window, cx);
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let direction = match event.keystroke.key.as_str() {
            "up" => 1.0,
            "down" => -1.0,
            _ => return,
        };
        self.step_by(direction, window, cx);
        cx.stop_propagation();
    }
}

impl EventEmitter<NumberChanged> for NumberInput {}

impl Focusable for NumberInput {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for NumberInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let focused = self.input.focus_handle(cx).is_focused(window);
        let invalid = !self.input.read(cx).text().trim().is_empty() && self.value.is_none();
        let value = self.value.unwrap_or(0.0);
        let (down, up) = (cx.entity().downgrade(), cx.entity().downgrade());
        frame(&theme, focused, invalid)
            .id("number-input")
            .pr(px(2.0))
            .capture_key_down(cx.listener(Self::on_key))
            .child(div().flex_1().min_w_0().child(self.input.clone()))
            .child(
                IconButton::new(
                    "number-decrement",
                    IconName::Minus,
                    msg!("ui-numberInput-decrement"),
                )
                .size(ButtonSize::Xs)
                .no_tooltip()
                .disabled(value <= self.min)
                .on_click(move |_, window, cx| {
                    let _ = down.update(cx, |n, cx| n.step_by(-1.0, window, cx));
                }),
            )
            .child(
                IconButton::new(
                    "number-increment",
                    IconName::Plus,
                    msg!("ui-numberInput-increment"),
                )
                .size(ButtonSize::Xs)
                .no_tooltip()
                .disabled(value >= self.max)
                .on_click(move |_, window, cx| {
                    let _ = up.update(cx, |n, cx| n.step_by(1.0, window, cx));
                }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_with_a_dot_a_comma_or_grouping() {
        assert_eq!(parse_number("12"), Some(12.0));
        assert_eq!(parse_number(" 1,5 "), Some(1.5));
        assert_eq!(parse_number("1\u{202f}234,5"), Some(1234.5));
        assert_eq!(parse_number(""), None);
        assert_eq!(parse_number("abc"), None);
        assert_eq!(parse_number("inf"), None);
    }

    #[test]
    fn numbers_are_written_without_grouping() {
        assert_eq!(editable(1234.5, nexora_i18n::Lang::Fr), "1234,5");
        assert_eq!(editable(1234.5, nexora_i18n::Lang::En), "1234.5");
        assert_eq!(editable(-3.0, nexora_i18n::Lang::En), "-3");
    }
}
