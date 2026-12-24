//! The terminals of the window: a terminal view per session, in tabs and
//! splits shown by the bottom panel, the Terminals view or a project tab.

pub mod area;
pub mod consent;
pub mod export;
pub mod forms;
pub mod grid;
pub mod keys;
pub mod latency;
pub mod layout;
pub mod page;
pub mod panes;
pub mod project;
pub mod search;
pub mod view;
pub mod workspace;

use std::sync::Arc;

use gpui::{App, AppContext, Entity, FocusHandle, Global, WeakFocusHandle, Window};

use crate::startup::Services;
pub use area::TerminalArea;
pub use view::{TerminalEvent, TerminalView};
pub use workspace::{Surface, TerminalWorkspace};

/// Initial size of a terminal, before its view is laid out.
const INITIAL: (u16, u16) = (100, 30);

/// The focus handles of the terminals, so that the window lets them have
/// Tab and their keys.
#[derive(Default)]
struct TerminalFocus(Vec<WeakFocusHandle>);

impl Global for TerminalFocus {}

fn register_focus(focus: &FocusHandle, cx: &mut App) {
    let list = &mut cx.default_global::<TerminalFocus>().0;
    list.retain(|h| h.upgrade().is_some());
    list.push(focus.downgrade());
}

/// Whether the keyboard focus is in a terminal (not in its search field).
#[must_use]
pub fn terminal_focused(window: &Window, cx: &App) -> bool {
    cx.try_global::<TerminalFocus>().is_some_and(|f| {
        f.0.iter()
            .filter_map(WeakFocusHandle::upgrade)
            .any(|h| h.is_focused(window))
    })
}

/// The bottom panel: the terminals, the first one opened when the panel
/// is first shown.
pub fn bottom_panel(services: &Arc<Services>, window: &mut Window, cx: &mut App) -> Entity<TerminalArea> {
    let workspace = workspace::workspace(services, cx);
    cx.new(|cx| TerminalArea::new(workspace, Surface::Bottom, window, cx))
}
