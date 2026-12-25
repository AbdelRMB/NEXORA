//! Problems told in the text: a wavy line under them, their line number in
//! colour, code that does nothing drawn pale.

use gpui::{Hsla, SharedString};
use nexora_editor::Pos;
use nexora_ui::theme::Theme;

use super::{Editor, from_utf16};

/// How serious a problem is, the worst first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Does not work.
    Error,
    /// May be wrong.
    Warning,
    /// To know.
    Info,
    /// A suggestion.
    Hint,
}

impl Level {
    /// Its colour.
    #[must_use]
    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            Self::Error => theme.palette.danger.into(),
            Self::Warning => theme.palette.warning.into(),
            Self::Info => theme.palette.info.into(),
            Self::Hint => theme.palette.text_faint.into(),
        }
    }
}

/// A problem in the text; places are a line and UTF-16 units in it, from 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Squiggle {
    /// Where it starts.
    pub start: (usize, usize),
    /// Where it ends.
    pub end: (usize, usize),
    /// How serious.
    pub level: Level,
    /// Code that does nothing.
    pub pale: bool,
}

/// What is told after the line of the cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// The text.
    pub text: SharedString,
    /// The problem it tells, if it is one.
    pub level: Option<Level>,
}

impl Editor {
    /// The place `at` (line, UTF-16 units) in the text.
    #[must_use]
    pub fn pos_of(&self, at: (usize, usize)) -> Pos {
        let buffer = self.doc.buffer();
        let line = at.0.min(buffer.len().saturating_sub(1));
        if at.0 > line {
            return buffer.end();
        }
        Pos::new(line, from_utf16(buffer.line(line), &(0..at.1)).end)
    }

    /// The columns of line `i` under each problem.
    pub(super) fn squiggles_of(&self, i: usize) -> Vec<(std::ops::Range<usize>, Level, bool)> {
        let line = self.doc.buffer().line(i);
        self.squiggles
            .iter()
            .filter(|s| s.start.0 <= i && i <= s.end.0)
            .filter_map(|s| {
                let from = if s.start.0 == i {
                    self.pos_of(s.start).col
                } else {
                    0
                };
                let to = if s.end.0 == i {
                    self.pos_of(s.end).col
                } else {
                    line.len()
                };
                // Nothing under it: the character before is, or after.
                let (from, to) = if from < to {
                    (from, to)
                } else {
                    let before = line[..from].chars().next_back().map_or(0, char::len_utf8);
                    let after = line[from..].chars().next().map_or(0, char::len_utf8);
                    if after > 0 {
                        (from, from + after)
                    } else {
                        (from - before, from)
                    }
                };
                // An error over many lines is told at its first one.
                (s.start.0 == i || s.pale).then_some((from..to, s.level, s.pale))
            })
            .collect()
    }
}
