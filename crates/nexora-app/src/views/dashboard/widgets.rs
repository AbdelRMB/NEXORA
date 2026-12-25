//! The content of each widget, with its states (loading, empty, error),
//! and the actions of its header.

use gpui::{
    AnyElement, App, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};
use nexora_i18n::{Msg, msg};
use nexora_projects::Project;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::data::{RelativeTime, now_millis};
use nexora_widgets::feedback::{Badge, ErrorState, Skeleton, Spinner, StatusText, Tone};
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::kbd::KbdSequence;
use nexora_widgets::menu::{MenuEntry, MenuItem};
use nexora_widgets::tech_icon::TechIcon;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::data::{self, Attention};
use super::layout::{Kind, Placement, Shortcut};
use super::{COMMIT, Dashboard, Pulls, Snapshot, VERSION, platform};
use crate::chrome::keys_of;
use crate::commands::Action;
use crate::nav::{Page, ProjectTab, Route};
use crate::projects::OpenTarget;
use crate::views::projects::catalog::short_path;
use crate::views::stats;

/// Views a shortcut can open.
const SHORTCUT_PAGES: [Page; 4] = [Page::Projects, Page::GitHub, Page::Terminals, Page::Settings];

/// What a shortcut does when chosen.
type Run = Box<dyn Fn(&mut Window, &mut App)>;

/// Height of a list row.
const ROW_HEIGHT: f32 = 40.0;

/// The shortcut of a menu entry (`project:<id>`, `command:<id>`,
/// `page:<id>`).
pub(super) fn shortcut_of(id: &str) -> Option<Shortcut> {
    let (kind, target) = id.split_once(':')?;
    Shortcut::parse(kind, target)
}

/// The entry of the "add a shortcut" menu that asks for a web address.
pub(super) const ASK_URL: &str = "ask-url";

/// The entries of the "add a shortcut" menu: favorite and recent
/// projects, saved commands, notes, views, a web address; those already there are left out.
pub(super) fn shortcut_entries(data: Option<&Snapshot>, existing: &[Shortcut]) -> Vec<MenuEntry> {
    let mut entries = Vec::new();
    let absent = |s: &Shortcut| !existing.contains(s);
    if let Some(data) = data {
        let mut projects: Vec<&Project> = data::favorites(&data.projects);
        for p in data::recent(&data.projects) {
            if !projects.iter().any(|q| q.id == p.id) {
                projects.push(p);
            }
        }
        let projects: Vec<&Project> = projects
            .into_iter()
            .filter(|p| absent(&Shortcut::Project(p.id.clone())))
            .take(12)
            .collect();
        if !projects.is_empty() {
            entries.push(MenuEntry::Label(
                msg!("views-dashboard-shortcuts-projects").into(),
            ));
            entries.extend(projects.into_iter().map(|p| {
                MenuEntry::Item(
                    MenuItem::new(
                        format!("project:{}", p.id),
                        nexora_i18n::Text::data(p.title().to_string()),
                    )
                    .icon(IconName::Folder),
                )
            }));
        }
        let commands: Vec<_> = data
            .commands
            .iter()
            .filter(|c| absent(&Shortcut::Command(c.id.clone())))
            .take(12)
            .collect();
        if !commands.is_empty() {
            entries.push(MenuEntry::Label(
                msg!("views-dashboard-shortcuts-commands").into(),
            ));
            entries.extend(commands.into_iter().map(|c| {
                MenuEntry::Item(
                    MenuItem::new(
                        format!("command:{}", c.id),
                        nexora_i18n::Text::data(c.name.clone()),
                    )
                    .icon(IconName::Play),
                )
            }));
        }
    }
    if let Some(data) = data {
        let notes: Vec<_> = data
            .note_titles
            .iter()
            .filter(|(id, _)| absent(&Shortcut::Note(id.clone())))
            .take(8)
            .collect();
        if !notes.is_empty() {
            entries.push(MenuEntry::Label(msg!("shell-nav-notes").into()));
            entries.extend(notes.into_iter().map(|(id, title)| {
                MenuEntry::Item(
                    MenuItem::new(format!("note:{id}"), nexora_i18n::Text::data(title.clone()))
                        .icon(IconName::NotebookPen),
                )
            }));
        }
    }
    let pages: Vec<Page> = SHORTCUT_PAGES
        .into_iter()
        .filter(|p| absent(&Shortcut::Page(p.id().to_string())))
        .collect();
    if !pages.is_empty() {
        entries.push(MenuEntry::Label(msg!("views-dashboard-shortcuts-views").into()));
        entries.extend(
            pages.into_iter().map(|p| {
                MenuEntry::Item(MenuItem::new(format!("page:{}", p.id()), p.label()).icon(p.icon()))
            }),
        );
    }
    entries.push(MenuEntry::Separator);
    entries.push(MenuEntry::Item(
        MenuItem::new(ASK_URL, msg!("views-dashboard-shortcuts-url")).icon(IconName::ExternalLink),
    ));
    entries
}

fn project_route(id: &str, tab: ProjectTab) -> Option<Route> {
    uuid::Uuid::parse_str(id).ok().map(|id| Route::Project(id, tab))
}

/// The "See all" link of a widget, and its own actions.
#[allow(clippy::too_many_lines, reason = "one arm per widget")]
pub(super) fn actions(
    view: &Dashboard,
    kind: Kind,
    placement: &Placement,
    cx: &mut Context<Dashboard>,
) -> AnyElement {
    let this = cx.entity().downgrade();
    let see_all = |route: Route| {
        let shell = view.shell.clone();
        IconButton::new(
            SharedString::from(format!("all-{}", kind.id())),
            IconName::ArrowRight,
            msg!("views-dashboard-seeAll"),
        )
        .size(ButtonSize::Xs)
        .variant(ButtonVariant::Ghost)
        .on_click(move |_, window, cx| {
            let _ = shell.update(cx, |s, cx| s.navigate(route, window, cx));
        })
    };
    let row = div().flex().items_center().gap(px(2.0));
    match kind {
        Kind::RecentProjects | Kind::Favorites | Kind::RecentlyModified => {
            row.child(see_all(Route::Page(Page::Projects))).into_any_element()
        }
        Kind::GitAttention => row.child(see_all(Route::Repositories)).into_any_element(),
        Kind::GitHub => {
            let shell = view.shell.clone();
            row.child(
                IconButton::new("github-reload", IconName::RefreshCw, msg!("github-pulls-refresh"))
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .loading(view.asking.is_some())
                    .on_click(move |_, _, cx| {
                        let _ = this.update(cx, |this, cx| this.load_pulls(true, cx));
                    }),
            )
            .child(
                IconButton::new("all-gitHub", IconName::ArrowRight, msg!("views-dashboard-seeAll"))
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .on_click(move |_, window, cx| {
                        let _ = shell.update(cx, |s, cx| s.show_my_pulls(window, cx));
                    }),
            )
            .into_any_element()
        }
        Kind::Terminals => row
            .child(see_all(Route::Page(Page::Terminals)))
            .into_any_element(),
        Kind::GitActivity => {
            let mine = placement.mine;
            row.child(
                Button::new("activity-mine", msg!("views-dashboard-activity-mine"))
                    .size(ButtonSize::Xs)
                    .variant(if mine {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Ghost
                    })
                    .icon(if mine { IconName::Check } else { IconName::Circle })
                    .on_click(move |_, _, cx| {
                        let _ = this.update(cx, |this, cx| this.edit(|l| l.set_mine(!mine), cx));
                    }),
            )
            .child(see_all(Route::Repositories))
            .into_any_element()
        }
        Kind::Shortcuts => row
            .child(
                div()
                    .child(
                        IconButton::new(
                            "shortcut-add",
                            IconName::Plus,
                            msg!("views-dashboard-shortcuts-add"),
                        )
                        .size(ButtonSize::Xs)
                        .variant(ButtonVariant::Ghost)
                        .on_click(move |event, window, cx| {
                            let keyboard = event.is_keyboard();
                            let _ = this.update(cx, |this, cx| this.open_shortcut_menu(keyboard, window, cx));
                        }),
                    )
                    .child(view.shortcut_menu.clone()),
            )
            .into_any_element(),
        Kind::Discovery => {
            let discovery = view.services.discovery.clone();
            let running = discovery.is_running();
            row.child(
                Button::new("discovery-rescan", msg!("views-dashboard-discovery-rescan"))
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .icon(IconName::RefreshCw)
                    .disabled(running)
                    .on_click(move |_, _, cx| {
                        let discovery = discovery.clone();
                        let task = cx.background_spawn(async move { discovery.start() });
                        cx.spawn(async move |cx| {
                            if let Err(e) = task.await {
                                cx.update(|cx| Toasts::error(Msg::error(&e), ToastOptions::default(), cx));
                            }
                        })
                        .detach();
                    }),
            )
            .into_any_element()
        }
        Kind::Tasks => {
            let shell = view.shell.clone();
            row.child(
                IconButton::new("task-add", IconName::Plus, msg!("commands-tasks-new"))
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .on_click(move |_, window, cx| {
                        let _ = shell.update(cx, |s, cx| s.run(Action::NewTask, window, cx));
                    }),
            )
            .child(see_all(Route::Page(Page::Tasks)))
            .into_any_element()
        }
        Kind::Commits | Kind::Languages | Kind::ActiveProjects => row
            .child(see_all(Route::Page(Page::Statistics)))
            .into_any_element(),
        Kind::PinnedNotes => row.child(see_all(Route::Page(Page::Notes))).into_any_element(),
        Kind::Notifications => {
            let shell = view.shell.clone();
            row.child(
                IconButton::new(
                    "all-notifications",
                    IconName::ArrowRight,
                    msg!("views-dashboard-seeAll"),
                )
                .size(ButtonSize::Xs)
                .variant(ButtonVariant::Ghost)
                .on_click(move |_, window, cx| {
                    let _ = shell.update(cx, |s, cx| s.run(Action::Notifications, window, cx));
                }),
            )
            .into_any_element()
        }
        Kind::GettingStarted | Kind::Build => row.into_any_element(),
    }
}

/// The content of a widget.
pub(super) fn body(
    view: &Dashboard,
    kind: Kind,
    placement: &Placement,
    _: &mut Window,
    cx: &mut Context<Dashboard>,
) -> AnyElement {
    match kind {
        Kind::GettingStarted => return getting_started(view, cx),
        Kind::Build => return build(cx),
        Kind::Terminals => return terminals(view, cx),
        _ => {}
    }
    let Some(snapshot) = view.data.clone() else {
        if let Some(error) = &view.error {
            let this = cx.entity().downgrade();
            return div()
                .p(px(12.0))
                .child(
                    ErrorState::new(SharedString::from(format!("error-{}", kind.id())), error)
                        .title(msg!("views-dashboard-loadError"))
                        .on_retry(move |_, _, cx| {
                            let _ = this.update(cx, Dashboard::load);
                        }),
                )
                .into_any_element();
        }
        return loading(kind);
    };
    let projects = &snapshot.projects;
    match kind {
        Kind::RecentProjects => project_list(
            view,
            kind,
            &data::recent(projects),
            |p| p.last_opened_at,
            &msg!("views-dashboard-empty-recentProjects"),
            cx,
        ),
        Kind::RecentlyModified => project_list(
            view,
            kind,
            &data::modified(projects),
            |p| p.last_modified_at,
            &msg!("views-dashboard-empty-recentlyModified"),
            cx,
        ),
        Kind::Favorites => favorites(view, &data::favorites(projects), cx),
        Kind::GitAttention => attention(view, &data::attention(projects), cx),
        Kind::GitActivity => {
            let author = if placement.mine {
                Some(snapshot.author.as_deref().unwrap_or_default())
            } else {
                None
            };
            activity(view, &data::activity(projects, author), placement.mine, cx)
        }
        Kind::GitHub => github(view, &snapshot.failing, projects, cx),
        Kind::Tasks => tasks(view, &snapshot.tasks, projects, cx),
        Kind::PinnedNotes => pinned_notes(view, &snapshot.notes, cx),
        Kind::Notifications => notifications(view, &snapshot.notifications, cx),
        Kind::Shortcuts => shortcuts(view, &snapshot, cx),
        Kind::Discovery => discovery(view, &snapshot, cx),
        Kind::Commits => commits(&snapshot, cx),
        Kind::Languages => languages(&snapshot, cx),
        Kind::ActiveProjects => project_list(
            view,
            kind,
            &data::active(projects, now_millis()),
            |p| p.last_modified_at,
            &msg!("views-dashboard-empty-activeProjects"),
            cx,
        ),
        Kind::GettingStarted | Kind::Build | Kind::Terminals => div().into_any_element(),
    }
}

fn loading(kind: Kind) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .p(px(12.0))
        .children(
            (0..3).map(|i| Skeleton::new(SharedString::from(format!("skeleton-{}-{i}", kind.id())), 20.0)),
        )
        .into_any_element()
}

/// A widget with nothing to show says so on a line or two, where its rows
/// would start.
fn empty(title: &Msg, description: Option<&Msg>, cx: &App) -> AnyElement {
    let theme = cx.global::<Theme>();
    let title = t(title, cx);
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .px(px(12.0))
        .py(px(12.0))
        .child(
            div()
                .id(gpui::ElementId::Name(format!("empty-{title}").into()))
                .accessible(Role::Label, title.clone())
                .aria_value(title.clone())
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.text_muted)
                .child(title),
        )
        .when_some(description, |d, text_of| {
            d.child(
                div()
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_faint)
                    .child(t(text_of, cx)),
            )
        })
        .into_any_element()
}

/// The commit of a row on the rail that links the rows of the activity.
fn rail(first: bool, last: bool, theme: &Theme) -> impl IntoElement {
    let line = |shown: bool| {
        div()
            .flex_1()
            .w(px(1.0))
            .when(shown, |d| d.bg(theme.palette.border_strong))
    };
    div()
        .flex()
        .flex_col()
        .flex_none()
        .items_center()
        .w(px(14.0))
        .h_full()
        .child(line(!first))
        .child(
            div()
                .flex_none()
                .size(px(8.0))
                .rounded_full()
                .border_1()
                .border_color(theme.palette.text_muted),
        )
        .child(line(!last))
}

/// A clickable line of a list.
fn line(id: impl Into<SharedString>, label: String, theme: &Theme) -> gpui::Stateful<gpui::Div> {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .accessible(Role::Link, label)
        .tab_index(0)
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(nexora_ui::scale::row(ROW_HEIGHT)))
        .flex_none()
        .px(px(12.0))
        .cursor_pointer()
        .hover(|s| s.bg(theme.palette.surface_hover))
        .focus_visible(|s| s.bg(theme.palette.surface_hover))
}

fn names(primary: String, secondary: Option<String>, theme: &Theme) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .child(div().truncate().text_size(text_px(text::SM.size)).child(primary))
        .when_some(secondary.filter(|s| !s.is_empty()), |d, s| {
            d.child(
                div()
                    .truncate()
                    .text_size(text_px(text::XS2.size))
                    .text_color(theme.palette.text_faint)
                    .child(s),
            )
        })
}

fn language(p: &Project, theme: &Theme) -> AnyElement {
    if p.language.is_empty() {
        Icon::new(IconName::Folder)
            .size(IconSize::Sm)
            .color(theme.palette.text_faint)
            .into_any_element()
    } else {
        TechIcon::new(p.language.clone())
            .size(IconSize::Sm)
            .into_any_element()
    }
}

fn when(id: String, at: i64, theme: &Theme) -> impl IntoElement {
    div()
        .flex_none()
        .text_size(text_px(text::XS.size))
        .text_color(theme.palette.text_faint)
        .child(RelativeTime::new(SharedString::from(id), at).now(now_millis()))
}

fn open_project(
    view: &Dashboard,
    id: &str,
    tab: ProjectTab,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
    let shell = view.shell.clone();
    let route = project_route(id, tab);
    move |_, window, cx| {
        if let Some(route) = route {
            let _ = shell.update(cx, |s, cx| s.navigate(route, window, cx));
        }
    }
}

/// The commits of the user in the last seven days.
fn commits(snapshot: &Snapshot, cx: &App) -> AnyElement {
    let Some(week) = &snapshot.commits else {
        return empty(&msg!("views-dashboard-empty-commitsOff"), None, cx);
    };
    if week.days.is_empty() {
        return empty(&msg!("views-dashboard-empty-commits"), None, cx);
    }
    div()
        .px(px(12.0))
        .py(px(8.0))
        .child(stats::day_chart(
            "widget-commits",
            &Kind::Commits.title(),
            &week.days,
            (nexora_monitoring::Period::Week, crate::tasks::today().0),
            stats::commits_said,
            cx,
        ))
        .into_any_element()
}

/// The main languages of the projects.
fn languages(snapshot: &Snapshot, cx: &App) -> AnyElement {
    let rows = &snapshot.inventory.languages;
    if rows.is_empty() {
        return empty(&msg!("views-dashboard-empty-languages"), None, cx);
    }
    div()
        .px(px(12.0))
        .py(px(8.0))
        .child(stats::ranked(rows, 5, cx))
        .into_any_element()
}

fn project_list(
    view: &Dashboard,
    kind: Kind,
    rows: &[&Project],
    at: fn(&Project) -> i64,
    empty_title: &Msg,
    cx: &mut Context<Dashboard>,
) -> AnyElement {
    if rows.is_empty() {
        return empty(empty_title, None, cx);
    }
    let theme = cx.global::<Theme>().clone();
    div()
        .flex()
        .flex_col()
        .children(rows.iter().map(|p| {
            let id = format!("{}-{}", kind.id(), p.id);
            let projects = view.services.projects.clone();
            let project_id = p.id.clone();
            let shell = view.shell.clone();
            let (dir, terminal_project) = (std::path::PathBuf::from(&p.path), p.id.clone());
            line(id.clone(), p.title().to_string(), &theme)
                .on_click(open_project(view, &p.id, ProjectTab::Overview))
                .child(language(p, &theme))
                .child(names(p.title().to_string(), Some(short_path(&p.path)), &theme))
                .child(when(format!("{id}-at"), at(p), &theme))
                .child(
                    IconButton::new(
                        SharedString::from(format!("{id}-editor")),
                        IconName::FileCode2,
                        msg!("views-dashboard-openInEditor"),
                    )
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        let projects = projects.clone();
                        let id = project_id.clone();
                        let task = cx.background_spawn(async move { projects.open(&id, OpenTarget::Editor) });
                        cx.spawn(async move |cx| {
                            if let Err(e) = task.await {
                                cx.update(|cx| Toasts::error(Msg::error(&e), ToastOptions::default(), cx));
                            }
                        })
                        .detach();
                    }),
                )
                .child(
                    IconButton::new(
                        SharedString::from(format!("{id}-terminal")),
                        IconName::SquareTerminal,
                        msg!("views-dashboard-openTerminal"),
                    )
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        let (dir, project) = (dir.clone(), terminal_project.clone());
                        let _ = shell.update(cx, |s, cx| s.open_terminal_in(dir, project, window, cx));
                    }),
                )
        }))
        .into_any_element()
}

fn favorites(view: &Dashboard, rows: &[&Project], cx: &mut Context<Dashboard>) -> AnyElement {
    if rows.is_empty() {
        return empty(
            &msg!("views-dashboard-empty-favorites"),
            Some(&msg!("views-dashboard-empty-favoritesHint")),
            cx,
        );
    }
    let theme = cx.global::<Theme>().clone();
    div()
        .flex()
        .flex_col()
        .children(rows.iter().map(|p| {
            line(format!("favorite-{}", p.id), p.title().to_string(), &theme)
                .on_click(open_project(view, &p.id, ProjectTab::Overview))
                .child(language(p, &theme))
                .child(names(p.title().to_string(), None, &theme))
                .child(
                    div()
                        .flex_none()
                        .child(crate::views::projects::cells::branch_cell(p, cx)),
                )
                .child(
                    div()
                        .flex_none()
                        .child(crate::views::projects::cells::git_cell(p, cx)),
                )
        }))
        .into_any_element()
}

fn attention(view: &Dashboard, rows: &[(&Project, Attention)], cx: &mut Context<Dashboard>) -> AnyElement {
    if rows.is_empty() {
        return empty(
            &msg!("views-dashboard-empty-gitAttention"),
            Some(&msg!("views-dashboard-empty-gitAttentionHint")),
            cx,
        );
    }
    let theme = cx.global::<Theme>().clone();
    div()
        .flex()
        .flex_col()
        .children(rows.iter().map(|(p, reason)| {
            let git = p.git.clone().unwrap_or_default();
            let (label, tone) = match reason {
                Attention::Conflicts => (
                    msg!("views-dashboard-attention-conflicts", count = git.conflicts),
                    Tone::Danger,
                ),
                Attention::Changes => (
                    msg!(
                        "views-dashboard-attention-changes",
                        count = git.staged + git.unstaged + git.untracked
                    ),
                    Tone::Warning,
                ),
                Attention::Ahead => (
                    msg!("views-dashboard-attention-ahead", count = git.ahead),
                    Tone::Info,
                ),
                Attention::Behind => (
                    msg!("views-dashboard-attention-behind", count = git.behind),
                    Tone::Info,
                ),
            };
            line(format!("attention-{}", p.id), p.title().to_string(), &theme)
                .on_click(open_project(view, &p.id, ProjectTab::Git))
                .child(language(p, &theme))
                .child(names(p.title().to_string(), Some(git.branch.clone()), &theme))
                .child(div().flex_none().child(StatusText::new(tone, label)))
        }))
        .into_any_element()
}

fn activity(view: &Dashboard, rows: &[&Project], mine: bool, cx: &mut Context<Dashboard>) -> AnyElement {
    if rows.is_empty() {
        let title = if mine {
            msg!("views-dashboard-empty-myActivity")
        } else {
            msg!("views-dashboard-empty-gitActivity")
        };
        return empty(&title, None, cx);
    }
    let theme = cx.global::<Theme>().clone();
    div()
        .flex()
        .flex_col()
        .children(rows.iter().enumerate().map(|(i, p)| {
            let git = p.git.clone().unwrap_or_default();
            let secondary = format!("{} · {}", p.title(), git.last_commit_author);
            line(
                format!("activity-{}", p.id),
                git.last_commit_subject.clone(),
                &theme,
            )
            .on_click(open_project(view, &p.id, ProjectTab::Git))
            .child(rail(i == 0, i + 1 == rows.len(), &theme))
            .child(names(git.last_commit_subject.clone(), Some(secondary), &theme))
            .child(when(format!("activity-{}-at", p.id), git.last_commit_at, &theme))
        }))
        .into_any_element()
}

fn tasks(
    view: &Dashboard,
    rows: &[nexora_tasks::Task],
    projects: &[Project],
    cx: &mut Context<Dashboard>,
) -> AnyElement {
    use crate::views::tasks::look;
    if rows.is_empty() {
        return empty(
            &msg!("views-dashboard-empty-tasks"),
            Some(&msg!("views-dashboard-empty-tasksHint")),
            cx,
        );
    }
    let theme = cx.global::<Theme>().clone();
    let today = crate::tasks::today();
    div()
        .flex()
        .flex_col()
        .children(rows.iter().map(|task| {
            let project = task
                .project_id
                .as_ref()
                .and_then(|id| projects.iter().find(|p| p.id == *id))
                .map(|p| p.title().to_string());
            let late = task.is_late(today);
            let day = task.due.map(|due| look::day_label(due, today, cx));
            let (shell, id) = (view.shell.clone(), task.id.clone());
            line(format!("task-{}", task.id), task.title.clone(), &theme)
                .child(
                    Icon::new(IconName::Flag)
                        .size(IconSize::Sm)
                        .color(look::priority_color(task.priority, &theme)),
                )
                .child(names(task.title.clone(), project, &theme))
                .when_some(day, |d, day| {
                    d.child(
                        div()
                            .flex_none()
                            .text_size(text_px(text::XS.size))
                            .text_color(if late {
                                theme.palette.danger
                            } else {
                                theme.palette.text_faint
                            })
                            .child(day),
                    )
                })
                .on_click(move |_, window, cx| {
                    let target = crate::notifications::Target::Tasks(Some(id.clone()));
                    let _ = shell.update(cx, |s, cx| s.open_target(target, window, cx));
                })
        }))
        .into_any_element()
}

/// The failed workflows, then the pull requests to review, then those of
/// the account.
fn github(
    view: &Dashboard,
    failing: &[String],
    projects: &[Project],
    cx: &mut Context<Dashboard>,
) -> AnyElement {
    use crate::views::github::{external, notifications::OpenSubject, pulls};
    use nexora_github::{Concern, Subjects};
    let theme = cx.global::<Theme>().clone();
    let mut rows: Vec<AnyElement> = projects
        .iter()
        .filter(|p| failing.contains(&p.id))
        .map(|project| {
            let (shell, id) = (view.shell.clone(), project.id.clone());
            let what = t(&msg!("views-dashboard-github-failed"), cx).to_string();
            line(format!("ci-{id}"), project.title().to_string(), &theme)
                .child(
                    Icon::new(IconName::CircleX)
                        .size(IconSize::Sm)
                        .color(theme.palette.danger),
                )
                .child(names(project.title().to_string(), Some(what), &theme))
                .on_click(move |_, window, cx| {
                    let target = crate::notifications::Target::Actions(id.clone());
                    let _ = shell.update(cx, |s, cx| s.open_target(target, window, cx));
                })
                .into_any_element()
        })
        .collect();
    let mut list: Vec<&crate::github::MyPull> = match &view.pulls {
        Pulls::Ready(list) => list.iter().collect(),
        Pulls::Waiting if rows.is_empty() => return loading(Kind::GitHub),
        Pulls::Failed(e) if rows.is_empty() => {
            if e.code() == nexora_core::ErrorCode::GitHubNotConnected {
                return empty(
                    &msg!("github-inbox-connect"),
                    Some(&msg!("github-mine-connectHint")),
                    cx,
                );
            }
            let this = cx.entity().downgrade();
            return div()
                .p(px(12.0))
                .child(ErrorState::new("error-gitHub", e).on_retry(move |_, _, cx| {
                    let _ = this.update(cx, |this, cx| this.load_pulls(true, cx));
                }))
                .into_any_element();
        }
        Pulls::Waiting | Pulls::Failed(_) => Vec::new(),
    };
    // The most pressing reason first; each one keeps its order.
    list.sort_by_key(|m| {
        m.concerns
            .first()
            .and_then(|c| Concern::ALL.iter().position(|o| o == c))
    });
    list.truncate(data::MAX_ROWS);
    rows.extend(list.into_iter().map(|m| {
        let pull = &m.pull;
        let review = m.concerns.contains(&Concern::Review);
        let (icon, color) = pulls::status_look(pull.status(), &theme);
        let key = format!("{}-{}", pull.repository(), pull.number);
        let (shell, opened) = (view.shell.clone(), m.clone());
        line(format!("pull-{key}"), pull.title.clone(), &theme)
            .child(Icon::new(icon).size(IconSize::Sm).color(color))
            .child(names(
                pull.title.clone(),
                Some(format!("{} #{}", pull.repository(), pull.number)),
                &theme,
            ))
            .when(review, |d| {
                d.child(Badge::new(msg!("github-mine-review")).tone(Tone::Info))
            })
            .child(when(format!("pull-when-{key}"), pull.updated_millis(), &theme))
            .on_click(move |_, window, cx| match &opened.project {
                Some(project) => {
                    let subject = OpenSubject(project.clone(), Subjects::Pull(opened.pull.number));
                    let _ = shell.update(cx, |s, cx| s.show_subject(&subject, window, cx));
                }
                None => external::open(&opened.pull.html_url, cx),
            })
            .into_any_element()
    }));
    if rows.is_empty() {
        return empty(
            &msg!("views-dashboard-empty-gitHub"),
            Some(&msg!("views-dashboard-empty-gitHubHint")),
            cx,
        );
    }
    div().flex().flex_col().children(rows).into_any_element()
}

fn pinned_notes(view: &Dashboard, rows: &[nexora_notes::Note], cx: &mut Context<Dashboard>) -> AnyElement {
    if rows.is_empty() {
        return empty(
            &msg!("views-dashboard-empty-pinnedNotes"),
            Some(&msg!("views-dashboard-empty-pinnedNotesHint")),
            cx,
        );
    }
    let theme = cx.global::<Theme>().clone();
    div()
        .flex()
        .flex_col()
        .children(rows.iter().map(|note| {
            let (shell, id) = (view.shell.clone(), uuid::Uuid::parse_str(&note.id).ok());
            line(format!("note-{}", note.id), note.title.clone(), &theme)
                .child(
                    Icon::new(IconName::NotebookPen)
                        .size(IconSize::Sm)
                        .color(theme.palette.text_faint),
                )
                .child(names(note.title.clone(), Some(note.excerpt()), &theme))
                .child(when(format!("note-when-{}", note.id), note.updated_at, &theme))
                .on_click(move |_, window, cx| {
                    if let Some(id) = id {
                        let _ = shell.update(cx, |s, cx| s.run(Action::ShowNote(id), window, cx));
                    }
                })
        }))
        .into_any_element()
}

fn notifications(
    view: &Dashboard,
    rows: &[crate::notifications::Stored],
    cx: &mut Context<Dashboard>,
) -> AnyElement {
    if rows.is_empty() {
        return empty(&msg!("notifications-center-empty"), None, cx);
    }
    let theme = cx.global::<Theme>().clone();
    div()
        .flex()
        .flex_col()
        .children(rows.iter().map(|n| {
            let title = t(&n.title, cx).to_string();
            let details = n.description.as_ref().map(|d| t(d, cx).to_string());
            let (shell, center) = (view.shell.clone(), view.services.notifications.clone());
            let (id, target) = (n.id.clone(), n.target.clone());
            line(format!("notified-{}", n.id), title.clone(), &theme)
                .when(n.read, |d| d.text_color(theme.palette.text_muted))
                .child(crate::views::notifications::severity_icon(n.severity, &theme))
                .child(names(title, details, &theme))
                .child(when(format!("notified-when-{}", n.id), n.created_at, &theme))
                .on_click(move |_, window, cx| {
                    let (center, id) = (center.clone(), id.clone());
                    cx.background_spawn(async move {
                        if let Err(e) = center.set_read(&id, true) {
                            tracing::warn!(error = %e, "cannot mark a notification as read");
                        }
                    })
                    .detach();
                    if let Some(target) = target.clone() {
                        let _ = shell.update(cx, |s, cx| s.open_target(target, window, cx));
                    }
                })
        }))
        .into_any_element()
}

fn terminals(view: &Dashboard, cx: &mut Context<Dashboard>) -> AnyElement {
    let sessions: Vec<_> = view
        .services
        .terminals
        .list()
        .into_iter()
        .filter(|s| !s.is_closed())
        .collect();
    if sessions.is_empty() {
        return empty(
            &msg!("views-dashboard-empty-terminals"),
            Some(&msg!("views-dashboard-empty-terminalsHint")),
            cx,
        );
    }
    let theme = cx.global::<Theme>().clone();
    let titles = view.data.clone();
    div()
        .flex()
        .flex_col()
        .children(sessions.into_iter().map(|s| {
            let project = titles
                .as_ref()
                .and_then(|d| d.projects.iter().find(|p| p.id == s.origin.project_id))
                .map(|p| p.title().to_string());
            let place = project.unwrap_or_else(|| s.dir.display().to_string());
            let (state, tone) = match (s.exit_code(), s.activity()) {
                (Some(code), _) => (
                    msg!("views-dashboard-terminal-exited", code = code),
                    Tone::Neutral,
                ),
                (None, Some(program)) => (
                    msg!("views-dashboard-terminal-running", program = program),
                    Tone::Success,
                ),
                (None, None) => (msg!("views-dashboard-terminal-idle"), Tone::Neutral),
            };
            let shell = view.shell.clone();
            let id = s.id.clone();
            let title = crate::views::terminal::area::tab_title(&s, cx);
            line(format!("terminal-{}", s.id), title.clone(), &theme)
                .on_click(move |_, window, cx| {
                    let _ = shell.update(cx, |sh, cx| sh.show_terminal(&id, window, cx));
                })
                .child(
                    Icon::new(IconName::SquareTerminal)
                        .size(IconSize::Sm)
                        .color(theme.palette.text_faint),
                )
                .child(names(title, Some(place), &theme))
                .child(div().flex_none().child(StatusText::new(tone, state)))
        }))
        .into_any_element()
}

fn shortcuts(view: &Dashboard, snapshot: &Snapshot, cx: &mut Context<Dashboard>) -> AnyElement {
    let list = view.layout.shortcuts().to_vec();
    if list.is_empty() {
        return empty(
            &msg!("views-dashboard-empty-shortcuts"),
            Some(&msg!("views-dashboard-empty-shortcutsHint")),
            cx,
        );
    }
    let theme = cx.global::<Theme>().clone();
    let this = cx.entity().downgrade();
    div()
        .flex()
        .flex_col()
        .children(list.into_iter().enumerate().filter_map(|(i, shortcut)| {
            let (label, icon, action): (String, IconName, Run) = match &shortcut {
                Shortcut::Project(id) => {
                    let p = snapshot.projects.iter().find(|p| &p.id == id)?;
                    let route = project_route(id, ProjectTab::Overview)?;
                    let shell = view.shell.clone();
                    (
                        p.title().to_string(),
                        IconName::Folder,
                        Box::new(move |window, cx| {
                            let _ = shell.update(cx, |s, cx| s.navigate(route, window, cx));
                        }),
                    )
                }
                Shortcut::Command(id) => {
                    let c = snapshot.commands.iter().find(|c| &c.id == id)?;
                    let uuid = uuid::Uuid::parse_str(id).ok()?;
                    let shell = view.shell.clone();
                    (
                        c.name.clone(),
                        IconName::Play,
                        Box::new(move |window, cx| {
                            let _ = shell.update(cx, |s, cx| s.run(Action::RunSaved(uuid), window, cx));
                        }),
                    )
                }
                Shortcut::Note(id) => {
                    let (_, title) = snapshot.note_titles.iter().find(|(n, _)| n == id)?;
                    let uuid = uuid::Uuid::parse_str(id).ok()?;
                    let shell = view.shell.clone();
                    (
                        title.clone(),
                        IconName::NotebookPen,
                        Box::new(move |window, cx| {
                            let _ = shell.update(cx, |s, cx| s.run(Action::ShowNote(uuid), window, cx));
                        }),
                    )
                }
                Shortcut::Url(url) => {
                    let short = url.split_once("://").map_or(url.as_str(), |(_, rest)| rest);
                    let url = url.clone();
                    (
                        short.trim_end_matches('/').to_string(),
                        IconName::ExternalLink,
                        Box::new(move |_, cx| crate::views::github::external::open_web(&url, cx)),
                    )
                }
                Shortcut::Page(id) => {
                    let page = Page::from_id(id)?;
                    let shell = view.shell.clone();
                    (
                        t(&page.label(), cx).to_string(),
                        page.icon(),
                        Box::new(move |window, cx| {
                            let _ = shell.update(cx, |s, cx| s.navigate(Route::of(page), window, cx));
                        }),
                    )
                }
            };
            let this = this.clone();
            let key = format!("shortcut-{i}");
            Some(
                line(key.clone(), label.clone(), &theme)
                    .on_click(move |_, window, cx| action(window, cx))
                    .child(Icon::new(icon).size(IconSize::Sm).color(theme.palette.text_muted))
                    .child(names(label, None, &theme))
                    .child(
                        IconButton::new(
                            SharedString::from(format!("{key}-remove")),
                            IconName::X,
                            msg!("views-dashboard-shortcuts-remove"),
                        )
                        .size(ButtonSize::Xs)
                        .variant(ButtonVariant::Ghost)
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            let shortcut = shortcut.clone();
                            let _ =
                                this.update(cx, |this, cx| this.edit(|l| l.remove_shortcut(&shortcut), cx));
                        }),
                    ),
            )
        }))
        .into_any_element()
}

fn discovery(view: &Dashboard, snapshot: &Snapshot, cx: &mut Context<Dashboard>) -> AnyElement {
    let theme = cx.global::<Theme>().clone();
    let service = &view.services.discovery;
    let status = if service.is_running() {
        let found = service.progress().map_or(0, |p| p.totals.github);
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(Spinner::new().size(IconSize::Sm))
            .child(t(&msg!("views-dashboard-discovery-running", count = found), cx))
            .into_any_element()
    } else if let Some(run) = &snapshot.last_run {
        let at = run.finished_at.unwrap_or(run.started_at);
        let label = match run.status.as_str() {
            "completed" => msg!("views-dashboard-discovery-completed", count = run.repos_found),
            "cancelled" => msg!("views-dashboard-discovery-cancelled"),
            _ => msg!("views-dashboard-discovery-failed"),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(div().text_size(text_px(text::SM.size)).child(t(&label, cx)))
            .child(when(format!("discovery-at-{}", run.id), at, &theme))
            .into_any_element()
    } else {
        div()
            .text_size(text_px(text::SM.size))
            .text_color(theme.palette.text_muted)
            .child(t(&msg!("views-dashboard-discovery-never"), cx))
            .into_any_element()
    };
    let since = snapshot.last_run.as_ref().map_or(i64::MAX, |r| r.started_at);
    let found = data::found_since(&snapshot.projects, since);
    let count = found.len();
    let rows: Vec<&Project> = found.into_iter().take(5).collect();
    div()
        .flex()
        .flex_col()
        .child(div().px(px(12.0)).py(px(10.0)).child(status))
        .when(count > 0, |d| {
            d.child(
                div()
                    .px(px(12.0))
                    .pb(px(4.0))
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_muted)
                    .child(t(
                        &msg!(
                            "views-dashboard-discovery-new",
                            count = i64::try_from(count).unwrap_or(i64::MAX)
                        ),
                        cx,
                    )),
            )
            .children(rows.into_iter().map(|p| {
                line(format!("new-{}", p.id), p.title().to_string(), &theme)
                    .on_click(open_project(view, &p.id, ProjectTab::Overview))
                    .child(language(p, &theme))
                    .child(names(p.title().to_string(), Some(short_path(&p.path)), &theme))
            }))
        })
        .into_any_element()
}

fn getting_started(view: &Dashboard, cx: &mut Context<Dashboard>) -> AnyElement {
    let steps: [(&'static str, IconName, Msg, Action); 3] = [
        (
            "palette.open",
            IconName::Command,
            msg!("commands-palette-open"),
            Action::Palette,
        ),
        (
            "shortcuts.help",
            IconName::Keyboard,
            msg!("commands-shortcuts-help"),
            Action::ShortcutsHelp,
        ),
        (
            "sidebar.customize",
            IconName::Settings,
            msg!("commands-layout-customizeSidebar"),
            Action::CustomizeSidebar,
        ),
    ];
    div()
        .flex()
        .flex_col()
        .pl(px(2.0))
        .pr(px(12.0))
        .children(steps.into_iter().map(|(id, icon, label, action)| {
            let shell = view.shell.clone();
            let keys = keys_of(id, cx);
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    Button::new(id, label)
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .icon(icon)
                        .on_click(move |_, window, cx| {
                            let _ = shell.update(cx, |s, cx| s.run(action, window, cx));
                        }),
                )
                .children(keys.map(KbdSequence::new))
        }))
        .into_any_element()
}

fn build(cx: &mut Context<Dashboard>) -> AnyElement {
    let theme = cx.global::<Theme>().clone();
    let rows: [(Msg, SharedString); 3] = [
        (msg!("views-dashboard-version"), VERSION.into()),
        (msg!("views-dashboard-commit"), COMMIT.into()),
        (msg!("views-dashboard-platform"), platform().into()),
    ];
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .p(px(12.0))
        .children(rows.into_iter().enumerate().map(|(i, (label, value))| {
            let label = t(&label, cx);
            div()
                .id(("build", i))
                .accessible(Role::Label, format!("{label} {value}"))
                .flex()
                .gap(px(16.0))
                .child(
                    div()
                        .w(px(96.0))
                        .text_color(theme.palette.text_faint)
                        .child(label),
                )
                .child(
                    div()
                        .font(nexora_ui::fonts::mono())
                        .text_size(text_px(text::XS.size))
                        .rounded(px(radius::SM))
                        .child(value),
                )
        }))
        .into_any_element()
}
