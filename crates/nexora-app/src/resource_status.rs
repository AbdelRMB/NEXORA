//! Status bar entry of the resources: a click tells what the application
//! and its terminals use. Nothing is measured while it is closed.

use gpui::{
    Anchor, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, Task, Window, anchored, deferred, div, prelude::FluentBuilder,
};
use nexora_i18n::msg;
use nexora_monitoring::resources::Use;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::layers::Layer;
use nexora_ui::scale::px;
use nexora_ui::theme::{Theme, radius};
use nexora_widgets::IconName;
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::tooltip::tooltip;

use crate::stats::Stats;
use crate::views::stats::{resource_rows, sample};

/// The resources entry of the status bar.
pub struct ResourceStatus {
    stats: Stats,
    uses: Vec<Use>,
    /// Measures while the panel is open.
    sampling: Option<Task<()>>,
    focus: FocusHandle,
}

impl std::fmt::Debug for ResourceStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResourceStatus")
            .field("open", &self.sampling.is_some())
            .finish_non_exhaustive()
    }
}

impl ResourceStatus {
    /// The entry, closed.
    pub fn new(stats: Stats, cx: &mut Context<Self>) -> Self {
        Self {
            stats,
            uses: Vec::new(),
            sampling: None,
            focus: cx.focus_handle(),
        }
    }

    fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sampling.take().is_none() {
            self.uses.clear();
            self.sampling = Some(sample(self.stats.clone(), cx, |this, uses, cx| {
                this.uses = uses;
                cx.notify();
            }));
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.sampling = None;
        cx.notify();
    }

    fn panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        deferred(
            anchored().anchor(Anchor::BottomRight).child(
                div()
                    .id("resources-popover")
                    .accessible(Role::Dialog, t(&msg!("views-stats-resources"), cx))
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                        if e.keystroke.key == "escape" {
                            this.close(cx);
                            cx.stop_propagation();
                        }
                    }))
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close(cx)))
                    .occlude()
                    .mb(px(4.0))
                    .w(px(360.0))
                    .p(px(12.0))
                    .rounded(px(radius::LG))
                    .border_1()
                    .border_color(theme.palette.border)
                    .bg(theme.palette.bg_elevated)
                    .shadow_lg()
                    .text_color(theme.palette.text)
                    .child(resource_rows(&self.uses, cx)),
            ),
        )
        .with_priority(Layer::Dropdown as usize)
    }
}

impl Render for ResourceStatus {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let open = self.sampling.is_some();
        let label = msg!("views-stats-resources");
        div()
            .relative()
            .h_full()
            .child(
                div()
                    .id("resources-indicator")
                    .accessible(Role::Button, t(&label, cx))
                    .aria_expanded(open)
                    .tab_index(0)
                    .flex()
                    .items_center()
                    .h_full()
                    .px(px(8.0))
                    .cursor_pointer()
                    .text_color(theme.palette.text_muted)
                    .hover(|s| s.bg(theme.palette.surface_hover).text_color(theme.palette.text))
                    .focus_visible(|s| s.border_2().border_color(theme.accent.color))
                    .tooltip(tooltip(label, None))
                    .child(Icon::new(IconName::Activity).size(IconSize::Xs))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle(window, cx))),
            )
            .when(open, |d| {
                d.child(div().absolute().top_0().right_0().child(self.panel(cx)))
            })
    }
}
