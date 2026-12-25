//! The Search page (`Ctrl+Shift+F`): everything NEXORA knows, by kind, with
//! a project and a period. Without a kind, the first results of each one;
//! with one, as many as asked.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, AppContext, Context, Entity, Focusable, FontWeight, Global, HighlightStyle,
    InteractiveElement, IntoElement, ParentElement, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, StyledText, Subscription, Task, Window, div, prelude::FluentBuilder,
};
use nexora_core::CancelToken;
use nexora_i18n::Text;
use nexora_i18n::{Msg, msg};
use nexora_projects::Project;
use nexora_search::{Filter, Kind};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::data::{RelativeTime, now_millis};
use nexora_widgets::feedback::{EmptyState, Spinner};
use nexora_widgets::input::SearchInput;
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconName, IconSize};

use crate::commands::Action;
use crate::deep::{self, Deep, Place, Target};
use crate::search::Source;
use crate::startup::Services;

/// Wait after a key before searching.
const DEBOUNCE: Duration = Duration::from_millis(200);
/// Results of each kind when every kind is shown.
const FEW: usize = 5;
/// Results added by "Show more".
const PAGE: usize = 50;
/// Read before the period is applied, for the sources that cannot.
const DATED: usize = 500;
const DAY: i64 = 24 * 60 * 60 * 1000;

/// The kinds of results, in the order of the page.
const KINDS: [Source; 9] = [
    Source::Project,
    Source::Task,
    Source::Note,
    Source::Snippet,
    Source::GitHub,
    Source::File,
    Source::Commit,
    Source::Branch,
    Source::Tool,
];

/// The periods, in days.
const PERIODS: [i64; 4] = [1, 7, 30, 365];

const fn key(source: Source) -> &'static str {
    match source {
        Source::Project => "projects",
        Source::Task => "tasks",
        Source::Note => "notes",
        Source::Snippet => "snippets",
        Source::GitHub => "github",
        Source::File => "files",
        Source::Commit => "commits",
        Source::Branch => "branches",
        Source::Tool => "tools",
        Source::Command | Source::Saved | Source::Setting | Source::Symbol | Source::Name => "",
    }
}

fn period_label(days: i64) -> Msg {
    match days {
        1 => msg!("views-search-period-day"),
        7 => msg!("views-search-period-week"),
        30 => msg!("views-search-period-month"),
        _ => msg!("views-search-period-year"),
    }
}

/// What is searched; kept while NEXORA runs, so that going back from a
/// result shows the same page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Criteria {
    text: String,
    /// `None`: every kind.
    kind: Option<Source>,
    /// Empty: every project.
    project: String,
    /// Changed in the last days; `None`: whenever.
    days: Option<i64>,
}

#[derive(Default)]
struct Last(Criteria);

impl Global for Last {}

/// Where a result leads.
#[derive(Clone, Debug)]
enum Goal {
    Indexed(Kind, String),
    Deep(deep::Found),
}

/// A result.
#[derive(Clone, Debug)]
struct Line {
    title: String,
    /// Matches between `\u{2}` and `\u{3}`.
    detail: String,
    project: String,
    /// Unix milliseconds, 0 without a date.
    at: i64,
    goal: Goal,
}

/// The results of a kind.
#[derive(Clone, Debug)]
struct Group {
    source: Source,
    lines: Vec<Line>,
    /// There are others.
    more: bool,
}

/// The text of `marked` without its marks, and the ranges they were around.
fn unmark(marked: &str) -> (String, Vec<std::ops::Range<usize>>) {
    let (mut out, mut ranges, mut start) = (String::with_capacity(marked.len()), Vec::new(), None);
    for c in marked.chars() {
        match c {
            '\u{2}' => start = Some(out.len()),
            '\u{3}' => ranges.extend(start.take().map(|s| s..out.len())),
            // One line: the excerpt of a note keeps its line breaks.
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    (out, ranges)
}

/// Reads one kind of the full text index.
fn indexed(
    index: &nexora_search::Index,
    kind: Kind,
    criteria: &Criteria,
    since: i64,
    limit: usize,
    projects: &[Project],
) -> Vec<Line> {
    let filter = Filter {
        kind,
        project: &criteria.project,
        since,
        limit,
    };
    let found = index.page(&criteria.text, &filter).unwrap_or_else(|e| {
        tracing::warn!(error = %e, "full text search failed");
        Vec::new()
    });
    found
        .into_iter()
        .map(|(f, at)| {
            let project = projects.iter().find(|p| p.id == f.project);
            Line {
                title: f.title,
                // A project says where it is, the others where they belong.
                detail: match project {
                    Some(p) if kind == Kind::Project => p.path.clone(),
                    _ => f.excerpt,
                },
                project: match project {
                    Some(p) if kind != Kind::Project => p.title().to_string(),
                    _ => String::new(),
                },
                at,
                goal: Goal::Indexed(kind, f.id),
            }
        })
        .collect()
}

/// The projects whose files and repositories are searched: the one chosen,
/// or the favourites and the last opened.
fn places(projects: &[Project], chosen: &str) -> Vec<Place> {
    if chosen.is_empty() {
        deep::recent_places(projects)
    } else {
        projects
            .iter()
            .filter(|p| p.id == chosen)
            .map(|p| Place {
                id: p.id.clone(),
                title: p.title().to_string(),
            })
            .collect()
    }
}

/// The results of one source.
fn read(
    services: &Services,
    deep: &Deep,
    projects: &[Project],
    criteria: &Criteria,
    source: Source,
    limit: usize,
    cancel: &CancelToken,
) -> Option<Group> {
    let since = criteria.days.map_or(0, |d| now_millis() - d * DAY);
    let mut lines = match source {
        Source::Project | Source::Task | Source::Note | Source::Snippet => {
            let kind = match source {
                Source::Project => Kind::Project,
                Source::Task => Kind::Task,
                Source::Note => Kind::Note,
                _ => Kind::Snippet,
            };
            indexed(&services.search, kind, criteria, since, limit + 1, projects)
        }
        // They have no date.
        Source::File | Source::Tool if since > 0 => Vec::new(),
        Source::Tool if !criteria.project.is_empty() => Vec::new(),
        _ => {
            let max = if since > 0 { DATED } else { limit + 1 };
            deep.of(
                source,
                &places(projects, &criteria.project),
                &criteria.text,
                max,
                cancel,
            )
            .into_iter()
            .filter(|f| f.at >= since)
            .filter(|f| {
                source != Source::GitHub || criteria.project.is_empty() || f.place.id == criteria.project
            })
            .map(|f| Line {
                title: f.title.clone(),
                detail: f.detail.clone(),
                project: f.place.title.clone(),
                at: f.at,
                goal: Goal::Deep(f),
            })
            .collect()
        }
    };
    let more = lines.len() > limit;
    lines.truncate(limit);
    (!lines.is_empty()).then_some(Group { source, lines, more })
}

/// A search in progress; dropped, it stops.
struct Running {
    cancel: CancelToken,
    _task: Task<()>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// The Search page.
pub struct SearchView {
    services: Arc<Services>,
    deep: Deep,
    projects: Arc<Vec<Project>>,
    criteria: Criteria,
    limit: usize,
    groups: Vec<Group>,
    running: Option<Running>,
    input: Entity<SearchInput>,
    kind: Entity<Select>,
    project: Entity<Select>,
    period: Entity<Select>,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for SearchView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SearchView").finish_non_exhaustive()
    }
}

/// The value of a filter that keeps everything.
const ANY: &str = "any";

impl SearchView {
    /// The page, on what was searched last.
    pub fn new(services: Arc<Services>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let criteria = cx.default_global::<Last>().0.clone();
        let input = cx.new(|cx| {
            SearchInput::new(
                msg!("views-search-field"),
                msg!("views-search-placeholder"),
                window,
                cx,
            )
        });
        input.update(cx, |i, cx| {
            i.input()
                .clone()
                .update(cx, |i, cx| i.set_text(&criteria.text, window, cx));
        });
        window.focus(&input.focus_handle(cx), cx);
        let kind = cx.new(|cx| {
            let mut options = vec![SelectOption::new(ANY, msg!("views-search-kind-any"))];
            options.extend(
                KINDS
                    .into_iter()
                    .filter(|k| services.extensions.searches(*k))
                    .map(|k| SelectOption::new(key(k), crate::palette::source_title(k))),
            );
            let value = criteria.kind.map_or(ANY, key);
            Select::new(
                "search-kind",
                msg!("views-search-kind"),
                options,
                Some(value.into()),
                cx,
            )
        });
        let project = cx.new(|cx| {
            let options = vec![SelectOption::new(ANY, msg!("views-search-project-any"))];
            Select::new(
                "search-project",
                msg!("views-search-project"),
                options,
                Some(ANY.into()),
                cx,
            )
            .searchable()
        });
        let period = cx.new(|cx| {
            let mut options = vec![SelectOption::new(ANY, msg!("views-search-period-any"))];
            options.extend(PERIODS.map(|d| SelectOption::new(d.to_string(), period_label(d))));
            let value = criteria.days.map_or_else(|| ANY.to_string(), |d| d.to_string());
            Select::new(
                "search-period",
                msg!("views-search-period"),
                options,
                Some(value.into()),
                cx,
            )
        });
        let subscriptions = vec![
            cx.subscribe(&input, |this: &mut Self, _, e: &Changed, cx| {
                let text = e.0.trim().to_string();
                this.change(|c| c.text = text, DEBOUNCE, cx);
            }),
            cx.subscribe(&kind, |this: &mut Self, _, e: &SelectChanged, cx| {
                let kind = KINDS.into_iter().find(|k| key(*k) == e.0.as_ref());
                this.change(|c| c.kind = kind, Duration::ZERO, cx);
            }),
            cx.subscribe(&project, |this: &mut Self, _, e: &SelectChanged, cx| {
                let id = if e.0.as_ref() == ANY {
                    String::new()
                } else {
                    e.0.to_string()
                };
                this.change(|c| c.project = id, Duration::ZERO, cx);
            }),
            cx.subscribe(&period, |this: &mut Self, _, e: &SelectChanged, cx| {
                let days = e.0.parse().ok();
                this.change(|c| c.days = days, Duration::ZERO, cx);
            }),
        ];
        let mut this = Self {
            deep: Deep::of_services(&services),
            services,
            projects: Arc::default(),
            limit: PAGE,
            criteria,
            groups: Vec::new(),
            running: None,
            input,
            kind,
            project,
            period,
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        };
        this.load_projects(cx);
        this
    }

    fn load_projects(&mut self, cx: &mut Context<Self>) {
        let projects = self.services.projects.clone();
        let task = cx.background_spawn(async move { projects.catalogue() });
        cx.spawn(async move |this, cx| {
            let list = task.await.unwrap_or_else(|e| {
                tracing::warn!(error = %e, "cannot read the projects");
                Vec::new()
            });
            let _ = this.update(cx, |this, cx| {
                let mut named: Vec<(String, String)> = list
                    .iter()
                    .map(|p| (p.id.clone(), p.title().to_string()))
                    .collect();
                named.sort_by_key(|(_, title)| title.to_lowercase());
                // The project of the last search may be gone.
                if !named.iter().any(|(id, _)| *id == this.criteria.project) {
                    this.criteria.project.clear();
                }
                let value = if this.criteria.project.is_empty() {
                    ANY.to_string()
                } else {
                    this.criteria.project.clone()
                };
                this.project.update(cx, |s, cx| {
                    let mut options = vec![SelectOption::new(ANY, msg!("views-search-project-any"))];
                    options.extend(
                        named
                            .into_iter()
                            .map(|(id, title)| SelectOption::new(id, Text::data(title))),
                    );
                    s.set_options(options, cx);
                    s.set_value(Some(value.into()), cx);
                });
                this.projects = Arc::new(list);
                this.search(Duration::ZERO, cx);
            });
        })
        .detach();
    }

    fn change(&mut self, change: impl FnOnce(&mut Criteria), wait: Duration, cx: &mut Context<Self>) {
        let before = self.criteria.clone();
        change(&mut self.criteria);
        if self.criteria == before {
            return;
        }
        self.limit = PAGE;
        cx.set_global(Last(self.criteria.clone()));
        self.search(wait, cx);
    }

    /// Searches after `wait`; the search before stops. What is shown stays
    /// until the first results.
    fn search(&mut self, wait: Duration, cx: &mut Context<Self>) {
        self.running = None;
        if self.criteria.text.is_empty() {
            self.groups.clear();
            cx.notify();
            return;
        }
        let mut sources: Vec<Source> = self.criteria.kind.map_or_else(|| KINDS.to_vec(), |k| vec![k]);
        sources.retain(|s| self.services.extensions.searches(*s));
        let limit = if self.criteria.kind.is_some() {
            self.limit
        } else {
            FEW
        };
        let (services, deep) = (self.services.clone(), self.deep.clone());
        let (projects, criteria) = (self.projects.clone(), self.criteria.clone());
        let cancel = CancelToken::new();
        let token = cancel.clone();
        let task = cx.spawn(async move |this, cx| {
            if !wait.is_zero() {
                cx.background_executor().timer(wait).await;
            }
            let mut first = true;
            for source in sources {
                let (services, deep, projects) = (services.clone(), deep.clone(), projects.clone());
                let (criteria, token) = (criteria.clone(), token.clone());
                let group = cx
                    .background_spawn(async move {
                        read(&services, &deep, &projects, &criteria, source, limit, &token)
                    })
                    .await;
                let updated = this.update(cx, |this, cx| {
                    if std::mem::take(&mut first) {
                        this.groups.clear();
                    }
                    this.groups.extend(group);
                    cx.notify();
                });
                if updated.is_err() {
                    return;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.running = None;
                cx.notify();
            });
        });
        self.running = Some(Running { cancel, _task: task });
        cx.notify();
    }

    /// Shows one kind only.
    fn show_kind(&mut self, source: Source, cx: &mut Context<Self>) {
        self.kind
            .update(cx, |s, cx| s.set_value(Some(key(source).into()), cx));
        self.scroll.scroll_to_item(0);
        self.change(|c| c.kind = Some(source), Duration::ZERO, cx);
    }

    fn open(&self, goal: &Goal, window: &mut Window, cx: &mut Context<Self>) {
        let (kind, id) = match goal {
            Goal::Deep(found) => return crate::shell::open_found(found, window, cx),
            Goal::Indexed(kind, id) => (*kind, id),
        };
        let action = match kind {
            Kind::Project => crate::views::projects::project::route_of(&self.services, id).map(Action::Go),
            Kind::Task => uuid::Uuid::parse_str(id).ok().map(Action::ShowTask),
            Kind::Note => uuid::Uuid::parse_str(id).ok().map(Action::ShowNote),
            Kind::Snippet => uuid::Uuid::parse_str(id).ok().map(Action::ShowSnippet),
        };
        if let Some(action) = action {
            crate::shell::run_action(action, window, cx);
        }
    }

    fn line(line: &Line, source: Source, i: usize, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let goal = line.goal.clone();
        let id = SharedString::from(format!("found-{}-{i}", key(source)));
        let (detail, matches) = unmark(&line.detail);
        let bold = HighlightStyle {
            color: Some(p.text.into()),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..HighlightStyle::default()
        };
        div()
            .id(id.clone())
            .accessible(Role::Button, line.title.clone())
            .tab_index(0)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.0))
            .min_h(px(nexora_ui::scale::row(32.0)))
            .px(px(16.0))
            .py(px(4.0))
            .hover(|s| s.bg(p.surface_hover))
            .focus_visible(|s| s.bg(p.surface_hover))
            .cursor_pointer()
            .child(
                Icon::new(icon(source, &line.goal))
                    .size(IconSize::Sm)
                    .color(p.text_muted),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(text_px(text::SM.size))
                            .child(line.title.clone()),
                    )
                    .when(!detail.is_empty(), |d| {
                        d.child(
                            div()
                                .truncate()
                                .text_size(text_px(text::XS.size))
                                .text_color(p.text_muted)
                                .child(
                                    StyledText::new(detail)
                                        .with_highlights(matches.into_iter().map(|r| (r, bold))),
                                ),
                        )
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .max_w(px(220.0))
                    .truncate()
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_muted)
                    .child(line.project.clone()),
            )
            .child(
                div()
                    .w(px(110.0))
                    .flex()
                    .flex_none()
                    .justify_end()
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_faint)
                    .when(line.at > 0, |d| {
                        d.child(RelativeTime::new(SharedString::from(format!("{id}-at")), line.at))
                    }),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.open(&goal, window, cx)))
            .into_any_element()
    }

    fn group(&self, group: &Group, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let source = group.source;
        let alone = self.criteria.kind.is_some();
        let title = t(&crate::palette::source_title(source), cx);
        let more = group.more.then(|| {
            let label = if alone {
                msg!("views-search-more")
            } else {
                msg!("views-search-all")
            };
            Button::new(SharedString::from(format!("search-more-{}", key(source))), label)
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.criteria.kind.is_some() {
                        this.limit += PAGE;
                        this.search(Duration::ZERO, cx);
                    } else {
                        this.show_kind(source, cx);
                    }
                }))
        });
        div()
            .flex()
            .flex_col()
            .flex_none()
            .pb(px(8.0))
            .child(
                div()
                    .id(SharedString::from(format!("search-group-{}", key(source))))
                    .accessible(Role::Heading, title.clone())
                    .flex()
                    .items_center()
                    .h(px(nexora_ui::scale::row(32.0)))
                    .px(px(16.0))
                    .text_size(text_px(text::XS.size))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_muted)
                    .child(title),
            )
            .children(
                group
                    .lines
                    .iter()
                    .enumerate()
                    .map(|(i, line)| Self::line(line, source, i, theme, cx))
                    .collect::<Vec<_>>(),
            )
            .when_some(more, |d, more| d.child(div().flex().px(px(29.0)).child(more)))
            .into_any_element()
    }

    /// Which projects the files and repositories are read from.
    fn note(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let limited = self.criteria.project.is_empty()
            && self
                .criteria
                .kind
                .is_none_or(|k| matches!(k, Source::File | Source::Commit | Source::Branch));
        limited.then(|| {
            div()
                .flex_none()
                .px(px(16.0))
                .py(px(8.0))
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_faint)
                .child(t(&msg!("views-search-places"), cx))
                .into_any_element()
        })
    }

    fn body(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let centred = |child: AnyElement| {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .child(child)
                .into_any_element()
        };
        if self.criteria.text.is_empty() {
            return centred(
                EmptyState::new(IconName::Search, msg!("views-search-start"))
                    .description(msg!("views-search-startHint"))
                    .into_any_element(),
            );
        }
        if self.groups.is_empty() {
            return centred(if self.running.is_some() {
                Spinner::new().into_any_element()
            } else {
                EmptyState::new(IconName::SearchX, msg!("views-search-none"))
                    .description(msg!("views-search-noneHint"))
                    .into_any_element()
            });
        }
        div()
            .id("search-results")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .py(px(4.0))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(
                self.groups
                    .iter()
                    .map(|g| self.group(g, theme, cx))
                    .collect::<Vec<_>>(),
            )
            .children(self.note(theme, cx))
            .scrollbar()
            .into_any_element()
    }
}

const fn icon(source: Source, goal: &Goal) -> IconName {
    match source {
        Source::Project => IconName::FolderGit2,
        Source::Task => IconName::ListTodo,
        Source::Note => IconName::NotebookPen,
        Source::Snippet => IconName::Braces,
        Source::Commit => IconName::GitCommitHorizontal,
        Source::Branch => IconName::GitBranch,
        Source::Tool => IconName::FileKey,
        Source::GitHub => match goal {
            Goal::Deep(f) => f.target.icon(),
            Goal::Indexed(..) => IconName::GitPullRequest,
        },
        _ => IconName::File,
    }
}

impl Target {
    /// Its icon.
    #[must_use]
    pub const fn icon(&self) -> IconName {
        match self {
            Target::File(_) => IconName::File,
            Target::Commit(_) => IconName::GitCommitHorizontal,
            Target::Branch(_) => IconName::GitBranch,
            Target::Pull(..) => IconName::GitPullRequest,
            Target::Issue(..) => IconName::CircleDot,
            Target::Tool(_) => IconName::FileKey,
            Target::Name(..) => IconName::Braces,
        }
    }
}

impl Render for SearchView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let busy = self.running.is_some() && !self.groups.is_empty();
        div()
            .id("search-view")
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(ViewHeader::new(IconName::Search, msg!("shell-nav-search")))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .flex_none()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(16.0))
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .child(div().w(px(360.0)).child(self.input.clone()))
                    .child(div().w(px(170.0)).child(self.kind.clone()))
                    .child(div().w(px(220.0)).child(self.project.clone()))
                    .child(div().w(px(180.0)).child(self.period.clone()))
                    .when(busy, |d| d.child(Spinner::new())),
            )
            .child(self.body(&theme, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_become_ranges_of_one_line() {
        let (text, ranges) = unmark("a \u{2}é\u{3}b\n\u{2}c\u{3}");
        assert_eq!(text, "a éb c");
        assert_eq!(ranges, [2..4, 6..7]);
        assert_eq!(unmark("\u{3}x\u{2}"), ("x".to_string(), Vec::new()));
    }

    #[test]
    fn every_kind_has_its_own_key() {
        let keys: std::collections::HashSet<_> = KINDS.into_iter().map(key).collect();
        assert_eq!(keys.len(), KINDS.len());
        assert!(!keys.contains("") && !keys.contains(ANY));
    }
}
