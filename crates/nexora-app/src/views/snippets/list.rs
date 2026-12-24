//! The list of the snippets: title, what it is for, language; a button
//! copies one at once.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement, Role, ScrollStrategy, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, uniform_list,
};
use nexora_i18n::msg;
use nexora_snippets::Snippet;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Rgb, Theme, radius, text};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{ButtonSize, Icon, IconButton, IconName, IconSize};

use super::{Next, SnippetsView, copy, language_name};

/// Height of a snippet, in pixels.
const ROW: f32 = 66.0;

/// The line below the title: what it is for, or its first line of code.
fn summary(snippet: &Snippet) -> (String, bool) {
    let described = snippet.description.lines().find(|l| !l.trim().is_empty());
    let line = described.or_else(|| snippet.code.lines().find(|l| !l.trim().is_empty()));
    let line = line.unwrap_or_default().trim().chars().take(200).collect();
    (line, described.is_none())
}

impl SnippetsView {
    pub(super) fn list(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let rows = uniform_list(
            "snippets-rows",
            self.shown.len(),
            cx.processor(|view, range: Range<usize>, window, cx| {
                let focused = view.list_focus.is_focused(window);
                range
                    .filter_map(|i| view.shown.get(i).cloned().map(|s| (i, s)))
                    .map(|(i, snippet)| view.row(i, &snippet, focused, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .size_full()
        .scrollbar_for(&self.list_scroll);
        div()
            .id("snippets-list")
            .accessible(Role::ListBox, t(&msg!("snippets-label"), cx))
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
        snippet: &Rc<Snippet>,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.global::<Theme>().clone();
        let p = theme.palette;
        // None while a new one is written.
        let new = self.form.as_ref().is_some_and(|(f, _)| f.read(cx).id().is_none());
        let open = !new && self.opened.as_ref().is_some_and(|o| o.id == snippet.id);
        let (id, menu, copied) = (snippet.id.clone(), snippet.id.clone(), snippet.clone());
        let (line, is_code) = summary(snippet);
        let category = snippet.category_id.as_ref().and_then(|id| {
            let found = self.catalogue.categories.iter().find(|c| c.id == *id)?;
            Some(found.name.clone())
        });
        let dots: Vec<_> = snippet
            .tags
            .iter()
            .take(4)
            .map(|tag| {
                let color = Rgb::parse(&tag.color).unwrap_or(p.text_faint);
                div().flex_none().size(px(6.0)).rounded(px(3.0)).bg(color)
            })
            .collect();
        let words = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(2.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(text_px(text::SM.size))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .child(snippet.title.clone()),
                    )
                    .when(snippet.favorite, |d| {
                        d.child(Icon::new(IconName::Star).size(IconSize::Xs).color(p.warning))
                    }),
            )
            .child(
                div()
                    .truncate()
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_muted)
                    .when(is_code, |d| d.font(nexora_ui::fonts::mono()))
                    .child(line),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_faint)
                    .child(
                        div()
                            .flex_none()
                            .child(nexora_ui::i18n::text(&language_name(&snippet.language), cx)),
                    )
                    .children(category.map(|name| div().min_w_0().truncate().child(name)))
                    .children(dots),
            );
        div()
            .id(SharedString::from(format!("snippet-{id}")))
            .accessible(Role::ListBoxOption, SharedString::from(snippet.title.clone()))
            .aria_selected(open)
            .aria_position_in_set(index + 1)
            .aria_size_of_set(self.shown.len())
            .flex()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .h(px(nexora_ui::scale::row(ROW)))
            .pl(px(12.0))
            .pr(px(8.0))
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
            .on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.list_focus, cx);
                this.go_next(Next::Show(id.clone()), window, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.open_snippet_menu(menu.clone(), e.position, window, cx);
                }),
            )
            .child(words)
            .child(
                IconButton::new(
                    SharedString::from(format!("copy-{}", snippet.id)),
                    IconName::Copy,
                    msg!("snippets-copy"),
                )
                .size(ButtonSize::Sm)
                .on_click(cx.listener(move |this, _, window, cx| {
                    // The row stays as it is.
                    cx.stop_propagation();
                    copy(&this.snippets, &copied, window, cx);
                })),
            )
    }

    /// Up and Down show the snippet beside, Enter copies it, Delete deletes
    /// it.
    fn list_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() || self.shown.is_empty() {
            return;
        }
        let opened = self.opened.clone();
        let at = opened
            .as_ref()
            .and_then(|o| self.shown.iter().position(|s| s.id == o.id));
        let last = self.shown.len() - 1;
        let to = match event.keystroke.key.as_str() {
            "down" => at.map_or(0, |i| (i + 1).min(last)),
            "up" => at.map_or(0, |i| i.saturating_sub(1)),
            "home" => 0,
            "end" => last,
            "enter" => {
                if let Some(snippet) = opened {
                    copy(&self.snippets, &snippet, window, cx);
                }
                cx.stop_propagation();
                return;
            }
            "delete" => {
                if let Some(snippet) = opened {
                    self.ask_delete(&snippet.id, window, cx);
                }
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        self.list_scroll.scroll_to_item(to, ScrollStrategy::Nearest);
        let id = self.shown[to].id.clone();
        self.go_next(Next::Show(id), window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snippet_is_summed_up_by_its_description_or_its_code() {
        let mut s = Snippet {
            code: "\n  let a = 1;\nlet b;".into(),
            ..Snippet::default()
        };
        assert_eq!(summary(&s), ("let a = 1;".into(), true));
        s.description = "\nWhat for\nmore".into();
        assert_eq!(summary(&s), ("What for".into(), false));
    }
}
