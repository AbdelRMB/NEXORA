//! Animations, with the curve of the Go version (`--nx-ease`) and the
//! "reduce animations" setting: when it is on, elements appear in their final
//! state at once.

use gpui::{Animation, AnimationExt, AnyElement, ElementId, IntoElement, Styled};

use crate::theme::{Speed, Theme};

/// `cubic-bezier(0.2, 0, 0, 1)`: fast start, soft end.
#[must_use]
pub fn ease(t: f32) -> f32 {
    cubic_bezier(0.2, 0.0, 0.0, 1.0, t)
}

/// The CSS `cubic-bezier(x1, y1, x2, y2)` timing function at `t` in 0..=1.
#[must_use]
pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let curve = |a: f32, b: f32, s: f32| {
        let u = 1.0 - s;
        3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
    };
    // Find s where x(s) = t (x is monotonic for x1, x2 in 0..=1): bisection.
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..30 {
        let mid = f32::midpoint(lo, hi);
        if curve(x1, x2, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    curve(y1, y2, f32::midpoint(lo, hi))
}

/// `element` fading in over the `speed` of the theme; shown at once when
/// animations are reduced.
pub fn fade_in<E>(element: E, id: impl Into<ElementId>, speed: Speed, theme: &Theme) -> AnyElement
where
    E: IntoElement + Styled + 'static,
{
    let duration = theme.duration(speed);
    if duration.is_zero() {
        return element.into_any_element();
    }
    element
        .with_animation(id, Animation::new(duration).with_easing(ease), |el, delta| {
            el.opacity(delta)
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_matches_css() {
        assert!(ease(0.0).abs() < 1e-4);
        assert!((ease(1.0) - 1.0).abs() < 1e-4);
        // Fast start: well past half-way at a quarter of the time.
        assert!(ease(0.25) > 0.6, "{}", ease(0.25));
        // Linear bezier is the identity.
        for t in [0.1, 0.5, 0.9] {
            assert!((cubic_bezier(0.0, 0.0, 1.0, 1.0, t) - t).abs() < 1e-3);
        }
        let mut last = 0.0;
        for i in 0..=100 {
            #[allow(clippy::cast_precision_loss)]
            let v = ease(i as f32 / 100.0);
            assert!(v + 1e-5 >= last, "monotonic");
            last = v;
        }
    }
}
