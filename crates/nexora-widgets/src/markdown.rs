//! Markdown (a README, a GitHub description) drawn with native elements.
//! Sanitised by construction: raw HTML is dropped, images show their
//! alternative text, and only `http`, `https` and `mailto` links are
//! followed, by the caller.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, FontStyle, FontWeight, HighlightStyle, Hsla,
    InteractiveElement as _, InteractiveText, IntoElement, ParentElement, Pixels, Render, ScrollHandle,
    SharedString, StrikethroughStyle, Styled, StyledText, UnderlineStyle, Window, div,
    prelude::FluentBuilder,
};
use nexora_ui::scale::px;
use nexora_ui::theme::{Theme, text};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd};

use crate::code::CodeBlock;
use crate::style::{text_size, theme};

/// A style of a piece of inline text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InlineStyle {
    /// `**bold**`.
    Strong,
    /// `*italic*`.
    Emphasis,
    /// `~~struck~~`.
    Strike,
    /// `` `code` ``.
    Code,
    /// A link.
    Link,
}

/// A run of text with its styles and links.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inline {
    /// The text.
    pub text: String,
    /// Styled byte ranges.
    pub styles: Vec<(Range<usize>, InlineStyle)>,
    /// Link byte ranges and their (safe) targets.
    pub links: Vec<(Range<usize>, String)>,
    /// Checkboxes: their byte range, and where they are in the source.
    pub tasks: Vec<(Range<usize>, usize)>,
}

/// What the target of a link between notes starts with. No other link of a
/// document can: it is not a safe one.
pub const NOTE_LINK: &str = "note:";

/// A block of a document.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    /// A heading, level 1 to 6.
    Heading(u8, Inline),
    /// A paragraph.
    Paragraph(Inline),
    /// Code, with its language.
    Code(String, String),
    /// A quotation.
    Quote(Vec<Block>),
    /// A list: the first number when ordered, and its items.
    List(Option<u64>, Vec<Vec<Block>>),
    /// A horizontal rule.
    Rule,
    /// A table: header cells and rows.
    Table(Vec<Inline>, Vec<Vec<Inline>>),
}

/// Whether a link target may be opened.
#[must_use]
pub fn safe_link(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")
}

/// Which links are followed besides the safe ones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Links {
    /// None.
    #[default]
    Safe,
    /// Between notes: `[[Title]]`, `[[Title|text]]`.
    Notes,
    /// Between the pages of a wiki of GitHub: `[[Page]]`, `[[text|Page]]`
    /// and `[text](Page)`.
    Wiki,
}

/// The page of a wiki that `url` leads to, when it is relative.
fn wiki_page(url: &str) -> Option<String> {
    let url = url.trim().split('#').next().unwrap_or_default();
    let elsewhere = url.is_empty() || url.starts_with(['/', '\\', '?']) || url.contains(':');
    (!elsewhere).then(|| unescaped(url))
}

/// `text` with its `%XX` read; as it is when that is not UTF-8.
fn unescaped(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        let code = (first == b'%')
            .then(|| after.get(..2))
            .flatten()
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        bytes.push(code.unwrap_or(first));
        rest = if code.is_some() { &after[2..] } else { after };
    }
    String::from_utf8(bytes).unwrap_or_else(|_| text.to_string())
}

/// Where inline text is being collected.
#[derive(Debug, Default)]
struct Builder {
    /// Open containers: blocks collected inside each.
    stack: Vec<(Container, Vec<Block>)>,
    inline: Option<Inline>,
    open_styles: Vec<(usize, InlineStyle)>,
    link: Option<(usize, Option<String>)>,
    /// The text of a link of a wiki written `[[text|page]]`.
    label: Option<String>,
    links: Links,
    code: Option<(String, String)>,
    table: Option<TableBuild>,
    image_depth: usize,
}

/// A table being read.
#[derive(Debug, Default)]
struct TableBuild {
    head: Vec<Inline>,
    rows: Vec<Vec<Inline>>,
    row: Vec<Inline>,
}

#[derive(Debug)]
enum Container {
    Root,
    Quote,
    List(Option<u64>, Vec<Vec<Block>>),
    Item,
}

impl Builder {
    fn push_block(&mut self, block: Block) {
        if let Some((_, blocks)) = self.stack.last_mut() {
            blocks.push(block);
        }
    }

    fn inline(&mut self) -> &mut Inline {
        self.inline.get_or_insert_with(Inline::default)
    }

    fn text(&mut self, text: &str) {
        self.inline().text.push_str(text);
    }

    /// Ends a run of inline text (a paragraph, or loose text in an item).
    fn flush(&mut self) -> Option<Inline> {
        let inline = self.inline.take()?;
        self.open_styles.clear();
        (!inline.text.trim().is_empty()).then_some(inline)
    }

    fn close_paragraph(&mut self) {
        if let Some(inline) = self.flush() {
            self.push_block(Block::Paragraph(inline));
        }
    }

    fn start_style(&mut self, style: InlineStyle) {
        let at = self.inline().text.len();
        self.open_styles.push((at, style));
    }

    fn end_style(&mut self, style: InlineStyle) {
        if let Some(pos) = self.open_styles.iter().rposition(|(_, s)| *s == style) {
            let (start, _) = self.open_styles.remove(pos);
            let end = self.inline().text.len();
            if end > start {
                self.inline().styles.push((start..end, style));
            }
        }
    }
}

/// Parses Markdown into blocks.
#[must_use]
pub fn parse(markdown: &str) -> Vec<Block> {
    parse_with(markdown, false)
}

/// [`parse`], with the links between notes (`[[Title]]`) when `notes`:
/// their target is the title after [`NOTE_LINK`].
#[must_use]
pub fn parse_with(markdown: &str, notes: bool) -> Vec<Block> {
    parse_linked(markdown, if notes { Links::Notes } else { Links::Safe })
}

/// [`parse`] of a page of a wiki of GitHub: the links to its other pages have
/// their name after [`NOTE_LINK`].
#[must_use]
pub fn parse_wiki(markdown: &str) -> Vec<Block> {
    parse_linked(markdown, Links::Wiki)
}

fn parse_linked(markdown: &str, links: Links) -> Vec<Block> {
    let mut options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    if links != Links::Safe {
        options |= Options::ENABLE_WIKILINKS;
    }
    let mut b = Builder {
        stack: vec![(Container::Root, Vec::new())],
        links,
        ..Builder::default()
    };
    for (event, at) in Parser::new_ext(markdown, options).into_offset_iter() {
        match event {
            // Raw HTML is never drawn, nor its text.
            Event::Html(_) | Event::InlineHtml(_) | Event::FootnoteReference(_) => {}
            Event::Start(tag) => start(&mut b, tag),
            Event::End(tag) => end(&mut b, tag),
            Event::Text(text) => {
                if let Some((_, code)) = &mut b.code {
                    code.push_str(&text);
                } else {
                    b.text(&text);
                }
            }
            Event::Code(code) => {
                b.start_style(InlineStyle::Code);
                b.text(&code);
                b.end_style(InlineStyle::Code);
            }
            Event::SoftBreak => b.text(" "),
            Event::HardBreak => b.text("\n"),
            Event::Rule => {
                b.close_paragraph();
                b.push_block(Block::Rule);
            }
            Event::TaskListMarker(done) => {
                let inline = b.inline();
                let start = inline.text.len();
                inline.text.push_str(if done { "☑ " } else { "☐ " });
                inline.tasks.push((start..start + "☐".len(), at.start));
            }
            Event::InlineMath(m) | Event::DisplayMath(m) => b.text(&m),
        }
    }
    b.close_paragraph();
    b.stack.pop().map_or_default(|(_, blocks)| blocks)
}

fn start(b: &mut Builder, tag: Tag<'_>) {
    match tag {
        Tag::Paragraph | Tag::Heading { .. } => b.close_paragraph(),
        Tag::BlockQuote(_) => {
            b.close_paragraph();
            b.stack.push((Container::Quote, Vec::new()));
        }
        Tag::List(first) => {
            b.close_paragraph();
            b.stack.push((Container::List(first, Vec::new()), Vec::new()));
        }
        Tag::Item => b.stack.push((Container::Item, Vec::new())),
        Tag::CodeBlock(kind) => {
            b.close_paragraph();
            let language = match kind {
                CodeBlockKind::Fenced(info) => {
                    info.split([' ', ',', '{']).next().unwrap_or_default().to_string()
                }
                CodeBlockKind::Indented => String::new(),
            };
            b.code = Some((language, String::new()));
        }
        Tag::Emphasis => b.start_style(InlineStyle::Emphasis),
        Tag::Strong => b.start_style(InlineStyle::Strong),
        Tag::Strikethrough => b.start_style(InlineStyle::Strike),
        Tag::Link {
            link_type: LinkType::WikiLink { has_pothole },
            dest_url,
            ..
        } => {
            let at = b.inline().text.len();
            if has_pothole && b.links == Links::Wiki {
                b.label = Some(dest_url.trim().to_string());
            }
            b.link = Some((at, Some(format!("{NOTE_LINK}{}", dest_url.trim()))));
        }
        Tag::Link { dest_url, .. } => {
            let at = b.inline().text.len();
            let mut target = safe_link(&dest_url).then(|| dest_url.trim().to_string());
            if b.links == Links::Wiki && target.is_none() {
                target = wiki_page(&dest_url).map(|page| format!("{NOTE_LINK}{page}"));
            }
            b.link = Some((at, target));
        }
        Tag::Image { .. } => b.image_depth += 1,
        Tag::Table(_) => {
            b.close_paragraph();
            b.table = Some(TableBuild::default());
        }
        Tag::TableRow => {
            if let Some(t) = &mut b.table {
                t.row.clear();
            }
        }
        _ => {}
    }
}

fn end(b: &mut Builder, tag: TagEnd) {
    match tag {
        TagEnd::Paragraph => b.close_paragraph(),
        TagEnd::Heading(level) => {
            let level = match level {
                HeadingLevel::H1 => 1,
                HeadingLevel::H2 => 2,
                HeadingLevel::H3 => 3,
                HeadingLevel::H4 => 4,
                HeadingLevel::H5 => 5,
                HeadingLevel::H6 => 6,
            };
            if let Some(inline) = b.flush() {
                b.push_block(Block::Heading(level, inline));
            }
        }
        TagEnd::BlockQuote(_) => {
            b.close_paragraph();
            if let Some((_, blocks)) = b.stack.pop() {
                b.push_block(Block::Quote(blocks));
            }
        }
        TagEnd::Item => {
            b.close_paragraph();
            if let Some((_, blocks)) = b.stack.pop()
                && let Some((Container::List(_, items), _)) = b.stack.last_mut()
            {
                items.push(blocks);
            }
        }
        TagEnd::List(_) => {
            if let Some((Container::List(first, items), _)) = b.stack.pop() {
                b.push_block(Block::List(first, items));
            }
        }
        TagEnd::CodeBlock => {
            if let Some((language, code)) = b.code.take() {
                b.push_block(Block::Code(language, code));
            }
        }
        TagEnd::Emphasis => b.end_style(InlineStyle::Emphasis),
        TagEnd::Strong => b.end_style(InlineStyle::Strong),
        TagEnd::Strikethrough => b.end_style(InlineStyle::Strike),
        TagEnd::Link => {
            if let Some((start, mut target)) = b.link.take() {
                // GitHub writes the text first, then the page.
                if let Some(label) = b.label.take() {
                    let page = b.inline().text.split_off(start);
                    b.text(&label);
                    target = Some(format!("{NOTE_LINK}{}", page.trim()));
                }
                let end = b.inline().text.len();
                if end > start {
                    b.inline().styles.push((start..end, InlineStyle::Link));
                    if let Some(target) = target {
                        b.inline().links.push((start..end, target));
                    }
                }
            }
        }
        TagEnd::Image => b.image_depth = b.image_depth.saturating_sub(1),
        TagEnd::TableCell => {
            let cell = b.inline.take().unwrap_or_default();
            b.open_styles.clear();
            if let Some(t) = &mut b.table {
                t.row.push(cell);
            }
        }
        TagEnd::TableHead => {
            if let Some(t) = &mut b.table {
                t.head = std::mem::take(&mut t.row);
            }
        }
        TagEnd::TableRow => {
            if let Some(t) = &mut b.table {
                let row = std::mem::take(&mut t.row);
                t.rows.push(row);
            }
        }
        TagEnd::Table => {
            if let Some(t) = b.table.take() {
                b.push_block(Block::Table(t.head, t.rows));
            }
        }
        _ => {}
    }
}

/// Opens a safe link target.
pub type OnLink = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// Checks or unchecks the box at this byte of the source.
pub type OnTask = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Whether a note has this title.
pub type NoteExists = Rc<dyn Fn(&str) -> bool>;

/// A Markdown document; code blocks are coloured like [`CodeBlock`].
pub struct Markdown {
    blocks: Vec<Block>,
    codes: Vec<Entity<CodeBlock>>,
    on_link: Option<OnLink>,
    on_task: Option<OnTask>,
    exists: Option<NoteExists>,
    /// Only what this scroll shows is drawn.
    scroll: Option<ScrollHandle>,
    heights: Rc<RefCell<Heights>>,
}

/// The heights of the blocks already drawn, at a width.
#[derive(Debug, Default)]
struct Heights {
    width: Pixels,
    blocks: Vec<Option<Pixels>>,
}

/// Space between two blocks.
const GAP: f32 = 12.0;
/// What is drawn above and below what is seen.
const MARGIN: f32 = 400.0;

/// Something drawn in a windowed document: a block, or the space of some that
/// are not seen.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shown {
    Block(usize),
    Space(Pixels),
}

/// What to draw of blocks of these heights between `top` and `bottom`: a
/// block never measured always is.
fn window_of(heights: &[Option<Pixels>], gap: Pixels, top: Pixels, bottom: Pixels) -> Vec<Shown> {
    let mut shown = Vec::new();
    let mut y = px(0.0);
    for (index, height) in heights.iter().enumerate() {
        match height {
            Some(h) if y + *h < top || y > bottom => {
                if let Some(Shown::Space(space)) = shown.last_mut() {
                    *space += gap + *h;
                } else {
                    shown.push(Shown::Space(*h));
                }
            }
            _ => shown.push(Shown::Block(index)),
        }
        y += height.unwrap_or_default() + gap;
    }
    shown
}

/// How many blocks are the same at the start and at the end of two documents.
fn common(old: &[Block], new: &[Block]) -> (usize, usize) {
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let rest = old.len().min(new.len()) - start;
    let end = old.iter().rev().zip(new.iter().rev()).take(rest);
    (start, end.take_while(|(a, b)| a == b).count())
}

fn codes_in(blocks: &[Block]) -> usize {
    let count = |block: &Block| match block {
        Block::Code(..) => 1,
        Block::Quote(inner) => codes_in(inner),
        Block::List(_, items) => items.iter().map(|item| codes_in(item)).sum(),
        _ => 0,
    };
    blocks.iter().map(count).sum()
}

impl std::fmt::Debug for Markdown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Markdown")
            .field("blocks", &self.blocks.len())
            .finish_non_exhaustive()
    }
}

fn codes_of(blocks: &[Block], out: &mut Vec<(String, String)>) {
    for block in blocks {
        match block {
            Block::Code(language, code) => out.push((language.clone(), code.clone())),
            Block::Quote(inner) => codes_of(inner, out),
            Block::List(_, items) => items.iter().for_each(|item| codes_of(item, out)),
            _ => {}
        }
    }
}

impl Markdown {
    /// The document `markdown`.
    pub fn new(markdown: &str, cx: &mut Context<Self>) -> Self {
        Self::of(parse(markdown), cx)
    }

    /// A document already parsed.
    pub fn of(blocks: Vec<Block>, cx: &mut Context<Self>) -> Self {
        let mut found = Vec::new();
        codes_of(&blocks, &mut found);
        let codes = found
            .into_iter()
            .map(|(language, code)| cx.new(|cx| CodeBlock::new(code, language, cx)))
            .collect();
        let heights = Heights {
            width: px(0.0),
            blocks: vec![None; blocks.len()],
        };
        Self {
            blocks,
            codes,
            on_link: None,
            on_task: None,
            exists: None,
            scroll: None,
            heights: Rc::new(RefCell::new(heights)),
        }
    }

    /// Draws only what `scroll` shows, for a long document that fills it.
    #[must_use]
    pub fn windowed(mut self, scroll: ScrollHandle) -> Self {
        self.scroll = Some(scroll);
        self
    }

    /// Shows a later version of the document: the blocks that did not change
    /// keep what was computed for them.
    pub fn replace(&mut self, blocks: Vec<Block>, exists: Option<NoteExists>, cx: &mut Context<Self>) {
        let (start, end) = common(&self.blocks, &blocks);
        let (old_end, new_end) = (self.blocks.len() - end, blocks.len() - end);
        let first = codes_in(&self.blocks[..start]);
        let last = first + codes_in(&self.blocks[start..old_end]);
        let mut found = Vec::new();
        codes_of(&blocks[start..new_end], &mut found);
        let codes: Vec<_> = found
            .into_iter()
            .map(|(language, code)| cx.new(|cx| CodeBlock::new(code, language, cx)))
            .collect();
        self.codes.splice(first..last, codes);
        self.heights
            .borrow_mut()
            .blocks
            .splice(start..old_end, vec![None; new_end - start]);
        self.blocks = blocks;
        self.exists = exists;
        cx.notify();
    }

    /// Makes the checkboxes clickable.
    #[must_use]
    pub fn on_task(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_task = Some(Rc::new(handler));
        self
    }

    /// Shows apart the links to titles no note has.
    #[must_use]
    pub fn notes(mut self, exists: NoteExists) -> Self {
        self.exists = Some(exists);
        self
    }

    /// Called with the target of a clicked link (only safe targets).
    #[must_use]
    pub fn on_link(mut self, handler: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_link = Some(Rc::new(handler));
        self
    }

    /// The parsed blocks.
    #[must_use]
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }
}

/// Draws blocks; `code` counts the code blocks already drawn.
struct Painter<'a> {
    theme: Theme,
    codes: &'a [Entity<CodeBlock>],
    code: usize,
    on_link: Option<OnLink>,
    on_task: Option<OnTask>,
    exists: Option<NoteExists>,
    next_id: usize,
}

impl Painter<'_> {
    fn inline(&mut self, inline: &Inline) -> gpui::AnyElement {
        let p = self.theme.palette;
        let highlights: Vec<(Range<usize>, HighlightStyle)> = inline
            .styles
            .iter()
            .map(|(range, style)| {
                let s = match style {
                    InlineStyle::Strong => HighlightStyle {
                        font_weight: Some(FontWeight::SEMIBOLD),
                        ..HighlightStyle::default()
                    },
                    InlineStyle::Emphasis => HighlightStyle {
                        font_style: Some(FontStyle::Italic),
                        ..HighlightStyle::default()
                    },
                    InlineStyle::Strike => HighlightStyle {
                        strikethrough: Some(StrikethroughStyle {
                            thickness: px(1.0),
                            color: None,
                        }),
                        ..HighlightStyle::default()
                    },
                    InlineStyle::Code => HighlightStyle {
                        background_color: Some(Hsla::from(p.surface)),
                        color: Some(Hsla::from(p.text)),
                        ..HighlightStyle::default()
                    },
                    InlineStyle::Link => HighlightStyle {
                        color: Some(Hsla::from(self.theme.accent_text())),
                        underline: Some(UnderlineStyle {
                            thickness: px(1.0),
                            color: None,
                            wavy: false,
                        }),
                        ..HighlightStyle::default()
                    },
                };
                let missing = *style == InlineStyle::Link
                    && inline.links.iter().any(|(r, target)| {
                        r == range
                            && target.strip_prefix(NOTE_LINK).is_some_and(|title| {
                                self.exists.as_ref().is_some_and(|exists| !exists(title))
                            })
                    });
                let s = if missing {
                    HighlightStyle {
                        color: Some(Hsla::from(p.text_faint)),
                        ..s
                    }
                } else {
                    s
                };
                (range.clone(), s)
            })
            .collect();
        // Nested styles overlap (a link in bold): the text wants runs that
        // follow one another, or it cuts a character in two.
        let highlights: Vec<_> = gpui::combine_highlights(highlights, []).collect();
        let styled = StyledText::new(SharedString::from(inline.text.clone())).with_highlights(highlights);
        let on_task = self.on_task.clone().filter(|_| !inline.tasks.is_empty());
        if inline.links.is_empty() && on_task.is_none() {
            return styled.into_any_element();
        }
        self.next_id += 1;
        let tasks = if on_task.is_some() {
            inline.tasks.as_slice()
        } else {
            &[]
        };
        let ranges: Vec<Range<usize>> = tasks
            .iter()
            .map(|(r, _)| r.clone())
            .chain(inline.links.iter().map(|(r, _)| r.clone()))
            .collect();
        let boxes: Vec<usize> = tasks.iter().map(|(_, at)| *at).collect();
        let targets: Vec<String> = inline.links.iter().map(|(_, t)| t.clone()).collect();
        let on_link = self.on_link.clone();
        InteractiveText::new(("md-text", self.next_id), styled)
            .on_click(ranges, move |index, window, cx| {
                if let (Some(on_task), Some(at)) = (&on_task, boxes.get(index)) {
                    on_task(*at, window, cx);
                } else if let (Some(on_link), Some(target)) = (&on_link, targets.get(index - boxes.len())) {
                    on_link(target, window, cx);
                }
            })
            .into_any_element()
    }

    fn blocks(&mut self, blocks: &[Block]) -> Vec<gpui::AnyElement> {
        blocks.iter().map(|b| self.block(b)).collect()
    }

    #[allow(clippy::too_many_lines, reason = "one arm per kind of block")]
    fn block(&mut self, block: &Block) -> gpui::AnyElement {
        let p = self.theme.palette;
        match block {
            Block::Heading(level, inline) => {
                let size = match level {
                    1 => text::XL,
                    2 => text::LG,
                    3 => text::BASE,
                    _ => text::SM,
                };
                text_size(div(), size)
                    .font_weight(FontWeight::SEMIBOLD)
                    .mt(px(8.0))
                    .when(*level <= 2, |d| d.pb(px(4.0)).border_b_1().border_color(p.border))
                    .child(self.inline(inline))
                    .into_any_element()
            }
            Block::Paragraph(inline) => div().child(self.inline(inline)).into_any_element(),
            Block::Code(_, _) => {
                let code = self.codes.get(self.code).cloned();
                self.code += 1;
                div().when_some(code, ParentElement::child).into_any_element()
            }
            Block::Quote(inner) => div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .pl(px(12.0))
                .border_l_2()
                .border_color(p.border_strong)
                .text_color(p.text_muted)
                .children(self.blocks(inner))
                .into_any_element(),
            Block::List(first, items) => {
                let rows: Vec<_> = items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| {
                        // Its checkbox is the marker.
                        let task = matches!(item.first(), Some(Block::Paragraph(p)) if !p.tasks.is_empty());
                        let marker = first.map_or_else(|| "•".to_string(), |n| format!("{}.", n + i as u64));
                        div()
                            .flex()
                            .gap(px(8.0))
                            .when(!task, |d| {
                                d.child(
                                    div()
                                        .flex_shrink_0()
                                        .min_w(px(16.0))
                                        .text_color(p.text_muted)
                                        .child(marker),
                                )
                            })
                            .child(div().flex().flex_col().gap(px(4.0)).flex_1().min_w_0().children(
                                self.blocks(item).into_iter().enumerate().map(|(i, b)| {
                                    // What follows a checkbox is under its text.
                                    div().when(task && i > 0, |d| d.pl(px(18.0))).child(b)
                                }),
                            ))
                    })
                    .collect();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .children(rows)
                    .into_any_element()
            }
            Block::Rule => div().h(px(1.0)).bg(p.border).into_any_element(),
            Block::Table(head, rows) => {
                let mut row_of = |cells: &[Inline], header: bool| {
                    div()
                        .flex()
                        .border_b_1()
                        .border_color(p.border)
                        .when(header, |d| d.font_weight(FontWeight::SEMIBOLD).bg(p.bg_subtle))
                        .children(
                            cells
                                .iter()
                                .map(|c| {
                                    div()
                                        .flex_1()
                                        .min_w(px(64.0))
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .child(self.inline(c))
                                })
                                .collect::<Vec<_>>(),
                        )
                };
                let mut out = vec![row_of(head, true)];
                out.extend(rows.iter().map(|r| row_of(r, false)));
                div()
                    .flex()
                    .flex_col()
                    .border_1()
                    .border_color(p.border)
                    .children(out)
                    .into_any_element()
            }
        }
    }
}

impl Render for Markdown {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let mut painter = Painter {
            theme: theme.clone(),
            codes: &self.codes,
            code: 0,
            on_link: self.on_link.clone(),
            on_task: self.on_task.clone(),
            exists: self.exists.clone(),
            next_id: 0,
        };
        let document = text_size(div(), text::SM)
            .flex()
            .flex_col()
            .w_full()
            .gap(px(GAP))
            .text_color(theme.palette.text);
        let Some(scroll) = &self.scroll else {
            return document.id("markdown").children(painter.blocks(&self.blocks));
        };
        let top = -scroll.offset().y - px(MARGIN);
        let bottom = -scroll.offset().y + scroll.bounds().size.height + px(MARGIN);
        let shown = window_of(&self.heights.borrow().blocks, px(GAP), top, bottom);
        let mut children = Vec::with_capacity(shown.len());
        let (mut counted, mut code) = (0, 0);
        for part in &shown {
            children.push(match *part {
                Shown::Space(height) => div().flex_none().h(height).into_any_element(),
                Shown::Block(index) => {
                    // The code blocks and the ids of those not drawn count.
                    code += codes_in(&self.blocks[counted..index]);
                    counted = index;
                    painter.code = code;
                    painter.next_id = index << 16;
                    div()
                        .flex_none()
                        .child(painter.block(&self.blocks[index]))
                        .into_any_element()
                }
            });
        }
        let (heights, view) = (self.heights.clone(), cx.entity().downgrade());
        document
            .children(children)
            .on_children_prepainted(move |bounds: Vec<Bounds<Pixels>>, window, _| {
                let mut heights = heights.borrow_mut();
                let width = bounds.first().map_or(heights.width, |b| b.size.width);
                let resized = heights.width != width;
                if resized {
                    // Lines wrap elsewhere: what is not drawn is measured again.
                    heights.width = width;
                    heights.blocks.fill(None);
                }
                for (part, bounds) in shown.iter().zip(&bounds) {
                    if let Shown::Block(index) = part
                        && let Some(height) = heights.blocks.get_mut(*index)
                    {
                        *height = Some(bounds.size.height);
                    }
                }
                if resized && shown.iter().any(|s| matches!(s, Shown::Space(_))) {
                    let view = view.clone();
                    window.on_next_frame(move |_, cx| {
                        let _ = view.update(cx, |_, cx| cx.notify());
                    });
                }
            })
            .id("markdown")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_links_of_a_wiki_lead_to_its_pages() {
        let of = |text: &str| match &parse_wiki(text)[0] {
            Block::Paragraph(inline) => (
                inline.text.clone(),
                inline.links.iter().map(|(_, to)| to.clone()).collect::<Vec<_>>(),
            ),
            _ => panic!("a paragraph"),
        };
        let page = |name: &str| vec![format!("{NOTE_LINK}{name}")];
        assert_eq!(of("[[First Steps]]"), ("First Steps".into(), page("First Steps")));
        assert_eq!(
            of("a [[here|First Steps]] b"),
            ("a here b".into(), page("First Steps"))
        );
        assert_eq!(of("[x](Caf%C3%A9-bar#top)"), ("x".into(), page("Café-bar")));
        assert_eq!(of("[x](https://a.b)").1, ["https://a.b"]);
        for nowhere in ["[x](#top)", "[x](/etc)", "[x](javascript:alert)", "[x](file:a)"] {
            assert!(of(nowhere).1.is_empty(), "{nowhere}");
        }
        assert_eq!(unescaped("%zz%4"), "%zz%4");
    }

    #[test]
    fn only_what_is_seen_is_drawn() {
        let h = |n: f32| Some(px(n));
        // Blocks at 0, 110, 220, 330 and 440.
        let all = [h(100.0), h(100.0), h(100.0), h(100.0), h(100.0)];
        assert_eq!(
            window_of(&all, px(10.0), px(230.0), px(300.0)),
            [Shown::Space(px(210.0)), Shown::Block(2), Shown::Space(px(210.0))]
        );
        // Never measured: drawn wherever it is.
        let some = [h(100.0), None, h(100.0)];
        let shown = window_of(&some, px(10.0), px(500.0), px(600.0));
        assert_eq!(
            shown,
            [Shown::Space(px(100.0)), Shown::Block(1), Shown::Space(px(100.0))]
        );
    }

    #[test]
    fn a_change_keeps_the_blocks_around_it() {
        let (a, b) = (parse("a\n\nb\n\nc\n\nc"), parse("a\n\nx\n\ny\n\nc\n\nc"));
        assert_eq!(common(&a, &b), (1, 2));
        assert_eq!(common(&a, &a), (4, 0));
        let less = parse("a\n\nb\n\nc");
        assert_eq!(common(&a, &less), (3, 0));
        assert_eq!(common(&less, &a), (3, 0));
    }

    fn inlines(blocks: &[Block], out: &mut Vec<Inline>) {
        for b in blocks {
            match b {
                Block::Heading(_, i) | Block::Paragraph(i) => out.push(i.clone()),
                Block::Quote(inner) => inlines(inner, out),
                Block::List(_, items) => {
                    for item in items {
                        inlines(item, out);
                    }
                }
                Block::Table(head, rows) => {
                    out.extend(head.iter().cloned());
                    for r in rows {
                        out.extend(r.iter().cloned());
                    }
                }
                _ => {}
            }
        }
    }

    proptest::proptest! {
        /// Any README is parsed; its links are safe and inside their text.
        #[test]
        fn fuzz_any_markdown_is_parsed_safely(
            text in proptest::prop_oneof![
                proptest::prelude::any::<String>(),
                "([#>*`|\\-]|\\[[a-z]{0,5}\\]\\((javascript|file|https?|mailto):[ -~]{0,20}\\)|<[a-z]{1,6}>|[ -~\n]){0,120}",
            ]
        ) {
            let mut found = Vec::new();
            inlines(&parse(&text), &mut found);
            for inline in found {
                for (range, target) in &inline.links {
                    proptest::prop_assert!(safe_link(target));
                    proptest::prop_assert!(range.end <= inline.text.len());
                    proptest::prop_assert!(inline.text.is_char_boundary(range.start) && inline.text.is_char_boundary(range.end));
                }
            }
        }
    }

    use super::*;

    fn para(text: &str) -> Block {
        Block::Paragraph(Inline {
            text: text.into(),
            ..Inline::default()
        })
    }

    #[test]
    fn raw_html_and_images_are_never_drawn() {
        let blocks = parse("<script>alert(1)</script>\n\nHi <b>there</b> ![logo](x.png)\n");
        assert_eq!(blocks, [para("Hi there logo")]);
    }

    #[test]
    fn links_between_notes_and_checkboxes_are_found() {
        let source = "- [ ] a\n- [x] [[Plan b|le plan]] [x](note:y)\n";
        let blocks = parse_with(source, true);
        let Some(Block::List(_, items)) = blocks.first() else {
            panic!("a list: {blocks:?}");
        };
        let Block::Paragraph(second) = &items[1][0] else {
            panic!("a paragraph");
        };
        assert_eq!(second.text, "☑ le plan x");
        assert_eq!(second.links, [(4..11, "note:Plan b".to_string())]);
        assert_eq!(second.tasks, [(0..3, 10)]);
        assert_eq!(&source[10..13], "[x]");
        assert!(matches!(&parse("[[a]]")[0], Block::Paragraph(i) if i.links.is_empty()));
    }

    #[test]
    fn only_web_and_mail_links_are_followed() {
        let blocks = parse("[a](https://x.dev) [b](javascript:alert(1)) [c](file:///C:/x) [d](mailto:a@b.c)");
        let Some(Block::Paragraph(inline)) = blocks.first() else {
            panic!("a paragraph: {blocks:?}");
        };
        let targets: Vec<&str> = inline.links.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(targets, ["https://x.dev", "mailto:a@b.c"]);
        assert_eq!(
            inline
                .styles
                .iter()
                .filter(|(_, s)| *s == InlineStyle::Link)
                .count(),
            4,
            "all look like links"
        );
    }

    #[test]
    fn headings_lists_code_quotes_and_tables_are_parsed() {
        let md = "# Title\n\nSome **bold** and `code`.\n\n- one\n- two\n\n3. three\n\n```rust\nfn x() {}\n```\n\n> quoted\n\n| a | b |\n|---|---|\n| 1 | 2 |\n";
        let blocks = parse(md);
        assert!(matches!(&blocks[0], Block::Heading(1, i) if i.text == "Title"));
        let Block::Paragraph(p) = &blocks[1] else {
            panic!("{blocks:?}");
        };
        assert_eq!(p.text, "Some bold and code.");
        assert_eq!(
            p.styles,
            [(5..9, InlineStyle::Strong), (14..18, InlineStyle::Code)]
        );
        assert_eq!(
            blocks[2],
            Block::List(None, vec![vec![para("one")], vec![para("two")]])
        );
        assert_eq!(blocks[3], Block::List(Some(3), vec![vec![para("three")]]));
        assert_eq!(blocks[4], Block::Code("rust".into(), "fn x() {}\n".into()));
        assert_eq!(blocks[5], Block::Quote(vec![para("quoted")]));
        let Block::Table(head, rows) = &blocks[6] else {
            panic!("{blocks:?}");
        };
        assert_eq!(
            head.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert_eq!(
            rows[0].iter().map(|c| c.text.as_str()).collect::<Vec<_>>(),
            ["1", "2"]
        );
    }
}
