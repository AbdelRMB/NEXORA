//! Layers above the views: menus and popovers, modal dialogs, toasts and
//! tooltips. They are drawn after the rest of the window (`deferred`), in a
//! fixed order, and placed next to their anchor,
//! switching side when they would leave the window (`anchored`).

use crate::scale::px;
use gpui::{
    Anchor, AnyElement, App, FocusHandle, Global, InteractiveElement, IntoElement, ParentElement, Pixels,
    Point, Styled, Window, anchored, deferred, div,
};

/// Layers, from the lowest to the highest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    /// Menus, selects, popovers (`--nx-z-dropdown`).
    Dropdown = 50,
    /// Panels drawn above the content (`--nx-z-overlay`).
    Overlay = 60,
    /// Modal dialogs (`--nx-z-modal`).
    Modal = 70,
    /// Notifications (`--nx-z-toast`).
    Toast = 80,
    /// Tooltips (`--nx-z-tooltip`).
    Tooltip = 90,
}

/// Space kept between a floating element and the window edge.
const EDGE_MARGIN: f32 = 8.0;

/// `content` floating at `position` (window coordinates), attached by its
/// `corner`; it switches corner when it would leave the window.
pub fn floating(
    layer: Layer,
    position: Point<Pixels>,
    corner: Anchor,
    content: impl IntoElement,
) -> impl IntoElement {
    deferred(anchored().position(position).anchor(corner).child(content)).with_priority(layer as usize)
}

/// `content` centred on a scrim that covers the window and blocks the
/// pointer: the rest of the window is inert while it is open. The scrim is
/// placed in window coordinates, so a dialog declared inside a scrolled or
/// narrow view still covers the whole window.
pub fn modal(window: &Window, scrim: impl Into<gpui::Fill>, content: impl IntoElement) -> impl IntoElement {
    let size = window.viewport_size();
    deferred(
        anchored().position(Point::default()).child(
            div()
                .id("nexora-modal-scrim")
                .occlude()
                .w(size.width)
                .h(size.height)
                .bg(scrim)
                .flex()
                .items_center()
                .justify_center()
                .p(px(EDGE_MARGIN * 4.0))
                .child(content),
        ),
    )
    .with_priority(Layer::Modal as usize)
}

/// The priority of a list dropped from a control (select, menu): above
/// the dialogs while one is open, since the control is then in the topmost
/// one; otherwise [`Layer::Dropdown`].
#[must_use]
pub fn dropdown_priority(cx: &App) -> usize {
    if cx.try_global::<Modals>().is_some_and(Modals::any_open) {
        Layer::Modal as usize + 1
    } else {
        Layer::Dropdown as usize
    }
}

/// The open modal dialogs: while one is open, only the shortcuts of the
/// `dialog` scope apply and the focus stays inside it.
#[derive(Debug, Default)]
pub struct Modals {
    open: Vec<FocusTrap>,
    /// The panels of the dialogs drawn: what they hold can be focused.
    panels: Vec<FocusHandle>,
}

impl Global for Modals {}

impl Modals {
    /// Whether a modal dialog is open.
    #[must_use]
    pub fn any_open(&self) -> bool {
        !self.open.is_empty()
    }

    /// The topmost dialog.
    #[must_use]
    pub fn top(&self) -> Option<&FocusTrap> {
        self.open.last()
    }

    /// Opens a dialog whose focusable elements are `trap`, focusing the
    /// first one. `restore` gets the focus back when it closes.
    pub fn push(trap: FocusTrap, window: &mut Window, cx: &mut App) {
        if let Some(first) = trap.handles.first() {
            window.focus(first, cx);
        }
        cx.default_global::<Modals>().open.push(trap);
    }

    /// Replaces the focusable elements of the topmost dialog, when its
    /// content changes order (a list reordered inside the dialog).
    pub fn set_top_handles(handles: Vec<FocusHandle>, cx: &mut App) {
        if let Some(top) = cx.default_global::<Modals>().open.last_mut() {
            top.handles = handles;
        }
    }

    /// Registers the panel of a dialog being drawn, whose elements Tab
    /// goes through.
    pub fn draw(panel: &FocusHandle, window: &Window, cx: &mut App) {
        let panels = &mut cx.default_global::<Modals>().panels;
        if !panels.contains(panel) {
            panels.retain(|p| p.is_rendered(window));
            panels.push(panel.clone());
        }
    }

    /// Closes the topmost dialog and gives the focus back.
    pub fn pop(window: &mut Window, cx: &mut App) {
        let closed = cx.default_global::<Modals>().open.pop();
        if let Some(restore) = closed.and_then(|t| t.restore) {
            window.focus(&restore, cx);
        }
    }
}

/// The focusable elements of a dialog, in Tab order: Tab and Shift+Tab cycle
/// among them and never leave the dialog.
#[derive(Debug, Default)]
pub struct FocusTrap {
    handles: Vec<FocusHandle>,
    restore: Option<FocusHandle>,
}

impl FocusTrap {
    /// A trap over `handles`; `restore` is focused again when it closes
    /// (usually the element that opened it).
    #[must_use]
    pub fn new(handles: Vec<FocusHandle>, restore: Option<FocusHandle>) -> Self {
        Self { handles, restore }
    }

    /// The element to focus after the focused one (or the first).
    #[must_use]
    pub fn next(&self, window: &Window, forward: bool) -> Option<&FocusHandle> {
        let count = self.handles.len();
        if count == 0 {
            return None;
        }
        let current = self.handles.iter().position(|h| h.is_focused(window));
        let index = match (current, forward) {
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(i), true) => (i + 1) % count,
            (Some(i), false) => (i + count - 1) % count,
        };
        self.handles.get(index)
    }
}

/// Most elements Tab goes over before it gives up finding the dialog again.
const MAX_STOPS: usize = 2000;

/// Moves the focus to the next element that can have it in the dialog that
/// has it now; `false` when it is in none.
fn next_in_panel(forward: bool, window: &mut Window, cx: &mut App) -> bool {
    let Some(start) = window.focused(cx) else {
        return false;
    };
    let panel = cx.try_global::<Modals>().and_then(|m| {
        let mut panels = m.panels.iter().rev();
        panels.find(|p| p.contains(&start, window)).cloned()
    });
    let Some(panel) = panel else {
        return false;
    };
    for _ in 0..MAX_STOPS {
        if forward {
            window.focus_next(cx);
        } else {
            window.focus_prev(cx);
        }
        match window.focused(cx) {
            // Around, without anything else to focus.
            Some(now) if now == start => return false,
            Some(now) if panel.contains(&now, window) => return true,
            Some(_) => {}
            None => break,
        }
    }
    window.focus(&start, cx);
    false
}

/// Moves the focus inside the topmost dialog; returns `false` when no dialog
/// is open (the key then follows the normal Tab order).
pub fn cycle_focus(forward: bool, window: &mut Window, cx: &mut App) -> bool {
    if cx.try_global::<Modals>().is_some_and(Modals::any_open) && next_in_panel(forward, window, cx) {
        return true;
    }
    let next = cx
        .try_global::<Modals>()
        .and_then(|m| m.top())
        .and_then(|t| t.next(window, forward))
        .cloned();
    match next {
        Some(handle) => {
            window.focus(&handle, cx);
            true
        }
        None => false,
    }
}

/// Tab and Shift+Tab: inside the topmost dialog when one is open, otherwise
/// through the Tab order of the window (GPUI does not move the focus by
/// itself).
pub fn move_focus(forward: bool, window: &mut Window, cx: &mut App) {
    if cycle_focus(forward, window, cx) {
        return;
    }
    if forward {
        window.focus_next(cx);
    } else {
        window.focus_prev(cx);
    }
}

/// Erases the type of a layer, to choose between several at runtime.
pub fn any(element: impl IntoElement) -> AnyElement {
    element.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Context, Focusable, Render, TestAppContext};

    struct Dialog {
        fields: Vec<FocusHandle>,
    }

    impl Render for Dialog {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().children(
                self.fields
                    .iter()
                    .enumerate()
                    .map(|(i, h)| div().id(i).track_focus(h).w_4().h_4()),
            )
        }
    }

    impl Focusable for Dialog {
        fn focus_handle(&self, _: &App) -> FocusHandle {
            self.fields[0].clone()
        }
    }

    #[gpui::test]
    fn the_focus_cycles_inside_the_dialog_and_comes_back(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| Dialog {
            fields: (0..4).map(|_| cx.focus_handle()).collect(),
        });
        let opener = view.read_with(cx, |v, _| v.fields[3].clone());
        let fields = view.read_with(cx, |v, _| v.fields[..3].to_vec());
        cx.update(|window, cx| {
            window.focus(&opener, cx);
            Modals::push(FocusTrap::new(fields.clone(), Some(opener.clone())), window, cx);
        });
        cx.run_until_parked();
        let focused =
            |cx: &mut gpui::VisualTestContext, h: &FocusHandle| cx.update(|window, _| h.is_focused(window));
        assert!(focused(cx, &fields[0]));
        cx.update(|window, cx| assert!(cycle_focus(false, window, cx)));
        assert!(focused(cx, &fields[2]), "Shift+Tab on the first goes to the last");
        cx.update(|window, cx| assert!(cycle_focus(true, window, cx)));
        assert!(focused(cx, &fields[0]), "Tab on the last goes to the first");
        assert!(cx.update(|_, cx| cx.global::<Modals>().any_open()));
        cx.update(Modals::pop);
        assert!(focused(cx, &opener), "the opener gets the focus back");
        cx.update(|window, cx| assert!(!cycle_focus(true, window, cx)));
    }
}
