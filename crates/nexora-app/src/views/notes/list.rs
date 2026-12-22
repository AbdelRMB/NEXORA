//! The list of the notes: title, first words, last change.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement, Role, ScrollStrategy, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, uniform_list,
};
use nexora_i18n::msg;
use nexora_notes::Note;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Rgb, Theme, radius, text};
use nexora_widgets::data::{RelativeTime, now_millis};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Icon, IconName, IconSize};

use super::{Focus, NotesView};

/// Height of a note, in pixels.
const ROW: f32 = 66.0;

impl NotesView {
    pub(super) fn list(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let rows = uniform_list(
            "notes-rows",
            self.shown.len(),
            cx.processor(|view, range: Range<usize>, window, cx| {
                let opened = view.opened(cx);
                let focused = view.list_focus.is_focused(window);
                range
                    .filter_map(|i| view.shown.get(i).cloned().map(|n| (i, n)))
                    .map(|(i, note)| {
                        let open = opened.as_ref() == Some(&note.id);
                        view.row(i, &note, open, focused, cx)
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .size_full()
        .scrollbar_for(&self.list_scroll);
        div()
            .id("notes-list")
            .accessible(Role::ListBox, t(&msg!("notes-label"), cx))
            .track_focus(&self.list_focus)
            .tab_index(0)
            .on_key_down(cx.listener(Self::list_key))
            .flex_1()
            .min_h_0()
            .text_color(theme.palette.text)
            .child(rows)
            .into_any_element()
    }

    #[allow(clippy::too_many_lines, reason = "one row, from left to right")]
    fn row(
        &self,
        index: usize,
        note: &Rc<Note>,
        open: bool,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.global::<Theme>().clone();
        let p = theme.palette;
        let (id, menu) = (note.id.clone(), note.id.clone());
        let mark = |icon: IconName, color: Rgb| Icon::new(icon).size(IconSize::Xs).color(color);
        let excerpt = note.excerpt();
        let excerpt = if excerpt.is_empty() {
            t(&msg!("notes-noText"), cx)
        } else {
            excerpt.into()
        };
        let project = note.project_id.as_ref().filter(|_| self.project.is_none());
        let project = project.and_then(|id| {
            let found = self.catalogue.projects.iter().find(|(p, _)| p == id)?;
            Some(found.1.clone())
        });
        let dots: Vec<_> = note
            .tags
            .iter()
            .take(4)
            .map(|tag| {
                let color = Rgb::parse(&tag.color).unwrap_or(p.text_faint);
                div().flex_none().size(px(6.0)).rounded(px(3.0)).bg(color)
            })
            .collect();
        div()
            .id(SharedString::from(format!("note-{id}")))
            .accessible(Role::ListBoxOption, SharedString::from(note.title.clone()))
            .aria_selected(open)
            .aria_position_in_set(index + 1)
            .aria_size_of_set(self.shown.len())
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(2.0))
            .w_full()
            .h(px(nexora_ui::scale::row(ROW)))
            .px(px(12.0))
            .border_b_1()
            .border_color(p.border)
            .cursor_pointer()
            .map(|d| {
                if open {
                    d.bg(theme.accent_subtle())
                } else {
                    d.hover(|s| s.bg(p.surface_hover))
                }
            })
            .when(open && focused, |d| {
                d.border_1()
                    .border_color(theme.focus_ring())
                    .rounded(px(radius::SM))
            })
            .on_click(cx.listener(move |this, _, window, cx| this.open(&id, Focus::Text, window, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.open_note_menu(menu.clone(), e.position, window, cx);
                }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(text_px(text::SM.size))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .child(note.title.clone()),
                    )
                    .when(note.pinned, |d| d.child(mark(IconName::Pin, theme.accent_text())))
                    .when(note.favorite, |d| d.child(mark(IconName::Star, p.warning))),
            )
            .child(
                div()
                    .truncate()
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_muted)
                    .child(excerpt),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_faint)
                    .child(
                        div().flex_none().child(
                            RelativeTime::new(
                                SharedString::from(format!("changed-{}", note.id)),
                                note.updated_at,
                            )
                            .now(now_millis()),
                        ),
                    )
                    .children(project.map(|name| div().min_w_0().truncate().child(name)))
                    .children(dots),
            )
    }

    /// Up and Down open the note beside, Delete puts it in the trash.
    fn list_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() || self.shown.is_empty() {
            return;
        }
        let opened = self.opening.clone().or_else(|| self.opened(cx));
        let at = self.shown.iter().position(|n| Some(&n.id) == opened.as_ref());
        let last = self.shown.len() - 1;
        let to = match event.keystroke.key.as_str() {
            "down" => at.map_or(0, |i| (i + 1).min(last)),
            "up" => at.map_or(0, |i| i.saturating_sub(1)),
            "home" => 0,
            "end" => last,
            "enter" => {
                if let Some((editor, _)) = &self.editor {
                    editor.clone().update(cx, |e, cx| e.focus_text(window, cx));
                }
                cx.stop_propagation();
                return;
            }
            "delete" => {
                if let Some(id) = opened {
                    self.delete(vec![id], cx);
                }
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        self.list_scroll.scroll_to_item(to, ScrollStrategy::Nearest);
        let id = self.shown[to].id.clone();
        // The focus stays in the list.
        self.open(&id, Focus::Stay, window, cx);
    }
}
