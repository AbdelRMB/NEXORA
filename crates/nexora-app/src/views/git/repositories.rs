//! Projects › Git: every repository with a working tree, its branch,
//! changes, sync and last commit; filters, and a fetch of the selection.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled,
    Subscription, WeakEntity, Window, div,
};
use nexora_core::Event;
use nexora_git::STATUS_CHANGED;
use nexora_i18n::msg;
use nexora_projects::{Project, Status};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::data::{
    Column, DataList, RelativeTime, RowActivated, SelectionChanged, SortKey, now_millis,
};
use nexora_widgets::feedback::{EmptyState, ErrorState, Spinner};
use nexora_widgets::input::SearchInput;
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconName, IconSize};

use super::Loaded;
use crate::git::GitService;
use crate::nav::{ProjectTab, Route};
use crate::projects::Projects;
use crate::shell::Shell;
use crate::startup::Services;
use crate::views::projects::RELOAD_ON;
use crate::views::projects::cells::{branch_cell, git_cell};

/// A filter of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepoFilter {
    /// Changes in the working tree or the index.
    Modified,
    /// Commits to push, or a branch never published.
    Unpushed,
    /// Commits to pull.
    Behind,
    /// Files in conflict.
    Conflicts,
    /// Detached `HEAD`.
    Detached,
}

impl RepoFilter {
    const ALL: [RepoFilter; 5] = [
        RepoFilter::Modified,
        RepoFilter::Unpushed,
        RepoFilter::Behind,
        RepoFilter::Conflicts,
        RepoFilter::Detached,
    ];

    const fn id(self) -> &'static str {
        match self {
            RepoFilter::Modified => "modified",
            RepoFilter::Unpushed => "unpushed",
            RepoFilter::Behind => "behind",
            RepoFilter::Conflicts => "conflicts",
            RepoFilter::Detached => "detached",
        }
    }

    fn label(self) -> nexora_i18n::Msg {
        match self {
            RepoFilter::Modified => msg!("git-all-filter-modified"),
            RepoFilter::Unpushed => msg!("git-all-filter-unpushed"),
            RepoFilter::Behind => msg!("git-all-filter-behind"),
            RepoFilter::Conflicts => msg!("git-all-filter-conflicts"),
            RepoFilter::Detached => msg!("git-all-filter-detached"),
        }
    }
}

/// The rows of the table: repositories with a working tree, present on
/// the disk.
#[must_use]
pub fn repositories(projects: Vec<Project>) -> Vec<Project> {
    projects.into_iter().filter(has_status).collect()
}

/// Whether `project` is a repository there now, with files of its own.
#[must_use]
pub fn has_status(project: &Project) -> bool {
    project.git.as_ref().is_some_and(|g| g.kind != "bare")
        && !matches!(project.status, Status::Missing | Status::VolumeUnavailable)
}

/// Keeps the repositories matching the text and every filter.
#[must_use]
pub fn filter_repositories<'a>(rows: &'a [Project], filters: &[RepoFilter], text: &str) -> Vec<&'a Project> {
    let needle = text.trim().to_lowercase();
    rows.iter()
        .filter(|p| {
            let Some(g) = &p.git else {
                return false;
            };
            if !needle.is_empty()
                && !p.title().to_lowercase().contains(&needle)
                && !p.path.to_lowercase().contains(&needle)
            {
                return false;
            }
            filters.iter().all(|f| match f {
                RepoFilter::Modified => g.staged + g.unstaged + g.untracked > 0,
                RepoFilter::Unpushed => g.ahead > 0 || (g.upstream.is_empty() && !g.unborn && !g.detached),
                RepoFilter::Behind => g.behind > 0,
                RepoFilter::Conflicts => g.conflicts > 0,
                RepoFilter::Detached => g.detached,
            })
        })
        .collect()
}

/// The status is asked for the repositories shown first, this many at
/// most.
const VISIBLE_REQUEST: usize = 200;

/// The table of every repository.
pub struct RepositoriesView {
    shell: WeakEntity<Shell>,
    projects: Projects,
    git: GitService,
    all: Loaded<Vec<Project>>,
    loading: bool,
    again: bool,
    filters: Vec<RepoFilter>,
    text: String,
    search: Entity<SearchInput>,
    list: Entity<DataList<Rc<Project>>>,
    selection: usize,
    fetching: bool,
    requested: Vec<String>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for RepositoriesView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RepositoriesView").finish_non_exhaustive()
    }
}

fn columns() -> Vec<Column<Rc<Project>>> {
    vec![
        Column::new(
            "name",
            msg!("git-all-columns-name"),
            240.0,
            |p: &Rc<Project>, _, cx| {
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(div().truncate().child(p.title().to_string()))
                    .child(
                        div()
                            .truncate()
                            .text_size(text_px(text::XS2.size))
                            .text_color(cx.global::<Theme>().palette.text_faint)
                            .child(p.path.clone()),
                    )
                    .into_any_element()
            },
        )
        .sort_by(|p| SortKey::from(p.title().to_lowercase())),
        Column::new(
            "branch",
            msg!("git-all-columns-branch"),
            160.0,
            |p: &Rc<Project>, _, cx| branch_cell(p, cx),
        )
        .sort_by(|p| SortKey::from(p.git.as_ref().map_or_else(String::new, |g| g.branch.clone()))),
        Column::new(
            "changes",
            msg!("git-all-columns-changes"),
            160.0,
            |p: &Rc<Project>, _, cx| git_cell(p, cx),
        )
        .sort_by(|p| SortKey::from(p.git.as_ref().map_or(0, |g| g.staged + g.unstaged + g.untracked))),
        Column::new(
            "sync",
            msg!("git-all-columns-sync"),
            110.0,
            |p: &Rc<Project>, _, cx| sync_cell(p, cx),
        )
        .sort_by(|p| SortKey::from(p.git.as_ref().map_or(0, |g| g.ahead + g.behind))),
        Column::new(
            "last",
            msg!("git-all-columns-lastCommit"),
            300.0,
            |p: &Rc<Project>, _, cx| {
                let Some(g) = p.git.as_ref().filter(|g| g.last_commit_at > 0) else {
                    return div().into_any_element();
                };
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(text_px(text::XS.size))
                    .child(div().min_w_0().truncate().child(g.last_commit_subject.clone()))
                    .child(
                        div()
                            .flex_none()
                            .text_color(cx.global::<Theme>().palette.text_faint)
                            .child(
                                RelativeTime::new(
                                    SharedString::from(format!("last-{}", p.id)),
                                    g.last_commit_at,
                                )
                                .now(now_millis()),
                            ),
                    )
                    .into_any_element()
            },
        )
        .sort_by(|p| SortKey::from(p.git.as_ref().map_or(0, |g| g.last_commit_at))),
    ]
}

fn sync_cell(p: &Project, cx: &mut gpui::App) -> AnyElement {
    let palette = &cx.global::<Theme>().palette;
    let Some(g) = &p.git else {
        return div().into_any_element();
    };
    if !g.has_ahead_behind {
        return div()
            .text_size(text_px(text::XS.size))
            .text_color(palette.text_faint)
            .child(t(&msg!("git-all-noUpstream"), cx))
            .into_any_element();
    }
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .text_size(text_px(text::XS.size))
        .text_color(palette.text_muted)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(2.0))
                .child(Icon::new(IconName::ArrowUp).size(IconSize::Xs))
                .child(g.ahead.to_string()),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(2.0))
                .child(Icon::new(IconName::ArrowDown).size(IconSize::Xs))
                .child(g.behind.to_string()),
        )
        .into_any_element()
}

impl RepositoriesView {
    /// The table.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "built by the router like the other views"
    )]
    pub fn new(
        shell: WeakEntity<Shell>,
        services: Arc<Services>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search =
            cx.new(|cx| SearchInput::new(msg!("git-all-search"), msg!("git-all-search"), window, cx));
        let list = cx.new(|cx| {
            DataList::new(
                msg!("git-all-label"),
                columns(),
                |p: &Rc<Project>| p.id.clone().into(),
                cx,
            )
            .row_name(|p: &Rc<Project>| p.title().to_string().into())
            .sorted_by("last", false)
            .row_height(44.0)
            .empty_text(msg!("git-all-noMatch"))
        });
        let subscriptions = vec![
            cx.subscribe(&search, |this: &mut Self, _, e: &Changed, cx| {
                this.text.clone_from(&e.0);
                this.refresh_rows(cx);
            }),
            cx.subscribe(&list, |this: &mut Self, _, e: &SelectionChanged, cx| {
                this.selection = e.0.len();
                cx.notify();
            }),
            cx.subscribe_in(
                &list,
                window,
                |this: &mut Self, _, e: &RowActivated, window, cx| {
                    let Ok(id) = uuid::Uuid::parse_str(&e.0) else {
                        return;
                    };
                    if let Some(shell) = this.shell.upgrade() {
                        shell.update(cx, |s, cx| {
                            s.navigate(Route::Project(id, ProjectTab::Git), window, cx);
                        });
                    }
                },
            ),
        ];
        observe_events(cx, RELOAD_ON, |this: &mut Self, _: &Event, cx| this.load(cx));
        observe_events(cx, &[STATUS_CHANGED], |this: &mut Self, _: &Event, cx| {
            this.load(cx);
        });
        let mut view = Self {
            shell,
            projects: services.projects.clone(),
            git: services.git.clone(),
            all: Loaded::Loading,
            loading: false,
            again: false,
            filters: Vec::new(),
            text: String::new(),
            search,
            list,
            selection: 0,
            fetching: false,
            requested: Vec::new(),
            _subscriptions: subscriptions,
        };
        view.load(cx);
        view
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            self.again = true;
            return;
        }
        self.loading = true;
        let projects = self.projects.clone();
        let task = cx.background_spawn(async move { projects.catalogue().map(repositories) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                this.all = match result {
                    Ok(all) => Loaded::Ready(all),
                    Err(e) => Loaded::Failed(e),
                };
                this.refresh_rows(cx);
                if std::mem::take(&mut this.again) {
                    this.load(cx);
                }
            });
        })
        .detach();
    }

    /// Shows the rows matching the filters, and asks for the status of the
    /// first ones.
    fn refresh_rows(&mut self, cx: &mut Context<Self>) {
        let rows: Vec<Rc<Project>> = match &self.all {
            Loaded::Ready(all) => filter_repositories(all, &self.filters, &self.text)
                .into_iter()
                .map(|p| Rc::new(p.clone()))
                .collect(),
            _ => Vec::new(),
        };
        let shown: Vec<String> = rows.iter().take(VISIBLE_REQUEST).map(|p| p.id.clone()).collect();
        if shown != self.requested && !shown.is_empty() {
            if let Err(e) = self.git.request_statuses(&shown) {
                tracing::debug!(error = %e, "statuses not requested");
            }
            self.requested = shown;
        }
        self.list.update(cx, |l, cx| l.set_rows(rows, cx));
        cx.notify();
    }

    fn toggle(&mut self, filter: RepoFilter, cx: &mut Context<Self>) {
        if let Some(i) = self.filters.iter().position(|f| *f == filter) {
            self.filters.remove(i);
        } else {
            self.filters.push(filter);
        }
        self.refresh_rows(cx);
    }

    fn fetch_selection(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .list
            .read(cx)
            .selection()
            .iter()
            .map(ToString::to_string)
            .collect();
        if ids.is_empty() || self.fetching {
            return;
        }
        self.fetching = true;
        let git = self.git.clone();
        let count = i64::try_from(ids.len()).unwrap_or(i64::MAX);
        let task = cx.background_spawn(async move { git.fetch_many(&ids) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.fetching = false;
                match result {
                    Ok(_) => {
                        Toasts::info(
                            msg!("git-all-fetchStarted", count = count),
                            ToastOptions::default(),
                            cx,
                        );
                    }
                    Err(e) => {
                        Toasts::error(nexora_i18n::Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for RepositoriesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = match &self.all {
            Loaded::Ready(all) => i64::try_from(all.len()).unwrap_or(i64::MAX),
            _ => 0,
        };
        let selection = i64::try_from(self.selection).unwrap_or(i64::MAX);
        let header = ViewHeader::new(IconName::FolderGit2, msg!("git-all-title"))
            .description(msg!("git-all-description", count = count));
        let filters = RepoFilter::ALL.into_iter().map(|f| {
            let on = self.filters.contains(&f);
            Button::new(
                SharedString::from(format!("git-all-filter-{}", f.id())),
                f.label(),
            )
            .size(ButtonSize::Sm)
            .variant(if on {
                ButtonVariant::Secondary
            } else {
                ButtonVariant::Ghost
            })
            .pressed(on)
            .on_click(cx.listener(move |this, _, _, cx| this.toggle(f, cx)))
        });
        let body: AnyElement = match &self.all {
            Loaded::Loading => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(Spinner::new())
                .into_any_element(),
            Loaded::Failed(e) => ErrorState::new("git-all-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.load(cx)))
                .into_any_element(),
            Loaded::Ready(all) if all.is_empty() => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(EmptyState::new(IconName::FolderGit2, msg!("git-all-none")))
                .into_any_element(),
            Loaded::Ready(_) => div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(self.list.clone())
                .into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(16.0))
                    .py(px(8.0))
                    .child(div().w(px(260.0)).child(self.search.clone()))
                    .child(
                        div()
                            .text_size(text_px(text::XS.size))
                            .text_color(cx.global::<Theme>().palette.text_muted)
                            .child(t(&msg!("git-all-filters"), cx)),
                    )
                    .children(filters)
                    .child(div().flex_1())
                    .child(
                        Button::new("git-all-fetch", msg!("git-all-fetchSelection", count = selection))
                            .icon(IconName::RefreshCw)
                            .size(ButtonSize::Sm)
                            .disabled(self.selection == 0)
                            .loading(self.fetching)
                            .on_click(cx.listener(|this, _, _, cx| this.fetch_selection(cx))),
                    ),
            )
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use nexora_projects::{GitSummary, Source, Workspace};

    use super::*;

    fn project(name: &str, git: Option<GitSummary>, status: Status) -> Project {
        Project {
            id: name.into(),
            name: name.into(),
            display_name: String::new(),
            path: format!("C:/code/{name}"),
            description: String::new(),
            primary_language: String::new(),
            language: String::new(),
            technologies: Vec::new(),
            tags: Vec::new(),
            source: Source::Discovered,
            status,
            favorite: false,
            is_git: git.is_some(),
            volume_id: String::new(),
            created_at: 0,
            last_opened_at: 0,
            last_modified_at: 0,
            submodules: 0,
            editor: String::new(),
            color: String::new(),
            icon: String::new(),
            parent_id: String::new(),
            workspace: Workspace::default(),
            git,
            remote: None,
        }
    }

    #[test]
    fn rows_and_filters_follow_the_go_version() {
        let git = |f: &dyn Fn(&mut GitSummary)| {
            let mut g = GitSummary {
                kind: "repository".into(),
                branch: "main".into(),
                upstream: "origin/main".into(),
                ..GitSummary::default()
            };
            f(&mut g);
            Some(g)
        };
        let all = repositories(vec![
            project("clean", git(&|_| {}), Status::Active),
            project("dirty", git(&|g| g.unstaged = 2), Status::Active),
            project("ahead", git(&|g| g.ahead = 1), Status::Active),
            project("unpublished", git(&|g| g.upstream.clear()), Status::Active),
            project("bare", git(&|g| g.kind = "bare".into()), Status::Active),
            project("gone", git(&|_| {}), Status::Missing),
            project("plain", None, Status::Active),
        ]);
        let names = |rows: Vec<&Project>| rows.into_iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        assert_eq!(all.len(), 4);
        assert_eq!(
            names(filter_repositories(&all, &[RepoFilter::Modified], "")),
            ["dirty"]
        );
        assert_eq!(
            names(filter_repositories(&all, &[RepoFilter::Unpushed], "")),
            ["ahead", "unpublished"]
        );
        assert_eq!(names(filter_repositories(&all, &[], "DIR")), ["dirty"]);
        assert_eq!(filter_repositories(&all, &[RepoFilter::Detached], "").len(), 0);
    }
}
