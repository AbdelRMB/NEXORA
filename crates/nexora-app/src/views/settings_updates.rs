//! Settings › Updates: the installed version, the state of the update,
//! its notes, "Install and restart", the automatic check and the channel.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Role,
    Styled, WeakEntity, Window, div, prelude::FluentBuilder,
};
use nexora_i18n::{Lang, Msg, msg};
use nexora_settings::definitions as keys;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{Format, t, translations};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Choice, SegmentedControl, Switch};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::ProgressBar;
use nexora_widgets::field::Field;
use nexora_widgets::markdown::Markdown;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonVariant, IconName};

use super::settings::section;
use crate::shell::Shell;
use crate::startup::Services;
use crate::updates::{CURRENT, Off, STATE_CHANGED, UpdateState, UpdateStatus};

/// What the state says.
pub(crate) fn state_label(status: &UpdateStatus) -> Msg {
    match &status.state {
        UpdateState::Off(Off::NotConfigured) => msg!("settings-updates-off-notConfigured"),
        UpdateState::Off(Off::NotInstalled) => msg!("settings-updates-off-notInstalled"),
        UpdateState::Off(Off::Store) => msg!("settings-updates-off-store"),
        UpdateState::Idle => msg!("settings-updates-state-idle"),
        UpdateState::Checking => msg!("settings-updates-state-checking"),
        UpdateState::UpToDate => msg!("settings-updates-state-upToDate"),
        UpdateState::Downloading { release, .. } => {
            msg!(
                "settings-updates-state-downloading",
                version = release.version.clone()
            )
        }
        UpdateState::Ready { release, .. } => {
            msg!("settings-updates-state-ready", version = release.version.clone())
        }
        UpdateState::Failed(error) => error.clone(),
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// The updates section.
pub struct UpdateSettings {
    services: Arc<Services>,
    shell: WeakEntity<Shell>,
    status: UpdateStatus,
    notes: Option<(String, Entity<Markdown>)>,
    installing: bool,
    confirm: Option<Entity<ConfirmDialog>>,
}

impl std::fmt::Debug for UpdateSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpdateSettings").finish_non_exhaustive()
    }
}

impl UpdateSettings {
    /// The section, kept in step with the update events.
    pub fn new(services: Arc<Services>, shell: WeakEntity<Shell>, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[STATE_CHANGED], |this: &mut Self, _, cx| this.reload(cx));
        let status = services.updates.status();
        let mut this = Self {
            services,
            shell,
            status,
            notes: None,
            installing: false,
            confirm: None,
        };
        this.sync_notes(cx);
        this
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let status = self.services.updates.status();
        if status != self.status {
            self.status = status;
            self.sync_notes(cx);
            cx.notify();
        }
    }

    /// The notes of the release found, in the language of the interface.
    fn sync_notes(&mut self, cx: &mut Context<Self>) {
        let lang = if translations(cx).catalog().lang() == Lang::Fr {
            "fr"
        } else {
            "en"
        };
        let text = self
            .status
            .release()
            .map(|r| without_title(r.notes.get(lang)).to_string())
            .filter(|n| !n.trim().is_empty());
        match text {
            Some(text) if self.notes.as_ref().is_none_or(|(t, _)| *t != text) => {
                let view = cx.new(|cx| Markdown::new(&text, cx));
                self.notes = Some((text, view));
            }
            Some(_) => {}
            None => self.notes = None,
        }
    }

    fn check(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = self.services.updates.check() {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
    }

    /// Asks first when terminals are open: the update closes them.
    fn ask_install(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let busy = crate::shell::open_terminals(&self.services);
        if busy == 0 {
            self.install(window, cx);
            return;
        }
        let mut spec = Confirmation::new(
            msg!("settings-updates-confirm-title"),
            msg!("settings-updates-install"),
        );
        spec.consequences = vec![msg!("settings-updates-confirm-busy", count = busy).into()];
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        cx.subscribe_in(
            &dialog,
            window,
            |this, _, outcome: &ConfirmOutcome, window, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    this.install(window, cx);
                }
                cx.notify();
            },
        )
        .detach();
        self.confirm = Some(dialog);
        cx.notify();
    }

    fn install(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.installing = true;
        cx.notify();
        let updates = self.services.updates.clone();
        let task = cx.background_spawn(async move { updates.install() });
        let shell = self.shell.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.installing = false;
                match result {
                    // The installer waits for NEXORA to close, then starts it again.
                    Ok(()) => {
                        let _ = shell.update(cx, |s, cx| s.quit_for_update(window, cx));
                    }
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn state(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let format = Format::of(cx);
        let label = t(&state_label(&self.status), cx);
        let mut col = div().flex().flex_col().gap(px(12.0));
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                // A long sentence wraps inside the card.
                .child(
                    div()
                        .id("update-state")
                        .accessible(Role::Label, label.clone())
                        .flex_1()
                        .min_w_0()
                        .child(label),
                )
                .when(matches!(self.status.state, UpdateState::Failed(_)), |d| {
                    d.text_color(theme.palette.danger)
                }),
        );
        if let UpdateState::Downloading { done, total, .. } = &self.status.state {
            #[allow(clippy::cast_precision_loss, reason = "a fraction to draw")]
            let (done, total) = (*done as f64, *total as f64);
            col = col.child(ProgressBar::new(
                "update-progress",
                Some(done),
                total,
                msg!("settings-updates-progress"),
            ));
        }
        if let Some(checked) = self.status.checked_at {
            col = col.child(
                div()
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_faint)
                    .child(t(
                        &msg!(
                            "settings-updates-checkedAt",
                            when = format.relative(checked, now_ms())
                        ),
                        cx,
                    )),
            );
        }
        if let Some((_, notes)) = &self.notes {
            col = col.child(Field::new(msg!("settings-updates-notes"), notes.clone()));
        }
        let off = matches!(self.status.state, UpdateState::Off(_));
        let busy = matches!(
            self.status.state,
            UpdateState::Checking | UpdateState::Downloading { .. }
        );
        let ready = matches!(self.status.state, UpdateState::Ready { .. });
        let this = cx.entity().downgrade();
        let check = Button::new("update-check", msg!("settings-updates-check"))
            .icon(IconName::RefreshCw)
            .variant(ButtonVariant::Secondary)
            .loading(busy)
            .disabled(off || busy || self.installing)
            .on_click(move |_, _, cx| {
                let _ = this.update(cx, Self::check);
            });
        let this = cx.entity().downgrade();
        let install = ready.then(|| {
            Button::new("update-install", msg!("settings-updates-install"))
                .icon(IconName::RotateCw)
                .variant(ButtonVariant::Primary)
                .loading(self.installing)
                .disabled(self.installing)
                .on_click(move |_, window, cx| {
                    let _ = this.update(cx, |this, cx| this.ask_install(window, cx));
                })
        });
        // Nothing to press here: the Microsoft Store does it.
        let store = self.status.state == UpdateState::Off(Off::Store);
        col.when(!store, |d| {
            d.child(div().flex().gap(px(8.0)).children(install).child(check))
        })
        .into_any_element()
    }
}

impl Render for UpdateSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = self.services.settings.clone();
        let off = matches!(self.status.state, UpdateState::Off(_));
        let version = section(
            &msg!("settings-updates-title"),
            Some(&msg!("settings-updates-current", version = CURRENT)),
            self.state(cx),
            cx,
        );
        let auto_settings = settings.clone();
        let channel_settings = settings.clone();
        let channels = vec![
            Choice::new("stable", msg!("settings-updates-channels-stable"))
                .description(msg!("settings-updates-channels-stableDescription")),
            Choice::new("beta", msg!("settings-updates-channels-beta"))
                .description(msg!("settings-updates-channels-betaDescription")),
        ];
        let channel_description = if settings.string(keys::UPDATES_CHANNEL) == "beta" {
            msg!("settings-updates-channels-betaDescription")
        } else {
            msg!("settings-updates-channels-stableDescription")
        };
        let preferences = section(
            &msg!("settings-updates-preferences"),
            None,
            div()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    Switch::new(
                        "updates-auto",
                        msg!("settings-updates-autoCheck"),
                        settings.bool(keys::UPDATES_AUTO_CHECK),
                    )
                    .description(msg!("settings-updates-autoCheckDescription"))
                    .disabled(off)
                    .on_change(move |on, _, cx| {
                        set(
                            &auto_settings,
                            keys::UPDATES_AUTO_CHECK,
                            serde_json::json!(on),
                            cx,
                        );
                    }),
                )
                .child(
                    Field::new(
                        msg!("settings-updates-channel"),
                        SegmentedControl::new(
                            "updates-channel",
                            msg!("settings-updates-channel"),
                            channels,
                            settings.string(keys::UPDATES_CHANNEL),
                        )
                        .on_change(move |value, _, cx| {
                            set(
                                &channel_settings,
                                keys::UPDATES_CHANNEL,
                                serde_json::json!(value.as_ref()),
                                cx,
                            );
                        }),
                    )
                    .description(channel_description),
                ),
            cx,
        );
        div()
            .child(version)
            .when(self.status.state != UpdateState::Off(Off::Store), |d| {
                d.child(preferences)
            })
            .when_some(self.confirm.clone(), ParentElement::child)
    }
}

fn set(settings: &nexora_settings::Registry, key: &str, value: serde_json::Value, cx: &mut gpui::App) {
    if let Err(e) = settings.set(&[(key, value)]) {
        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
    }
    cx.refresh_windows();
}

/// The notes without their own first heading ("What's new"): the page
/// already names them.
fn without_title(notes: &str) -> &str {
    let text = notes.trim_start();
    match text.split_once('\n') {
        Some((first, rest)) if first.starts_with('#') => rest.trim_start(),
        None if text.starts_with('#') => "",
        _ => text,
    }
}

#[cfg(test)]
mod notes_tests {
    use super::without_title;

    #[test]
    fn the_heading_of_the_notes_is_not_shown_twice() {
        assert_eq!(without_title("## What's new\n\n- **A.** b"), "- **A.** b");
        assert_eq!(without_title("- no heading"), "- no heading");
        assert_eq!(without_title("# Only"), "");
    }
}
