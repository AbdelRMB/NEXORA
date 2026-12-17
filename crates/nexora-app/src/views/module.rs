//! The view of a module that is not built yet: says so instead of showing
//! made-up data.

use gpui::{Context, IntoElement, ParentElement, Render, Styled, Window, div};
use nexora_i18n::msg;
use nexora_widgets::IconName;
use nexora_widgets::feedback::EmptyState;
use nexora_widgets::navigation::ViewHeader;

use crate::nav::Page;

/// A module not available yet.
#[derive(Debug)]
pub struct ModuleView {
    page: Page,
}

impl ModuleView {
    /// The view of `page`.
    #[must_use]
    pub fn new(page: Page) -> Self {
        Self { page }
    }
}

impl Render for ModuleView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = nexora_ui::i18n::t(&self.page.label(), cx).to_string();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(ViewHeader::new(self.page.icon(), self.page.label()))
            .child(
                div().flex_1().flex().items_center().justify_center().child(
                    EmptyState::new(
                        IconName::Construction,
                        msg!("views-module-notAvailable", module = name),
                    )
                    .description(msg!("views-module-notAvailableDescription")),
                ),
            )
    }
}
