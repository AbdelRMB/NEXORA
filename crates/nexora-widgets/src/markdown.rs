//! Markdown (a README, a GitHub description) drawn with native elements.
//! Sanitised by construction: raw HTML is dropped, images show their
//! alternative text, and only `http`, `https` and `mailto` links are
//! followed, by the caller.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, FontStyle, FontWeight, HighlightStyle, Hsla,
    InteractiveElement as _, InteractiveText, IntoElement, ParentElement, Render, SharedString,
    StrikethroughStyle, Styled, StyledText, UnderlineStyle, Window, div, prelude::FluentBuilder,
};
use nexora_ui::scale::px;
use nexora_ui::theme::{Theme, text};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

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
}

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

/// Where inline text is being collected.
#[derive(Debug, Default)]
struct Builder {
    /// Open containers: blocks collected inside each.
    stack: Vec<(Container, Vec<Block>)>,
    inline: Option<Inline>,
    open_styles: Vec<(usize, InlineStyle)>,
    link: Option<(usize, Option<String>)>,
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
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut b = Builder {
        stack: vec![(Container::Root, Vec::new())],
        ..Builder::default()
    };
    for event in Parser::new_ext(markdown, options) {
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
            Event::TaskListMarker(done) => b.text(if done { "☑ " } else { "☐ " }),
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
        Tag::Link { dest_url, .. } => {
            let at = b.inline().text.len();
            b.link = Some((at, safe_link(&dest_url).then(|| dest_url.trim().to_string())));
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
            if let Some((start, target)) = b.link.take() {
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

/// A Markdown document; code blocks are coloured like [`CodeBlock`].
pub struct Markdown {
    blocks: Vec<Block>,
    codes: Vec<Entity<CodeBlock>>,
    on_link: Option<OnLink>,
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
        let blocks = parse(markdown);
        let mut found = Vec::new();
        codes_of(&blocks, &mut found);
        let codes = found
            .into_iter()
            .map(|(language, code)| cx.new(|cx| CodeBlock::new(code, language, cx)))
            .collect();
        Self {
            blocks,
            codes,
            on_link: None,
        }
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
                (range.clone(), s)
            })
            .collect();
        let styled = StyledText::new(SharedString::from(inline.text.clone())).with_highlights(highlights);
        if inline.links.is_empty() {
            return styled.into_any_element();
        }
        self.next_id += 1;
        let ranges: Vec<Range<usize>> = inline.links.iter().map(|(r, _)| r.clone()).collect();
        let targets: Vec<String> = inline.links.iter().map(|(_, t)| t.clone()).collect();
        let on_link = self.on_link.clone();
        InteractiveText::new(("md-text", self.next_id), styled)
            .on_click(ranges, move |index, window, cx| {
                if let (Some(on_link), Some(target)) = (&on_link, targets.get(index)) {
                    on_link(target, window, cx);
                }
            })
            .into_any_element()
    }

    fn blocks(&mut self, blocks: &[Block]) -> Vec<gpui::AnyElement> {
        blocks.iter().map(|b| self.block(b)).collect()
    }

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
                        let marker = first.map_or_else(|| "•".to_string(), |n| format!("{}.", n + i as u64));
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .min_w(px(16.0))
                                    .text_color(p.text_muted)
                                    .child(marker),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .flex_1()
                                    .min_w_0()
                                    .children(self.blocks(item)),
                            )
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
            next_id: 0,
        };
        let children = painter.blocks(&self.blocks);
        text_size(div(), text::SM)
            .id("markdown")
            .flex()
            .flex_col()
            .gap(px(12.0))
            .text_color(theme.palette.text)
            .children(children)
    }
}

#[cfg(test)]
mod tests {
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
