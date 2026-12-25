//! Which GitHub account is used for each owner, in the settings; shown once
//! several accounts are connected.

use gpui::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled, Subscription,
    Window, div,
};
use nexora_github::{ACCOUNT_CHANGED, Account};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};

use crate::github::{AccountChoice, GitHubService, REPOSITORIES_CHANGED};

/// The value of the choice left to NEXORA.
const AUTOMATIC: &str = "auto";

/// The select of the account of `choice.place`.
pub(super) fn select<V: 'static>(
    id: SharedString,
    name: Msg,
    choice: &AccountChoice,
    accounts: &[Account],
    cx: &mut Context<V>,
) -> Entity<Select> {
    let automatic = SelectOption::new(
        AUTOMATIC,
        msg!("github-accounts-automatic", login = choice.automatic.clone()),
    );
    let options = std::iter::once(automatic)
        .chain(
            accounts
                .iter()
                .map(|a| SelectOption::new(a.id.clone(), Text::data(format!("@{}", a.login)))),
        )
        .collect();
    let value = choice.chosen.clone().unwrap_or_else(|| AUTOMATIC.into());
    cx.new(|cx| Select::new(id, name, options, Some(value.into()), cx))
}

/// The account a select chose; none when NEXORA chooses.
pub(super) fn chosen(value: &str) -> Option<String> {
    (value != AUTOMATIC).then(|| value.to_string())
}

/// The account of each owner.
pub(super) struct OwnerAccounts {
    github: GitHubService,
    read: Option<(Vec<Account>, Vec<AccountChoice>)>,
    selects: Vec<(SharedString, Entity<Select>)>,
    subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for OwnerAccounts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OwnerAccounts").finish_non_exhaustive()
    }
}

impl OwnerAccounts {
    pub(super) fn new(github: GitHubService, cx: &mut Context<Self>) -> Self {
        observe_events(
            cx,
            &[ACCOUNT_CHANGED, REPOSITORIES_CHANGED],
            |this: &mut Self, _, cx| this.load(cx),
        );
        let mut this = Self {
            github,
            read: None,
            selects: Vec::new(),
            subscriptions: Vec::new(),
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let github = self.github.clone();
        let task = cx.background_spawn(async move {
            let accounts = github.accounts()?;
            let owners = github.owner_accounts()?;
            Ok::<_, nexora_core::AppError>((accounts, owners))
        });
        cx.spawn(async move |this, cx| {
            let read = task.await;
            let _ = this.update(cx, |this, cx| match read {
                Ok(read) => this.show(read, cx),
                Err(e) => tracing::warn!(error = %e, "accounts of the owners not read"),
            });
        })
        .detach();
    }

    fn show(&mut self, read: (Vec<Account>, Vec<AccountChoice>), cx: &mut Context<Self>) {
        // An open list is not closed by a refresh that changes nothing.
        if self.read.as_ref() == Some(&read) {
            return;
        }
        let (accounts, owners) = &read;
        self.selects.clear();
        self.subscriptions.clear();
        for owner in owners {
            let place = SharedString::from(owner.place.clone());
            let select = select(
                format!("github-account-of-{place}").into(),
                msg!("github-accounts-of", owner = owner.place.clone()),
                owner,
                accounts,
                cx,
            );
            let of = place.clone();
            self.subscriptions
                .push(cx.subscribe(&select, move |this, _, e: &SelectChanged, cx| {
                    this.choose(&of, chosen(&e.0), cx);
                }));
            self.selects.push((place, select));
        }
        self.read = Some(read);
        cx.notify();
    }

    fn choose(&self, place: &str, account: Option<String>, cx: &mut Context<Self>) {
        let (github, place) = (self.github.clone(), place.to_string());
        let task = cx.background_spawn(async move { github.choose_account(&place, account.as_deref()) });
        cx.spawn(async move |_, cx| {
            if let Err(e) = task.await {
                cx.update(|cx| Toasts::error(Msg::error(&e), ToastOptions::default(), cx));
            }
        })
        .detach();
    }
}

impl Render for OwnerAccounts {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let empty = self.selects.is_empty().then(|| {
            div()
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.text_muted)
                .child(t(&msg!("github-accounts-noOwner"), cx))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .max_w(px(560.0))
            .children(empty)
            .children(self.selects.iter().map(|(owner, select)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(div().flex_1().min_w_0().truncate().child(owner.clone()))
                    .child(div().w(px(260.0)).flex_none().child(select.clone()))
            }))
    }
}
