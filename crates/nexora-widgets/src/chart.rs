//! Charts of one series: bars side by side, a calendar of days, ranked
//! rows. The bar pointed at, or reached with the arrows, is said above the
//! chart; no value is told by its colour alone.

use gpui::{
    App, ElementId, Entity, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
    relative,
};
use nexora_ui::a11y::{Accessible, announcer};
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Rgb, Theme, radius, text};

use crate::style::{ring, theme, transparent};

/// Height of the bars.
const HEIGHT: f32 = 96.0;
/// Side of a day of the calendar, and the space around it.
const CELL: f32 = 10.0;
const CELL_GAP: f32 = 2.0;

/// A value of a chart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Point {
    /// What is said of it: its day and its value.
    pub text: SharedString,
    /// Its value.
    pub value: u64,
}

/// The value looked at.
struct Look {
    at: Option<usize>,
    focus: FocusHandle,
}

/// The part of `max` that `value` is.
#[allow(clippy::cast_precision_loss, reason = "the size of a bar")]
#[must_use]
pub fn share(value: u64, max: u64) -> f32 {
    if max == 0 { 0.0 } else { value as f32 / max as f32 }
}

/// The value a key leads to, among `len`; `lines` values are above each
/// other. Nothing chosen yet: the last one.
fn step(key: &str, at: Option<usize>, len: usize, lines: usize) -> Option<usize> {
    let last = len.checked_sub(1)?;
    let Some(at) = at else {
        return matches!(key, "left" | "right" | "up" | "down" | "home" | "end").then_some(last);
    };
    match key {
        "left" => Some(at.checked_sub(lines).unwrap_or(at)),
        "right" => Some(if at + lines > last { at } else { at + lines }),
        "up" if lines > 1 => Some(at.saturating_sub(1)),
        "down" if lines > 1 => Some((at + 1).min(last)),
        "home" => Some(0),
        "end" => Some(last),
        _ => None,
    }
}

/// How strong the colour of a day is, from 0 (nothing) to 4.
fn level(value: u64, max: u64) -> u8 {
    match share(value, max) {
        s if s <= 0.0 => 0,
        s if s <= 0.25 => 1,
        s if s <= 0.5 => 2,
        s if s <= 0.75 => 3,
        _ => 4,
    }
}

fn shade(level: u8, theme: &Theme) -> Rgb {
    let empty = theme.palette.border;
    match level {
        0 => empty,
        1 => theme.accent.color.mix(empty, 0.35),
        2 => theme.accent.color.mix(empty, 0.55),
        3 => theme.accent.color.mix(empty, 0.8),
        _ => theme.accent.color,
    }
}

fn look_of(id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<Look> {
    window.use_keyed_state(ElementId::Name(format!("{id:?}-look").into()), cx, |_, cx| Look {
        at: None,
        focus: cx.focus_handle(),
    })
}

fn look_at(look: &Entity<Look>, at: Option<usize>, cx: &mut App) {
    look.update(cx, |l, cx| {
        if l.at != at {
            l.at = at;
            cx.notify();
        }
    });
}

/// The frame of a chart: the line that says the value looked at, else
/// `about`; the keys that move it.
#[allow(clippy::too_many_arguments, reason = "the parts of a chart, once")]
fn frame(
    id: ElementId,
    name: &SharedString,
    about: SharedString,
    points: &[Point],
    lines: usize,
    look: &Entity<Look>,
    window: &Window,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let theme = theme(cx);
    let len = points.len();
    let (at, focus) = {
        let l = look.read(cx);
        (l.at.filter(|i| *i < len), l.focus.clone())
    };
    let said = at.map(|i| points[i].text.clone());
    let look = look.clone();
    let ring = ring(&theme);
    let keyboard = focus.is_focused(window) && window.last_input_was_keyboard();
    div()
        .id(id)
        .accessible(
            Role::Image,
            format!("{name}. {}", said.as_ref().unwrap_or(&about)),
        )
        .track_focus(&focus)
        .tab_index(0)
        .flex()
        .flex_col()
        .gap(px(6.0))
        .p(px(4.0))
        .rounded(px(radius::SM))
        .border_1()
        .border_color(transparent())
        .focus_visible(move |s| s.border_color(ring))
        .on_key_down(move |event: &KeyDownEvent, _, cx| {
            let key = event.keystroke.key.as_str();
            if event.keystroke.modifiers.modified() {
                return;
            }
            let at = look.read(cx).at.filter(|i| *i < len);
            if key == "escape" && at.is_some() {
                look_at(&look, None, cx);
            } else if let Some(next) = step(key, at, len, lines) {
                look_at(&look, Some(next), cx);
            } else {
                return;
            }
            cx.stop_propagation();
        })
        .child(
            div()
                .h(px(16.0))
                .truncate()
                .text_size(text_px(text::XS.size))
                .text_color(if said.is_some() {
                    theme.palette.text
                } else {
                    theme.palette.text_muted
                })
                .child(said.clone().unwrap_or(about)),
        )
        // Read aloud as the arrows move; the pointer says nothing.
        .when_some(said.filter(|_| keyboard), |d, said| d.child(announcer(said)))
}

/// Bars side by side, one per day or per week.
#[derive(IntoElement)]
pub struct BarChart {
    id: ElementId,
    name: SharedString,
    about: SharedString,
    points: Vec<Point>,
    ends: (SharedString, SharedString),
}

impl std::fmt::Debug for BarChart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BarChart")
            .field("points", &self.points.len())
            .finish_non_exhaustive()
    }
}

impl BarChart {
    /// The bars of `points`, named `name` for a screen reader; `about`
    /// sums them up.
    #[must_use]
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        about: impl Into<SharedString>,
        points: Vec<Point>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            about: about.into(),
            points,
            ends: Default::default(),
        }
    }

    /// What the first and the last bars are, below them.
    #[must_use]
    pub fn ends(mut self, first: impl Into<SharedString>, last: impl Into<SharedString>) -> Self {
        self.ends = (first.into(), last.into());
        self
    }
}

impl RenderOnce for BarChart {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let look = look_of(&self.id, window, cx);
        let at = look.read(cx).at;
        let max = self.points.iter().map(|p| p.value).max().unwrap_or_default();
        let bars = self.points.iter().enumerate().map(|(i, p)| {
            let look = look.clone();
            let looked = at == Some(i);
            // The whole height is pointed at, not only the bar.
            div()
                .id(i)
                .flex_1()
                .h_full()
                .px(px(1.0))
                .flex()
                .items_end()
                .when(looked, |d| d.bg(theme.palette.surface_hover))
                .on_hover(move |inside, _, cx| {
                    if *inside {
                        look_at(&look, Some(i), cx);
                    } else if look.read(cx).at == Some(i) {
                        look_at(&look, None, cx);
                    }
                })
                .child(
                    div()
                        .w_full()
                        .max_w(px(24.0))
                        .mx_auto()
                        .rounded_t(px(3.0))
                        .map(|d| {
                            if p.value == 0 {
                                d.h(px(1.0)).bg(theme.palette.border)
                            } else {
                                // The smallest ones stay visible.
                                d.h(px((share(p.value, max) * HEIGHT).max(3.0)))
                                    .bg(theme.accent.color)
                            }
                        }),
                )
        });
        let plot = div()
            .flex()
            .items_end()
            .h(px(HEIGHT))
            .border_b_1()
            .border_color(theme.palette.border)
            .children(bars);
        frame(
            self.id,
            &self.name,
            self.about,
            &self.points,
            1,
            &look,
            window,
            cx,
        )
        .child(plot)
        .child(
            div()
                .flex()
                .justify_between()
                .text_size(text_px(text::XS2.size))
                .text_color(theme.palette.text_faint)
                .child(self.ends.0)
                .child(self.ends.1),
        )
    }
}

/// A calendar of days, one column per week, the first point being a
/// Monday; the darker, the more.
#[derive(IntoElement)]
pub struct DayGrid {
    id: ElementId,
    name: SharedString,
    about: SharedString,
    points: Vec<Point>,
    months: Vec<(usize, SharedString)>,
    legend: (SharedString, SharedString),
}

impl std::fmt::Debug for DayGrid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DayGrid")
            .field("points", &self.points.len())
            .finish_non_exhaustive()
    }
}

impl DayGrid {
    /// The days of `points`. `months` are written above their week,
    /// `legend` says "less" and "more".
    #[must_use]
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        about: impl Into<SharedString>,
        points: Vec<Point>,
        months: Vec<(usize, SharedString)>,
        legend: (SharedString, SharedString),
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            about: about.into(),
            points,
            months,
            legend,
        }
    }
}

impl RenderOnce for DayGrid {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let look = look_of(&self.id, window, cx);
        let at = look.read(cx).at;
        let max = self.points.iter().map(|p| p.value).max().unwrap_or_default();
        let square = |level: u8| {
            div()
                .size(px(CELL))
                .flex_none()
                .rounded(px(2.0))
                .bg(shade(level, &theme))
        };
        let weeks = self.points.chunks(7).enumerate().map(|(week, days)| {
            div()
                .flex()
                .flex_col()
                .flex_none()
                .children(days.iter().enumerate().map(|(day, p)| {
                    let i = week * 7 + day;
                    let look = look.clone();
                    // The gap belongs to the day: the pointer never falls
                    // between two.
                    div()
                        .id(i)
                        .p(px(CELL_GAP / 2.0))
                        .on_hover(move |inside, _, cx| {
                            if *inside {
                                look_at(&look, Some(i), cx);
                            } else if look.read(cx).at == Some(i) {
                                look_at(&look, None, cx);
                            }
                        })
                        .child(
                            square(level(p.value, max))
                                .when(at == Some(i), |d| d.border_1().border_color(theme.palette.text)),
                        )
                }))
        });
        let width = CELL + CELL_GAP;
        #[allow(clippy::cast_precision_loss, reason = "the number of a week")]
        let months = self.months.iter().map(|(week, name)| {
            div()
                .absolute()
                .left(px(*week as f32 * width))
                .whitespace_nowrap()
                .child(name.clone())
        });
        let small = || {
            div()
                .text_size(text_px(text::XS2.size))
                .text_color(theme.palette.text_faint)
        };
        let legend = small()
            .flex()
            .items_center()
            .gap(px(CELL_GAP))
            .child(div().mr(px(4.0)).child(self.legend.0))
            .children((0..=4).map(square))
            .child(div().ml(px(4.0)).child(self.legend.1));
        frame(
            self.id,
            &self.name,
            self.about,
            &self.points,
            7,
            &look,
            window,
            cx,
        )
        .child(
            div()
                .id("days")
                .overflow_x_scroll()
                .child(small().relative().h(px(14.0)).children(months))
                .child(div().flex().children(weeks)),
        )
        .child(legend)
    }
}

/// Names with a bar each, the longest first.
#[derive(IntoElement)]
pub struct RankedBars {
    rows: Vec<(SharedString, Point)>,
}

impl std::fmt::Debug for RankedBars {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RankedBars")
            .field("rows", &self.rows.len())
            .finish()
    }
}

impl RankedBars {
    /// One row per name; the text of its point is its value, written at
    /// the end.
    #[must_use]
    pub fn new(rows: Vec<(SharedString, Point)>) -> Self {
        Self { rows }
    }
}

impl RenderOnce for RankedBars {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let max = self.rows.iter().map(|(_, p)| p.value).max().unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .children(self.rows.into_iter().map(|(name, p)| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .gap(px(12.0))
                            .text_size(text_px(text::SM.size))
                            .child(div().flex_1().min_w_0().truncate().child(name))
                            .child(
                                div()
                                    .flex_none()
                                    .text_color(theme.palette.text_muted)
                                    .child(p.text),
                            ),
                    )
                    .child(
                        div()
                            .h(px(4.0))
                            .rounded(px(2.0))
                            .w(relative(share(p.value, max).max(0.01)))
                            .bg(theme.accent.color),
                    )
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrows_move_among_the_values() {
        assert_eq!(step("left", None, 0, 1), None);
        assert_eq!(step("left", None, 5, 1), Some(4));
        assert_eq!(step("a", None, 5, 1), None);
        assert_eq!(step("left", Some(0), 5, 1), Some(0));
        assert_eq!(step("right", Some(3), 5, 1), Some(4));
        assert_eq!(step("right", Some(4), 5, 1), Some(4));
        assert_eq!(step("up", Some(3), 5, 1), None);
        // A calendar: a week to the side, a day up or down.
        assert_eq!(step("left", Some(8), 20, 7), Some(1));
        assert_eq!(step("left", Some(3), 20, 7), Some(3));
        assert_eq!(step("right", Some(15), 20, 7), Some(15));
        assert_eq!(step("down", Some(19), 20, 7), Some(19));
        assert_eq!(step("home", Some(9), 20, 7), Some(0));
    }

    #[test]
    fn a_day_with_something_is_never_empty() {
        assert_eq!([0, 1, 30, 60, 100].map(|v| level(v, 100)), [0, 1, 2, 3, 4]);
        assert_eq!(level(0, 0), 0);
    }
}
