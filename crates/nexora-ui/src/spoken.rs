//! The text of a field for screen readers: its lines and its selection, so
//! that they read by character, word and line, and follow the cursor.

use std::cell::RefCell;
use std::rc::Rc;

use accesskit::{ActionData, Node, NodeId, Role, TextPosition, TextSelection};
use gpui::A11ySubtreeBuilder;

/// Lines told around the cursor.
const LINES: usize = 1000;
/// Bytes told of a line.
const LINE: usize = 4096;

/// A place: its line, and its byte in the line.
pub type Place = (usize, usize);

/// A node of the tree, its line, and the length of its characters.
type Told = (NodeId, usize, Box<[u8]>);

/// Which line each node of the last tree holds, with the length of its
/// characters.
#[derive(Clone, Default)]
pub struct SpokenLines(Rc<RefCell<Vec<Told>>>);

impl std::fmt::Debug for SpokenLines {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("SpokenLines")
            .field(&self.0.borrow().len())
            .finish()
    }
}

impl SpokenLines {
    /// The selection a screen reader asks for: where it starts, and the
    /// cursor.
    #[must_use]
    pub fn asked(&self, data: Option<&ActionData>) -> Option<(Place, Place)> {
        let Some(ActionData::SetTextSelection(selection)) = data else {
            return None;
        };
        let lines = self.0.borrow();
        let place = |at: TextPosition| {
            let (_, line, lengths) = lines.iter().find(|(id, _, _)| *id == at.node)?;
            let byte = lengths.iter().take(at.character_index);
            Some((*line, byte.map(|l| usize::from(*l)).sum()))
        };
        Some((place(selection.anchor)?, place(selection.focus)?))
    }
}

/// The lines told, and the selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpokenText {
    first: usize,
    /// With the line break, but for the last one of the text.
    lines: Vec<String>,
    anchor: Place,
    focus: Place,
}

/// The start of `line` told, on a character boundary.
fn cut(line: &str) -> &str {
    let mut end = line.len().min(LINE);
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    &line[..end]
}

/// The length of each character of `line`.
fn lengths(line: &str) -> Box<[u8]> {
    line.chars()
        .map(|c| u8::try_from(c.len_utf8()).unwrap_or(4))
        .collect()
}

/// Where the words of `line` start, in characters.
fn words(line: &str) -> Box<[u8]> {
    let mut starts = Vec::new();
    let mut before = false;
    for (i, c) in line.chars().enumerate() {
        let word = c.is_alphanumeric() || c == '_';
        if word && !before {
            // Only the first 256 characters can be told.
            let Ok(i) = u8::try_from(i) else { break };
            starts.push(i);
        }
        before = word;
    }
    starts.into()
}

impl SpokenText {
    /// The text `lines`, selected from `anchor` to `focus` (the cursor).
    #[must_use]
    pub fn new<T: AsRef<str>>(lines: &[T], anchor: Place, focus: Place) -> Self {
        let first = focus
            .0
            .saturating_sub(LINES / 2)
            .min(lines.len().saturating_sub(LINES));
        let told = lines.iter().enumerate().skip(first).take(LINES);
        Self {
            first,
            lines: told
                .map(|(i, line)| {
                    let mut line = cut(line.as_ref()).to_string();
                    if i + 1 < lines.len() {
                        line.push('\n');
                    }
                    line
                })
                .collect(),
            anchor,
            focus,
        }
    }

    /// The line told of `at` (the first or the last when it is not), and
    /// the character in it.
    fn position(&self, at: Place) -> Option<(usize, usize)> {
        let last = self.lines.len().checked_sub(1)?;
        let line = at.0.saturating_sub(self.first).min(last);
        let text = &self.lines[line];
        let end = text.strip_suffix('\n').unwrap_or(text).len();
        let byte = if at.0 < self.first { 0 } else { at.1.min(end) };
        let character = text.char_indices().take_while(|(i, _)| *i < byte).count();
        Some((line, character))
    }

    /// Adds the lines to the node of the field, and remembers them in
    /// `told`.
    pub fn describe(self, told: &SpokenLines, tree: &mut A11ySubtreeBuilder<'_>) {
        let mut ids = Vec::with_capacity(self.lines.len());
        for (i, text) in self.lines.iter().enumerate() {
            let line = self.first + i;
            let id = tree.synthetic_node_id(("line", line));
            let mut node = Node::new(Role::TextRun);
            node.set_value(text.as_str());
            let lengths = lengths(text);
            node.set_character_lengths(lengths.clone());
            node.set_word_starts(words(text));
            tree.push_child(id, node);
            ids.push((id, line, lengths));
        }
        let position = |at| {
            let (line, character_index) = self.position(at)?;
            Some(TextPosition {
                node: ids[line].0,
                character_index,
            })
        };
        if let (Some(anchor), Some(focus)) = (position(self.anchor), position(self.focus)) {
            tree.parent_node()
                .set_text_selection(TextSelection { anchor, focus });
        }
        *told.0.borrow_mut() = ids;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_counted_in_characters() {
        let text = SpokenText::new(&["été", "ab"], (0, 2), (1, 9));
        assert_eq!(text.lines, ["été\n", "ab"]);
        assert_eq!(text.position((0, 2)), Some((0, 1)));
        assert_eq!(text.position((0, 9)), Some((0, 3)), "before the line break");
        assert_eq!(text.position((1, 9)), Some((1, 2)));
        assert_eq!(*words("let x_1 = été;"), [0, 4, 10]);
        assert_eq!(*lengths("é€a\n"), [2, 3, 1, 1]);
        assert_eq!(
            SpokenText::new::<&str>(&[], (0, 0), (0, 0)).position((0, 0)),
            None
        );
    }

    #[test]
    fn a_long_text_is_told_around_the_cursor() {
        let lines: Vec<String> = (0..5000).map(|i| i.to_string()).collect();
        let text = SpokenText::new(&lines, (10, 1), (3000, 2));
        assert_eq!((text.first, text.lines.len()), (2500, LINES));
        assert_eq!(text.position((10, 1)), Some((0, 0)));
        assert_eq!(text.position((3000, 2)), Some((500, 2)));
        assert_eq!(SpokenText::new(&lines, (0, 0), (4999, 0)).first, 4000);
        assert!(cut(&"é".repeat(LINE)).len() <= LINE);
    }

    #[test]
    fn a_selection_asked_is_found_in_the_text() {
        let told = SpokenLines::default();
        *told.0.borrow_mut() = vec![(NodeId(1), 7, lengths("é a")), (NodeId(2), 8, lengths("b"))];
        let at = |node, character_index| TextPosition {
            node: NodeId(node),
            character_index,
        };
        let data = |anchor, focus| ActionData::SetTextSelection(TextSelection { anchor, focus });
        assert_eq!(
            told.asked(Some(&data(at(1, 1), at(2, 1)))),
            Some(((7, 2), (8, 1)))
        );
        assert_eq!(told.asked(Some(&data(at(1, 1), at(3, 0)))), None);
        assert_eq!(told.asked(None), None);
    }
}
