//! The calendar: the tasks on their last day, by month or by week. A task
//! dragged to another day changes its last day; those without any wait on
//! the side.

use gpui::{
    AnyElement, App, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};
use nexora_i18n::msg;
use nexora_tasks::{Change, Day};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::date::{grid_start, month_start};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::board::DraggedTask;
use super::{Item, TasksView, look};

/// Weeks of the month shown.
const WEEKS: i64 = 6;
/// Width of the tasks without a day.
const SIDE_WIDTH: f32 = 200.0;
/// Height of a task in the month, and of the number of a day.
const CHIP: f32 = 22.0;
/// Height of what surrounds the weeks of the month in the window.
const AROUND: f32 = 300.0;

/// The Monday of the week of `day`.
fn monday(day: i64) -> i64 {
    day - i64::from(Day(day).weekday())
}

impl TasksView {
    /// Moves by a month or a week.
    fn turn(&mut self, by: i64, cx: &mut Context<Self>) {
        self.day = Day(if self.state.week {
            self.day.0 + by * 7
        } else {
            let first = month_start(self.day.0, by);
            let last = month_start(first, 1) - 1;
            (first + i64::from(self.day.ymd().2) - 1).min(last)
        });
        cx.notify();
    }

    fn chip(item: &Item, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let task = &item.task;
        let id = item.id.clone();
        let (clicked, menu) = (id.clone(), id.clone());
        let ring = nexora_widgets::style::ring(theme);
        let dragged = DraggedTask {
            id: id.to_string(),
            title: task.title.clone().into(),
        };
        let late = task.is_late(item.today);
        div()
            .id(SharedString::from(format!("chip-{id}")))
            .accessible(gpui::Role::Button, task.title.clone())
            .tab_index(0)
            .flex()
            .flex_none()
            .items_center()
            .h(px(CHIP - 2.0))
            .mb(px(2.0))
            .overflow_hidden()
            .rounded(px(radius::SM))
            .border_1()
            .border_color(p.border)
            .bg(p.bg_elevated)
            .text_size(text_px(text::XS.size))
            .text_color(match () {
                () if task.is_done() => p.text_faint,
                () if late => p.danger,
                () => p.text,
            })
            .cursor_pointer()
            .hover(|s| s.border_color(p.border_strong))
            .focus_visible(move |s| s.border_color(ring))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.open(&clicked, window, cx);
            }))
            .on_mouse_down(
                gpui::MouseButton::Right,
                cx.listener(move |this, e: &gpui::MouseDownEvent, window, cx| {
                    this.open_row_menu(vec![menu.to_string()], e.position, window, cx);
                }),
            )
            .on_drag(
                dragged,
                nexora_ui::dnd::label_preview(|d: &DraggedTask| d.title.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(3.0))
                    .h_full()
                    .mr(px(5.0))
                    .bg(look::priority_color(task.priority, theme)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pr(px(4.0))
                    .truncate()
                    .when(task.is_done(), Styled::line_through)
                    .child(task.title.clone()),
            )
            .into_any_element()
    }

    /// A day and its tasks; `room` limits how many are drawn.
    fn day_cell(&self, day: Day, room: Option<usize>, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let accent = theme.accent.color;
        let format = Format::of(cx);
        let items: Vec<&Item> = self.items.iter().filter(|i| i.task.due == Some(day)).collect();
        let today = crate::tasks::today() == day;
        let inside = room.is_none() || day.ymd().1 == self.day.ymd().1;
        // One line is kept to say how many are left.
        let shown = match room {
            Some(room) if items.len() > room => room.saturating_sub(1),
            _ => items.len(),
        };
        let chips: Vec<_> = items
            .iter()
            .take(shown)
            .map(|item| Self::chip(item, theme, cx))
            .collect();
        let left = items.len() - shown;
        let more = (left > 0).then(|| {
            div()
                .id(SharedString::from(format!("more-{}", day.0)))
                .accessible(gpui::Role::Button, t(&msg!("tasks-more", count = left), cx))
                .flex_none()
                .px(px(4.0))
                .rounded(px(radius::SM))
                .text_size(text_px(text::XS.size))
                .text_color(p.text_muted)
                .cursor_pointer()
                .hover(|s| s.bg(p.surface_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.day = day;
                    this.state.week = true;
                    this.changed(cx);
                }))
                .child(t(&msg!("tasks-more", count = left), cx))
        });
        let (_, _, date) = day.ymd();
        let number = div().flex().flex_none().h(px(CHIP)).items_center().child(
            div()
                .min_w(px(20.0))
                .px(px(4.0))
                .rounded(px(radius::SM))
                .text_size(text_px(text::XS.size))
                .text_center()
                .map(|d| match () {
                    () if today => d
                        .bg(accent)
                        .text_color(theme.accent.fg)
                        .font_weight(FontWeight::SEMIBOLD),
                    () if inside => d.text_color(p.text_muted),
                    () => d.text_color(p.text_faint),
                })
                .child(date.to_string()),
        );
        div()
            .id(SharedString::from(format!("day-{}", day.0)))
            .accessible(gpui::Role::Group, format.day(day.0))
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .px(px(4.0))
            .border_l_1()
            .border_t_1()
            .border_color(p.border)
            .when(self.day == day, |d| d.bg(p.bg_subtle))
            .drag_over::<DraggedTask>(move |s, _, _, _| s.bg(p.surface_hover))
            .on_drop(cx.listener(move |this, dragged: &DraggedTask, _, cx| {
                this.move_to(&dragged.id, Some(day), cx);
            }))
            // The day chosen is the one of the next task typed.
            .on_click(cx.listener(move |this, _, _, cx| {
                this.day = day;
                cx.notify();
            }))
            .child(number)
            .map(|d| {
                if room.is_some() {
                    d.children(chips)
                } else {
                    d.child(
                        div()
                            .id(SharedString::from(format!("day-list-{}", day.0)))
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .children(chips)
                            .scrollbar(),
                    )
                }
            })
            .children(more)
            .into_any_element()
    }

    fn move_to(&mut self, id: &str, due: Option<Day>, cx: &mut Context<Self>) {
        if self.task(id).is_some_and(|t| t.due != due) {
            self.update_tasks(vec![id.to_string()], Change::Due(due), cx);
        }
    }

    fn calendar_head(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let format = Format::of(cx);
        let title = if self.state.week {
            let start = monday(self.day.0);
            format!("{} – {}", format.day_month(start), format.day(start + 6))
        } else {
            format.month(self.day.0)
        };
        let this = cx.entity().downgrade();
        let turn = |id: &'static str, icon, label, by: i64, cx: &mut Context<Self>| {
            IconButton::new(id, icon, label)
                .size(ButtonSize::Sm)
                .on_click(cx.listener(move |this, _, _, cx| this.turn(by, cx)))
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(6.0))
            .child(turn(
                "calendar-previous",
                IconName::ChevronLeft,
                msg!("tasks-previous"),
                -1,
                cx,
            ))
            .child(turn(
                "calendar-next",
                IconName::ChevronRight,
                msg!("tasks-next"),
                1,
                cx,
            ))
            .child(
                Button::new("calendar-today", msg!("tasks-day-today"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.day = crate::tasks::today();
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(text_px(text::BASE.size))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.palette.text)
                    .child(title),
            )
            .child(
                SegmentedControl::new(
                    "calendar-span",
                    msg!("tasks-span"),
                    vec![
                        Choice::new("month", msg!("tasks-span-month")),
                        Choice::new("week", msg!("tasks-span-week")),
                    ],
                    if self.state.week { "week" } else { "month" },
                )
                .on_change(move |value, _, cx| {
                    let week = value.as_ref() == "week";
                    let _ = this.update(cx, |this, cx| {
                        this.state.week = week;
                        this.changed(cx);
                    });
                }),
            )
    }

    /// The tasks without a day; one dropped there loses its own.
    fn undated(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = theme.palette;
        let items: Vec<&Item> = self.items.iter().filter(|i| i.task.due.is_none()).collect();
        let count = items.len();
        let chips: Vec<_> = items
            .iter()
            .take(self.cards)
            .map(|item| Self::chip(item, theme, cx))
            .collect();
        let more = (count > self.cards).then(|| {
            Button::new("undated-more", msg!("tasks-more", count = count - self.cards))
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.cards += super::board::CARDS;
                    cx.notify();
                }))
        });
        let label = t(&msg!("tasks-bucket-never"), cx);
        div()
            .id("tasks-undated")
            .accessible(gpui::Role::Group, label.clone())
            .flex()
            .flex_none()
            .flex_col()
            .w(px(SIDE_WIDTH))
            .min_h_0()
            .border_l_1()
            .border_color(p.border)
            .drag_over::<DraggedTask>(move |s, _, _, _| s.bg(p.surface_hover))
            .on_drop(cx.listener(|this, dragged: &DraggedTask, _, cx| {
                this.move_to(&dragged.id, None, cx);
            }))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap(px(6.0))
                    .px(px(10.0))
                    .py(px(10.0))
                    .text_size(text_px(text::SM.size))
                    .child(div().font_weight(FontWeight::MEDIUM).child(label))
                    .child(div().text_color(p.text_faint).child(count.to_string())),
            )
            .child(
                div()
                    .id("tasks-undated-list")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .px(px(8.0))
                    .overflow_y_scroll()
                    .children(chips)
                    .children(more)
                    .scrollbar(),
            )
    }

    /// The calendar, with the tasks without a day unless a panel is open.
    pub(super) fn calendar(&self, theme: &Theme, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let week = self.state.week;
        let start = if week {
            monday(self.day.0)
        } else {
            grid_start(self.day.0)
        };
        let names = week_names(start, week, theme, cx);
        let height = nexora_ui::scale::logical(window.viewport_size().height);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "a few lines"
        )]
        let room = (((height - AROUND) / WEEKS as f32 / CHIP) as usize)
            .saturating_sub(1)
            .max(1);
        let weeks: Vec<_> = (0..if week { 1 } else { WEEKS })
            .map(|w| {
                let days: Vec<_> = (0..7)
                    .map(|d| self.day_cell(Day(start + w * 7 + d), (!week).then_some(room), theme, cx))
                    .collect();
                div().flex().flex_1().min_h_0().children(days)
            })
            .collect();
        let main = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(self.calendar_head(theme, cx))
            .child(names)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .border_b_1()
                    .border_color(p.border)
                    .children(weeks),
            );
        let side = self
            .detail
            .is_none()
            .then(|| self.undated(theme, cx).into_any_element());
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(main)
            .children(side)
            .into_any_element()
    }
}

/// The names of the days above the columns, with their date in a week.
fn week_names(start: i64, week: bool, theme: &Theme, cx: &App) -> impl IntoElement + use<> {
    let format = Format::of(cx);
    div().flex().flex_none().children((start..start + 7).map(|day| {
        let name = format.weekday(day);
        div()
            .flex_1()
            .min_w_0()
            .px(px(8.0))
            .py(px(4.0))
            .truncate()
            .text_size(text_px(text::XS.size))
            .text_color(theme.palette.text_faint)
            .child(if week {
                format!("{name} {}", format.day_month(day))
            } else {
                name.to_string()
            })
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_week_starts_on_its_monday() {
        let day = |iso| Day::parse_iso(iso).unwrap().0;
        assert_eq!(monday(day("2026-12-21")), day("2026-12-21"));
        assert_eq!(monday(day("2026-12-27")), day("2026-12-21"));
    }
}
