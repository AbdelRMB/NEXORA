//! Find and replace in a text: plain or regular expression, case and
//! whole words, one line at a time.

use std::ops::Range;

use regex::{Regex, RegexBuilder};

use crate::buffer::{Buffer, Edit, Pos};
use crate::document::is_word;

/// Most places found.
pub const MAX_FOUND: usize = 10_000;

/// What is looked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    /// The text, or the expression.
    pub text: String,
    /// Case counts.
    pub case: bool,
    /// Only whole words.
    pub word: bool,
    /// `text` is a regular expression.
    pub regex: bool,
}

/// A query ready to run.
#[derive(Clone, Debug)]
pub struct Finder {
    regex: Regex,
    word: bool,
    plain: bool,
}

/// Why a query cannot run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryError {
    /// Nothing to look for.
    Empty,
    /// The expression is not valid.
    Invalid,
}

impl Finder {
    /// Prepares `query`.
    ///
    /// # Errors
    ///
    /// An empty text, an invalid expression.
    pub fn new(query: &Query) -> Result<Self, QueryError> {
        if query.text.is_empty() {
            return Err(QueryError::Empty);
        }
        let pattern = if query.regex {
            query.text.clone()
        } else {
            regex::escape(&query.text)
        };
        let regex = RegexBuilder::new(&pattern)
            .case_insensitive(!query.case)
            .size_limit(1 << 20)
            .build()
            .map_err(|_| QueryError::Invalid)?;
        Ok(Self {
            regex,
            word: query.word,
            plain: !query.regex,
        })
    }

    fn whole(&self, line: &str, range: &Range<usize>) -> bool {
        !self.word
            || (!line[..range.start].chars().next_back().is_some_and(is_word)
                && !line[range.end..].chars().next().is_some_and(is_word))
    }

    /// The places in `buffer`, at most [`MAX_FOUND`].
    #[must_use]
    pub fn find(&self, buffer: &Buffer) -> Vec<Range<Pos>> {
        let mut out = Vec::new();
        for (l, line) in buffer.lines().iter().enumerate() {
            for m in self.regex.find_iter(line) {
                // An empty match finds nothing to show.
                if m.is_empty() || !self.whole(line, &m.range()) {
                    continue;
                }
                out.push(Pos::new(l, m.start())..Pos::new(l, m.end()));
                if out.len() == MAX_FOUND {
                    return out;
                }
            }
        }
        out
    }

    /// The text that replaces `found`: `$1`, `${name}` stand for the
    /// groups of an expression.
    #[must_use]
    pub fn replacement(&self, buffer: &Buffer, found: &Range<Pos>, with: &str) -> String {
        if self.plain {
            return with.to_string();
        }
        let line = buffer.line(found.start.line);
        self.regex
            .captures_at(line, found.start.col)
            .filter(|c| c.get(0).is_some_and(|m| m.start() == found.start.col))
            .map_or_else(
                || with.to_string(),
                |c| {
                    let mut out = String::new();
                    c.expand(with, &mut out);
                    out
                },
            )
    }

    /// The edits that replace every place found.
    #[must_use]
    pub fn replace_all(&self, buffer: &Buffer, with: &str) -> Vec<Edit> {
        self.find(buffer)
            .into_iter()
            .map(|r| {
                let text = self.replacement(buffer, &r, with);
                Edit::new(r, text)
            })
            .collect()
    }
}

/// The place of `found` at or after `at` (`forward`), or before it, in a
/// loop; `None` without any.
#[must_use]
pub fn nearest(found: &[Range<Pos>], at: Pos, forward: bool) -> Option<usize> {
    if found.is_empty() {
        return None;
    }
    Some(if forward {
        let i = found.partition_point(|r| r.start < at);
        if i == found.len() { 0 } else { i }
    } else {
        let i = found.partition_point(|r| r.start < at);
        i.checked_sub(1).unwrap_or(found.len() - 1)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(text: &str, case: bool, word: bool, regex: bool) -> Finder {
        Finder::new(&Query {
            text: text.into(),
            case,
            word,
            regex,
        })
        .unwrap()
    }

    #[test]
    fn places_are_found_with_the_options() {
        let b = Buffer::new("Foo foo food\nfoo.bar");
        let cols = |f: &Finder| {
            f.find(&b)
                .iter()
                .map(|r| (r.start.line, r.start.col))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            cols(&query("foo", false, false, false)),
            [(0, 0), (0, 4), (0, 8), (1, 0)]
        );
        assert_eq!(cols(&query("foo", true, false, false)), [(0, 4), (0, 8), (1, 0)]);
        assert_eq!(cols(&query("foo", false, true, false)), [(0, 0), (0, 4), (1, 0)]);
        assert_eq!(cols(&query(".", false, false, false)), [(1, 3)]);
        assert_eq!(
            cols(&query(r"fo+d?\b", true, false, true)),
            [(0, 4), (0, 8), (1, 0)]
        );
        assert_eq!(Finder::new(&Query::default()).unwrap_err(), QueryError::Empty);
        assert!(
            Finder::new(&Query {
                text: "(".into(),
                regex: true,
                ..Query::default()
            })
            .is_err()
        );
    }

    #[test]
    fn groups_are_put_back() {
        let mut b = Buffer::new("let a = 1;\nlet bb = 22;");
        let f = query(r"let (\w+) = (\d+)", true, false, true);
        let edits = f.replace_all(&b, "const ${1}: i32 = $2");
        b.apply(&edits);
        assert_eq!(b.text(), "const a: i32 = 1;\nconst bb: i32 = 22;");
        let plain = query("$1", true, false, false);
        assert_eq!(plain.replace_all(&Buffer::new("a$1"), "x")[0].text, "x");
    }

    #[test]
    fn the_nearest_place_loops() {
        let found = [Pos::new(1, 0)..Pos::new(1, 1), Pos::new(3, 0)..Pos::new(3, 1)];
        assert_eq!(nearest(&found, Pos::new(0, 0), true), Some(0));
        assert_eq!(nearest(&found, Pos::new(2, 0), true), Some(1));
        assert_eq!(nearest(&found, Pos::new(4, 0), true), Some(0));
        assert_eq!(nearest(&found, Pos::new(2, 0), false), Some(0));
        assert_eq!(nearest(&found, Pos::new(0, 0), false), Some(1));
        assert_eq!(nearest(&[], Pos::new(0, 0), false), None);
    }
}
