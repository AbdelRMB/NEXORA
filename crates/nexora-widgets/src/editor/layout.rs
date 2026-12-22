//! The rows drawn: the lines of the text less those folded away, each cut
//! in pieces when long lines wrap. Without folds nor wrapping a row is a
//! line, and nothing is stored.

use std::collections::BTreeSet;

use nexora_editor::Pos;

/// A row: a piece of a line, bytes `from..to` (`to` is `usize::MAX` for
/// "to the end").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Piece {
    pub line: usize,
    pub from: usize,
    pub to: usize,
}

/// The rows of the text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Rows {
    /// `None`: one row per line, `lines` of them.
    pieces: Option<Vec<Piece>>,
    lines: usize,
}

/// The columns drawn by `c`, tabs counting `tab` (as [`super::Shown`]).
fn width(c: char, tab: usize) -> usize {
    if c == '\t' { tab.max(1) } else { 1 }
}

/// Where the pieces of `line` start when it wraps at `cols` columns: after
/// the last space that fits, or else at the column.
pub(super) fn wrap(line: &str, cols: usize, tab: usize) -> Vec<usize> {
    let cols = cols.max(1);
    let mut starts = vec![0];
    let (mut used, mut start, mut space) = (0, 0, None::<usize>);
    for (at, c) in line.char_indices() {
        let w = width(c, tab);
        if used + w > cols && at > start {
            let cut = space.filter(|s| *s > start && *s <= at).unwrap_or(at);
            starts.push(cut);
            used = line[cut..at].chars().map(|c| width(c, tab)).sum();
            start = cut;
            space = None;
        }
        used += w;
        if c == ' ' || c == '\t' {
            space = Some(at + c.len_utf8());
        }
    }
    starts
}

impl Rows {
    /// One row per line.
    pub fn plain(lines: usize) -> Self {
        Self { pieces: None, lines }
    }

    /// The rows of `lines`: wrapped at `cols` columns when given, the
    /// lines after each start of `folded` hidden up to `fold_end`.
    pub fn build(
        lines: &[String],
        tab: usize,
        cols: Option<usize>,
        folded: &BTreeSet<usize>,
        fold_end: impl Fn(usize) -> Option<usize>,
    ) -> Self {
        if cols.is_none() && folded.is_empty() {
            return Self::plain(lines.len());
        }
        let mut pieces = Vec::with_capacity(lines.len());
        let mut i = 0;
        while i < lines.len() {
            let text = &lines[i];
            match cols {
                Some(cols) => {
                    let starts = wrap(text, cols, tab);
                    for (k, &from) in starts.iter().enumerate() {
                        let to = starts.get(k + 1).copied().unwrap_or(usize::MAX);
                        pieces.push(Piece { line: i, from, to });
                    }
                }
                None => pieces.push(Piece {
                    line: i,
                    from: 0,
                    to: usize::MAX,
                }),
            }
            if folded.contains(&i)
                && let Some(end) = fold_end(i)
            {
                i = end + 1;
                continue;
            }
            i += 1;
        }
        Self {
            pieces: Some(pieces),
            lines: lines.len(),
        }
    }

    /// How many rows.
    pub fn len(&self) -> usize {
        self.pieces.as_ref().map_or(self.lines, Vec::len)
    }

    /// Row `r` (the last one beyond the end).
    pub fn get(&self, r: usize) -> Piece {
        match &self.pieces {
            Some(p) => p.get(r).or_else(|| p.last()).copied().unwrap_or(Piece {
                line: 0,
                from: 0,
                to: usize::MAX,
            }),
            None => Piece {
                line: r.min(self.lines.saturating_sub(1)),
                from: 0,
                to: usize::MAX,
            },
        }
    }

    /// The row of `pos`; a place folded away is on the row above it.
    pub fn row_of(&self, pos: Pos) -> usize {
        match &self.pieces {
            Some(p) => p
                .partition_point(|r| (r.line, r.from) <= (pos.line, pos.col))
                .saturating_sub(1),
            None => pos.line,
        }
    }

    /// The first row of `line` (or of the fold that hides it).
    pub fn row_of_line(&self, line: usize) -> usize {
        self.row_of(Pos::new(line, 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.split('\n').map(str::to_string).collect()
    }

    #[test]
    fn long_lines_wrap_after_a_space() {
        assert_eq!(wrap("aaaa bbbb cc", 6, 4), [0, 5, 10]);
        // No space: cut at the column.
        assert_eq!(wrap("abcdefgh", 3, 4), [0, 3, 6]);
        // A tab takes its width.
        assert_eq!(wrap("\tab", 4, 4), [0, 1]);
        assert_eq!(wrap("", 4, 4), [0]);
    }

    #[test]
    fn folds_hide_lines_and_rows_find_places() {
        let text = lines("a {\n  b\n  c\n}\nd");
        let folded: BTreeSet<usize> = [0].into();
        let rows = Rows::build(&text, 4, None, &folded, |_| Some(2));
        assert_eq!(rows.len(), 3);
        assert_eq!(rows.get(1).line, 3);
        assert_eq!(rows.row_of(Pos::new(2, 1)), 0);
        assert_eq!(rows.row_of(Pos::new(4, 0)), 2);
        let wrapped = Rows::build(&lines("abcdef\ng"), 4, Some(3), &BTreeSet::new(), |_| None);
        assert_eq!(wrapped.len(), 3);
        assert_eq!(
            wrapped.get(1),
            Piece {
                line: 0,
                from: 3,
                to: usize::MAX
            }
        );
        assert_eq!(wrapped.row_of(Pos::new(0, 3)), 1);
        assert_eq!(wrapped.row_of(Pos::new(0, 2)), 0);
        assert_eq!(Rows::plain(5).row_of(Pos::new(3, 9)), 3);
    }
}
