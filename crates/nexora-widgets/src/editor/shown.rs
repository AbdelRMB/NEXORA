//! A line as drawn: its tabs widened, cut when huge, and the way back from
//! a place drawn to a place in the text.

use std::ops::Range;

use gpui::{Font, HighlightStyle, Hsla, SharedString, TextRun, UnderlineStyle, px};

/// Bytes drawn of a line; the rest of a minified file is not.
pub(super) const MAX_SHOWN: usize = 10_000;

/// Something drawn that is not in the line, or not as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Extra {
    /// The tab at this column.
    Tab(usize),
    /// A hint of so many bytes, before this column.
    Hint(usize, usize),
}

/// A line as drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    pub text: SharedString,
    /// Its tabs and hints, in order.
    extras: Vec<Extra>,
    /// Columns drawn for a tab.
    tab: usize,
    /// Bytes of the line drawn.
    cut: usize,
}

impl Shown {
    pub fn new(line: &str, tab: usize) -> Self {
        Self::with_hints(line, tab, &[])
    }

    /// The line with `hints` told in it, each before a column, in order.
    pub fn with_hints(line: &str, tab: usize, hints: &[(usize, SharedString)]) -> Self {
        let tab = tab.max(1);
        let mut cut = line.len().min(MAX_SHOWN);
        while !line.is_char_boundary(cut) {
            cut -= 1;
        }
        let part = &line[..cut];
        let mut extras = Vec::new();
        let mut text = String::with_capacity(part.len());
        let mut done = 0;
        let mut upto = |to: usize, text: &mut String, extras: &mut Vec<Extra>| {
            for (i, c) in part[done..to].char_indices() {
                if c == '\t' {
                    extras.push(Extra::Tab(done + i));
                    text.extend(std::iter::repeat_n(' ', tab));
                } else {
                    text.push(c);
                }
            }
            done = to;
        };
        for (at, hint) in hints {
            if *at <= cut && part.is_char_boundary(*at) {
                upto(*at, &mut text, &mut extras);
                extras.push(Extra::Hint(*at, hint.len()));
                text.push_str(hint);
            }
        }
        upto(cut, &mut text, &mut extras);
        Self {
            text: text.into(),
            extras,
            tab,
            cut,
        }
    }

    /// Bytes of the line drawn.
    pub fn len(&self) -> usize {
        self.cut
    }

    /// Where the column `col` of the line is drawn: before its hint.
    pub fn to_drawn(&self, col: usize) -> usize {
        self.drawn(col, false)
    }

    fn drawn(&self, col: usize, after_hint: bool) -> usize {
        let col = col.min(self.cut);
        let extra = |e: &Extra| match *e {
            Extra::Tab(at) if at < col => self.tab - 1,
            Extra::Hint(at, len) if at < col || (after_hint && at == col) => len,
            _ => 0,
        };
        col + self.extras.iter().map(extra).sum::<usize>()
    }

    /// The column of the line drawn at `drawn`.
    pub fn col_at(&self, drawn: usize) -> usize {
        let mut extra = 0;
        for e in &self.extras {
            match *e {
                Extra::Tab(at) => {
                    let start = at + extra;
                    if drawn <= start {
                        break;
                    }
                    if drawn < start + self.tab {
                        // Inside a tab: the nearest edge.
                        return if drawn - start <= self.tab / 2 { at } else { at + 1 };
                    }
                    extra += self.tab - 1;
                }
                Extra::Hint(at, len) => {
                    if drawn <= at + extra {
                        break;
                    }
                    if drawn < at + extra + len {
                        return at;
                    }
                    extra += len;
                }
            }
        }
        (drawn - extra).min(self.cut)
    }

    /// Where its hints are drawn.
    fn hints(&self) -> impl Iterator<Item = Range<usize>> {
        self.extras.iter().filter_map(|e| match *e {
            Extra::Hint(at, len) => {
                // Several before the same column: one after the other.
                let end = self.drawn(at, true);
                Some(self.to_drawn(at)..end.max(self.to_drawn(at) + len))
            }
            Extra::Tab(_) => None,
        })
    }

    /// The runs of the line: `tokens` (columns of the line, in order) in
    /// their colours, the hints in `faint`, and `underline` (the text being
    /// composed).
    pub fn runs(
        &self,
        font: &Font,
        (color, faint): (Hsla, Hsla),
        tokens: &[(Range<usize>, HighlightStyle)],
        underline: Option<Range<usize>>,
    ) -> Vec<TextRun> {
        let len = self.text.len();
        let base = TextRun {
            len: 0,
            font: font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let hint = HighlightStyle {
            color: Some(faint),
            ..HighlightStyle::default()
        };
        // The hints first: a token around one does not colour it.
        let styled: Vec<(Range<usize>, &HighlightStyle)> = self
            .hints()
            .map(|r| (r, &hint))
            .chain(
                tokens
                    .iter()
                    .map(|(r, s)| (self.drawn(r.start, true)..self.to_drawn(r.end), s)),
            )
            .filter(|(r, _)| r.start < r.end)
            .collect();
        let underline = underline.map(|r| self.to_drawn(r.start)..self.to_drawn(r.end));
        let mut cuts: Vec<usize> = vec![0, len];
        for (r, _) in &styled {
            cuts.extend([r.start, r.end]);
        }
        if let Some(r) = &underline {
            cuts.extend([r.start, r.end]);
        }
        cuts.retain(|c| *c <= len);
        cuts.sort_unstable();
        cuts.dedup();
        let mut runs: Vec<TextRun> = Vec::new();
        for pair in cuts.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            let mut run = TextRun {
                len: to - from,
                ..base.clone()
            };
            if let Some((_, style)) = styled.iter().find(|(r, _)| r.start <= from && to <= r.end) {
                run.color = style.color.unwrap_or(color);
                run.font.weight = style.font_weight.unwrap_or(run.font.weight);
                run.font.style = style.font_style.unwrap_or(run.font.style);
            }
            if underline.as_ref().is_some_and(|r| r.start <= from && to <= r.end) {
                run.underline = Some(UnderlineStyle {
                    color: Some(run.color),
                    thickness: px(1.0),
                    wavy: false,
                });
            }
            match runs.last_mut() {
                Some(last)
                    if last.color == run.color
                        && last.font == run.font
                        && last.underline == run.underline =>
                {
                    last.len += run.len;
                }
                _ => runs.push(run),
            }
        }
        runs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_are_widened_and_found_back() {
        let s = Shown::new("\ta\tb", 4);
        assert_eq!(s.text.as_ref(), "    a    b");
        assert_eq!(
            (s.to_drawn(0), s.to_drawn(1), s.to_drawn(2), s.to_drawn(3)),
            (0, 4, 5, 9)
        );
        assert_eq!((s.col_at(1), s.col_at(3), s.col_at(4), s.col_at(9)), (0, 1, 1, 3));
        assert_eq!(s.col_at(100), 4);
    }

    #[test]
    fn huge_lines_are_cut_on_a_character() {
        let line = "é".repeat(MAX_SHOWN);
        let s = Shown::new(&line, 4);
        assert_eq!(s.text.len(), MAX_SHOWN);
        assert_eq!(s.to_drawn(line.len()), MAX_SHOWN);
    }

    #[test]
    fn hints_are_drawn_but_are_not_in_the_line() {
        let hints = [(1, ": u8".into()), (3, "x: ".into())];
        let s = Shown::with_hints("a\tbc", 2, &hints);
        assert_eq!(s.text.as_ref(), "a: u8  bx: c");
        assert_eq!([0, 1, 2, 3, 4].map(|c| s.to_drawn(c)), [0, 1, 7, 8, 12]);
        assert_eq!(s.drawn(3, true), 11);
        assert_eq!(
            [0, 1, 3, 7, 8, 9, 11, 12].map(|d| s.col_at(d)),
            [0, 1, 1, 2, 3, 3, 3, 4]
        );
        let faint = gpui::red();
        let runs = s.runs(&nexora_ui::fonts::mono(), (gpui::blue(), faint), &[], None);
        let pale: Vec<usize> = runs.iter().filter(|r| r.color == faint).map(|r| r.len).collect();
        assert_eq!(pale, [4, 3]);
    }
}
