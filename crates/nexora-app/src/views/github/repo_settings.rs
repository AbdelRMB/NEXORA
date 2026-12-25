//! The settings of the current repository, like GitHub Desktop's: the URL
//! of its remote and its ignored files (`.gitignore`). Only what changed
//! is written, when the user saves.

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::dialog::{Dialog, DialogSize};
use nexora_widgets::feedback::Spinner;
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::select::{Select, SelectChanged};
use nexora_widgets::{Button, ButtonVariant};

use super::accounts::{chosen, select};
use crate::git::{GitService, RepositorySettings, SettingsChange};
use crate::github::{AccountChoice, GitHubService};

/// The dialog was closed; `true` when settings were saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RepoSettingsClosed(pub bool);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Remote,
    Ignored,
}

/// The settings of a repository.
pub struct RepoSettingsDialog {
    git: GitService,
    github: GitHubService,
    project: String,
    /// The account of the repository, once several are connected.
    account: Option<(AccountChoice, Entity<Select>)>,
    part: Part,
    loaded: Option<RepositorySettings>,
    error: Option<AppError>,
    url: Entity<TextField>,
    ignored: Entity<TextField>,
    busy: bool,
    subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for RepoSettingsDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RepoSettingsDialog")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<RepoSettingsClosed> for RepoSettingsDialog {}

impl RepoSettingsDialog {
    /// The settings of `project`, read in the background.
    pub fn new(
        git: GitService,
        github: GitHubService,
        project: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let url = cx.new(|cx| TextField::new(msg!("github-repoSettings-url"), Text::data(""), window, cx));
        let ignored = cx.new(|cx| {
            TextField::multiline(
                msg!("github-repoSettings-ignored"),
                msg!("github-repoSettings-ignoredPlaceholder"),
                14,
                window,
                cx,
            )
        });
        let subscriptions = vec![
            cx.subscribe(&url, |_, _, _: &Changed, cx| cx.notify()),
            cx.subscribe(&ignored, |_, _, _: &Changed, cx| cx.notify()),
        ];
        let (service, id) = (git.clone(), project.clone());
        let task = cx.background_spawn(async move { service.repository_settings(&id) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(settings) => {
                        if let Some((_, url)) = &settings.remote {
                            this.url.update(cx, |f, cx| f.load_text(url, window, cx));
                        }
                        this.ignored
                            .update(cx, |f, cx| f.load_text(&settings.gitignore, window, cx));
                        this.loaded = Some(settings);
                    }
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        Self::load_account(&github, &project, cx);
        Self {
            git,
            github,
            project,
            account: None,
            part: Part::Remote,
            loaded: None,
            error: None,
            url,
            ignored,
            busy: false,
            subscriptions,
        }
    }

    /// Reads the accounts; with only one, there is nothing to choose.
    fn load_account(github: &GitHubService, project: &str, cx: &mut Context<Self>) {
        let (github, id) = (github.clone(), project.to_string());
        let task = cx.background_spawn(async move {
            let accounts = github.accounts().unwrap_or_default();
            let choice = github.repository_account(&id).ok().flatten();
            choice.filter(|_| accounts.len() > 1).map(|c| (accounts, c))
        });
        cx.spawn(async move |this, cx| {
            let Some((accounts, choice)) = task.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                let select = select(
                    "repo-settings-account".into(),
                    msg!("github-accounts-repository"),
                    &choice,
                    &accounts,
                    cx,
                );
                this.subscriptions
                    .push(cx.subscribe(&select, |_, _, _: &SelectChanged, cx| cx.notify()));
                this.account = Some((choice, select));
                cx.notify();
            });
        })
        .detach();
    }

    /// The repository and the account chosen for it, when that changed.
    fn account_change(&self, cx: &Context<Self>) -> Option<(String, Option<String>)> {
        let (choice, select) = self.account.as_ref()?;
        let now = chosen(select.read(cx).value()?);
        (now != choice.chosen).then(|| (choice.place.clone(), now))
    }

    /// What to write: the new URL of the remote, the new `.gitignore`.
    fn changes(&self, cx: &Context<Self>) -> Option<SettingsChange> {
        let loaded = self.loaded.as_ref()?;
        let url = self.url.read(cx).text(cx).trim().to_string();
        let remote = loaded
            .remote
            .as_ref()
            .filter(|(_, shown)| *shown != url)
            .map(|(name, _)| (name.clone(), url));
        let text = self.ignored.read(cx).text(cx).to_string();
        let gitignore = (text != loaded.gitignore).then_some(text);
        (remote.is_some() || gitignore.is_some()).then_some(SettingsChange { remote, gitignore })
    }

    fn url_valid(&self, cx: &Context<Self>) -> bool {
        let url = self.url.read(cx).text(cx).trim().to_string();
        self.loaded.as_ref().is_none_or(|l| l.remote.is_none())
            || nexora_git::validate_clone_url(&url).is_ok()
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let (change, account) = (self.changes(cx), self.account_change(cx));
        if change.is_none() && account.is_none() {
            return;
        }
        self.busy = true;
        self.error = None;
        let (git, id) = (self.git.clone(), self.project.clone());
        let github = self.github.clone();
        let task = cx.background_spawn(async move {
            if let Some(change) = change {
                git.save_repository_settings(&id, &change)?;
            }
            account.map_or(Ok(()), |(place, account)| {
                github.choose_account(&place, account.as_deref())
            })
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(()) => cx.emit(RepoSettingsClosed(true)),
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn body(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let Some(loaded) = &self.loaded else {
            return div().p(px(16.0)).child(Spinner::new()).into_any_element();
        };
        let this = cx.entity().downgrade();
        let parts = SegmentedControl::new(
            "repo-settings-part",
            msg!("github-repoSettings-parts"),
            vec![
                Choice::new("remote", msg!("github-repoSettings-remote")),
                Choice::new("ignored", msg!("github-repoSettings-ignored")),
            ],
            if self.part == Part::Remote {
                "remote"
            } else {
                "ignored"
            },
        )
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.part = if value.as_ref() == "ignored" {
                    Part::Ignored
                } else {
                    Part::Remote
                };
                cx.notify();
            });
        });
        let hint = |m: Msg, cx: &Context<Self>| {
            div()
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.text_muted)
                .child(t(&m, cx))
        };
        let content = match (self.part, &loaded.remote) {
            (Part::Remote, Some((name, _))) => div()
                .child(
                    Field::new(
                        msg!("github-repoSettings-urlOf", remote = name.clone()),
                        self.url.clone(),
                    )
                    .description(msg!("github-repoSettings-urlHint"))
                    .error((!self.url_valid(cx)).then(|| msg!("github-repoSettings-urlInvalid").into())),
                )
                .flex()
                .flex_col()
                .gap(px(16.0))
                .children(self.account.as_ref().map(|(_, select)| {
                    Field::new(msg!("github-accounts-repository"), select.clone())
                        .description(msg!("github-accounts-repositoryHint"))
                })),
            (Part::Remote, None) => hint(msg!("github-repoSettings-noRemote"), cx),
            (Part::Ignored, _) => div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(hint(msg!("github-repoSettings-ignoredHint"), cx))
                .child(self.ignored.clone()),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            // The same height for both parts: the dialog does not jump.
            .min_h(px(392.0))
            .child(parts)
            .child(content)
            .into_any_element()
    }
}

impl Render for RepoSettingsDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let body = self.body(&theme, cx);
        let error = self.error.as_ref().map(|e| {
            div()
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.danger)
                .child(t(&Msg::error(e), cx))
        });
        let changed = self.changes(cx).is_some() || self.account_change(cx).is_some();
        let can_save = changed && self.url_valid(cx) && !self.busy;
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("repo-settings-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.busy)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(RepoSettingsClosed(false)))),
            )
            .child(
                Button::new("repo-settings-save", msg!("github-repoSettings-save"))
                    .variant(ButtonVariant::Primary)
                    .disabled(!can_save)
                    .loading(self.busy)
                    .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
            );
        let this = cx.entity().downgrade();
        Dialog::new(msg!("github-repoSettings-title"))
            .size(DialogSize::Md)
            .body(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(body)
                    .when_some(error, ParentElement::child),
            )
            .footer(footer)
            .on_close(move |_, cx| {
                let _ = this.update(cx, |_, cx| cx.emit(RepoSettingsClosed(false)));
            })
    }
}
