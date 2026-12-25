//! A file to read: its lines drawn as they are scrolled to, numbered and
//! coloured, with a search. A click selects a line, a double click (or
//! Enter) asks to open the file there.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, Context, EventEmitter, FocusHandle, Focusable, HighlightStyle, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, ListHorizontalSizingBehavior, ParentElement, Render, Role,
    ScrollStrategy, SharedString, StatefulInteractiveElement, Styled, StyledText, Task,
    UniformListScrollHandle, Window, combine_highlights, div, prelude::FluentBuilder, uniform_list,
};
use nexora_i18n::Text;
use nexora_ui::a11y::Accessible;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};

use crate::code::{Token, highlight, split_lines, style_of};
use crate::scroll::Scrollable as _;
use crate::style::{theme, tr};

/// Height of a line.
const ROW: f32 = 20.0;
/// Characters drawn of a line; the rest of a minified file is cut.
const MAX_CHARS: usize = 2000;
/// Most results of a search.
const MAX_FOUND: usize = 10_000;
/// Spaces drawn for a tab.
const TAB: &str = "    ";
/// Lines gone through by Page Up and Page Down.
const PAGE: usize = 30;

/// A line is activated: its number, from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineActivated(pub u32);

/// A place found.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Found {
    line: usize,
    range: Range<usize>,
}

/// The view.
pub struct CodeView {
    label: Text,
    lines: Rc<Vec<SharedString>>,
    tokens: Rc<Vec<Vec<Token>>>,
    /// The longest line, which sets the width.
    widest: usize,
    query: String,
    found: Rc<Vec<Found>>,
    current: usize,
    selected: Option<usize>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    colouring: Option<Task<()>>,
}

impl std::fmt::Debug for CodeView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodeView")
            .field("lines", &self.lines.len())
            .finish_non_exhaustive()
    }
}

impl EventEmitter<LineActivated> for CodeView {}

impl Focusable for CodeView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// `line` as drawn: tabs widened, cut when too long.
fn drawn(line: &str) -> SharedString {
    let cut = line.char_indices().nth(MAX_CHARS).map(|(at, _)| at);
    let shown = &line[..cut.unwrap_or(line.len())];
    let end = if cut.is_some() { "…" } else { "" };
    if shown.contains('\t') || cut.is_some() {
        (shown.replace('\t', TAB) + end).into()
    } else {
        shown.to_string().into()
    }
}

/// The tokens of `line` moved to where [`drawn`] puts them.
fn moved(line: &str, tokens: &[Token]) -> Vec<Token> {
    let cut = line
        .char_indices()
        .nth(MAX_CHARS)
        .map_or(line.len(), |(at, _)| at);
    let place = |at: usize| {
        let at = at.min(cut);
        at + line[..at].matches('\t').count() * (TAB.len() - 1)
    };
    tokens
        .iter()
        .map(|(range, kind)| (place(range.start)..place(range.end), *kind))
        .filter(|(range, _)| !range.is_empty())
        .collect()
}

/// Where `needle` (lower case) is in `line`, case ignored.
fn places(line: &str, needle: &str) -> Vec<Range<usize>> {
    if line.is_ascii() && needle.is_ascii() {
        return line
            .to_ascii_lowercase()
            .match_indices(needle)
            .map(|(at, found)| at..at + found.len())
            .collect();
    }
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let needle: Vec<char> = needle.chars().collect();
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let mut out = Vec::new();
    let mut i = 0;
    while i + needle.len() <= chars.len() {
        if chars[i..i + needle.len()]
            .iter()
            .zip(&needle)
            .all(|((_, c), n)| lower(*c) == *n)
        {
            let end = chars.get(i + needle.len()).map_or(line.len(), |(at, _)| *at);
            out.push(chars[i].0..end);
            i += needle.len();
        } else {
            i += 1;
        }
    }
    out
}

impl CodeView {
    /// An empty view named `label`.
    pub fn new(label: impl Into<Text>, cx: &mut Context<Self>) -> Self {
        Self {
            label: label.into(),
            lines: Rc::default(),
            tokens: Rc::default(),
            widest: 0,
            query: String::new(),
            found: Rc::default(),
            current: 0,
            selected: None,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            colouring: None,
        }
    }

    /// Shows `text`, in `language` (a name or a file extension). `fresh`:
    /// another file, read from its start.
    pub fn set_text(&mut self, text: &str, language: &str, fresh: bool, cx: &mut Context<Self>) {
        let lines: Vec<SharedString> = split_lines(text).into_iter().map(drawn).collect();
        self.widest = lines
            .iter()
            .enumerate()
            .max_by_key(|(_, l)| l.chars().count())
            .map_or(0, |(i, _)| i);
        if fresh {
            self.selected = None;
            self.tokens = Rc::default();
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        self.selected = self.selected.filter(|s| *s < lines.len());
        self.lines = Rc::new(lines);
        self.search(cx);
        let (text, language) = (text.to_string(), language.to_string());
        let running = cx.background_spawn(async move {
            let tokens = highlight(&text, &language)?;
            let lines = split_lines(&text);
            Some(
                lines
                    .iter()
                    .zip(tokens)
                    .map(|(l, t)| moved(l, &t))
                    .collect::<Vec<_>>(),
            )
        });
        self.colouring = Some(cx.spawn(async move |this, cx| {
            let tokens = running.await;
            let _ = this.update(cx, |this, cx| {
                this.tokens = Rc::new(tokens.unwrap_or_default());
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// The number of lines.
    #[must_use]
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// The line selected, from 1.
    #[must_use]
    pub fn selected_line(&self) -> Option<u32> {
        self.selected.and_then(|i| u32::try_from(i + 1).ok())
    }

    /// Whether the colours are ready (tests).
    #[must_use]
    pub fn is_coloured(&self) -> bool {
        !self.tokens.is_empty()
    }

    /// Looks for `query` (empty: nothing) and goes to the first place.
    pub fn find(&mut self, query: &str, cx: &mut Context<Self>) {
        self.query = query.to_lowercase();
        self.current = 0;
        self.search(cx);
        self.reveal();
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        let mut found = Vec::new();
        if !self.query.is_empty() {
            'lines: for (line, text) in self.lines.iter().enumerate() {
                for range in places(text, &self.query) {
                    if found.len() == MAX_FOUND {
                        break 'lines;
                    }
                    found.push(Found { line, range });
                }
            }
        }
        self.current = self.current.min(found.len().saturating_sub(1));
        self.found = Rc::new(found);
        cx.notify();
    }

    /// The place shown (from 1) and how many there are.
    #[must_use]
    pub fn results(&self) -> (usize, usize) {
        let count = self.found.len();
        (if count == 0 { 0 } else { self.current + 1 }, count)
    }

    /// Goes to the next place found (`1`) or the previous one (`-1`), in a
    /// loop.
    pub fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.found.len();
        if count > 0 {
            self.current = (self.current + count).saturating_add_signed(by) % count;
            self.reveal();
            cx.notify();
        }
    }

    fn reveal(&self) {
        if let Some(found) = self.found.get(self.current) {
            self.scroll.scroll_to_item(found.line, ScrollStrategy::Center);
        }
    }

    /// Goes to the last line.
    pub fn show_end(&self) {
        if let Some(last) = self.lines.len().checked_sub(1) {
            self.scroll.scroll_to_item(last, ScrollStrategy::Bottom);
        }
    }

    fn select(&mut self, line: usize, cx: &mut Context<Self>) {
        self.selected = Some(line);
        cx.notify();
    }

    fn activate(&self, cx: &mut Context<Self>) {
        if let Some(line) = self.selected_line() {
            cx.emit(LineActivated(line));
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(last) = self.lines.len().checked_sub(1) else {
            return;
        };
        let at = self.selected;
        let m = event.keystroke.modifiers;
        if m.control || m.alt || m.platform {
            return;
        }
        let to = match event.keystroke.key.as_str() {
            "down" => at.map_or(0, |i| i + 1),
            "up" => at.map_or(0, |i| i.saturating_sub(1)),
            "pagedown" => at.map_or(PAGE, |i| i + PAGE),
            "pageup" => at.map_or(0, |i| i.saturating_sub(PAGE)),
            "home" => 0,
            "end" => last,
            "enter" => {
                self.activate(cx);
                cx.stop_propagation();
                return;
            }
            _ => return,
        }
        .min(last);
        self.select(to, cx);
        self.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
        cx.stop_propagation();
    }

    fn row(&self, i: usize, gutter: f32, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let p = theme.palette;
        let mut styles: Vec<(Range<usize>, HighlightStyle)> = self.tokens.get(i).map_or_default(|tokens| {
            tokens
                .iter()
                .map(|(r, k)| (r.clone(), style_of(*k, theme)))
                .collect()
        });
        let line = &self.lines[i];
        // Colours of a text that has just changed.
        styles.retain(|(r, _)| line.get(r.clone()).is_some());
        let first = self.found.partition_point(|f| f.line < i);
        let marks: Vec<_> = self.found[first..]
            .iter()
            .enumerate()
            .take_while(|(_, f)| f.line == i)
            .map(|(k, f)| {
                let opacity = if first + k == self.current { 0.6 } else { 0.25 };
                let style = HighlightStyle {
                    background_color: Some(Hsla::from(theme.accent.color).opacity(opacity)),
                    ..HighlightStyle::default()
                };
                (f.range.clone(), style)
            })
            .collect();
        if !marks.is_empty() {
            styles = combine_highlights(styles, marks).collect();
        }
        div()
            .id(i)
            .flex()
            .items_center()
            .h(px(ROW))
            .min_w_full()
            .pr(px(16.0))
            .whitespace_nowrap()
            .when(self.selected == Some(i), |d| d.bg(theme.accent_subtle()))
            .on_click(cx.listener(move |this, e: &gpui::ClickEvent, _, cx| {
                this.select(i, cx);
                if e.click_count() >= 2 {
                    this.activate(cx);
                }
            }))
            .child(
                div()
                    .flex_none()
                    .w(px(gutter))
                    .pr(px(12.0))
                    .text_right()
                    .text_color(p.text_faint)
                    .child((i + 1).to_string()),
            )
            .child(StyledText::new(line.clone()).with_highlights(styles))
            .into_any_element()
    }
}

impl Render for CodeView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let label = tr(&self.label, cx);
        #[allow(clippy::cast_precision_loss, reason = "a few digits")]
        let gutter = self.lines.len().to_string().len() as f32 * 8.0 + 20.0;
        div()
            .id("code-view")
            .accessible(Role::Document, label)
            .track_focus(&self.focus)
            .tab_index(0)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .font(nexora_ui::fonts::mono())
            .text_size(text_px(text::XS.size))
            .text_color(theme(cx).palette.text)
            .child(
                uniform_list(
                    "code-view-lines",
                    self.lines.len(),
                    cx.processor(move |this, range: Range<usize>, _, cx| {
                        let theme = theme(cx);
                        range.map(|i| this.row(i, gutter, &theme, cx)).collect::<Vec<_>>()
                    }),
                )
                .with_width_from_item(Some(self.widest))
                .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
                .size_full()
                .scrollbar_for(&self.scroll),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::code::TokenKind;

    #[test]
    fn lines_are_drawn_with_wide_tabs_and_an_end() {
        assert_eq!(drawn("\ta\tb").as_ref(), "    a    b");
        let long = drawn(&"é".repeat(MAX_CHARS + 10));
        assert!(long.chars().count() == MAX_CHARS + 1 && long.ends_with('…'));
        let tokens = [(0..1, TokenKind::Comment), (1..3, TokenKind::String)];
        assert_eq!(
            moved("\ta\tb", &tokens),
            [(0..4, TokenKind::Comment), (4..9, TokenKind::String)]
        );
        let far = [(MAX_CHARS + 1..MAX_CHARS + 5, TokenKind::String)];
        assert_eq!(moved(&"a".repeat(MAX_CHARS + 10), &far).len(), 0);
    }

    #[test]
    fn a_search_ignores_case_and_accented_text_works() {
        assert_eq!(places("Foo foo", "foo"), [0..3, 4..7]);
        assert_eq!(places("Été, été", "été"), [0..5, 7..12]);
        assert_eq!(places("aaaa", "aa"), [0..2, 2..4]);
        assert_eq!(places("a", "abc"), [0..0; 0]);
    }

    #[gpui::test]
    fn a_file_is_searched_line_by_line(cx: &mut TestAppContext) {
        let view = cx.new(|cx| CodeView::new(Text::data("File"), cx));
        view.update(cx, |v, cx| {
            v.set_text("fn a() {}\nlet b = a;\n", "rs", true, cx);
            assert_eq!((v.line_count(), v.results()), (2, (0, 0)));
            v.find("A", cx);
            assert_eq!(v.results(), (1, 2));
            v.step(-1, cx);
            assert_eq!(v.results(), (2, 2));
            v.step(1, cx);
            assert_eq!(v.results(), (1, 2));
            // The file changed on the disk: the search goes on.
            v.set_text("nothing", "rs", false, cx);
            assert_eq!(v.results(), (0, 0));
            v.find("", cx);
            assert_eq!(v.results(), (0, 0));
        });
        cx.run_until_parked();
        assert!(view.read_with(cx, |v, _| v.is_coloured()));
    }
}
