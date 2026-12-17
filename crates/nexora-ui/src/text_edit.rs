//! The editing model of a text field (one line, or several): text, selection, cursor moves
//! by grapheme and by word, and the input method (IME) protocol, which counts
//! in UTF-16 units. Pure: the text field of `nexora-widgets` draws it and
//! connects it to GPUI's `EntityInputHandler`.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

/// The state of a text field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditState {
    text: String,
    selection: Range<usize>,
    reversed: bool,
    marked: Option<Range<usize>>,
    max_len: Option<usize>,
    multiline: bool,
}

/// Unit of a cursor move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// One grapheme (a visible character, accents and emoji included).
    Grapheme,
    /// To the start of the previous or next word (Ctrl+arrow).
    Word,
    /// To the start or the end of the text (Home, End).
    All,
}

impl EditState {
    /// A field holding `text`, cursor at the end.
    #[must_use]
    pub fn new(text: &str) -> Self {
        let text = one_line(text);
        let end = text.len();
        Self {
            text,
            selection: end..end,
            ..Self::default()
        }
    }

    /// Keeps line breaks (a multi-line field); tabs become four spaces.
    #[must_use]
    pub fn with_multiline(mut self) -> Self {
        self.multiline = true;
        self
    }

    /// Whether line breaks are kept.
    #[must_use]
    pub fn is_multiline(&self) -> bool {
        self.multiline
    }

    /// The start and end of the line (between line breaks) holding `offset`.
    #[must_use]
    pub fn line_bounds(&self, offset: usize) -> Range<usize> {
        let offset = offset.min(self.text.len());
        let start = self.text[..offset].rfind('\n').map_or(0, |i| i + 1);
        let end = self.text[offset..]
            .find('\n')
            .map_or(self.text.len(), |i| offset + i);
        start..end
    }

    /// Limits the text to `max` characters (pasting or typing past it is cut).
    #[must_use]
    pub fn with_max_len(mut self, max: usize) -> Self {
        self.max_len = Some(max);
        self
    }

    /// The text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The selection, in bytes (empty: the cursor).
    #[must_use]
    pub fn selection(&self) -> Range<usize> {
        self.selection.clone()
    }

    /// The text being composed by the input method, in bytes.
    #[must_use]
    pub fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    /// The cursor: the moving end of the selection.
    #[must_use]
    pub fn cursor(&self) -> usize {
        if self.reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    /// The selected text.
    #[must_use]
    pub fn selected_text(&self) -> &str {
        &self.text[self.selection.clone()]
    }

    fn boundary(&self, from: usize, forward: bool, unit: Unit) -> usize {
        match (unit, forward) {
            (Unit::All, true) => self.text.len(),
            (Unit::All, false) => 0,
            (Unit::Grapheme, true) => self
                .text
                .grapheme_indices(true)
                .map(|(i, _)| i)
                .find(|i| *i > from)
                .unwrap_or(self.text.len()),
            (Unit::Grapheme, false) => self
                .text
                .grapheme_indices(true)
                .map(|(i, _)| i)
                .rev()
                .find(|i| *i < from)
                .unwrap_or(0),
            (Unit::Word, true) => self
                .text
                .split_word_bound_indices()
                .filter(|(_, w)| w.chars().any(char::is_alphanumeric))
                .map(|(i, w)| i + w.len())
                .find(|end| *end > from)
                .unwrap_or(self.text.len()),
            (Unit::Word, false) => self
                .text
                .split_word_bound_indices()
                .filter(|(_, w)| w.chars().any(char::is_alphanumeric))
                .map(|(i, _)| i)
                .rev()
                .find(|start| *start < from)
                .unwrap_or(0),
        }
    }

    /// Moves the cursor; with `extend`, the selection follows (Shift).
    /// Without it, a selection collapses to its side.
    pub fn move_cursor(&mut self, forward: bool, unit: Unit, extend: bool) {
        if !extend && !self.selection.is_empty() && unit == Unit::Grapheme {
            let to = if forward {
                self.selection.end
            } else {
                self.selection.start
            };
            self.collapse(to);
            return;
        }
        let to = self.boundary(self.cursor(), forward, unit);
        if extend {
            self.select_to(to);
        } else {
            self.collapse(to);
        }
    }

    /// Puts the cursor at `offset` (clamped to a character boundary).
    pub fn collapse(&mut self, offset: usize) {
        let offset = self.clamp(offset);
        self.selection = offset..offset;
        self.reversed = false;
    }

    /// Moves the cursor to `offset`, keeping the anchor of the selection.
    pub fn select_to(&mut self, offset: usize) {
        let offset = self.clamp(offset);
        if self.reversed {
            self.selection.start = offset;
        } else {
            self.selection.end = offset;
        }
        if self.selection.end < self.selection.start {
            self.reversed = !self.reversed;
            self.selection = self.selection.end..self.selection.start;
        }
    }

    /// Selects the whole text.
    pub fn select_all(&mut self) {
        self.selection = 0..self.text.len();
        self.reversed = false;
    }

    /// Deletes the selection, or the grapheme (or word) before the cursor.
    /// Returns `false` when there was nothing to delete (the field rings).
    pub fn backspace(&mut self, unit: Unit) -> bool {
        self.delete_towards(false, unit)
    }

    /// Deletes the selection, or the grapheme (or word) after the cursor.
    pub fn delete(&mut self, unit: Unit) -> bool {
        self.delete_towards(true, unit)
    }

    fn delete_towards(&mut self, forward: bool, unit: Unit) -> bool {
        if self.selection.is_empty() {
            let to = self.boundary(self.cursor(), forward, unit);
            if to == self.cursor() {
                return false;
            }
            self.select_to(to);
        }
        self.replace(None, "");
        true
    }

    /// Replaces `range` (or the composed text, or the selection) by `text`;
    /// the cursor goes after it and the composition ends. Line breaks become
    /// spaces; the maximum length is kept.
    pub fn replace(&mut self, range: Option<Range<usize>>, text: &str) {
        let range = self.target(range);
        let inserted = self.fit(&range, &self.clean(text));
        self.text.replace_range(range.clone(), &inserted);
        self.collapse(range.start + inserted.len());
        self.marked = None;
    }

    /// The input method replaces `range` (or the composed text, or the
    /// selection) by `text` still being composed, and selects `selected`
    /// inside it (offsets in the new text).
    pub fn replace_and_mark(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
    ) {
        let range = self.target(range);
        let inserted = self.fit(&range, &self.clean(text));
        self.text.replace_range(range.clone(), &inserted);
        self.marked = (!inserted.is_empty()).then(|| range.start..range.start + inserted.len());
        let inside = |i: usize| range.start + floor_boundary(&inserted, i.min(inserted.len()));
        match selected {
            Some(s) => {
                self.selection = inside(s.start)..inside(s.end.max(s.start));
                self.reversed = false;
            }
            None => self.collapse(range.start + inserted.len()),
        }
    }

    /// Ends the composition, keeping its text.
    pub fn unmark(&mut self) {
        self.marked = None;
    }

    fn target(&self, range: Option<Range<usize>>) -> Range<usize> {
        let range = range
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection.clone());
        let (a, b) = (self.clamp(range.start), self.clamp(range.end));
        a.min(b)..a.max(b)
    }

    /// `text` cut so that the result keeps the maximum length.
    fn fit(&self, range: &Range<usize>, text: &str) -> String {
        let Some(max) = self.max_len else {
            return text.to_string();
        };
        let kept = self.text.chars().count() - self.text[range.clone()].chars().count();
        text.chars().take(max.saturating_sub(kept)).collect()
    }

    fn clamp(&self, offset: usize) -> usize {
        floor_boundary(&self.text, offset.min(self.text.len()))
    }

    // --- The input method counts in UTF-16 units.

    /// Length in UTF-16 units.
    #[must_use]
    pub fn len_utf16(&self) -> usize {
        self.text.encode_utf16().count()
    }

    /// A byte offset as UTF-16 units.
    #[must_use]
    pub fn to_utf16(&self, offset: usize) -> usize {
        self.text[..self.clamp(offset)].encode_utf16().count()
    }

    /// UTF-16 units as a byte offset (inside a character: its start).
    #[must_use]
    pub fn from_utf16(&self, units: usize) -> usize {
        let mut count = 0;
        for (i, ch) in self.text.char_indices() {
            if count + ch.len_utf16() > units {
                return i;
            }
            count += ch.len_utf16();
        }
        self.text.len()
    }

    /// A byte range as UTF-16 units.
    #[must_use]
    pub fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.to_utf16(range.start)..self.to_utf16(range.end)
    }

    /// UTF-16 units as a byte range.
    #[must_use]
    pub fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.from_utf16(range.start)..self.from_utf16(range.end)
    }
}

/// The largest character boundary at or before `offset`.
fn floor_boundary(text: &str, mut offset: usize) -> usize {
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

impl EditState {
    /// The text as this field keeps it.
    fn clean(&self, text: &str) -> String {
        if self.multiline {
            text.replace("\r\n", "\n")
                .replace('\r', "\n")
                .replace('\t', "    ")
        } else {
            one_line(text)
        }
    }
}

/// A one-line field: line breaks and tabs become spaces.
fn one_line(text: &str) -> String {
    text.replace("\r\n", " ").replace(['\r', '\n', '\t'], " ")
}

/// What an edit did, to group the steps of the undo history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    /// Characters typed one after another: one undo step per word.
    Typing,
    /// Characters deleted one after another.
    Deleting,
    /// Anything else (paste, cut, replace): one step each.
    Other,
}

/// A text and its selection, as kept by the history.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Snapshot {
    text: String,
    selection: Range<usize>,
}

/// Undo and redo of a text field (Ctrl+Z, Ctrl+Y). Typing is grouped by
/// word; moving the cursor starts a new step. At most 100 steps are kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    group: Option<EditKind>,
    after_space: bool,
}

impl History {
    const LIMIT: usize = 100;

    /// Records the state *before* an edit of `kind` that inserts `inserted`.
    pub fn record(&mut self, state: &EditState, kind: EditKind, inserted: &str) {
        let space = inserted.chars().any(char::is_whitespace);
        // A space starts a step that the next word joins: undo removes ' word'.
        let grouped = kind != EditKind::Other && self.group == Some(kind) && (!space || self.after_space);
        if !grouped {
            self.undo.push(Snapshot {
                text: state.text.clone(),
                selection: state.selection.clone(),
            });
            if self.undo.len() > Self::LIMIT {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.group = (kind != EditKind::Other).then_some(kind);
        self.after_space = space;
    }

    /// Ends the current group (the cursor moved, the field lost the focus).
    pub fn break_group(&mut self) {
        self.group = None;
    }

    /// Goes back one step; `false` if there is none.
    pub fn undo(&mut self, state: &mut EditState) -> bool {
        Self::swap(&mut self.undo, &mut self.redo, state, &mut self.group)
    }

    /// Goes forward one step; `false` if there is none.
    pub fn redo(&mut self, state: &mut EditState) -> bool {
        Self::swap(&mut self.redo, &mut self.undo, state, &mut self.group)
    }

    fn swap(
        from: &mut Vec<Snapshot>,
        to: &mut Vec<Snapshot>,
        state: &mut EditState,
        group: &mut Option<EditKind>,
    ) -> bool {
        let Some(snapshot) = from.pop() else {
            return false;
        };
        to.push(Snapshot {
            text: std::mem::replace(&mut state.text, snapshot.text),
            selection: std::mem::replace(&mut state.selection, snapshot.selection),
        });
        state.reversed = false;
        state.marked = None;
        *group = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_by_grapheme_word_and_line() {
        // "é" as e + combining accent: one grapheme, three bytes.
        let mut s = EditState::new("cafe\u{301} au lait");
        s.collapse(0);
        s.move_cursor(true, Unit::Grapheme, false);
        assert_eq!(s.cursor(), 1);
        s.collapse(3);
        s.move_cursor(true, Unit::Grapheme, false);
        assert_eq!(s.cursor(), 6, "the accent belongs to the letter");
        s.move_cursor(true, Unit::Word, false);
        assert_eq!(s.cursor(), 9, "end of \"au\"");
        s.move_cursor(false, Unit::Word, false);
        assert_eq!(s.cursor(), 7, "start of \"au\"");
        s.move_cursor(true, Unit::All, true);
        assert_eq!(s.selected_text(), "au lait");
        // Without Shift, a selection collapses to its side.
        s.move_cursor(false, Unit::Grapheme, false);
        assert_eq!(s.selection(), 7..7);
    }

    #[test]
    fn a_selection_can_cross_its_anchor() {
        let mut s = EditState::new("abcdef");
        s.collapse(3);
        s.select_to(5);
        assert_eq!(s.selected_text(), "de");
        s.select_to(1);
        assert_eq!((s.selected_text(), s.cursor()), ("bc", 1));
        s.select_all();
        assert_eq!(s.selected_text(), "abcdef");
    }

    #[test]
    fn deletes_and_replaces() {
        let mut s = EditState::new("hello world");
        assert!(s.backspace(Unit::Word));
        assert_eq!(s.text(), "hello ");
        s.collapse(0);
        assert!(!s.backspace(Unit::Grapheme), "nothing before the cursor");
        assert!(s.delete(Unit::Grapheme));
        assert_eq!(s.text(), "ello ");
        s.select_all();
        s.replace(None, "line\r\nbreak\ttab");
        assert_eq!((s.text(), s.cursor()), ("line break tab", 14));
        let mut short = EditState::new("abc").with_max_len(5);
        short.replace(None, "défghi");
        assert_eq!(short.text(), "abcdé");
    }

    #[test]
    fn the_input_method_composes_in_utf16() {
        // "😀" is 4 bytes and 2 UTF-16 units.
        let mut s = EditState::new("a😀b");
        assert_eq!(s.len_utf16(), 4);
        assert_eq!(s.to_utf16(5), 3);
        assert_eq!(s.from_utf16(3), 5);
        assert_eq!(s.from_utf16(2), 1, "inside the emoji: its start");
        s.collapse(s.text().len());
        // Composing "にほん" then committing "日本".
        s.replace_and_mark(None, "にほん", Some(9..9));
        assert_eq!((s.marked(), s.cursor()), (Some(6..15), 15));
        s.replace_and_mark(None, "日本", None);
        assert_eq!(s.text(), "a😀b日本");
        s.replace(None, "日本");
        assert_eq!((s.text(), s.marked()), ("a😀b日本", None));
        // A range out of the text is clamped.
        s.replace(Some(100..200), "!");
        assert!(s.text().ends_with('!'));
    }
}

#[cfg(test)]
mod history_tests {
    use super::*;

    fn typed(history: &mut History, state: &mut EditState, text: &str) {
        for ch in text.chars() {
            let s = ch.to_string();
            history.record(state, EditKind::Typing, &s);
            state.replace(None, &s);
        }
    }

    #[test]
    fn typing_is_undone_word_by_word_and_redone() {
        let (mut h, mut s) = (History::default(), EditState::default());
        typed(&mut h, &mut s, "hello big world");
        assert!(h.undo(&mut s));
        assert_eq!(s.text(), "hello big");
        assert!(h.undo(&mut s));
        assert_eq!(s.text(), "hello");
        assert!(h.redo(&mut s));
        assert_eq!(s.text(), "hello big");
        assert!(h.undo(&mut s) && h.undo(&mut s));
        assert_eq!(s.text(), "");
        assert!(!h.undo(&mut s), "nothing left to undo");
    }

    #[test]
    fn a_new_edit_clears_redo_and_a_move_splits_a_word() {
        let (mut h, mut s) = (History::default(), EditState::default());
        typed(&mut h, &mut s, "ab");
        h.break_group();
        typed(&mut h, &mut s, "cd");
        assert!(h.undo(&mut s));
        assert_eq!(s.text(), "ab");
        h.record(&s, EditKind::Other, "x");
        s.replace(None, "x");
        assert!(!h.redo(&mut s));
        assert!(h.undo(&mut s));
        assert_eq!(s.text(), "ab");
    }
}

#[cfg(test)]
mod multiline_tests {
    use super::*;

    #[test]
    fn a_multiline_field_keeps_line_breaks_and_finds_its_lines() {
        let mut s = EditState::default().with_multiline();
        s.replace(None, "one\r\ntwo\tx\rthree");
        assert_eq!(s.text(), "one\ntwo    x\nthree");
        assert_eq!(s.line_bounds(5), 4..12);
        assert_eq!(s.line_bounds(0), 0..3);
        assert_eq!(s.line_bounds(s.text().len()), 13..18);
        let mut one = EditState::default();
        one.replace(None, "a\nb");
        assert_eq!(one.text(), "a b");
    }
}
