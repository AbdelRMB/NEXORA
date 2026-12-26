//! The background jobs in the status bar: a count, and a popover to pause,
//! resume or cancel each job.

use gpui::{
    Anchor, AnyElement, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Render, Role, StatefulInteractiveElement, Styled, Window, anchored, deferred, div,
    prelude::FluentBuilder,
};
use nexora_core::events::{JOB_FINISHED, JOB_PROGRESS};
use nexora_i18n::{Msg, Text, msg};
use nexora_jobs::{Info, Manager, State};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::layers::Layer;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::IconName;
use nexora_widgets::button::{ButtonSize, IconButton};
use nexora_widgets::feedback::ProgressBar;
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::toast::{ToastOptions, Toasts};

/// The name of a job kind; unknown kinds show as they are.
fn kind_label(kind: &str) -> Text {
    match kind {
        crate::discovery::JOB_KIND => msg!("shell-jobs-kinds-discovery-scan").into(),
        crate::discovery::MOVE_KIND => msg!("shell-jobs-kinds-projects-move").into(),
        other => Text::data(other.to_string()),
    }
}

fn state_label(state: State) -> Msg {
    match state {
        State::Queued => msg!("shell-jobs-states-queued"),
        State::Running => msg!("shell-jobs-states-running"),
        State::Paused => msg!("shell-jobs-states-paused"),
        State::Succeeded => msg!("shell-jobs-states-succeeded"),
        State::Failed => msg!("shell-jobs-states-failed"),
        State::Cancelled => msg!("shell-jobs-states-cancelled"),
    }
}

#[derive(Clone, Copy)]
enum Control {
    Pause,
    Resume,
    Cancel,
}

/// The jobs indicator of the status bar (hidden when no job runs).
pub struct JobsIndicator {
    jobs: Manager,
    list: Vec<Info>,
    open: bool,
    focus: FocusHandle,
}

impl std::fmt::Debug for JobsIndicator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JobsIndicator")
            .field("jobs", &self.list.len())
            .finish_non_exhaustive()
    }
}

impl JobsIndicator {
    /// The indicator of the jobs of `jobs`, refreshed by their events.
    pub fn new(jobs: Manager, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[JOB_PROGRESS, JOB_FINISHED], |this: &mut Self, _, cx| {
            this.refresh(cx);
        });
        let list = jobs.list();
        Self {
            jobs,
            list,
            open: false,
            focus: cx.focus_handle(),
        }
    }

    /// Reads the jobs again.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.list = self.jobs.list();
        if self.list.is_empty() {
            self.open = false;
        }
        cx.notify();
    }

    fn control(&mut self, info: &Info, control: Control, cx: &mut Context<Self>) {
        let done = match control {
            Control::Pause => self.jobs.pause(&info.id),
            Control::Resume => self.jobs.resume(&info.id),
            Control::Cancel => self.jobs.cancel(&info.id),
        };
        if let Err(e) = done {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
        self.refresh(cx);
    }

    fn set_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.open = open;
        if open {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    fn row(i: usize, info: &Info, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let kind = nexora_ui::i18n::text(&kind_label(&info.kind), cx);
        let paused = info.state == State::Paused;
        let controllable = paused || info.state == State::Running;
        #[allow(clippy::cast_precision_loss, reason = "progress units")]
        let (value, max) = if info.total > 0 {
            (Some(info.done as f64), info.total as f64)
        } else {
            (None, 100.0)
        };
        let (pause_info, cancel_info) = (info.clone(), info.clone());
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .py(px(8.0))
            .when(i > 0, |d| d.border_t_1().border_color(theme.palette.border))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(text_px(text::SM.size))
                            .child(kind.clone()),
                    )
                    .child(
                        div()
                            .text_size(text_px(text::XS2.size))
                            .text_color(theme.palette.text_faint)
                            .child(t(&state_label(info.state), cx)),
                    )
                    .when(controllable, |d| {
                        let (icon, label, control) = if paused {
                            (IconName::Play, msg!("shell-jobs-resume"), Control::Resume)
                        } else {
                            (IconName::Pause, msg!("shell-jobs-pause"), Control::Pause)
                        };
                        d.child(
                            IconButton::new(("job-pause", i), icon, label)
                                .size(ButtonSize::Xs)
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.control(&pause_info, control, cx)),
                                ),
                        )
                    })
                    .child(
                        IconButton::new(("job-cancel", i), IconName::X, msg!("shell-jobs-cancel"))
                            .size(ButtonSize::Xs)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.control(&cancel_info, Control::Cancel, cx);
                            })),
                    ),
            )
            .child(ProgressBar::new(
                ("job-progress", i),
                value,
                max,
                msg!("shell-jobs-progress", kind = kind.to_string()),
            ))
            .into_any_element()
    }

    fn popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let rows: Vec<_> = self
            .list
            .iter()
            .enumerate()
            .map(|(i, info)| Self::row(i, info, cx))
            .collect();
        deferred(
            anchored().anchor(Anchor::BottomLeft).child(
                div()
                    .id("jobs-popover")
                    .accessible(Role::Dialog, t(&msg!("shell-jobs-title"), cx))
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                        if e.keystroke.key == "escape" {
                            this.set_open(false, window, cx);
                            cx.stop_propagation();
                        }
                    }))
                    .on_mouse_down_out(cx.listener(|this, _, window, cx| this.set_open(false, window, cx)))
                    .mb(px(4.0))
                    .w(px(320.0))
                    .px(px(12.0))
                    .py(px(4.0))
                    .rounded(px(radius::LG))
                    .border_1()
                    .border_color(theme.palette.border)
                    .bg(theme.palette.bg_elevated)
                    .shadow_lg()
                    .text_color(theme.palette.text)
                    .children(rows),
            ),
        )
        .with_priority(Layer::Dropdown as usize)
    }
}

impl Render for JobsIndicator {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.list.is_empty() {
            return div().into_any_element();
        }
        let theme = cx.global::<Theme>().clone();
        let label = t(&msg!("shell-statusBar-tasks", count = self.list.len()), cx);
        div()
            .relative()
            .h_full()
            .child(
                div()
                    .id("jobs-indicator")
                    .accessible(Role::Button, label.clone())
                    .aria_expanded(self.open)
                    .tab_index(0)
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .h_full()
                    .px(px(8.0))
                    .cursor_pointer()
                    .text_color(theme.palette.text_muted)
                    .hover(|s| s.bg(theme.palette.surface_hover).text_color(theme.palette.text))
                    .focus_visible(|s| s.border_2().border_color(theme.accent.color))
                    .child(Icon::new(IconName::Activity).size(IconSize::Xs))
                    .child(label)
                    .on_click(cx.listener(|this, _, window, cx| {
                        let open = !this.open;
                        this.set_open(open, window, cx);
                    })),
            )
            .when(self.open, |d| {
                d.child(div().absolute().top_0().left_0().child(self.popover(cx)))
            })
            .into_any_element()
    }
}
