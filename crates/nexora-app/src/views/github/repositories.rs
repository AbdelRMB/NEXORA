//! GitHub › Repositories: every local repository linked to GitHub, on
//! every drive, with what GitHub says of it; search, filter, grouping,
//! row menu, fetch of the selection.

use std::rc::Rc;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Pixels, Point, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_git::{PushOptions, STATUS_CHANGED};
use nexora_github::{ACCOUNT_CHANGED, CONNECTION_CHANGED};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::data::{
    Column, DataList, GroupFn, RelativeTime, RowActivated, RowMenu, SelectionChanged, SortKey, now_millis,
};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome};
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, StatusText, Tone};
use nexora_widgets::input::SearchInput;
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use super::badges;
use super::connect::{ConnectClosed, ConnectDialog};
use crate::git::GitService;
use crate::github::{GitHubService, Level, REPOSITORIES_CHANGED, Repo, Repositories, SyncState};
use crate::projects::{CATALOGUE_CHANGED, Projects};
use crate::views::projects::actions::{announce_move, move_confirmation};
use crate::views::projects::catalog::short_path;
use crate::views::projects::menus::{move_entry, outside};

/// A filter of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepoFilter {
    /// Every repository.
    All,
    /// Verified and synced.
    Synced,
    /// Commits to push.
    Ahead,
    /// Commits to pull, or changed on GitHub since the last fetch.
    Behind,
    /// Both.
    Diverged,
    /// Local changes.
    Changes,
    /// Private or internal on GitHub.
    Private,
    /// Public.
    Public,
    /// Unavailable on GitHub.
    Unavailable,
    /// Cloned more than once on this computer.
    Clones,
    /// Archived on GitHub.
    Archived,
    /// Forks.
    Forks,
}

impl RepoFilter {
    /// Every filter, in order.
    pub const ALL: [RepoFilter; 12] = [
        RepoFilter::All,
        RepoFilter::Synced,
        RepoFilter::Ahead,
        RepoFilter::Behind,
        RepoFilter::Diverged,
        RepoFilter::Changes,
        RepoFilter::Private,
        RepoFilter::Public,
        RepoFilter::Unavailable,
        RepoFilter::Clones,
        RepoFilter::Archived,
        RepoFilter::Forks,
    ];

    /// Stable identifier (also the end of its translation key).
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            RepoFilter::All => "all",
            RepoFilter::Synced => "synced",
            RepoFilter::Ahead => "ahead",
            RepoFilter::Behind => "behind",
            RepoFilter::Diverged => "diverged",
            RepoFilter::Changes => "changes",
            RepoFilter::Private => "private",
            RepoFilter::Public => "public",
            RepoFilter::Unavailable => "unavailable",
            RepoFilter::Clones => "clones",
            RepoFilter::Archived => "archived",
            RepoFilter::Forks => "forks",
        }
    }

    fn matches(self, r: &Repo) -> bool {
        match self {
            RepoFilter::All => true,
            RepoFilter::Synced => r.sync == SyncState::Synced,
            RepoFilter::Ahead => r.ahead > 0,
            RepoFilter::Behind => r.behind > 0 || r.sync == SyncState::RemoteChangedSinceFetch,
            RepoFilter::Diverged => r.sync == SyncState::Diverged,
            RepoFilter::Changes => r.changes > 0,
            RepoFilter::Private => r.visibility == "private" || r.visibility == "internal",
            RepoFilter::Public => r.visibility == "public",
            RepoFilter::Unavailable => r.level == Level::Unavailable,
            RepoFilter::Clones => r.clones > 1,
            RepoFilter::Archived => r.archived,
            RepoFilter::Forks => r.fork,
        }
    }
}

/// How the rows are grouped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// No grouping.
    None,
    /// By owner on GitHub.
    Owner,
    /// By drive.
    Disk,
}

/// The repositories of a filter that match the text (name, title, path,
/// description).
#[must_use]
pub fn filter_repos<'a>(items: &'a [Repo], filter: RepoFilter, text: &str) -> Vec<&'a Repo> {
    let needle = text.trim().to_lowercase();
    items
        .iter()
        .filter(|r| {
            needle.is_empty()
                || [&r.title, &r.full_name, &r.path, &r.description]
                    .iter()
                    .any(|v| v.to_lowercase().contains(&needle))
        })
        .filter(|r| filter.matches(r))
        .collect()
}

/// The drive of a path (`C:`), or its first folder.
fn disk_of(path: &str) -> SharedString {
    let path = path.replace('\\', "/");
    match path.find(':') {
        Some(i) if i <= 2 => path[..=i].to_uppercase().into(),
        _ => path
            .split('/')
            .find(|s| !s.is_empty())
            .unwrap_or_default()
            .to_string()
            .into(),
    }
}

/// A repository was chosen: open it in the project view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenProject(pub String);

/// Show a project's repository in the "current repository" tab.
#[derive(Clone, Debug)]
pub struct OpenHere(pub String);

/// The table of the GitHub repositories.
pub struct RepositoriesTable {
    github: GitHubService,
    git: GitService,
    projects: Projects,
    confirm: Option<Entity<ConfirmDialog>>,
    data: Option<Result<Repositories, AppError>>,
    online: bool,
    filter: RepoFilter,
    text: String,
    search: Entity<SearchInput>,
    filter_select: Entity<Select>,
    group_select: Entity<Select>,
    list: Entity<DataList<Rc<Repo>>>,
    row_menu: Entity<Menu>,
    menu_target: Option<Rc<Repo>>,
    selection: usize,
    refreshing: bool,
    connect: Option<Entity<ConnectDialog>>,
    subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for RepositoriesTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RepositoriesTable").finish_non_exhaustive()
    }
}

impl EventEmitter<OpenProject> for RepositoriesTable {}
impl EventEmitter<OpenHere> for RepositoriesTable {}

fn small(text_value: impl IntoElement, faint: bool, cx: &gpui::App) -> gpui::Div {
    let palette = &cx.global::<Theme>().palette;
    div()
        .truncate()
        .text_size(text_px(text::XS.size))
        .text_color(if faint {
            palette.text_faint
        } else {
            palette.text_muted
        })
        .child(text_value)
}

/// Height of a row: most cells have two lines.
const TWO_LINES: f32 = 44.0;

#[allow(clippy::too_many_lines, reason = "one closure per column")]
fn columns() -> Vec<Column<Rc<Repo>>> {
    vec![
        Column::new(
            "name",
            msg!("github-table-columns-name"),
            232.0,
            |r: &Rc<Repo>, _, cx| {
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(r.full_name.clone()),
                            )
                            .when(r.fork, |d| d.child(Badge::new(msg!("github-table-fork"))))
                            .when(r.archived, |d| {
                                d.child(Badge::new(msg!("github-table-archived")).tone(Tone::Warning))
                            })
                            .when(!r.renamed_to.is_empty(), |d| {
                                d.child(
                                    Badge::new(msg!("github-table-renamed", name = r.renamed_to.clone()))
                                        .tone(Tone::Warning),
                                )
                            }),
                    )
                    .child(small(r.description.clone(), true, cx))
                    .into_any_element()
            },
        )
        .sort_by(|r| SortKey::from(r.full_name.to_lowercase())),
        Column::new(
            "location",
            msg!("github-table-columns-location"),
            176.0,
            |r: &Rc<Repo>, _, cx| {
                div()
                    .id(SharedString::from(format!("github-path-{}", r.project_id)))
                    .tooltip(nexora_widgets::tooltip::tooltip(Text::data(r.path.clone()), None))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .min_w_0()
                    .child(small(short_path(&r.path), false, cx).font(nexora_ui::fonts::mono()))
                    .when(r.clones > 1, |d| {
                        d.child(Badge::new(msg!("github-table-clones", count = r.clones)))
                    })
                    .into_any_element()
            },
        )
        .sort_by(|r| SortKey::from(r.path.to_lowercase())),
        Column::new(
            "branch",
            msg!("github-table-columns-branch"),
            120.0,
            |r: &Rc<Repo>, _, cx| {
                let branch = if r.detached {
                    t(&msg!("github-table-detached"), cx).to_string()
                } else {
                    r.branch.clone()
                };
                let upstream = if r.upstream.is_empty() {
                    t(&msg!("github-table-noUpstream"), cx).to_string()
                } else {
                    r.upstream.clone()
                };
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .min_w_0()
                            .gap(px(6.0))
                            .child(small(branch, false, cx))
                            .when_some(r.ci, |d, state| {
                                let id = format!("github-ci-{}", r.project_id);
                                d.child(badges::ci(gpui::ElementId::Name(id.into()), state, cx))
                            }),
                    )
                    .child(small(upstream, true, cx))
                    .into_any_element()
            },
        )
        .sort_by(|r| SortKey::from(r.branch.to_lowercase())),
        Column::new(
            "sync",
            msg!("github-table-columns-sync"),
            224.0,
            |r: &Rc<Repo>, _, cx| badges::sync(r, true, cx).into_any_element(),
        )
        .sort_by(|r| SortKey::from(badges::sync_badge(r).0.key().to_string())),
        Column::new(
            "aheadBehind",
            msg!("github-table-columns-aheadBehind"),
            100.0,
            |r: &Rc<Repo>, _, cx| {
                let count = |symbol: &str, n: i64| (n > 0).then(|| format!("{symbol}{n}"));
                let counts: Vec<String> = [count("↑", r.ahead), count("↓", r.behind)]
                    .into_iter()
                    .flatten()
                    .collect();
                if r.has_ahead_behind && !counts.is_empty() {
                    small(counts.join(" "), false, cx).into_any_element()
                } else {
                    div().into_any_element()
                }
            },
        )
        .sort_by(|r| SortKey::from(r.ahead + r.behind)),
        Column::new(
            "last",
            msg!("github-table-columns-lastCommit"),
            168.0,
            |r: &Rc<Repo>, _, cx| {
                if r.last_commit_at <= 0 {
                    return div().into_any_element();
                }
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(small(r.last_commit_subject.clone(), false, cx))
                    .child(small(
                        RelativeTime::new(
                            SharedString::from(format!("github-last-{}", r.project_id)),
                            r.last_commit_at,
                        )
                        .now(now_millis()),
                        true,
                        cx,
                    ))
                    .into_any_element()
            },
        )
        .sort_by(|r| SortKey::from(r.last_commit_at)),
        Column::new(
            "visibility",
            msg!("github-table-columns-visibility"),
            80.0,
            |r: &Rc<Repo>, _, cx| {
                if r.visibility.is_empty() {
                    return div().into_any_element();
                }
                let label = Msg::dynamic(nexora_i18n::msg_prefix!("github-visibility-"), &r.visibility);
                small(t(&label, cx), false, cx).into_any_element()
            },
        )
        .sort_by(|r| SortKey::from(r.visibility.clone())),
        Column::new(
            "access",
            msg!("github-table-columns-access"),
            112.0,
            |r: &Rc<Repo>, _, _| {
                let (label, tone) = badges::access_badge(r);
                StatusText::new(tone, label).into_any_element()
            },
        )
        .sort_by(|r| SortKey::from(r.level as i64)),
    ]
}

/// The columns shown: what GitHub says of a repository needs the account.
fn columns_for(connected: bool) -> Vec<Column<Rc<Repo>>> {
    columns()
        .into_iter()
        .filter(|c| connected || !matches!(c.id.as_ref(), "visibility" | "access"))
        .collect()
}

fn row_entries(connected: bool, movable: bool) -> Vec<MenuEntry> {
    let mut refresh = MenuItem::new("refresh", msg!("github-table-refresh")).icon(IconName::RefreshCw);
    refresh.disabled = !connected;
    let mut entries = vec![
        MenuEntry::Item(
            MenuItem::new("current", msg!("github-table-openHere")).icon(IconName::GitPullRequest),
        ),
        MenuEntry::Item(MenuItem::new("open", msg!("github-table-openProject")).icon(IconName::FolderGit2)),
        MenuEntry::Item(
            MenuItem::new("github", msg!("github-table-openOnGitHub")).icon(IconName::ExternalLink),
        ),
        MenuEntry::Separator,
        MenuEntry::Item(MenuItem::new("fetch", msg!("github-table-fetch"))),
        MenuEntry::Item(MenuItem::new("pull", msg!("github-table-pull"))),
        MenuEntry::Item(MenuItem::new("push", msg!("github-table-push"))),
        MenuEntry::Separator,
        MenuEntry::Item(refresh),
        MenuEntry::Item(MenuItem::new("forget", msg!("github-table-clearCache")).icon(IconName::Trash2)),
    ];
    if movable {
        entries.push(move_entry());
    }
    entries
}

impl RepositoriesTable {
    /// The filter and grouping choices.
    fn selects(cx: &mut Context<Self>) -> (Entity<Select>, Entity<Select>) {
        let filter_select = cx.new(|cx| {
            let options = RepoFilter::ALL
                .iter()
                .map(|f| {
                    SelectOption::new(
                        f.id(),
                        Msg::dynamic(nexora_i18n::msg_prefix!("github-filters-"), f.id()),
                    )
                })
                .collect();
            Select::new(
                "github-filter",
                msg!("github-table-filter"),
                options,
                Some("all".into()),
                cx,
            )
        });
        let group_select = cx.new(|cx| {
            let options = ["none", "owner", "disk"]
                .iter()
                .map(|g| SelectOption::new(*g, Msg::dynamic(nexora_i18n::msg_prefix!("github-groups-"), g)))
                .collect();
            Select::new(
                "github-group",
                msg!("github-table-group"),
                options,
                Some("none".into()),
                cx,
            )
        });
        (filter_select, group_select)
    }

    /// The table, reloaded when GitHub, the account or a status changes.
    pub fn new(
        github: GitHubService,
        git: GitService,
        projects: Projects,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| {
            SearchInput::new(
                msg!("github-table-search"),
                msg!("github-table-search"),
                window,
                cx,
            )
        });
        let (filter_select, group_select) = Self::selects(cx);
        let list = cx.new(|cx| {
            DataList::new(
                msg!("github-table-label"),
                columns_for(false),
                |r: &Rc<Repo>| r.project_id.clone().into(),
                cx,
            )
            .row_height(TWO_LINES)
            .row_name(|r: &Rc<Repo>| r.full_name.clone().into())
            .sorted_by("last", false)
            .empty_text(msg!("github-table-noMatch"))
        });
        let row_menu = cx.new(|cx| Menu::new(msg!("github-table-columns-actions"), Vec::new(), cx));
        let subscriptions = vec![
            cx.subscribe(&search, |this: &mut Self, _, e: &Changed, cx| {
                this.text.clone_from(&e.0);
                this.refresh_rows(cx);
            }),
            cx.subscribe(&filter_select, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.filter = RepoFilter::ALL
                    .into_iter()
                    .find(|f| f.id() == e.0.as_ref())
                    .unwrap_or(RepoFilter::All);
                this.refresh_rows(cx);
            }),
            cx.subscribe(&group_select, |this: &mut Self, _, e: &SelectChanged, cx| {
                let group = match e.0.as_ref() {
                    "owner" => Group::Owner,
                    "disk" => Group::Disk,
                    _ => Group::None,
                };
                let by: Option<GroupFn<Rc<Repo>>> = match group {
                    Group::None => None,
                    Group::Owner => Some(Rc::new(|r: &Rc<Repo>| SharedString::from(r.owner.clone()))),
                    Group::Disk => Some(Rc::new(|r: &Rc<Repo>| disk_of(&r.path))),
                };
                this.list.update(cx, |l, cx| l.set_group_by(by, cx));
            }),
            cx.subscribe(&list, |this: &mut Self, _, e: &SelectionChanged, cx| {
                this.selection = e.0.len();
                cx.notify();
            }),
            cx.subscribe(&list, |_: &mut Self, _, e: &RowActivated, cx| {
                cx.emit(OpenHere(e.0.to_string()));
            }),
            cx.subscribe_in(&list, window, |this: &mut Self, _, e: &RowMenu, window, cx| {
                this.open_row_menu(&e.id, e.position, window, cx);
            }),
            cx.subscribe_in(&row_menu, window, Self::on_row_menu),
        ];
        observe_events(
            cx,
            &[
                REPOSITORIES_CHANGED,
                ACCOUNT_CHANGED,
                CONNECTION_CHANGED,
                STATUS_CHANGED,
                CATALOGUE_CHANGED,
                nexora_discovery::events::PROJECTS_DISCOVERED,
            ],
            |this: &mut Self, _, cx| this.load(cx),
        );
        let mut this = Self {
            github,
            git,
            projects,
            confirm: None,
            data: None,
            online: true,
            filter: RepoFilter::All,
            text: String::new(),
            search,
            filter_select,
            group_select,
            list,
            row_menu,
            menu_target: None,
            selection: 0,
            refreshing: false,
            connect: None,
            subscriptions,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let github = self.github.clone();
        let task = cx.background_spawn(async move {
            let online = github.status().is_ok_and(|s| s.online);
            (github.repositories(), online)
        });
        cx.spawn(async move |this, cx| {
            let (data, online) = task.await;
            let _ = this.update(cx, |this, cx| {
                this.data = Some(data);
                this.online = online;
                this.refresh_rows(cx);
            });
        })
        .detach();
    }

    fn refresh_rows(&mut self, cx: &mut Context<Self>) {
        let rows: Vec<Rc<Repo>> = match &self.data {
            Some(Ok(data)) => filter_repos(&data.items, self.filter, &self.text)
                .into_iter()
                .map(|r| Rc::new(r.clone()))
                .collect(),
            _ => Vec::new(),
        };
        let columns = columns_for(self.connected());
        self.list.update(cx, |l, cx| {
            l.set_columns(columns, cx);
            l.set_rows(rows, cx);
        });
        cx.notify();
    }

    fn connected(&self) -> bool {
        matches!(&self.data, Some(Ok(d)) if d.connected)
    }

    fn open_row_menu(
        &mut self,
        id: &SharedString,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Ok(data)) = &self.data else {
            return;
        };
        let Some(repo) = data.items.iter().find(|r| r.project_id == id.as_ref()) else {
            return;
        };
        let present = !matches!(repo.project_status.as_str(), "missing" | "volume_unavailable");
        let movable = present && outside(&self.projects.repositories_folder(), &repo.path);
        let entries = row_entries(data.connected, movable);
        self.menu_target = Some(Rc::new(repo.clone()));
        self.row_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(at, window, cx);
        });
    }

    fn on_row_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.menu_target.take() else {
            return;
        };
        if chosen.0.as_ref() == "move" {
            self.ask_move(&target, window, cx);
        } else {
            self.choose(&chosen.0, &target, cx);
        }
    }

    /// "Move to the repositories folder", after a confirmation.
    fn ask_move(&mut self, r: &Repo, window: &mut Window, cx: &mut Context<Self>) {
        let named = [(r.title.clone(), r.path.clone())];
        let spec = move_confirmation(&named, &self.projects.repositories_folder());
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let ids = [r.project_id.clone()];
        self.subscriptions.push(cx.subscribe(
            &dialog,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    let (projects, ids) = (this.projects.clone(), ids.clone());
                    let task = cx.background_spawn(async move { projects.move_to_folder(&ids) });
                    cx.spawn(async move |_, cx| {
                        let result = task.await;
                        cx.update(|cx| announce_move(result, cx));
                    })
                    .detach();
                }
                cx.notify();
            },
        ));
        self.confirm = Some(dialog);
        cx.notify();
    }

    fn choose(&mut self, id: &str, r: &Repo, cx: &mut Context<Self>) {
        let project = r.project_id.clone();
        match id {
            "open" => cx.emit(OpenProject(project)),
            "current" => cx.emit(OpenHere(project)),
            "github" => {
                super::external::open(&super::menus::page_of(r), cx);
            }
            "forget" => {
                let (github, name) = (self.github.clone(), r.full_name.clone());
                let task = cx.background_spawn(async move { github.clear_cache_of(&name) });
                cx.spawn(async move |_, cx| {
                    let result = task.await;
                    cx.update(|cx| match result {
                        Ok(()) => {
                            Toasts::success(msg!("github-table-cacheCleared"), ToastOptions::default(), cx);
                        }
                        Err(e) => {
                            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                        }
                    });
                })
                .detach();
            }
            "fetch" | "pull" | "push" | "refresh" => {
                let (git, github, op) = (self.git.clone(), self.github.clone(), id.to_string());
                let task = cx.background_spawn(async move {
                    match op.as_str() {
                        "fetch" => git.fetch(&project, ""),
                        "pull" => git.pull(&project, false),
                        "push" => git.push(&project, PushOptions::default()),
                        _ => github.refresh(&project).map(drop),
                    }
                });
                cx.spawn(async move |_, cx| {
                    if let Err(e) = task.await {
                        cx.update(|cx| Toasts::error(Msg::error(&e), ToastOptions::default(), cx));
                    }
                })
                .detach();
            }
            _ => {}
        }
    }

    fn fetch_selection(&self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .list
            .read(cx)
            .selection()
            .iter()
            .map(ToString::to_string)
            .collect();
        if ids.is_empty() {
            return;
        }
        let count = i64::try_from(ids.len()).unwrap_or(i64::MAX);
        match self.git.fetch_many(&ids) {
            Ok(_) => Toasts::info(
                msg!("git-all-fetchStarted", count = count),
                ToastOptions::default(),
                cx,
            ),
            Err(e) => Toasts::error(Msg::error(&e), ToastOptions::default(), cx),
        };
    }

    fn refresh_all(&mut self, cx: &mut Context<Self>) {
        self.refreshing = true;
        match self.github.refresh_all() {
            Ok(_) => Toasts::info(
                msg!("github-settings-refreshStarted"),
                ToastOptions::default(),
                cx,
            ),
            Err(e) => Toasts::error(Msg::error(&e), ToastOptions::default(), cx),
        };
        self.refreshing = false;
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

    fn banners(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let offline = t(&msg!("github-table-offline"), cx);
        div()
            .flex()
            .flex_col()
            .when(!self.connected(), |d| {
                d.child(
                    div()
                        .id("github-not-connected")
                        .accessible(Role::Status, t(&msg!("github-table-notConnected"), cx))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(16.0))
                        .py(px(8.0))
                        .border_b_1()
                        .border_color(theme.palette.border)
                        .bg(theme.palette.info.alpha(0.1))
                        .text_color(theme.palette.info)
                        .text_size(text_px(text::SM.size))
                        .child(div().flex_1().child(t(&msg!("github-table-notConnected"), cx)))
                        .child(
                            Button::new("github-table-connect", msg!("github-settings-connect"))
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Primary)
                                .on_click(cx.listener(|this, _, window, cx| this.open_connect(window, cx))),
                        ),
                )
            })
            .when(!self.online, |d| {
                d.child(
                    div()
                        .id("github-offline")
                        .accessible(Role::Status, offline.clone())
                        .px(px(16.0))
                        .py(px(6.0))
                        .border_b_1()
                        .border_color(theme.palette.border)
                        .bg(theme.palette.warning.alpha(0.1))
                        .text_color(theme.palette.warning)
                        .text_size(text_px(text::XS.size))
                        .child(offline),
                )
            })
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (shown, local_only) = match &self.data {
            Some(Ok(d)) => (
                filter_repos(&d.items, self.filter, &self.text).len(),
                d.local_only,
            ),
            _ => (0, 0),
        };
        let shown = i64::try_from(shown).unwrap_or(i64::MAX);
        let selection = i64::try_from(self.selection).unwrap_or(i64::MAX);
        let mut count = t(&msg!("github-table-count", count = shown), cx).to_string();
        if local_only > 0 {
            count = format!(
                "{count} · {}",
                t(&msg!("github-table-localOnly", count = local_only), cx)
            );
        }
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(8.0))
            .child(div().w(px(240.0)).child(self.search.clone()))
            .child(div().w(px(176.0)).child(self.filter_select.clone()))
            .child(div().w(px(176.0)).child(self.group_select.clone()))
            .child(small(count, true, cx))
            .child(div().flex_1())
            .when(self.selection > 0, |d| {
                d.child(
                    Button::new(
                        "github-fetch-selection",
                        msg!("github-table-fetchSelection", count = selection),
                    )
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(|this, _, _, cx| this.fetch_selection(cx))),
                )
            })
            .child(
                Button::new("github-refresh-all", msg!("github-settings-refreshAll"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Secondary)
                    .icon(IconName::RefreshCw)
                    .disabled(!self.connected())
                    .loading(self.refreshing)
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_all(cx))),
            )
    }
}

impl Render for RepositoriesTable {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body: AnyElement = match &self.data {
            None => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(Spinner::new())
                .into_any_element(),
            Some(Err(e)) => ErrorState::new("github-table-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.load(cx)))
                .into_any_element(),
            Some(Ok(d)) if d.items.is_empty() => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(EmptyState::new(
                    IconName::GitPullRequest,
                    msg!("github-table-none"),
                ))
                .into_any_element(),
            Some(Ok(_)) => div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .child(self.list.clone())
                .into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .child(self.banners(cx))
            .child(self.toolbar(cx))
            .child(body)
            .child(self.row_menu.clone())
            .children(self.connect.clone())
            .children(self.confirm.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(name: &str, f: impl Fn(&mut Repo)) -> Repo {
        let mut r = Repo {
            project_id: name.into(),
            title: name.into(),
            full_name: format!("octo/{name}"),
            path: format!("D:/code/{name}"),
            ..Repo::default()
        };
        f(&mut r);
        r
    }

    #[test]
    fn filters_and_search_follow_the_go_version() {
        let items = vec![
            repo("synced", |r| r.sync = SyncState::Synced),
            repo("ahead", |r| r.ahead = 2),
            repo("changed", |r| r.sync = SyncState::RemoteChangedSinceFetch),
            repo("private", |r| r.visibility = "internal".into()),
            repo("gone", |r| r.level = Level::Unavailable),
            repo("fork", |r| {
                r.fork = true;
                r.description = "A Tool".into();
            }),
        ];
        let names = |rows: Vec<&Repo>| rows.into_iter().map(|r| r.title.clone()).collect::<Vec<_>>();
        assert_eq!(filter_repos(&items, RepoFilter::All, "").len(), 6);
        assert_eq!(names(filter_repos(&items, RepoFilter::Behind, "")), ["changed"]);
        assert_eq!(names(filter_repos(&items, RepoFilter::Private, "")), ["private"]);
        assert_eq!(names(filter_repos(&items, RepoFilter::Unavailable, "")), ["gone"]);
        assert_eq!(names(filter_repos(&items, RepoFilter::All, "tool")), ["fork"]);
        assert_eq!(
            names(filter_repos(&items, RepoFilter::Ahead, "OCTO/AH")),
            ["ahead"]
        );
    }

    #[test]
    fn rows_are_grouped_by_drive() {
        assert_eq!(disk_of(r"c:\code\a"), "C:");
        assert_eq!(disk_of("/home/me/a"), "home");
    }
}
