//! Draws the graph of the history beside the commits: one canvas per row,
//! so that only the rows on screen are painted.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, Hsla, IntoElement, PathBuilder, Pixels, Point, Styled, Window, canvas, point, size,
};
use nexora_git::{GraphRow, Lane};
use nexora_ui::scale::px;
use nexora_ui::theme::Theme;

/// Width of a column.
const COLUMN: f32 = 12.0;
/// Radius of a commit.
const RADIUS: f32 = 4.0;
/// Width of a line.
const LINE: f32 = 1.5;
/// How visible the lines are that have nothing to do with the commit chosen.
const FAINT: f32 = 0.25;
/// ANSI colours of the lines: blue, green, magenta, yellow, cyan, red.
const COLORS: [usize; 6] = [4, 2, 5, 3, 6, 1];

/// The columns shown for `rows`, `max` at most: the lines beyond share the
/// last one, the subjects keep their room.
pub(super) fn columns(rows: &[GraphRow], max: usize) -> usize {
    rows.iter().map(GraphRow::width).max().unwrap_or(0).min(max)
}

/// The width of a graph of `columns`.
pub(super) fn width(columns: usize) -> Pixels {
    #[allow(clippy::cast_precision_loss, reason = "a few columns")]
    let columns = columns as f32;
    px(columns * COLUMN)
}

/// The middle of a column.
fn center(column: usize, columns: usize) -> Pixels {
    width(column.min(columns.saturating_sub(1))) + px(COLUMN / 2.0)
}

/// A line from `from` to the commit or back: straight in its column,
/// curved from another one.
fn line(window: &mut Window, from: Point<Pixels>, to: Point<Pixels>, color: Hsla) {
    let mut path = PathBuilder::stroke(px(LINE));
    path.move_to(from);
    if from.x == to.x {
        path.line_to(to);
    } else {
        path.curve_to(to, point(from.x, to.y));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// A disc.
fn disc(window: &mut Window, at: Point<Pixels>, radius: Pixels, color: Hsla) {
    let bounds = Bounds::new(
        point(at.x - radius, at.y - radius),
        size(radius * 2.0, radius * 2.0),
    );
    window.paint_quad(gpui::fill(bounds, color).corner_radii(radius));
}

/// The part of the graph beside one commit; a merge is a ring.
/// With `kin`, the lines that are not in it are drawn faint.
pub(super) fn cell(
    row: GraphRow,
    columns: usize,
    merge: bool,
    kin: Option<Rc<HashSet<usize>>>,
    theme: &Theme,
) -> AnyElement {
    let colors = COLORS.map(|i| Hsla::from(theme.palette.ansi[i]));
    let hole = Hsla::from(theme.palette.bg);
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let color = |lane: &Lane| {
                let color = colors[lane.color % colors.len()];
                match &kin {
                    Some(kin) if !kin.contains(&lane.color) => color.opacity(FAINT),
                    _ => color,
                }
            };
            let x = |lane: &Lane| bounds.left() + center(lane.column, columns);
            // The border of the row is crossed too.
            let (top, bottom) = (bounds.top(), bounds.bottom() + px(1.0));
            let node = point(x(&row.node), bounds.center().y);
            for lane in &row.passing {
                line(window, point(x(lane), top), point(x(lane), bottom), color(lane));
            }
            for lane in &row.from_above {
                line(window, point(x(lane), top), node, color(lane));
            }
            for lane in &row.to_below {
                line(window, point(x(lane), bottom), node, color(lane));
            }
            disc(window, node, px(RADIUS), color(&row.node));
            if merge {
                disc(window, node, px(RADIUS - LINE), hole);
            }
        },
    )
    .w(width(columns))
    .h_full()
    .flex_none()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{center, columns};
    use nexora_git::{Commit, graph};

    #[test]
    fn many_branches_do_not_push_the_subjects_away() {
        let heads: Vec<Commit> = (0..20)
            .map(|i| Commit {
                hash: format!("h{i}"),
                parents: vec![format!("p{i}")],
                ..Commit::default()
            })
            .collect();
        let rows = graph(&heads, false);
        assert_eq!(columns(&rows, 6), 6);
        assert_eq!(columns(&rows[..2], 6), 2);
        assert_eq!(columns(&[], 6), 0);
        assert_eq!(center(19, 6), center(5, 6));
    }
}
