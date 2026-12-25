//! Syntax colouring with tree-sitter: the grammars of the common languages
//! are embedded, a text is parsed again from its previous tree (only what
//! changed is read again), and the captures of the highlight queries become
//! the kinds of the tokens of each line. The colours themselves come from
//! the theme of the interface.
//!
//! The work is meant for a background thread: [`Highlighter`] is `Send`.

mod outline;

pub use outline::{MAX_SYMBOLS, Symbol, SymbolKind, outline};

use std::collections::HashMap;
use std::ops::Range;
use std::sync::OnceLock;

use tree_sitter::{InputEdit, Parser, Point, Query, QueryCursor, StreamingIterator, Tree};

/// Above this size a text is not coloured by its tree.
pub const MAX_BYTES: usize = 4 * 1024 * 1024;

/// The kind of a coloured piece of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A comment.
    Comment,
    /// A string or a character.
    String,
    /// A keyword.
    Keyword,
    /// A number, a boolean or a constant.
    Constant,
    /// A function or a method.
    Function,
    /// A type.
    Type,
    /// A markup tag.
    Tag,
    /// An attribute or a property.
    Attribute,
    /// A heading (Markdown).
    Heading,
}

/// A coloured piece of a line: byte range in the line and kind.
pub type Token = (Range<usize>, Kind);

/// The kind of a capture of a highlight query, by its name.
#[must_use]
pub fn kind_of_capture(name: &str) -> Option<Kind> {
    let head = name.split('.').next().unwrap_or(name);
    Some(match head {
        "comment" => Kind::Comment,
        "string" | "character" | "escape" => {
            if name.rsplit('.').next() == Some("key") {
                Kind::Attribute
            } else {
                Kind::String
            }
        }
        "keyword" | "conditional" | "repeat" | "include" | "exception" | "storage" => Kind::Keyword,
        "number" | "float" | "boolean" | "constant" => Kind::Constant,
        "function" | "method" => Kind::Function,
        "type" | "constructor" => Kind::Type,
        "tag" => Kind::Tag,
        "attribute" | "property" => Kind::Attribute,
        "markup" | "text" if name.contains("heading") || name.contains("title") => Kind::Heading,
        "variable" if name == "variable.builtin" => Kind::Constant,
        _ => return None,
    })
}

/// A language: its grammar and its highlight query.
pub struct Language {
    /// Its name.
    pub name: &'static str,
    grammar: tree_sitter::Language,
    query: Query,
    kinds: Vec<Option<Kind>>,
}

impl std::fmt::Debug for Language {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Language")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// The grammar and the highlight query of a language name.
fn spec(name: &str) -> Option<(tree_sitter::Language, String)> {
    let one = |l: tree_sitter_language::LanguageFn, q: &str| Some((l.into(), q.to_string()));
    match name {
        "rust" => one(tree_sitter_rust::LANGUAGE, tree_sitter_rust::HIGHLIGHTS_QUERY),
        "javascript" => one(
            tree_sitter_javascript::LANGUAGE,
            &format!(
                "{}\n{}",
                tree_sitter_javascript::HIGHLIGHT_QUERY,
                tree_sitter_javascript::JSX_HIGHLIGHT_QUERY
            ),
        ),
        // TypeScript adds to the queries of JavaScript, its own first.
        "typescript" => one(
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
            &format!(
                "{}\n{}",
                tree_sitter_typescript::HIGHLIGHTS_QUERY,
                tree_sitter_javascript::HIGHLIGHT_QUERY
            ),
        ),
        "tsx" => one(
            tree_sitter_typescript::LANGUAGE_TSX,
            &format!(
                "{}\n{}\n{}",
                tree_sitter_typescript::HIGHLIGHTS_QUERY,
                tree_sitter_javascript::HIGHLIGHT_QUERY,
                tree_sitter_javascript::JSX_HIGHLIGHT_QUERY
            ),
        ),
        "json" => one(tree_sitter_json::LANGUAGE, tree_sitter_json::HIGHLIGHTS_QUERY),
        "python" => one(tree_sitter_python::LANGUAGE, tree_sitter_python::HIGHLIGHTS_QUERY),
        "go" => one(tree_sitter_go::LANGUAGE, tree_sitter_go::HIGHLIGHTS_QUERY),
        "c" => one(tree_sitter_c::LANGUAGE, tree_sitter_c::HIGHLIGHT_QUERY),
        "cpp" => one(
            tree_sitter_cpp::LANGUAGE,
            &format!(
                "{}\n{}",
                tree_sitter_cpp::HIGHLIGHT_QUERY,
                tree_sitter_c::HIGHLIGHT_QUERY
            ),
        ),
        "csharp" => one(
            tree_sitter_c_sharp::LANGUAGE,
            tree_sitter_c_sharp::HIGHLIGHTS_QUERY,
        ),
        "java" => one(tree_sitter_java::LANGUAGE, tree_sitter_java::HIGHLIGHTS_QUERY),
        "html" => one(tree_sitter_html::LANGUAGE, tree_sitter_html::HIGHLIGHTS_QUERY),
        "css" => one(tree_sitter_css::LANGUAGE, tree_sitter_css::HIGHLIGHTS_QUERY),
        "markdown" => one(tree_sitter_md::LANGUAGE, tree_sitter_md::HIGHLIGHT_QUERY_BLOCK),
        "yaml" => one(tree_sitter_yaml::LANGUAGE, tree_sitter_yaml::HIGHLIGHTS_QUERY),
        "toml" => one(
            tree_sitter_toml_ng::LANGUAGE,
            tree_sitter_toml_ng::HIGHLIGHTS_QUERY,
        ),
        "sql" => one(tree_sitter_sequel::LANGUAGE, tree_sitter_sequel::HIGHLIGHTS_QUERY),
        "bash" => one(tree_sitter_bash::LANGUAGE, tree_sitter_bash::HIGHLIGHT_QUERY),
        "powershell" => one(
            tree_sitter_powershell::LANGUAGE,
            tree_sitter_powershell::HIGHLIGHTS_QUERY,
        ),
        _ => None,
    }
}

/// The languages coloured by a tree, by name.
pub const NAMES: [&str; 19] = [
    "rust",
    "javascript",
    "typescript",
    "tsx",
    "json",
    "python",
    "go",
    "c",
    "cpp",
    "csharp",
    "java",
    "html",
    "css",
    "markdown",
    "yaml",
    "toml",
    "sql",
    "bash",
    "powershell",
];

/// The name of the language of a file extension or a language name.
#[must_use]
pub fn name_of(language: &str) -> Option<&'static str> {
    let lower = language.trim().trim_start_matches('.').to_ascii_lowercase();
    Some(match lower.as_str() {
        "rs" | "rust" => "rust",
        "js" | "mjs" | "cjs" | "jsx" | "javascript" | "javascriptreact" => "javascript",
        "ts" | "mts" | "cts" | "typescript" => "typescript",
        "tsx" | "typescriptreact" => "tsx",
        "json" | "jsonc" | "json5" => "json",
        "py" | "pyw" | "pyi" | "python" => "python",
        "go" | "golang" => "go",
        "c" | "h" => "c",
        "cpp" | "cc" | "cxx" | "c++" | "hpp" | "hh" | "hxx" | "ino" => "cpp",
        "cs" | "csharp" | "c#" => "csharp",
        "java" => "java",
        "html" | "htm" | "xhtml" | "vue" | "svelte" => "html",
        "css" | "scss" | "less" => "css",
        "md" | "markdown" | "mdx" => "markdown",
        "yml" | "yaml" => "yaml",
        "toml" => "toml",
        "sql" => "sql",
        "sh" | "bash" | "zsh" | "shell" | "shellscript" => "bash",
        "ps1" | "psm1" | "psd1" | "powershell" | "pwsh" => "powershell",
        _ => return None,
    })
}

/// The language of a file extension or a language name, loaded once.
/// `None` when it has no grammar or its query does not read.
#[must_use]
pub fn language(language: &str) -> Option<&'static Language> {
    static LOADED: OnceLock<std::sync::Mutex<HashMap<&'static str, Option<&'static Language>>>> =
        OnceLock::new();
    let name = name_of(language)?;
    let loaded = LOADED.get_or_init(Default::default);
    let mut loaded = loaded.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    *loaded.entry(name).or_insert_with(|| {
        let (grammar, source) = spec(name)?;
        let query = Query::new(&grammar, &source)
            .inspect_err(|e| tracing::warn!(language = name, error = %e, "highlight query does not read"))
            .ok()?;
        let kinds = query.capture_names().iter().map(|n| kind_of_capture(n)).collect();
        // Loaded once and kept for the life of the application.
        Some(&*Box::leak(Box::new(Language {
            name,
            grammar,
            query,
            kinds,
        })))
    })
}

/// The colours of a text being edited: its tree is kept, and the next
/// text is parsed from it.
pub struct Highlighter {
    language: &'static Language,
    parser: Parser,
    last: Option<(Tree, String)>,
}

impl std::fmt::Debug for Highlighter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Highlighter")
            .field("language", &self.language.name)
            .finish_non_exhaustive()
    }
}

/// Where `at` (a byte of `text`) is: row and byte column.
fn point_at(text: &str, at: usize) -> Point {
    let before = &text.as_bytes()[..at];
    let row = before.split(|b| *b == b'\n').count() - 1;
    let column = before
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(at, |nl| at - nl - 1);
    Point { row, column }
}

/// The change from `old` to `new`: what they share at both ends is kept.
fn edit_between(old: &str, new: &str) -> Option<InputEdit> {
    let (a, b) = (old.as_bytes(), new.as_bytes());
    let prefix = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    if prefix == a.len() && prefix == b.len() {
        return None;
    }
    let max = a.len().min(b.len()) - prefix;
    let suffix = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take(max)
        .take_while(|(x, y)| x == y)
        .count();
    let start = prefix;
    let (old_end, new_end) = (a.len() - suffix, b.len() - suffix);
    Some(InputEdit {
        start_byte: start,
        old_end_byte: old_end,
        new_end_byte: new_end,
        start_position: point_at(old, start),
        old_end_position: point_at(old, old_end),
        new_end_position: point_at(new, new_end),
    })
}

impl Highlighter {
    /// The colours of texts in `language` (an extension or a name).
    #[must_use]
    pub fn new(language: &str) -> Option<Self> {
        let language = self::language(language)?;
        let mut parser = Parser::new();
        parser.set_language(&language.grammar).ok()?;
        Some(Self {
            language,
            parser,
            last: None,
        })
    }

    /// The name of its language.
    #[must_use]
    pub fn language(&self) -> &'static str {
        self.language.name
    }

    /// The tokens of each line of `text` (lines split on `\n`, a `\r`
    /// before it left out); `None` when the text is too large or does not
    /// parse.
    pub fn highlight(&mut self, text: &str) -> Option<Vec<Vec<Token>>> {
        if text.len() > MAX_BYTES {
            self.last = None;
            return None;
        }
        let old = match self.last.take() {
            Some((mut tree, old)) => edit_between(&old, text).map(|edit| {
                tree.edit(&edit);
                tree
            }),
            None => None,
        };
        let tree = self.parser.parse(text, old.as_ref())?;
        let lines = tokens(self.language, &tree, text);
        self.last = Some((tree, text.to_string()));
        Some(lines)
    }
}

/// The tokens of each line of `text`, read from its `tree`.
fn tokens(language: &Language, tree: &Tree, text: &str) -> Vec<Vec<Token>> {
    let mut captures: Vec<(usize, usize, usize, Kind)> = Vec::new();
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&language.query, tree.root_node(), text.as_bytes());
    while let Some(m) = matches.next() {
        for c in m.captures() {
            if let Some(kind) = language.kinds.get(c.index as usize).copied().flatten() {
                let node = c.node;
                if node.end_byte() > node.start_byte() {
                    captures.push((node.start_byte(), node.end_byte(), m.pattern_index, kind));
                }
            }
        }
    }
    // Outer pieces first, then inner ones over them; on the same piece the
    // first pattern of the query wins, so it is painted last.
    captures.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(b.2.cmp(&a.2)));
    let mut kinds: Vec<Option<Kind>> = vec![None; text.len()];
    for (start, end, _, kind) in captures {
        for k in &mut kinds[start.min(text.len())..end.min(text.len())] {
            *k = Some(kind);
        }
    }
    let mut lines = Vec::new();
    let mut offset = 0;
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let mut tokens: Vec<Token> = Vec::new();
        for (i, kind) in kinds[offset..offset + line.len()].iter().enumerate() {
            let Some(kind) = *kind else { continue };
            match tokens.last_mut() {
                Some((range, k)) if *k == kind && range.end == i => range.end = i + 1,
                _ => tokens.push((i..i + 1, kind)),
            }
        }
        // A token ends on a character.
        for (range, _) in &mut tokens {
            while range.end < line.len() && !line.is_char_boundary(range.end) {
                range.end += 1;
            }
            while range.start > 0 && !line.is_char_boundary(range.start) {
                range.start -= 1;
            }
        }
        lines.push(tokens);
        offset += line.len()
            + if text[offset + line.len()..].starts_with('\r') {
                2
            } else {
                1
            };
        offset = offset.min(text.len());
    }
    lines
}

/// The tokens of each line of `code` in `language`, parsed once.
#[must_use]
pub fn highlight(code: &str, language: &str) -> Option<Vec<Vec<Token>>> {
    Highlighter::new(language)?.highlight(code)
}

#[cfg(test)]
mod tests;
