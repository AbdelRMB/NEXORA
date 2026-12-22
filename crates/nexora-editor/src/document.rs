//! A text being edited: its cursors, the commands of an editor and their
//! history (undo, redo).

use std::ops::Range;

use crate::buffer::{Buffer, Edit, LineEnding, Mapping, Pos, normalized};

/// A cursor: where it is (`head`) and where its selection started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    /// The start of the selection; equal to `head` without one.
    pub anchor: Pos,
    /// The cursor itself.
    pub head: Pos,
    /// The column (in characters) kept while moving up and down.
    pub goal: Option<usize>,
}

impl Cursor {
    /// A cursor at `pos`, without a selection.
    #[must_use]
    pub const fn at(pos: Pos) -> Self {
        Self {
            anchor: pos,
            head: pos,
            goal: None,
        }
    }

    /// The selection from `anchor` to `head`.
    #[must_use]
    pub const fn select(anchor: Pos, head: Pos) -> Self {
        Self {
            anchor,
            head,
            goal: None,
        }
    }

    /// The selection, in order.
    #[must_use]
    pub fn range(&self) -> Range<Pos> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    /// Whether something is selected.
    #[must_use]
    pub fn has_selection(&self) -> bool {
        self.anchor != self.head
    }
}

/// How an edit is grouped with the one before in the history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Letters typed: grouped by word.
    Typing,
    /// Characters removed one by one.
    Deleting,
    /// Anything else: alone.
    Other,
}

#[derive(Clone, Debug)]
struct Step {
    /// Each edit made, with the edits that undo it.
    batches: Vec<(Vec<Edit>, Vec<Edit>)>,
    before: Vec<Cursor>,
    after: Vec<Cursor>,
    kind: Kind,
    id: u64,
}

/// How the lines are indented.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Indent {
    /// With tabs rather than spaces.
    pub tabs: bool,
    /// Columns of a level.
    pub size: usize,
}

impl Default for Indent {
    fn default() -> Self {
        Self { tabs: false, size: 4 }
    }
}

impl Indent {
    /// One level.
    #[must_use]
    pub fn unit(&self) -> String {
        if self.tabs {
            "\t".to_string()
        } else {
            " ".repeat(self.size)
        }
    }

    /// The indentation most lines of `buffer` use, `fallback` when none.
    #[must_use]
    pub fn detect(buffer: &Buffer, fallback: Self) -> Self {
        let (mut tabs, mut spaces) = (0usize, 0usize);
        let mut widths = [0usize; 9];
        let mut previous = 0usize;
        for line in buffer.lines().iter().take(10_000) {
            if line.trim().is_empty() {
                continue;
            }
            if line.starts_with('\t') {
                tabs += 1;
                continue;
            }
            let width = line.len() - line.trim_start_matches(' ').len();
            if width > 0 {
                spaces += 1;
            }
            let step = width.abs_diff(previous);
            if (2..=8).contains(&step) {
                widths[step] += 1;
            }
            previous = width;
        }
        if tabs > spaces {
            return Self {
                tabs: true,
                size: fallback.size,
            };
        }
        if spaces == 0 {
            return fallback;
        }
        let size = (2..=8)
            .max_by_key(|w| (widths[*w], *w == fallback.size))
            .unwrap_or(4);
        Self { tabs: false, size }
    }
}

/// The comments of a language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Comments {
    /// The start of a line comment (`//`, `#`, `--`).
    pub line: Option<&'static str>,
    /// A block comment, for languages without line comments.
    pub block: Option<(&'static str, &'static str)>,
}

impl Comments {
    /// The comments of a language (a name or an extension).
    #[must_use]
    pub fn of(language: &str) -> Self {
        let line = |s| Self {
            line: Some(s),
            block: None,
        };
        let block = |a, b| Self {
            line: None,
            block: Some((a, b)),
        };
        match language.to_ascii_lowercase().as_str() {
            "rs" | "rust" | "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx" | "c" | "h" | "cpp" | "hpp"
            | "cc" | "cs" | "java" | "kt" | "swift" | "go" | "scala" | "dart" | "php" | "jsonc" | "scss"
            | "less" | "zig" | "proto" => line("//"),
            "py" | "python" | "sh" | "bash" | "zsh" | "ps1" | "psm1" | "rb" | "toml" | "yaml" | "yml"
            | "dockerfile" | "makefile" | "r" | "pl" | "ini" | "properties" | "env" | "gitignore"
            | "editorconfig" | "conf" | "cmake" | "nix" => line("#"),
            "sql" | "lua" | "hs" | "elm" => line("--"),
            "bat" | "cmd" => line("REM "),
            "vb" | "vbs" => line("'"),
            "html" | "htm" | "xml" | "svg" | "md" | "markdown" | "vue" | "svelte" => block("<!--", "-->"),
            "css" => block("/*", "*/"),
            _ => Self::default(),
        }
    }
}

/// The pairs closed by themselves.
const PAIRS: [(char, char); 6] = [
    ('(', ')'),
    ('[', ']'),
    ('{', '}'),
    ('"', '"'),
    ('\'', '\''),
    ('`', '`'),
];

/// Whether `c` belongs to a word.
#[must_use]
pub fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The width of a line start in columns, tabs counting `tab`.
fn columns(text: &str, tab: usize) -> usize {
    text.chars()
        .fold(0, |n, c| if c == '\t' { n + tab - n % tab } else { n + 1 })
}

/// A text being edited.
#[derive(Clone, Debug)]
pub struct Document {
    buffer: Buffer,
    cursors: Vec<Cursor>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    next_id: u64,
    /// The history step saved last.
    saved: u64,
    sealed: bool,
    /// The first line changed since [`Document::take_changed`].
    changed: Option<usize>,
    /// How a new level is indented.
    pub indent: Indent,
    /// The comments of the language.
    pub comments: Comments,
    /// Closes the brackets and quotes typed.
    pub auto_close: bool,
}

impl Document {
    /// The text `text`, as read from a file, unchanged.
    #[must_use]
    pub fn new(text: &str) -> Self {
        let buffer = Buffer::new(text);
        let indent = Indent::detect(&buffer, Indent::default());
        Self {
            buffer,
            cursors: vec![Cursor::at(Pos::default())],
            undo: Vec::new(),
            redo: Vec::new(),
            next_id: 1,
            saved: 0,
            sealed: false,
            changed: None,
            indent,
            comments: Comments::default(),
            auto_close: true,
        }
    }

    /// The text.
    #[must_use]
    pub const fn buffer(&self) -> &Buffer {
        &self.buffer
    }

    /// The text as written in the file.
    #[must_use]
    pub fn text(&self) -> String {
        self.buffer.text()
    }

    /// The cursors, in order, none overlapping.
    #[must_use]
    pub fn cursors(&self) -> &[Cursor] {
        &self.cursors
    }

    /// The last cursor added, which the view follows.
    #[must_use]
    pub fn main(&self) -> Cursor {
        self.cursors[self.cursors.len() - 1]
    }

    fn current_id(&self) -> u64 {
        self.undo.last().map_or(0, |s| s.id)
    }

    /// Whether the text differs from the one saved.
    #[must_use]
    pub fn is_modified(&self) -> bool {
        self.current_id() != self.saved
    }

    /// Notes that the text is saved as it is now.
    pub fn mark_saved(&mut self) {
        self.saved = self.current_id();
        self.sealed = true;
    }

    /// Replaces the whole text (read again from the disk), saved as is.
    pub fn reload(&mut self, text: &str) {
        let read = Buffer::new(text);
        let end = self.buffer.end();
        self.edit(
            &[Edit::new(Pos::default()..end, read.lines().join("\n"))],
            Kind::Other,
        );
        self.buffer.set_ending(read.ending());
        self.mark_saved();
    }

    /// Replaces the whole text by changes not saved (a copy kept when
    /// NEXORA ended): the file differs from it, Ctrl+Z gives the file back.
    pub fn restore(&mut self, text: &str) {
        let restored = Buffer::new(text);
        let end = self.buffer.end();
        self.edit(
            &[Edit::new(Pos::default()..end, restored.lines().join("\n"))],
            Kind::Other,
        );
    }

    /// Changes the line endings written.
    pub fn set_ending(&mut self, ending: LineEnding) {
        self.buffer.set_ending(ending);
        // Saving now changes the file.
        self.saved = u64::MAX;
    }

    /// Puts the cursors, merged and in order.
    pub fn set_cursors(&mut self, cursors: Vec<Cursor>) {
        self.cursors = cursors;
        self.clip_cursors();
        self.sealed = true;
    }

    fn clip_cursors(&mut self) {
        for c in &mut self.cursors {
            c.anchor = self.buffer.clip(c.anchor);
            c.head = self.buffer.clip(c.head);
        }
        if self.cursors.is_empty() {
            self.cursors.push(Cursor::at(Pos::default()));
        }
        let main = self.main();
        self.cursors.sort_by_key(|c| c.range().start);
        let mut merged: Vec<Cursor> = Vec::with_capacity(self.cursors.len());
        for c in self.cursors.drain(..) {
            match merged.last_mut() {
                Some(last)
                    if c.range().start < last.range().end
                        || (c.range().start == last.range().end
                            && !c.has_selection()
                            && !last.has_selection()) =>
                {
                    let (start, end) = (last.range().start, last.range().end.max(c.range().end));
                    *last = if last.head < last.anchor {
                        Cursor::select(end, start)
                    } else {
                        Cursor::select(start, end)
                    };
                }
                _ => merged.push(c),
            }
        }
        // The main cursor stays last.
        if let Some(i) = merged
            .iter()
            .position(|c| c.range().contains(&main.head) || c.head == main.head)
        {
            let c = merged.remove(i);
            merged.push(c);
        }
        self.cursors = merged;
    }

    /// Applies `edits` as one step of the history, then puts the cursors
    /// where `place` says (from the mapping of the edits).
    fn edit_with(
        &mut self,
        edits: &[Edit],
        kind: Kind,
        place: impl FnOnce(&Mapping, &[Cursor]) -> Vec<Cursor>,
    ) {
        let edits: Vec<Edit> = normalized(&self.buffer, edits);
        if edits.is_empty() {
            return;
        }
        let before = self.cursors.clone();
        self.touched(&edits);
        let undo = self.buffer.apply(&edits);
        let mapping = Mapping::new(&edits);
        self.cursors = place(&mapping, &before);
        self.clip_cursors();
        self.redo.clear();
        let after = self.cursors.clone();
        let joins = !self.sealed
            && kind != Kind::Other
            && self
                .undo
                .last()
                .is_some_and(|s| s.kind == kind && s.after == before)
            && self.current_id() != self.saved
            && !(kind == Kind::Typing && edits.iter().any(|e| e.text.contains(|c: char| c.is_whitespace())));
        if joins && let Some(last) = self.undo.last_mut() {
            last.batches.push((edits, undo));
            last.after = after;
        } else {
            self.next_id += 1;
            self.undo.push(Step {
                batches: vec![(edits, undo)],
                before,
                after,
                kind,
                id: self.next_id,
            });
        }
        self.sealed = false;
    }

    fn touched(&mut self, edits: &[Edit]) {
        if let Some(first) = edits.iter().map(|e| e.range.start.line).min() {
            self.changed = Some(self.changed.map_or(first, |c| c.min(first)));
        }
    }

    /// The first line changed since the last call, if any: what is above it
    /// is as it was.
    pub fn take_changed(&mut self) -> Option<usize> {
        self.changed.take()
    }

    /// Applies `edits`; each cursor follows the text around it.
    pub fn edit(&mut self, edits: &[Edit], kind: Kind) {
        self.edit_with(edits, kind, |m, cursors| {
            cursors
                .iter()
                .map(|c| Cursor::select(m.map(c.anchor, true), m.map(c.head, true)))
                .collect()
        });
    }

    /// Moves the text `range` to `to` (copies it with `copy`), selected
    /// there; false when `to` is inside it.
    pub fn move_text(&mut self, range: Range<Pos>, to: Pos, copy: bool) -> bool {
        let range = self.buffer.clip(range.start)..self.buffer.clip(range.end);
        let to = self.buffer.clip(to);
        if range.is_empty() || (range.start <= to && to <= range.end) {
            return false;
        }
        let text = self.buffer.slice(range.clone());
        let mut edits = vec![Edit::insert(to, text)];
        if !copy {
            edits.push(Edit::new(range, ""));
        }
        self.edit_with(&edits, Kind::Other, |m, _| {
            vec![Cursor::select(m.map(to, false), m.map(to, true))]
        });
        true
    }

    /// Undoes the last step; false when there is none.
    pub fn undo(&mut self) -> bool {
        let Some(step) = self.undo.pop() else {
            return false;
        };
        for (_, undo) in step.batches.iter().rev() {
            self.touched(undo);
            self.buffer.apply(undo);
        }
        self.cursors.clone_from(&step.before);
        self.clip_cursors();
        self.redo.push(step);
        self.sealed = true;
        true
    }

    /// Does again the last step undone.
    pub fn redo(&mut self) -> bool {
        let Some(step) = self.redo.pop() else {
            return false;
        };
        for (redo, _) in &step.batches {
            self.touched(redo);
            self.buffer.apply(redo);
        }
        self.cursors.clone_from(&step.after);
        self.clip_cursors();
        self.undo.push(step);
        self.sealed = true;
        true
    }

    // ----- Typing -----

    /// Types `text` at every cursor, replacing the selections.
    pub fn insert(&mut self, text: &str) {
        let close = self.closing(text);
        let mut edits = Vec::new();
        let mut skip = Vec::new();
        let mut paired = Vec::new();
        for (i, c) in self.cursors.iter().enumerate() {
            let range = c.range();
            if let Some((open, closer)) = close {
                let next = self.buffer.char_after(range.end);
                if !c.has_selection() && Some(open) == next && open == closer {
                    // Over its own closing quote.
                    skip.push(i);
                    continue;
                }
                if c.has_selection() && open != closer
                    || c.has_selection() && matches!(open, '"' | '\'' | '`')
                {
                    edits.push(Edit::insert(range.start, open.to_string()));
                    edits.push(Edit::insert(range.end, closer.to_string()));
                    continue;
                }
                if !c.has_selection() && self.may_close(range.start, open, closer) {
                    edits.push(Edit::insert(range.start, format!("{open}{closer}")));
                    paired.push(i);
                    continue;
                }
            } else if let Some(ch) = single(text)
                && !c.has_selection()
                && PAIRS.iter().any(|(_, close)| *close == ch)
                && self.buffer.char_after(range.start) == Some(ch)
                && self.auto_close
            {
                skip.push(i);
                continue;
            }
            edits.push(Edit::new(range, text));
        }
        let wrapped = close.is_some_and(|_| self.cursors.iter().any(Cursor::has_selection));
        self.edit_with(&edits, Kind::Typing, |m, cursors| {
            cursors
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    if skip.contains(&i) {
                        let at = m.map(c.head, true);
                        let at = Pos::new(at.line, at.col + 1);
                        return Cursor::at(at);
                    }
                    if wrapped && c.has_selection() {
                        let r = c.range();
                        return Cursor::select(m.map(r.start, true), m.map(r.end, false));
                    }
                    let at = m.map(c.range().end, true);
                    if paired.contains(&i) {
                        // Between the pair.
                        return Cursor::at(Pos::new(at.line, at.col.saturating_sub(1)));
                    }
                    Cursor::at(at)
                })
                .collect()
        });
        if !skip.is_empty() && self.cursors.len() == skip.len() {
            // Only moved over closing characters.
            let cursors = self
                .cursors
                .iter()
                .map(|c| Cursor::at(self.buffer.after(c.head)))
                .collect();
            self.cursors = cursors;
        }
    }

    /// The pair `text` opens, when it is closed by itself.
    fn closing(&self, text: &str) -> Option<(char, char)> {
        if !self.auto_close {
            return None;
        }
        let ch = single(text)?;
        PAIRS.iter().copied().find(|(open, _)| *open == ch)
    }

    /// Whether a pair typed at `at` gets its closing character.
    fn may_close(&self, at: Pos, open: char, close: char) -> bool {
        let next = self.buffer.char_after(at);
        let free_after =
            next.is_none_or(|c| c.is_whitespace() || matches!(c, ')' | ']' | '}' | ',' | ';' | ':'));
        if open != close {
            return free_after;
        }
        // A quote after a letter is an apostrophe.
        let before = self.buffer.char_before(at);
        free_after && before.is_none_or(|c| !is_word(c) && c != open)
    }

    /// Breaks the line at every cursor, keeping the indentation, one level
    /// more after an opening bracket.
    pub fn newline(&mut self) {
        let unit = self.indent.unit();
        let mut edits = Vec::new();
        let mut places = Vec::new();
        for c in &self.cursors {
            let range = c.range();
            let line = self.buffer.line(range.start.line);
            let indent: String = line[..range.start.col]
                .chars()
                .take_while(|c| *c == ' ' || *c == '\t')
                .collect();
            let before = line[..range.start.col].trim_end().chars().next_back();
            let after = self.buffer.line(range.end.line)[range.end.col..]
                .trim_start()
                .chars()
                .next();
            let opens = matches!(before, Some('(' | '[' | '{'));
            let closes = opens
                && matches!(
                    (before, after),
                    (Some('('), Some(')')) | (Some('['), Some(']')) | (Some('{'), Some('}'))
                );
            // Spaces left at the end of the line go.
            let trimmed = line[..range.start.col].trim_end_matches([' ', '\t']).len();
            let start = if trimmed >= indent.len() {
                Pos::new(range.start.line, trimmed)
            } else {
                range.start
            };
            let inner = if opens {
                format!("{indent}{unit}")
            } else {
                indent.clone()
            };
            let text = if closes {
                format!("\n{inner}\n{indent}")
            } else {
                format!("\n{inner}")
            };
            places.push(inner.len());
            edits.push(Edit::new(start..range.end, text));
        }
        self.edit_with(&edits, Kind::Other, |m, cursors| {
            cursors
                .iter()
                .zip(&places)
                .map(|(c, width)| {
                    let start = m.map(c.range().start, false);
                    Cursor::at(Pos::new(start.line + 1, *width))
                })
                .collect()
        });
    }

    /// Removes the character before each cursor, or the selections; in
    /// the indentation, back to the previous level; inside an empty pair,
    /// both characters.
    pub fn backspace(&mut self) {
        let tab = self.indent.size;
        let edits: Vec<Edit> = self
            .cursors
            .iter()
            .map(|c| {
                if c.has_selection() {
                    return Edit::new(c.range(), "");
                }
                let at = c.head;
                let line = self.buffer.line(at.line);
                let head = &line[..at.col];
                if !self.indent.tabs && at.col > 0 && head.bytes().all(|b| b == b' ') {
                    let width = columns(head, tab);
                    let to = (width - 1) / tab * tab;
                    return Edit::new(Pos::new(at.line, to)..at, "");
                }
                let before = self.buffer.before(at);
                let (prev, next) = (self.buffer.char_before(at), self.buffer.char_after(at));
                if self.auto_close
                    && let (Some(p), Some(n)) = (prev, next)
                    && PAIRS.contains(&(p, n))
                {
                    return Edit::new(before..self.buffer.after(at), "");
                }
                Edit::new(before..at, "")
            })
            .collect();
        self.edit(&edits, Kind::Deleting);
    }

    /// Removes the character after each cursor, or the selections.
    pub fn delete(&mut self) {
        let edits: Vec<Edit> = self
            .cursors
            .iter()
            .map(|c| {
                if c.has_selection() {
                    Edit::new(c.range(), "")
                } else {
                    Edit::new(c.head..self.buffer.after(c.head), "")
                }
            })
            .collect();
        self.edit(&edits, Kind::Deleting);
    }

    /// Removes the word before (`forward` false) or after each cursor.
    pub fn delete_word(&mut self, forward: bool) {
        let edits: Vec<Edit> = self
            .cursors
            .iter()
            .map(|c| {
                if c.has_selection() {
                    return Edit::new(c.range(), "");
                }
                let to = self.word_edge(c.head, forward);
                Edit::new(c.head.min(to)..c.head.max(to), "")
            })
            .collect();
        self.edit(&edits, Kind::Other);
    }

    /// Tab: indents the lines of a selection on several lines, otherwise
    /// inserts up to the next level.
    pub fn tab(&mut self) {
        if self
            .cursors
            .iter()
            .any(|c| c.range().start.line != c.range().end.line)
        {
            self.indent_lines(true);
            return;
        }
        let tab = self.indent.size;
        let edits: Vec<Edit> = self
            .cursors
            .iter()
            .map(|c| {
                let r = c.range();
                let text = if self.indent.tabs {
                    "\t".to_string()
                } else {
                    let width = columns(&self.buffer.line(r.start.line)[..r.start.col], tab);
                    " ".repeat(tab - width % tab)
                };
                Edit::new(r, text)
            })
            .collect();
        self.edit_with(&edits, Kind::Typing, |m, cursors| {
            cursors
                .iter()
                .map(|c| Cursor::at(m.map(c.range().end, true)))
                .collect()
        });
    }

    /// The lines touched by the cursors, each once, in order.
    fn touched_lines(&self) -> Vec<usize> {
        let mut lines: Vec<usize> = Vec::new();
        for c in &self.cursors {
            let r = c.range();
            let last = if r.end.col == 0 && r.end.line > r.start.line {
                r.end.line - 1
            } else {
                r.end.line
            };
            for l in r.start.line..=last {
                if lines.last().is_none_or(|x| *x < l) {
                    lines.push(l);
                }
            }
        }
        lines
    }

    /// Adds (`more`) or removes a level of indentation on the lines of the
    /// cursors.
    pub fn indent_lines(&mut self, more: bool) {
        let unit = self.indent.unit();
        let tab = self.indent.size;
        let edits: Vec<Edit> = self
            .touched_lines()
            .into_iter()
            .filter_map(|l| {
                let line = self.buffer.line(l);
                if more {
                    return (!line.trim().is_empty()).then(|| Edit::insert(Pos::new(l, 0), unit.clone()));
                }
                let width = if line.starts_with('\t') {
                    1
                } else {
                    line.bytes().take(tab).take_while(|b| *b == b' ').count()
                };
                (width > 0).then(|| Edit::new(Pos::new(l, 0)..Pos::new(l, width), ""))
            })
            .collect();
        self.edit_with(&edits, Kind::Other, |m, cursors| {
            cursors
                .iter()
                .map(|c| {
                    let keep = |p: Pos| if p.col == 0 { p } else { m.map(p, true) };
                    Cursor::select(keep(c.anchor), keep(c.head))
                })
                .collect()
        });
    }

    /// Comments the lines of the cursors, or uncomments them when they
    /// all are.
    pub fn toggle_comment(&mut self) {
        let lines = self.touched_lines();
        if let Some(mark) = self.comments.line {
            let shown: Vec<usize> = lines
                .iter()
                .copied()
                .filter(|l| !self.buffer.line(*l).trim().is_empty())
                .collect();
            let all = !shown.is_empty()
                && shown
                    .iter()
                    .all(|l| self.buffer.line(*l).trim_start().starts_with(mark.trim_end()));
            let edits: Vec<Edit> = if all {
                shown
                    .iter()
                    .map(|l| {
                        let line = self.buffer.line(*l);
                        let at = line.len() - line.trim_start().len();
                        let rest = &line[at + mark.trim_end().len()..];
                        let width = mark.trim_end().len() + usize::from(rest.starts_with(' '));
                        Edit::new(Pos::new(*l, at)..Pos::new(*l, at + width), "")
                    })
                    .collect()
            } else {
                let column = shown
                    .iter()
                    .map(|l| {
                        let line = self.buffer.line(*l);
                        line.len() - line.trim_start().len()
                    })
                    .min()
                    .unwrap_or(0);
                let space = if mark.ends_with(' ') { "" } else { " " };
                shown
                    .iter()
                    .map(|l| Edit::insert(Pos::new(*l, column), format!("{mark}{space}")))
                    .collect()
            };
            self.edit(&edits, Kind::Other);
        } else if let Some((open, close)) = self.comments.block {
            let (Some(first), Some(last)) = (lines.first().copied(), lines.last().copied()) else {
                return;
            };
            let (a, b) = (self.buffer.line(first), self.buffer.line(last));
            let start = a.len() - a.trim_start().len();
            let edits: Vec<Edit> = if a.trim_start().starts_with(open) && b.trim_end().ends_with(close) {
                let end = b.trim_end().len();
                let o = open.len() + usize::from(a[start + open.len()..].starts_with(' '));
                let c = close.len() + usize::from(b[..end - close.len()].ends_with(' '));
                vec![
                    Edit::new(Pos::new(first, start)..Pos::new(first, start + o), ""),
                    Edit::new(Pos::new(last, end - c)..Pos::new(last, end), ""),
                ]
            } else {
                vec![
                    Edit::insert(Pos::new(first, start), format!("{open} ")),
                    Edit::insert(Pos::new(last, b.trim_end().len()), format!(" {close}")),
                ]
            };
            self.edit(&edits, Kind::Other);
        }
    }

    /// Copies the lines of the cursors below them.
    pub fn duplicate_lines(&mut self) {
        let blocks = self.line_blocks();
        let edits: Vec<Edit> = blocks
            .iter()
            .map(|r| {
                let text = self
                    .buffer
                    .slice(Pos::new(r.start, 0)..Pos::new(r.end, self.buffer.line(r.end).len()));
                Edit::insert(
                    Pos::new(r.end, self.buffer.line(r.end).len()),
                    format!("\n{text}"),
                )
            })
            .collect();
        let shift: Vec<(usize, usize)> = blocks.iter().map(|r| (r.start, r.end - r.start + 1)).collect();
        self.edit_with(&edits, Kind::Other, |_, cursors| {
            // Each cursor goes down with its copy, by the lines added above.
            cursors
                .iter()
                .map(|c| {
                    let down = |p: Pos| {
                        let n: usize = shift.iter().filter(|(s, _)| *s <= p.line).map(|(_, n)| n).sum();
                        Pos::new(p.line + n, p.col)
                    };
                    Cursor::select(down(c.anchor), down(c.head))
                })
                .collect()
        });
    }

    /// The blocks of lines of the cursors, merged.
    fn line_blocks(&self) -> Vec<Range<usize>> {
        let mut blocks: Vec<Range<usize>> = Vec::new();
        for l in self.touched_lines() {
            match blocks.last_mut() {
                Some(b) if b.end + 1 == l => b.end = l,
                _ => blocks.push(l..l),
            }
        }
        blocks
    }

    /// Moves the lines of the cursors up or down by one.
    pub fn move_lines(&mut self, down: bool) {
        let blocks = self.line_blocks();
        let last = self.buffer.len() - 1;
        if blocks
            .iter()
            .any(|b| if down { b.end == last } else { b.start == 0 })
        {
            return;
        }
        let edits: Vec<Edit> = blocks
            .iter()
            .map(|b| {
                let (from, to) = if down {
                    (b.start, b.end + 1)
                } else {
                    (b.start - 1, b.end)
                };
                let lines: Vec<&str> = (from..=to).map(|l| self.buffer.line(l)).collect();
                let moved = if down {
                    let mut v = vec![lines[lines.len() - 1]];
                    v.extend(&lines[..lines.len() - 1]);
                    v
                } else {
                    let mut v = lines[1..].to_vec();
                    v.push(lines[0]);
                    v
                };
                Edit::new(
                    Pos::new(from, 0)..Pos::new(to, self.buffer.line(to).len()),
                    moved.join("\n"),
                )
            })
            .collect();
        let cursors: Vec<Cursor> = self
            .cursors
            .iter()
            .map(|c| {
                let go = |p: Pos| Pos::new(if down { p.line + 1 } else { p.line - 1 }, p.col);
                Cursor::select(go(c.anchor), go(c.head))
            })
            .collect();
        self.edit_with(&edits, Kind::Other, |_, _| cursors);
    }

    /// Removes the lines of the cursors.
    pub fn delete_lines(&mut self) {
        let last = self.buffer.len() - 1;
        let edits: Vec<Edit> = self
            .line_blocks()
            .iter()
            .map(|b| {
                if b.end < last {
                    Edit::new(Pos::new(b.start, 0)..Pos::new(b.end + 1, 0), "")
                } else if b.start > 0 {
                    let prev = self.buffer.line(b.start - 1).len();
                    Edit::new(Pos::new(b.start - 1, prev)..self.buffer.end(), "")
                } else {
                    Edit::new(Pos::default()..self.buffer.end(), "")
                }
            })
            .collect();
        self.edit_with(&edits, Kind::Other, |m, cursors| {
            cursors
                .iter()
                .map(|c| {
                    let at = m.map(Pos::new(c.range().start.line, 0), false);
                    Cursor::at(Pos::new(at.line, c.head.col))
                })
                .collect()
        });
    }

    // ----- Clipboard -----

    /// The text copied: the selections, one per line; without any, the
    /// whole lines of the cursors.
    #[must_use]
    pub fn copied(&self) -> (String, bool) {
        if self.cursors.iter().any(Cursor::has_selection) {
            let parts: Vec<String> = self
                .cursors
                .iter()
                .filter(|c| c.has_selection())
                .map(|c| self.buffer.slice(c.range()))
                .collect();
            return (parts.join("\n"), false);
        }
        let lines: Vec<&str> = self
            .touched_lines()
            .into_iter()
            .map(|l| self.buffer.line(l))
            .collect();
        (format!("{}\n", lines.join("\n")), true)
    }

    /// Removes what [`Document::copied`] gives.
    pub fn cut(&mut self) {
        if self.cursors.iter().any(Cursor::has_selection) {
            let edits: Vec<Edit> = self.cursors.iter().map(|c| Edit::new(c.range(), "")).collect();
            self.edit(&edits, Kind::Other);
        } else {
            self.delete_lines();
        }
    }

    /// Pastes `text`: one line per cursor when they match, whole lines
    /// above the cursors when it was copied as lines.
    pub fn paste(&mut self, text: &str, whole_lines: bool) {
        let text = text.replace("\r\n", "\n");
        let parts: Vec<&str> = text.split('\n').collect();
        let count = self.cursors.len();
        if count > 1 && parts.len() == count {
            let edits: Vec<Edit> = self
                .cursors
                .iter()
                .zip(&parts)
                .map(|(c, part)| Edit::new(c.range(), *part))
                .collect();
            self.edit_with(&edits, Kind::Other, |m, cursors| {
                cursors
                    .iter()
                    .map(|c| Cursor::at(m.map(c.range().end, true)))
                    .collect()
            });
            return;
        }
        if whole_lines && self.cursors.iter().all(|c| !c.has_selection()) {
            let edits: Vec<Edit> = self
                .cursors
                .iter()
                .map(|c| Edit::insert(Pos::new(c.head.line, 0), text.clone()))
                .collect();
            self.edit(&edits, Kind::Other);
            return;
        }
        let edits: Vec<Edit> = self
            .cursors
            .iter()
            .map(|c| Edit::new(c.range(), text.clone()))
            .collect();
        self.edit_with(&edits, Kind::Other, |m, cursors| {
            cursors
                .iter()
                .map(|c| Cursor::at(m.map(c.range().end, true)))
                .collect()
        });
    }

    // ----- Moving -----

    /// The edge of the word before (`forward` false) or after `pos`.
    #[must_use]
    pub fn word_edge(&self, pos: Pos, forward: bool) -> Pos {
        let b = &self.buffer;
        let step = |p: Pos| if forward { b.after(p) } else { b.before(p) };
        let look = |p: Pos| {
            if forward {
                b.char_after(p)
            } else {
                b.char_before(p)
            }
        };
        let mut p = pos;
        // A line break alone is a step.
        if look(p) == Some('\n') {
            return step(p);
        }
        while look(p).is_some_and(|c| c == ' ' || c == '\t') {
            p = step(p);
        }
        let class = |c: char| {
            if is_word(c) {
                0
            } else if c.is_whitespace() {
                1
            } else {
                2
            }
        };
        if let Some(first) = look(p).filter(|c| *c != '\n') {
            let k = class(first);
            while look(p).is_some_and(|c| c != '\n' && class(c) == k) {
                p = step(p);
            }
        }
        p
    }

    /// Moves every cursor with `to`; `extend` keeps the selection growing.
    pub fn move_cursors(&mut self, extend: bool, to: impl Fn(&Buffer, &Cursor) -> (Pos, Option<usize>)) {
        let cursors = self
            .cursors
            .iter()
            .map(|c| {
                let (head, goal) = to(&self.buffer, c);
                Cursor {
                    anchor: if extend { c.anchor } else { head },
                    head,
                    goal,
                }
            })
            .collect();
        self.set_cursors(cursors);
    }

    /// One character left or right; without `extend`, a selection
    /// collapses to its side.
    pub fn move_char(&mut self, forward: bool, extend: bool) {
        self.move_cursors(extend, |b, c| {
            if !extend && c.has_selection() {
                let r = c.range();
                return (if forward { r.end } else { r.start }, None);
            }
            (
                if forward {
                    b.after(c.head)
                } else {
                    b.before(c.head)
                },
                None,
            )
        });
    }

    /// One word left or right.
    pub fn move_word(&mut self, forward: bool, extend: bool) {
        let doc = self.clone();
        self.move_cursors(extend, |_, c| (doc.word_edge(c.head, forward), None));
    }

    /// `lines` lines up (negative) or down, keeping the column.
    pub fn move_lines_by(&mut self, lines: isize, extend: bool) {
        let tab = self.indent.size;
        self.move_cursors(extend, |b, c| {
            let line = b.line(c.head.line);
            let goal = c.goal.unwrap_or_else(|| columns(&line[..c.head.col], tab));
            let target = c.head.line.saturating_add_signed(lines);
            if lines < 0 && c.head.line == 0 {
                return (Pos::default(), Some(0));
            }
            if target >= b.len() {
                return (b.end(), Some(goal));
            }
            (Pos::new(target, col_at(b.line(target), goal, tab)), Some(goal))
        });
    }

    /// The start of the line: after the indentation, then the very start.
    pub fn home(&mut self, extend: bool) {
        self.move_cursors(extend, |b, c| {
            let line = b.line(c.head.line);
            let first = line.len() - line.trim_start().len();
            let col = if c.head.col == first { 0 } else { first };
            (Pos::new(c.head.line, col), None)
        });
    }

    /// The end of the line.
    pub fn end(&mut self, extend: bool) {
        self.move_cursors(extend, |b, c| {
            (Pos::new(c.head.line, b.line(c.head.line).len()), None)
        });
    }

    /// The start or the end of the text.
    pub fn edge(&mut self, last: bool, extend: bool) {
        self.move_cursors(extend, |b, _| (if last { b.end() } else { Pos::default() }, None));
    }

    /// Leaves only the main cursor, without selection when it had one
    /// alone.
    pub fn single_cursor(&mut self) {
        let main = self.main();
        if self.cursors.len() == 1 {
            self.set_cursors(vec![Cursor::at(main.head)]);
        } else {
            self.set_cursors(vec![main]);
        }
    }

    /// Selects everything.
    pub fn select_all(&mut self) {
        let end = self.buffer.end();
        self.set_cursors(vec![Cursor::select(Pos::default(), end)]);
    }

    /// Selects the lines of the cursors, one more each time.
    pub fn select_line(&mut self) {
        let last = self.buffer.len() - 1;
        let cursors = self
            .cursors
            .iter()
            .map(|c| {
                let r = c.range();
                let end = if r.end.line < last {
                    Pos::new(r.end.line + 1, 0)
                } else {
                    self.buffer.end()
                };
                let end = if c.has_selection()
                    && r.end.col == 0
                    && r.end.line > r.start.line
                    && r.end.line < last
                {
                    Pos::new(r.end.line + 1, 0)
                } else {
                    end
                };
                Cursor::select(Pos::new(r.start.line, 0), end)
            })
            .collect();
        self.set_cursors(cursors);
    }

    /// The word around `pos`.
    #[must_use]
    pub fn word_at(&self, pos: Pos) -> Range<Pos> {
        let line = self.buffer.line(pos.line);
        let pos = self.buffer.clip(pos);
        let start = line[..pos.col]
            .char_indices()
            .rev()
            .take_while(|(_, c)| is_word(*c))
            .last()
            .map_or(pos.col, |(i, _)| i);
        let end = line[pos.col..]
            .char_indices()
            .take_while(|(_, c)| is_word(*c))
            .last()
            .map_or(pos.col, |(i, c)| pos.col + i + c.len_utf8());
        Pos::new(pos.line, start)..Pos::new(pos.line, end)
    }

    /// Ctrl+D: selects the word of the main cursor, then adds a cursor on
    /// its next occurrence.
    pub fn add_next(&mut self) {
        let main = self.main();
        if !main.has_selection() {
            let word = self.word_at(main.head);
            if !word.is_empty() {
                let mut cursors = self.cursors.clone();
                let last = cursors.len() - 1;
                cursors[last] = Cursor::select(word.start, word.end);
                self.set_cursors(cursors);
            }
            return;
        }
        let needle = self.buffer.slice(main.range());
        if needle.contains('\n') {
            return;
        }
        let taken: Vec<Range<Pos>> = self.cursors.iter().map(Cursor::range).collect();
        let lines = self.buffer.len();
        for step in 0..=lines {
            let l = (main.range().end.line + step) % lines;
            let line = self.buffer.line(l);
            let from = if step == 0 { main.range().end.col } else { 0 };
            for (at, _) in line[from..].match_indices(needle.as_str()) {
                let r = Pos::new(l, from + at)..Pos::new(l, from + at + needle.len());
                if !taken.contains(&r) {
                    let mut cursors = self.cursors.clone();
                    cursors.push(Cursor::select(r.start, r.end));
                    self.set_cursors(cursors);
                    return;
                }
            }
        }
    }

    /// Adds a cursor on the line above or below the main one.
    pub fn add_cursor_vertically(&mut self, down: bool) {
        let tab = self.indent.size;
        let main = self.main();
        let line = if down {
            main.head.line + 1
        } else if main.head.line == 0 {
            return;
        } else {
            main.head.line - 1
        };
        if line >= self.buffer.len() {
            return;
        }
        let goal = main
            .goal
            .unwrap_or_else(|| columns(&self.buffer.line(main.head.line)[..main.head.col], tab));
        let at = Pos::new(line, col_at(self.buffer.line(line), goal, tab));
        let mut cursors = self.cursors.clone();
        cursors.push(Cursor {
            anchor: at,
            head: at,
            goal: Some(goal),
        });
        self.set_cursors(cursors);
    }

    /// A rectangle of cursors, from a drag with Alt: one per line, between
    /// two columns.
    pub fn select_columns(&mut self, from: Pos, to: Pos) {
        let tab = self.indent.size;
        let (a, b) = (
            columns(&self.buffer.line(from.line)[..self.buffer.clip(from).col], tab),
            columns(&self.buffer.line(to.line)[..self.buffer.clip(to).col], tab),
        );
        let lines = from.line.min(to.line)..=from.line.max(to.line);
        let step: Vec<usize> = if to.line >= from.line {
            lines.collect()
        } else {
            lines.rev().collect()
        };
        let cursors = step
            .into_iter()
            .map(|l| {
                let line = self.buffer.line(l);
                Cursor::select(
                    Pos::new(l, col_at(line, a, tab)),
                    Pos::new(l, col_at(line, b, tab)),
                )
            })
            .collect();
        self.set_cursors(cursors);
    }

    /// The bracket matching the one at or before the main cursor.
    #[must_use]
    pub fn matching_bracket(&self) -> Option<(Pos, Pos)> {
        let at = self.main().head;
        let pairs = [('(', ')'), ('[', ']'), ('{', '}')];
        let check = |p: Pos| -> Option<(Pos, Pos)> {
            let c = self.buffer.char_after(p)?;
            let (open, close, forward) = pairs.iter().find_map(|(o, cl)| {
                if c == *o {
                    Some((*o, *cl, true))
                } else if c == *cl {
                    Some((*o, *cl, false))
                } else {
                    None
                }
            })?;
            let mut depth = 0usize;
            let mut q = p;
            // Bounded: a few hundred thousand characters.
            for _ in 0..200_000 {
                let ch = self.buffer.char_after(q)?;
                if ch == open {
                    depth = if forward { depth + 1 } else { depth.checked_sub(1)? };
                } else if ch == close {
                    depth = if forward { depth.checked_sub(1)? } else { depth + 1 };
                }
                if depth == 0 && (ch == open || ch == close) && q != p {
                    return Some((p, q));
                }
                let next = if forward {
                    self.buffer.after(q)
                } else {
                    self.buffer.before(q)
                };
                if next == q {
                    return None;
                }
                q = next;
                if !forward && q == Pos::default() && self.buffer.char_after(q) != Some(open) {
                    return None;
                }
            }
            None
        };
        check(at).or_else(|| (at.col > 0).then(|| self.buffer.before(at)).and_then(check))
    }
}

/// The byte of `line` at column `goal` (tabs counting `tab`).
#[must_use]
pub fn col_at(line: &str, goal: usize, tab: usize) -> usize {
    let mut width = 0;
    for (i, c) in line.char_indices() {
        let next = if c == '\t' {
            width + tab - width % tab
        } else {
            width + 1
        };
        if next > goal {
            return i;
        }
        width = next;
    }
    line.len()
}

fn single(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let c = chars.next()?;
    chars.next().is_none().then_some(c)
}
