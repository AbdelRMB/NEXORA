//! The whole text in small beside the editor: each word is a stroke, and
//! the part in sight is a band to drag.

use std::ops::Range;

use gpui::{Bounds, Hsla, PaintQuad, Pixels, fill, point, size};
use nexora_ui::scale::px;
use nexora_ui::theme::Theme;

use super::{BAR, Editor, ScrollBar};
use crate::code::style_of;

/// Width of the map.
pub(super) const WIDTH: f32 = 90.0;
/// The view is too narrow for a map under this width.
pub(super) const ROOM: f32 = 520.0;
/// Height of a row of the map.
const ROW: f32 = 2.0;
/// Width of a character.
const CHAR: f32 = 0.9;
/// Columns drawn.
const COLUMNS: usize = 96;

/// The words of `line`: their columns, and where they start in bytes.
fn words(line: &str, tab: usize) -> Vec<(Range<usize>, usize)> {
    let mut out: Vec<(Range<usize>, usize)> = Vec::new();
    let (mut column, mut open) = (0, false);
    for (at, c) in line.char_indices() {
        if column >= COLUMNS {
            break;
        }
        let wide = if c == '\t' { tab.max(1) } else { 1 };
        if c.is_whitespace() {
            open = false;
        } else if let Some((range, _)) = out.last_mut().filter(|_| open) {
            range.end = column + 1;
        } else {
            out.push((column..column + 1, at));
            open = true;
        }
        column += wide;
    }
    out
}

impl Editor {
    /// Draws the map in `place`, the scroll bar at its right, for a text
    /// that scrolls up to `max`.
    #[allow(clippy::cast_precision_loss, reason = "row numbers and columns")]
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "rows of the map, not negative"
    )]
    pub(super) fn minimap(&mut self, place: Bounds<Pixels>, max: Pixels, theme: &Theme) -> Vec<PaintQuad> {
        let p = theme.palette;
        let total = self.rows.len();
        let row = px(ROW);
        let height = place.size.height;
        // The map slides when the text is longer than the view.
        let hidden = (row * total as f32 - height).max(Pixels::ZERO);
        let part = if max > Pixels::ZERO {
            self.scroll.y / max
        } else {
            0.0
        };
        let shift = hidden * part;
        let mut quads = vec![fill(
            Bounds::new(place.origin, size(px(1.0), height)),
            Hsla::from(p.border),
        )];
        let first = (shift / row) as usize;
        let last = total.min(((shift + height) / row) as usize + 1);
        let tab = self.doc.indent.size;
        let plain: Hsla = p.text_muted.into();
        for r in first..last {
            let piece = self.rows.get(r);
            let line = self.doc.buffer().line(piece.line);
            let (from, to) = (piece.from.min(line.len()), piece.to.min(line.len()));
            let tokens = self.colours.as_ref().and_then(|c| c.line(piece.line));
            let top = place.top() + row * r as f32 - shift;
            for (columns, at) in words(&line[from..to], tab) {
                let color = tokens
                    .and_then(|t| t.iter().find(|(range, _)| range.contains(&(from + at))))
                    .and_then(|(_, kind)| style_of(*kind, theme).color)
                    .unwrap_or(plain);
                quads.push(fill(
                    Bounds::new(
                        point(place.left() + px(5.0 + CHAR * columns.start as f32), top),
                        size(px(CHAR * columns.len() as f32), px(ROW * 0.7)),
                    ),
                    color.opacity(0.6),
                ));
            }
        }
        if max > Pixels::ZERO {
            let thumb = row * (height / self.row);
            let travel = row * (max / self.row) - hidden;
            self.map = ScrollBar {
                top: place.top(),
                track: travel + thumb,
                thumb,
                max,
            };
            self.map_left = place.left();
            let held = matches!(self.drag, Some(super::Drag::Map(_)));
            quads.push(fill(
                Bounds::new(
                    point(place.left() + px(1.0), place.top() + travel * part),
                    size(place.size.width - px(BAR) - px(1.0), thumb),
                ),
                p.text.alpha(if held { 0.16 } else { 0.08 }),
            ));
        }
        quads
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_keep_their_columns() {
        assert_eq!(
            words("\tlet é = 1;", 4),
            [(4..7, 1), (8..9, 5), (10..11, 8), (12..14, 10)]
        );
        assert_eq!(words("   ", 4), []);
        assert_eq!(words(&"a".repeat(500), 4), [(0..COLUMNS, 0)]);
    }
}
