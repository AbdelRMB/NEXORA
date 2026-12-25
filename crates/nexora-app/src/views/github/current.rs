//! The current repository, laid out as GitHub Desktop: a toolbar with the
//! current repository, the current branch and the button that does what
//! the branch needs next (publish, pull, push or fetch origin), then the
//! changes and the history of the repository.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Entity, EventEmitter, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Pixels, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, canvas, div, point, prelude::FluentBuilder,
};
use nexora_core::{AppError, ErrorCode};
use nexora_discovery::events::PROJECTS_DISCOVERED;
use nexora_github::{ACCOUNT_CHANGED, Subjects};
use nexora_i18n::{Msg, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::feedback::{EmptyState, Spinner};
use nexora_widgets::menu::{Menu, MenuChosen};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconName, IconSize};

use super::actions::view::{RunChanged, RunView};
use super::actions::{RunList, RunSelected};
use super::admin::{AdminClosed, AdminDialog};
use super::code::page::{BrowseCommit, CodePage, Committed};
use super::code::{CodeOpened, CodeTree, NewFileRequested};
use super::commits::{CommitChosen, CommitList, CommitView, CompareAsked};
use super::discussions::{
    DiscussionChanged, DiscussionList, DiscussionSelected, DiscussionView, NewDiscussionRequested,
};
use super::insights::{InsightsClosed, InsightsDialog};
use super::issues::form::{IssueDialog, IssueFormClosed};
use super::issues::view::{IssueChanged, IssueView};
use super::issues::{IssueList, IssueSelected, NewIssueRequested, SortingRequested};
use super::new_pull::{NewPullClosed, NewPullDialog};
use super::pulls::{CheckoutPullRequested, NewPullRequested, PullChanged, PullList, PullSelected, PullView};
use super::releases::{NewReleaseRequested, ReleaseChanged, ReleaseList, ReleaseSelected, ReleaseView};
use super::repo_picker::{RepoPicked, RepoPicker};
use super::repo_settings::{RepoSettingsClosed, RepoSettingsDialog};
use super::repository::{CloseInfo, RepositoryInfo};
use super::sorting::{SortingClosed, SortingDialog};
use super::wiki::{NewWikiPage, WikiList, WikiRead, WikiSelected, WikiShown, WikiView};
use crate::git::{Details, GitService};
use crate::github::{GitHubService, REPOSITORIES_CHANGED, Repo};
use crate::projects::{CATALOGUE_CHANGED, Projects};
use crate::views::git::{GitView, SyncStep, Tab, next_step};

/// Height of the toolbar, as in GitHub Desktop.
const TOOLBAR_HEIGHT: f32 = 52.0;

/// Where a toolbar button was drawn, to open its drop-down under it.
pub(super) type Slot = Rc<Cell<Option<Bounds<Pixels>>>>;

/// The current repository of the GitHub section.
pub struct CurrentRepository {
    github: GitHubService,
    git: GitService,
    pub(super) projects: Projects,
    data: PathBuf,
    repos: Vec<Repo>,
    pub(super) project: Option<String>,
    pub(super) view: Option<Entity<GitView>>,
    list: Option<Entity<PullList>>,
    issues: Option<Entity<IssueList>>,
    releases: Option<Entity<ReleaseList>>,
    info: Option<(Entity<RepositoryInfo>, Subscription)>,
    pub(super) menu: Entity<Menu>,
    pub(super) repo_menu_slot: Slot,
    pub(super) branch_menu_slot: Slot,
    _menu: Subscription,
    repo_picker: Option<(Entity<RepoPicker>, Subscription)>,
    repo_slot: Slot,
    branch_slot: Slot,
    observe: Option<Subscription>,
    pulls: Vec<Subscription>,
    /// The code of the repositories where a file is being written, and of the
    /// one shown: what was typed is found again.
    codes: HashMap<String, (Entity<CodeTree>, Entity<CodePage>)>,
    new_pull: Option<(Entity<NewPullDialog>, Subscription)>,
    new_issue: Option<(Entity<IssueDialog>, Subscription)>,
    /// The labels and milestones.
    sorting: Option<(Entity<SortingDialog>, Subscription)>,
    settings: Option<(Entity<RepoSettingsDialog>, Subscription)>,
    /// The administration on GitHub.
    admin: Option<(Entity<AdminDialog>, Subscription)>,
    /// Its security, statistics and packages.
    insights: Option<(Entity<InsightsDialog>, Subscription)>,
    drafting: bool,
    /// The window it is in, to show a repository found later.
    window: gpui::AnyWindowHandle,
}

impl std::fmt::Debug for CurrentRepository {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CurrentRepository")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

/// Open the terminals of a project.
#[derive(Clone, Debug)]
pub struct OpenTerminal(pub String);

impl EventEmitter<OpenTerminal> for CurrentRepository {}

/// Every repository of this computer: the ones linked to GitHub, then the
/// others (without owner), which can be published.
fn all_repositories(github: &GitHubService, projects: &Projects) -> Result<Vec<Repo>, AppError> {
    let mut repos = github.repositories()?.items;
    let linked: HashSet<String> = repos.iter().map(|r| r.project_id.clone()).collect();
    repos.extend(
        projects
            .catalogue()?
            .into_iter()
            .filter(|p| p.is_git && p.status == nexora_projects::Status::Active && !linked.contains(&p.id))
            .map(|p| Repo {
                project_id: p.id,
                title: if p.display_name.is_empty() {
                    p.name
                } else {
                    p.display_name
                },
                path: p.path,
                ..Repo::default()
            }),
    );
    Ok(repos)
}

/// The file that remembers the repository shown last.
fn last_file(data: &Path) -> PathBuf {
    data.join("github-repository")
}

/// The repository shown last, if any.
fn last_shown(data: &Path) -> Option<String> {
    let id = std::fs::read_to_string(last_file(data)).ok()?;
    uuid::Uuid::parse_str(id.trim()).ok().map(|id| id.to_string())
}

impl CurrentRepository {
    /// The view; the repository shown last (else the one of the last commit)
    /// is shown once they are read.
    pub fn new(
        github: GitHubService,
        git: GitService,
        projects: Projects,
        data: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let menu = cx.new(|cx| Menu::new(msg!("github-menu-label"), Vec::new(), cx));
        let chosen = cx.subscribe_in(
            &menu,
            window,
            |this: &mut Self, _, chosen: &MenuChosen, window, cx| {
                this.run_menu(chosen.0.as_ref(), window, cx);
            },
        );
        let mut this = Self {
            github,
            git,
            projects,
            list: None,
            issues: None,
            releases: None,
            info: None,
            menu,
            repo_menu_slot: Rc::new(Cell::new(None)),
            branch_menu_slot: Rc::new(Cell::new(None)),
            _menu: chosen,
            data,
            repos: Vec::new(),
            project: None,
            view: None,
            repo_picker: None,
            repo_slot: Rc::new(Cell::new(None)),
            branch_slot: Rc::new(Cell::new(None)),
            observe: None,
            pulls: Vec::new(),
            codes: HashMap::new(),
            new_pull: None,
            new_issue: None,
            sorting: None,
            settings: None,
            admin: None,
            insights: None,
            drafting: false,
            window: window.window_handle(),
        };
        this.load(window, cx);
        observe_events(
            cx,
            &[
                ACCOUNT_CHANGED,
                REPOSITORIES_CHANGED,
                CATALOGUE_CHANGED,
                PROJECTS_DISCOVERED,
            ],
            |this: &mut Self, _, cx| this.reload(cx),
        );
        this
    }

    /// Reads the repositories again: what GitHub says of them changes with
    /// the account. The first repository found by the search of the computer
    /// is shown.
    fn reload(&mut self, cx: &mut Context<Self>) {
        let (github, projects, data) = (self.github.clone(), self.projects.clone(), self.data.clone());
        let handle = self.window;
        let task = cx.background_spawn(async move {
            let repos = all_repositories(&github, &projects)?;
            Ok::<_, AppError>((repos, last_shown(&data)))
        });
        cx.spawn(async move |this, cx| {
            if let Ok((repos, last)) = task.await {
                let _ = handle.update(cx, |_, window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.repos = repos;
                        this.show_first(last.as_ref(), window, cx);
                    });
                });
                let _ = this.update(cx, |this, cx| {
                    let page = this.web_page();
                    if let Some(view) = &this.view {
                        view.update(cx, |v, _| v.with_web_page(page));
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (github, projects, data) = (self.github.clone(), self.projects.clone(), self.data.clone());
        let task = cx.background_spawn(async move {
            let repos = all_repositories(&github, &projects)?;
            Ok::<_, AppError>((repos, last_shown(&data)))
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok((repos, last)) = task.await else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.repos = repos;
                this.show_first(last.as_ref(), window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows the last repository seen, else the one with the latest commit,
    /// when none is shown yet.
    fn show_first(&mut self, last: Option<&String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.project.is_some() {
            return;
        }
        let first = self
            .repos
            .iter()
            .max_by_key(|r| (Some(&r.project_id) == last, r.last_commit_at))
            .map(|r| r.project_id.clone());
        if let Some(first) = first {
            self.show(first, window, cx);
        }
    }

    /// Shows a project's repository.
    pub fn show(&mut self, project: String, window: &mut Window, cx: &mut Context<Self>) {
        self.info = None;
        cx.notify();
        if self.project.as_deref() == Some(project.as_str()) {
            return;
        }
        let (file, id) = (last_file(&self.data), project.clone());
        cx.background_spawn(async move {
            if let Err(e) = std::fs::write(file, id) {
                tracing::debug!(error = %e, "repository shown not remembered");
            }
        })
        .detach();
        let (git, github, data, id) = (
            self.git.clone(),
            self.github.clone(),
            self.data.clone(),
            project.clone(),
        );
        let list = cx.new(|cx| PullList::new(github.clone(), id.clone(), window, cx));
        let detail = cx.new(|cx| PullView::new(github.clone(), id.clone(), window, cx));
        self.pulls = vec![
            cx.subscribe(&list, {
                let detail = detail.clone();
                move |_, _, picked: &PullSelected, cx| {
                    detail.update(cx, |d, cx| d.show(picked.number, picked.known.clone(), cx));
                }
            }),
            cx.subscribe_in(&list, window, |this, list, _: &NewPullRequested, window, cx| {
                this.open_new_pull(list.clone(), window, cx);
            }),
        ];
        self.list = Some(list.clone());
        self.pulls.push(cx.subscribe(&detail, {
            let list = list.clone();
            move |_, _, _: &PullChanged, cx| list.update(cx, |l, cx| l.load(true, cx))
        }));
        self.pulls.push(cx.subscribe_in(
            &detail,
            window,
            |this, _, e: &CheckoutPullRequested, window, cx| {
                if let Some(view) = &this.view {
                    view.update(cx, |v, cx| v.checkout_pull(e.0.clone(), window, cx));
                }
            },
        ));
        let (issues, issue) = self.issue_views(&id, window, cx);
        let (runs, run) = self.action_views(&id, window, cx);
        let (releases, release) = self.release_views(&id, window, cx);
        let (discussions, discussion) = self.discussion_views(&id, window, cx);
        let (wiki, wiki_page) = self.wiki_views(&id, window, cx);
        let (code, page) = self.code_views(&id, window, cx);
        let commit_list = cx.new(|cx| CommitList::new(github.clone(), id.clone(), cx));
        self.project = Some(project);
        // A repository just cloned or created is not in the list yet.
        if self.current_repo().is_none() {
            self.reload(cx);
        }
        let web_page = self.web_page();
        let commit = self.commit_view(&commit_list, web_page.clone(), cx);
        let view = cx.new(|cx| {
            let mut view = GitView::new(id, git, &data, window, cx);
            view.with_github(github, cx);
            view.use_desktop_layout(cx);
            view.with_web_page(web_page);
            view.with_pull_requests(list.clone().into(), detail.into(), cx);
            view.with_issues(issues.into(), issue.into(), cx);
            view.with_actions(runs.into(), run.into(), cx);
            view.with_releases(releases.into(), release.into(), cx);
            view.with_discussions(discussions.into(), discussion.into(), cx);
            view.with_wiki(wiki.into(), wiki_page.into(), cx);
            view.with_code(code.into(), page.into(), cx);
            view.with_commits(commit_list.into(), commit.into(), cx);
            view
        });
        // The toolbar follows the status and the operations of the view.
        self.observe = Some(cx.observe(&view, |_, _, cx| cx.notify()));
        self.view = Some(view);
        cx.notify();
    }

    /// The list and the detail of the issues of `project`.
    fn issue_views(
        &mut self,
        project: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<IssueList>, Entity<IssueView>) {
        let (github, id) = (self.github.clone(), project.to_string());
        let list = cx.new(|cx| IssueList::new(github.clone(), id.clone(), window, cx));
        let detail = cx.new(|cx| IssueView::new(github, id, window, cx));
        self.pulls.push(cx.subscribe_in(&list, window, {
            let detail = detail.clone();
            move |_, _, picked: &IssueSelected, window, cx| {
                detail.update(cx, |d, cx| {
                    d.show(picked.number, picked.known.clone(), window, cx);
                });
            }
        }));
        self.pulls.push(
            cx.subscribe_in(&list, window, |this, _, _: &NewIssueRequested, window, cx| {
                this.open_new_issue(window, cx);
            }),
        );
        self.pulls.push(
            cx.subscribe_in(&list, window, |this, _, _: &SortingRequested, window, cx| {
                this.open_sorting(window, cx);
            }),
        );
        self.pulls.push(cx.subscribe(&detail, {
            let list = list.clone();
            move |_, _, _: &IssueChanged, cx| list.update(cx, |l, cx| l.load(true, cx))
        }));
        self.issues = Some(list.clone());
        (list, detail)
    }

    /// The list and the detail of the workflow runs of `project`.
    fn action_views(
        &mut self,
        project: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<RunList>, Entity<RunView>) {
        let (github, id) = (self.github.clone(), project.to_string());
        let list = cx.new(|cx| RunList::new(github.clone(), id.clone(), window, cx));
        let detail = cx.new(|cx| RunView::new(github, id, window, cx));
        self.pulls.push(cx.subscribe(&list, {
            let detail = detail.clone();
            move |_, _, picked: &RunSelected, cx| detail.update(cx, |d, cx| d.show(picked.0.clone(), cx))
        }));
        self.pulls.push(cx.subscribe(&detail, {
            let list = list.clone();
            move |_, _, _: &RunChanged, cx| list.update(cx, |l, cx| l.load(true, cx))
        }));
        (list, detail)
    }

    /// What is chosen in `list`: a commit, or a comparison.
    fn commit_view(
        &mut self,
        list: &Entity<CommitList>,
        page: Option<String>,
        cx: &mut Context<Self>,
    ) -> Entity<CommitView> {
        let project = self.project.clone().unwrap_or_default();
        let detail = cx.new(|cx| CommitView::new(self.github.clone(), project, page, cx));
        self.pulls.push(cx.subscribe(list, {
            let detail = detail.clone();
            move |_, _, chosen: &CommitChosen, cx| detail.update(cx, |d, cx| d.show(chosen.0.clone(), cx))
        }));
        self.pulls.push(cx.subscribe(list, {
            let detail = detail.clone();
            move |_, _, asked: &CompareAsked, cx| {
                detail.update(cx, |d, cx| d.compare(&asked.refs, &asked.branch, cx));
            }
        }));
        detail
    }

    /// The list and the detail of the releases of `project`.
    fn release_views(
        &mut self,
        project: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<ReleaseList>, Entity<ReleaseView>) {
        let (github, id) = (self.github.clone(), project.to_string());
        let list = cx.new(|cx| ReleaseList::new(github.clone(), id.clone(), cx));
        let detail = cx.new(|cx| ReleaseView::new(github, id, cx));
        self.pulls.push(cx.subscribe(&list, {
            let detail = detail.clone();
            move |_, _, picked: &ReleaseSelected, cx| detail.update(cx, |d, cx| d.show(picked.0.clone(), cx))
        }));
        self.pulls.push(cx.subscribe_in(&list, window, {
            let detail = detail.clone();
            move |_, _, _: &NewReleaseRequested, window, cx| detail.update(cx, |d, cx| d.open_new(window, cx))
        }));
        self.pulls.push(cx.subscribe(&detail, {
            let list = list.clone();
            move |_, _, _: &ReleaseChanged, cx| list.update(cx, |l, cx| l.load(true, cx))
        }));
        self.releases = Some(list.clone());
        (list, detail)
    }

    /// The list and the detail of the discussions of `project`.
    fn discussion_views(
        &mut self,
        project: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<DiscussionList>, Entity<DiscussionView>) {
        let (github, id) = (self.github.clone(), project.to_string());
        let list = cx.new(|cx| DiscussionList::new(github.clone(), id.clone(), cx));
        let detail = cx.new(|cx| DiscussionView::new(github, id, window, cx));
        self.pulls.push(cx.subscribe(&list, {
            let detail = detail.clone();
            move |_, _, picked: &DiscussionSelected, cx| detail.update(cx, |d, cx| d.show(picked.0, cx))
        }));
        self.pulls.push(cx.subscribe_in(&list, window, {
            let detail = detail.clone();
            move |_, _, asked: &NewDiscussionRequested, window, cx| {
                detail.update(cx, |d, cx| d.write(asked.0.clone(), window, cx));
            }
        }));
        self.pulls.push(cx.subscribe(&detail, {
            let list = list.clone();
            move |_, _, e: &DiscussionChanged, cx| list.update(cx, |l, cx| l.changed(e.0, cx))
        }));
        (list, detail)
    }

    /// The pages of the wiki of `project`, and the one chosen.
    fn wiki_views(
        &mut self,
        project: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<WikiList>, Entity<WikiView>) {
        let (github, id) = (self.github.clone(), project.to_string());
        let list = cx.new(|cx| WikiList::new(github.clone(), id.clone(), window, cx));
        let page = cx.new(|cx| WikiView::new(github, id, window, cx));
        self.pulls.push(cx.subscribe(&list, {
            let page = page.clone();
            move |_, _, e: &WikiRead, cx| page.update(cx, |p, cx| p.read(e.0.clone(), e.1.clone(), cx))
        }));
        self.pulls.push(cx.subscribe_in(&list, window, {
            let page = page.clone();
            move |_, _, picked: &WikiSelected, window, cx| {
                page.update(cx, |p, cx| p.show(picked.0.clone(), window, cx));
            }
        }));
        self.pulls.push(cx.subscribe_in(&list, window, {
            let page = page.clone();
            move |_, _, _: &NewWikiPage, window, cx| page.update(cx, |p, cx| p.write(window, cx))
        }));
        self.pulls.push(cx.subscribe(&page, {
            let list = list.clone();
            move |_, _, e: &WikiShown, cx| list.update(cx, |l, cx| l.follow(e, cx))
        }));
        (list, page)
    }

    /// The files of `project` on GitHub, and what is chosen there.
    fn code_views(
        &mut self,
        project: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<CodeTree>, Entity<CodePage>) {
        let (github, id) = (self.github.clone(), project.to_string());
        self.codes.retain(|_, (_, page)| page.read(cx).is_changed(cx));
        let (tree, page) = self.codes.get(&id).cloned().unwrap_or_else(|| {
            let tree = cx.new(|cx| CodeTree::new(github.clone(), id.clone(), window, cx));
            (tree, cx.new(|cx| CodePage::new(github, id.clone(), cx)))
        });
        self.codes.insert(id, (tree.clone(), page.clone()));
        self.pulls.push(cx.subscribe_in(&tree, window, {
            let page = page.clone();
            move |_, _, e: &NewFileRequested, window, cx| {
                page.update(cx, |p, cx| p.create(e.0.clone(), window, cx));
            }
        }));
        self.pulls.push(cx.subscribe(&page, {
            let tree = tree.clone();
            move |this, _, e: &Committed, cx| {
                tree.update(cx, |t, cx| {
                    t.show_commit(&e.branch, e.sha.clone(), e.path.clone(), cx);
                });
                if e.pull
                    && let Some(list) = &this.list
                {
                    list.update(cx, |l, cx| l.load(true, cx));
                }
            }
        }));
        self.pulls.push(cx.subscribe(&tree, {
            let page = page.clone();
            move |_, _, opened: &CodeOpened, cx| page.update(cx, |p, cx| p.show(opened.clone(), cx))
        }));
        self.pulls.push(cx.subscribe(&page, {
            let tree = tree.clone();
            move |_, _, e: &BrowseCommit, cx| tree.update(cx, |t, cx| t.browse_commit(e.0.clone(), cx))
        }));
        (tree, page)
    }

    /// Shows the workflow runs of `project`.
    pub fn show_actions(&mut self, project: String, window: &mut Window, cx: &mut Context<Self>) {
        self.show(project, window, cx);
        if let Some(view) = &self.view {
            view.update(cx, |v, cx| v.show(Tab::Actions, window, cx));
        }
    }

    /// Shows what a notification is about in the repository of `project`.
    pub fn show_subject(
        &mut self,
        project: String,
        subject: &Subjects,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show(project, window, cx);
        let tab = match subject {
            Subjects::Pull(number) => {
                if let Some(list) = &self.list {
                    list.update(cx, |l, cx| l.select(*number, cx));
                }
                Tab::PullRequests
            }
            Subjects::Issue(number) => {
                if let Some(list) = &self.issues {
                    list.update(cx, |l, cx| l.select(*number, cx));
                }
                Tab::Issues
            }
            Subjects::Release(id) => {
                if let Some(list) = &self.releases {
                    list.update(cx, |l, cx| l.open(*id, cx));
                }
                Tab::Releases
            }
            Subjects::Runs => Tab::Actions,
            Subjects::Discussions => Tab::Discussions,
            Subjects::Commit(_) | Subjects::Repository => return,
        };
        if let Some(view) = &self.view {
            view.update(cx, |v, cx| v.show(tab, window, cx));
        }
    }

    /// Opens the labels and milestones of the repository.
    fn open_sorting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(project), Some(list)) = (self.project.clone(), self.issues.clone()) else {
            return;
        };
        if self.sorting.is_some() {
            return;
        }
        let github = self.github.clone();
        let dialog = cx.new(|cx| SortingDialog::new(github, project, window, cx));
        let done = cx.subscribe(&dialog, move |this: &mut Self, _, closed: &SortingClosed, cx| {
            this.sorting = None;
            if closed.0 {
                list.update(cx, |l, cx| l.load(true, cx));
            }
            cx.notify();
        });
        self.sorting = Some((dialog, done));
        cx.notify();
    }

    /// Reads the templates of the repository, then opens the form of a new
    /// issue.
    pub(super) fn open_new_issue(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(project), Some(list)) = (self.project.clone(), self.issues.clone()) else {
            return;
        };
        if self.drafting || self.new_issue.is_some() {
            return;
        }
        self.drafting = true;
        let (github, id) = (self.github.clone(), project.clone());
        let task = cx.background_spawn(async move { github.issue_draft(&id) });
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
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                        return;
                    }
                };
                let github = this.github.clone();
                let dialog = cx.new(|cx| IssueDialog::create(github, project, draft, window, cx));
                let done = cx.subscribe_in(
                    &dialog,
                    window,
                    move |this: &mut Self, _, closed: &IssueFormClosed, window, cx| {
                        this.new_issue = None;
                        if let Some(issue) = closed.0.clone() {
                            let done = msg!("github-newIssue-created", number = issue.number.to_string());
                            Toasts::success(done, ToastOptions::default(), cx);
                            list.update(cx, |l, cx| l.show_created(issue, cx));
                            // Opened from the menu, over another tab.
                            this.show_details(false, window, cx);
                            if let Some(view) = &this.view {
                                view.update(cx, |v, cx| v.show(Tab::Issues, window, cx));
                            }
                        }
                        cx.notify();
                    },
                );
                this.new_issue = Some((dialog, done));
                cx.notify();
            });
        })
        .detach();
    }

    /// The repository shown.
    pub(super) fn current_repo(&self) -> Option<&Repo> {
        self.repos
            .iter()
            .find(|r| Some(&r.project_id) == self.project.as_ref())
    }

    /// Its page on GitHub.
    fn web_page(&self) -> Option<String> {
        self.current_repo()
            .filter(|r| !r.owner.is_empty())
            .map(super::menus::page_of)
    }

    /// What its view read last.
    pub(super) fn details_shown(&self, cx: &App) -> Option<Rc<Details>> {
        self.view.as_ref().and_then(|v| v.read(cx).current_details())
    }

    /// Shows the details of the repository in place of its changes, or
    /// goes back to them.
    pub(super) fn show_details(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.info = None;
        if shown && let Some(project) = self.project.clone() {
            let github = self.github.clone();
            let title = self.current_repo().map_or_else(String::new, |r| r.title.clone());
            let info = cx.new(|cx| RepositoryInfo::new(github, project, title, cx));
            let closed = cx.subscribe_in(&info, window, |this, _, _: &CloseInfo, window, cx| {
                this.show_details(false, window, cx);
            });
            self.info = Some((info, closed));
        }
        cx.notify();
    }

    /// A pull request from the Branch menu.
    pub(super) fn new_pull_from_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(list) = self.list.clone() {
            self.open_new_pull(list, window, cx);
        }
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

    /// Opens the administration of the repository shown, on GitHub.
    pub(super) fn open_admin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone().filter(|_| self.admin.is_none()) else {
            return;
        };
        let github = self.github.clone();
        let dialog = cx.new(|cx| AdminDialog::new(github, project, window, cx));
        let done = cx.subscribe(&dialog, |this: &mut Self, _, _: &AdminClosed, cx| {
            this.admin = None;
            cx.notify();
        });
        self.admin = Some((dialog, done));
        cx.notify();
    }

    /// Opens the security, the statistics and the packages of the repository
    /// shown.
    pub(super) fn open_insights(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone().filter(|_| self.insights.is_none()) else {
            return;
        };
        let github = self.github.clone();
        let dialog = cx.new(|cx| InsightsDialog::new(github, project, window, cx));
        let done = cx.subscribe(&dialog, |this: &mut Self, _, _: &InsightsClosed, cx| {
            this.insights = None;
            cx.notify();
        });
        self.insights = Some((dialog, done));
        cx.notify();
    }

    /// Opens the settings of the repository shown.
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        if self.settings.is_some() {
            return;
        }
        let (git, github) = (self.git.clone(), self.github.clone());
        let dialog = cx.new(|cx| RepoSettingsDialog::new(git, github, project, window, cx));
        let done = cx.subscribe(&dialog, |this: &mut Self, _, closed: &RepoSettingsClosed, cx| {
            this.settings = None;
            if closed.0 {
                Toasts::success(msg!("github-repoSettings-saved"), ToastOptions::default(), cx);
            }
            cx.notify();
        });
        self.settings = Some((dialog, done));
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

    pub(super) fn run(&self, step: SyncStep, window: &mut Window, cx: &mut Context<Self>) {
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
        if details.is_some_and(|d| d.remotes.is_empty()) {
            // Only on this computer: the details offer to publish it.
            return toolbar_block(
                "github-toolbar-sync",
                Icon::new(IconName::Upload)
                    .size(IconSize::Md)
                    .color(theme.palette.text_muted)
                    .into_any_element(),
                t(&msg!("github-toolbar-publishRepository"), cx),
                t(&msg!("github-toolbar-publishRepositoryHint"), cx),
                &theme,
            )
            .w(px(240.0))
            .flex_shrink_1()
            .min_w(px(160.0))
            .cursor_pointer()
            .hover(|s| s.bg(theme.palette.surface_hover))
            .on_click(cx.listener(|this, _, window, cx| this.show_details(true, window, cx)))
            .into_any_element();
        }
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
        .w(px(240.0))
        .flex_shrink_1()
        .min_w(px(160.0))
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
pub(super) fn anchor(slot: &Slot) -> gpui::Point<Pixels> {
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
    // A narrow window shrinks the blocks before the menus at the end.
    .flex_shrink_1()
    .min_w(px(160.0))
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

impl CurrentRepository {
    /// The Repository and Branch menus, at the right of the toolbar.
    fn menu_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let button = |branch: bool, id: &'static str, label: Msg, slot: &Slot, cx: &mut Context<Self>| {
            let slot = slot.clone();
            div()
                .relative()
                .child(
                    Button::new(id, label)
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(move |this, _, window, cx| this.open_menu(branch, window, cx))),
                )
                .child(
                    canvas(move |bounds, _, _| slot.set(Some(bounds)), |_, (), _, _| {})
                        .absolute()
                        .size_full(),
                )
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .px(px(12.0))
            .child(button(
                false,
                "github-menu-repository",
                msg!("github-menu-repository"),
                &self.repo_menu_slot,
                cx,
            ))
            .child(button(
                true,
                "github-menu-branch",
                msg!("github-menu-branch"),
                &self.branch_menu_slot,
                cx,
            ))
            .child(self.menu.clone())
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
        let (details, running) = {
            let v = view.read(cx);
            (v.current_details(), v.running())
        };
        let repo_name = self.current_repo().map_or_else(String::new, |r| {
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
            .child(div().flex_1())
            .child(self.menu_buttons(cx));
        let body: AnyElement = match &self.info {
            Some((info, _)) => info.clone().into_any_element(),
            None => view.into_any_element(),
        };
        root.child(toolbar)
            .child(div().flex().flex_col().flex_1().min_h_0().child(body))
            .when_some(
                self.repo_picker.as_ref().map(|(p, _)| p.clone()),
                ParentElement::child,
            )
            .when_some(
                self.new_pull.as_ref().map(|(d, _)| d.clone()),
                ParentElement::child,
            )
            .when_some(
                self.new_issue.as_ref().map(|(d, _)| d.clone()),
                ParentElement::child,
            )
            .when_some(
                self.sorting.as_ref().map(|(d, _)| d.clone()),
                ParentElement::child,
            )
            .when_some(
                self.settings.as_ref().map(|(d, _)| d.clone()),
                ParentElement::child,
            )
            .when_some(self.admin.as_ref().map(|(d, _)| d.clone()), ParentElement::child)
            .when_some(
                self.insights.as_ref().map(|(d, _)| d.clone()),
                ParentElement::child,
            )
            .into_any_element()
    }
}
