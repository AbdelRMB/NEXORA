//! Custom drawing on GPUI's `canvas`: what elements cannot express (charts,
//! the terminal grid, diff gutters) is painted directly, from points
//! computed by pure, tested functions.

use crate::scale::px;
use gpui::{
    Bounds, InteractiveElement, IntoElement, ParentElement, PathBuilder, Pixels, Point, Role, SharedString,
    Styled, canvas, div, point,
};

use crate::a11y::Accessible;
use crate::theme::Rgb;

/// The points of a line chart of `values` in `bounds`: evenly spaced, the
/// lowest value at the bottom, the highest at the top (a flat series in the
/// middle).
#[must_use]
pub fn chart_points(values: &[f64], bounds: Bounds<Pixels>) -> Vec<Point<Pixels>> {
    let (min, max) = values
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(*v), hi.max(*v))
        });
    let width = f64::from(f32::from(bounds.size.width));
    let height = f64::from(f32::from(bounds.size.height));
    let steps = values.len().saturating_sub(1).max(1);
    values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            #[allow(clippy::cast_precision_loss)]
            let x = width * i as f64 / steps as f64;
            let ratio = if max > min { (v - min) / (max - min) } else { 0.5 };
            let y = height * (1.0 - ratio);
            // Screen coordinates: far inside the f32 range.
            #[allow(clippy::cast_possible_truncation)]
            let p = point(bounds.left() + px(x as f32), bounds.top() + px(y as f32));
            p
        })
        .collect()
}

/// A small line chart; `description` is what a screen reader says (for
/// example "CPU, last minute: 12 % to 48 %").
pub fn sparkline(
    id: &'static str,
    values: Vec<f64>,
    color: Rgb,
    description: impl Into<SharedString>,
) -> impl IntoElement {
    div()
        .id(id)
        .accessible(Role::Image, description)
        .size_full()
        .child(
            canvas(
                move |bounds, _, _| chart_points(&values, bounds),
                move |_, points, window, _| {
                    let mut path = PathBuilder::stroke(px(1.5));
                    for (i, p) in points.iter().enumerate() {
                        if i == 0 {
                            path.move_to(*p);
                        } else {
                            path.line_to(*p);
                        }
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, gpui::Hsla::from(color));
                    }
                },
            )
            .size_full(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Context, Render, TestAppContext, Window, size};

    #[test]
    fn chart_points_fill_the_bounds() {
        let bounds = Bounds::new(point(px(10.0), px(20.0)), size(px(100.0), px(50.0)));
        let points = chart_points(&[1.0, 3.0, 2.0], bounds);
        assert_eq!(
            points,
            [
                point(px(10.0), px(70.0)),
                point(px(60.0), px(20.0)),
                point(px(110.0), px(45.0))
            ]
        );
        let flat = chart_points(&[5.0, 5.0], bounds);
        assert!(flat.iter().all(|p| p.y == px(45.0)));
        assert_eq!(chart_points(&[], bounds), Vec::<Point<Pixels>>::new());
    }

    struct Chart;

    impl Render for Chart {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(200.0)).h(px(40.0)).child(sparkline(
                "cpu",
                vec![1.0, 4.0, 2.0, 8.0],
                Rgb(0x0058_a6ff),
                "CPU",
            ))
        }
    }

    #[gpui::test]
    fn a_chart_is_drawn_and_described(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Chart);
        let tree = crate::testing::Tree::capture(cx);
        assert!(tree.find(Role::Image, "CPU").is_some());
    }
}
