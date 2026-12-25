//! Content above the rest of the window: a `Popover` opened by a button
//! keeps the focus until it closes (Escape, or a click elsewhere); a hover
//! card shows after the pointer rests on an element, and stays while the
//! pointer is on it.

use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, AnyView, App, AppContext, Context, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, Role, Styled, Window, anchored,
    deferred, div,
};
use nexora_i18n::Text;
use nexora_ui::a11y::Accessible;
use nexora_ui::layers::dropdown_priority;
use nexora_ui::scale::px;
use nexora_ui::theme::{Theme, radius};

use crate::style::{theme, tr};

type Content = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// The surface of both.
fn surface<S: Styled>(element: S, theme: &Theme) -> S {
    element
        .p(px(12.0))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(theme.palette.border)
        .bg(theme.palette.bg_elevated)
        .text_color(theme.palette.text)
        .shadow_lg()
}

/// The popover closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PopoverClosed;

/// Content opened by a button. Place it right after the button; it draws
/// nothing while closed.
pub struct Popover {
    label: Text,
    content: Content,
    open: bool,
    focus: FocusHandle,
    restore: Option<FocusHandle>,
}

impl std::fmt::Debug for Popover {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Popover")
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<PopoverClosed> for Popover {}

impl Popover {
    /// A closed popover named `label` (for screen readers); `content` is
    /// built while it is open.
    pub fn new(
        label: impl Into<Text>,
        content: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            label: label.into(),
            content: Rc::new(content),
            open: false,
            focus: cx.focus_handle(),
            restore: None,
        }
    }

    /// Whether it is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens or closes it.
    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            self.close(window, cx);
            return;
        }
        self.restore = window.focused(cx);
        self.open = true;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Closes it and gives the focus back.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.open) {
            return;
        }
        if let Some(restore) = self.restore.take() {
            window.focus(&restore, cx);
        }
        cx.emit(PopoverClosed);
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            cx.stop_propagation();
            self.close(window, cx);
        }
    }
}

impl Focusable for Popover {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Popover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div().into_any_element();
        }
        let theme = theme(cx);
        let content = (self.content.clone())(window, cx);
        let panel = surface(
            div()
                .id("popover")
                .accessible(Role::Dialog, tr(&self.label, cx))
                .track_focus(&self.focus)
                .on_key_down(cx.listener(Self::on_key))
                .occlude()
                .max_w(px(420.0)),
            &theme,
        )
        .on_mouse_down_out(cx.listener(|this, _, window, cx| this.close(window, cx)))
        .child(content);
        deferred(
            anchored()
                .anchor(Anchor::TopLeft)
                .snap_to_window_with_margin(px(8.0))
                .child(div().mt(px(4.0)).child(panel)),
        )
        .with_priority(dropdown_priority(cx))
        .into_any_element()
    }
}

/// What a hover card shows.
struct HoverCard {
    content: Content,
}

impl Render for HoverCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if crate::menu::any_open(cx) || crate::dialog::covers_pointer(window, cx) {
            return div();
        }
        let theme = theme(cx);
        let content = (self.content.clone())(window, cx);
        surface(div().max_w(px(360.0)), &theme).child(content)
    }
}

/// A builder for `.hoverable_tooltip(…)`: a card the pointer can enter. It
/// only adds to what is already readable or reachable: the keyboard does not
/// open it.
pub fn hover_card(
    content: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let content: Content = Rc::new(content);
    move |_, cx| {
        let content = content.clone();
        cx.new(|_| HoverCard { content }).into()
    }
}
