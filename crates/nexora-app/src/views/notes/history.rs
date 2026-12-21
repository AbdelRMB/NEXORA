//! The earlier texts of a note: their list, what changed since each, and
//! the return to one.

use std::ops::Range;

use gpui::{
    AnyElement, AppContext, Context, EventEmitter, HighlightStyle, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, StyledText, Task, Window,
    div, prelude::FluentBuilder,
};
use imara_diff::{Algorithm, Diff, InternedInput};
use nexora_i18n::msg;
use nexora_notes::Revision;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::feedback::EmptyState;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use crate::notes::Notes;
use crate::views::git::model::intra_line;
use crate::views::tasks::{detail::failed, run};

/// Lines kept around a change.
const CONTEXT: usize = 2;
/// Most lines drawn: beyond, the rest is told.
const MAX_LINES: usize = 1500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Same,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Line {
    /// Lines that did not change are not shown.
    Gap,
    Text(Kind, SharedString, Vec<Range<usize>>),
}

/// What changed from `old` to `new`, line by line.
fn compare(old: &str, new: &str) -> Vec<Line> {
    let input = InternedInput::new(old, new);
    let mut diff = Diff::compute(Algorithm::Histogram, &input);
    diff.postprocess_lines(&input);
    let (before, after): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let same = |range: Range<usize>, lines: &mut Vec<Line>| {
        for text in after.get(range).unwrap_or_default() {
            lines.push(Line::Text(Kind::Same, SharedString::from(*text), Vec::new()));
        }
    };
    let mut lines = Vec::new();
    // The end of what is already shown, in the new text.
    let mut last: Option<usize> = None;
    for hunk in diff.hunks() {
        let old = hunk.before.start as usize..hunk.before.end as usize;
        let new = hunk.after.start as usize..hunk.after.end as usize;
        let mut shown = last.unwrap_or_default();
        let from = new.start.saturating_sub(CONTEXT).max(shown);
        if last.is_some() {
            let end = (shown + CONTEXT).min(from);
            same(shown..end, &mut lines);
            shown = end;
        }
        if from > shown {
            lines.push(Line::Gap);
        }
        same(from..new.start, &mut lines);
        let (removed, added) = (&before[old], &after[new.clone()]);
        let words: Vec<_> = removed.iter().zip(added).map(|(a, b)| intra_line(a, b)).collect();
        let of = |i: usize, added: bool| {
            words
                .get(i)
                .map_or_default(|(a, b)| if added { b.clone() } else { a.clone() })
        };
        lines.extend(
            removed
                .iter()
                .enumerate()
                .map(|(i, text)| Line::Text(Kind::Removed, SharedString::from(*text), of(i, false))),
        );
        lines.extend(
            added
                .iter()
                .enumerate()
                .map(|(i, text)| Line::Text(Kind::Added, SharedString::from(*text), of(i, true))),
        );
        last = Some(new.end);
    }
    if let Some(shown) = last {
        let end = (shown + CONTEXT).min(after.len());
        same(shown..end, &mut lines);
        if end < after.len() {
            lines.push(Line::Gap);
        }
    }
    lines
}

/// The history closes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Closed;

/// The history of a note.
pub(crate) struct History {
    notes: Notes,
    /// The text of the note now.
    now: String,
    revisions: Option<Vec<Revision>>,
    chosen: usize,
    lines: Vec<Line>,
    task: Option<Task<()>>,
}

impl EventEmitter<Closed> for History {}

impl History {
    /// The history of the note `id`, whose text is `now`.
    pub(crate) fn new(notes: Notes, id: String, now: String, cx: &mut Context<Self>) -> Self {
        let read = notes.clone();
        let task = cx.background_spawn(async move { read.revisions(&id) });
        let task = cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this: &mut Self, cx| {
                match result {
                    Ok(revisions) => this.revisions = Some(revisions),
                    Err(e) => {
                        failed(&e, cx);
                        cx.emit(Closed);
                    }
                }
                this.choose(0, cx);
            });
        });
        Self {
            notes,
            now,
            revisions: None,
            chosen: 0,
            lines: Vec::new(),
            task: Some(task),
        }
    }

    /// Compares a revision with the text of the note.
    fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        self.chosen = index;
        cx.notify();
        let Some(revision) = self.revisions.as_ref().and_then(|r| r.get(index)) else {
            return;
        };
        let (old, new) = (revision.body.clone(), self.now.clone());
        let task = cx.background_spawn(async move { compare(&old, &new) });
        self.task = Some(cx.spawn(async move |this, cx| {
            let lines = task.await;
            let _ = this.update(cx, |this, cx| {
                this.lines = lines;
                cx.notify();
            });
        }));
    }

    fn restore(&self, cx: &mut Context<Self>) {
        let Some(revision) = self.revisions.as_ref().and_then(|r| r.get(self.chosen)) else {
            return;
        };
        let (notes, id) = (self.notes.clone(), revision.id.clone());
        run(move || notes.restore_revision(&id), cx);
        cx.emit(Closed);
    }

    fn line(line: &Line, theme: &Theme) -> AnyElement {
        let p = theme.palette;
        let row = div().w_full().px(px(12.0)).min_h(px(20.0)).whitespace_normal();
        let (kind, text, words) = match line {
            Line::Gap => {
                return row.text_color(p.text_faint).child("⋯").into_any_element();
            }
            Line::Text(kind, text, words) => (*kind, text, words),
        };
        let (color, sign) = match kind {
            Kind::Same => {
                return row
                    .text_color(p.text_muted)
                    .pl(px(28.0))
                    .child(text.clone())
                    .into_any_element();
            }
            Kind::Added => (p.git_added, "+"),
            Kind::Removed => (p.git_deleted, "−"),
        };
        let style = HighlightStyle {
            background_color: Some(color.alpha(0.35).into()),
            ..HighlightStyle::default()
        };
        let words = words.iter().map(|w| (w.clone(), style)).collect::<Vec<_>>();
        row.flex()
            .bg(color.alpha(0.12))
            .child(div().flex_none().w(px(16.0)).text_color(color).child(sign))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(StyledText::new(text.clone()).with_highlights(words)),
            )
            .into_any_element()
    }

    fn list(
        &self,
        revisions: &[Revision],
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = theme.palette;
        let count = revisions.len();
        let locale = Format::of(cx);
        let rows: Vec<_> = revisions
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let on = i == self.chosen;
                let date = SharedString::from(locale.date_time(r.at));
                div()
                    .id(("revision", i))
                    .accessible(Role::ListBoxOption, date.clone())
                    .aria_selected(on)
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(count)
                    .tab_index(0)
                    .flex()
                    .flex_col()
                    .px(px(12.0))
                    .py(px(6.0))
                    .border_b_1()
                    .border_color(p.border)
                    .cursor_pointer()
                    .when(on, |d| d.bg(theme.accent_subtle()))
                    .when(!on, |d| d.hover(|d| d.bg(p.surface_hover)))
                    .child(div().text_color(p.text).child(date))
                    .child(
                        div()
                            .text_size(text_px(text::XS.size))
                            .text_color(p.text_faint)
                            .child(RelativeTime::new(
                                SharedString::from(format!("revision-{i}")),
                                r.at,
                            )),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.choose(i, cx)))
            })
            .collect();
        div()
            .id("revisions")
            .accessible(Role::ListBox, t(&msg!("notes-history"), cx))
            .flex_none()
            .w(px(180.0))
            .h_full()
            .border_l_1()
            .border_color(p.border)
            .overflow_y_scroll()
            .children(rows)
            .scrollbar()
    }
}

impl Render for History {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let p = theme.palette;
        let revisions = self.revisions.clone().unwrap_or_default();
        let some = !revisions.is_empty();
        let bar = div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(p.border)
            .child(div().flex_1().min_w(px(160.0)).text_color(p.text_muted).child(t(
                &if some {
                    msg!("notes-historySince")
                } else {
                    msg!("notes-history")
                },
                cx,
            )))
            .children(some.then(|| {
                Button::new("revision-restore", msg!("notes-historyRestore"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Primary)
                    .on_click(cx.listener(|this, _, _, cx| this.restore(cx)))
            }))
            .child(
                Button::new("history-close", msg!("notes-historyClose"))
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Closed))),
            );
        let content = if some {
            let mut rows: Vec<AnyElement> = self
                .lines
                .iter()
                .take(MAX_LINES)
                .map(|l| Self::line(l, &theme))
                .collect();
            if self.lines.len() > MAX_LINES || self.lines.is_empty() {
                let told = if self.lines.is_empty() {
                    msg!("notes-historySame")
                } else {
                    msg!("notes-historyMore", count = self.lines.len() - MAX_LINES)
                };
                rows.push(
                    div()
                        .p(px(12.0))
                        .text_color(p.text_faint)
                        .child(t(&told, cx))
                        .into_any_element(),
                );
            }
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .id("revision-changes")
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .py(px(8.0))
                        .overflow_y_scroll()
                        .children(rows)
                        .scrollbar(),
                )
                .child(self.list(&revisions, &theme, cx))
                .into_any_element()
        } else if self.revisions.is_some() {
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(
                    EmptyState::new(IconName::History, msg!("notes-historyEmpty"))
                        .description(msg!("notes-historyEmptyDescription")),
                )
                .into_any_element()
        } else {
            div().flex_1().into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .text_size(text_px(text::SM.size))
            .child(bar)
            .child(content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(old: &str, new: &str) -> String {
        let line = |l: Line| match l {
            Line::Gap => "~".to_string(),
            Line::Text(Kind::Same, t, _) => format!(" {t}"),
            Line::Text(Kind::Added, t, _) => format!("+{t}"),
            Line::Text(Kind::Removed, t, _) => format!("-{t}"),
        };
        compare(old, new)
            .into_iter()
            .map(line)
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn changes_are_shown_with_the_lines_around() {
        assert_eq!(told("a\nb", "a\nb"), "");
        assert_eq!(told("", "a"), "+a");
        assert_eq!(told("a\nb\nc", "a\nx\nc"), " a\n-b\n+x\n c");
        let old = "1\n2\n3\n4\n5\n6\n7\n8\n9";
        assert_eq!(told(old, &old.replace('5', "x")), "~\n 3\n 4\n-5\n+x\n 6\n 7\n~");
        // Close changes share the lines between them, once.
        let two = old.replace('3', "x").replace('6', "y");
        assert_eq!(told(old, &two), " 1\n 2\n-3\n+x\n 4\n 5\n-6\n+y\n 7\n 8\n~");
        // Far ones have a gap between them.
        let far = old.replace('1', "x").replace('9', "y");
        assert_eq!(told(old, &far), "-1\n+x\n 2\n 3\n~\n 7\n 8\n-9\n+y");
    }
}
