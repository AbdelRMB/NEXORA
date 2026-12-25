//! Buttons: text buttons with an optional icon, and icon buttons whose name
//! is shown in a tooltip. Activated by a click, Enter or Space; the focus
//! ring appears only for the keyboard.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, FocusHandle, FontWeight, Hsla, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, Role, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};
use nexora_i18n::Text;
use nexora_ui::a11y::Accessible;
use nexora_ui::scale::px;
use nexora_ui::theme::{Theme, WHITE, radius, text};

use crate::IconName;
use crate::icon::{Icon, IconSize};
use crate::style::{ring, text_size, theme, tr, transparent};
use crate::tooltip::tooltip;

/// A click handler.
pub type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The look of a button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    /// The main action: accent background.
    Primary,
    /// Bordered surface.
    #[default]
    Secondary,
    /// No background until hovered.
    Ghost,
    /// A destructive action.
    Danger,
}

/// The height of a button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    /// 24 px.
    Xs,
    /// 28 px.
    #[default]
    Sm,
    /// 32 px.
    Md,
}

impl ButtonSize {
    fn height(self) -> f32 {
        match self {
            ButtonSize::Xs => 24.0,
            ButtonSize::Sm => 28.0,
            ButtonSize::Md => 32.0,
        }
    }
}

/// Colours of a variant: background, hover background, text, border.
struct Colors {
    bg: Hsla,
    hover: Hsla,
    fg: Hsla,
    border: Hsla,
}

fn colors(variant: ButtonVariant, theme: &Theme, pressed: bool) -> Colors {
    let p = theme.palette;
    match variant {
        ButtonVariant::Primary => Colors {
            bg: theme.accent.color.into(),
            hover: theme.accent_hover().into(),
            fg: theme.accent.fg.into(),
            border: transparent(),
        },
        ButtonVariant::Secondary => Colors {
            bg: if pressed {
                p.surface_hover.into()
            } else {
                p.surface.into()
            },
            hover: p.surface_hover.into(),
            fg: p.text.into(),
            border: p.border.into(),
        },
        ButtonVariant::Ghost => Colors {
            bg: if pressed {
                p.surface_hover.into()
            } else {
                transparent()
            },
            hover: p.surface_hover.into(),
            fg: if pressed {
                p.text.into()
            } else {
                p.text_muted.into()
            },
            border: transparent(),
        },
        ButtonVariant::Danger => Colors {
            bg: p.danger_solid.into(),
            hover: p.danger_solid.mix(WHITE, 0.9).into(),
            fg: WHITE.into(),
            border: transparent(),
        },
    }
}

/// A text button.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: Text,
    variant: ButtonVariant,
    size: ButtonSize,
    icon: Option<IconName>,
    trailing: Option<IconName>,
    /// Read by screen readers instead of the label.
    name: Option<Text>,
    tooltip: Option<Text>,
    loading: bool,
    disabled: bool,
    pressed: bool,
    /// Announced as a tab, selected or not, instead of a button.
    tab: Option<bool>,
    focus: Option<FocusHandle>,
    on_click: Option<OnClick>,
}

impl std::fmt::Debug for Button {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Button")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl Button {
    /// A secondary button showing `label`.
    #[must_use]
    pub fn new(id: impl Into<ElementId>, label: impl Into<Text>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            variant: ButtonVariant::Secondary,
            size: ButtonSize::Sm,
            icon: None,
            trailing: None,
            name: None,
            tooltip: None,
            loading: false,
            disabled: false,
            pressed: false,
            tab: None,
            focus: None,
            on_click: None,
        }
    }

    /// Announces the button as a tab of a tab list, `selected` or not.
    #[must_use]
    pub const fn tab(mut self, selected: bool) -> Self {
        self.tab = Some(selected);
        self
    }

    /// The look.
    #[must_use]
    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    /// The height.
    #[must_use]
    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    /// An icon before the label.
    #[must_use]
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// An icon after the label, which is cut when it is long.
    #[must_use]
    pub fn trailing_icon(mut self, icon: IconName) -> Self {
        self.trailing = Some(icon);
        self
    }

    /// What screen readers say, when the label alone is not enough.
    #[must_use]
    pub fn accessible_name(mut self, name: impl Into<Text>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// More about the action, shown on hover.
    #[must_use]
    pub fn tooltip(mut self, about: impl Into<Text>) -> Self {
        self.tooltip = Some(about.into());
        self
    }

    /// Shows a spinner and refuses clicks.
    #[must_use]
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// Refuses clicks and leaves the Tab order.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Shown pressed (a menu it opened is open, a toggle is on).
    #[must_use]
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = pressed;
        self
    }

    /// Uses this focus handle (to focus the button from code, or to put it
    /// in a dialog's focus trap).
    #[must_use]
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// The action.
    #[must_use]
    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let label = tr(&self.label, cx);
        let c = colors(self.variant, &theme, self.pressed);
        let inert = self.disabled || self.loading;
        let (gap, pad, size) = match self.size {
            ButtonSize::Xs => (4.0, 8.0, text::XS),
            ButtonSize::Sm => (6.0, 10.0, text::SM),
            ButtonSize::Md => (8.0, 12.0, text::SM),
        };
        let leading = if self.loading {
            Some(
                Icon::new(IconName::LoaderCircle)
                    .size(IconSize::Sm)
                    .color(c.fg)
                    .spin(),
            )
        } else {
            self.icon.map(|i| Icon::new(i).size(IconSize::Sm).color(c.fg))
        };
        let name = self.name.as_ref().map_or_else(|| label.clone(), |n| tr(n, cx));
        base(self.id, name, &theme, self.focus.as_ref(), inert)
            .h(px(self.size.height()))
            .gap(px(gap))
            .px(px(pad))
            .bg(c.bg)
            .border_color(c.border)
            .text_color(c.fg)
            .when(!inert, |d| d.hover(move |s| s.bg(c.hover)))
            .map(|d| text_size(d, size))
            .when_some(self.tab, |d, selected| d.role(Role::Tab).aria_selected(selected))
            .when_some(leading, ParentElement::child)
            .map(|d| match self.trailing {
                Some(icon) => d
                    .child(div().max_w(px(260.0)).truncate().child(label))
                    .child(Icon::new(icon).size(IconSize::Xs).color(c.fg)),
                None => d.child(label),
            })
            .when_some(self.tooltip, |d, about| d.tooltip(tooltip(about, None)))
            .when_some(self.on_click.filter(|_| !inert), |d, handler| {
                d.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}

/// The common frame of buttons: role, name, focus, shape.
fn base(
    id: ElementId,
    label: gpui::SharedString,
    theme: &Theme,
    focus: Option<&FocusHandle>,
    inert: bool,
) -> gpui::Stateful<gpui::Div> {
    let ring = ring(theme);
    div()
        .id(id)
        .accessible(Role::Button, label)
        .when_some(focus.filter(|_| !inert), |d, focus| {
            d.track_focus(&focus.clone().tab_stop(true))
        })
        .when(focus.is_none() && !inert, |d| d.tab_index(0))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .whitespace_nowrap()
        .rounded(px(radius::MD))
        .border_1()
        .font_weight(FontWeight::MEDIUM)
        .when(inert, |d| d.opacity(0.5))
        .when(!inert, Styled::cursor_pointer)
        .focus_visible(move |s| s.border_color(ring))
}

/// A square button showing an icon; its name is read by screen readers and
/// shown in a tooltip, with its shortcut.
#[derive(IntoElement)]
#[expect(clippy::struct_excessive_bools, reason = "independent builder flags")]
pub struct IconButton {
    id: ElementId,
    icon: IconName,
    label: Text,
    shortcut: Option<String>,
    variant: ButtonVariant,
    size: ButtonSize,
    tooltip: bool,
    color: Option<Hsla>,
    loading: bool,
    disabled: bool,
    pressed: bool,
    focus: Option<FocusHandle>,
    on_click: Option<OnClick>,
}

impl std::fmt::Debug for IconButton {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IconButton")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl IconButton {
    /// A ghost icon button named `label`.
    #[must_use]
    pub fn new(id: impl Into<ElementId>, icon: IconName, label: impl Into<Text>) -> Self {
        Self {
            id: id.into(),
            icon,
            label: label.into(),
            shortcut: None,
            variant: ButtonVariant::Ghost,
            size: ButtonSize::Sm,
            tooltip: true,
            color: None,
            loading: false,
            disabled: false,
            pressed: false,
            focus: None,
            on_click: None,
        }
    }

    /// The colour of the icon, instead of the one of the variant.
    #[must_use]
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    /// The shortcut shown in the tooltip (`Mod+Shift+P`).
    #[must_use]
    pub fn shortcut(mut self, keys: impl Into<String>) -> Self {
        self.shortcut = Some(keys.into());
        self
    }

    /// The look.
    #[must_use]
    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    /// The size.
    #[must_use]
    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    /// Without tooltip (the name stays for screen readers).
    #[must_use]
    pub fn no_tooltip(mut self) -> Self {
        self.tooltip = false;
        self
    }

    /// Shows a spinner and refuses clicks.
    #[must_use]
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// Refuses clicks.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Shown pressed.
    #[must_use]
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = pressed;
        self
    }

    /// Uses this focus handle.
    #[must_use]
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// The action.
    #[must_use]
    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let label = tr(&self.label, cx);
        let c = colors(self.variant, &theme, self.pressed);
        let inert = self.disabled || self.loading;
        let side = self.size.height();
        let icon_size = if self.size == ButtonSize::Md {
            IconSize::Md
        } else {
            IconSize::Sm
        };
        let icon = if self.loading {
            Icon::new(IconName::LoaderCircle)
                .size(icon_size)
                .color(c.fg)
                .spin()
        } else {
            Icon::new(self.icon)
                .size(icon_size)
                .color(self.color.unwrap_or(c.fg))
        };
        let hover_fg: Hsla = theme.palette.text.into();
        let ghost = self.variant == ButtonVariant::Ghost;
        let tip = self
            .tooltip
            .then(|| tooltip(self.label.clone(), self.shortcut.as_deref()));
        base(self.id, label, &theme, self.focus.as_ref(), inert)
            .size(px(side))
            .bg(c.bg)
            .border_color(c.border)
            .text_color(c.fg)
            .when(!inert, |d| {
                d.hover(move |s| {
                    let s = s.bg(c.hover);
                    if ghost { s.text_color(hover_fg) } else { s }
                })
            })
            .child(icon)
            .when_some(tip, StatefulInteractiveElement::tooltip)
            .when_some(self.on_click.filter(|_| !inert), |d, handler| {
                d.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}
