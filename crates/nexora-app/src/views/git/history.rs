//! The History part: commits by page (this branch or all branches, one
//! file, a search), and the files of the commit selected.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, AppContext, ClipboardItem, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder, uniform_list,
};
use nexora_ai::Topic;
use nexora_git::{Commit, GraphRow, LogOptions};
use nexora_i18n::{Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Checkbox, Choice, SegmentedControl};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner};
use nexora_widgets::input::SearchInput;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::diff::{self, Prepared};
use super::graph_branches::{Chosen, GraphBranches};
use super::{GitView, Loaded, faint, graph};
use crate::git::Details;
use crate::views::explain::{Closed, ExplainDialog};

/// Commits read at a time.
const PAGE: usize = 100;
/// Height of a commit row.
const ROW: f32 = 44.0;

/// Most columns of the graph, in the project view and in the narrower
/// column of the GitHub section.
const GRAPH_COLUMNS: (usize, usize) = (10, 6);

/// Which commits are read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Scope {
    /// Those of the current branch.
    #[default]
    Current,
    /// Those of every branch.
    All,
    /// Those of these branches.
    Chosen(Vec<String>),
}

/// The branches and whether only their main line is read, the file, the
/// search.
type Query = (Scope, bool, String, String);

/// What the History part remembers.
pub(super) struct State {
    search: Entity<SearchInput>,
    text: String,
    scope: Scope,
    /// Merges without the commits they brought.
    first_parent: bool,
    pub(super) explaining: Option<(Entity<ExplainDialog>, Subscription)>,
    pub(super) choosing: Option<(Entity<GraphBranches>, Subscription)>,
    path: String,
    commits: Loaded<Vec<Commit>>,
    /// The graph beside the commits; empty for a search or one file,
    /// whose commits do not follow each other.
    graph: Vec<GraphRow>,
    more: bool,
    /// Number of the last read asked, and what it reads: an older one that
    /// ends later is ignored.
    read: (u64, Query),
    pub(super) loaded_once: bool,
    selected: Option<String>,
    /// The lines related to the commit selected.
    kin: Option<Rc<HashSet<usize>>>,
    detail: Option<Loaded<(Commit, Rc<Prepared>, bool)>>,
}

impl State {
    pub(super) fn new(
        window: &mut Window,
        cx: &mut Context<GitView>,
        subscriptions: &mut Vec<Subscription>,
    ) -> Self {
        let search =
            cx.new(|cx| SearchInput::new(msg!("git-history-search"), msg!("git-history-search"), window, cx));
        subscriptions.push(cx.subscribe_in(
            &search,
            window,
            |this: &mut GitView, _, e: &Changed, window, cx| {
                this.history.text = e.0.trim().to_string();
                this.load_history(false, window, cx);
            },
        ));
        Self {
            search,
            text: String::new(),
            scope: Scope::default(),
            first_parent: false,
            explaining: None,
            choosing: None,
            path: String::new(),
            commits: Loaded::Loading,
            graph: Vec::new(),
            more: false,
            read: (0, Query::default()),
            loaded_once: false,
            selected: None,
            kin: None,
            detail: None,
        }
    }
}

/// The first branch or tag of a commit, and how many others it has: the
/// subject keeps most of the line. All of them are in the tooltip.
fn ref_mark(commit: &Commit, theme: &Theme) -> Option<AnyElement> {
    let first = commit.refs.first()?;
    let others = commit.refs.len() - 1;
    Some(
        div()
            .id(SharedString::from(format!("git-commit-refs-{}", commit.hash)))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .max_w(px(128.0))
            .text_size(text_px(text::XS2.size))
            .text_color(theme.palette.info)
            .tooltip(nexora_widgets::tooltip::tooltip(
                Text::data(commit.refs.join(", ")),
                None,
            ))
            .child(div().min_w_0().truncate().child(first.clone()))
            .when(others > 0, |d| {
                d.child(div().flex_none().child(format!("+{others}")))
            })
            .into_any_element(),
    )
}

impl GitView {
    /// Types `hash` in the search field and opens that commit; an empty one
    /// gives the whole history.
    pub(super) fn search_commit(&mut self, hash: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.history.path = String::new();
        self.history.text = hash.to_string();
        let input = self.history.search.read(cx).input().clone();
        input.update(cx, |i, cx| i.set_text(hash, window, cx));
        if !hash.is_empty() {
            self.select_commit(hash.to_string(), window, cx);
        }
    }

    /// Shows the history of one file.
    pub(super) fn history_of(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        self.history.path = path;
        self.history.loaded_once = false;
        self.show(super::Tab::History, window, cx);
    }

    /// Reads the first page again, or the next one (`more`).
    pub(super) fn load_history(&mut self, more: bool, window: &mut Window, cx: &mut Context<Self>) {
        let query = (
            self.history.scope.clone(),
            self.history.first_parent,
            self.history.path.clone(),
            self.history.text.clone(),
        );
        // The same read is already running; another one takes its place.
        if !more
            && self.history.loaded_once
            && matches!(self.history.commits, Loaded::Loading)
            && self.history.read.1 == query
        {
            return;
        }
        // The same list read again stays shown meanwhile.
        let same = self.history.read.1 == query && matches!(self.history.commits, Loaded::Ready(_));
        let number = self.history.read.0 + 1;
        self.history.read = (number, query);
        self.history.loaded_once = true;
        let skip = if let (Loaded::Ready(c), true) = (&self.history.commits, more) {
            c.len()
        } else {
            if !same {
                self.history.commits = Loaded::Loading;
            }
            0
        };
        let options = LogOptions {
            all: self.history.scope == Scope::All,
            references: match &self.history.scope {
                Scope::Chosen(branches) => branches.clone(),
                _ => Vec::new(),
            },
            first_parent: self.history.first_parent,
            path: self.history.path.clone(),
            search: self.history.text.clone(),
            graph: self.history.path.is_empty() && self.history.text.is_empty(),
            skip,
            max: PAGE,
            ..LogOptions::default()
        };
        let (graphed, first_parent) = (options.graph, options.first_parent);
        self.work(
            window,
            cx,
            move |s, id| s.log(id, &options),
            move |this, result, _, _| {
                if this.history.read.0 != number {
                    return;
                }
                match result {
                    Ok(page) => {
                        this.history.more = page.len() == PAGE;
                        match (&mut this.history.commits, skip) {
                            (Loaded::Ready(c), s) if s > 0 => c.extend(page),
                            (commits, _) => *commits = Loaded::Ready(page),
                        }
                        this.history.graph = match &this.history.commits {
                            Loaded::Ready(c) if graphed => nexora_git::graph(c, first_parent),
                            _ => Vec::new(),
                        };
                        this.follow_kin();
                    }
                    Err(e) => this.history.commits = Loaded::Failed(e),
                }
            },
        );
    }

    /// Finds the lines related to the commit selected.
    fn follow_kin(&mut self) {
        let history = &mut self.history;
        history.kin = match (&history.commits, &history.selected) {
            (Loaded::Ready(commits), Some(hash)) => {
                let kin = nexora_git::kin(commits, &history.graph, hash);
                (!kin.is_empty()).then(|| Rc::new(kin))
            }
            _ => None,
        };
    }

    /// Asks the assistant to sum up a commit; what is sent is shown first.
    fn explain_commit(&mut self, hash: String, window: &mut Window, cx: &mut Context<Self>) {
        let (service, id) = (self.service.clone(), self.id.clone());
        let assistant = self.service.assistant();
        let read = move || service.commit_patch(&id, &hash);
        let dialog = cx.new(|cx| ExplainDialog::new(assistant, Topic::Diff, read, window, cx));
        let closed = cx.subscribe(&dialog, |this, _, _: &Closed, cx| {
            this.history.explaining = None;
            cx.notify();
        });
        self.history.explaining = Some((dialog, closed));
        cx.notify();
    }

    /// Opens the choice of the branches of the graph.
    fn choose_branches(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (service, id) = (self.service.clone(), self.id.clone());
        let chosen = match &self.history.scope {
            Scope::Chosen(branches) => branches.clone(),
            _ => Vec::new(),
        };
        let dialog = cx.new(|cx| GraphBranches::new(service, id, &chosen, window, cx));
        let answered = cx.subscribe_in(&dialog, window, |this, _, e: &Chosen, window, cx| {
            this.history.choosing = None;
            if let Some(branches) = &e.0 {
                this.history.scope = Scope::Chosen(branches.clone());
                this.load_history(false, window, cx);
            }
            cx.notify();
        });
        self.history.choosing = Some((dialog, answered));
        cx.notify();
    }

    fn select_commit(&mut self, hash: String, window: &mut Window, cx: &mut Context<Self>) {
        self.history.selected = Some(hash.clone());
        self.follow_kin();
        self.history.detail = Some(Loaded::Loading);
        let wanted = hash.clone();
        self.work(
            window,
            cx,
            move |s, id| s.commit_detail(id, &hash),
            move |this, result, _, _| {
                if this.history.selected.as_deref() != Some(wanted.as_str()) {
                    return;
                }
                this.history.detail = Some(match result {
                    Ok(d) => Loaded::Ready((d.commit, Rc::new(diff::prepare(d.files, true)), d.truncated)),
                    Err(e) => Loaded::Failed(e),
                });
            },
        );
        cx.notify();
    }

    /// The last row: loads the next page.
    fn more_row(cx: &mut Context<Self>) -> AnyElement {
        div()
            .h(px(ROW))
            .flex()
            .items_center()
            .justify_center()
            .child(
                Button::new("git-history-more", msg!("git-history-more"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.load_history(true, window, cx);
                    })),
            )
            .into_any_element()
    }

    fn commit_row(
        &self,
        commit: &Commit,
        graph: Option<AnyElement>,
        narrow: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.history.selected.as_deref() == Some(commit.hash.as_str());
        let hash = commit.hash.clone();
        let short: String = commit.hash.chars().take(7).collect();
        let (menu_hash, subject) = (commit.hash.clone(), commit.subject.clone());
        let tags: Vec<String> = commit
            .refs
            .iter()
            .filter_map(|r| r.strip_prefix("tag: ").map(str::to_string))
            .collect();
        div()
            .id(SharedString::from(format!("git-commit-{}", commit.hash)))
            .accessible(Role::ListItem, commit.subject.clone())
            .aria_selected(selected)
            .h(px(ROW))
            .w_full()
            .flex()
            .gap(px(6.0))
            .px(px(10.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .cursor_pointer()
            .hover(|s| s.bg(theme.palette.surface_hover))
            .when(selected, |d| d.bg(theme.accent_subtle()))
            .children(graph)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(text_px(text::XS.size))
                            .child(div().flex_1().min_w_0().truncate().child(commit.subject.clone()))
                            .when(commit.parents.len() > 1, |d| {
                                d.child(Badge::new(msg!("git-history-merge")))
                            })
                            .children(ref_mark(commit, theme)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(text_px(text::XS2.size))
                            .text_color(theme.palette.text_faint)
                            .child(div().min_w_0().truncate().child(commit.author_name.clone()))
                            .child(RelativeTime::new(
                                SharedString::from(format!("git-commit-time-{}", commit.hash)),
                                commit.author_time.saturating_mul(1000),
                            ))
                            .child(div().flex_1())
                            // Beside a wide graph, the author matters more: the hash is
                            // in the detail.
                            .when(!narrow, |d| {
                                d.child(div().font(nexora_ui::fonts::mono()).child(short.clone()))
                            })
                            .child(
                                IconButton::new(
                                    SharedString::from(format!("git-commit-actions-{}", commit.hash)),
                                    IconName::MoreHorizontal,
                                    msg!("git-history-actions", hash = short),
                                )
                                // The menu opens where the tooltip would show: its name stays for screen readers.
                                .no_tooltip()
                                .size(ButtonSize::Xs)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.open_commit_menu(&menu_hash, &subject, &tags, window, cx);
                                    },
                                )),
                            ),
                    ),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.select_commit(hash.clone(), window, cx)))
            .into_any_element()
    }

    fn commit_detail(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let Some(detail) = &self.history.detail else {
            return div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(EmptyState::new(
                    IconName::GitCommitHorizontal,
                    msg!("git-history-label"),
                ))
                .into_any_element();
        };
        let (commit, prepared, truncated) = match detail {
            Loaded::Loading => return div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loaded::Failed(e) => return ErrorState::new("git-commit-detail-error", e).into_any_element(),
            Loaded::Ready(d) => d,
        };
        let (hash, explained) = (commit.hash.clone(), commit.hash.clone());
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .p(px(12.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .child(
                        div()
                            .text_size(text_px(text::SM.size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(commit.subject.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_muted)
                            .child(format!("{} <{}>", commit.author_name, commit.author_email))
                            .child(RelativeTime::new(
                                "git-detail-time",
                                commit.author_time.saturating_mul(1000),
                            ))
                            .child(div().flex_1())
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font(nexora_ui::fonts::mono())
                                    .child(commit.hash.clone()),
                            )
                            .child(
                                IconButton::new(
                                    "git-explain",
                                    IconName::Sparkles,
                                    msg!("git-history-explain"),
                                )
                                .size(ButtonSize::Xs)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.explain_commit(explained.clone(), window, cx);
                                    },
                                )),
                            )
                            .child(
                                IconButton::new(
                                    "git-copy-hash",
                                    IconName::Copy,
                                    msg!("git-history-copyHash"),
                                )
                                .size(ButtonSize::Xs)
                                .variant(ButtonVariant::Ghost)
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(hash.clone()));
                                    Toasts::success(
                                        msg!("git-history-hashCopied"),
                                        ToastOptions::default(),
                                        cx,
                                    );
                                }),
                            ),
                    )
                    .when(*truncated, |d| {
                        d.child(faint(t(&msg!("git-history-truncated"), cx), theme))
                    }),
            )
            .child(div().flex().flex_col().flex_1().min_h_0().child(diff::render(
                "git-commit-diff",
                prepared,
                self.changes_layout(),
                theme,
            )))
            .into_any_element()
    }

    pub(super) fn render_history(
        &mut self,
        details: &Rc<Details>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let sidebar = self.history_sidebar(details, theme, window, cx);
        div()
            .flex()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .w(px(420.0))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .border_r_1()
                    .border_color(theme.palette.border)
                    .children(sidebar),
            )
            .child(self.history_main(theme, cx))
            .into_any_element()
    }

    /// The right part of the history: the commit shown.
    pub(super) fn history_main(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .child(self.commit_detail(theme, cx))
            .into_any_element()
    }

    /// The branches chosen, with what changes them, and the main line only.
    fn graph_options(&self, theme: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let mut out = Vec::new();
        if let Scope::Chosen(branches) = &self.history.scope {
            out.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(faint(branches.join(", "), theme).flex_1().truncate())
                    .child(
                        Button::new("git-history-choose", msg!("git-graph-change"))
                            .size(ButtonSize::Xs)
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|this, _, window, cx| this.choose_branches(window, cx))),
                    )
                    .into_any_element(),
            );
        }
        if self.history.path.is_empty() {
            out.push(
                Checkbox::new(
                    "git-history-first-parent",
                    msg!("git-history-firstParent"),
                    self.history.first_parent,
                )
                .on_change(move |on, window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.history.first_parent = on;
                        this.load_history(false, window, cx);
                    });
                })
                .into_any_element(),
            );
        }
        out
    }

    /// The left column of the history: search, scope, file filter, commits.
    #[allow(clippy::too_many_lines, reason = "the filters and the list")]
    pub(super) fn history_sidebar(
        &mut self,
        details: &Rc<Details>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if !self.history.loaded_once {
            self.load_history(false, window, cx);
        }
        let this = cx.entity().downgrade();
        let scope = SegmentedControl::new(
            "git-history-scope",
            msg!("git-history-scope"),
            vec![
                Choice::new("current", msg!("git-history-currentBranch")),
                Choice::new("all", msg!("git-history-allBranches")),
                Choice::new("chosen", msg!("git-history-chosenBranches")),
            ],
            match self.history.scope {
                Scope::Current => "current",
                Scope::All => "all",
                Scope::Chosen(_) => "chosen",
            },
        )
        .on_change(move |value, window, cx| {
            let _ = this.update(cx, |this, cx| {
                this.history.scope = match value.as_ref() {
                    "all" => Scope::All,
                    "chosen" => return this.choose_branches(window, cx),
                    _ => Scope::Current,
                };
                this.load_history(false, window, cx);
            });
        });
        let list: AnyElement = match &self.history.commits {
            Loaded::Loading => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loaded::Failed(e) => ErrorState::new("git-history-error", e)
                .on_retry(cx.listener(|this, _, window, cx| this.load_history(false, window, cx)))
                .into_any_element(),
            Loaded::Ready(commits) if commits.is_empty() => {
                let title = if self.history.text.is_empty() && self.history.path.is_empty() {
                    msg!("git-history-empty")
                } else {
                    msg!("git-history-noResult")
                };
                div()
                    .p(px(16.0))
                    .child(EmptyState::new(IconName::History, title))
                    .into_any_element()
            }
            Loaded::Ready(commits) => {
                let commits = Rc::new(commits.clone());
                let count = commits.len() + usize::from(self.history.more);
                let max = if self.desktop_layout {
                    GRAPH_COLUMNS.1
                } else {
                    GRAPH_COLUMNS.0
                };
                let columns = graph::columns(&self.history.graph, max);
                let narrow = self.desktop_layout && columns > 2;
                // Built on every call: the list calls again to measure a row.
                uniform_list(
                    "git-history-list",
                    count,
                    cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                        let theme = cx.global::<Theme>().clone();
                        range
                            .map(|i| match commits.get(i) {
                                Some(commit) => {
                                    let merge = commit.parents.len() > 1;
                                    let cell = this.history.graph.get(i).map(|row| {
                                        let kin = this.history.kin.clone();
                                        graph::cell(row.clone(), columns, merge, kin, &theme)
                                    });
                                    this.commit_row(commit, cell, narrow, &theme, cx)
                                }
                                None => Self::more_row(cx),
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .flex_1()
                .min_h_0()
                .scrollbar()
                .into_any_element()
            }
        };
        let _ = details;
        vec![
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .p(px(8.0))
                .child(self.history.search.clone())
                .child(scope)
                .children(self.graph_options(theme, cx))
                .when(!self.history.path.is_empty(), |d| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                faint(
                                    t(
                                        &msg!("git-history-fileFilter", path = self.history.path.clone()),
                                        cx,
                                    ),
                                    theme,
                                )
                                .flex_1()
                                .truncate(),
                            )
                            .child(
                                Button::new("git-history-clear-file", msg!("git-history-clearFile"))
                                    .size(ButtonSize::Xs)
                                    .variant(ButtonVariant::Ghost)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.history.path.clear();
                                        this.load_history(false, window, cx);
                                    })),
                            ),
                    )
                })
                .into_any_element(),
            list,
        ]
    }
}
