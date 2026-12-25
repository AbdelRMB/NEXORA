//! Settings › GitHub: the account, its permissions, the API quota, the
//! disconnection and the periodic refresh of the repositories.

use std::sync::Arc;
use std::time::SystemTime;

use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, IntoElement, ParentElement, Render, SharedString,
    Styled, Subscription, WeakEntity, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_core::clock::unix_millis;
use nexora_core::events::SETTINGS_CHANGED;
use nexora_core::github_host;
use nexora_github::{ACCOUNT_CHANGED, Account, CONNECTION_CHANGED, EXTRA_SCOPES, RATE_LIMITED};
use nexora_i18n::{Msg, msg};
use nexora_settings::definitions as keys;
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::choice::Checkbox;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{Badge, ErrorState, ProgressBar, Tone};
use nexora_widgets::field::Field;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use super::accounts::OwnerAccounts;
use super::connect::{ConnectClosed, ConnectDialog};
use super::server::ServerSettings;
use crate::github::{GitHubStatus, REPOSITORIES_CHANGED};
use crate::projects::{default_repositories_folder, repositories_folder};
use crate::shell::Shell;
use crate::startup::Services;
use crate::views::projects::actions::choose_folder;
use crate::views::settings::section;

/// Where the user revokes the authorisation of NEXORA on GitHub.
const REVOKE_PAGE: &str = "settings/applications";
/// Where the user manages personal access tokens.
const TOKENS_PAGE: &str = "settings/tokens";
/// The choices of `github.syncInterval`.
const INTERVALS: [&str; 4] = ["off", "15", "60", "360"];

/// Whether fewer than 10 % of the requests are left.
pub(crate) fn quota_low(status: &GitHubStatus) -> bool {
    status.rate.limit > 0 && status.rate.remaining * 10 < status.rate.limit
}

/// The GitHub section of the settings.
pub struct GitHubSettings {
    services: Arc<Services>,
    status: Option<Result<GitHubStatus, AppError>>,
    accounts: Vec<Account>,
    owners: Entity<OwnerAccounts>,
    server: Entity<ServerSettings>,
    extra: Vec<String>,
    interval: Entity<Select>,
    connect: Option<Entity<ConnectDialog>>,
    confirm: Option<Entity<ConfirmDialog>>,
    subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for GitHubSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GitHubSettings").finish_non_exhaustive()
    }
}

impl GitHubSettings {
    /// The section, reloaded when the account or the connection changes.
    pub fn new(
        services: Arc<Services>,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let options = INTERVALS
            .iter()
            .map(|v| {
                SelectOption::new(
                    *v,
                    Msg::dynamic(nexora_i18n::msg_prefix!("settings-github-intervals-"), v),
                )
            })
            .collect();
        let current = SharedString::from(services.settings.string(keys::GITHUB_SYNC_INTERVAL));
        let interval = cx.new(|cx| {
            Select::new(
                "github-interval",
                msg!("settings-github-interval"),
                options,
                Some(current),
                cx,
            )
        });
        let subscriptions = vec![
            cx.subscribe(&interval, |this: &mut Self, _, e: &SelectChanged, cx| {
                let value = serde_json::json!(e.0.as_ref());
                if let Err(e) = this.services.settings.set(&[(keys::GITHUB_SYNC_INTERVAL, value)]) {
                    Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                }
            }),
        ];
        observe_events(
            cx,
            &[
                ACCOUNT_CHANGED,
                CONNECTION_CHANGED,
                RATE_LIMITED,
                REPOSITORIES_CHANGED,
            ],
            |this: &mut Self, _, cx| this.load(cx),
        );
        observe_events(cx, &[SETTINGS_CHANGED], |this: &mut Self, _, cx| {
            let value = SharedString::from(this.services.settings.string(keys::GITHUB_SYNC_INTERVAL));
            this.interval.update(cx, |s, cx| s.set_value(Some(value), cx));
            cx.notify();
        });
        let server = cx.new(|cx| ServerSettings::new(services.github.clone(), shell, window, cx));
        let owners = cx.new(|cx| OwnerAccounts::new(services.github.clone(), cx));
        let mut this = Self {
            services,
            status: None,
            accounts: Vec::new(),
            owners,
            server,
            extra: Vec::new(),
            interval,
            connect: None,
            confirm: None,
            subscriptions,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let github = self.services.github.clone();
        let task =
            cx.background_spawn(async move { (github.status(), github.accounts().unwrap_or_default()) });
        cx.spawn(async move |this, cx| {
            let (status, accounts) = task.await;
            let _ = this.update(cx, |this, cx| {
                this.accounts = accounts;
                this.status = Some(status);
                cx.notify();
            });
        })
        .detach();
    }

    fn open_connect(&mut self, extra: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let github = self.services.github.clone();
        let dialog = cx.new(|cx| ConnectDialog::new(github, extra, window, cx));
        self.subscriptions.push(
            cx.subscribe(&dialog, |this: &mut Self, _, _: &ConnectClosed, cx| {
                this.connect = None;
                this.extra.clear();
                this.load(cx);
            }),
        );
        self.connect = Some(dialog);
        cx.notify();
    }

    fn set_main(&mut self, account: String, cx: &mut Context<Self>) {
        let github = self.services.github.clone();
        let task = cx.background_spawn(async move { github.set_main_account(&account) });
        cx.spawn(async move |_, cx| {
            if let Err(e) = task.await {
                cx.update(|cx| Toasts::error(Msg::error(&e), ToastOptions::default(), cx));
            }
        })
        .detach();
    }

    fn ask_logout(&mut self, account: Account, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(
            msg!("github-settings-logoutTitle", login = account.login.clone()),
            msg!("github-settings-logout"),
        );
        spec.consequences = vec![
            msg!("github-settings-logoutToken").into(),
            msg!("github-settings-logoutCache").into(),
            msg!("github-settings-logoutRevoke").into(),
        ];
        let confirm = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        self.subscriptions.push(cx.subscribe(
            &confirm,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    match this.services.github.remove_account(&account.id) {
                        Ok(()) => super::external::open(&github_host::current().page(REVOKE_PAGE), cx),
                        Err(e) => {
                            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                        }
                    }
                    this.load(cx);
                }
                cx.notify();
            },
        ));
        self.confirm = Some(confirm);
        cx.notify();
    }

    fn refresh_all(&self, cx: &mut Context<Self>) {
        match self.services.github.refresh_all() {
            Ok(_) => Toasts::info(
                msg!("github-settings-refreshStarted"),
                ToastOptions::default(),
                cx,
            ),
            Err(e) => Toasts::error(Msg::error(&e), ToastOptions::default(), cx),
        };
    }

    fn set_folder(&self, path: &str, cx: &mut Context<Self>) {
        let value = serde_json::json!(path);
        if let Err(e) = self.services.settings.set(&[(keys::GITHUB_FOLDER, value)]) {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
        cx.notify();
    }

    /// The folder of the repositories, and its buttons.
    fn folder(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let folder = repositories_folder(&self.services.settings);
        let modified = folder != default_repositories_folder();
        let (exists, shown) = (folder.is_dir(), folder.display().to_string());
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .max_w(px(560.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(theme.palette.border)
                    .font(nexora_ui::fonts::mono())
                    .text_size(text_px(text::SM.size))
                    .child(shown),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(
                        Button::new("github-folder-choose", msg!("settings-github-folderChoose"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Secondary)
                            .icon(IconName::FolderOpen)
                            .on_click(cx.listener(|_, _, _, cx| {
                                choose_folder(
                                    &msg!("settings-github-folder"),
                                    cx,
                                    |this: &mut Self, path, cx| this.set_folder(&path, cx),
                                );
                            })),
                    )
                    .when(exists, |d| {
                        d.child(
                            Button::new("github-folder-show", msg!("projects-open-explorer"))
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .on_click(move |_, _, cx| {
                                    if let Err(e) = nexora_platform::shell::reveal(&folder) {
                                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                                    }
                                }),
                        )
                    })
                    .when(modified, |d| {
                        d.child(
                            Button::new("github-folder-default", msg!("settings-github-folderDefault"))
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .icon(IconName::RotateCcw)
                                .on_click(cx.listener(|this, _, _, cx| this.set_folder("", cx))),
                        )
                    }),
            )
    }

    fn muted(msg: &Msg, faint: bool, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>();
        div()
            .text_size(text_px(if faint { text::XS.size } else { text::SM.size }))
            .text_color(if faint {
                theme.palette.text_faint
            } else {
                theme.palette.text_muted
            })
            .child(t(msg, cx))
    }

    fn not_connected(status: &GitHubStatus, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(12.0))
            .child(Self::muted(&msg!("github-settings-notConnected"), false, cx))
            .child(
                Button::new("github-connect", msg!("github-settings-connect"))
                    .variant(ButtonVariant::Primary)
                    .icon(IconName::GitPullRequest)
                    .on_click(cx.listener(|this, _, window, cx| this.open_connect(Vec::new(), window, cx))),
            )
            .when(!status.device_flow, |d| {
                d.child(Self::muted(&msg!("github-settings-unavailable"), true, cx))
            })
            .into_any_element()
    }

    /// The name, the state and the actions of an account.
    fn account_line(account: &Account, online: bool, only: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let expired = account.status == "expired";
        let badge = if expired {
            Badge::new(msg!("github-settings-expired")).tone(Tone::Danger)
        } else if online {
            Badge::new(msg!("github-settings-connected")).tone(Tone::Success)
        } else {
            Badge::new(msg!("github-settings-offline")).tone(Tone::Warning)
        };
        let method = Msg::dynamic(
            nexora_i18n::msg_prefix!("github-settings-method-"),
            &account.method,
        );
        let name = if account.name.is_empty() {
            account.login.clone()
        } else {
            account.name.clone()
        };
        let id = |action: &str| SharedString::from(format!("{action}-{}", account.id));
        let gone = account.clone();
        div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                    .child(
                        div()
                            .text_size(text_px(text::SM.size))
                            .text_color(theme.palette.text_muted)
                            .child(format!("@{} · {}", account.login, t(&method, cx))),
                    ),
            )
            .child(badge)
            .when(account.main && !only, |d| {
                d.child(Badge::new(msg!("github-accounts-main")).tone(Tone::Info))
            })
            .child(div().flex_1())
            .when(expired, |d| {
                d.child(
                    Button::new(id("github-reconnect"), msg!("github-settings-reconnect"))
                        .variant(ButtonVariant::Primary)
                        .on_click(
                            cx.listener(|this, _, window, cx| this.open_connect(Vec::new(), window, cx)),
                        ),
                )
            })
            .when(!account.main && !expired, |d| {
                let main = account.id.clone();
                d.child(
                    Button::new(id("github-main"), msg!("github-accounts-setMain"))
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(move |this, _, _, cx| this.set_main(main.clone(), cx))),
                )
            })
            .child(
                Button::new(id("github-logout"), msg!("github-settings-logout"))
                    .variant(ButtonVariant::Ghost)
                    .icon(IconName::LogOut)
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.ask_logout(gone.clone(), window, cx)),
                    ),
            )
            .into_any_element()
    }

    fn account(&self, status: &GitHubStatus, cx: &mut Context<Self>) -> AnyElement {
        let Some(account) = &status.account else {
            return Self::not_connected(status, cx);
        };
        let theme = cx.global::<Theme>().clone();
        let now = unix_millis(SystemTime::now());
        let format = Format::of(cx);
        let only = self.accounts.len() < 2;
        let header = Self::account_line(account, status.online, only, cx);
        let others: Vec<AnyElement> = self
            .accounts
            .clone()
            .iter()
            .filter(|a| !a.main)
            .map(|a| Self::account_line(a, status.online, false, cx))
            .collect();
        let checked = div()
            .text_size(text_px(text::XS.size))
            .text_color(theme.palette.text_faint)
            .child(format!(
                "{} {}",
                t(&msg!("github-settings-checked"), cx),
                format.relative(account.checked_at, now)
            ));
        div()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(div().flex().flex_col().gap(px(4.0)).child(header).child(checked))
            .children(others)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(4.0))
                    .child(
                        Button::new("github-add", msg!("github-accounts-add"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Secondary)
                            .icon(IconName::Plus)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_connect(Vec::new(), window, cx)),
                            ),
                    )
                    .child(Self::muted(&msg!("github-accounts-addHint"), true, cx)),
            )
            .child(self.permissions(account, cx))
            .child(Self::quota(status, cx))
            .into_any_element()
    }

    fn permissions(&self, account: &Account, cx: &mut Context<Self>) -> impl IntoElement {
        let granted = &account.scopes;
        let missing: Vec<&str> = EXTRA_SCOPES
            .iter()
            .copied()
            .filter(|s| !granted.iter().any(|g| g == s))
            .collect();
        let badges = div()
            .flex()
            .flex_wrap()
            .gap(px(4.0))
            .when(granted.is_empty(), |d| {
                d.child(Self::muted(&msg!("github-settings-fineGrained"), true, cx))
            })
            .children(
                granted
                    .iter()
                    .map(|s| Badge::new(nexora_i18n::Text::data(s.clone())).tone(Tone::Info)),
            );
        let more = (account.method == "device" && !missing.is_empty()).then(|| {
            let boxes = missing.iter().map(|scope| {
                let key = scope.replace(':', "_");
                let checked = self.extra.iter().any(|e| e == scope);
                let this = cx.entity().downgrade();
                let value = (*scope).to_string();
                Checkbox::new(
                    SharedString::from(format!("github-scope-{key}")),
                    Msg::dynamic(nexora_i18n::msg_prefix!("github-scopes-"), &key),
                    checked,
                )
                .on_change(move |on, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.extra.retain(|e| *e != value);
                        if on {
                            this.extra.push(value.clone());
                        }
                        cx.notify();
                    });
                })
            });
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(6.0))
                .child(Self::muted(&msg!("github-settings-moreIntro"), true, cx))
                .child(div().flex().flex_wrap().gap(px(12.0)).children(boxes))
                .child(
                    Button::new("github-grant", msg!("github-settings-grant"))
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Secondary)
                        .disabled(self.extra.is_empty())
                        .on_click(cx.listener(|this, _, window, cx| {
                            let extra = this.extra.clone();
                            this.open_connect(extra, window, cx);
                        })),
                )
        });
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(text_px(text::SM.size))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(
                        &if self.accounts.len() > 1 {
                            msg!("github-accounts-permissionsOf", login = account.login.clone())
                        } else {
                            msg!("github-settings-permissions")
                        },
                        cx,
                    )),
            )
            .child(badges)
            .children(more)
            .when(account.method == "pat", |d| {
                d.child(
                    Button::new("github-tokens", msg!("github-settings-manageTokens"))
                        .size(ButtonSize::Xs)
                        .variant(ButtonVariant::Ghost)
                        .icon(IconName::ExternalLink)
                        .on_click(|_, _, cx| {
                            super::external::open(&github_host::current().page(TOKENS_PAGE), cx);
                        }),
                )
            })
    }

    fn quota(status: &GitHubStatus, cx: &mut Context<Self>) -> impl IntoElement {
        let rate = status.rate;
        let now = unix_millis(SystemTime::now());
        let body = if rate.limit > 0 {
            #[allow(clippy::cast_precision_loss, reason = "a few thousand requests")]
            let bar = ProgressBar::new(
                "github-quota",
                Some(rate.remaining as f64),
                rate.limit as f64,
                msg!("github-settings-quota"),
            );
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(div().max_w(px(384.0)).child(bar))
                .child(Self::muted(
                    &msg!(
                        "github-settings-quotaLeft",
                        remaining = rate.remaining,
                        limit = rate.limit
                    ),
                    true,
                    cx,
                ))
                .child(Self::muted(
                    &msg!(
                        "github-settings-quotaReset",
                        when = Format::of(cx).relative(rate.reset, now)
                    ),
                    true,
                    cx,
                ))
                .into_any_element()
        } else {
            Self::muted(&msg!("github-settings-quotaUnknown"), true, cx).into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(text_px(text::SM.size))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(&msg!("github-settings-quota"), cx)),
            )
            .child(body)
            .child(
                Button::new("github-refresh-all", msg!("github-settings-refreshAll"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Secondary)
                    .icon(IconName::RefreshCw)
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_all(cx))),
            )
    }
}

impl Render for GitHubSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let account = match &self.status {
            None => div().into_any_element(),
            Some(Err(e)) => ErrorState::new("github-status-error", e).into_any_element(),
            Some(Ok(status)) => self.account(&status.clone(), cx),
        };
        let folder = self.folder(cx).into_any_element();
        div()
            .flex()
            .flex_col()
            .child(section(
                &msg!("settings-github-account"),
                Some(&msg!("settings-github-accountDescription")),
                account,
                cx,
            ))
            .when(self.accounts.len() > 1, |d| {
                d.child(section(
                    &msg!("github-accounts-owners"),
                    Some(&msg!("github-accounts-ownersDescription")),
                    self.owners.clone(),
                    cx,
                ))
            })
            .child(section(
                &msg!("settings-github-folder"),
                Some(&msg!("settings-github-folderDescription")),
                folder,
                cx,
            ))
            .child(section(
                &msg!("settings-github-sync"),
                Some(&msg!("settings-github-syncDescription")),
                div().w(px(224.0)).child(Field::new(
                    msg!("settings-github-interval"),
                    self.interval.clone(),
                )),
                cx,
            ))
            .child(section(
                &msg!("github-server-title"),
                Some(&msg!("github-server-description")),
                self.server.clone(),
                cx,
            ))
            .children(self.connect.clone())
            .children(self.confirm.clone())
    }
}

#[cfg(test)]
mod tests {
    use nexora_github::RateLimit;

    use super::*;

    #[test]
    fn the_quota_is_low_under_ten_percent() {
        let status = |remaining, limit| GitHubStatus {
            account: None,
            device_flow: false,
            online: true,
            rate: RateLimit {
                limit,
                remaining,
                ..RateLimit::default()
            },
        };
        assert!(!quota_low(&status(0, 0)), "unknown quota");
        assert!(!quota_low(&status(500, 5000)));
        assert!(quota_low(&status(499, 5000)));
    }
}
