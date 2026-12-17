//! Icons: the only way to draw an icon, with the normalised sizes of the Go
//! version. Without a label an icon is decorative; with one it is an image
//! named for screen readers.

use gpui::{
    Animation, AnimationExt, App, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Role, Styled, Transformation, Window, div, percentage, svg,
};
use nexora_i18n::Text;
use nexora_ui::a11y::Accessible;

use crate::IconName;
use crate::style::{theme, tr};

/// The sizes of icons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IconSize {
    /// 12 px.
    Xs,
    /// 14 px.
    Sm,
    /// 16 px.
    #[default]
    Md,
    /// 20 px.
    Lg,
}

impl IconSize {
    /// The size in pixels.
    #[must_use]
    pub const fn pixels(self) -> f32 {
        match self {
            IconSize::Xs => 12.0,
            IconSize::Sm => 14.0,
            IconSize::Md => 16.0,
            IconSize::Lg => 20.0,
        }
    }
}

/// An icon.
#[derive(IntoElement)]
pub struct Icon {
    name: IconName,
    size: IconSize,
    color: Option<Hsla>,
    label: Option<Text>,
    spin: bool,
}

impl Icon {
    /// A decorative icon of `name`, 16 px, in the current text colour.
    #[must_use]
    pub fn new(name: IconName) -> Self {
        Self {
            name,
            size: IconSize::Md,
            color: None,
            label: None,
            spin: false,
        }
    }

    /// The size.
    #[must_use]
    pub fn size(mut self, size: IconSize) -> Self {
        self.size = size;
        self
    }

    /// The colour.
    #[must_use]
    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// Names the icon for screen readers (otherwise it is decorative).
    #[must_use]
    pub fn label(mut self, label: impl Into<Text>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Turns continuously (loading), unless animations are reduced.
    #[must_use]
    pub fn spin(mut self) -> Self {
        self.spin = true;
        self
    }
}

impl std::fmt::Debug for Icon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Icon")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl RenderOnce for Icon {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let size = gpui::px(self.size.pixels());
        let color = self.color.unwrap_or_else(|| theme(cx).palette.text_muted.into());
        let reduce = theme(cx).reduce_motion;
        let glyph = svg()
            .path(self.name.path())
            .size(size)
            .flex_none()
            .text_color(color);
        let glyph = if self.spin && !reduce {
            glyph
                .with_animation(
                    ElementId::Name(format!("spin-{}", self.name.path()).into()),
                    Animation::new(std::time::Duration::from_millis(800)).repeat(),
                    |svg, delta| svg.with_transformation(Transformation::rotate(percentage(delta))),
                )
                .into_any_element()
        } else {
            glyph.into_any_element()
        };
        match self.label.as_ref().map(|l| tr(l, cx)) {
            Some(label) => div()
                .id(ElementId::Name(format!("icon:{label}").into()))
                .accessible(Role::Image, label)
                .flex_none()
                .size(size)
                .child(glyph)
                .into_any_element(),
            None => div().flex_none().size(size).child(glyph).into_any_element(),
        }
    }
}
