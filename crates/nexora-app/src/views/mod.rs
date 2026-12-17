//! The views of the main area, one per route.

pub mod module;

use gpui::{AnyView, AppContext, Window};

use crate::nav::Route;

/// The view of `route`.
pub fn build(route: Route, _: &mut Window, cx: &mut gpui::App) -> AnyView {
    cx.new(|_| module::ModuleView::new(route.page())).into()
}
