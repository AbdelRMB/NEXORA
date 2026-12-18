//! Status bar entry of GitHub: the account, offline state and API quota.
//! Opens Settings › GitHub.

use std::time::Duration;

use gpui::{
    AppContext, Context, InteractiveElement, IntoElement, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, WeakEntity, Window, div,
};
use nexora_github::{ACCOUNT_CHANGED, CONNECTION_CHANGED, RATE_LIMITED};
use nexora_i18n::{Msg, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::px;
use nexora_ui::state::observe_events;
use nexora_ui::theme::Theme;
use nexora_widgets::IconName;
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::tooltip::tooltip;

use super::settings::quota_low;
use crate::github::{GitHubService, GitHubStatus};
use crate::nav::{Route, SettingsSection};
use crate::shell::Shell;

/// How often the quota is read again (requests change it without an event).
const REFRESH: Duration = Duration::from_secs(30);

/// What the entry says, and whether it warns.
pub(crate) fn label(status: &GitHubStatus) -> (Msg, bool) {
    let expired = status.account.as_ref().is_some_and(|a| a.status == "expired");
    if !status.online {
        (msg!("github-status-offline"), true)
    } else if expired {
        (msg!("github-status-expired"), true)
    } else {
        (
            msg!(
                "github-status-quota",
                remaining = status.rate.remaining,
                limit = status.rate.limit
            ),
            quota_low(status),
        )
    }
}

/// The GitHub entry of the status bar, shown while an account is connected.
pub struct GitHubStatusItem {
    github: GitHubService,
    shell: WeakEntity<Shell>,
    status: Option<GitHubStatus>,
}

impl std::fmt::Debug for GitHubStatusItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GitHubStatusItem").finish_non_exhaustive()
    }
}

impl GitHubStatusItem {
    /// The entry, read again on the GitHub events and every 30 seconds.
    pub fn new(github: GitHubService, shell: WeakEntity<Shell>, cx: &mut Context<Self>) -> Self {
        observe_events(
            cx,
            &[ACCOUNT_CHANGED, CONNECTION_CHANGED, RATE_LIMITED],
            |this: &mut Self, _, cx| this.load(cx),
        );
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REFRESH).await;
                if this.update(cx, GitHubStatusItem::load).is_err() {
                    break;
                }
            }
        })
        .detach();
        let mut this = Self {
            github,
            shell,
            status: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let github = self.github.clone();
        let task = cx.background_spawn(async move { github.status() });
        cx.spawn(async move |this, cx| {
            let status = task.await.ok();
            let _ = this.update(cx, |this, cx| {
                if this.status != status {
                    this.status = status;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

impl Render for GitHubStatusItem {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((status, account)) = self
            .status
            .as_ref()
            .and_then(|s| s.account.as_ref().map(|a| (s, a)))
        else {
            return div().into_any_element();
        };
        let theme = cx.global::<Theme>().clone();
        let (label, warn) = label(status);
        let color = if warn {
            theme.palette.warning
        } else {
            theme.palette.text_muted
        };
        let shell = self.shell.clone();
        div()
            .id("github-status")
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
            .tooltip(tooltip(label, None))
            .child(
                Icon::new(if status.online {
                    IconName::GitPullRequest
                } else {
                    IconName::CloudOff
                })
                .size(IconSize::Xs)
                .color(color),
            )
            .child(format!("@{}", account.login))
            .on_click(move |_, window, cx| {
                let _ = shell.update(cx, |s, cx| {
                    s.navigate(Route::Settings(SettingsSection::GitHub), window, cx);
                });
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use nexora_github::{Account, RateLimit};

    use super::*;

    #[test]
    fn the_entry_warns_offline_expired_or_low() {
        let status = |online, expired: bool, remaining| GitHubStatus {
            account: Some(Account {
                status: if expired { "expired" } else { "connected" }.into(),
                ..Account::default()
            }),
            device_flow: false,
            online,
            rate: RateLimit {
                limit: 5000,
                remaining,
                ..RateLimit::default()
            },
        };
        assert_eq!(
            label(&status(false, false, 4000)),
            (msg!("github-status-offline"), true)
        );
        assert_eq!(
            label(&status(true, true, 4000)),
            (msg!("github-status-expired"), true)
        );
        assert_eq!(
            label(&status(true, false, 4000)),
            (msg!("github-status-quota", remaining = 4000, limit = 5000), false)
        );
        assert!(label(&status(true, false, 100)).1);
    }
}
