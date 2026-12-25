//! The dialog that connects a GitHub account, only in the browser (Device
//! Flow): no token or password is ever typed in NEXORA. A build without the
//! identifier of the OAuth App (`NEXORA_GITHUB_CLIENT_ID`) says it cannot
//! connect.

use std::time::{Duration, SystemTime};

use gpui::{
    AppContext, ClipboardItem, Context, EventEmitter, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, Role, Styled, Window, div,
};
use nexora_core::clock::unix_millis;
use nexora_core::{AppError, ErrorCode};
use nexora_github::Device;
use nexora_i18n::{Msg, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonVariant, IconName};

use crate::github::GitHubService;

/// The dialog was closed (connected or not).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnectClosed;

/// "m:ss" left before `until` (Unix milliseconds).
fn countdown(until: i64, now: i64) -> String {
    let seconds = (until - now).max(0).div_euclid(1000);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Connects a GitHub account. It opens itself when created.
pub struct ConnectDialog {
    github: GitHubService,
    extra_scopes: Vec<String>,
    device_flow: bool,
    device: Option<Device>,
    busy: bool,
    error: Option<AppError>,
    close: FocusHandle,
    closed: bool,
}

impl std::fmt::Debug for ConnectDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectDialog").finish_non_exhaustive()
    }
}

impl EventEmitter<ConnectClosed> for ConnectDialog {}

impl ConnectDialog {
    /// Opens the dialog; `extra_scopes` are the permissions a feature needs.
    pub fn new(
        github: GitHubService,
        extra_scopes: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let device_flow = github.status().is_ok_and(|s| s.device_flow);
        let close = cx.focus_handle();
        dialog::open(vec![close.clone()], window, cx);
        Self {
            github,
            extra_scopes,
            device_flow,
            device: None,
            busy: false,
            error: None,
            close,
            closed: false,
        }
    }

    /// Closes the dialog and stops a Device Flow in progress.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed {
            return;
        }
        self.closed = true;
        if let Some(device) = self.device.take() {
            self.github.device_cancel(&device.id);
        }
        dialog::close(window, cx);
        cx.emit(ConnectClosed);
    }

    fn connected(&mut self, login: &str, window: &mut Window, cx: &mut Context<Self>) {
        Toasts::success(
            msg!("github-connect-connected", login = login.to_string()),
            ToastOptions::default(),
            cx,
        );
        self.device = None;
        self.close(window, cx);
    }

    fn start_device(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let github = self.github.clone();
        let scopes = self.extra_scopes.clone();
        let task = cx.background_spawn(async move { github.device_start(&scopes) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(device) => this.wait_device(device, window, cx),
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn wait_device(&mut self, device: Device, window: &mut Window, cx: &mut Context<Self>) {
        let id = device.id.clone();
        self.device = Some(device);
        let github = self.github.clone();
        let wait_id = id.clone();
        let task = cx.background_spawn(async move { github.device_wait(&wait_id) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.device.as_ref().is_none_or(|d| d.id != id) {
                    return;
                }
                match result {
                    Ok(account) => this.connected(&account.login, window, cx),
                    Err(e) if e.code() == ErrorCode::Cancelled => this.device = None,
                    Err(e) => {
                        this.device = None;
                        this.error = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        // The countdown moves every second while the code is shown.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let shown = this.update(cx, |this, cx| {
                    cx.notify();
                    this.device.is_some()
                });
                if !matches!(shown, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    fn error_line(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let theme = cx.global::<Theme>();
        self.error.as_ref().map(|e| {
            div()
                .id("github-connect-error")
                .accessible(Role::Alert, t(&Msg::error(e), cx))
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.danger)
                .child(t(&Msg::error(e), cx))
        })
    }

    fn browser_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let Some(device) = &self.device else {
            return div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(text_px(text::SM.size))
                        .text_color(theme.palette.text_muted)
                        .child(t(&msg!("github-connect-deviceIntro"), cx)),
                )
                .children(self.error_line(cx))
                .child(
                    Button::new("github-connect-start", msg!("github-connect-start"))
                        .variant(ButtonVariant::Primary)
                        .loading(self.busy)
                        .on_click(cx.listener(|this, _, window, cx| this.start_device(window, cx))),
                )
                .into_any_element();
        };
        let code = device.user_code.clone();
        let uri = device.verification_uri.clone();
        let left = countdown(device.expires_at, unix_millis(SystemTime::now()));
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.0))
            .py(px(8.0))
            .child(
                div()
                    .text_size(text_px(text::SM.size))
                    .text_color(theme.palette.text_muted)
                    .child(t(&msg!("github-connect-enterCode"), cx)),
            )
            .child(
                div()
                    .id("github-connect-code")
                    .accessible(Role::Status, t(&msg!("github-connect-code"), cx))
                    .font(nexora_ui::fonts::mono())
                    .text_size(text_px(28.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(code.clone()),
            )
            .child(
                Button::new("github-connect-open", msg!("github-connect-copyAndOpen"))
                    .variant(ButtonVariant::Primary)
                    .icon(IconName::Copy)
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
                        // The address comes from GitHub: only its https pages open.
                        if nexora_core::github_host::current().path_of(&uri).is_some() {
                            cx.open_url(&uri);
                        }
                    }),
            )
            .child(
                div()
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_faint)
                    .child(t(&msg!("github-connect-waiting"), cx)),
            )
            .child(
                div()
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_muted)
                    .child(t(&msg!("github-connect-expiresIn", time = left), cx)),
            )
            .into_any_element()
    }
}

impl Render for ConnectDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let description = if self.extra_scopes.is_empty() {
            msg!("github-connect-description")
        } else {
            msg!("github-connect-extra", scopes = self.extra_scopes.join(", "))
        };
        let this = cx.entity().downgrade();
        let body = if self.device_flow {
            self.browser_tab(cx).into_any_element()
        } else {
            let theme = cx.global::<Theme>();
            div()
                .id("github-connect-unavailable")
                .accessible(Role::Alert, t(&msg!("github-connect-unavailable"), cx))
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.text_muted)
                .child(t(&msg!("github-connect-unavailable"), cx))
                .into_any_element()
        };
        Dialog::new(msg!("github-connect-title"))
            .size(DialogSize::Sm)
            .description(description)
            .body(body)
            .close_button(&self.close)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.close(window, cx));
            })
    }
}

#[cfg(test)]
mod tests {
    use super::countdown;

    #[test]
    fn the_countdown_shows_minutes_and_seconds() {
        assert_eq!(countdown(65_000, 0), "1:05");
        assert_eq!(countdown(0, 5_000), "0:00");
        assert_eq!(countdown(900_500, 0), "15:00");
    }
}
