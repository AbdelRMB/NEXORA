//! The board: one column per status. A card dropped on another goes before
//! it, dropped on a column it goes last.

use gpui::{
    AnyElement, App, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder,
};
use nexora_i18n::{Msg, Text, msg};
use nexora_tasks::{Change, Priority, Sort, Status};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Rgb, Theme, radius, text};
use nexora_widgets::feedback::Tag;
use nexora_widgets::menu::{MenuEntry, MenuItem};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use super::{Item, Pick, TasksView, look, run};

/// Cards drawn in a column before the rest is asked for.
pub(super) const CARDS: usize = 60;
/// Smallest width of a column.
const COLUMN_WIDTH: f32 = 190.0;
/// The limits offered for a column (0: none).
const LIMITS: [usize; 6] = [0, 1, 2, 3, 5, 8];

/// A task being dragged.
#[derive(Clone, Debug)]
pub(super) struct DraggedTask {
    pub(super) id: String,
    pub(super) title: SharedString,
}

/// The small facts below a title: day, subtasks, recurrence, project.
fn facts(item: &Item, theme: &Theme, cx: &App) -> Vec<AnyElement> {
    let p = theme.palette;
    let task = &item.task;
    let fact = |icon: IconName, color: gpui::Hsla, label: String| {
        div()
            .flex()
            .min_w_0()
            .items_center()
            .gap(px(4.0))
            .text_color(color)
            .child(Icon::new(icon).size(IconSize::Sm).color(color))
            .child(div().min_w_0().truncate().child(label))
            .into_any_element()
    };
    let faint = gpui::Hsla::from(p.text_faint);
    let mut facts = Vec::new();
    if task.priority != Priority::None {
        facts.push(
            Icon::new(IconName::Flag)
                .size(IconSize::Sm)
                .color(look::priority_color(task.priority, theme))
                .into_any_element(),
        );
    }
    if let Some(due) = task.due {
        facts.push(fact(
            IconName::Calendar,
            look::due_color(task, item.today, theme),
            look::day_label(due, item.today, cx),
        ));
    }
    if task.subtasks.1 > 0 {
        let (done, all) = task.subtasks;
        facts.push(fact(IconName::ListTodo, faint, format!("{done}/{all}")));
    }
    if task.recurrence.is_some() {
        facts.push(
            Icon::new(IconName::RotateCw)
                .size(IconSize::Sm)
                .color(faint)
                .into_any_element(),
        );
    }
    if !item.project.is_empty() {
        facts.push(fact(IconName::FolderGit2, faint, item.project.clone()));
    }
    facts
}

impl TasksView {
    /// Puts a card in a column, before another card or last. The order by
    /// hand changes only when it is the one shown.
    fn drop_card(&mut self, id: &str, status: Status, before: Option<&str>, cx: &mut Context<Self>) {
        if before == Some(id) {
            return;
        }
        let Some(task) = self.task(id) else {
            return;
        };
        if self.state.sort != Sort::Manual || status == Status::Done {
            if task.status != status {
                self.update_tasks(vec![id.to_string()], Change::Status(status), cx);
            }
            return;
        }
        let column: Vec<&str> = self
            .items
            .iter()
            .filter(|i| i.task.status == status && i.id.as_ref() != id)
            .map(|i| i.id.as_ref())
            .collect();
        let at = before
            .and_then(|b| column.iter().position(|c| *c == b))
            .unwrap_or(column.len());
        let after = at.checked_sub(1).map(|i| column[i].to_string());
        let before = column.get(at).map(ToString::to_string);
        let (tasks, id) = (self.tasks.clone(), id.to_string());
        run(
            move || tasks.place(&id, status, after.as_deref(), before.as_deref()),
            cx,
        );
    }

    fn card(&self, item: &Item, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let accent = theme.accent.color;
        let ring = nexora_widgets::style::ring(theme);
        let task = &item.task;
        let id = item.id.clone();
        let status = task.status;
        let open = self
            .detail
            .as_ref()
            .is_some_and(|(panel, _)| panel.read(cx).id() == id.as_ref());
        let dragged = DraggedTask {
            id: id.to_string(),
            title: task.title.clone().into(),
        };
        let tags: Vec<_> = task
            .tags
            .iter()
            .map(|tag| {
                Tag::new(
                    SharedString::from(format!("card-tag-{id}-{}", tag.id)),
                    Text::data(tag.name.clone()),
                )
                .color(Rgb::parse(&tag.color))
            })
            .collect();
        let facts = facts(item, theme, cx);
        let (clicked, menu, before) = (id.clone(), id.clone(), id.clone());
        div()
            .id(SharedString::from(format!("card-{id}")))
            .accessible(gpui::Role::Button, task.title.clone())
            .tab_index(0)
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(6.0))
            .p(px(10.0))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(if open { accent } else { p.border })
            .bg(p.bg_elevated)
            .cursor_pointer()
            .hover(|s| s.border_color(p.border_strong))
            .focus_visible(move |s| s.border_color(ring))
            .on_click(cx.listener(move |this, _, window, cx| this.open(&clicked, window, cx)))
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
            .drag_over::<DraggedTask>(move |s, _, _, _| s.border_color(accent))
            .on_drop(cx.listener(move |this, dragged: &DraggedTask, _, cx| {
                this.drop_card(&dragged.id, status, Some(&before), cx);
            }))
            .child(
                div()
                    .text_size(text_px(text::SM.size))
                    .line_clamp(3)
                    .text_ellipsis()
                    .when(task.is_done(), |d| d.line_through().text_color(p.text_faint))
                    .child(task.title.clone()),
            )
            .when(!tags.is_empty(), |d| {
                d.child(div().flex().flex_wrap().gap(px(4.0)).children(tags))
            })
            .when(!facts.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .min_w_0()
                        .items_center()
                        .gap_x(px(10.0))
                        .gap_y(px(4.0))
                        .text_size(text_px(text::XS.size))
                        .children(facts),
                )
            })
            .into_any_element()
    }

    #[allow(
        clippy::too_many_lines,
        reason = "the head, the cards and the rest of a column"
    )]
    fn column(&self, status: Status, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let accent = theme.accent.color;
        let code = status.as_str();
        let mut items: Vec<&Item> = self.items.iter().filter(|i| i.task.status == status).collect();
        if status == Status::Done {
            items.sort_by_key(|i| std::cmp::Reverse(i.task.completed_at));
        }
        let count = items.len();
        let limit = self.state.limit(status);
        let over = limit > 0 && count > limit;
        let cards: Vec<_> = items
            .iter()
            .take(self.cards)
            .map(|item| self.card(item, theme, cx))
            .collect();
        let (icon, color) = look::status(status, theme);
        let label = t(&look::status_label(status), cx);
        let shown = if limit > 0 {
            format!("{count}/{limit}")
        } else {
            count.to_string()
        };
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(36.0))
            .gap(px(6.0))
            .px(px(10.0))
            .text_size(text_px(text::SM.size))
            .child(Icon::new(icon).size(IconSize::Sm).color(color))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(label.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .text_color(if over { p.warning } else { p.text_faint })
                    .child(shown),
            )
            .when(status != Status::Done, |d| {
                d.child(
                    IconButton::new(
                        SharedString::from(format!("limit-{code}")),
                        IconName::MoreHorizontal,
                        msg!("tasks-limitOf", name = label.to_string()),
                    )
                    .size(ButtonSize::Xs)
                    .on_click(cx.listener(
                        move |this, e: &gpui::ClickEvent, window, cx| {
                            let position = e.position();
                            this.open_limit(status, position, window, cx);
                        },
                    )),
                )
            });
        let more = (count > self.cards).then(|| {
            Button::new(
                SharedString::from(format!("more-{code}")),
                msg!("tasks-more", count = count - self.cards),
            )
            .size(ButtonSize::Sm)
            .variant(ButtonVariant::Ghost)
            .on_click(cx.listener(|this, _, _, cx| {
                this.cards += CARDS;
                cx.notify();
            }))
        });
        div()
            .id(SharedString::from(format!("column-{code}")))
            .accessible(gpui::Role::Group, label)
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(COLUMN_WIDTH))
            .min_h_0()
            .rounded(px(radius::MD))
            .border_1()
            .border_color(p.border)
            .bg(p.bg_subtle)
            .drag_over::<DraggedTask>(move |s, _, _, _| s.border_color(accent))
            .on_drop(cx.listener(move |this, dragged: &DraggedTask, _, cx| {
                this.drop_card(&dragged.id, status, None, cx);
            }))
            .child(head)
            .child(
                div()
                    .id(SharedString::from(format!("cards-{code}")))
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(px(8.0))
                    .px(px(8.0))
                    .pb(px(8.0))
                    .overflow_y_scroll()
                    // Measured without anything, the area would seem to scroll.
                    .when(cards.is_empty(), |d| d.child(div()))
                    .children(cards)
                    .children(more)
                    .scrollbar(),
            )
            .into_any_element()
    }

    /// The columns, side by side; they scroll when they do not fit.
    pub(super) fn board(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let columns: Vec<_> = Status::ALL
            .into_iter()
            .map(|status| self.column(status, theme, cx))
            .collect();
        div()
            .id("tasks-board")
            .flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .gap(px(10.0))
            .p(px(12.0))
            .overflow_x_scroll()
            .children(columns)
            .scrollbar()
            .into_any_element()
    }

    /// The limits of a column.
    fn open_limit(
        &mut self,
        status: Status,
        position: gpui::Point<gpui::Pixels>,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.state.limit(status);
        let mut entries = vec![MenuEntry::Label(msg!("tasks-limit").into())];
        entries.extend(LIMITS.into_iter().map(|limit| {
            let label: Msg = if limit == 0 {
                msg!("tasks-limit-none")
            } else {
                msg!("tasks-limit-count", count = limit)
            };
            let item = MenuItem::new(limit.to_string(), label);
            MenuEntry::Item(if limit == current {
                item.icon(IconName::Check)
            } else {
                item
            })
        }));
        self.pick = Pick::Limit(status);
        self.pick_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(position, window, cx);
        });
    }
}
