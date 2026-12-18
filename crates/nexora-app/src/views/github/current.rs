//! The current repository, as in GitHub Desktop: a repository picker, its
//! branch, the one button that does what the branch needs next (publish,
//! pull, push or fetch), then the Git view with the GitHub additions.

use std::path::PathBuf;

use gpui::{
    AnyElement, AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled,
    Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::{AppError, Event};
use nexora_git::{PushOptions, STATUS_CHANGED, StatusChanged};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::feedback::EmptyState;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::{Button, ButtonVariant, Icon, IconName, IconSize};

use crate::git::{Details, GitService, OPERATION_COMPLETED, OperationCompleted};
use crate::github::{GitHubService, Repo};
use crate::views::git::{GitView, Tab, notify};

/// What the branch needs next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// It has no upstream.
    Publish,
    /// It is behind.
    Pull,
    /// It is ahead.
    Push,
    /// It is up to date, as far as known.
    Fetch,
}

/// The one button of GitHub Desktop: what the branch needs next.
#[must_use]
pub fn primary_action(upstream: &str, ahead: u32, behind: u32) -> Action {
    if upstream.is_empty() {
        Action::Publish
    } else if behind > 0 {
        Action::Pull
    } else if ahead > 0 {
        Action::Push
    } else {
        Action::Fetch
    }
}

fn repo_label(r: &Repo) -> String {
    let name = if r.full_name.is_empty() {
        format!("{}/{}", r.owner, r.name)
    } else {
        r.full_name.clone()
    };
    format!("{name} — {}", r.title)
}

/// The current repository of the GitHub section.
pub struct CurrentRepository {
    github: GitHubService,
    git: GitService,
    data: PathBuf,
    repos: Vec<Repo>,
    picker: Entity<Select>,
    project: Option<String>,
    view: Option<Entity<GitView>>,
    details: Option<Details>,
    busy: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for CurrentRepository {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CurrentRepository")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl CurrentRepository {
    /// The view; the first repository is shown once they are read.
    pub fn new(
        github: GitHubService,
        git: GitService,
        data: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let picker = cx.new(|cx| {
            Select::new(
                "github-current-repo",
                msg!("github-current-repository"),
                Vec::new(),
                None,
                cx,
            )
            .searchable()
        });
        let subscriptions = vec![cx.subscribe_in(
            &picker,
            window,
            |this: &mut Self, _, e: &SelectChanged, window, cx| this.show(e.0.to_string(), window, cx),
        )];
        observe_events(
            cx,
            &[STATUS_CHANGED, OPERATION_COMPLETED],
            |this: &mut Self, event: &Event, cx| {
                let Some(id) = this.project.clone() else {
                    return;
                };
                let concerned = event
                    .payload::<StatusChanged>()
                    .is_some_and(|s| s.project_ids.contains(&id))
                    || event
                        .payload::<OperationCompleted>()
                        .is_some_and(|o| o.project_id == id);
                if concerned {
                    this.load_details(cx);
                }
            },
        );
        let mut this = Self {
            github,
            git,
            data,
            repos: Vec::new(),
            picker,
            project: None,
            view: None,
            details: None,
            busy: false,
            _subscriptions: subscriptions,
        };
        this.load(window, cx);
        this
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let github = self.github.clone();
        let task = cx.background_spawn(async move { github.repositories() });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(repos) = task.await else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.repos = repos.items;
                let options = this
                    .repos
                    .iter()
                    .map(|r| SelectOption::new(r.project_id.clone(), Text::data(repo_label(r))))
                    .collect();
                this.picker.update(cx, |p, cx| p.set_options(options, cx));
                if let Some(first) = this.repos.first().map(|r| r.project_id.clone())
                    && this.project.is_none()
                {
                    this.show(first, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows a project's repository.
    pub fn show(&mut self, project: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.project.as_deref() == Some(project.as_str()) {
            return;
        }
        self.picker.update(cx, |p, cx| {
            p.set_value(Some(SharedString::from(project.clone())), cx);
        });
        let (git, github, data, id) = (
            self.git.clone(),
            self.github.clone(),
            self.data.clone(),
            project.clone(),
        );
        self.view = Some(cx.new(|cx| {
            let mut view = GitView::new(id, git, &data, window, cx);
            view.with_github(github, cx);
            view
        }));
        self.project = Some(project);
        self.details = None;
        self.load_details(cx);
        cx.notify();
    }

    fn load_details(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.project.clone() else {
            return;
        };
        let git = self.git.clone();
        let task = cx.background_spawn(async move { git.details(&id).map(|d| (id, d)) });
        cx.spawn(async move |this, cx| {
            let Ok((id, details)) = task.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if this.project.as_deref() == Some(id.as_str()) {
                    this.details = Some(details);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn run(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project.clone() else {
            return;
        };
        if self.busy {
            return;
        }
        self.busy = true;
        let git = self.git.clone();
        let task = cx.background_spawn(async move {
            match action {
                Action::Fetch => git.fetch(&id, ""),
                Action::Pull => git.pull(&id, false),
                Action::Push => git.push(&id, PushOptions::default()),
                Action::Publish => git.push(
                    &id,
                    PushOptions {
                        set_upstream: true,
                        remote: "origin".into(),
                        ..PushOptions::default()
                    },
                ),
            }
        });
        let done = match action {
            Action::Fetch => msg!("github-current-done-fetch"),
            Action::Pull => msg!("github-current-done-pull"),
            Action::Push => msg!("github-current-done-push"),
            Action::Publish => msg!("github-current-done-publish"),
        };
        cx.spawn_in(window, async move |this, cx| {
            let result: Result<(), AppError> = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                notify(result, Some(done), cx);
                this.load_details(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn show_branches(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = &self.view {
            view.update(cx, |v, cx| v.show(Tab::Branches, window, cx));
        }
    }

    fn smart_button(&self, details: &Details, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let status = &details.status;
        let (ahead, behind) = status.ahead_behind.map_or((0, 0), |a| (a.ahead, a.behind));
        let action = primary_action(&status.upstream, ahead, behind);
        let (label, icon): (Msg, IconName) = match action {
            Action::Publish => (msg!("github-current-actions-publish"), IconName::Upload),
            Action::Pull => (
                msg!("github-current-actions-pull", count = i64::from(behind)),
                IconName::CloudDownload,
            ),
            Action::Push => (
                msg!("github-current-actions-push", count = i64::from(ahead)),
                IconName::Upload,
            ),
            Action::Fetch => (msg!("github-current-actions-fetch"), IconName::RefreshCw),
        };
        let last: AnyElement = match details.fetched_at {
            Some(at) if at > 0 => div()
                .flex()
                .gap(px(4.0))
                .child(t(&msg!("github-current-lastFetch"), cx))
                .child(RelativeTime::new("github-current-fetched", at))
                .into_any_element(),
            _ => t(&msg!("github-sync-neverFetched"), cx).into_any_element(),
        };
        div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                Button::new("github-current-action", label)
                    .variant(if action == Action::Fetch {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Primary
                    })
                    .icon(icon)
                    .loading(self.busy)
                    .disabled(status.head.detached)
                    .on_click(cx.listener(move |this, _, window, cx| this.run(action, window, cx))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_muted)
                    .when(status.ahead_behind.is_some(), |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .child(Icon::new(IconName::ArrowUp).size(IconSize::Xs))
                                        .child(ahead.to_string()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .child(Icon::new(IconName::ArrowDown).size(IconSize::Xs))
                                        .child(behind.to_string()),
                                ),
                        )
                    })
                    .child(div().text_color(theme.palette.text_faint).child(last)),
            )
            .into_any_element()
    }
}

impl Render for CurrentRepository {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let root = div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_hidden();
        let Some(view) = self.view.clone() else {
            return root
                .items_center()
                .justify_center()
                .child(EmptyState::new(IconName::GitBranch, msg!("github-current-none")))
                .into_any_element();
        };
        let branch = self.details.as_ref().map(|d| {
            let head = &d.status.head;
            if head.detached {
                t(&msg!("github-table-detached"), cx).to_string()
            } else if head.branch.is_empty() {
                t(&msg!("git-header-noBranch"), cx).to_string()
            } else {
                head.branch.clone()
            }
        });
        let details = self.details.clone();
        root.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(12.0))
                .px(px(16.0))
                .py(px(8.0))
                .border_b_1()
                .border_color(theme.palette.border)
                .child(div().w(px(320.0)).child(self.picker.clone()))
                .when_some(branch, |d, branch| {
                    d.child(
                        Button::new("github-current-branch", Text::data(branch))
                            .variant(ButtonVariant::Secondary)
                            .icon(IconName::GitBranch)
                            .on_click(cx.listener(|this, _, window, cx| this.show_branches(window, cx))),
                    )
                })
                .child(div().flex_1())
                .when_some(details, |d, details| {
                    d.child(self.smart_button(&details, &theme, cx))
                }),
        )
        .child(div().flex().flex_col().flex_1().min_h_0().child(view))
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, primary_action};

    #[test]
    fn the_button_does_what_the_branch_needs_next() {
        assert_eq!(primary_action("", 3, 0), Action::Publish);
        assert_eq!(primary_action("origin/main", 2, 1), Action::Pull);
        assert_eq!(primary_action("origin/main", 2, 0), Action::Push);
        assert_eq!(primary_action("origin/main", 0, 0), Action::Fetch);
    }
}
