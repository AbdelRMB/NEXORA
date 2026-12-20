//! The current repository, laid out as GitHub Desktop: a toolbar with the
//! current repository, the current branch and the button that does what
//! the branch needs next (publish, pull, push or fetch origin), then the
//! changes and the history of the repository.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    AnyElement, AppContext, Bounds, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Pixels, Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Window, canvas, div, point, prelude::FluentBuilder,
};
use nexora_core::ErrorCode;
use nexora_github::ACCOUNT_CHANGED;
use nexora_i18n::{Msg, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::feedback::{EmptyState, Spinner};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Icon, IconName, IconSize};

use super::new_pull::{NewPullClosed, NewPullDialog};
use super::pulls::{NewPullRequested, PullList, PullSelected, PullView};
use super::repo_picker::{RepoPicked, RepoPicker};
use crate::git::{Details, GitService};
use crate::github::{GitHubService, REPOSITORIES_CHANGED, Repo};
use crate::views::git::{GitView, SyncStep, next_step};

/// Height of the toolbar, as in GitHub Desktop.
const TOOLBAR_HEIGHT: f32 = 52.0;

/// Where a toolbar button was drawn, to open its drop-down under it.
type Slot = Rc<Cell<Option<Bounds<Pixels>>>>;

/// The current repository of the GitHub section.
pub struct CurrentRepository {
    github: GitHubService,
    git: GitService,
    data: PathBuf,
    repos: Vec<Repo>,
    project: Option<String>,
    view: Option<Entity<GitView>>,
    repo_picker: Option<(Entity<RepoPicker>, Subscription)>,
    repo_slot: Slot,
    branch_slot: Slot,
    observe: Option<Subscription>,
    pulls: Vec<Subscription>,
    new_pull: Option<(Entity<NewPullDialog>, Subscription)>,
    drafting: bool,
}

impl std::fmt::Debug for CurrentRepository {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CurrentRepository")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl CurrentRepository {
    /// The view; the repository of the last commit is shown once they are
    /// read.
    pub fn new(
        github: GitHubService,
        git: GitService,
        data: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            github,
            git,
            data,
            repos: Vec::new(),
            project: None,
            view: None,
            repo_picker: None,
            repo_slot: Rc::new(Cell::new(None)),
            branch_slot: Rc::new(Cell::new(None)),
            observe: None,
            pulls: Vec::new(),
            new_pull: None,
            drafting: false,
        };
        this.load(window, cx);
        observe_events(
            cx,
            &[ACCOUNT_CHANGED, REPOSITORIES_CHANGED],
            |this: &mut Self, _, cx| this.reload(cx),
        );
        this
    }

    /// Reads the repositories again: what GitHub says of them changes with
    /// the account.
    fn reload(&mut self, cx: &mut Context<Self>) {
        let github = self.github.clone();
        let task = cx.background_spawn(async move { github.repositories() });
        cx.spawn(async move |this, cx| {
            if let Ok(repos) = task.await {
                let _ = this.update(cx, |this, cx| {
                    this.repos = repos.items;
                    cx.notify();
                });
            }
        })
        .detach();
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
                if let Some(first) = this
                    .repos
                    .iter()
                    .max_by_key(|r| r.last_commit_at)
                    .map(|r| r.project_id.clone())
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
        let (git, github, data, id) = (
            self.git.clone(),
            self.github.clone(),
            self.data.clone(),
            project.clone(),
        );
        let list = cx.new(|cx| PullList::new(github.clone(), id.clone(), window, cx));
        let detail = cx.new(|cx| PullView::new(github.clone(), id.clone(), cx));
        self.pulls = vec![
            cx.subscribe(&list, {
                let detail = detail.clone();
                move |_, _, picked: &PullSelected, cx| {
                    detail.update(cx, |d, cx| d.show(picked.0, cx));
                }
            }),
            cx.subscribe_in(&list, window, |this, list, _: &NewPullRequested, window, cx| {
                this.open_new_pull(list.clone(), window, cx);
            }),
        ];
        let view = cx.new(|cx| {
            let mut view = GitView::new(id, git, &data, window, cx);
            view.with_github(github, cx);
            view.use_desktop_layout(cx);
            view.with_pull_requests(list.into(), detail.into(), cx);
            view
        });
        // The toolbar follows the status and the operations of the view.
        self.observe = Some(cx.observe(&view, |_, _, cx| cx.notify()));
        self.view = Some(view);
        self.project = Some(project);
        cx.notify();
    }

    fn open_repositories(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.repo_picker.take().is_some() {
            cx.notify();
            return;
        }
        let at = anchor(&self.repo_slot);
        let (repos, current) = (self.repos.clone(), self.project.clone());
        let picker = cx.new(|cx| RepoPicker::new(repos, current, at, window, cx));
        let done = cx.subscribe_in(
            &picker,
            window,
            |this: &mut Self, _, picked: &RepoPicked, window, cx| {
                this.repo_picker = None;
                if let Some(project) = picked.0.clone() {
                    this.show(project, window, cx);
                }
                cx.notify();
            },
        );
        self.repo_picker = Some((picker, done));
        cx.notify();
    }

    /// Reads what the pull request starts with, then opens its form.
    fn open_new_pull(&mut self, list: Entity<PullList>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        if self.drafting || self.new_pull.is_some() {
            return;
        }
        self.drafting = true;
        let (github, id) = (self.github.clone(), project.clone());
        let task = cx.background_spawn(async move { github.pull_draft(&id) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.drafting = false;
                // Another repository was chosen meanwhile.
                if this.project.as_ref() != Some(&project) {
                    return;
                }
                let draft = match result {
                    Ok(draft) => draft,
                    Err(e) => {
                        let message = if e.code() == ErrorCode::InvalidArgument {
                            msg!("github-newPull-noBranch")
                        } else {
                            Msg::error(&e)
                        };
                        Toasts::error(message, ToastOptions::default(), cx);
                        return;
                    }
                };
                let github = this.github.clone();
                let dialog = cx.new(|cx| NewPullDialog::new(github, project, draft, window, cx));
                let done = cx.subscribe(&dialog, move |this: &mut Self, _, closed: &NewPullClosed, cx| {
                    this.new_pull = None;
                    if let Some(number) = closed.0 {
                        let done = msg!("github-newPull-created", number = number.to_string());
                        Toasts::success(done, ToastOptions::default(), cx);
                        list.update(cx, |l, cx| l.show_created(number, cx));
                    }
                    cx.notify();
                });
                this.new_pull = Some((dialog, done));
                cx.notify();
            });
        })
        .detach();
    }

    fn open_branches(&self, window: &mut Window, cx: &mut Context<Self>) {
        let at = anchor(&self.branch_slot);
        if let Some(view) = &self.view {
            view.update(cx, |v, cx| v.open_branch_picker_at(Some(at), window, cx));
        }
    }

    fn run(&self, step: SyncStep, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = &self.view {
            view.update(cx, |v, cx| v.run_step(step, window, cx));
        }
    }

    fn sync_button(
        details: Option<&Details>,
        running: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let step = details.and_then(next_step);
        let (ahead, behind) = details
            .and_then(|d| d.status.ahead_behind)
            .map_or((0, 0), |a| (a.ahead, a.behind));
        let (title, icon): (Msg, IconName) = match (running, step) {
            (Some("pull"), _) => (msg!("github-toolbar-pulling"), IconName::ArrowDown),
            (Some("push"), _) => (msg!("github-toolbar-pushing"), IconName::ArrowUp),
            (Some(_), _) => (msg!("github-toolbar-fetching"), IconName::RefreshCw),
            (None, Some(SyncStep::Publish)) => (msg!("github-toolbar-publish"), IconName::Upload),
            (None, Some(SyncStep::Pull)) => (msg!("github-toolbar-pull"), IconName::ArrowDown),
            (None, Some(SyncStep::Push)) => (msg!("github-toolbar-push"), IconName::ArrowUp),
            (None, _) => (msg!("github-toolbar-fetch"), IconName::RefreshCw),
        };
        let caption: Msg = match (step, details) {
            (Some(SyncStep::Publish), _) => msg!("github-toolbar-publishHint"),
            (_, Some(d)) => match d.fetched_at {
                Some(at) if at > 0 => {
                    let when = Format::of(cx).relative(at, nexora_widgets::data::now_millis());
                    msg!("github-toolbar-lastFetched", when = when)
                }
                _ => msg!("github-toolbar-neverFetched"),
            },
            _ => msg!("github-toolbar-neverFetched"),
        };
        let enabled = step.is_some() && running.is_none();
        let counts = (step != Some(SyncStep::Publish) && (ahead > 0 || behind > 0)).then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_size(text_px(text::XS.size))
                .when(behind > 0, |d| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .child(behind.to_string())
                            .child(Icon::new(IconName::ArrowDown).size(IconSize::Xs)),
                    )
                })
                .when(ahead > 0, |d| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .child(ahead.to_string())
                            .child(Icon::new(IconName::ArrowUp).size(IconSize::Xs)),
                    )
                })
        });
        let leading: AnyElement = if running.is_some() {
            Spinner::new().into_any_element()
        } else {
            Icon::new(icon)
                .size(IconSize::Md)
                .color(theme.palette.text_muted)
                .into_any_element()
        };
        toolbar_block(
            "github-toolbar-sync",
            leading,
            t(&title, cx),
            t(&caption, cx),
            &theme,
        )
        .min_w(px(230.0))
        .when(!enabled, |d| d.opacity(0.6))
        .children(counts)
        .when_some(step.filter(|_| enabled), |d, step| {
            d.cursor_pointer()
                .hover(|s| s.bg(theme.palette.surface_hover))
                .on_click(cx.listener(move |this, _, window, cx| this.run(step, window, cx)))
        })
        .into_any_element()
    }
}

/// Bottom left corner of a toolbar button, where its drop-down opens.
fn anchor(slot: &Slot) -> gpui::Point<Pixels> {
    slot.get().map_or_else(
        || point(gpui::px(0.0), gpui::px(TOOLBAR_HEIGHT)),
        |b| b.bottom_left(),
    )
}

/// A button of the toolbar: an icon, a caption above a value.
fn toolbar_block(
    id: &'static str,
    leading: AnyElement,
    value: SharedString,
    caption: impl IntoElement,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .accessible(Role::Button, value.clone())
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.0))
        .h_full()
        .px(px(14.0))
        .border_r_1()
        .border_color(theme.palette.border)
        .child(leading)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_muted)
                        .child(caption),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(text_px(text::SM.size))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(value),
                ),
        )
}

/// A toolbar button with a drop-down: remembers where it is drawn.
fn dropdown_block(
    id: &'static str,
    icon: IconName,
    caption: impl IntoElement,
    value: SharedString,
    open: bool,
    slot: &Slot,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    let slot = slot.clone();
    toolbar_block(
        id,
        Icon::new(icon)
            .size(IconSize::Md)
            .color(theme.palette.text_muted)
            .into_any_element(),
        value,
        caption,
        theme,
    )
    .w(px(300.0))
    .cursor_pointer()
    .when(open, |d| d.bg(theme.palette.bg_elevated))
    .hover(|s| s.bg(theme.palette.surface_hover))
    .child(
        Icon::new(if open {
            IconName::ChevronUp
        } else {
            IconName::ChevronDown
        })
        .size(IconSize::Sm)
        .color(theme.palette.text_muted),
    )
    .child(
        canvas(move |bounds, _, _| slot.set(Some(bounds)), |_, (), _, _| {})
            .absolute()
            .size_full(),
    )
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
        let (details, running) = {
            let v = view.read(cx);
            (v.current_details(), v.running())
        };
        let repo_name = self
            .repos
            .iter()
            .find(|r| Some(&r.project_id) == self.project.as_ref())
            .map_or_else(String::new, |r| {
                if r.name.is_empty() {
                    r.title.clone()
                } else {
                    r.name.clone()
                }
            });
        let branch: String = match details.as_deref() {
            Some(d) if d.status.head.detached => t(&msg!("github-table-detached"), cx).to_string(),
            Some(d) if d.status.head.branch.is_empty() => t(&msg!("git-header-noBranch"), cx).to_string(),
            Some(d) => d.status.head.branch.clone(),
            None => "–".into(),
        };
        let toolbar = div()
            .flex()
            .flex_none()
            .h(px(TOOLBAR_HEIGHT))
            .bg(theme.palette.bg_subtle)
            .border_b_1()
            .border_color(theme.palette.border)
            .child(
                dropdown_block(
                    "github-toolbar-repo",
                    IconName::FolderGit2,
                    t(&msg!("github-toolbar-repository"), cx),
                    repo_name.into(),
                    self.repo_picker.is_some(),
                    &self.repo_slot,
                    &theme,
                )
                .on_click(cx.listener(|this, _, window, cx| this.open_repositories(window, cx))),
            )
            .child(
                dropdown_block(
                    "github-toolbar-branch",
                    IconName::GitBranch,
                    t(&msg!("github-toolbar-branch"), cx),
                    branch.into(),
                    false,
                    &self.branch_slot,
                    &theme,
                )
                .on_click(cx.listener(|this, _, window, cx| this.open_branches(window, cx))),
            )
            .child(Self::sync_button(details.as_deref(), running, cx))
            .child(div().flex_1());
        root.child(toolbar)
            .child(div().flex().flex_col().flex_1().min_h_0().child(view))
            .when_some(
                self.repo_picker.as_ref().map(|(p, _)| p.clone()),
                ParentElement::child,
            )
            .when_some(
                self.new_pull.as_ref().map(|(d, _)| d.clone()),
                ParentElement::child,
            )
            .into_any_element()
    }
}
