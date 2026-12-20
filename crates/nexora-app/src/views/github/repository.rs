//! The details of the current repository: what GitHub says of it, and
//! publish, fork, sync the fork or follow a renamed repository.

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::{AppError, ErrorCode};
use nexora_github::{ACCOUNT_CHANGED, CONNECTION_CHANGED};
use nexora_i18n::{Msg, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Skeleton};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use super::badges;
use super::connect::{ConnectClosed, ConnectDialog};
use super::dialogs::{DialogClosed, PublishDialog};
use crate::github::{GitHubService, Level, REPOSITORIES_CHANGED, Repo};

/// An action that goes to GitHub.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Refresh,
    Fork,
    SyncFork,
    UpdateRemote,
}

/// What is known of a repository.
pub struct RepositoryInfo {
    github: GitHubService,
    project_id: String,
    /// The project's title (proposed name when publishing).
    title: String,
    repo: Option<Result<Repo, AppError>>,
    connected: bool,
    busy: Option<Action>,
    connect: Option<Entity<ConnectDialog>>,
    publish: Option<Entity<PublishDialog>>,
    confirm: Option<Entity<ConfirmDialog>>,
    subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for RepositoryInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RepositoryInfo").finish_non_exhaustive()
    }
}

fn row(label: &Msg, value: impl IntoElement, theme: &Theme, cx: &gpui::App) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .text_size(text_px(text::SM.size))
        .child(
            div()
                .w(px(144.0))
                .flex_none()
                .text_color(theme.palette.text_muted)
                .child(t(label, cx)),
        )
        .child(div().flex_1().min_w_0().child(value))
}

/// Back to the changes of the repository.
#[derive(Clone, Copy, Debug)]
pub struct CloseInfo;

impl EventEmitter<CloseInfo> for RepositoryInfo {}

impl RepositoryInfo {
    /// The details of `project_id` (`title`: its name), reloaded when GitHub
    /// or the account changes.
    pub fn new(github: GitHubService, project_id: String, title: String, cx: &mut Context<Self>) -> Self {
        observe_events(
            cx,
            &[REPOSITORIES_CHANGED, ACCOUNT_CHANGED, CONNECTION_CHANGED],
            |this: &mut Self, _, cx| this.load(cx),
        );
        let mut this = Self {
            github,
            project_id,
            title,
            repo: None,
            connected: false,
            busy: None,
            connect: None,
            publish: None,
            confirm: None,
            subscriptions: Vec::new(),
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let (github, id) = (self.github.clone(), self.project_id.clone());
        let task = cx.background_spawn(async move { (github.project(&id), github.connected()) });
        cx.spawn(async move |this, cx| {
            let (repo, connected) = task.await;
            let _ = this.update(cx, |this, cx| {
                this.repo = Some(repo);
                this.connected = connected;
                cx.notify();
            });
        })
        .detach();
    }

    fn run(&mut self, action: Action, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(action);
        let (github, id) = (self.github.clone(), self.project_id.clone());
        let task = cx.background_spawn(async move {
            match action {
                Action::Refresh => github.refresh(&id).map(drop),
                Action::Fork => github.fork(&id, ""),
                Action::SyncFork => github.sync_fork(&id).map(drop),
                Action::UpdateRemote => github.update_remote_url(&id),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                match result {
                    Ok(()) => {
                        let done = match action {
                            Action::Fork => Some(msg!("github-project-forked")),
                            Action::SyncFork => Some(msg!("github-project-forkSynced")),
                            Action::Refresh | Action::UpdateRemote => None,
                        };
                        if let Some(done) = done {
                            Toasts::success(done, ToastOptions::default(), cx);
                        }
                    }
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
                this.load(cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn open_connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let github = self.github.clone();
        let dialog = cx.new(|cx| ConnectDialog::new(github, Vec::new(), window, cx));
        self.subscriptions.push(
            cx.subscribe(&dialog, |this: &mut Self, _, _: &ConnectClosed, cx| {
                this.connect = None;
                this.load(cx);
            }),
        );
        self.connect = Some(dialog);
        cx.notify();
    }

    fn open_publish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (github, id, title) = (self.github.clone(), self.project_id.clone(), self.title.clone());
        let dialog = cx.new(|cx| PublishDialog::new(github, id, &title, window, cx));
        self.subscriptions
            .push(cx.subscribe(&dialog, |this: &mut Self, _, _: &DialogClosed, cx| {
                this.publish = None;
                this.load(cx);
            }));
        self.publish = Some(dialog);
        cx.notify();
    }

    fn ask(&mut self, action: Action, repo: &Repo, window: &mut Window, cx: &mut Context<Self>) {
        let spec = if action == Action::Fork {
            let mut spec = Confirmation::new(
                msg!("github-project-forkTitle", name = repo.full_name.clone()),
                msg!("github-project-fork"),
            );
            spec.consequences = vec![
                msg!("github-project-forkCreates").into(),
                msg!("github-project-forkRemotes").into(),
            ];
            spec
        } else {
            let mut spec = Confirmation::new(
                msg!("github-project-updateRemoteTitle"),
                msg!("github-project-updateRemote"),
            );
            spec.consequences = vec![
                msg!(
                    "github-project-updateRemoteWhat",
                    remote = repo.remote.clone(),
                    name = repo.renamed_to.clone()
                )
                .into(),
            ];
            spec
        };
        let confirm = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        self.subscriptions.push(cx.subscribe(
            &confirm,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    this.run(action, cx);
                }
                cx.notify();
            },
        ));
        self.confirm = Some(confirm);
        cx.notify();
    }

    fn not_on_github(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_1()
            .size_full()
            .items_center()
            .justify_center()
            .child(
                EmptyState::new(IconName::GitPullRequest, msg!("github-project-notOnGitHub"))
                    .description(msg!("github-project-publishHint"))
                    .action(if self.connected {
                        Button::new("github-publish", msg!("github-dialogs-publish"))
                            .variant(ButtonVariant::Primary)
                            .icon(IconName::Upload)
                            .on_click(cx.listener(|this, _, window, cx| this.open_publish(window, cx)))
                    } else {
                        Button::new("github-connect", msg!("github-settings-connect"))
                            .variant(ButtonVariant::Primary)
                            .on_click(cx.listener(|this, _, window, cx| this.open_connect(window, cx)))
                    }),
            )
            .into_any_element()
    }

    fn header(&self, r: &Repo, cx: &mut Context<Self>) -> impl IntoElement {
        let url = super::menus::page_of(r);
        let (access, tone) = badges::access_badge(r);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(text_px(text::BASE.size))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(r.full_name.clone()),
            )
            .when(!r.visibility.is_empty(), |d| {
                d.child(Badge::new(Msg::dynamic(
                    nexora_i18n::msg_prefix!("github-visibility-"),
                    &r.visibility,
                )))
            })
            .when(r.fork, |d| d.child(Badge::new(msg!("github-table-fork"))))
            .child(Badge::new(access).tone(tone))
            .child(div().flex_1())
            .child(
                Button::new("github-open", msg!("github-table-openOnGitHub"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .icon(IconName::ExternalLink)
                    .on_click(move |_, _, cx| super::external::open(&url, cx)),
            )
            .child(
                Button::new("github-refresh", msg!("github-table-refresh"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .icon(IconName::RefreshCw)
                    .disabled(!self.connected)
                    .loading(self.busy == Some(Action::Refresh))
                    .on_click(cx.listener(|this, _, _, cx| this.run(Action::Refresh, cx))),
            )
    }

    /// What is known of the repository, one row per fact.
    fn facts(r: &Repo, cx: &gpui::App) -> impl IntoElement + use<> {
        let theme = cx.global::<Theme>().clone();
        let branch = if r.branch.is_empty() {
            t(&msg!("github-table-detached"), cx).to_string()
        } else {
            r.branch.clone()
        };
        let upstream = if r.upstream.is_empty() {
            t(&msg!("github-table-noUpstream"), cx).to_string()
        } else {
            r.upstream.clone()
        };
        let remote = div()
            .font(nexora_ui::fonts::mono())
            .text_size(text_px(text::XS.size))
            .child(format!("{} · {}", r.remote, r.remote_url));
        let branches = div()
            .flex()
            .flex_wrap()
            .gap(px(8.0))
            .child(format!("{branch} → {upstream}"))
            .when(!r.default_branch.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_faint)
                        .child(t(
                            &msg!("github-project-defaultBranch", branch = r.default_branch.clone()),
                            cx,
                        )),
                )
            });
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .when(!r.description.is_empty(), |d| {
                d.child(row(
                    &msg!("github-project-description"),
                    r.description.clone(),
                    &theme,
                    cx,
                ))
            })
            .child(row(&msg!("github-project-remote"), remote, &theme, cx))
            .child(row(
                &msg!("github-project-sync"),
                badges::sync(r, true, cx),
                &theme,
                cx,
            ))
            .child(row(&msg!("github-project-branch"), branches, &theme, cx))
            .when(!r.parent.is_empty(), |d| {
                d.child(row(&msg!("github-project-parent"), r.parent.clone(), &theme, cx))
            })
            .when(r.level == Level::Accessible, |d| {
                d.child(row(
                    &msg!("github-project-stars"),
                    r.stars.to_string(),
                    &theme,
                    cx,
                ))
            })
            .when(r.clones > 1, |d| {
                d.child(row(
                    &msg!("github-project-clones"),
                    t(&msg!("github-table-clones", count = r.clones), cx),
                    &theme,
                    cx,
                ))
            })
    }

    fn details(&self, r: &Repo, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let renamed = (!r.renamed_to.is_empty()).then(|| {
            let repo = r.clone();
            let message = t(&msg!("github-project-renamed", name = r.renamed_to.clone()), cx);
            div()
                .id("github-renamed")
                .accessible(Role::Status, message.clone())
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(12.0))
                .py(px(8.0))
                .rounded(px(radius::MD))
                .bg(theme.palette.warning.alpha(0.1))
                .text_color(theme.palette.warning)
                .text_size(text_px(text::SM.size))
                .child(div().flex_1().child(message))
                .child(
                    Button::new("github-update-remote", msg!("github-project-updateRemote"))
                        .size(ButtonSize::Xs)
                        .variant(ButtonVariant::Secondary)
                        .loading(self.busy == Some(Action::UpdateRemote))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.ask(Action::UpdateRemote, &repo, window, cx);
                        })),
                )
        });
        let can_fork = r.level == Level::Accessible && !r.can_push && !r.fork;
        let fork_repo = r.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .p(px(16.0))
            .child(self.header(r, cx))
            .when(!self.connected, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(text_px(text::SM.size))
                        .text_color(theme.palette.info)
                        .child(t(&msg!("github-project-connectHint"), cx))
                        .child(
                            Button::new("github-connect", msg!("github-settings-connect"))
                                .size(ButtonSize::Xs)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, window, cx| this.open_connect(window, cx))),
                        ),
                )
            })
            .when_some(renamed, ParentElement::child)
            .child(Self::facts(r, cx))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .when(can_fork, |d| {
                        d.child(
                            Button::new("github-fork", msg!("github-project-fork"))
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Secondary)
                                .icon(IconName::GitFork)
                                .disabled(!self.connected)
                                .loading(self.busy == Some(Action::Fork))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.ask(Action::Fork, &fork_repo, window, cx);
                                })),
                        )
                    })
                    .when(r.fork, |d| {
                        d.child(
                            Button::new("github-sync-fork", msg!("github-project-syncFork"))
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Secondary)
                                .icon(IconName::RefreshCw)
                                .disabled(!self.connected)
                                .loading(self.busy == Some(Action::SyncFork))
                                .on_click(cx.listener(|this, _, _, cx| this.run(Action::SyncFork, cx))),
                        )
                    }),
            )
            .into_any_element()
    }
}

impl Render for RepositoryInfo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match &self.repo {
            None => div()
                .p(px(16.0))
                .child(Skeleton::new("github-loading", 128.0))
                .into_any_element(),
            Some(Err(e)) if e.code() == ErrorCode::NotFound => self.not_on_github(cx),
            Some(Err(e)) => ErrorState::new("github-project-error", e).into_any_element(),
            Some(Ok(r)) => {
                let r = r.clone();
                self.details(&r, cx)
            }
        };
        div()
            .id(SharedString::from("github-repository"))
            .flex()
            .flex_col()
            .size_full()
            .overflow_y_scroll()
            .child(
                div().flex().px(px(12.0)).pt(px(12.0)).child(
                    Button::new("github-info-back", msg!("github-menu-back"))
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .icon(IconName::ArrowLeft)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(CloseInfo))),
                ),
            )
            .child(body)
            .children(self.connect.clone())
            .children(self.publish.clone())
            .children(self.confirm.clone())
            .scrollbar()
    }
}
