//! A line as drawn: its tabs widened, cut when huge, and the way back from
//! a place drawn to a place in the text.

use std::ops::Range;

use gpui::{Font, HighlightStyle, Hsla, SharedString, TextRun, UnderlineStyle, px};

/// Bytes drawn of a line; the rest of a minified file is not.
pub(super) const MAX_SHOWN: usize = 10_000;

/// A line as drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    pub text: SharedString,
    /// Where its tabs are, in the line.
    tabs: Vec<usize>,
    /// Columns drawn for a tab.
    tab: usize,
    /// Bytes of the line drawn.
    cut: usize,
}

impl Shown {
    pub fn new(line: &str, tab: usize) -> Self {
        let tab = tab.max(1);
        let mut cut = line.len().min(MAX_SHOWN);
        while !line.is_char_boundary(cut) {
            cut -= 1;
        }
        let part = &line[..cut];
        let tabs: Vec<usize> = part.match_indices('\t').map(|(at, _)| at).collect();
        let text = if tabs.is_empty() {
            part.to_string()
        } else {
            part.replace('\t', &" ".repeat(tab))
        };
        Self {
            text: text.into(),
            tabs,
            tab,
            cut,
        }
    }

    /// Bytes of the line drawn.
    pub fn len(&self) -> usize {
        self.cut
    }

    /// Where the column `col` of the line is drawn.
    pub fn to_drawn(&self, col: usize) -> usize {
        let col = col.min(self.cut);
        col + self.tabs.iter().take_while(|t| **t < col).count() * (self.tab - 1)
    }

    /// The column of the line drawn at `drawn`.
    pub fn col_at(&self, drawn: usize) -> usize {
        let mut extra = 0;
        for &t in &self.tabs {
            let start = t + extra;
            if drawn <= start {
                break;
            }
            if drawn < start + self.tab {
                // Inside a tab: the nearest edge.
                return if drawn - start <= self.tab / 2 { t } else { t + 1 };
            }
            extra += self.tab - 1;
        }
        (drawn - extra).min(self.cut)
    }

    /// The runs of the line: `tokens` (columns of the line, in order) in
    /// their colours, and `underline` (the text being composed).
    pub fn runs(
        &self,
        font: &Font,
        color: Hsla,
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
        let styled: Vec<(Range<usize>, &HighlightStyle)> = tokens
            .iter()
            .map(|(r, s)| (self.to_drawn(r.start)..self.to_drawn(r.end), s))
            .filter(|(r, _)| !r.is_empty())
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
}
