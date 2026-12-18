//! Status bar entry of the updates: shown while a newer version downloads
//! or is ready to install. Opens Settings › Updates.

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, Role, StatefulInteractiveElement,
    Styled, WeakEntity, Window, div,
};
use nexora_i18n::{Msg, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::px;
use nexora_ui::state::observe_events;
use nexora_ui::theme::Theme;
use nexora_widgets::IconName;
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::toast::{ToastAction, ToastOptions, Toasts};
use nexora_widgets::tooltip::tooltip;

use crate::nav::{Route, SettingsSection};
use crate::shell::Shell;
use crate::updates::{STATE_CHANGED, UpdateService, UpdateState};

/// What the entry says, if it shows: `(label, ready)`.
pub(crate) fn label(state: &UpdateState) -> Option<(Msg, bool)> {
    match state {
        UpdateState::Downloading { release, done, total } => {
            let percent = if *total > 0 {
                done.saturating_mul(100) / total
            } else {
                0
            };
            Some((
                msg!(
                    "shell-update-downloading",
                    version = release.version.clone(),
                    percent = percent
                ),
                false,
            ))
        }
        UpdateState::Ready { release, .. } => Some((
            msg!("shell-update-ready", version = release.version.clone()),
            true,
        )),
        _ => None,
    }
}

/// The updates entry of the status bar.
pub struct UpdateStatusItem {
    updates: UpdateService,
    shell: WeakEntity<Shell>,
    state: UpdateState,
}

impl std::fmt::Debug for UpdateStatusItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpdateStatusItem").finish_non_exhaustive()
    }
}

fn open_settings(shell: &WeakEntity<Shell>, window: &mut Window, cx: &mut gpui::App) {
    let _ = shell.update(cx, |s, cx| {
        s.navigate(Route::Settings(SettingsSection::Updates), window, cx);
    });
}

impl UpdateStatusItem {
    /// The entry, read again on every update event. A toast announces a
    /// version once it is ready.
    pub fn new(updates: UpdateService, shell: WeakEntity<Shell>, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[STATE_CHANGED], |this: &mut Self, _, cx| {
            let state = this.updates.status().state;
            if state == this.state {
                return;
            }
            let was_ready = matches!(this.state, UpdateState::Ready { .. });
            if let (UpdateState::Ready { release, .. }, false) = (&state, was_ready) {
                let shell = this.shell.clone();
                Toasts::info(
                    msg!("shell-update-readyToast", version = release.version.clone()),
                    ToastOptions {
                        description: Some(msg!("shell-update-readyDescription").into()),
                        action: Some(ToastAction {
                            label: msg!("shell-update-see").into(),
                            run: std::rc::Rc::new(move |window, cx| open_settings(&shell, window, cx)),
                        }),
                        persistent: Some(true),
                    },
                    cx,
                );
            }
            this.state = state;
            cx.notify();
        });
        let state = updates.status().state;
        Self {
            updates,
            shell,
            state,
        }
    }
}

impl Render for UpdateStatusItem {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((label, ready)) = label(&self.state) else {
            return div().into_any_element();
        };
        let theme = cx.global::<Theme>().clone();
        let color = if ready {
            theme.accent.color
        } else {
            theme.palette.text_muted
        };
        let shell = self.shell.clone();
        div()
            .id("update-status")
            .accessible(Role::Link, t(&label, cx))
            .tab_index(0)
            .flex()
            .items_center()
            .gap(px(6.0))
            .h_full()
            .px(px(8.0))
            .cursor_pointer()
            .text_color(color)
            .hover(|s| s.bg(theme.palette.surface_hover))
            .tooltip(tooltip(msg!("shell-update-open"), None))
            .child(Icon::new(IconName::CloudDownload).size(IconSize::Xs).color(color))
            .child(t(&label, cx))
            .on_click(move |_, window, cx| open_settings(&shell, window, cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use nexora_updates::manifest::{Channel, Installer, Installers, Notes, Release};

    use super::*;

    fn release() -> Arc<Release> {
        let installer = Installer {
            file: "a.exe".into(),
            size: 1,
            sha256: "0".repeat(64),
        };
        Arc::new(Release {
            version: "1.0.0".into(),
            channel: Channel::Stable,
            date: String::new(),
            notes: Notes::default(),
            installers: Installers {
                machine: installer.clone(),
                user: installer,
            },
        })
    }

    #[test]
    fn the_entry_shows_a_download_and_a_ready_update() {
        assert!(label(&UpdateState::UpToDate).is_none());
        let downloading = UpdateState::Downloading {
            release: release(),
            done: 25,
            total: 100,
        };
        assert_eq!(
            label(&downloading),
            Some((
                msg!("shell-update-downloading", version = "1.0.0", percent = 25u64),
                false
            ))
        );
        let ready = UpdateState::Ready {
            release: release(),
            installer: "a.exe".into(),
        };
        assert_eq!(
            label(&ready),
            Some((msg!("shell-update-ready", version = "1.0.0"), true))
        );
    }
}
