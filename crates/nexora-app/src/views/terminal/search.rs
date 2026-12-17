//! Search in the output of a terminal: plain text or regular expression,
//! with or without case.

use nexora_terminal::alacritty_terminal::grid::Dimensions;
use nexora_terminal::alacritty_terminal::index::{Column, Direction, Line, Point, Side};
use nexora_terminal::alacritty_terminal::term::Term;
use nexora_terminal::alacritty_terminal::term::search::{Match, RegexIter, RegexSearch};
use nexora_terminal::session::Listener;

/// Longest query, in characters.
pub const MAX_QUERY: usize = 256;

/// The pattern given to the search of the grid.
#[must_use]
pub fn pattern(query: &str, case: bool, regex: bool) -> String {
    let body = if regex {
        query.to_string()
    } else {
        let mut out = String::with_capacity(query.len() * 2);
        for c in query.chars() {
            if "\\.+*?()|[]{}^$#&-~".contains(c) {
                out.push('\\');
            }
            out.push(c);
        }
        out
    };
    format!("{}{body}", if case { "(?-i)" } else { "(?i)" })
}

/// A compiled search.
#[derive(Debug, Default)]
pub struct Search {
    regex: Option<RegexSearch>,
    /// The match shown.
    pub current: Option<Match>,
    /// The expression does not compile.
    pub invalid: bool,
    /// The last search found nothing.
    pub none: bool,
}

impl Search {
    /// Compiles `query`; an empty query clears the search.
    pub fn set(&mut self, query: &str, case: bool, regex: bool) {
        self.current = None;
        self.none = false;
        let query: String = query.chars().take(MAX_QUERY).collect();
        if query.is_empty() {
            self.regex = None;
            self.invalid = false;
            return;
        }
        self.regex = RegexSearch::new(&pattern(&query, case, regex)).ok();
        self.invalid = self.regex.is_none();
    }

    /// Whether a query is set and valid.
    #[must_use]
    pub fn active(&self) -> bool {
        self.regex.is_some()
    }

    /// Moves to the next match (`forward`: down), from the current one or
    /// else from the bottom, and scrolls to it.
    pub fn step(&mut self, term: &mut Term<Listener>, forward: bool) {
        let Some(regex) = self.regex.as_mut() else {
            return;
        };
        let (direction, origin) = match (&self.current, forward) {
            (Some(m), true) => (Direction::Right, *m.end()),
            (Some(m), false) => (Direction::Left, *m.start()),
            (None, _) => {
                let last = Point::new(
                    Line(i32::try_from(term.screen_lines()).unwrap_or(1) - 1),
                    Column(term.columns().saturating_sub(1)),
                );
                (Direction::Left, last)
            }
        };
        let side = if forward { Side::Right } else { Side::Left };
        let start = match &self.current {
            Some(_) if forward => origin.add(
                term,
                nexora_terminal::alacritty_terminal::index::Boundary::None,
                1,
            ),
            Some(_) => origin.sub(
                term,
                nexora_terminal::alacritty_terminal::index::Boundary::None,
                1,
            ),
            None => origin,
        };
        self.current = term.search_next(regex, start, direction, side, None);
        self.none = self.current.is_none();
        if let Some(m) = &self.current {
            term.scroll_to_point(*m.start());
        }
    }

    /// The matches on screen.
    pub fn visible(&mut self, term: &Term<Listener>) -> Vec<Match> {
        let Some(regex) = self.regex.as_mut() else {
            return Vec::new();
        };
        let offset = i32::try_from(term.grid().display_offset()).unwrap_or(0);
        let rows = i32::try_from(term.screen_lines()).unwrap_or(1);
        let start = Point::new(Line(-offset), Column(0));
        let end = Point::new(Line(rows - 1 - offset), Column(term.columns().saturating_sub(1)));
        RegexIter::new(start, end, Direction::Right, term, regex)
            .take(500)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::pattern;

    #[test]
    fn queries_become_patterns() {
        assert_eq!(pattern("a.b", false, false), r"(?i)a\.b");
        assert_eq!(pattern("a.b", true, true), "(?-i)a.b");
    }
}
