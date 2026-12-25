//! What floats over the text: the list offered while typing, what is known
//! of a name, and what a call expects.

use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Anchor, AnyElement, AppContext, Context, Entity, FontWeight, HighlightStyle, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Pixels, Point, Role, ScrollStrategy, SharedString,
    StatefulInteractiveElement, Styled, StyledText, Task, UniformListScrollHandle, Window, anchored,
    deferred, div, point, prelude::FluentBuilder, uniform_list,
};
use nexora_editor::Pos;
use nexora_i18n::msg;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::text as tr;
use nexora_ui::scale::px;
use nexora_ui::theme::text;

use super::{Editor, EditorEvent};
use crate::markdown::Markdown;
use crate::scroll::Scrollable as _;
use crate::style::{text_size, theme};
use crate::{Icon, IconName, IconSize};

/// The pointer stays this long on a name before it is told.
const REST: Duration = Duration::from_millis(400);
/// Height of a row of the list.
const ROW: f32 = 24.0;
/// Rows shown at once.
const ROWS: usize = 10;

/// Something offered while typing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// What is written.
    pub label: SharedString,
    /// Its type, for example.
    pub detail: SharedString,
    /// What it is.
    pub icon: IconName,
}

struct Choices {
    rows: Rc<Vec<Choice>>,
    at: Pos,
    chosen: usize,
    about: Option<Entity<Markdown>>,
    scroll: UniformListScrollHandle,
}

/// What a call expects: the signature, and the parameter being written.
type Call = (SharedString, Option<Range<usize>>, Pos);

/// What floats over the text.
#[derive(Default)]
pub(super) struct Popups {
    choices: Option<Choices>,
    /// What is known of the text of a range.
    about: Option<(Range<Pos>, Entity<Markdown>)>,
    call: Option<Call>,
    /// The name under the pointer, told once the pointer rests.
    resting: Option<(Range<Pos>, Task<()>)>,
}

impl Editor {
    /// Offers `rows` for the text that starts at `at`, the first one
    /// chosen; none closes the list.
    pub fn offer(&mut self, rows: Vec<Choice>, at: Pos, cx: &mut Context<Self>) {
        if rows.is_empty() {
            self.popups.choices = None;
        } else {
            self.popups.choices = Some(Choices {
                rows: Rc::new(rows),
                at,
                chosen: 0,
                about: None,
                scroll: UniformListScrollHandle::new(),
            });
            cx.emit(EditorEvent::ChoiceShown(0));
        }
        cx.notify();
    }

    /// Whether a list is offered.
    #[must_use]
    pub fn is_offering(&self) -> bool {
        self.popups.choices.is_some()
    }

    /// Tells more, in Markdown, about the row `index` of the list.
    pub fn tell_choice(&mut self, index: usize, markdown: &str, cx: &mut Context<Self>) {
        let about = (!markdown.trim().is_empty()).then(|| cx.new(|cx| Markdown::new(markdown, cx)));
        if let Some(choices) = self.popups.choices.as_mut().filter(|c| c.chosen == index) {
            choices.about = about;
            cx.notify();
        }
    }

    /// Tells, in Markdown, what the text of `range` is.
    pub fn tell(&mut self, range: Range<Pos>, markdown: &str, cx: &mut Context<Self>) {
        self.popups.about =
            (!markdown.trim().is_empty()).then(|| (range, cx.new(|cx| Markdown::new(markdown, cx))));
        cx.notify();
    }

    /// Tells what the call around the cursor expects, the bytes `parameter`
    /// of `signature` in bold; `None` closes it.
    pub fn tell_call(&mut self, call: Option<(SharedString, Option<Range<usize>>)>, cx: &mut Context<Self>) {
        let at = self.doc.main().head;
        self.popups.call = call.map(|(signature, parameter)| (signature, parameter, at));
        cx.notify();
    }

    /// Whether what a call expects is told.
    #[must_use]
    pub fn is_telling_call(&self) -> bool {
        self.popups.call.is_some()
    }

    /// Closes everything that floats; whether something did.
    pub(super) fn close_popups(&mut self, cx: &mut Context<Self>) -> bool {
        let popups = std::mem::take(&mut self.popups);
        let open = popups.choices.is_some() || popups.about.is_some() || popups.call.is_some();
        if open {
            cx.notify();
        }
        open
    }

    /// The keys of the list and of the rest, when they are open.
    pub(super) fn popup_key(&mut self, key: &str, plain: bool, cx: &mut Context<Self>) -> bool {
        if plain && let Some(choices) = &mut self.popups.choices {
            let last = choices.rows.len() - 1;
            let to = match key {
                "down" if choices.chosen == last => 0,
                "down" => choices.chosen + 1,
                "up" => choices.chosen.checked_sub(1).unwrap_or(last),
                "pagedown" => (choices.chosen + ROWS).min(last),
                "pageup" => choices.chosen.saturating_sub(ROWS),
                "enter" | "tab" => {
                    let chosen = choices.chosen;
                    self.choose(chosen, cx);
                    return true;
                }
                "escape" => {
                    self.popups.choices = None;
                    cx.notify();
                    return true;
                }
                _ => return false,
            };
            choices.chosen = to;
            choices.about = None;
            choices.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
            cx.emit(EditorEvent::ChoiceShown(to));
            cx.notify();
            return true;
        }
        plain && key == "escape" && self.close_popups(cx)
    }

    fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        self.popups.choices = None;
        cx.emit(EditorEvent::Chosen(index));
        cx.notify();
    }

    /// The pointer moved over the text at `at`, no button pressed.
    pub(super) fn rest(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        let word = self.word_under(at, window);
        if self
            .popups
            .about
            .as_ref()
            .is_some_and(|(r, _)| Some(r) != word.as_ref())
        {
            self.popups.about = None;
            cx.notify();
        }
        if self.popups.resting.as_ref().map(|(r, _)| r) == word.as_ref() {
            return;
        }
        self.popups.resting = word.map(|word| {
            let start = word.start;
            let wait = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(REST).await;
                let _ = this.update(cx, |_, cx| cx.emit(EditorEvent::Rested(start)));
            });
            (word, wait)
        });
    }

    /// The word drawn at `at`.
    fn word_under(&self, at: Point<Pixels>, window: &Window) -> Option<Range<Pos>> {
        if !self.area.contains(&at) {
            return None;
        }
        let pos = self.pos_at(at, window);
        let word = self.word_at(pos)?;
        let (from, to) = (self.x_at(word.start)?, self.x_at(word.end)?);
        (from <= at.x && at.x <= to).then_some(word)
    }

    /// The name at `pos`, or that ends there.
    #[must_use]
    pub fn word_at(&self, pos: Pos) -> Option<Range<Pos>> {
        let line = self.doc.buffer().line(pos.line);
        let of_word = |c: char| c.is_alphanumeric() || c == '_';
        let from = line[..pos.col]
            .char_indices()
            .rev()
            .take_while(|(_, c)| of_word(*c))
            .last()
            .map_or(pos.col, |(i, _)| i);
        let to = line[pos.col..]
            .find(|c| !of_word(c))
            .map_or(line.len(), |i| pos.col + i);
        (from < to).then(|| Pos::new(pos.line, from)..Pos::new(pos.line, to))
    }

    /// Where a popup of the place `pos` goes: below its line, or above.
    fn beside(
        &self,
        pos: Pos,
        height: Pixels,
        above: bool,
        window: &Window,
    ) -> Option<(Point<Pixels>, Anchor)> {
        let (x, top) = (self.x_at(pos)?, self.top_at(pos));
        if top < self.area.top() - self.row || top > self.area.bottom() {
            return None;
        }
        let under = top + self.row;
        let fits_under = under + height <= window.viewport_size().height;
        let up = if above { top >= height } else { !fits_under };
        Some(if up {
            (point(x, top), Anchor::BottomLeft)
        } else {
            (point(x, under), Anchor::TopLeft)
        })
    }

    pub(super) fn popups(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        out.extend(self.call_popup(window, cx));
        if self.popups.choices.is_some() {
            out.extend(self.choices_popup(window, cx));
        } else {
            out.extend(self.about_popup(window, cx));
        }
        out
    }

    fn about_popup(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (range, about) = self.popups.about.as_ref()?;
        let (at, corner) = self.beside(range.start, px(HIGH), true, window)?;
        let content = card(cx)
            .id("editor-about")
            .max_w(px(560.0))
            .max_h(px(HIGH))
            .overflow_y_scroll()
            .px(px(12.0))
            .py(px(8.0))
            .child(about.clone());
        Some(float(at, corner, content))
    }

    fn call_popup(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (signature, parameter, pos) = self.popups.call.clone()?;
        let (at, corner) = self.beside(pos, px(60.0), true, window)?;
        let bold = HighlightStyle {
            color: Some(theme(cx).accent_text().into()),
            font_weight: Some(FontWeight::BOLD),
            ..HighlightStyle::default()
        };
        let styles: Vec<_> = parameter.into_iter().map(|r| (r, bold)).collect();
        let content = card(cx)
            .id("editor-call")
            .max_w(px(640.0))
            .px(px(10.0))
            .py(px(5.0))
            .font(self.look.font())
            .child(StyledText::new(signature).with_highlights(styles));
        Some(float(at, corner, content))
    }

    fn choices_popup(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let choices = self.popups.choices.as_ref()?;
        let count = choices.rows.len();
        let height = px(ROW) * count.min(ROWS) + px(10.0);
        let (at, corner) = self.beside(choices.at, height, false, window)?;
        let rows = choices.rows.clone();
        let chosen = choices.chosen;
        let list = uniform_list(
            "editor-choices",
            count,
            cx.processor(move |_, range: Range<usize>, _, cx| {
                range
                    .map(|i| choice_row(i, &rows[i], i == chosen, count, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&choices.scroll)
        .h(px(ROW) * count.min(ROWS))
        .scrollbar();
        let list = card(cx)
            .id("editor-choices-frame")
            .accessible(Role::ListBox, tr(&msg!("ui-code-suggestions").into(), cx))
            .flex_none()
            .w(px(420.0))
            .p(px(4.0))
            .child(list);
        let about = choices.about.clone().map(|about| {
            card(cx)
                .id("editor-choice-about")
                .w(px(360.0))
                .max_h(px(HIGH))
                .overflow_y_scroll()
                .px(px(12.0))
                .py(px(8.0))
                .child(about)
        });
        let content = div()
            .flex()
            .when(corner == Anchor::BottomLeft, Styled::items_end)
            .when(corner == Anchor::TopLeft, Styled::items_start)
            .gap(px(4.0))
            .child(list)
            .children(about);
        Some(float(at, corner, content))
    }
}

/// The highest popup.
const HIGH: f32 = 260.0;

fn card(cx: &gpui::App) -> gpui::Div {
    let p = theme(cx).palette;
    text_size(div(), text::SM)
        .occlude()
        .font(nexora_ui::fonts::sans())
        .rounded(px(6.0))
        .border_1()
        .border_color(p.border)
        .bg(p.bg_elevated)
        .shadow_lg()
        .text_color(p.text)
}

fn float(at: Point<Pixels>, corner: Anchor, content: impl IntoElement) -> AnyElement {
    let content = anchored()
        .position(at)
        .anchor(corner)
        .snap_to_window_with_margin(px(8.0))
        .child(content);
    deferred(content).with_priority(1).into_any_element()
}

fn choice_row(i: usize, choice: &Choice, on: bool, count: usize, cx: &mut Context<Editor>) -> AnyElement {
    let p = theme(cx).palette;
    let name = if choice.detail.is_empty() {
        choice.label.clone()
    } else {
        SharedString::from(format!("{} {}", choice.label, choice.detail))
    };
    div()
        .id(("editor-choice", i))
        .accessible(Role::ListBoxOption, name)
        .aria_selected(on)
        .aria_position_in_set(i + 1)
        .aria_size_of_set(count)
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(ROW))
        .pl(px(6.0))
        // The scroll bar has its place.
        .pr(px(if count > ROWS { 16.0 } else { 6.0 }))
        .rounded(px(4.0))
        .cursor_pointer()
        .when(on, |d| d.bg(p.surface_hover))
        .when(!on, |d| d.hover(|d| d.bg(p.surface_hover)))
        // Pressed, not clicked: the focus stays in the text.
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                window.prevent_default();
                this.choose(i, cx);
            }),
        )
        .child(Icon::new(choice.icon).size(IconSize::Sm).color(p.text_muted))
        .child(
            div()
                .flex_none()
                .max_w(px(260.0))
                .truncate()
                .font(nexora_ui::fonts::mono())
                .child(choice.label.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_right()
                .text_color(p.text_muted)
                .child(choice.detail.clone()),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexora_editor::Format;
    use nexora_i18n::Text;

    #[gpui::test]
    fn the_list_takes_the_keys_while_it_is_open(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| cx.set_global(nexora_ui::theme::Theme::default()));
        let (view, cx) = cx.add_window_view(|window, cx| Editor::new(Text::data("Code"), window, cx));
        view.update_in(cx, |e, window, cx| {
            e.open("ab.cd e", "txt", false, &Format::default(), cx);
            window.focus(&e.focus, cx);
        });
        let chosen = Rc::new(std::cell::Cell::new(None));
        let seen = chosen.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, e: &EditorEvent, _| {
                if let EditorEvent::Chosen(i) = e {
                    seen.set(Some(*i));
                }
            })
            .detach();
        });
        let rows = || {
            ["one", "two", "three"]
                .map(|label| Choice {
                    label: label.into(),
                    detail: SharedString::default(),
                    icon: IconName::Tag,
                })
                .to_vec()
        };
        let offer = |cx: &mut gpui::VisualTestContext| {
            view.update(cx, |e, cx| e.offer(rows(), Pos::default(), cx));
            cx.run_until_parked();
        };
        offer(cx);
        cx.simulate_keystrokes("up up enter");
        assert_eq!(chosen.get(), Some(1));
        view.read_with(cx, |e, _| {
            assert!(!e.is_offering());
            assert_eq!((e.text().as_str(), e.cursor()), ("ab.cd e", Pos::default()));
        });
        offer(cx);
        cx.simulate_keystrokes("escape");
        assert!(!view.read_with(cx, |e, _| e.is_offering()));
        let word = |col| view.read_with(cx, |e, _| e.word_at(Pos::new(0, col)));
        assert_eq!(word(4), Some(Pos::new(0, 3)..Pos::new(0, 5)));
        assert_eq!(word(2), Some(Pos::new(0, 0)..Pos::new(0, 2)));
    }

    #[gpui::test]
    fn changes_of_a_server_make_one_step(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| cx.set_global(nexora_ui::theme::Theme::default()));
        let (view, cx) = cx.add_window_view(|window, cx| Editor::new(Text::data("Code"), window, cx));
        view.update_in(cx, |e, window, cx| {
            e.open("é😀b\r\nb\r\n", "txt", false, &Format::default(), cx);
            window.focus(&e.focus, cx);
            // UTF-16 units: the emoji counts for two.
            let edits = [
                ((0, 3)..(0, 4), "c".to_string()),
                ((1, 0)..(1, 1), "x\r\ny".to_string()),
            ];
            e.apply_edits(&edits, cx);
            assert_eq!(e.text(), "é😀c\r\nx\r\ny\r\n");
        });
        cx.simulate_keystrokes("ctrl-z");
        assert_eq!(view.read_with(cx, |e, _| e.text()), "é😀b\r\nb\r\n");
    }
}
