//! The log of a job: coloured lines, the text found highlighted, long
//! lines reached by scrolling sideways.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, ClipboardItem, Context, Entity, FontWeight, HighlightStyle, Hsla,
    InteractiveElement, IntoElement, ListHorizontalSizingBehavior, ParentElement, Render, ScrollStrategy,
    Styled, StyledText, Subscription, UniformListScrollHandle, Window, div, prelude::FluentBuilder,
    uniform_list,
};
use nexora_github::{LogKind, LogLine};
use nexora_i18n::msg;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::feedback::{EmptyState, ErrorState, Spinner};
use nexora_widgets::input::SearchInput;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{ButtonSize, ButtonVariant, IconButton, IconName};

use crate::github::{GitHubService, LogView};
use crate::views::github::conversation::{Loading, faint_line};

/// Height of a line.
const ROW: f32 = 20.0;

/// The log of a job.
pub struct JobLogView {
    log: Loading<Rc<LogView>>,
    /// Its longest line, which sets the width of the list.
    widest: usize,
    search: Entity<SearchInput>,
    /// Lines with the text searched, and the one shown.
    found: Rc<Vec<usize>>,
    current: usize,
    scroll: UniformListScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for JobLogView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JobLogView").finish_non_exhaustive()
    }
}

/// The lines whose text has `query` (case ignored).
fn find(lines: &[LogLine], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.text.to_lowercase().contains(&query))
        .map(|(i, _)| i)
        .collect()
}

/// The line to show first: the first error, else the last line.
fn start_at(lines: &[LogLine]) -> usize {
    lines
        .iter()
        .position(|l| l.kind == LogKind::Error)
        .unwrap_or_else(|| lines.len().saturating_sub(1))
}

impl JobLogView {
    /// Reads the log of `job`.
    pub fn new(
        github: GitHubService,
        project: String,
        job: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| {
            SearchInput::new(
                msg!("github-actions-log-search"),
                msg!("github-actions-log-search"),
                window,
                cx,
            )
        });
        let subscriptions = vec![
            cx.subscribe(&search, |this: &mut Self, _, e: &Changed, cx| {
                this.look_for(&e.0, cx);
            }),
            cx.subscribe(&search, |this: &mut Self, _, _: &Submitted, cx| this.step(1, cx)),
        ];
        let task = cx.background_spawn(async move { github.job_log(&project, job) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(log) => {
                        this.widest = log
                            .lines
                            .iter()
                            .enumerate()
                            .max_by_key(|(_, l)| l.text.chars().count())
                            .map_or(0, |(i, _)| i);
                        this.scroll
                            .scroll_to_item(start_at(&log.lines), ScrollStrategy::Center);
                        this.log = Loading::Ready(Rc::new(log));
                        let query = this.search.read(cx).text(cx).to_string();
                        this.look_for(&query, cx);
                    }
                    Err(e) => this.log = Loading::Failed(e),
                }
                cx.notify();
            });
        })
        .detach();
        Self {
            log: Loading::Busy,
            widest: 0,
            search,
            found: Rc::default(),
            current: 0,
            scroll: UniformListScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    fn look_for(&mut self, query: &str, cx: &mut Context<Self>) {
        let Loading::Ready(log) = &self.log else {
            return;
        };
        self.found = Rc::new(find(&log.lines, query));
        self.current = 0;
        self.reveal();
        cx.notify();
    }

    fn reveal(&self) {
        if let Some(line) = self.found.get(self.current) {
            self.scroll.scroll_to_item(*line, ScrollStrategy::Center);
        }
    }

    /// Goes to the next line found (`1`), or the previous (`-1`), in a loop.
    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.found.len();
        if count > 0 {
            self.current = (self.current + count).saturating_add_signed(by) % count;
            self.reveal();
            cx.notify();
        }
    }

    fn copy(&self, cx: &mut Context<Self>) {
        let Loading::Ready(log) = &self.log else {
            return;
        };
        let text = log
            .lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        Toasts::success(msg!("github-actions-log-copied"), ToastOptions::default(), cx);
    }

    fn toolbar(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let searching = !self.search.read(cx).text(cx).trim().is_empty();
        let count = self.found.len();
        let shown = if count == 0 { 0 } else { self.current + 1 };
        let button = |id: &'static str, icon, label| {
            IconButton::new(id, icon, label)
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .px(px(12.0))
            .py(px(8.0))
            .child(div().flex_1().min_w_0().child(self.search.clone()))
            .when(searching, |d| {
                d.child(
                    div()
                        .px(px(4.0))
                        .text_size(text_px(text::SM.size))
                        .text_color(theme.palette.text_muted)
                        .child(format!("{shown}/{count}")),
                )
                .child(
                    button(
                        "github-log-previous",
                        IconName::ChevronUp,
                        msg!("github-actions-log-previous"),
                    )
                    .disabled(count == 0)
                    .on_click(cx.listener(|this, _, _, cx| this.step(-1, cx))),
                )
                .child(
                    button(
                        "github-log-next",
                        IconName::ChevronDown,
                        msg!("github-actions-log-next"),
                    )
                    .disabled(count == 0)
                    .on_click(cx.listener(|this, _, _, cx| this.step(1, cx))),
                )
            })
            .child(
                button("github-log-copy", IconName::Copy, msg!("github-actions-log-copy"))
                    .disabled(!matches!(self.log, Loading::Ready(_)))
                    .on_click(cx.listener(|this, _, _, cx| this.copy(cx))),
            )
            .into_any_element()
    }

    fn lines(&self, log: &Rc<LogView>, theme: &Theme) -> AnyElement {
        let (log, found, theme) = (log.clone(), self.found.clone(), theme.clone());
        let current = self.found.get(self.current).copied();
        let count = log.lines.len();
        #[allow(clippy::cast_precision_loss, reason = "a few digits")]
        let gutter = count.to_string().len() as f32 * 8.0 + 20.0;
        uniform_list(
            "github-log-lines",
            count,
            move |range, _: &mut Window, _: &mut App| {
                range
                    .map(|i| {
                        let mark = if current == Some(i) {
                            Mark::Current
                        } else if found.binary_search(&i).is_ok() {
                            Mark::Found
                        } else {
                            Mark::None
                        };
                        line(i, &log.lines[i], mark, gutter, &theme)
                    })
                    .collect::<Vec<_>>()
            },
        )
        .with_width_from_item(Some(self.widest))
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .font(nexora_ui::fonts::mono())
        .text_size(text_px(text::XS.size))
        .size_full()
        .scrollbar_for(&self.scroll)
        .into_any_element()
    }
}

/// How a line stands in a search.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    None,
    Found,
    Current,
}

fn line(i: usize, l: &LogLine, mark: Mark, gutter: f32, theme: &Theme) -> AnyElement {
    let p = &theme.palette;
    let (color, bold): (Hsla, bool) = match l.kind {
        LogKind::Plain => (p.text.into(), false),
        LogKind::Group => (p.text.into(), true),
        LogKind::Command | LogKind::Notice => (p.ansi[4].into(), false),
        LogKind::Error => (p.danger.into(), false),
        LogKind::Warning => (p.warning.into(), false),
        LogKind::Debug => (p.text_muted.into(), false),
    };
    let styles: Vec<(Range<usize>, HighlightStyle)> = l
        .styles
        .iter()
        .map(|(range, style)| {
            let look = HighlightStyle {
                color: style.color.map(|c| p.ansi[usize::from(c)].into()),
                font_weight: style.bold.then_some(FontWeight::BOLD),
                ..HighlightStyle::default()
            };
            (range.clone(), look)
        })
        .collect();
    div()
        .flex()
        .items_center()
        .h(px(ROW))
        .min_w_full()
        .pr(px(16.0))
        .whitespace_nowrap()
        .text_color(color)
        .when(bold, |d| d.font_weight(FontWeight::BOLD))
        .when(mark == Mark::Found, |d| d.bg(p.surface_hover))
        .when(mark == Mark::Current, |d| {
            d.bg(Hsla::from(theme.accent.color).opacity(0.35))
        })
        .child(
            div()
                .flex_none()
                .w(px(gutter))
                .pr(px(12.0))
                .text_right()
                .font_weight(FontWeight::NORMAL)
                .text_color(p.text_faint)
                .child((i + 1).to_string()),
        )
        .child(StyledText::new(l.text.clone()).with_highlights(styles))
        .into_any_element()
}

impl Render for JobLogView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let empty = |title| {
            div()
                .p(px(16.0))
                .child(EmptyState::new(IconName::SquareTerminal, title))
                .into_any_element()
        };
        let body = match &self.log {
            Loading::Idle | Loading::Busy => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loading::Failed(e) if e.code() == nexora_core::ErrorCode::GitHubNotFound => {
                if e.params().contains_key("gone") {
                    empty(msg!("github-actions-log-gone"))
                } else {
                    empty(msg!("github-actions-log-notReady"))
                }
            }
            Loading::Failed(e) => ErrorState::new("github-log-error", e).into_any_element(),
            Loading::Ready(log) if log.lines.is_empty() => empty(msg!("github-actions-log-empty")),
            Loading::Ready(log) => {
                let note = match (log.start_missing, log.end_missing) {
                    (_, true) => Some(msg!("github-actions-log-endMissing")),
                    (true, false) => Some(msg!("github-actions-log-startMissing")),
                    (false, false) => None,
                };
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .children(note.map(|n| {
                        div()
                            .px(px(12.0))
                            .pb(px(8.0))
                            .child(faint_line(t(&n, cx), &theme))
                    }))
                    .child(div().flex_1().min_h_0().child(self.lines(log, &theme)))
                    .into_any_element()
            }
        };
        div()
            .id("github-log")
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(self.toolbar(&theme, cx))
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(kind: LogKind, text: &str) -> LogLine {
        LogLine {
            kind,
            text: text.into(),
            ..LogLine::default()
        }
    }

    #[test]
    fn a_log_opens_on_its_first_error_and_is_searched() {
        let mut lines = vec![
            line(LogKind::Plain, "Compiling"),
            line(LogKind::Error, "Build FAILED"),
            line(LogKind::Plain, "failed"),
        ];
        assert_eq!(start_at(&lines), 1);
        assert_eq!(find(&lines, " failed "), [1, 2]);
        assert_eq!(find(&lines, "  "), [0; 0]);
        lines.remove(1);
        assert_eq!(start_at(&lines), 1);
        assert_eq!(start_at(&[]), 0);
    }
}
