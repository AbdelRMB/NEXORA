//! Read-only code with syntax highlighting. The code shows as plain text
//! first; the grammars (`syntect`) are loaded on first use and each block is
//! coloured on the background pool. Colours come from the theme (no
//! third-party colour theme), so they follow light and dark mode. The code
//! is drawn as text, never interpreted.

pub use nexora_syntax::{Symbol, SymbolKind, outline};
use std::ops::Range;
use std::sync::OnceLock;
use std::time::Duration;

use crate::scroll::Scrollable as _;
use gpui::{
    AppContext as _, ClipboardItem, Context, FontStyle, FontWeight, HighlightStyle, Hsla, IntoElement,
    ParentElement, Render, SharedString, Styled, StyledText, Task, Window, div, prelude::FluentBuilder,
};
use nexora_i18n::msg;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, radius, text};
use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet};

use crate::IconName;
use crate::button::{ButtonSize, ButtonVariant, IconButton};
use crate::style::{text_size, theme};

/// Above this size, code is not coloured (it stays readable, as text).
pub const MAX_HIGHLIGHT_BYTES: usize = 256 * 1024;

/// The kind of a coloured piece of code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    /// A comment.
    Comment,
    /// A string.
    String,
    /// A keyword or storage modifier.
    Keyword,
    /// A number or a language constant.
    Constant,
    /// A function name.
    Function,
    /// A type or class.
    Type,
    /// A markup tag.
    Tag,
    /// An attribute.
    Attribute,
    /// An added line (diff).
    Inserted,
    /// A removed line (diff).
    Deleted,
    /// A heading (Markdown).
    Heading,
}

/// A coloured piece of a line: byte range and kind.
pub type Token = (Range<usize>, TokenKind);

fn syntaxes() -> &'static SyntaxSet {
    static SET: OnceLock<SyntaxSet> = OnceLock::new();
    SET.get_or_init(SyntaxSet::load_defaults_newlines)
}

/// The grammar of a language name or file extension; a few languages
/// without their own grammar use the closest one.
fn syntax_for(language: &str) -> Option<&'static SyntaxReference> {
    let set = syntaxes();
    let name = language.trim().to_ascii_lowercase();
    let name = match name.as_str() {
        "" => return None,
        "ts" | "typescript" | "tsx" | "jsx" | "mjs" | "cjs" => "js",
        "jsonc" | "json5" => "json",
        // No grammar of their own: the closest one.
        "sh" | "shell" | "zsh" | "powershell" | "ps1" | "dockerfile" => "bash",
        "toml" | "ini" | "env" => "properties",
        "kotlin" | "kt" | "swift" => "scala",
        "golang" => "go",
        "rs" => "rust",
        "py" => "python",
        "cs" | "csharp" => "cs",
        "yml" => "yaml",
        "md" => "markdown",
        "patch" => "diff",
        "htm" => "html",
        other => other,
    };
    set.find_syntax_by_token(name)
}

fn kind_of(stack: &[Scope]) -> Option<TokenKind> {
    static RULES: OnceLock<Vec<(Scope, TokenKind)>> = OnceLock::new();
    let rules = RULES.get_or_init(|| {
        [
            ("comment", TokenKind::Comment),
            ("string", TokenKind::String),
            ("constant.character.escape", TokenKind::String),
            ("markup.inserted", TokenKind::Inserted),
            ("markup.deleted", TokenKind::Deleted),
            ("markup.heading", TokenKind::Heading),
            ("keyword", TokenKind::Keyword),
            ("storage", TokenKind::Keyword),
            ("constant", TokenKind::Constant),
            ("entity.name.function", TokenKind::Function),
            ("support.function", TokenKind::Function),
            ("variable.function", TokenKind::Function),
            ("entity.name.type", TokenKind::Type),
            ("entity.name.class", TokenKind::Type),
            ("entity.name.struct", TokenKind::Type),
            ("entity.name.enum", TokenKind::Type),
            ("support.type", TokenKind::Type),
            ("support.class", TokenKind::Type),
            ("entity.name.tag", TokenKind::Tag),
            ("entity.other.attribute-name", TokenKind::Attribute),
        ]
        .into_iter()
        .filter_map(|(s, k)| Scope::new(s).ok().map(|s| (s, k)))
        .collect()
    });
    // The innermost scope that has a colour wins.
    stack.iter().rev().find_map(|scope| {
        rules
            .iter()
            .find(|(rule, _)| rule.is_prefix_of(*scope))
            .map(|(_, k)| *k)
    })
}

/// The kind of a token of a tree.
fn from_tree(kind: nexora_syntax::Kind) -> TokenKind {
    use nexora_syntax::Kind;
    match kind {
        Kind::Comment => TokenKind::Comment,
        Kind::String => TokenKind::String,
        Kind::Keyword => TokenKind::Keyword,
        Kind::Constant => TokenKind::Constant,
        Kind::Function => TokenKind::Function,
        Kind::Type => TokenKind::Type,
        Kind::Tag => TokenKind::Tag,
        Kind::Attribute => TokenKind::Attribute,
        Kind::Heading => TokenKind::Heading,
    }
}

/// The tokens of a tree, line by line, in the kinds of this module.
fn tree_tokens(lines: Vec<Vec<nexora_syntax::Token>>) -> Vec<Vec<Token>> {
    lines
        .into_iter()
        .map(|l| l.into_iter().map(|(r, k)| (r, from_tree(k))).collect())
        .collect()
}

/// Colours `code` written in `language`: the tokens of each line, or `None`
/// when the language is unknown or the code too large. The languages with
/// an embedded tree-sitter grammar are coloured by their tree, the others
/// by a `syntect` grammar when there is one.
#[must_use]
pub fn highlight(code: &str, language: &str) -> Option<Vec<Vec<Token>>> {
    if code.len() > MAX_HIGHLIGHT_BYTES {
        return None;
    }
    if let Some(lines) = nexora_syntax::highlight(code, language) {
        let mut lines = tree_tokens(lines);
        // Lines as `split_lines` gives them: no last empty one.
        let count = split_lines(code).len();
        lines.truncate(count);
        return Some(lines);
    }
    let syntax = syntax_for(language)?;
    let mut state = ParseState::new(syntax);
    let mut stack = ScopeStack::new();
    split_lines(code)
        .into_iter()
        .map(|line| tokens_of_line(&mut state, &mut stack, line))
        .collect()
}

/// The tokens of `line`, the parser being where the line before left it.
fn tokens_of_line(state: &mut ParseState, stack: &mut ScopeStack, line: &str) -> Option<Vec<Token>> {
    // The grammars expect the end of line.
    let with_newline = format!("{line}\n");
    let ops = state.parse_line(&with_newline, syntaxes()).ok()?;
    let mut tokens: Vec<Token> = Vec::new();
    let mut start = 0;
    let mut push = |end: usize, stack: &ScopeStack, tokens: &mut Vec<Token>| {
        let end = end.min(line.len());
        if end > start
            && let Some(kind) = kind_of(stack.as_slice())
        {
            match tokens.last_mut() {
                Some((range, k)) if *k == kind && range.end == start => range.end = end,
                _ => tokens.push((start..end, kind)),
            }
        }
        start = start.max(end);
    };
    for (at, op) in ops {
        push(at, stack, &mut tokens);
        stack.apply(&op).ok()?;
    }
    push(line.len(), stack, &mut tokens);
    Some(tokens)
}

/// Most lines coloured at once by [`LineColours::colour`]: the rest waits
/// for the next frame, so that typing never waits.
pub const LINES_PER_PASS: usize = 2000;

/// The colours of a text being edited, line by line: only the lines up to
/// those drawn are coloured, and a change colours again from its line.
pub struct LineColours {
    engine: Engine,
}

/// How a text is coloured.
enum Engine {
    /// A `syntect` grammar, line after line on the thread of the interface.
    Grammar {
        syntax: &'static SyntaxReference,
        /// Per line coloured: its tokens and the parser after it.
        done: Vec<(Vec<Token>, ParseState, ScopeStack)>,
    },
    /// A tree-sitter tree, parsed again on the background pool after each
    /// change; the last colours stay shown meanwhile.
    Tree {
        highlighter: std::sync::Arc<std::sync::Mutex<nexora_syntax::Highlighter>>,
        lines: Option<Vec<Vec<Token>>>,
        /// The text changed since the last parse.
        stale: bool,
        /// A parse runs.
        running: bool,
    },
}

impl std::fmt::Debug for LineColours {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut s = f.debug_struct("LineColours");
        match &self.engine {
            Engine::Grammar { done, .. } => s.field("done", &done.len()),
            Engine::Tree { lines, .. } => s.field("tree", &lines.as_ref().map(Vec::len)),
        }
        .finish_non_exhaustive()
    }
}

/// A parse of a text by its tree, for the background pool.
pub type TreeJob = std::sync::Arc<std::sync::Mutex<nexora_syntax::Highlighter>>;

/// Runs a parse: the tokens of each line, or `None`.
#[must_use]
pub fn run_tree_job(job: &TreeJob, text: &str) -> Option<Vec<Vec<Token>>> {
    let mut highlighter = job.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    highlighter.highlight(text).map(tree_tokens)
}

impl LineColours {
    /// The colours of a text in `language` (a name or an extension), if
    /// known: by its tree-sitter grammar, or else by a `syntect` one.
    #[must_use]
    pub fn new(language: &str) -> Option<Self> {
        if let Some(highlighter) = nexora_syntax::Highlighter::new(language) {
            return Some(Self {
                engine: Engine::Tree {
                    highlighter: std::sync::Arc::new(std::sync::Mutex::new(highlighter)),
                    lines: None,
                    stale: true,
                    running: false,
                },
            });
        }
        Some(Self {
            engine: Engine::Grammar {
                syntax: syntax_for(language)?,
                done: Vec::new(),
            },
        })
    }

    /// Whether the text is coloured by its tree.
    #[must_use]
    pub fn by_tree(&self) -> bool {
        matches!(self.engine, Engine::Tree { .. })
    }

    /// The lines from `line` changed.
    pub fn changed_from(&mut self, line: usize) {
        match &mut self.engine {
            Engine::Grammar { done, .. } => done.truncate(line),
            Engine::Tree { stale, .. } => *stale = true,
        }
    }

    /// The parse to run when the text changed and none runs: it is then
    /// running until [`Self::tree_done`].
    pub fn tree_job(&mut self) -> Option<TreeJob> {
        match &mut self.engine {
            Engine::Tree {
                highlighter,
                stale,
                running,
                ..
            } if *stale && !*running => {
                *stale = false;
                *running = true;
                Some(highlighter.clone())
            }
            _ => None,
        }
    }

    /// The result of a parse: the first line whose colours differ, and
    /// whether the text changed meanwhile (another parse is due).
    pub fn tree_done(&mut self, result: Option<Vec<Vec<Token>>>) -> (Option<usize>, bool) {
        let Engine::Tree {
            lines,
            stale,
            running,
            ..
        } = &mut self.engine
        else {
            return (None, false);
        };
        *running = false;
        let first = match (&*lines, &result) {
            (Some(old), Some(new)) => old
                .iter()
                .zip(new)
                .position(|(a, b)| a != b)
                .or_else(|| (old.len() != new.len()).then(|| old.len().min(new.len()))),
            _ => Some(0),
        };
        *lines = result;
        (first, *stale)
    }

    /// Colours `lines` up to `until` (excluded), [`LINES_PER_PASS`] at
    /// most; true when they all are. A text coloured by its tree is
    /// coloured on the background pool: nothing to do here.
    pub fn colour<S: AsRef<str>>(&mut self, lines: &[S], until: usize) -> bool {
        let Engine::Grammar { syntax, done } = &mut self.engine else {
            return true;
        };
        let syntax = *syntax;
        let until = until.min(lines.len());
        let stop = until.min(done.len() + LINES_PER_PASS);
        while done.len() < stop {
            let (mut state, mut stack) = done.last().map_or_else(
                || (ParseState::new(syntax), ScopeStack::new()),
                |(_, p, s)| (p.clone(), s.clone()),
            );
            let line = lines[done.len()].as_ref();
            // Grammars are slow on huge lines, which are rarely code to read.
            let tokens = if line.len() > 4096 {
                Vec::new()
            } else {
                tokens_of_line(&mut state, &mut stack, line).unwrap_or_default()
            };
            done.push((tokens, state, stack));
        }
        done.len() >= until
    }

    /// The tokens of the line `i`, once coloured.
    #[must_use]
    pub fn line(&self, i: usize) -> Option<&[Token]> {
        match &self.engine {
            Engine::Grammar { done, .. } => done.get(i).map(|(t, _, _)| t.as_slice()),
            Engine::Tree { lines, .. } => lines.as_ref().map(|l| l.get(i).map_or(&[][..], Vec::as_slice)),
        }
    }
}

/// The lines of `code` (`\n` or `\r\n`), without a last empty line.
#[must_use]
pub fn split_lines(code: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = code
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    if lines.len() > 1 && lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines
}

/// The colour and style of a kind of token in a theme.
pub(crate) fn style_of(kind: TokenKind, theme: &Theme) -> HighlightStyle {
    let p = theme.palette;
    let (color, italic, bold) = match kind {
        TokenKind::Comment => (p.text_faint, true, false),
        TokenKind::String => (p.ansi[2], false, false),
        TokenKind::Keyword => (p.ansi[5], false, false),
        TokenKind::Constant | TokenKind::Attribute => (p.ansi[3], false, false),
        TokenKind::Function => (p.ansi[4], false, false),
        TokenKind::Type => (p.ansi[6], false, false),
        TokenKind::Tag => (p.ansi[1], false, false),
        TokenKind::Inserted => (p.success, false, false),
        TokenKind::Deleted => (p.danger, false, false),
        TokenKind::Heading => (p.ansi[4], false, true),
    };
    HighlightStyle {
        color: Some(Hsla::from(color)),
        font_style: italic.then_some(FontStyle::Italic),
        font_weight: bold.then_some(FontWeight::BOLD),
        ..HighlightStyle::default()
    }
}

/// A read-only block of code.
pub struct CodeBlock {
    code: SharedString,
    language: SharedString,
    line_numbers: bool,
    start_line: usize,
    copy: bool,
    tokens: Option<Vec<Vec<Token>>>,
    copied: bool,
    tasks: Vec<Task<()>>,
}

impl std::fmt::Debug for CodeBlock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodeBlock")
            .field("language", &self.language)
            .finish_non_exhaustive()
    }
}

impl CodeBlock {
    /// `code` in `language` (a name or a file extension; empty: plain text).
    pub fn new(
        code: impl Into<SharedString>,
        language: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut block = Self {
            code: code.into(),
            language: language.into(),
            line_numbers: false,
            start_line: 1,
            copy: true,
            tokens: None,
            copied: false,
            tasks: Vec::new(),
        };
        block.colour(cx);
        block
    }

    /// Shows line numbers, the first being `start`.
    #[must_use]
    pub fn line_numbers(mut self, start: usize) -> Self {
        self.line_numbers = true;
        self.start_line = start;
        self
    }

    /// Hides the copy button.
    #[must_use]
    pub fn no_copy(mut self) -> Self {
        self.copy = false;
        self
    }

    /// Whether the colours are ready (tests).
    #[must_use]
    pub fn is_coloured(&self) -> bool {
        self.tokens.is_some()
    }

    /// Replaces the code.
    pub fn set_code(
        &mut self,
        code: impl Into<SharedString>,
        language: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.code = code.into();
        self.language = language.into();
        self.tokens = None;
        self.colour(cx);
        cx.notify();
    }

    fn colour(&mut self, cx: &mut Context<Self>) {
        let (code, language) = (self.code.clone(), self.language.clone());
        if language.is_empty() {
            return;
        }
        let running = cx.background_spawn(async move { highlight(&code, &language) });
        self.tasks = vec![cx.spawn(async move |this, cx| {
            let tokens = running.await;
            let _ = this.update(cx, |this, cx| {
                this.tokens = tokens;
                cx.notify();
            });
        })];
    }

    fn copy_code(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(self.code.to_string()));
        self.copied = true;
        cx.notify();
        self.tasks.push(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1500)).await;
            let _ = this.update(cx, |this, cx| {
                this.copied = false;
                cx.notify();
            });
        }));
    }
}

impl Render for CodeBlock {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let lines = split_lines(&self.code);
        let digits = (self.start_line + lines.len()).to_string().len();
        #[allow(clippy::cast_precision_loss, reason = "a few digits")]
        let gutter = digits as f32 * 8.0 + 16.0;
        let rows: Vec<_> = lines
            .iter()
            .enumerate()
            .map(|(i, line)| {
                let highlights: Vec<(Range<usize>, HighlightStyle)> = self
                    .tokens
                    .as_ref()
                    .and_then(|t| t.get(i))
                    .map_or_default(|tokens| {
                        tokens
                            .iter()
                            .map(|(r, k)| (r.clone(), style_of(*k, &theme)))
                            .collect()
                    });
                let content = SharedString::from((*line).to_string());
                div()
                    .flex()
                    .pr(px(32.0))
                    .when(self.line_numbers, |d| {
                        d.child(
                            div()
                                .flex_shrink_0()
                                .w(px(gutter))
                                .pr(px(12.0))
                                .flex()
                                .justify_end()
                                .text_color(theme.palette.text_faint)
                                .child((self.start_line + i).to_string()),
                        )
                    })
                    .child(
                        div()
                            .when(!self.line_numbers, |d| d.pl(px(12.0)))
                            .whitespace_nowrap()
                            .child(StyledText::new(content).with_highlights(highlights)),
                    )
            })
            .collect();
        let copy = self.copy.then(|| {
            let (icon, label) = if self.copied {
                (IconName::Check, msg!("ui-codeBlock-copied"))
            } else {
                (IconName::Copy, msg!("ui-codeBlock-copy"))
            };
            div().absolute().top(px(6.0)).right(px(6.0)).child(
                IconButton::new("copy", icon, label)
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Xs)
                    .on_click(cx.listener(|this, _, _, cx| this.copy_code(cx))),
            )
        });
        div()
            .relative()
            .rounded(px(radius::MD))
            .border_1()
            .border_color(theme.palette.border)
            .bg(theme.palette.bg_subtle)
            .child(
                text_size(div(), text::XS)
                    .id("code")
                    .overflow_x_scroll()
                    // The wheel moves the page; Shift and the wheel, the code.
                    .restrict_scroll_to_axis()
                    .py(px(8.0))
                    .font(nexora_ui::fonts::mono())
                    .line_height(text_px(20.0))
                    .text_color(theme.palette.text)
                    .children(rows)
                    .scrollbar_x(),
            )
            .when_some(copy, ParentElement::child)
    }
}

use gpui::InteractiveElement as _;
use gpui::StatefulInteractiveElement as _;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_is_coloured_by_kind_of_token() {
        let lines = highlight("// hello\nfn main() { let s = \"x\"; }\n", "rs").unwrap_or_default();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], vec![(0..8, TokenKind::Comment)]);
        let kinds: Vec<TokenKind> = lines[1].iter().map(|(_, k)| *k).collect();
        assert!(kinds.contains(&TokenKind::Keyword), "{kinds:?}");
        assert!(kinds.contains(&TokenKind::String), "{kinds:?}");
        assert!(kinds.contains(&TokenKind::Function), "{kinds:?}");
    }

    #[test]
    fn unknown_languages_and_huge_code_stay_plain() {
        assert!(highlight("x", "nope").is_none());
        assert!(highlight("x", "").is_none());
        assert!(highlight(&"a".repeat(MAX_HIGHLIGHT_BYTES + 1), "rust").is_none());
        assert!(highlight("const a = 1", "tsx").is_some(), "closest grammar");
    }

    #[test]
    fn lines_split_on_both_line_endings() {
        assert_eq!(split_lines("a\r\nb\n"), ["a", "b"]);
        assert_eq!(split_lines(""), [""]);
        assert_eq!(split_lines("a\n\n"), ["a", ""]);
    }

    #[test]
    fn a_diff_marks_added_and_removed_lines() {
        let lines = highlight("+added\n-removed\n", "diff").unwrap_or_default();
        assert_eq!(lines[0].first().map(|t| t.1), Some(TokenKind::Inserted));
        assert_eq!(lines[1].first().map(|t| t.1), Some(TokenKind::Deleted));
    }
}
