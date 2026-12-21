//! The text of a file being edited: its lines, the edits that change them
//! and how places move through an edit.
//!
//! Lines are split on `\n` only. A file written with `\r\n` everywhere is
//! read without the `\r` and written back with it; in a file that mixes
//! both, the `\r` stay in the text, so that saving gives the same bytes.

use std::ops::Range;

/// A place in the text: a line and a byte inside it, both from 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pos {
    /// The line.
    pub line: usize,
    /// The byte in the line, on a character boundary.
    pub col: usize,
}

impl Pos {
    /// `line`, `col`.
    #[must_use]
    pub const fn new(line: usize, col: usize) -> Self {
        Self { line, col }
    }
}

/// A change: the text of `range` replaced by `text`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// What is replaced, in the text before the change.
    pub range: Range<Pos>,
    /// What takes its place (`\n` between lines).
    pub text: String,
}

impl Edit {
    /// Replaces `range` by `text`.
    #[must_use]
    pub fn new(range: Range<Pos>, text: impl Into<String>) -> Self {
        Self {
            range,
            text: text.into(),
        }
    }

    /// Inserts `text` at `at`.
    #[must_use]
    pub fn insert(at: Pos, text: impl Into<String>) -> Self {
        Self::new(at..at, text)
    }
}

/// How the lines of a file end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    /// `\n`.
    Lf,
    /// `\r\n`.
    CrLf,
}

impl LineEnding {
    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
        }
    }

    const fn text(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
        }
    }
}

/// The end of `text` after `pos` moved over it.
fn end_of(start: Pos, text: &str) -> Pos {
    match text.rfind('\n') {
        None => Pos::new(start.line, start.col + text.len()),
        Some(last) => Pos::new(
            start.line + text.bytes().filter(|b| *b == b'\n').count(),
            text.len() - last - 1,
        ),
    }
}

/// The lines of a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Buffer {
    lines: Vec<String>,
    ending: LineEnding,
}

impl Default for Buffer {
    fn default() -> Self {
        Self::new("")
    }
}

impl Buffer {
    /// The text `text`, as read from a file.
    #[must_use]
    pub fn new(text: &str) -> Self {
        let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
        let breaks = lines.len() - 1;
        let crlf = breaks > 0 && lines[..breaks].iter().all(|l| l.ends_with('\r'));
        if crlf {
            for line in &mut lines[..breaks] {
                line.pop();
            }
        }
        Self {
            lines,
            ending: if crlf { LineEnding::CrLf } else { LineEnding::Lf },
        }
    }

    /// The text as it is written in the file.
    #[must_use]
    pub fn text(&self) -> String {
        self.lines.join(self.ending.text())
    }

    /// The end of the lines in the file.
    #[must_use]
    pub const fn ending(&self) -> LineEnding {
        self.ending
    }

    /// Changes the end of the lines written.
    pub fn set_ending(&mut self, ending: LineEnding) {
        if ending == LineEnding::CrLf {
            // Nothing written twice.
            for line in &mut self.lines {
                if line.ends_with('\r') {
                    line.pop();
                }
            }
        }
        self.ending = ending;
    }

    /// How many lines (at least one).
    #[must_use]
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// Never: a text has at least one line, maybe empty.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        false
    }

    /// The line `i`, empty past the end.
    #[must_use]
    pub fn line(&self, i: usize) -> &str {
        self.lines.get(i).map_or("", String::as_str)
    }

    /// The lines.
    #[must_use]
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// The end of the text.
    #[must_use]
    pub fn end(&self) -> Pos {
        let last = self.lines.len() - 1;
        Pos::new(last, self.lines[last].len())
    }

    /// `pos` inside the text, on a character boundary.
    #[must_use]
    pub fn clip(&self, pos: Pos) -> Pos {
        if pos.line >= self.lines.len() {
            return self.end();
        }
        let line = &self.lines[pos.line];
        let mut col = pos.col.min(line.len());
        while !line.is_char_boundary(col) {
            col -= 1;
        }
        Pos::new(pos.line, col)
    }

    /// The text between two places (`\n` between lines).
    #[must_use]
    pub fn slice(&self, range: Range<Pos>) -> String {
        let (start, end) = (self.clip(range.start), self.clip(range.end));
        if start >= end {
            return String::new();
        }
        if start.line == end.line {
            return self.lines[start.line][start.col..end.col].to_string();
        }
        let mut out = self.lines[start.line][start.col..].to_string();
        for line in &self.lines[start.line + 1..end.line] {
            out.push('\n');
            out.push_str(line);
        }
        out.push('\n');
        out.push_str(&self.lines[end.line][..end.col]);
        out
    }

    /// The character before `pos`, `\n` at the start of a line.
    #[must_use]
    pub fn char_before(&self, pos: Pos) -> Option<char> {
        let pos = self.clip(pos);
        if pos.col == 0 {
            return (pos.line > 0).then_some('\n');
        }
        self.lines[pos.line][..pos.col].chars().next_back()
    }

    /// The character after `pos`, `\n` at the end of a line.
    #[must_use]
    pub fn char_after(&self, pos: Pos) -> Option<char> {
        let pos = self.clip(pos);
        let line = &self.lines[pos.line];
        if pos.col == line.len() {
            return (pos.line + 1 < self.lines.len()).then_some('\n');
        }
        line[pos.col..].chars().next()
    }

    /// The place one character before `pos`, across lines.
    #[must_use]
    pub fn before(&self, pos: Pos) -> Pos {
        let pos = self.clip(pos);
        match self.char_before(pos) {
            None => pos,
            Some('\n') => Pos::new(pos.line - 1, self.lines[pos.line - 1].len()),
            Some(c) => Pos::new(pos.line, pos.col - c.len_utf8()),
        }
    }

    /// The place one character after `pos`, across lines.
    #[must_use]
    pub fn after(&self, pos: Pos) -> Pos {
        let pos = self.clip(pos);
        match self.char_after(pos) {
            None => pos,
            Some('\n') => Pos::new(pos.line + 1, 0),
            Some(c) => Pos::new(pos.line, pos.col + c.len_utf8()),
        }
    }

    /// Applies `edits`, which must not overlap (sorted here), and returns
    /// the edits that undo them, in the coordinates of the new text.
    pub fn apply(&mut self, edits: &[Edit]) -> Vec<Edit> {
        let kept = normalized(self, edits);
        let olds: Vec<String> = kept.iter().map(|e| self.slice(e.range.clone())).collect();
        for e in kept.iter().rev() {
            self.replace(&e.range, &e.text);
        }
        let map = Mapping::new(&kept);
        kept.iter()
            .zip(olds)
            .enumerate()
            .map(|(i, (e, old))| {
                let start = map.placed[i].0;
                Edit::new(start..end_of(start, &e.text), old)
            })
            .collect()
    }

    fn replace(&mut self, range: &Range<Pos>, text: &str) {
        let (start, end) = (range.start, range.end);
        let tail = self.lines[end.line][end.col..].to_string();
        let mut parts = text.split('\n');
        let first = parts.next().unwrap_or_default();
        let head = &mut self.lines[start.line];
        head.truncate(start.col);
        head.push_str(first);
        let rest: Vec<String> = parts.map(str::to_string).collect();
        if rest.is_empty() {
            self.lines[start.line].push_str(&tail);
            self.lines.drain(start.line + 1..=end.line);
        } else {
            let mut rest = rest;
            if let Some(last) = rest.last_mut() {
                last.push_str(&tail);
            }
            self.lines.splice(start.line + 1..=end.line, rest);
        }
    }
}

/// Where places go through a set of edits.
#[derive(Clone, Debug)]
pub struct Mapping {
    /// For each edit (sorted): its old range, its new start and end.
    placed: Vec<(Pos, Pos, Range<Pos>)>,
}

impl Mapping {
    /// The mapping of sorted edits that do not overlap.
    #[must_use]
    pub fn new(edits: &[Edit]) -> Self {
        let mut placed = Vec::with_capacity(edits.len());
        let mut done: Vec<(Pos, Pos, Range<Pos>)> = Vec::new();
        for e in edits {
            // After what an earlier edit inserted at the same place.
            let start = Self::shift(&done, e.range.start, true);
            let new_end = end_of(start, &e.text);
            done.push((start, new_end, e.range.clone()));
            placed.push((start, new_end, e.range.clone()));
        }
        Self { placed }
    }

    fn shift(done: &[(Pos, Pos, Range<Pos>)], pos: Pos, after: bool) -> Pos {
        // The last edit that starts at or before `pos`.
        let i = done.partition_point(|(_, _, old)| old.start <= pos);
        let Some((start, end, old)) = i.checked_sub(1).map(|i| &done[i]) else {
            return pos;
        };
        if pos < old.end || (pos == old.end && pos == old.start && !after) {
            // Inside the replaced text; an insertion keeps what is before it.
            return if after || pos > old.start { *end } else { *start };
        }
        if pos.line == old.end.line {
            Pos::new(end.line, end.col + (pos.col - old.end.col))
        } else {
            Pos::new(pos.line + end.line - old.end.line, pos.col)
        }
    }

    /// Where `pos` goes; at an insertion, `after` puts it after the text.
    #[must_use]
    pub fn map(&self, pos: Pos, after: bool) -> Pos {
        Self::shift(&self.placed, pos, after)
    }
}

/// `edits` inside the text and sorted; of overlapping edits, the first
/// is kept.
#[must_use]
pub fn normalized(buffer: &Buffer, edits: &[Edit]) -> Vec<Edit> {
    let mut edits: Vec<Edit> = edits
        .iter()
        .map(|e| {
            let (a, b) = (buffer.clip(e.range.start), buffer.clip(e.range.end));
            Edit::new(a.min(b)..a.max(b), e.text.clone())
        })
        .filter(|e| !(e.range.is_empty() && e.text.is_empty()))
        .collect();
    edits.sort_by_key(|e| (e.range.start, e.range.end));
    let mut kept: Vec<Edit> = Vec::with_capacity(edits.len());
    for e in edits {
        if kept.last().is_none_or(|k| k.range.end <= e.range.start) {
            kept.push(e);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn line_endings_are_kept() {
        for text in ["a\r\nb\r\n", "a\nb\n", "a\r\nb\n", "", "x", "a\r\n\r\n"] {
            assert_eq!(Buffer::new(text).text(), text, "{text:?}");
        }
        let b = Buffer::new("a\r\nb\r\n");
        assert_eq!((b.ending(), b.line(0), b.len()), (LineEnding::CrLf, "a", 3));
        let mut mixed = Buffer::new("a\r\nb\n");
        assert_eq!((mixed.ending(), mixed.line(0)), (LineEnding::Lf, "a\r"));
        mixed.set_ending(LineEnding::CrLf);
        assert_eq!(mixed.text(), "a\r\nb\r\n");
    }

    #[test]
    fn edits_change_the_text_and_give_their_undo() {
        let mut b = Buffer::new("one\ntwo\nthree");
        let undo = b.apply(&[
            Edit::insert(Pos::new(0, 0), "> "),
            Edit::new(Pos::new(1, 1)..Pos::new(2, 2), "W\nX"),
            Edit::insert(Pos::new(2, 5), "!"),
        ]);
        assert_eq!(b.text(), "> one\ntW\nXree!");
        b.apply(&undo);
        assert_eq!(b.text(), "one\ntwo\nthree");
    }

    #[test]
    fn places_move_through_edits() {
        let edits = [
            Edit::insert(Pos::new(0, 1), "ab\nc"),
            Edit::new(Pos::new(1, 0)..Pos::new(1, 2), ""),
        ];
        let m = Mapping::new(&edits);
        assert_eq!(m.map(Pos::new(0, 0), true), Pos::new(0, 0));
        assert_eq!(m.map(Pos::new(0, 1), true), Pos::new(1, 1));
        assert_eq!(m.map(Pos::new(0, 1), false), Pos::new(0, 1));
        assert_eq!(m.map(Pos::new(0, 3), true), Pos::new(1, 3));
        assert_eq!(m.map(Pos::new(1, 1), true), Pos::new(2, 0));
        assert_eq!(m.map(Pos::new(1, 5), true), Pos::new(2, 3));
        assert_eq!(m.map(Pos::new(4, 2), true), Pos::new(5, 2));
    }

    #[test]
    fn moving_one_character_crosses_lines_and_wide_characters() {
        let b = Buffer::new("é\nx");
        assert_eq!(b.after(Pos::new(0, 0)), Pos::new(0, 2));
        assert_eq!(b.after(Pos::new(0, 2)), Pos::new(1, 0));
        assert_eq!(b.before(Pos::new(1, 0)), Pos::new(0, 2));
        assert_eq!(b.clip(Pos::new(0, 1)), Pos::new(0, 0));
        assert_eq!(b.clip(Pos::new(9, 9)), Pos::new(1, 1));
        assert_eq!(b.slice(Pos::new(0, 0)..Pos::new(1, 1)), "é\nx");
    }

    fn edit_in(text: &str) -> impl Strategy<Value = Edit> + use<> {
        let b = Buffer::new(text);
        let lines: Vec<usize> = b.lines().iter().map(String::len).collect();
        let pos = move |n: usize, c: usize| {
            let line = n % lines.len();
            Pos::new(line, c % (lines[line] + 1))
        };
        let pos2 = pos.clone();
        (
            any::<usize>(),
            any::<usize>(),
            any::<usize>(),
            any::<usize>(),
            "[a-c\n]{0,4}",
        )
            .prop_map(move |(a, b, c, d, text)| {
                let (x, y) = (pos(a, b), pos2(c, d));
                Edit::new(x.min(y)..x.max(y), text)
            })
    }

    proptest! {
        #[test]
        fn fuzz_any_edits_are_undone(
            (text, edits) in "[a-c\n]{0,30}".prop_flat_map(|t| {
                (Just(t.clone()), proptest::collection::vec(edit_in(&t), 0..6))
            })
        ) {
            let mut b = Buffer::new(&text);
            let kept = normalized(&b, &edits);
            let undo = b.apply(&edits);
            // The same as applying them one by one, last first.
            let mut one = Buffer::new(&text);
            for e in kept.iter().rev() {
                one.apply(std::slice::from_ref(e));
            }
            prop_assert_eq!(b.text(), one.text());
            b.apply(&undo);
            prop_assert_eq!(b.text(), text);
        }
    }
}
