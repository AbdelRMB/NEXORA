//! A labelled form field: label, control, description and error message.

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};
use nexora_i18n::Text;
use nexora_ui::scale::px;
use nexora_ui::theme::text;

use crate::style::{text_size, theme, tr};

/// A field: its label above the control, an explanation and an error below.
#[derive(IntoElement)]
pub struct Field {
    label: Text,
    description: Option<Text>,
    error: Option<Text>,
    control: AnyElement,
}

impl std::fmt::Debug for Field {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Field")
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl Field {
    /// A field labelled `label` around `control`.
    #[must_use]
    pub fn new(label: impl Into<Text>, control: impl IntoElement) -> Self {
        Self {
            label: label.into(),
            description: None,
            error: None,
            control: control.into_any_element(),
        }
    }

    /// An explanation below the control.
    #[must_use]
    pub fn description(mut self, description: impl Into<Text>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// An error below the control, announced (`None`: valid).
    #[must_use]
    pub fn error(mut self, error: Option<Text>) -> Self {
        self.error = error;
        self
    }
}

impl RenderOnce for Field {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                text_size(div(), text::SM)
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.palette.text)
                    .child(tr(&self.label, cx)),
            )
            .child(self.control)
            .when_some(self.description, |d, desc| {
                d.child(
                    text_size(div(), text::XS)
                        .text_color(theme.palette.text_muted)
                        .child(tr(&desc, cx)),
                )
            })
            .when_some(self.error, |d, error| {
                let message = tr(&error, cx);
                d.child(
                    text_size(div(), text::XS)
                        .id("field-error")
                        .role(Role::Alert)
                        .aria_label(message.clone())
                        .text_color(theme.palette.danger)
                        .child(message),
                )
            })
    }
}
