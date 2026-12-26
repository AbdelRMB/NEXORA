//! Notifications in the corner of the window. Success and information
//! disappear after 5 seconds; errors and running progress stay until
//! dismissed. At most 4 are shown: the oldest are dropped, those of a
//! running operation last.
//!
//! Push them from anywhere with [`Toasts::success`] and the others; the
//! [`Toaster`] view, placed once in the window, draws them.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Context, FontWeight, Global, InteractiveElement, IntoElement, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, Window, deferred, div, prelude::FluentBuilder,
};
use nexora_i18n::{Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::layers::Layer;
use nexora_ui::scale::px;
use nexora_ui::theme::{radius, text};

use crate::IconName;
use crate::button::{ButtonSize, IconButton};
use crate::feedback::ProgressBar;
use crate::icon::{Icon, IconSize};
use crate::style::{text_size, theme, tr};

/// How long a non-persistent toast stays.
pub const DURATION: Duration = Duration::from_secs(5);
/// At most this many toasts are visible.
pub const MAX_TOASTS: usize = 4;

/// The kind of a toast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastTone {
    /// Done.
    Success,
    /// Failed.
    Error,
    /// For information.
    Info,
    /// Running, with a progress bar.
    Progress,
}

/// The identifier of a toast, to update or dismiss it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ToastId(u64);

/// What a toast button does.
pub type ToastRun = Rc<dyn Fn(&mut Window, &mut App)>;

/// A button of a toast.
#[derive(Clone)]
pub struct ToastAction {
    /// Its label.
    pub label: Text,
    /// What it does (the toast is dismissed after).
    pub run: ToastRun,
}

impl std::fmt::Debug for ToastAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToastAction")
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

/// A toast.
#[derive(Clone, Debug)]
pub struct Toast {
    /// Its identifier.
    pub id: ToastId,
    /// Its kind.
    pub tone: ToastTone,
    /// Its title.
    pub title: Text,
    /// Details below the title.
    pub description: Option<Text>,
    /// A button.
    pub action: Option<ToastAction>,
    /// 0 to 1, `None` while unknown (progress toasts).
    pub progress: Option<f64>,
    /// Stays until dismissed.
    pub persistent: bool,
}

/// Options of a toast.
#[derive(Clone, Debug, Default)]
pub struct ToastOptions {
    /// Details below the title.
    pub description: Option<Text>,
    /// A button.
    pub action: Option<ToastAction>,
    /// Overrides the default (errors persist, the rest disappears).
    pub persistent: Option<bool>,
}

/// The toasts of the application (a GPUI global).
#[derive(Debug, Default)]
pub struct Toasts {
    items: Vec<Toast>,
    next: u64,
}

impl Global for Toasts {}

impl Toasts {
    /// The visible toasts, oldest first.
    #[must_use]
    pub fn items(cx: &App) -> &[Toast] {
        cx.try_global::<Toasts>().map_or(&[], |t| &t.items)
    }

    fn push(tone: ToastTone, title: Text, options: ToastOptions, cx: &mut App) -> ToastId {
        let store = cx.default_global::<Toasts>();
        store.next += 1;
        let id = ToastId(store.next);
        let persistent = options
            .persistent
            .unwrap_or(matches!(tone, ToastTone::Error | ToastTone::Progress));
        store.items.push(Toast {
            id,
            tone,
            title,
            description: options.description,
            action: options.action,
            progress: None,
            persistent,
        });
        while store.items.len() > MAX_TOASTS {
            let oldest = store.items.iter().position(|t| t.tone != ToastTone::Progress);
            store.items.remove(oldest.unwrap_or(0));
        }
        if !persistent {
            Self::expire(id, cx);
        }
        cx.refresh_windows();
        id
    }

    fn expire(id: ToastId, cx: &mut App) {
        cx.spawn(async move |cx| {
            cx.background_executor().timer(DURATION).await;
            cx.update(|cx| {
                // A toast that became persistent meanwhile stays.
                if Toasts::items(cx).iter().any(|t| t.id == id && !t.persistent) {
                    Toasts::dismiss(id, cx);
                }
            });
        })
        .detach();
    }

    /// A success.
    pub fn success(title: impl Into<Text>, options: ToastOptions, cx: &mut App) -> ToastId {
        Self::push(ToastTone::Success, title.into(), options, cx)
    }

    /// An information.
    pub fn info(title: impl Into<Text>, options: ToastOptions, cx: &mut App) -> ToastId {
        Self::push(ToastTone::Info, title.into(), options, cx)
    }

    /// An error: stays until dismissed unless `persistent: Some(false)`.
    pub fn error(title: impl Into<Text>, options: ToastOptions, cx: &mut App) -> ToastId {
        Self::push(ToastTone::Error, title.into(), options, cx)
    }

    /// A running operation with a progress bar; update it with
    /// [`Toasts::progress_update`] and end it with [`Toasts::progress_done`].
    pub fn progress(title: impl Into<Text>, options: ToastOptions, cx: &mut App) -> ToastId {
        Self::push(ToastTone::Progress, title.into(), options, cx)
    }

    /// The progress (0 to 1, `None` unknown) and optionally a new title.
    pub fn progress_update(id: ToastId, progress: Option<f64>, title: Option<Text>, cx: &mut App) {
        if let Some(toast) = cx
            .default_global::<Toasts>()
            .items
            .iter_mut()
            .find(|t| t.id == id)
        {
            toast.progress = progress;
            if let Some(title) = title {
                toast.title = title;
            }
        }
        cx.refresh_windows();
    }

    /// Replaces the details below the title.
    pub fn describe(id: ToastId, description: Option<Text>, cx: &mut App) {
        if let Some(toast) = cx
            .default_global::<Toasts>()
            .items
            .iter_mut()
            .find(|t| t.id == id)
        {
            toast.description = description;
        }
        cx.refresh_windows();
    }

    /// The operation is done: the toast becomes a success and disappears.
    pub fn progress_done(id: ToastId, title: Option<Text>, cx: &mut App) {
        if let Some(toast) = cx
            .default_global::<Toasts>()
            .items
            .iter_mut()
            .find(|t| t.id == id)
        {
            toast.tone = ToastTone::Success;
            toast.persistent = false;
            if let Some(title) = title {
                toast.title = title;
            }
            Self::expire(id, cx);
        }
        cx.refresh_windows();
    }

    /// Removes a toast.
    pub fn dismiss(id: ToastId, cx: &mut App) {
        cx.default_global::<Toasts>().items.retain(|t| t.id != id);
        cx.refresh_windows();
    }
}

/// Draws the toasts; place one in the root view of the window.
#[derive(Debug, Default)]
pub struct Toaster;

impl Render for Toaster {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let items: Vec<Toast> = Toasts::items(cx).to_vec();
        let cards: Vec<_> = items.iter().map(|toast| card(toast, cx)).collect();
        if cards.is_empty() {
            return div().into_any_element();
        }
        deferred(
            div()
                .id("toaster")
                .accessible(Role::Region, nexora_ui::i18n::t(&msg!("ui-toast-region"), cx))
                .absolute()
                .right(px(12.0))
                .bottom(px(32.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .children(cards),
        )
        .with_priority(Layer::Toast as usize)
        .into_any_element()
    }
}

/// One toast.
fn card(toast: &Toast, cx: &App) -> impl IntoElement + use<> {
    let theme = theme(cx);
    let id = toast.id;
    let title = tr(&toast.title, cx);
    let (icon, color, spin) = match toast.tone {
        ToastTone::Success => (IconName::CircleCheck, theme.palette.success, false),
        ToastTone::Error => (IconName::CircleX, theme.palette.danger, false),
        ToastTone::Info => (IconName::Info, theme.palette.info, false),
        ToastTone::Progress => (IconName::LoaderCircle, theme.accent.color, true),
    };
    let icon = Icon::new(icon).size(IconSize::Md).color(color);
    let border = if toast.tone == ToastTone::Error {
        theme.palette.danger.alpha(0.4).into()
    } else {
        gpui::Hsla::from(theme.palette.border)
    };
    div()
        .id(("toast", id.0))
        .accessible(
            if toast.tone == ToastTone::Error {
                Role::Alert
            } else {
                Role::Status
            },
            title.clone(),
        )
        .occlude()
        .flex()
        .gap(px(10.0))
        .w(px(320.0))
        .p(px(12.0))
        .rounded(px(radius::LG))
        .border_1()
        .border_color(border)
        .bg(theme.palette.bg_elevated)
        .shadow_lg()
        .text_color(theme.palette.text)
        .child(if spin { icon.spin() } else { icon })
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(4.0))
                .child(
                    text_size(div(), text::SM)
                        .font_weight(FontWeight::MEDIUM)
                        .child(title.clone()),
                )
                .when_some(toast.description.as_ref(), |d, desc| {
                    d.child(
                        text_size(div(), text::XS)
                            .text_color(theme.palette.text_muted)
                            .child(tr(desc, cx)),
                    )
                })
                .when(toast.tone == ToastTone::Progress, |d| {
                    d.child(ProgressBar::new(
                        ("toast-progress", id.0),
                        toast.progress,
                        1.0,
                        toast.title.clone(),
                    ))
                })
                .when_some(toast.action.clone(), |d, action| {
                    let label = tr(&action.label, cx);
                    d.child(
                        text_size(div(), text::XS)
                            .id(("toast-action", id.0))
                            .accessible(Role::Button, label.clone())
                            .tab_index(0)
                            .cursor_pointer()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.accent_text())
                            .hover(Styled::underline)
                            .child(label)
                            .on_click(move |_, window, cx| {
                                (action.run)(window, cx);
                                Toasts::dismiss(id, cx);
                            }),
                    )
                }),
        )
        .child(
            IconButton::new(("toast-dismiss", id.0), IconName::X, msg!("ui-toast-dismiss"))
                .size(ButtonSize::Xs)
                .no_tooltip()
                .on_click(move |_, _, cx| Toasts::dismiss(id, cx)),
        )
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

    #[gpui::test]
    fn a_running_operation_is_dropped_last(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let running = Toasts::progress(Text::data("moving"), ToastOptions::default(), cx);
            for i in 0..MAX_TOASTS + 2 {
                Toasts::info(Text::data(format!("info {i}")), ToastOptions::default(), cx);
            }
            assert_eq!(Toasts::items(cx).len(), MAX_TOASTS);
            assert_eq!(Toasts::items(cx)[0].id, running);
        });
    }

    #[gpui::test]
    fn toasts_expire_persist_and_are_capped(cx: &mut TestAppContext) {
        let error = cx.update(|cx| {
            for i in 0..5 {
                Toasts::info(Text::data(format!("info {i}")), ToastOptions::default(), cx);
            }
            assert_eq!(Toasts::items(cx).len(), MAX_TOASTS, "the oldest is dropped");
            Toasts::error(Text::data("failed"), ToastOptions::default(), cx)
        });
        let running = cx.update(|cx| Toasts::progress(Text::data("cloning"), ToastOptions::default(), cx));
        cx.executor().advance_clock(DURATION + Duration::from_millis(10));
        cx.run_until_parked();
        cx.update(|cx| {
            let ids: Vec<ToastId> = Toasts::items(cx).iter().map(|t| t.id).collect();
            assert_eq!(
                ids,
                vec![error, running],
                "only errors and running progress remain"
            );
            Toasts::progress_done(running, None, cx);
        });
        cx.executor().advance_clock(DURATION + Duration::from_millis(10));
        cx.run_until_parked();
        cx.update(|cx| {
            assert_eq!(Toasts::items(cx).len(), 1);
            Toasts::dismiss(error, cx);
            assert!(Toasts::items(cx).is_empty());
        });
    }
}
