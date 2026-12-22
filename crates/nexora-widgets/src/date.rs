//! A date field: a button that shows the day and opens a month to choose
//! one. Days are counted from 1970-01-01.

use gpui::{
    Anchor, App, Context, ElementId, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Window,
    anchored, deferred, div, prelude::FluentBuilder,
};
use nexora_core::clock::{civil_from_days, days_from_civil};
use nexora_i18n::{Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::Format;
use nexora_ui::scale::px;
use nexora_ui::theme::{radius, text};

use crate::IconName;
use crate::button::{Button, ButtonSize, ButtonVariant, IconButton};
use crate::icon::{Icon, IconSize};
use crate::style::{ring, text_size, theme, tr};
use nexora_ui::layers::dropdown_priority;

/// Weeks of the month shown: enough for any month.
const WEEKS: i64 = 6;
/// Size of a day, in pixels.
const CELL: (f32, f32) = (38.0, 30.0);

/// Another day was chosen (`None`: no day).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateChanged(pub Option<i64>);

/// The first day of the month `months` after the one of `day`.
#[must_use]
pub fn month_start(day: i64, months: i64) -> i64 {
    let (year, month, _) = civil_from_days(day);
    let count = year * 12 + i64::from(month) - 1 + months;
    days_from_civil(
        count.div_euclid(12),
        u32::try_from(count.rem_euclid(12) + 1).unwrap_or(1),
        1,
    )
}

/// The Monday that starts the grid of the month of `day`.
#[must_use]
pub fn grid_start(day: i64) -> i64 {
    let first = month_start(day, 0);
    // 1970-01-01 was a Thursday.
    first - (first + 3).rem_euclid(7)
}

/// The same day `months` later, or the last one of a shorter month.
fn same_day(day: i64, months: i64) -> i64 {
    let date = i64::from(civil_from_days(day).2) - 1;
    let (start, end) = (month_start(day, months), month_start(day, months + 1));
    (start + date).min(end - 1)
}

/// A date field.
pub struct DatePicker {
    id: SharedString,
    name: Text,
    value: Option<i64>,
    open: bool,
    /// The day the keyboard is on; its month is the one shown.
    cursor: i64,
    focus: FocusHandle,
}

impl std::fmt::Debug for DatePicker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatePicker")
            .field("value", &self.value)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<DateChanged> for DatePicker {}

impl Focusable for DatePicker {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl DatePicker {
    /// A field named `name` showing `value`.
    pub fn new(
        id: impl Into<SharedString>,
        name: impl Into<Text>,
        value: Option<i64>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            value,
            open: false,
            cursor: value.unwrap_or(0),
            focus: cx.focus_handle().tab_stop(true),
        }
    }

    /// The day chosen.
    #[must_use]
    pub fn value(&self) -> Option<i64> {
        self.value
    }

    /// Shows another day (without event).
    pub fn set_value(&mut self, value: Option<i64>, cx: &mut Context<Self>) {
        self.value = value;
        cx.notify();
    }

    fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if open && !self.open {
            self.cursor = self.value.unwrap_or_else(|| Format::of(cx).today());
        }
        self.open = open;
        cx.notify();
    }

    fn choose(&mut self, day: Option<i64>, window: &mut Window, cx: &mut Context<Self>) {
        self.open = false;
        window.focus(&self.focus, cx);
        if self.value != day {
            self.value = day;
            cx.emit(DateChanged(day));
        }
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let handled = if self.open {
            match key {
                "left" => self.cursor -= 1,
                "right" => self.cursor += 1,
                "up" => self.cursor -= 7,
                "down" => self.cursor += 7,
                "pageup" => self.cursor = same_day(self.cursor, -1),
                "pagedown" => self.cursor = same_day(self.cursor, 1),
                "home" => self.cursor = month_start(self.cursor, 0),
                "end" => self.cursor = month_start(self.cursor, 1) - 1,
                "enter" | "space" => self.choose(Some(self.cursor), window, cx),
                "escape" => self.open = false,
                "tab" => {
                    self.set_open(false, cx);
                    return;
                }
                _ => return,
            }
            true
        } else {
            match key {
                "enter" | "space" | "down" => {
                    self.set_open(true, cx);
                    true
                }
                "backspace" | "delete" => {
                    self.choose(None, window, cx);
                    true
                }
                _ => false,
            }
        };
        if handled {
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn day(&self, day: i64, format: Format, today: i64, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = theme(cx);
        let p = theme.palette;
        let (_, month, date) = civil_from_days(day);
        let inside = civil_from_days(self.cursor).1 == month;
        let chosen = self.value == Some(day);
        text_size(
            div()
                .id(ElementId::Integer(day.unsigned_abs()))
                .accessible(Role::Button, format.day(day))
                .aria_selected(chosen)
                .flex()
                .items_center()
                .justify_center()
                .w(px(CELL.0))
                .h(px(CELL.1))
                .rounded(px(radius::SM))
                .border_1()
                .border_color(if day == self.cursor {
                    ring(&theme)
                } else {
                    gpui::transparent_black()
                })
                .cursor_pointer()
                .text_color(match () {
                    () if chosen => theme.accent.fg,
                    () if day == today => theme.accent_text(),
                    () if inside => p.text,
                    () => p.text_faint,
                })
                .when(day == today, |d| d.font_weight(gpui::FontWeight::SEMIBOLD))
                .map(|d| {
                    if chosen {
                        d.bg(theme.accent.color)
                    } else {
                        d.hover(|s| s.bg(p.surface_hover))
                    }
                })
                .on_click(cx.listener(move |this, _, window, cx| this.choose(Some(day), window, cx))),
            text::SM,
        )
        .child(date.to_string())
    }

    fn popup(&self, name: &SharedString, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = theme(cx);
        let p = theme.palette;
        let format = Format::of(cx);
        let today = format.today();
        let start = grid_start(self.cursor);
        let turn = |id: &str, icon, label, months: i64, cx: &mut Context<Self>| {
            IconButton::new(SharedString::from(format!("{}-{id}", self.id)), icon, label)
                .size(ButtonSize::Sm)
                .no_tooltip()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.cursor = same_day(this.cursor, months);
                    cx.notify();
                }))
        };
        let pick = |id: &str, label, day: Option<i64>, cx: &mut Context<Self>| {
            Button::new(SharedString::from(format!("{}-{id}", self.id)), label)
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(move |this, _, window, cx| this.choose(day, window, cx)))
        };
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .child(turn(
                "previous",
                IconName::ChevronLeft,
                msg!("ui-date-previous"),
                -1,
                cx,
            ))
            .child(
                text_size(div(), text::SM)
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(format.month(self.cursor)),
            )
            .child(turn("next", IconName::ChevronRight, msg!("ui-date-next"), 1, cx));
        let names = div().flex().children((0..7).map(|d| {
            text_size(div(), text::XS)
                .w(px(CELL.0))
                .flex()
                .justify_center()
                .py(px(4.0))
                .text_color(p.text_faint)
                .child(format.weekday(start + d))
        }));
        let weeks: Vec<_> = (0..WEEKS)
            .map(|w| {
                let days: Vec<_> = (0..7)
                    .map(|d| self.day(start + w * 7 + d, format, today, cx))
                    .collect();
                div().flex().children(days)
            })
            .collect();
        let foot = div()
            .flex()
            .justify_between()
            .pt(px(4.0))
            .mt(px(4.0))
            .border_t_1()
            .border_color(p.border)
            .child(pick("today", msg!("ui-date-today"), Some(today), cx))
            .child(pick("tomorrow", msg!("ui-date-tomorrow"), Some(today + 1), cx))
            .child(pick("none", msg!("ui-date-none"), None, cx));
        deferred(
            anchored()
                .anchor(Anchor::TopLeft)
                .snap_to_window_with_margin(px(8.0))
                .child(
                    div()
                        .id("date-popup")
                        .accessible(Role::Dialog, name.clone())
                        .occlude()
                        .mt(px(4.0))
                        .p(px(8.0))
                        .rounded(px(radius::MD))
                        .border_1()
                        .border_color(p.border)
                        .bg(p.bg_elevated)
                        .shadow_lg()
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| this.set_open(false, cx)))
                        .child(head)
                        .child(names)
                        .children(weeks)
                        .child(foot),
                ),
        )
        .with_priority(dropdown_priority(cx))
    }
}

impl Render for DatePicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let ring = ring(&theme);
        let name = tr(&self.name, cx);
        let shown = match self.value {
            Some(day) => Format::of(cx).day(day).into(),
            None => tr(&msg!("ui-date-none").into(), cx),
        };
        let trigger = text_size(
            div()
                .id(ElementId::Name(self.id.clone()))
                .accessible(Role::ComboBox, name.clone())
                .aria_expanded(self.open)
                .aria_value(shown.clone())
                .track_focus(&self.focus)
                .on_key_down(cx.listener(Self::on_key))
                .flex()
                .items_center()
                .gap(px(6.0))
                .h(px(nexora_ui::scale::row(28.0)))
                .px(px(8.0))
                .w_full()
                .rounded(px(radius::MD))
                .border_1()
                .border_color(theme.palette.border)
                .bg(theme.palette.bg)
                .text_color(if self.value.is_some() {
                    theme.palette.text
                } else {
                    theme.palette.text_faint
                })
                .cursor_pointer()
                .hover(|s| s.border_color(theme.palette.border_strong))
                .focus_visible(move |s| s.border_color(ring))
                .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                    // Enter and Space are handled by `on_key`.
                    if e.is_keyboard() {
                        return;
                    }
                    window.focus(&this.focus, cx);
                    this.set_open(!this.open, cx);
                })),
            text::SM,
        )
        .child(Icon::new(IconName::Calendar).size(IconSize::Sm))
        .child(div().flex_1().min_w_0().truncate().child(shown));
        let popup = self.open.then(|| self.popup(&name, cx));
        div()
            .flex()
            .flex_col()
            .w_full()
            .child(trigger)
            .when_some(popup, ParentElement::child)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_turn_and_the_grid_starts_on_a_monday() {
        let day = |y, m, d| days_from_civil(y, m, d);
        assert_eq!(grid_start(day(2026, 12, 21)), day(2026, 11, 30));
        assert_eq!(grid_start(day(2027, 2, 14)), day(2027, 2, 1));
        assert_eq!(month_start(day(2026, 12, 21), 1), day(2027, 1, 1));
        assert_eq!(same_day(day(2027, 1, 31), 1), day(2027, 2, 28));
        assert_eq!(same_day(day(2027, 1, 31), -2), day(2026, 11, 30));
    }
}
