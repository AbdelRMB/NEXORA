//! The command palette (Ctrl+K): commands, saved commands and projects,
//! grouped by source, with prefixes (`>` commands, `p:` projects…), the
//! recent choices first when nothing is typed, and the details of the
//! selected result at the bottom. The files, the commits and the branches
//! come a moment later, under the others: they never move a result.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, Focusable, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Role, ScrollHandle, StatefulInteractiveElement, Styled,
    Subscription, Task, Window, div, prelude::FluentBuilder,
};
use nexora_core::CancelToken;
use nexora_i18n::{Msg, msg};
use nexora_projects::Project;
use nexora_settings::definitions;
use nexora_snippets::Snippet;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, TextInput};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::code::{Symbol, outline};
use nexora_widgets::data::now_millis;
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::kbd::KbdSequence;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::tech_icon::TechIcon;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use crate::commands::{Action, Command, rank};
use crate::deep::{self, Deep};
use crate::dialogs::{DialogDone, scrim};
use crate::nav::{ProjectTab, Route};
use crate::search::{self, Frecency, Hit, Query, Scope, Source};
use crate::startup::Services;
use crate::views::projects::catalog::{Criteria, Sort, SortKey, filter_projects, short_path, sort_rows};
use crate::views::projects::cells::highlighted;
use crate::views::settings_generic;

/// Wait after a key before searching.
const DEBOUNCE: Duration = Duration::from_millis(60);
/// Wait after the quick results before reading the disk and running git.
const DEEP_DELAY: Duration = Duration::from_millis(120);
/// Last commits of the projects listed: alone, and among the others.
const MAX_LAST_COMMITS: (usize, usize) = (30, 4);
/// Searches proposed when nothing is typed.
const MAX_SEARCHES: usize = 5;
/// Settings listed among other results, at most.
const MAX_SETTINGS: usize = 6;
/// Projects listed, at most.
const MAX_PROJECTS: usize = 50;
/// Snippets listed, at most.
const MAX_SNIPPETS: usize = 50;
/// Recent choices shown when nothing is typed.
const MAX_RECENT: usize = 6;
/// Tasks and notes listed, at most.
const MAX_INDEXED: usize = 30;
/// Symbols of a project listed, at most.
const MAX_NAMES: usize = 100;

/// A result.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Item {
    /// Index into the commands.
    Command(usize),
    /// Index into the projects.
    Project(usize),
    /// Index into the snippets.
    Snippet(usize),
    /// Index into the tasks and notes found in the full text index.
    Found(usize),
    /// The key of a setting.
    Setting(&'static str),
    /// Index into the files, commits and branches found.
    Deep(usize),
    /// Index into the symbols of the file shown.
    Symbol(usize),
    /// A text searched before.
    Search(String),
}

/// A line of the list.
#[derive(Clone, Debug)]
struct Row {
    item: Item,
    /// Matched characters of the title.
    matched: Vec<usize>,
}

/// A search of the files and repositories; dropped, it stops.
struct Running {
    cancel: CancelToken,
    _task: Task<()>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// The palette.
pub struct Palette {
    services: Arc<Services>,
    shown_project: String,
    input: Entity<TextInput>,
    commands: Rc<Vec<Command>>,
    projects: Vec<Project>,
    /// The projects of the active workspace, ranked higher; `None`: all.
    members: Option<std::collections::HashSet<String>>,
    snippets: Vec<Snippet>,
    /// Tasks and notes of the full text index, for the text typed.
    found: Vec<nexora_search::Found>,
    deep: Deep,
    /// Files, commits and branches, for the text typed.
    deep_found: Vec<deep::Found>,
    /// The symbols of the file shown.
    symbols: Vec<Symbol>,
    running: Option<Running>,
    frecency: Frecency,
    groups: Vec<(Msg, Vec<Row>)>,
    query: Query,
    active: usize,
    scroll: ScrollHandle,
    pending: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for Palette {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Palette")
            .field("query", &self.query)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<DialogDone> for Palette {}

fn command_key(c: &Command) -> String {
    format!("command:{}", c.id)
}

fn project_key(p: &Project) -> String {
    format!("project:{}", p.id)
}

fn found_key(f: &nexora_search::Found) -> String {
    format!("{}:{}", f.kind.key(), f.id)
}

fn snippet_key(s: &Snippet) -> String {
    format!("snippet:{}", s.id)
}

fn source_of(c: &Command) -> Source {
    if c.id.starts_with("terminal.run.") {
        Source::Saved
    } else {
        Source::Command
    }
}

pub(crate) fn source_title(source: Source) -> Msg {
    match source {
        Source::Command => msg!("commands-palette-groups-commands"),
        Source::Saved => msg!("commands-palette-groups-saved"),
        Source::Project => msg!("commands-palette-groups-projects"),
        Source::Snippet => msg!("commands-palette-groups-snippets"),
        Source::Task => msg!("commands-palette-groups-tasks"),
        Source::Note => msg!("commands-palette-groups-notes"),
        Source::Setting => msg!("commands-palette-groups-settings"),
        Source::File => msg!("commands-palette-groups-files"),
        Source::Branch => msg!("commands-palette-groups-branches"),
        Source::Commit => msg!("commands-palette-groups-commits"),
        Source::GitHub => msg!("commands-palette-groups-github"),
        Source::Tool => msg!("commands-palette-groups-tools"),
        Source::Symbol => msg!("commands-palette-groups-symbols"),
        Source::Name => msg!("commands-palette-groups-names"),
    }
}

impl Palette {
    /// Opens the palette over `commands` and the catalogue (read in the
    /// background), the focus in its search field. `shown_project` ranks
    /// that project higher; `scope` is the filter chosen first.
    pub fn new(
        services: Arc<Services>,
        commands: Rc<Vec<Command>>,
        shown_project: String,
        scope: Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            TextInput::new(
                msg!("commands-palette-label"),
                msg!("commands-palette-placeholder"),
                cx,
            )
        });
        if scope != Scope::All {
            input.update(cx, |i, cx| i.set_text(scope.prefix(), window, cx));
        }
        let changed = cx.subscribe(&input, |this: &mut Self, _, _: &Changed, cx| this.search_soon(cx));
        nexora_widgets::dialog::open(vec![input.focus_handle(cx)], window, cx);
        let (projects, snippets) = (services.projects.clone(), services.snippets.clone());
        let task = cx.background_spawn(async move { (projects.catalogue(), snippets.list()) });
        cx.spawn(async move |this, cx| {
            let (catalogue, snippets) = task.await;
            let _ = this.update(cx, |this, cx| {
                match catalogue {
                    Ok(list) => {
                        this.members = this.services.workspaces.members(&list);
                        this.projects = list;
                    }
                    Err(e) => tracing::warn!(error = %e, "cannot read the projects"),
                }
                match snippets {
                    Ok(list) => this.snippets = list,
                    Err(e) => tracing::warn!(error = %e, "cannot read the snippets"),
                }
                this.search(cx);
            });
        })
        .detach();
        let frecency = Frecency::load(&search::file(&services.paths.data));
        let deep = Deep::of_services(&services);
        let mut palette = Self {
            services,
            shown_project,
            input,
            commands,
            projects: Vec::new(),
            members: None,
            snippets: Vec::new(),
            found: Vec::new(),
            deep,
            deep_found: Vec::new(),
            symbols: Vec::new(),
            running: None,
            frecency,
            groups: Vec::new(),
            query: search::parse(""),
            active: 0,
            scroll: ScrollHandle::new(),
            pending: None,
            _subscriptions: vec![changed],
        };
        palette.search(cx);
        palette
    }

    /// Reads the symbols of the file shown: its text and its language.
    pub fn read_symbols(&mut self, text: String, language: String, cx: &mut Context<Self>) {
        let task = cx.background_spawn(async move { outline(&text, &language) });
        cx.spawn(async move |this, cx| {
            let symbols = task.await;
            let _ = this.update(cx, |this, cx| {
                this.symbols = symbols;
                if this.query.scope == Scope::Symbols {
                    this.search(cx);
                }
            });
        })
        .detach();
    }

    /// The titles of the results, in order (tests).
    #[must_use]
    pub fn result_count(&self) -> usize {
        self.groups.iter().map(|(_, rows)| rows.len()).sum()
    }

    fn rows(&self) -> impl Iterator<Item = &Row> {
        self.groups.iter().flat_map(|(_, rows)| rows.iter())
    }

    fn search_soon(&mut self, cx: &mut Context<Self>) {
        self.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            let _ = this.update(cx, |this, cx| {
                this.pending = None;
                this.search(cx);
            });
        }));
    }

    /// Searches now with the text typed.
    fn search(&mut self, cx: &mut Context<Self>) {
        self.pending = None;
        let query = search::parse(self.input.read(cx).text());
        self.found = self.indexed(&query);
        self.groups = if query.text.is_empty() {
            self.browse(query.scope, cx)
        } else {
            self.find(&query, cx)
        };
        self.search_deep(&query, cx);
        self.query = query;
        self.active = 0;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    /// Starts the search of the files, commits and branches; the one before
    /// stops.
    fn search_deep(&mut self, query: &Query, cx: &mut Context<Self>) {
        self.running = None;
        self.deep_found.clear();
        if query.scope == Scope::Symbols && !query.text.is_empty() {
            self.search_names(&query.text, cx);
            return;
        }
        // Without the catalogue there is nowhere to search yet.
        if !Deep::wanted(query) || self.projects.is_empty() {
            return;
        }
        let places = deep::places(&self.projects, &self.shown_project);
        let mut last = Vec::new();
        if query.scope.includes(Source::Commit) {
            let max = if query.scope == Scope::Commits {
                MAX_LAST_COMMITS.0
            } else {
                MAX_LAST_COMMITS.1
            };
            last = deep::last_commits(&self.projects, &query.text, max);
        }
        let (deep, query, cancel) = (self.deep.clone(), query.clone(), CancelToken::new());
        let token = cancel.clone();
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEEP_DELAY).await;
            let search = cx.background_spawn(async move { deep.search(&places, &query, &token) });
            let mut found = search.await;
            // The project searched already gave its last commit.
            last.retain(|l| {
                !found
                    .iter()
                    .any(|f| f.place.id == l.place.id && f.source() == Source::Commit)
            });
            found.append(&mut last);
            let _ = this.update(cx, |this, cx| this.add_deep(found, cx));
        });
        self.running = Some(Running { cancel, _task: task });
    }

    /// Asks the language servers of the project shown for its symbols.
    fn search_names(&mut self, text: &str, cx: &mut Context<Self>) {
        let (help, project, text) = (
            self.services.code_help.clone(),
            self.shown_project.clone(),
            text.to_string(),
        );
        if help.allowed(&project) != Some(true) {
            return;
        }
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEEP_DELAY).await;
            let names = help.symbols(&project, &text).await;
            let found = names
                .into_iter()
                .filter_map(|s| {
                    let path = help.inside(&project, &s.location.path)?;
                    let at = s.location.range.start;
                    Some(deep::Found {
                        place: deep::Place {
                            id: project.clone(),
                            title: path.clone(),
                        },
                        target: deep::Target::Name(path, at.line + 1, at.unit + 1),
                        title: s.name,
                        detail: s.container,
                        at: 0,
                    })
                })
                .take(MAX_NAMES)
                .collect();
            let _ = this.update(cx, |this, cx| this.add_deep(found, cx));
        });
        self.running = Some(Running {
            cancel: CancelToken::new(),
            _task: task,
        });
    }

    /// Adds the files, commits and branches found under the other results.
    fn add_deep(&mut self, found: Vec<deep::Found>, cx: &mut Context<Self>) {
        for (i, f) in found.iter().enumerate() {
            let title = source_title(f.source());
            let row = Row {
                item: Item::Deep(i),
                matched: Vec::new(),
            };
            match self.groups.iter_mut().find(|(t, _)| t.key() == title.key()) {
                Some((_, rows)) => rows.push(row),
                None => self.groups.push((title, vec![row])),
            }
        }
        self.deep_found = found;
        self.running = None;
        cx.notify();
    }

    /// The settings found by `text`, all of them without one.
    fn settings(&self, text: &str, cx: &Context<Self>) -> Vec<&'static str> {
        let definitions: Vec<_> = self.services.settings.schema().copied().collect();
        if text.is_empty() {
            return definitions.iter().filter(|d| !d.hidden).map(|d| d.key).collect();
        }
        settings_generic::search(&definitions, text, |m| t(m, cx).to_string())
            .into_iter()
            .map(|d| d.key)
            .collect()
    }

    /// The tasks and notes of the full text index for `query`.
    fn indexed(&self, query: &Query) -> Vec<nexora_search::Found> {
        use nexora_search::Kind;
        let kinds: Vec<Kind> = [(Source::Task, Kind::Task), (Source::Note, Kind::Note)]
            .into_iter()
            .filter(|(s, _)| query.scope.includes(*s) && self.services.extensions.searches(*s))
            .map(|(_, k)| k)
            .collect();
        if query.text.is_empty() || kinds.is_empty() {
            return Vec::new();
        }
        self.services
            .search
            .search(&query.text, &kinds, MAX_INDEXED)
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "full text search failed");
                Vec::new()
            })
    }

    /// Nothing typed: the recent choices, then the commands by group (or
    /// the projects last opened first).
    fn browse(&self, scope: Scope, cx: &Context<Self>) -> Vec<(Msg, Vec<Row>)> {
        let mut groups: Vec<(Msg, Vec<Row>)> = Vec::new();
        let row = |item| Row {
            item,
            matched: Vec::new(),
        };
        if scope == Scope::All {
            let now = now_millis();
            let recent: Vec<Row> = self
                .frecency
                .recent(now)
                .into_iter()
                .filter_map(|key| {
                    if let Some(id) = key.strip_prefix("command:") {
                        self.commands.iter().position(|c| c.id == id).map(Item::Command)
                    } else if let Some(id) = key.strip_prefix("snippet:") {
                        self.snippets.iter().position(|s| s.id == id).map(Item::Snippet)
                    } else {
                        let id = key.strip_prefix("project:")?;
                        self.projects.iter().position(|p| p.id == id).map(Item::Project)
                    }
                })
                .take(MAX_RECENT)
                .map(row)
                .collect();
            if !recent.is_empty() {
                groups.push((msg!("commands-palette-groups-recent"), recent));
            }
            if self.services.settings.bool(definitions::SEARCH_HISTORY) {
                let searches = self.frecency.searches().iter().take(MAX_SEARCHES);
                let searches: Vec<Row> = searches.map(|s| row(Item::Search(s.clone()))).collect();
                if !searches.is_empty() {
                    groups.push((msg!("commands-palette-groups-searches"), searches));
                }
            }
        }
        if scope == Scope::Projects {
            let mut order: Vec<usize> = (0..self.projects.len()).collect();
            order.sort_by_key(|i| std::cmp::Reverse(self.projects[*i].last_opened_at));
            order.truncate(MAX_PROJECTS);
            groups.push((
                source_title(Source::Project),
                order.into_iter().map(|i| row(Item::Project(i))).collect(),
            ));
        } else if scope == Scope::Snippets {
            let mut order: Vec<usize> = (0..self.snippets.len()).collect();
            order.sort_by_key(|i| {
                let s = &self.snippets[*i];
                std::cmp::Reverse(s.updated_at.max(s.used_at.unwrap_or(0)))
            });
            order.truncate(MAX_SNIPPETS);
            if !order.is_empty() {
                groups.push((
                    source_title(Source::Snippet),
                    order.into_iter().map(|i| row(Item::Snippet(i))).collect(),
                ));
            }
        } else if scope == Scope::Symbols {
            // In the order of the file.
            let rows: Vec<Row> = (0..self.symbols.len()).map(|i| row(Item::Symbol(i))).collect();
            if !rows.is_empty() {
                groups.push((source_title(Source::Symbol), rows));
            }
        } else if scope == Scope::Settings {
            let rows = self.settings("", cx).into_iter().map(|k| row(Item::Setting(k)));
            groups.push((source_title(Source::Setting), rows.collect()));
        } else if scope.includes(Source::Command) {
            for (i, command) in self.commands.iter().enumerate() {
                let title = command.group.clone();
                match groups.last_mut() {
                    Some((last, rows)) if last.key() == title.key() && !rows.is_empty() && i > 0 => {
                        rows.push(row(Item::Command(i)));
                    }
                    _ => groups.push((title, vec![row(Item::Command(i))])),
                }
            }
        }
        groups
    }

    /// Something typed: every source in scope, ranked and grouped.
    #[allow(clippy::too_many_lines, reason = "one block per source")]
    fn find(&self, query: &Query, cx: &Context<Self>) -> Vec<(Msg, Vec<Row>)> {
        let now = now_millis();
        let mut hits: Vec<Hit<Row>> = Vec::new();
        if query.scope.includes(Source::Command) {
            let texts: Vec<String> = self
                .commands
                .iter()
                .map(|c| {
                    let mut text = t(&c.title, cx).to_string();
                    for word in c.keywords {
                        text.push(' ');
                        text.push_str(word);
                    }
                    text
                })
                .collect();
            let found = rank(&texts, &query.text);
            let count = found.len();
            for (position, i) in found.into_iter().enumerate() {
                let command = &self.commands[i];
                let source = source_of(command);
                if !query.scope.includes(source) {
                    continue;
                }
                let title = t(&command.title, cx);
                let base = search::base_score(&title, &query.text, position, count);
                hits.push(Hit {
                    source,
                    score: search::final_score(base, self.frecency.score(&command_key(command), now), false),
                    item: Row {
                        item: Item::Command(i),
                        matched: Vec::new(),
                    },
                });
            }
        }
        if query.scope.includes(Source::Project) {
            let criteria = Criteria {
                text: query.text.clone(),
                ..Criteria::default()
            };
            let mut rows = filter_projects(&self.projects, &criteria, 0);
            sort_rows(
                &mut rows,
                &self.projects,
                Sort {
                    key: SortKey::Opened,
                    descending: true,
                },
                true,
            );
            rows.truncate(MAX_PROJECTS);
            let count = rows.len();
            for (position, row) in rows.into_iter().enumerate() {
                let project = &self.projects[row.index];
                let base = search::base_score(project.title(), &query.text, position, count);
                hits.push(Hit {
                    source: Source::Project,
                    score: search::final_score(
                        base,
                        self.frecency.score(&project_key(project), now),
                        project.id == self.shown_project,
                    ) + search::workspace_bonus(self.members.as_ref(), &project.id),
                    item: Row {
                        item: Item::Project(row.index),
                        matched: row.matched.title,
                    },
                });
            }
        }
        if query.scope.includes(Source::Snippet) && self.services.extensions.searches(Source::Snippet) {
            self.find_snippets(&query.text, now, &mut hits);
        }
        if query.scope.includes(Source::Setting) {
            let mut keys = self.settings(&query.text, cx);
            if query.scope == Scope::All {
                keys.truncate(MAX_SETTINGS);
            }
            let count = keys.len();
            hits.extend(keys.into_iter().enumerate().map(|(position, key)| {
                let title = t(&settings_generic::label(key), cx);
                let base = search::base_score(&title, &query.text, position, count);
                Hit {
                    source: Source::Setting,
                    score: search::final_score(base, self.frecency.score(&setting_key(key), now), false),
                    item: Row {
                        item: Item::Setting(key),
                        matched: Vec::new(),
                    },
                }
            }));
        }
        if query.scope.includes(Source::Symbol) {
            let names: Vec<String> = self.symbols.iter().map(|s| s.name.clone()).collect();
            let found = rank(&names, &query.text);
            let count = found.len();
            hits.extend(found.into_iter().enumerate().map(|(position, i)| Hit {
                source: Source::Symbol,
                score: search::base_score(&names[i], &query.text, position, count),
                item: Row {
                    item: Item::Symbol(i),
                    matched: Vec::new(),
                },
            }));
        }
        let count = self.found.len();
        hits.extend(self.found.iter().enumerate().map(|(position, f)| {
            let base = search::base_score(&f.title, &query.text, position, count);
            Hit {
                source: if f.kind == nexora_search::Kind::Task {
                    Source::Task
                } else {
                    Source::Note
                },
                score: search::final_score(base, self.frecency.score(&found_key(f), now), false)
                    + search::workspace_bonus(self.members.as_ref(), &f.project),
                item: Row {
                    item: Item::Found(position),
                    matched: Vec::new(),
                },
            }
        }));
        search::group(hits)
            .into_iter()
            .map(|(source, list)| (source_title(source), list.into_iter().map(|h| h.item).collect()))
            .collect()
    }

    /// The snippets with every word typed: those with one in their title
    /// before those with them in their code.
    fn find_snippets(&self, text: &str, now: i64, hits: &mut Vec<Hit<Row>>) {
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        let mut found: Vec<usize> = (0..self.snippets.len())
            .filter(|i| self.snippets[*i].has(&words))
            .collect();
        found.sort_by_key(|i| {
            let title = self.snippets[*i].title.to_lowercase();
            !words.iter().any(|w| title.contains(w))
        });
        found.truncate(MAX_SNIPPETS);
        let count = found.len();
        hits.extend(found.into_iter().enumerate().map(|(position, i)| {
            let snippet = &self.snippets[i];
            let base = search::base_score(&snippet.title, text, position, count);
            Hit {
                source: Source::Snippet,
                score: search::final_score(base, self.frecency.score(&snippet_key(snippet), now), false),
                item: Row {
                    item: Item::Snippet(i),
                    matched: Vec::new(),
                },
            }
        }));
    }

    /// Notes the choice of `row`, then closes with its action.
    #[allow(clippy::too_many_lines, reason = "one arm per kind of result")]
    fn choose(&mut self, position: usize, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending.is_some() {
            self.search(cx);
        }
        let Some(row) = self.rows().nth(position).cloned() else {
            return;
        };
        let (key, action) = match row.item {
            Item::Command(i) => {
                let Some(command) = self.commands.get(i) else {
                    return;
                };
                (command_key(command), Some(command.action))
            }
            Item::Project(i) => {
                let Some(project) = self.projects.get(i) else {
                    return;
                };
                let Ok(id) = uuid::Uuid::parse_str(&project.id) else {
                    return;
                };
                let action = match mode {
                    Mode::Open => {
                        crate::views::projects::project::route_of(&self.services, &project.id).map(Action::Go)
                    }
                    Mode::Editor => Some(Action::Go(Route::Project(id, ProjectTab::Files))),
                    Mode::Terminal => Some(Action::ProjectTerminal(id)),
                };
                (project_key(project), action)
            }
            Item::Snippet(i) => {
                let Some(snippet) = self.snippets.get(i) else {
                    return;
                };
                if mode == Mode::Open {
                    let snippet = snippet.clone();
                    self.close_with(&snippet_key(&snippet), None, window, cx);
                    crate::views::snippets::copy(&self.services.snippets, &snippet, window, cx);
                    return;
                }
                let Ok(id) = uuid::Uuid::parse_str(&snippet.id) else {
                    return;
                };
                (snippet_key(snippet), Some(Action::ShowSnippet(id)))
            }
            Item::Found(i) => {
                let Some(found) = self.found.get(i) else {
                    return;
                };
                let Ok(id) = uuid::Uuid::parse_str(&found.id) else {
                    return;
                };
                let action = if found.kind == nexora_search::Kind::Task {
                    Action::ShowTask(id)
                } else {
                    Action::ShowNote(id)
                };
                (found_key(found), Some(action))
            }
            Item::Setting(key) => {
                let Some(section) = self
                    .services
                    .settings
                    .schema()
                    .find(|d| d.key == key)
                    .map(settings_generic::section_of)
                else {
                    return;
                };
                (setting_key(key), Some(Action::Go(Route::Settings(section))))
            }
            Item::Deep(i) => {
                let Some(found) = self.deep_found.get(i).cloned() else {
                    return;
                };
                let key = match &found.target {
                    deep::Target::Tool(id) => format!("tool:{id}"),
                    _ => format!("project:{}", found.place.id),
                };
                self.close_with(&key, None, window, cx);
                crate::shell::open_found(&found, window, cx);
                return;
            }
            Item::Symbol(i) => {
                let Some(symbol) = self.symbols.get(i) else {
                    return;
                };
                let action = Action::GoToPlace(symbol.line, symbol.column);
                // Not remembered: it means nothing in another file.
                nexora_widgets::dialog::close(window, cx);
                cx.emit(DialogDone(Some(action)));
                return;
            }
            Item::Search(text) => {
                self.input.update(cx, |i, cx| i.set_text(&text, window, cx));
                self.search(cx);
                return;
            }
        };
        let Some(action) = action else {
            return;
        };
        self.close_with(&key, Some(action), window, cx);
    }

    /// Remembers the choice `key`, then closes.
    fn close_with(&mut self, key: &str, action: Option<Action>, window: &mut Window, cx: &mut Context<Self>) {
        self.frecency.record(key, now_millis());
        if !self.services.settings.bool(definitions::SEARCH_HISTORY) {
            self.frecency.forget_searches();
        } else if !self.query.text.is_empty() {
            let text = self.input.read(cx).text().to_string();
            self.frecency.searched(&text);
        }
        let (frecency, file) = (self.frecency.clone(), search::file(&self.services.paths.data));
        cx.background_spawn(async move {
            if let Err(e) = frecency.save(&file) {
                tracing::warn!(error = %e, "cannot save the palette history");
            }
        })
        .detach();
        nexora_widgets::dialog::close(window, cx);
        cx.emit(DialogDone(action));
    }

    fn set_scope(&mut self, scope: Scope, window: &mut Window, cx: &mut Context<Self>) {
        let text = format!("{}{}", scope.prefix(), self.query.text);
        self.input
            .update(cx, |input, cx| input.set_text(&text, window, cx));
        self.search(cx);
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.result_count();
        let modifiers = event.keystroke.modifiers;
        match event.keystroke.key.as_str() {
            "down" if count > 0 => self.active = (self.active + 1) % count,
            "up" if count > 0 => self.active = (self.active + count - 1) % count,
            "pagedown" => self.active = (self.active + 8).min(count.saturating_sub(1)),
            "pageup" => self.active = self.active.saturating_sub(8),
            "enter" => {
                cx.stop_propagation();
                let mode = if modifiers.control {
                    Mode::Editor
                } else if modifiers.alt {
                    Mode::Terminal
                } else {
                    Mode::Open
                };
                self.choose(self.active, mode, window, cx);
                return;
            }
            "escape" => {
                cx.stop_propagation();
                nexora_widgets::dialog::close(window, cx);
                cx.emit(DialogDone(None));
                return;
            }
            _ => return,
        }
        cx.stop_propagation();
        self.scroll.scroll_to_item(self.active);
        cx.notify();
    }

    #[allow(clippy::too_many_lines, reason = "one arm per kind of result")]
    fn row_element(
        &self,
        position: usize,
        row: &Row,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let active = position == self.active;
        let base = div()
            .id(("result", position))
            .aria_selected(active)
            .when(active, StatefulInteractiveElement::aria_active_descendant)
            .flex()
            .items_center()
            .gap(px(10.0))
            .h(px(32.0))
            .px(px(8.0))
            .rounded(px(radius::MD))
            .when(active, |d| d.bg(theme.palette.surface_hover))
            .hover(|s| s.bg(theme.palette.surface_hover))
            .on_click(cx.listener(move |this, _, window, cx| this.choose(position, Mode::Open, window, cx)));
        Some(match &row.item {
            Item::Command(i) => {
                let command = self.commands.get(*i)?;
                let title = t(&command.title, cx);
                let keys = crate::chrome::keys_of(&command.id, cx);
                base.accessible(Role::ListBoxOption, title.clone())
                    .child(
                        Icon::new(command.icon)
                            .size(IconSize::Sm)
                            .color(theme.palette.text_muted),
                    )
                    .child(div().flex_1().truncate().child(title))
                    .when_some(keys, |d, keys| d.child(KbdSequence::new(keys)))
                    .into_any_element()
            }
            Item::Project(i) => {
                let project = self.projects.get(*i)?;
                let title = project.title().to_string();
                let icon = if project.language.is_empty() {
                    Icon::new(IconName::FolderGit2)
                        .size(IconSize::Sm)
                        .color(theme.palette.text_muted)
                        .into_any_element()
                } else {
                    TechIcon::new(project.language.clone())
                        .size(IconSize::Sm)
                        .into_any_element()
                };
                base.accessible(Role::ListBoxOption, title.clone())
                    .child(icon)
                    .child(
                        div()
                            .flex_shrink_0()
                            .max_w(px(280.0))
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(highlighted(&title, &row.matched, cx)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .justify_end()
                            .truncate()
                            .font(nexora_ui::fonts::mono())
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_faint)
                            .child(short_path(&project.path)),
                    )
                    .into_any_element()
            }
            Item::Snippet(i) => {
                let snippet = self.snippets.get(*i)?;
                let language = crate::views::snippets::language_name(&snippet.language);
                base.accessible(Role::ListBoxOption, snippet.title.clone())
                    .child(
                        Icon::new(IconName::Braces)
                            .size(IconSize::Sm)
                            .color(theme.palette.text_muted),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(snippet.title.clone()))
                    .child(
                        div()
                            .flex_none()
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_faint)
                            .child(nexora_ui::i18n::text(&language, cx)),
                    )
                    .into_any_element()
            }
            Item::Found(i) => {
                let found = self.found.get(*i)?;
                let icon = if found.kind == nexora_search::Kind::Task {
                    IconName::ListTodo
                } else {
                    IconName::NotebookPen
                };
                base.accessible(Role::ListBoxOption, found.title.clone())
                    .child(Icon::new(icon).size(IconSize::Sm).color(theme.palette.text_muted))
                    .child(div().flex_1().min_w_0().truncate().child(found.title.clone()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .justify_end()
                            .truncate()
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_faint)
                            .child(plain_excerpt(&found.excerpt)),
                    )
                    .into_any_element()
            }
            Item::Setting(key) => {
                let title = t(&settings_generic::label(key), cx);
                let definition = self.services.settings.schema().find(|d| d.key == *key)?;
                let section = settings_generic::section_of(definition);
                base.accessible(Role::ListBoxOption, title.clone())
                    .child(
                        Icon::new(section.icon())
                            .size(IconSize::Sm)
                            .color(theme.palette.text_muted),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(title))
                    .child(side(t(&section.label(), cx).to_string(), theme))
                    .into_any_element()
            }
            Item::Deep(i) => {
                let found = self.deep_found.get(*i)?;
                let icon = found.target.icon();
                base.accessible(Role::ListBoxOption, found.title.clone())
                    .child(Icon::new(icon).size(IconSize::Sm).color(theme.palette.text_muted))
                    .child(div().flex_1().min_w_0().truncate().child(found.title.clone()))
                    .child(side(found.place.title.clone(), theme))
                    .into_any_element()
            }
            Item::Symbol(i) => {
                let symbol = self.symbols.get(*i)?;
                #[allow(clippy::cast_precision_loss, reason = "a few levels")]
                let indent = if self.query.text.is_empty() {
                    symbol.depth.min(8) as f32 * 14.0
                } else {
                    0.0
                };
                base.accessible(Role::ListBoxOption, symbol.name.clone())
                    .child(
                        div().flex_none().ml(px(indent)).child(
                            Icon::new(crate::views::files::outline::icon_of(symbol.kind))
                                .size(IconSize::Sm)
                                .color(theme.palette.text_muted),
                        ),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(symbol.name.clone()))
                    .child(side(symbol.line.to_string(), theme))
                    .into_any_element()
            }
            Item::Search(text) => base
                .accessible(Role::ListBoxOption, text.clone())
                .child(
                    Icon::new(IconName::Search)
                        .size(IconSize::Sm)
                        .color(theme.palette.text_muted),
                )
                .child(div().flex_1().min_w_0().truncate().child(text.clone()))
                .into_any_element(),
        })
    }

    /// What the selected result does, and its keys.
    fn details(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let row = self.rows().nth(self.active)?;
        let hint = |keys: &str, label: Msg, cx: &mut Context<Self>| {
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(KbdSequence::new(keys.to_string()))
                .child(t(&label, cx))
        };
        let line = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .min_h(px(32.0))
            .px(px(12.0))
            .border_t_1()
            .border_color(theme.palette.border)
            .text_size(text_px(text::XS.size))
            .text_color(theme.palette.text_muted);
        Some(match &row.item {
            Item::Command(i) => {
                let command = self.commands.get(*i)?;
                line.child(div().flex_1().truncate().child(t(&command.group, cx)))
                    .child(hint("Enter", msg!("commands-palette-run"), cx))
                    .into_any_element()
            }
            Item::Project(i) => {
                let project = self.projects.get(*i)?;
                let branch = project
                    .git
                    .as_ref()
                    .map_or_else(String::new, |g| g.branch.clone());
                let place = if branch.is_empty() {
                    project.path.clone()
                } else {
                    format!("{} · {branch}", project.path)
                };
                line.child(div().flex_1().min_w_0().truncate().child(place))
                    .child(hint("Enter", msg!("commands-palette-openProject"), cx))
                    .child(hint("Ctrl+Enter", msg!("commands-palette-editor"), cx))
                    .child(hint("Alt+Enter", msg!("commands-palette-terminal"), cx))
                    .into_any_element()
            }
            Item::Snippet(i) => {
                let snippet = self.snippets.get(*i)?;
                let first = snippet.code.lines().find(|l| !l.trim().is_empty());
                let first: String = first.unwrap_or_default().trim().chars().take(200).collect();
                line.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font(nexora_ui::fonts::mono())
                        .child(first),
                )
                .child(hint("Enter", msg!("commands-palette-copy"), cx))
                .child(hint("Ctrl+Enter", msg!("commands-palette-showSnippet"), cx))
                .into_any_element()
            }
            Item::Found(i) => {
                let found = self.found.get(*i)?;
                line.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(plain_excerpt(&found.excerpt)),
                )
                .child(hint("Enter", msg!("commands-palette-openItem"), cx))
                .into_any_element()
            }
            Item::Setting(key) => line
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(t(&settings_generic::description(key), cx)),
                )
                .child(hint("Enter", msg!("commands-palette-openItem"), cx))
                .into_any_element(),
            Item::Deep(i) => {
                let found = self.deep_found.get(*i)?;
                let detail = match &found.target {
                    deep::Target::File(path) => path.clone(),
                    _ => found.detail.clone(),
                };
                line.child(div().flex_1().min_w_0().truncate().child(detail))
                    .child(hint("Enter", msg!("commands-palette-openItem"), cx))
                    .into_any_element()
            }
            Item::Symbol(_) => line
                .child(div().flex_1().child(t(&msg!("commands-palette-symbolHint"), cx)))
                .child(hint("Enter", msg!("commands-palette-openItem"), cx))
                .into_any_element(),
            Item::Search(_) => line
                .child(div().flex_1())
                .child(hint("Enter", msg!("commands-palette-searchAgain"), cx))
                .into_any_element(),
        })
    }
}

fn setting_key(key: &str) -> String {
    format!("setting:{key}")
}

/// The faint text at the end of a line.
fn side(text: String, theme: &Theme) -> impl IntoElement {
    div()
        .flex_none()
        .max_w(px(220.0))
        .truncate()
        .text_size(text_px(text::XS.size))
        .text_color(theme.palette.text_faint)
        .child(text)
}

/// An excerpt of the index without its match marks.
fn plain_excerpt(excerpt: &str) -> String {
    excerpt.replace(['\u{2}', '\u{3}'], "")
}

/// How a project is opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// Its view.
    Open,
    /// In the editor (Ctrl+Enter).
    Editor,
    /// A terminal in its folder (Alt+Enter).
    Terminal,
}

impl Render for Palette {
    #[allow(clippy::too_many_lines, reason = "one tree: field, filters, groups, details")]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let label = t(&msg!("commands-palette-label"), cx);
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut position = 0;
        let groups = self.groups.clone();
        for (title, list) in &groups {
            rows.push(
                div()
                    .px(px(8.0))
                    .pt(px(8.0))
                    .pb(px(4.0))
                    .text_size(text_px(text::XS.size))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.palette.text_faint)
                    .child(t(title, cx))
                    .into_any_element(),
            );
            for row in list {
                if let Some(element) = self.row_element(position, row, &theme, cx) {
                    rows.push(element);
                }
                position += 1;
            }
        }
        let empty = position == 0;
        let empty_text = if self.running.is_some() {
            msg!("commands-palette-searching")
        } else {
            msg!("commands-palette-empty")
        };
        let this = cx.entity().downgrade();
        let chips = [
            (Scope::All, msg!("commands-palette-scopes-all")),
            (Scope::Commands, msg!("commands-palette-scopes-commands")),
            (Scope::Projects, msg!("commands-palette-scopes-projects")),
            (Scope::Snippets, msg!("commands-palette-scopes-snippets")),
            (Scope::Tasks, msg!("commands-palette-scopes-tasks")),
            (Scope::Notes, msg!("commands-palette-scopes-notes")),
            (Scope::Files, msg!("commands-palette-scopes-files")),
            (Scope::Commits, msg!("commands-palette-scopes-commits")),
            (Scope::Branches, msg!("commands-palette-scopes-branches")),
            (Scope::Settings, msg!("commands-palette-scopes-settings")),
            (Scope::Symbols, msg!("commands-palette-scopes-symbols")),
        ]
        .into_iter()
        .map(|(scope, label)| {
            let this = this.clone();
            let selected = self.query.scope == scope;
            Button::new(SharedId::scope(scope), label)
                .size(ButtonSize::Xs)
                .variant(if selected {
                    ButtonVariant::Secondary
                } else {
                    ButtonVariant::Ghost
                })
                .on_click(move |_, window, cx| {
                    let _ = this.update(cx, |this, cx| this.set_scope(scope, window, cx));
                })
        });
        let details = self.details(&theme, cx);
        let panel = div()
            .id("palette")
            .accessible(Role::Dialog, label.clone())
            .occlude()
            .self_start()
            .mt(px(72.0))
            .w(px(680.0))
            .max_w_full()
            .flex()
            .flex_col()
            .rounded(px(radius::LG))
            .border_1()
            .border_color(theme.palette.border)
            .bg(theme.palette.bg_elevated)
            .shadow_xl()
            .text_color(theme.palette.text)
            .text_size(text_px(text::SM.size))
            .capture_key_down(cx.listener(Self::on_key))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(44.0))
                    .px(px(12.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .text_size(text_px(text::BASE.size))
                    .child(
                        Icon::new(IconName::Search)
                            .size(IconSize::Md)
                            .color(theme.palette.text_faint),
                    )
                    .child(div().flex_1().child(self.input.clone())),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .children(chips),
            )
            .child(
                div()
                    .id("palette-list")
                    .accessible(Role::ListBox, label)
                    .overflow_y_scroll()
                    .max_h(px(400.0))
                    .p(px(4.0))
                    .when(empty, |d| {
                        d.child(
                            div()
                                .py(px(24.0))
                                .flex()
                                .justify_center()
                                .text_color(theme.palette.text_faint)
                                .child(t(&empty_text, cx)),
                        )
                    })
                    .children(rows)
                    .scrollbar_for(&self.scroll),
            )
            .children(details);
        nexora_ui::layers::modal(window, scrim(&theme), panel)
    }
}

/// Element identifiers.
struct SharedId;

impl SharedId {
    fn scope(scope: Scope) -> &'static str {
        match scope {
            Scope::All => "palette-scope-all",
            Scope::Commands => "palette-scope-commands",
            Scope::Projects => "palette-scope-projects",
            Scope::Snippets => "palette-scope-snippets",
            Scope::Tasks => "palette-scope-tasks",
            Scope::Notes => "palette-scope-notes",
            Scope::Files => "palette-scope-files",
            Scope::Commits => "palette-scope-commits",
            Scope::Branches => "palette-scope-branches",
            Scope::Settings => "palette-scope-settings",
            Scope::Symbols => "palette-scope-symbols",
        }
    }
}
