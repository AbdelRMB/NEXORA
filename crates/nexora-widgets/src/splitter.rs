//! Resizable and collapsible panels: a panel of a given size (sidebar,
//! bottom or right panel) next to the rest of the space, with a separator
//! that is dragged, or focused and moved with the arrow keys (Enter
//! collapses or restores the panel).

use gpui::{
    AnyElement, App, AppContext, Axis, Context, ElementId, Empty, Entity, EventEmitter, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Pixels, Render, RenderOnce, Role, StatefulInteractiveElement,
    Styled, Window, div, prelude::FluentBuilder,
};
use nexora_i18n::Text;
use nexora_ui::a11y::Accessible;
use nexora_ui::scale::px;

use crate::style::{theme, tr};

/// Arrow key step, in pixels.
pub const KEY_STEP: f32 = 16.0;

/// Which side of the split the sized panel is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelSide {
    /// Left (horizontal split) or top (vertical split).
    Start,
    /// Right or bottom.
    End,
}

/// The size of a panel changed (to save the layout).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelResized {
    /// The size, in pixels, when expanded.
    pub size: f32,
    /// Collapsed.
    pub collapsed: bool,
}

/// The size of a panel and its limits.
#[derive(Clone, Debug)]
pub struct PanelState {
    size: f32,
    min: f32,
    max: f32,
    collapsible: bool,
    collapsed_size: f32,
    collapsed: bool,
}

impl EventEmitter<PanelResized> for PanelState {}

impl PanelState {
    /// A panel of `size` pixels, between `min` and `max`.
    #[must_use]
    pub fn new(size: f32, min: f32, max: f32) -> Self {
        Self {
            size: size.clamp(min, max),
            min,
            max,
            collapsible: false,
            collapsed_size: 0.0,
            collapsed: false,
        }
    }

    /// Can be collapsed to `collapsed_size` pixels (0: hidden).
    #[must_use]
    pub fn collapsible(mut self, collapsed_size: f32, collapsed: bool) -> Self {
        self.collapsible = true;
        self.collapsed_size = collapsed_size;
        self.collapsed = collapsed;
        self
    }

    /// The size shown.
    #[must_use]
    pub fn shown(&self) -> f32 {
        if self.collapsed {
            self.collapsed_size
        } else {
            self.size
        }
    }

    /// Whether it is collapsed.
    #[must_use]
    pub fn is_collapsed(&self) -> bool {
        self.collapsed
    }

    /// The size when expanded.
    #[must_use]
    pub fn size(&self) -> f32 {
        self.size
    }

    /// Resizes to `size` pixels: below half the minimum, a collapsible panel
    /// collapses; otherwise the size stays within the limits.
    pub fn resize(&mut self, size: f32, cx: &mut Context<Self>) {
        let (collapsed, size) = if self.collapsible && size < self.min / 2.0 {
            (true, self.size)
        } else {
            (false, size.clamp(self.min, self.max))
        };
        self.update(size, collapsed, cx);
    }

    /// Collapses or restores the panel.
    pub fn set_collapsed(&mut self, collapsed: bool, cx: &mut Context<Self>) {
        if self.collapsible {
            self.update(self.size, collapsed, cx);
        }
    }

    /// Collapses an expanded panel, restores a collapsed one.
    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        self.set_collapsed(!self.collapsed, cx);
    }

    fn update(&mut self, size: f32, collapsed: bool, cx: &mut Context<Self>) {
        if (size - self.size).abs() < 0.5 && collapsed == self.collapsed {
            return;
        }
        self.size = size;
        self.collapsed = collapsed;
        cx.emit(PanelResized { size, collapsed });
        cx.notify();
    }
}

/// A separator being dragged.
#[derive(Debug)]
struct SeparatorDrag(gpui::EntityId);

/// What follows the pointer while dragging a separator: nothing.
#[derive(Debug)]
struct NoPreview;

impl Render for NoPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// A panel of a given size and the rest of the space, split along `axis`.
#[derive(IntoElement)]
pub struct Splitter {
    id: ElementId,
    axis: Axis,
    side: PanelSide,
    state: Entity<PanelState>,
    label: Text,
    panel: AnyElement,
    rest: AnyElement,
}

impl std::fmt::Debug for Splitter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Splitter")
            .field("axis", &self.axis)
            .finish_non_exhaustive()
    }
}

impl Splitter {
    /// `panel` on `side`, sized by `state`, and `rest`; `label` names the
    /// separator for screen readers. `Axis::Horizontal` puts them side by side.
    #[must_use]
    pub fn new(
        id: impl Into<ElementId>,
        axis: Axis,
        side: PanelSide,
        state: &Entity<PanelState>,
        label: impl Into<Text>,
        panel: impl IntoElement,
        rest: impl IntoElement,
    ) -> Self {
        Self {
            id: id.into(),
            axis,
            side,
            state: state.clone(),
            label: label.into(),
            panel: panel.into_any_element(),
            rest: rest.into_any_element(),
        }
    }
}

fn along(axis: Axis, p: gpui::Point<Pixels>) -> f32 {
    f32::from(match axis {
        Axis::Horizontal => p.x,
        Axis::Vertical => p.y,
    })
}

impl RenderOnce for Splitter {
    #[allow(clippy::too_many_lines, reason = "the separator with its keys and drag")]
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let (axis, side) = (self.axis, self.side);
        let state = self.state.read(cx);
        let shown = state.shown();
        let (expanded_size, min, max, collapsed) = (state.size, state.min, state.max, state.collapsed);
        let entity_id = self.state.entity_id();
        let (keys, drag, drop) = (self.state.clone(), self.state.clone(), self.state.clone());
        let horizontal = axis == Axis::Horizontal;
        let panel = div()
            .flex_shrink_0()
            .overflow_hidden()
            .map(|d| {
                if horizontal {
                    d.w(px(shown)).h_full()
                } else {
                    d.h(px(shown)).w_full()
                }
            })
            .child(self.panel);
        let rest = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(self.rest);
        let accent = theme.accent.color;
        let separator = div()
            .id("separator")
            .accessible(Role::Splitter, tr(&self.label, cx))
            .aria_numeric_value(f64::from(expanded_size))
            .aria_expanded(!collapsed)
            .tab_index(0)
            .relative()
            .flex_shrink_0()
            .bg(theme.palette.border)
            .map(|d| {
                if horizontal {
                    d.w(px(1.0)).h_full()
                } else {
                    d.h(px(1.0)).w_full()
                }
            })
            .hover(move |s| s.bg(accent))
            .focus_visible(move |s| s.bg(accent))
            // A wider grip than the line.
            .child(
                div()
                    .id("grip")
                    .absolute()
                    .map(|d| {
                        if horizontal {
                            d.top_0().bottom_0().left(px(-3.0)).w(px(7.0)).cursor_col_resize()
                        } else {
                            d.left_0().right_0().top(px(-3.0)).h(px(7.0)).cursor_row_resize()
                        }
                    })
                    .on_drag(SeparatorDrag(entity_id), |_, _, _, cx| cx.new(|_| NoPreview)),
            )
            .on_key_down(move |event: &KeyDownEvent, _, cx| {
                let toward_end = matches!(event.keystroke.key.as_str(), "right" | "down");
                let toward_start = matches!(event.keystroke.key.as_str(), "left" | "up");
                let grow = if side == PanelSide::Start {
                    toward_end
                } else {
                    toward_start
                };
                let shrink = if side == PanelSide::Start {
                    toward_start
                } else {
                    toward_end
                };
                let key = event.keystroke.key.as_str();
                if !(grow || shrink || matches!(key, "enter" | "home" | "end")) {
                    return;
                }
                cx.stop_propagation();
                keys.update(cx, |state, cx| match key {
                    "enter" => state.toggle(cx),
                    "home" => state.resize(min, cx),
                    "end" => state.resize(max, cx),
                    _ if grow => state.resize(state.shown() + KEY_STEP, cx),
                    _ if !state.collapsed => state.resize(state.size - KEY_STEP, cx),
                    _ => {}
                });
            });
        let mut row = div()
            .id(self.id)
            .flex()
            .size_full()
            .when(!horizontal, Styled::flex_col)
            .on_drag_move::<SeparatorDrag>(move |event, _, cx| {
                if event.drag(cx).0 != entity_id {
                    return;
                }
                let pointer = along(axis, event.event.position);
                let (start, length) = if horizontal {
                    (
                        f32::from(event.bounds.origin.x),
                        f32::from(event.bounds.size.width),
                    )
                } else {
                    (
                        f32::from(event.bounds.origin.y),
                        f32::from(event.bounds.size.height),
                    )
                };
                let wanted = match side {
                    PanelSide::Start => pointer - start,
                    PanelSide::End => start + length - pointer,
                };
                let wanted = nexora_ui::scale::current().logical(wanted);
                drag.update(cx, |state, cx| state.resize(wanted, cx));
            })
            .on_drop(move |_: &SeparatorDrag, _, cx| drop.update(cx, |_, cx| cx.notify()));
        row = match side {
            PanelSide::Start => row.child(panel).child(separator).child(rest),
            PanelSide::End => row.child(rest).child(separator).child(panel),
        };
        row
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

    #[gpui::test]
    fn a_panel_stays_in_its_limits_and_collapses_below_half_its_minimum(cx: &mut TestAppContext) {
        let panel = cx.new(|_| PanelState::new(208.0, 160.0, 400.0).collapsible(48.0, false));
        panel.update(cx, |p, cx| {
            p.resize(1000.0, cx);
            assert!((p.shown() - 400.0).abs() < f32::EPSILON);
            p.resize(120.0, cx);
            assert!((p.shown() - 160.0).abs() < f32::EPSILON, "clamped to the minimum");
            p.resize(70.0, cx);
            assert!(p.is_collapsed());
            assert!((p.shown() - 48.0).abs() < f32::EPSILON, "collapsed size");
            p.toggle(cx);
            assert!((p.shown() - 160.0).abs() < f32::EPSILON, "restored to its size");
        });
        let fixed = cx.new(|_| PanelState::new(200.0, 120.0, 300.0));
        fixed.update(cx, |p, cx| {
            p.resize(10.0, cx);
            assert!(!p.is_collapsed(), "not collapsible");
            p.toggle(cx);
            assert!(!p.is_collapsed());
        });
    }
}
