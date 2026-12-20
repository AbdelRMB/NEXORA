//! Scrolling areas: a scrollbar when the content does not fit, and the wheel
//! kept by the area under the pointer (the page behind it does not move).
//!
//! The layout of the wrapped element is untouched: it takes the place it would
//! have had, and the bar is drawn over its edge.

use gpui::{
    AnyElement, App, Axis, Bounds, DispatchPhase, Div, Element, ElementId, GlobalElementId, Hitbox,
    HitboxBehavior, InspectorElementId, IntoElement, LayoutId, ParentElement, Pixels, ScrollEvent,
    ScrollHandle, Stateful, StatefulInteractiveElement, Styled, UniformList, UniformListScrollHandle, Window,
    div,
};

use crate::navigation::{ScrollSource, Scrollbar};

/// An element that scrolls.
pub trait Scrollable: Element + Sized {
    /// Where its position is kept.
    type Handle: Clone + Default + 'static;

    /// Follows `handle`.
    #[must_use]
    fn follow(self, handle: &Self::Handle) -> Self;

    /// The position in pixels behind `handle`.
    fn pixels(handle: &Self::Handle) -> ScrollHandle;

    /// A vertical scrollbar, the position being kept with the element.
    /// Last of the chain: the result has no style of its own.
    #[must_use]
    fn scrollbar(self) -> Scrolled<Self> {
        Scrolled {
            id: self.id().map(|id| ElementId::from((id, "scrolled"))),
            inner: Some(self),
            handle: None,
            axis: Axis::Vertical,
        }
    }

    /// [`scrollbar`](Self::scrollbar) for a view that moves the content itself.
    #[must_use]
    fn scrollbar_for(self, handle: &Self::Handle) -> Scrolled<Self> {
        Scrolled {
            handle: Some(handle.clone()),
            ..self.scrollbar()
        }
    }

    /// A horizontal scrollbar, for an element that only scrolls sideways.
    #[must_use]
    fn scrollbar_x(self) -> Scrolled<Self> {
        Scrolled {
            axis: Axis::Horizontal,
            ..self.scrollbar()
        }
    }
}

impl Scrollable for Stateful<Div> {
    type Handle = ScrollHandle;

    fn follow(self, handle: &ScrollHandle) -> Self {
        self.track_scroll(handle)
    }

    fn pixels(handle: &ScrollHandle) -> ScrollHandle {
        handle.clone()
    }
}

impl Scrollable for UniformList {
    type Handle = UniformListScrollHandle;

    fn follow(self, handle: &UniformListScrollHandle) -> Self {
        self.track_scroll(handle)
    }

    fn pixels(handle: &UniformListScrollHandle) -> ScrollHandle {
        handle.0.borrow().base_handle.clone()
    }
}

/// A scrolling element with its scrollbar ([`Scrollable`]).
pub struct Scrolled<E: Scrollable> {
    id: Option<ElementId>,
    inner: Option<E>,
    handle: Option<E::Handle>,
    axis: Axis,
}

impl<E: Scrollable> std::fmt::Debug for Scrolled<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scrolled")
            .field("axis", &self.axis)
            .finish_non_exhaustive()
    }
}

/// What [`Scrolled`] keeps from its layout to its painting.
pub struct Area {
    inner: AnyElement,
    handle: ScrollHandle,
}

impl std::fmt::Debug for Area {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Area")
            .field("handle", &self.handle)
            .finish_non_exhaustive()
    }
}

impl<E: Scrollable> Element for Scrolled<E> {
    type RequestLayoutState = Option<Area>;
    type PrepaintState = Option<(Hitbox, AnyElement)>;

    fn id(&self) -> Option<ElementId> {
        self.id.clone()
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let given = self.handle.take();
        let handle = match (given, id) {
            (Some(handle), _) => handle,
            (None, Some(id)) => window.with_element_state(id, |kept: Option<E::Handle>, _| {
                let handle = kept.unwrap_or_default();
                (handle.clone(), handle)
            }),
            (None, None) => E::Handle::default(),
        };
        let Some(inner) = self.inner.take() else {
            return (window.request_layout(gpui::Style::default(), [], cx), None);
        };
        let mut inner = inner.follow(&handle).into_any_element();
        let layout = inner.request_layout(window, cx);
        let handle = E::pixels(&handle);
        (layout, Some(Area { inner, handle }))
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        area: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let area = area.as_mut()?;
        area.inner.prepaint(window, cx);
        // Over the content: an area that blocks the mouse would hide one below it.
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let source = ScrollSource::Handle(area.handle.clone());
        let bar = match self.axis {
            Axis::Vertical => Scrollbar::vertical("scrollbar", source),
            Axis::Horizontal => Scrollbar::horizontal("scrollbar", source),
        };
        // The content is laid out: the bar shows this frame, not the one before.
        let mut bar = div()
            .relative()
            .w(bounds.size.width)
            .h(bounds.size.height)
            .child(bar)
            .into_any_element();
        bar.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
        Some((hitbox, bar))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        area: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (Some(area), Some((hitbox, bar))) = (area, prepaint) else {
            return;
        };
        // Listeners run from the last to the first: the content scrolls, then
        // this one keeps the event from the areas around.
        let (hitbox, handle, axis) = (hitbox.clone(), area.handle.clone(), self.axis);
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || !hitbox.should_handle_scroll(window) {
                return;
            }
            let max = handle.max_offset();
            let keeps = match axis {
                Axis::Vertical => f32::from(max.y) > 0.5,
                Axis::Horizontal => {
                    let delta = event.delta.pixel_delta(window.line_height());
                    f32::from(max.x) > 0.5 && delta.x.abs() > delta.y.abs()
                }
            };
            if keeps {
                cx.stop_propagation();
            }
        });
        area.inner.paint(window, cx);
        bar.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use gpui::{
        Context, InteractiveElement, Render, ScrollDelta, TestAppContext, VisualTestContext, point, px, size,
    };
    use nexora_ui::theme::Theme;

    use super::*;

    /// A page of 900 px in a window of 300, with a block of `lines` lines of
    /// 20 px in 100 at its top.
    struct Page {
        whole: ScrollHandle,
        block: ScrollHandle,
        lines: usize,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let block = div()
                .id("block")
                .h(px(100.0))
                .flex_none()
                .overflow_y_scroll()
                .children((0..self.lines).map(|_| div().h(px(20.0))))
                .scrollbar_for(&self.block);
            div()
                .id("page")
                .size_full()
                .overflow_y_scroll()
                .child(block)
                .child(div().h(px(800.0)))
                .scrollbar_for(&self.whole)
        }
    }

    fn open(lines: usize, cx: &mut TestAppContext) -> (ScrollHandle, ScrollHandle, &mut VisualTestContext) {
        cx.update(|cx| cx.set_global(Theme::default()));
        let (page, block) = (ScrollHandle::new(), ScrollHandle::new());
        let (p, b) = (page.clone(), block.clone());
        let (_, cx) = cx.add_window_view(move |_, _| Page {
            whole: p,
            block: b,
            lines,
        });
        cx.simulate_resize(size(px(400.0), px(300.0)));
        cx.run_until_parked();
        (page, block, cx)
    }

    fn wheel(y: f32, by: f32, cx: &mut VisualTestContext) {
        cx.simulate_event(ScrollEvent {
            position: point(px(50.0), px(y)),
            delta: ScrollDelta::Pixels(point(px(0.0), px(by))),
            ..Default::default()
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn the_wheel_stays_in_the_block_under_the_pointer(cx: &mut TestAppContext) {
        let (page, block, cx) = open(10, cx);
        wheel(50.0, -40.0, cx);
        assert_eq!(block.offset().y, px(-40.0));
        assert_eq!(page.offset().y, px(0.0));
        // At its end too.
        wheel(50.0, -500.0, cx);
        wheel(50.0, -500.0, cx);
        assert_eq!(block.offset().y, px(-100.0));
        assert_eq!(page.offset().y, px(0.0));
        // Beside the block, the page moves.
        wheel(200.0, -40.0, cx);
        assert_eq!(page.offset().y, px(-40.0));
    }

    #[gpui::test]
    fn a_block_that_fits_lets_the_page_scroll(cx: &mut TestAppContext) {
        let (page, block, cx) = open(2, cx);
        wheel(50.0, -40.0, cx);
        assert_eq!(block.offset().y, px(0.0));
        assert_eq!(page.offset().y, px(-40.0));
    }

    #[gpui::test]
    fn the_bar_scrolls_the_area(cx: &mut TestAppContext) {
        let (page, _, cx) = open(2, cx);
        // The bottom of the track, on the right edge.
        cx.simulate_click(point(px(396.0), px(298.0)), gpui::Modifiers::default());
        cx.run_until_parked();
        assert_eq!(page.offset().y, px(-600.0));
    }
}
