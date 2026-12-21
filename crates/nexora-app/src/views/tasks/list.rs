//! The list of the tasks: one row per task, its status, priority and last
//! day changed in place.

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity, div, prelude::FluentBuilder,
};
use nexora_i18n::{Msg, Text, msg};
use nexora_tasks::{Priority, Status};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Rgb, Theme, radius, text};
use nexora_widgets::data::Column;
use nexora_widgets::feedback::Tag;
use nexora_widgets::{ButtonSize, Icon, IconButton, IconName, IconSize};

use super::{Item, Pick, TasksView, look};

fn done_button(item: &Item, view: &WeakEntity<TasksView>, cx: &App) -> AnyElement {
    let theme = cx.global::<Theme>();
    let task = &item.task;
    let (icon, color) = look::status(task.status, theme);
    let (label, next) = if task.is_done() {
        (
            msg!("tasks-reopenNamed", title = task.title.clone()),
            Status::Todo,
        )
    } else {
        (
            msg!("tasks-finishNamed", title = task.title.clone()),
            Status::Done,
        )
    };
    let (view, id) = (view.clone(), task.id.clone());
    div()
        .child(
            IconButton::new(SharedString::from(format!("done-{id}")), icon, label)
                .color(color)
                .size(ButtonSize::Xs)
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    let id = id.clone();
                    let _ = view.update(cx, |v, cx| v.set_status(vec![id], next, cx));
                }),
        )
        .into_any_element()
}

fn title_cell(item: &Item, view: &WeakEntity<TasksView>, cx: &App) -> AnyElement {
    let p = &cx.global::<Theme>().palette;
    let task = &item.task;
    let small = |d: gpui::Div| {
        d.flex()
            .flex_none()
            .items_center()
            .gap(px(3.0))
            .text_size(text_px(text::XS.size))
            .text_color(p.text_faint)
    };
    let (done, all) = task.subtasks;
    let (view, id) = (view.clone(), task.id.clone());
    let accent = cx.global::<Theme>().accent_text();
    div()
        .flex()
        .min_w_0()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .id(SharedString::from(format!("title-{id}")))
                .min_w(px(80.0))
                .cursor_pointer()
                .hover(move |s| s.text_color(accent))
                // The row is selected too; Ctrl and Shift only select.
                .on_click(move |e, window, cx| {
                    if !e.modifiers().modified() {
                        let _ = view.update(cx, |v, cx| v.open(&id, window, cx));
                    }
                })
                .truncate()
                .when(task.is_done(), |d| d.line_through().text_color(p.text_faint))
                .child(task.title.clone()),
        )
        .when_some(item.parent.clone(), |d, parent| {
            d.child(small(div()).min_w_0().flex_shrink_1().truncate().child(parent))
        })
        .when(all > 0, |d| {
            d.child(
                small(div())
                    .child(Icon::new(IconName::ListTodo).size(IconSize::Sm))
                    .child(format!("{done}/{all}")),
            )
        })
        .when(task.recurrence.is_some(), |d| {
            d.child(small(div()).child(Icon::new(IconName::RotateCw).size(IconSize::Sm)))
        })
        .into_any_element()
}

/// A cell that opens the choices of `pick`.
#[allow(clippy::too_many_arguments, reason = "what one cell shows and changes")]
fn pick_cell(
    item: &Item,
    pick: Pick,
    name: &Msg,
    value: String,
    icon: Option<(IconName, gpui::Hsla)>,
    color: gpui::Hsla,
    view: &WeakEntity<TasksView>,
    cx: &App,
) -> AnyElement {
    use nexora_ui::a11y::Accessible;
    let hover = cx.global::<Theme>().palette.surface_hover;
    let (view, id) = (view.clone(), item.id.clone());
    let name = t(name, cx).to_string();
    let label = t(&msg!("tasks-cell", name = name, value = value.clone()), cx);
    div()
        .id(SharedString::from(format!("{pick:?}-{}", item.id)))
        .accessible(gpui::Role::Button, label)
        .flex()
        .min_w_0()
        .items_center()
        .gap(px(6.0))
        .ml(px(-4.0))
        .px(px(4.0))
        .rounded(px(radius::SM))
        .cursor_pointer()
        .text_color(color)
        .hover(|s| s.bg(hover))
        .on_click(move |e: &gpui::ClickEvent, window, cx| {
            cx.stop_propagation();
            let position = e.position();
            let _ = view.update(cx, |v, cx| {
                let targets = v.targets_for(&id);
                v.open_pick(pick, targets, position, window, cx);
            });
        })
        .when_some(icon, |d, (icon, color)| {
            d.child(Icon::new(icon).size(IconSize::Sm).color(color))
        })
        .child(div().min_w_0().truncate().child(value))
        .into_any_element()
}

fn tags_cell(item: &Item) -> AnyElement {
    div()
        .flex()
        .gap(px(4.0))
        .min_w_0()
        .overflow_hidden()
        .children(item.task.tags.iter().map(|tag| {
            Tag::new(
                SharedString::from(format!("tag-{}-{}", item.id, tag.id)),
                Text::data(tag.name.clone()),
            )
            .color(Rgb::parse(&tag.color))
        }))
        .into_any_element()
}

/// The columns; the project is left out in the view of a project.
pub(crate) fn columns(view: &WeakEntity<TasksView>, with_project: bool) -> Vec<Column<Item>> {
    let (done, title) = (view.clone(), view.clone());
    let (status, priority, due) = (view.clone(), view.clone(), view.clone());
    let mut columns = vec![
        Column::new(
            "done",
            msg!("tasks-columns-done"),
            36.0,
            move |item: &Item, _, cx| done_button(item, &done, cx),
        )
        .min_width(36.0)
        .hide_header(),
        Column::new("title", msg!("tasks-title"), 340.0, move |item: &Item, _, cx| {
            title_cell(item, &title, cx)
        })
        .min_width(140.0),
        Column::new(
            "status",
            msg!("tasks-columns-status"),
            110.0,
            move |item: &Item, _, cx| {
                let value = t(&look::status_label(item.task.status), cx).to_string();
                let color = cx.global::<Theme>().palette.text_muted.into();
                let name = msg!("tasks-columns-status");
                pick_cell(item, Pick::Status, &name, value, None, color, &status, cx)
            },
        ),
        Column::new(
            "priority",
            msg!("tasks-columns-priority"),
            110.0,
            move |item: &Item, _, cx| {
                let theme = cx.global::<Theme>();
                let p = item.task.priority;
                let icon = Some((IconName::Flag, look::priority_color(p, theme)));
                let color = if p == Priority::None {
                    theme.palette.text_faint
                } else {
                    theme.palette.text_muted
                };
                let value = t(&look::priority_label(p), cx).to_string();
                let name = msg!("tasks-columns-priority");
                pick_cell(
                    item,
                    Pick::Priority,
                    &name,
                    value,
                    icon,
                    color.into(),
                    &priority,
                    cx,
                )
            },
        ),
        Column::new(
            "due",
            msg!("tasks-columns-due"),
            130.0,
            move |item: &Item, _, cx| {
                let color = look::due_color(&item.task, item.today, cx.global::<Theme>());
                let value = item
                    .task
                    .due
                    .map_or_else(|| "–".to_string(), |d| look::day_label(d, item.today, cx));
                let name = msg!("tasks-columns-due");
                pick_cell(item, Pick::Due, &name, value, None, color, &due, cx)
            },
        ),
    ];
    if with_project {
        columns.push(Column::new(
            "project",
            msg!("tasks-columns-project"),
            150.0,
            |item: &Item, _, cx| {
                div()
                    .truncate()
                    .text_color(cx.global::<Theme>().palette.text_muted)
                    .child(item.project.clone())
                    .into_any_element()
            },
        ));
    }
    columns.push(Column::new(
        "tags",
        msg!("tasks-columns-tags"),
        160.0,
        |item: &Item, _, _| tags_cell(item),
    ));
    columns
}
