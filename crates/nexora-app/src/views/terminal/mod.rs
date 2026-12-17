//! The terminals of the window: a terminal view per session, and the
//! bottom panel that shows one.

pub mod grid;
pub mod keys;
pub mod search;
pub mod view;

use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Global, IntoElement, ParentElement, Render, Styled,
    WeakFocusHandle, Window, div,
};
use nexora_core::AppError;
use nexora_i18n::{Msg, msg};
use nexora_terminal::Options;
use nexora_widgets::IconName;
use nexora_widgets::button::{Button, ButtonVariant};
use nexora_widgets::feedback::EmptyState;

use crate::startup::Services;
pub use view::{TerminalEvent, TerminalView};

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

/// Opens a terminal in the home folder with the default shell.
///
/// # Errors
///
/// The errors of [`nexora_terminal::Manager::open`].
pub fn open_default(services: &Services) -> Result<Arc<nexora_terminal::Session>, AppError> {
    services.terminals.open(&Options {
        cols: INITIAL.0,
        rows: INITIAL.1,
        ..Options::default()
    })
}

/// The bottom panel: a terminal, opened when the panel is first shown.
pub struct TerminalPanel {
    services: Arc<Services>,
    terminal: Option<Entity<TerminalView>>,
    error: Option<AppError>,
    started: bool,
}

impl std::fmt::Debug for TerminalPanel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TerminalPanel").finish_non_exhaustive()
    }
}

impl TerminalPanel {
    /// An empty panel.
    #[must_use]
    pub fn new(services: Arc<Services>) -> Self {
        Self {
            services,
            terminal: None,
            error: None,
            started: false,
        }
    }

    /// The terminal shown, if any.
    #[must_use]
    pub fn terminal(&self) -> Option<&Entity<TerminalView>> {
        self.terminal.as_ref()
    }

    /// Opens a new terminal in the panel and focuses it.
    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.started = true;
        match open_default(&self.services) {
            Ok(session) => {
                if let Some(old) = self.terminal.take() {
                    let _ = self.services.terminals.close(&old.read(cx).session().id);
                }
                let services = self.services.clone();
                let view = cx.new(|cx| TerminalView::new(session, services, cx));
                let focus = gpui::Focusable::focus_handle(view.read(cx), cx);
                window.focus(&focus, cx);
                self.terminal = Some(view);
                self.error = None;
            }
            Err(e) => {
                tracing::warn!(error = %e, "terminal not started");
                self.error = Some(e);
            }
        }
        cx.notify();
    }
}

impl Render for TerminalPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.started {
            self.open(window, cx);
        }
        let this = cx.entity().downgrade();
        let restart = Button::new("terminal-restart", msg!("terminal-restart"))
            .variant(ButtonVariant::Secondary)
            .icon(IconName::SquareTerminal)
            .on_click(move |_, window, cx| {
                let _ = this.update(cx, |this, cx| this.open(window, cx));
            });
        div()
            .size_full()
            .when_some(self.terminal.clone(), ParentElement::child)
            .when(self.terminal.is_none(), |d| {
                let title: Msg = self
                    .error
                    .as_ref()
                    .map_or_else(|| msg!("terminal-empty"), Msg::error);
                d.flex()
                    .items_center()
                    .justify_center()
                    .child(EmptyState::new(IconName::SquareTerminal, title).action(restart))
            })
    }
}
