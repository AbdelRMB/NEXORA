//! The view of a page whose extension is off: says so, and offers to turn
//! it on.

use gpui::{Context, IntoElement, ParentElement, Render, Styled, Window, div};
use nexora_i18n::{Msg, msg};
use nexora_plugins::Extension;
use nexora_widgets::feedback::EmptyState;
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, IconName};

use super::extensions::name_of;
use crate::extensions::Extensions;
use crate::nav::{Page, Route};

/// Says that the extension of a page or of a tab is off.
pub(crate) fn turned_off(extension: &Extension, extensions: &Extensions, cx: &gpui::App) -> EmptyState {
    let (id, extensions) = (extension.manifest.id.clone(), extensions.clone());
    EmptyState::new(
        IconName::Blocks,
        msg!(
            "views-extensions-pageOff",
            name = name_of(&extension.manifest, cx).to_string()
        ),
    )
    .description(msg!("views-extensions-pageOffDescription"))
    .action(
        Button::new("extension-turn-on", msg!("views-extensions-installConfirm")).on_click(
            move |_, _, cx| {
                if let Err(e) = extensions.set(&id, true) {
                    Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                }
            },
        ),
    )
}

/// A page whose extension is off.
#[derive(Debug)]
pub struct ModuleView {
    page: Page,
    extension: Extension,
    extensions: Extensions,
}

impl ModuleView {
    /// The view of `route`, which needs `extension`.
    #[must_use]
    pub fn new(route: Route, extension: Extension, extensions: Extensions) -> Self {
        Self {
            page: route.page(),
            extension,
            extensions,
        }
    }
}

impl Render for ModuleView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(ViewHeader::new(self.page.icon(), self.page.label()))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(turned_off(&self.extension, &self.extensions, cx)),
            )
    }
}
