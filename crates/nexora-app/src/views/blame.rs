//! The lines of a file beside the commits that last changed them, for a
//! file of GitHub and one of this computer.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, uniform_list,
};
use nexora_i18n::msg;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::scroll::Scrollable as _;

/// Height of a line.
const ROW: f32 = 20.0;
/// Characters drawn of a line.
const MAX_CHARS: usize = 500;

/// Lines last changed by the same commit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Origin {
    /// First line, from 1.
    pub start: u32,
    /// The commit; empty for lines not committed yet.
    pub commit: String,
    /// First line of its message.
    pub title: SharedString,
    /// Its author.
    pub author: SharedString,
    /// When it was written, Unix milliseconds.
    pub at: i64,
}

impl From<nexora_github::BlameRange> for Origin {
    fn from(r: nexora_github::BlameRange) -> Self {
        Self {
            start: r.start,
            commit: r.sha,
            title: r.title.into(),
            author: r.author.into(),
            at: r.at,
        }
    }
}

impl From<nexora_git::BlameRange> for Origin {
    fn from(r: nexora_git::BlameRange) -> Self {
        Self {
            start: r.start,
            commit: r.hash,
            title: r.subject.into(),
            author: r.author.into(),
            at: r.author_time.saturating_mul(1000),
        }
    }
}

/// A line: the origin that starts at it, if any, and its text.
struct Line {
    starts: Option<usize>,
    text: SharedString,
}

/// The blame of a file, ready to draw.
pub(super) struct Blame {
    origins: Vec<Origin>,
    lines: Vec<Line>,
}

impl Blame {
    /// Puts each origin at its first line of `text`; they are sorted.
    pub(super) fn new(text: &str, origins: Vec<Origin>) -> Self {
        let mut next = origins.iter().enumerate().peekable();
        let lines = text
            .lines()
            .enumerate()
            .map(|(i, line)| {
                let number = u32::try_from(i + 1).unwrap_or(u32::MAX);
                Line {
                    starts: next.next_if(|(_, o)| o.start <= number).map(|(at, _)| at),
                    text: line
                        .chars()
                        .take(MAX_CHARS)
                        .collect::<String>()
                        .replace('\t', "    ")
                        .into(),
                }
            })
            .collect();
        Self { origins, lines }
    }

    /// The lines; `open` shows the commit clicked.
    pub(super) fn render(
        self: &Rc<Self>,
        id: &'static str,
        open: impl Fn(&str, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let (blame, open) = (self.clone(), Rc::new(open));
        uniform_list(id, self.lines.len(), move |range: Range<usize>, _, cx| {
            let theme = cx.global::<Theme>().clone();
            range
                .map(|i| blame.row(i, id, &open, &theme, cx))
                .collect::<Vec<_>>()
        })
        .flex_1()
        .min_h_0()
        .size_full()
        .scrollbar()
        .into_any_element()
    }

    fn row<F: Fn(&str, &mut Window, &mut App) + 'static>(
        &self,
        i: usize,
        id: &'static str,
        open: &Rc<F>,
        theme: &Theme,
        cx: &App,
    ) -> AnyElement {
        let p = theme.palette;
        let line = &self.lines[i];
        let origin = line.starts.map(|at| &self.origins[at]);
        let who = div()
            .id((id, i))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .w(px(320.0))
            .px(px(8.0))
            .border_r_1()
            .border_color(p.border)
            .font(nexora_ui::fonts::sans())
            .text_size(text_px(text::XS.size))
            .text_color(p.text_muted)
            .when_some(origin, |d, o| {
                if o.commit.is_empty() {
                    return d
                        .text_color(p.text_faint)
                        .child(t(&msg!("files-blame-uncommitted"), cx));
                }
                let (commit, open) = (o.commit.clone(), open.clone());
                d.accessible(Role::Button, o.title.clone())
                    .cursor_pointer()
                    .hover(|s| s.bg(p.surface_hover))
                    .child(div().flex_1().min_w_0().truncate().child(o.title.clone()))
                    .child(div().max_w(px(90.0)).truncate().child(o.author.clone()))
                    .child(RelativeTime::new(
                        SharedString::from(format!("{id}-at-{i}")),
                        o.at,
                    ))
                    .on_click(move |_, window, cx| open(&commit, window, cx))
            });
        div()
            .flex()
            .h(px(ROW))
            .when(origin.is_some() && i > 0, |d| {
                d.border_t_1().border_color(p.border)
            })
            .font(nexora_ui::fonts::mono())
            .text_size(text_px(text::SM.size))
            .whitespace_nowrap()
            .child(who)
            .child(
                div()
                    .flex_none()
                    .w(px(52.0))
                    .pr(px(10.0))
                    .text_right()
                    .text_color(p.text_faint)
                    .child((i + 1).to_string()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(line.text.clone()),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_origin_is_put_at_its_first_line() {
        let origin = |start| Origin {
            start,
            ..Origin::default()
        };
        let blame = Blame::new("a\n\tb\nc", vec![origin(1), origin(3)]);
        let starts: Vec<_> = blame.lines.iter().map(|l| l.starts).collect();
        assert_eq!(starts, [Some(0), None, Some(1)]);
        assert_eq!(blame.lines[1].text, "    b");
    }
}
