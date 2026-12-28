//! The Git tab of a project: header (branch, sync, fetch, pull, push),
//! banners, then changes (with the diff and the commit form), history,
//! branches and stashes.

mod branches;
mod changes;
mod coauthors;
mod commit;
mod commit_actions;
mod conflict;
mod desktop;
mod desktop_layout;
pub mod diff;
mod graph;
mod graph_branches;
mod history;
mod init;
mod lines;
mod merge;
pub mod model;
pub mod picker;
mod rebase;
pub mod repositories;
mod reset;
mod rewrite;

pub use desktop::BranchCommand;
pub use desktop_layout::{SyncStep, next_step};
mod stash;
mod tags;
mod worktrees;

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::{AppError, ErrorCode, Event};
use nexora_git::{PushOptions, STATUS_CHANGED, StatusChanged};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{EmptyState, ErrorState, Skeleton};
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::navigation::{TabItem, Tabs};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use crate::git::{Details, GitInfo, GitService, OPERATION_COMPLETED, OperationCompleted};

/// The parts of the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    /// Changed files, diff, commit.
    Changes,
    /// Commits.
    History,
    /// Branches.
    Branches,
    /// Stashes.
    Stashes,
    /// Tags.
    Tags,
    /// Worktrees and submodules.
    Worktrees,
    /// Pull requests (GitHub Desktop layout, when given).
    PullRequests,
    /// Issues (same layout, when given).
    Issues,
    /// GitHub Actions (same layout, when given).
    Actions,
    /// Releases (same layout, when given).
    Releases,
    /// Discussions (same layout, when given).
    Discussions,
    /// The wiki (same layout, when given).
    Wiki,
    /// The code on GitHub (same layout, when given).
    Code,
    /// The commits of this computer and of GitHub (same layout, when
    /// given).
    Commits,
}

impl Tab {
    const ALL: [Tab; 6] = [
        Tab::Changes,
        Tab::History,
        Tab::Branches,
        Tab::Stashes,
        Tab::Tags,
        Tab::Worktrees,
    ];

    const fn id(self) -> &'static str {
        match self {
            Tab::Changes => "changes",
            Tab::History => "history",
            Tab::Branches => "branches",
            Tab::Stashes => "stashes",
            Tab::Tags => "tags",
            Tab::Worktrees => "worktrees",
            Tab::PullRequests => "pulls",
            Tab::Issues => "issues",
            Tab::Actions => "actions",
            Tab::Releases => "releases",
            Tab::Discussions => "discussions",
            Tab::Wiki => "wiki",
            Tab::Code => "code",
            Tab::Commits => "commits",
        }
    }
}

/// A value read in the background.
#[derive(Debug)]
pub(crate) enum Loaded<T> {
    Loading,
    Ready(T),
    Failed(AppError),
}

impl<T> Loaded<T> {
    fn ready(&self) -> Option<&T> {
        match self {
            Loaded::Ready(v) => Some(v),
            _ => None,
        }
    }
}

/// Files staged or unstaged from the list, which shows it at once.
#[derive(Clone, Copy, Debug, Default)]
struct IndexChanges {
    /// Commands running: what is read meanwhile is out of date.
    running: usize,
    /// Raised by each of them: a read started before is out of date.
    epoch: u64,
    /// The list was not confirmed by git yet.
    provisional: bool,
}

/// The Git tab of a project.
pub struct GitView {
    service: GitService,
    id: String,
    info: Option<GitInfo>,
    details: Loaded<Rc<Details>>,
    loading: bool,
    again: bool,
    index: IndexChanges,
    tab: Tab,
    /// The network operation running (`fetch`, `pull`, `push`).
    busy: Option<&'static str>,
    changes: changes::State,
    commit: commit::State,
    history: history::State,
    branches: branches::State,
    stashes: stash::State,
    tags: tags::State,
    worktrees: worktrees::State,
    desktop: desktop::State,
    /// Drawn as in GitHub Desktop (current repository of the GitHub section).
    desktop_layout: bool,
    /// The page of the repository on GitHub, if any.
    web_page: Option<String>,
    /// The list and the detail of the pull requests, in that layout.
    pull_requests: Option<(gpui::AnyView, gpui::AnyView)>,
    /// The same for the issues.
    issues: Option<(gpui::AnyView, gpui::AnyView)>,
    /// The same for GitHub Actions.
    actions: Option<(gpui::AnyView, gpui::AnyView)>,
    /// The same for the commits.
    commits: Option<(gpui::AnyView, gpui::AnyView)>,
    /// The same for the releases.
    releases: Option<(gpui::AnyView, gpui::AnyView)>,
    /// The same for the discussions.
    discussions: Option<(gpui::AnyView, gpui::AnyView)>,
    /// The same for the wiki.
    wiki: Option<(gpui::AnyView, gpui::AnyView)>,
    /// The same for the code on GitHub.
    code: Option<(gpui::AnyView, gpui::AnyView)>,
    extras: Option<coauthors::Extras>,
    push_menu: Entity<Menu>,
    confirm: Option<Entity<ConfirmDialog>>,
    /// The form that makes the project a repository, and its subscription.
    init: Option<(Entity<init::InitDialog>, Subscription)>,
    picker: Option<(Entity<picker::BranchPicker>, Subscription)>,
    focus: FocusHandle,
    window: gpui::AnyWindowHandle,
    /// The references at the last read: once they move, the history, the
    /// branches and the tags shown are read again.
    refs: Option<String>,
    /// Tells what changes the repository, wherever it comes from.
    follow: Option<std::sync::Arc<crate::git::Follow>>,
    subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for GitView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GitView")
            .field("id", &self.id)
            .field("tab", &self.tab)
            .finish_non_exhaustive()
    }
}

impl Focusable for GitView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// What the next Git tab opened shows first: a project, one of its files,
/// and whether its history is wanted rather than its changes.
#[derive(Default)]
struct Asked(Option<(String, String, bool)>);

impl gpui::Global for Asked {}

/// Asks the Git tab of `project`, about to open, for a file.
pub(crate) fn ask_for(project: &str, path: String, history: bool, cx: &mut App) {
    cx.set_global(Asked(Some((project.to_string(), path, history))));
}

/// Reloads coming in a burst are grouped.
const RELOAD_DELAY: Duration = Duration::from_millis(150);

impl GitView {
    /// The Git tab of the project `id`.
    pub fn new(
        id: String,
        service: GitService,
        data: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let push_menu = cx.new(|cx| Menu::new(msg!("git-header-pushOptions"), Vec::new(), cx));
        let mut subscriptions = vec![cx.subscribe_in(
            &push_menu,
            window,
            |this: &mut Self, _, chosen: &MenuChosen, window, cx| match chosen.0.as_ref() {
                "tags" => this.push(
                    PushOptions {
                        tags: true,
                        ..PushOptions::default()
                    },
                    window,
                    cx,
                ),
                "force" => this.ask_force_push(window, cx),
                _ => {}
            },
        )];
        let changes = changes::State::new(window, cx, &mut subscriptions);
        let commit = commit::State::new(&id, data, window, cx, &mut subscriptions);
        let history = history::State::new(window, cx, &mut subscriptions);
        let branches = branches::State::new(window, cx, &mut subscriptions);
        let stashes = stash::State::new(window, cx, &mut subscriptions);
        let tags = tags::State::new(window, cx, &mut subscriptions);
        let desktop = desktop::State::new(window, cx, &mut subscriptions);
        let mine = id.clone();
        observe_events(
            cx,
            &[STATUS_CHANGED, OPERATION_COMPLETED],
            move |this: &mut Self, event: &Event, cx| {
                let concerned = event
                    .payload::<StatusChanged>()
                    .is_some_and(|s| s.project_ids.contains(&mine))
                    || event
                        .payload::<OperationCompleted>()
                        .is_some_and(|o| o.project_id == mine);
                if concerned {
                    this.reload(cx);
                }
            },
        );
        service.request_active(&id);
        subscriptions.push(cx.observe_window_activation(window, |this, window, _| {
            // Back from another program: what it did shows at once.
            if window.is_window_active() {
                this.service.request_active(&this.id);
            }
        }));
        let mut view = Self {
            service,
            id,
            info: None,
            details: Loaded::Loading,
            loading: false,
            again: false,
            index: IndexChanges::default(),
            tab: Tab::Changes,
            busy: None,
            changes,
            commit,
            history,
            branches,
            stashes,
            tags,
            worktrees: worktrees::State::default(),
            desktop,
            desktop_layout: false,
            web_page: None,
            pull_requests: None,
            issues: None,
            actions: None,
            commits: None,
            releases: None,
            discussions: None,
            wiki: None,
            code: None,
            extras: None,
            push_menu,
            confirm: None,
            init: None,
            picker: None,
            focus: cx.focus_handle(),
            window: window.window_handle(),
            refs: None,
            follow: None,
            subscriptions,
        };
        view.load_info(cx);
        view.follow(cx);
        if let Some((_, path, history)) = cx.default_global::<Asked>().0.take_if(|(id, ..)| *id == view.id) {
            if history {
                view.history_of(path, window, cx);
            } else {
                view.changes.wish = Some((path, window.window_handle()));
            }
        }
        view.load(cx);
        view
    }

    /// Shows a branch in the list of the branches.
    pub fn show_branch(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.show(Tab::Branches, window, cx);
        self.search_branch(name, window, cx);
    }

    /// Shows a commit in the history, even of another branch; the history
    /// alone when `hash` is empty.
    pub fn show_commit(&mut self, hash: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.search_commit(hash, window, cx);
        self.show(Tab::History, window, cx);
    }

    /// Shows a part of the view.
    pub fn show(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = tab;
        match tab {
            Tab::History => self.load_history(false, window, cx),
            Tab::Branches => self.load_branches(window, cx),
            Tab::Stashes => self.load_stashes(cx),
            Tab::Tags => self.load_tags(cx),
            Tab::Worktrees => self.load_worktrees(window, cx),
            Tab::Changes
            | Tab::PullRequests
            | Tab::Issues
            | Tab::Actions
            | Tab::Discussions
            | Tab::Wiki
            | Tab::Releases
            | Tab::Code
            | Tab::Commits => {}
        }
        cx.notify();
    }

    fn load_info(&mut self, cx: &mut Context<Self>) {
        let service = self.service.clone();
        let task = cx.background_spawn(async move { service.info() });
        cx.spawn(async move |this, cx| {
            let info = task.await;
            let _ = this.update(cx, |this, cx| {
                this.info = Some(info);
                cx.notify();
            });
        })
        .detach();
    }

    /// Follows the repository as long as the view lives.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let (service, id) = (self.service.clone(), self.id.clone());
        let task = cx.background_spawn(async move { service.follow(&id) });
        cx.spawn(async move |this, cx| {
            let follow = task.await;
            let _ = this.update(cx, |this, _| match follow {
                Ok(follow) => this.follow = Some(follow),
                Err(e) => tracing::info!(error = %e, "the repository is not followed"),
            });
        })
        .detach();
    }

    /// The references moved (a commit, a push, a fetch, made here or
    /// elsewhere): the lists shown are read again.
    fn refs_loaded(&mut self, refs: Option<String>, cx: &mut Context<Self>) {
        let moved = refs.is_some() && self.refs.is_some() && self.refs != refs;
        if refs.is_some() {
            self.refs = refs;
        }
        if !moved {
            return;
        }
        let (window, this) = (self.window, cx.entity().downgrade());
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, cx| {
                let _ = this.update(cx, |this, cx| this.refresh_lists(window, cx));
            });
        });
    }

    /// Reads again the lists already shown.
    fn refresh_lists(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.history.loaded_once {
            self.load_history(false, window, cx);
        }
        if self.tags.loaded_once {
            self.load_tags(cx);
        }
        self.refresh_worktrees(window, cx);
        if self.branches.list.ready().is_some() {
            self.load_branches(window, cx);
        }
    }

    /// Reads the details again, soon (a burst of events gives one read).
    fn reload(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            self.again = true;
            return;
        }
        self.loading = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RELOAD_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                this.load(cx);
            });
        })
        .detach();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            self.again = true;
            return;
        }
        if self.index.running > 0 {
            // Read once the files are staged.
            return;
        }
        self.loading = true;
        // The state of the last visit is shown while git reads the new one.
        let remembered = format!("git/{}", self.id);
        if matches!(self.details, Loaded::Loading)
            && let Some(details) = crate::views::instant::recall::<Details>(&remembered, cx)
        {
            self.details_loaded(&details, cx);
            self.details = Loaded::Ready(details);
        }
        let epoch = self.index.epoch;
        let (service, id) = (self.service.clone(), self.id.clone());
        let task = cx.background_spawn(async move { (service.details(&id), service.refs(&id).ok()) });
        cx.spawn(async move |this, cx| {
            let (result, refs) = task.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                if epoch != this.index.epoch {
                    this.load(cx);
                    return;
                }
                this.index.provisional = false;
                match result {
                    Ok(details) => {
                        let details = Rc::new(details);
                        crate::views::instant::remember(remembered, details.clone(), cx);
                        this.details_loaded(&details, cx);
                        this.refs_loaded(refs, cx);
                        this.details = Loaded::Ready(details);
                    }
                    Err(e) => this.details = Loaded::Failed(e),
                }
                if std::mem::take(&mut this.again) {
                    this.load(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// What follows a fresh read: the diff of the file shown, the
    /// warnings of the commit form.
    fn details_loaded(&mut self, details: &Rc<Details>, cx: &mut Context<Self>) {
        self.changes_loaded(details, cx);
        self.commit_loaded(details, cx);
        self.load_stashes(cx);
    }

    /// Runs `work` in the background, then `then` with its result.
    pub(crate) fn work<T: Send + 'static>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(&GitService, &str) -> Result<T, AppError> + Send + 'static,
        then: impl FnOnce(&mut Self, Result<T, AppError>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let (service, id) = (self.service.clone(), self.id.clone());
        let task = cx.background_spawn(async move { work(&service, &id) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                then(this, result, window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs a change: a toast says it is done, or why it failed.
    pub(crate) fn act(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(&GitService, &str) -> Result<(), AppError> + Send + 'static,
        done: Option<Msg>,
    ) {
        self.work(window, cx, work, move |this, result, window, cx| {
            notify(result, done, cx);
            // The commits, the tags and the branches may have changed.
            this.refresh_lists(window, cx);
        });
    }

    /// Asks for a confirmation, then runs `then` (with the state of the
    /// checkbox, when there is one).
    pub(crate) fn confirm(
        &mut self,
        spec: Confirmation,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, bool, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let mut then = Some(then);
        self.subscriptions.push(cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, dialog, outcome: &ConfirmOutcome, window, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    let checked = dialog.read(cx).option_checked();
                    if let Some(then) = then.take() {
                        then(this, checked, window, cx);
                    }
                }
                cx.notify();
            },
        ));
        self.confirm = Some(dialog);
        cx.notify();
    }

    fn fetch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.network("fetch", window, cx, |s, id| s.fetch(id, ""));
    }

    fn pull(&mut self, autostash: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some("pull");
        self.work(
            window,
            cx,
            move |s, id| s.pull(id, autostash),
            move |this, result, window, cx| {
                this.busy = None;
                match result {
                    Err(e) if e.code() == ErrorCode::GitDirty && !autostash => {
                        let mut spec =
                            Confirmation::new(msg!("git-pull-dirtyTitle"), msg!("git-pull-autostash"));
                        spec.danger = false;
                        spec.description = Some(msg!("git-pull-dirtyDescription").into());
                        this.confirm(spec, window, cx, |this, _, window, cx| {
                            this.pull(true, window, cx);
                        });
                    }
                    // Announced by the notifications, success or failure.
                    _ => {}
                }
            },
        );
    }

    fn push(&mut self, options: PushOptions, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        let Some(details) = self.details.ready().cloned() else {
            return;
        };
        let upstream = details.status.upstream.clone();
        self.busy = Some("push");
        let sent = options.clone();
        self.work(
            window,
            cx,
            move |s, id| s.push(id, sent),
            move |this, result, window, cx| {
                this.busy = None;
                match result {
                    Err(e) if e.code() == ErrorCode::GitNonFastForward => {
                        let mut spec =
                            Confirmation::new(msg!("git-push-rejectedTitle"), msg!("git-push-pullThenPush"));
                        spec.danger = false;
                        spec.description =
                            Some(msg!("git-push-rejectedDescription", upstream = upstream).into());
                        this.confirm(spec, window, cx, move |this, _, window, cx| {
                            this.pull_then_push(options, window, cx);
                        });
                    }
                    // Announced by the notifications, success or failure.
                    _ => {}
                }
            },
        );
    }

    fn pull_then_push(&mut self, options: PushOptions, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = Some("pull");
        self.work(
            window,
            cx,
            |s, id| s.pull(id, true),
            move |this, result, window, cx| {
                this.busy = None;
                // A failure is announced by the notifications.
                if result.is_ok() {
                    this.push(options, window, cx);
                }
            },
        );
    }

    fn publish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(details) = self.details.ready().cloned() else {
            return;
        };
        let branch = details.status.head.branch.clone();
        let remote = details
            .remotes
            .iter()
            .find(|r| r.name == "origin")
            .or_else(|| details.remotes.first())
            .map_or_else(String::new, |r| r.name.clone());
        let mut spec = Confirmation::new(
            msg!("git-push-publishTitle", branch = branch.clone()),
            msg!("git-push-publish"),
        );
        spec.danger = false;
        spec.description = Some(
            msg!(
                "git-push-publishDescription",
                remote = remote.clone(),
                branch = branch
            )
            .into(),
        );
        self.confirm(spec, window, cx, move |this, _, window, cx| {
            this.push(
                PushOptions {
                    set_upstream: true,
                    remote,
                    ..PushOptions::default()
                },
                window,
                cx,
            );
        });
    }

    fn ask_force_push(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(details) = self.details.ready().cloned() else {
            return;
        };
        let status = &details.status;
        let mut spec = Confirmation::new(
            msg!("git-push-forceTitle", branch = status.head.branch.clone()),
            msg!("git-push-forceConfirm"),
        );
        spec.description = Some(msg!("git-push-forceLease", upstream = status.upstream.clone()).into());
        spec.consequences = vec![msg!("git-push-forceLost").into()];
        spec.confirmation_text = Some(status.head.branch.clone().into());
        self.confirm(spec, window, cx, |this, _, window, cx| {
            this.push(
                PushOptions {
                    force_with_lease: true,
                    ..PushOptions::default()
                },
                window,
                cx,
            );
        });
    }

    fn network(
        &mut self,
        operation: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(&GitService, &str) -> Result<(), AppError> + Send + 'static,
    ) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(operation);
        // The result is announced by the notifications.
        self.work(window, cx, work, move |this, _, _, _| {
            this.busy = None;
        });
        cx.notify();
    }

    /// Opens the form that makes the project a repository.
    fn open_init(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.init.is_some() {
            return;
        }
        let (service, id) = (self.service.clone(), self.id.clone());
        let dialog = cx.new(|cx| init::InitDialog::new(service, id, window, cx));
        let subscription = cx.subscribe(&dialog, |this: &mut Self, _, closed: &init::InitClosed, cx| {
            this.init = None;
            if closed.0 {
                Toasts::success(msg!("git-init-done"), ToastOptions::default(), cx);
                this.load(cx);
            }
            cx.notify();
        });
        self.init = Some((dialog, subscription));
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let m = k.modifiers;
        if k.key == "b" && m.shift && (m.control || m.platform) && !m.alt {
            self.show(Tab::Branches, window, cx);
            self.branches_focus(window, cx);
            cx.stop_propagation();
        }
    }
}

/// A toast with the result of an operation.
pub(crate) fn notify(result: Result<(), AppError>, done: Option<Msg>, cx: &mut App) {
    match result {
        Ok(()) => {
            if let Some(done) = done {
                Toasts::success(done, ToastOptions::default(), cx);
            }
        }
        Err(e) if e.code() == ErrorCode::Cancelled => {}
        Err(e) => {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
    }
}

/// A line of small faint text.
pub(crate) fn faint(text: impl Into<SharedString>, theme: &Theme) -> gpui::Div {
    div()
        .text_size(text_px(text::XS.size))
        .text_color(theme.palette.text_faint)
        .child(text.into())
}

fn banner(icon: IconName, message: SharedString, warning: bool, theme: &Theme) -> AnyElement {
    let color = if warning {
        theme.palette.warning
    } else {
        theme.palette.info
    };
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(6.0))
        .border_b_1()
        .border_color(theme.palette.border)
        .bg(color.alpha(0.08))
        .text_color(color)
        .text_size(text_px(text::XS.size))
        .child(Icon::new(icon).size(IconSize::Sm))
        .child(message)
        .into_any_element()
}

impl GitView {
    #[allow(clippy::too_many_lines, reason = "the line of the header")]
    fn header(&self, details: &Details, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let status = &details.status;
        let head = &status.head;
        let branch: Text = if head.detached {
            msg!("git-header-detached").into()
        } else if head.branch.is_empty() {
            msg!("git-header-noBranch").into()
        } else {
            Text::data(head.branch.clone())
        };
        let no_remote = details.remotes.is_empty();
        let published = !status.upstream.is_empty();
        let (ahead, behind) = status
            .ahead_behind
            .map_or((0, 0), |a| (i64::from(a.ahead), i64::from(a.behind)));
        let busy = self.busy;
        let sync = if published {
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_muted)
                .child(
                    div()
                        .id("git-ahead")
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .child(Icon::new(IconName::ArrowUp).size(IconSize::Xs))
                        .child(ahead.to_string())
                        .tooltip(nexora_widgets::tooltip::tooltip(
                            msg!("git-header-aheadTitle", count = ahead),
                            None,
                        )),
                )
                .child(
                    div()
                        .id("git-behind")
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .child(Icon::new(IconName::ArrowDown).size(IconSize::Xs))
                        .child(behind.to_string())
                        .tooltip(nexora_widgets::tooltip::tooltip(
                            msg!("git-header-behindTitle", count = behind),
                            None,
                        )),
                )
                .child(t(
                    &msg!("git-header-tracking", upstream = status.upstream.clone()),
                    cx,
                ))
                .into_any_element()
        } else if no_remote {
            faint(t(&msg!("git-header-noRemote"), cx), theme).into_any_element()
        } else {
            faint(t(&msg!("git-header-notPublished"), cx), theme).into_any_element()
        };
        let format = Format::of(cx);
        let now = nexora_widgets::data::now_millis();
        let mut when = match details.fetched_at {
            Some(at) => t(&msg!("git-header-fetchedAt", when = format.relative(at, now)), cx),
            None => t(&msg!("git-header-neverFetched"), cx),
        }
        .to_string();
        if let Some(last) = &details.last_commit {
            let at = last.author_time.saturating_mul(1000);
            when = format!(
                "{when} \u{b7} {} {}",
                t(
                    &msg!("git-header-lastCommit", author = last.author_name.clone()),
                    cx
                ),
                format.relative(at, now)
            );
        }
        let fetched = faint(SharedString::from(when), theme).into_any_element();
        let can_push = !head.detached && !head.unborn && !no_remote;
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(
                div()
                    .id("git-branch-switch")
                    .tooltip(nexora_widgets::tooltip::tooltip(
                        msg!("commands-git-switchBranch"),
                        crate::chrome::keys_of("git.switchBranch", cx).as_deref(),
                    ))
                    .child(
                        Button::new("git-branch", branch)
                            .icon(IconName::GitBranch)
                            .variant(ButtonVariant::Secondary)
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|this, _, window, cx| this.open_branch_picker(window, cx))),
                    ),
            )
            .child(sync)
            .child(div().flex_1())
            .when(!no_remote, |d| d.child(fetched))
            .child(
                Button::new("git-fetch", msg!("git-header-fetch"))
                    .icon(IconName::RefreshCw)
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .disabled(no_remote || (busy.is_some() && busy != Some("fetch")))
                    .loading(busy == Some("fetch"))
                    .on_click(cx.listener(|this, _, window, cx| this.fetch(window, cx))),
            )
            .child(
                Button::new("git-pull", msg!("git-header-pull"))
                    .icon(IconName::ArrowDown)
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .disabled(!published || (busy.is_some() && busy != Some("pull")))
                    .loading(busy == Some("pull"))
                    .on_click(cx.listener(|this, _, window, cx| this.pull(false, window, cx))),
            )
            .child(if published || !can_push {
                Button::new("git-push", msg!("git-header-push"))
                    .icon(IconName::ArrowUp)
                    .size(ButtonSize::Sm)
                    .variant(if ahead > 0 {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Ghost
                    })
                    .disabled(!can_push || !published || (busy.is_some() && busy != Some("push")))
                    .loading(busy == Some("push"))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.push(PushOptions::default(), window, cx)),
                    )
            } else {
                Button::new("git-publish", msg!("git-header-publish"))
                    .icon(IconName::Upload)
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Primary)
                    .disabled(busy.is_some())
                    .loading(busy == Some("push"))
                    .on_click(cx.listener(|this, _, window, cx| this.publish(window, cx)))
            })
            .child(
                IconButton::new(
                    "git-push-options",
                    IconName::MoreHorizontal,
                    msg!("git-header-pushOptions"),
                )
                // The menu opens where the tooltip would show: its name stays for screen readers.
                .no_tooltip()
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .disabled(!can_push || !published || busy.is_some())
                .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
                    let keyboard = event.is_keyboard();
                    let entries = vec![
                        MenuEntry::Item(MenuItem::new("tags", msg!("git-header-pushTags"))),
                        MenuEntry::Item(MenuItem::new("force", msg!("git-header-forcePush")).danger()),
                    ];
                    this.push_menu.update(cx, |m, cx| {
                        m.set_entries(entries, cx);
                        m.open_below(keyboard, window, cx);
                    });
                })),
            )
            .child(self.push_menu.clone())
            .into_any_element()
    }

    fn banners(details: &Details, theme: &Theme, cx: &App) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if details.size.is_large() {
            let size = Format::of(cx).bytes(details.size.git_bytes);
            let files = i64::try_from(details.size.tracked_files).unwrap_or(i64::MAX);
            out.push(banner(
                IconName::Info,
                t(&msg!("git-view-large", files = files, size = size), cx),
                false,
                theme,
            ));
        }
        if details.truncated {
            let count = i64::try_from(details.status.entries.len()).unwrap_or(i64::MAX);
            out.push(banner(
                IconName::Info,
                t(&msg!("git-view-truncated", count = count), cx),
                false,
                theme,
            ));
        }
        out
    }

    fn tabs(&self, details: &Details, cx: &mut Context<Self>) -> AnyElement {
        let count = i64::try_from(details.status.entries.len()).unwrap_or(i64::MAX);
        let items = Tab::ALL
            .iter()
            .map(|tab| {
                let label = match tab {
                    Tab::Changes => msg!("git-view-changes", count = count),
                    Tab::History => msg!("git-view-history"),
                    Tab::Branches => msg!("git-view-branches"),
                    Tab::Stashes
                    | Tab::PullRequests
                    | Tab::Issues
                    | Tab::Actions
                    | Tab::Discussions
                    | Tab::Wiki
                    | Tab::Releases
                    | Tab::Commits
                    | Tab::Code => {
                        msg!("git-view-stashes")
                    }
                    Tab::Tags => msg!("git-view-tags"),
                    Tab::Worktrees => msg!("git-view-worktrees"),
                };
                TabItem::new(tab.id(), label)
            })
            .collect();
        let this = cx.entity().downgrade();
        Tabs::new("git-tabs", msg!("git-view-sections"), items, self.tab.id())
            .on_select(move |value, window, cx| {
                let Some(tab) = Tab::ALL.into_iter().find(|t| t.id() == value.as_ref()) else {
                    return;
                };
                let _ = this.update(cx, |this, cx| this.show(tab, window, cx));
            })
            .into_any_element()
    }
}

impl Render for GitView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let root = div()
            .id("git-view")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .flex()
            .flex_col()
            .size_full()
            .min_h_0();
        if let Some(GitInfo {
            error: Some(code), ..
        }) = &self.info
        {
            let title =
                Msg::error(&AppError::new(*code).param("minimum", nexora_git::MIN_VERSION.to_string()));
            return root
                .items_center()
                .justify_center()
                .child(EmptyState::new(IconName::GitBranch, title).description(msg!("git-view-installGit")))
                .into_any_element();
        }
        let details = match &self.details {
            Loaded::Loading => {
                return root
                    .gap(px(8.0))
                    .p(px(16.0))
                    .child(Skeleton::new("git-skeleton-header", 40.0))
                    .child(Skeleton::new("git-skeleton-body", 160.0))
                    .into_any_element();
            }
            Loaded::Failed(e) if e.code() == ErrorCode::GitNotARepo || e.code() == ErrorCode::NotFound => {
                let init = Button::new("git-init-open", msg!("git-init-open"))
                    .icon(IconName::GitBranchPlus)
                    .variant(ButtonVariant::Primary)
                    .on_click(cx.listener(|this, _, window, cx| this.open_init(window, cx)));
                return root
                    .items_center()
                    .justify_center()
                    .child(
                        EmptyState::new(IconName::GitBranch, msg!("git-view-notARepo"))
                            .description(msg!("git-view-notARepoDescription"))
                            .action(init),
                    )
                    .when_some(self.init.as_ref().map(|(d, _)| d.clone()), ParentElement::child)
                    .into_any_element();
            }
            Loaded::Failed(e) => {
                return root
                    .child(
                        ErrorState::new("git-error", e).on_retry(cx.listener(|this, _, _, cx| this.load(cx))),
                    )
                    .into_any_element();
            }
            Loaded::Ready(d) => d.clone(),
        };
        let root = if self.desktop_layout {
            let body = self.render_desktop(&details, &theme, window, cx);
            root.children(Self::operation_banner(&details, &theme, cx))
                .children(Self::banners(&details, &theme, cx))
                .children(self.left_changes_banner(&details, &theme, cx))
                .child(div().flex().flex_col().flex_1().min_h_0().child(body))
        } else {
            let body = match self.tab {
                Tab::Changes => self.render_changes(&details, &theme, window, cx),
                Tab::History => self.render_history(&details, &theme, window, cx),
                Tab::Branches => self.render_branches(&details, &theme, window, cx),
                Tab::Tags => self.render_tags(&theme, window, cx),
                Tab::Worktrees => self.render_worktrees(&theme, cx),
                // The other tabs are those of the GitHub Desktop layout.
                _ => self.render_stashes(&theme, window, cx),
            };
            root.child(self.header(&details, &theme, cx))
                .children(Self::operation_banner(&details, &theme, cx))
                .children(Self::banners(&details, &theme, cx))
                .children(self.left_changes_banner(&details, &theme, cx))
                .child(
                    div()
                        .pt(px(4.0))
                        .font_weight(FontWeight::NORMAL)
                        .child(self.tabs(&details, cx)),
                )
                .child(div().flex().flex_col().flex_1().min_h_0().child(body))
        };
        root.when_some(self.confirm.clone(), ParentElement::child)
            .when_some(self.commit.identity.clone(), ParentElement::child)
            .when_some(self.branches.naming.clone(), ParentElement::child)
            .children(self.worktrees.adding.as_ref().map(|(d, _)| d.clone()))
            .children(self.history.explaining.as_ref().map(|(d, _)| d.clone()))
            .children(self.history.choosing.as_ref().map(|(d, _)| d.clone()))
            .when_some(self.picker.as_ref().map(|(p, _)| p.clone()), ParentElement::child)
            .when_some(self.desktop.compare.clone(), ParentElement::child)
            .when_some(self.desktop.merge.clone(), ParentElement::child)
            .when_some(self.desktop.rebase.clone(), ParentElement::child)
            .when_some(self.desktop.reset.clone(), ParentElement::child)
            .child(self.desktop.menu.clone())
            .into_any_element()
    }
}
