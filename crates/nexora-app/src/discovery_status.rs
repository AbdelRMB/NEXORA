//! Status bar entry of discovery: a search in progress with the projects
//! found so far, or idle. Opens the Projects view.

use std::sync::Arc;

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, Role, StatefulInteractiveElement,
    Styled, WeakEntity, Window, div,
};
use nexora_discovery::events as discovery_events;
use nexora_i18n::{Msg, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::px;
use nexora_ui::state::observe_events;
use nexora_ui::theme::Theme;
use nexora_widgets::IconName;
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::tooltip::tooltip;

use crate::discovery::Discovery;
use crate::nav::{Page, Route};
use crate::shell::Shell;

/// What the entry says.
fn label(found: Option<i64>) -> Msg {
    match found {
        Some(found) => msg!("projects-statusBar-running", found = found),
        None => msg!("projects-statusBar-idle"),
    }
}

/// The discovery entry of the status bar.
pub struct DiscoveryStatus {
    discovery: Arc<Discovery>,
    shell: WeakEntity<Shell>,
}

impl std::fmt::Debug for DiscoveryStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DiscoveryStatus").finish_non_exhaustive()
    }
}

impl DiscoveryStatus {
    /// The entry, redrawn as the search moves on.
    pub fn new(discovery: Arc<Discovery>, shell: WeakEntity<Shell>, cx: &mut Context<Self>) -> Self {
        observe_events(
            cx,
            &[
                discovery_events::STARTED,
                discovery_events::PROGRESS,
                discovery_events::COMPLETED,
                discovery_events::FAILED,
            ],
            |_: &mut Self, _, cx| cx.notify(),
        );
        Self { discovery, shell }
    }
}

impl Render for DiscoveryStatus {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let running = self.discovery.is_awaited();
        let found = running.then(|| self.discovery.progress().map_or(0, |p| p.totals.github));
        let shell = self.shell.clone();
        div()
            .id("discovery-status")
            .accessible(Role::Link, t(&msg!("projects-statusBar-open"), cx))
            .tab_index(0)
            .flex()
            .items_center()
            .gap(px(6.0))
            .h_full()
            .px(px(8.0))
            .cursor_pointer()
            .text_color(if running {
                theme.palette.text_muted
            } else {
                theme.palette.text_faint
            })
            .hover(|s| s.bg(theme.palette.surface_hover))
            .tooltip(tooltip(msg!("projects-statusBar-open"), None))
            .child(
                Icon::new(IconName::FolderGit2)
                    .size(IconSize::Xs)
                    .color(if running {
                        gpui::Hsla::from(theme.accent.color)
                    } else {
                        theme.palette.text_faint.into()
                    }),
            )
            .child(t(&label(found), cx))
            .on_click(move |_, window, cx| {
                let _ = shell.update(cx, |s, cx| s.navigate(Route::Page(Page::Projects), window, cx));
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_says_whether_a_search_runs() {
        assert_eq!(label(None), msg!("projects-statusBar-idle"));
        assert_eq!(label(Some(3)), msg!("projects-statusBar-running", found = 3));
    }
}
