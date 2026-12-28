//! The commits of the current repository, of this computer and of GitHub at
//! once: the history of a branch on the left, days by days, with what is not
//! pushed or not fetched; the commit chosen, or the comparison of two
//! branches, on the right.

use std::rc::Rc;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{ACCOUNT_CHANGED, PullFile, Range};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tone};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use super::conversation::{Loading, faint_line};
use super::pulls::file_diffs;
use crate::git::OPERATION_COMPLETED;
use crate::github::{BranchAt, GitHubService, Presence, Timeline, TimelineCommit, TimelineRefs};
use crate::views::git::diff::{self, Layout, Prepared};

/// A commit was chosen in the list.
#[derive(Clone, Debug)]
pub struct CommitChosen(pub TimelineCommit);

/// A comparison is asked for, from the branch shown.
#[derive(Clone, Debug)]
pub struct CompareAsked {
    /// The names to choose from.
    pub refs: Rc<TimelineRefs>,
    /// The branch shown.
    pub branch: String,
}

/// The history of a branch.
pub struct CommitList {
    github: GitHubService,
    project: String,
    refs: Loading<Rc<TimelineRefs>>,
    branch: String,
    timeline: Loading<Timeline>,
    pages: usize,
    /// More pages are being read.
    reading_more: bool,
    author: String,
    branches: Entity<Select>,
    authors: Entity<Select>,
    selected: Option<String>,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    /// The same, for the branches.
    refs_reading: u64,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for CommitList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommitList")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<CommitChosen> for CommitList {}
impl EventEmitter<CompareAsked> for CommitList {}

fn names(list: &[String]) -> Vec<SelectOption> {
    list.iter()
        .map(|n| SelectOption::new(n.clone(), Text::data(n.clone())).icon(IconName::GitBranch))
        .collect()
}

/// Every author, then those of `commits` by name.
fn author_options(commits: &[TimelineCommit]) -> Vec<SelectOption> {
    let mut authors: Vec<&str> = commits
        .iter()
        .map(|c| c.author.as_str())
        .filter(|a| !a.is_empty())
        .collect();
    authors.sort_by_key(|a| (a.to_lowercase(), *a));
    authors.dedup();
    std::iter::once(SelectOption::new("", msg!("github-commits-anyAuthor")))
        .chain(
            authors
                .into_iter()
                .map(|a| SelectOption::new(a.to_string(), Text::data(a.to_string()))),
        )
        .collect()
}

impl CommitList {
    /// The commits of `project`, read when first shown.
    pub fn new(github: GitHubService, project: String, cx: &mut Context<Self>) -> Self {
        let branches = cx.new(|cx| {
            Select::new(
                "github-commits-branch",
                msg!("github-actions-branch"),
                Vec::new(),
                None,
                cx,
            )
            .searchable()
        });
        let authors = cx.new(|cx| {
            Select::new(
                "github-commits-author",
                msg!("github-commits-author"),
                author_options(&[]),
                Some("".into()),
                cx,
            )
            .searchable()
        });
        let subscriptions = vec![
            cx.subscribe(&branches, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.branch = e.0.to_string();
                this.pages = 1;
                this.timeline = Loading::Busy;
                this.load_timeline(false, cx);
            }),
            cx.subscribe(&authors, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.author = e.0.to_string();
                cx.notify();
            }),
        ];
        observe_events(
            cx,
            &[ACCOUNT_CHANGED, OPERATION_COMPLETED],
            |this: &mut Self, event, cx| {
                if event.name == ACCOUNT_CHANGED {
                    // Nothing of the previous account stays on screen.
                    this.reading += 1;
                    this.refs_reading += 1;
                    this.refs = Loading::Idle;
                    this.timeline = Loading::Idle;
                    cx.notify();
                } else if matches!(this.timeline, Loading::Ready(_)) {
                    // Pushed, fetched, committed.
                    this.load(true, cx);
                }
            },
        );
        Self {
            github,
            project,
            refs: Loading::Idle,
            branch: String::new(),
            timeline: Loading::Idle,
            pages: 1,
            reading_more: false,
            author: String::new(),
            branches,
            authors,
            selected: None,
            reading: 0,
            refs_reading: 0,
            _subscriptions: subscriptions,
        }
    }

    /// Reads the branches, then the history again (`force`: past the
    /// cache). What is shown stays until the answer.
    pub fn load(&mut self, force: bool, cx: &mut Context<Self>) {
        if !matches!(self.refs, Loading::Ready(_)) {
            self.refs = Loading::Busy;
        }
        self.refs_reading += 1;
        let reading = self.refs_reading;
        let (github, project) = (self.github.clone(), self.project.clone());
        crate::views::instant::github(
            self,
            &github,
            !force && !matches!(self.refs, Loading::Ready(_)),
            cx,
            move |github| github.timeline_refs(&project, force),
            move |this, result, cx| {
                if this.refs_reading != reading {
                    return;
                }
                match result {
                    Ok(refs) => {
                        if !refs.branches.contains(&this.branch) {
                            this.branch = refs.branches.first().cloned().unwrap_or_default();
                        }
                        let (options, value) = (names(&refs.branches), this.branch.clone());
                        this.branches.update(cx, |s, cx| {
                            s.set_options(options, cx);
                            s.set_value(Some(value.into()), cx);
                        });
                        this.refs = Loading::Ready(Rc::new(refs));
                        this.load_timeline(force, cx);
                    }
                    Err(e) => this.refs = Loading::Failed(e),
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    fn load_timeline(&mut self, force: bool, cx: &mut Context<Self>) {
        self.reading += 1;
        let reading = self.reading;
        let (github, project) = (self.github.clone(), self.project.clone());
        let (branch, pages) = (self.branch.clone(), self.pages);
        crate::views::instant::github(
            self,
            &github,
            !force && !matches!(self.timeline, Loading::Ready(_)),
            cx,
            move |github| github.timeline(&project, &branch, pages, force),
            move |this, result, cx| {
                if this.reading != reading {
                    return;
                }
                this.reading_more = false;
                this.timeline = match result {
                    Ok(timeline) => {
                        let options = author_options(&timeline.commits);
                        if !options.iter().any(|o| o.value.as_ref() == this.author) {
                            this.author.clear();
                        }
                        let value = this.author.clone();
                        this.authors.update(cx, |s, cx| {
                            s.set_options(options, cx);
                            s.set_value(Some(value.into()), cx);
                        });
                        Loading::Ready(timeline)
                    }
                    Err(e) => Loading::Failed(e),
                };
                cx.notify();
            },
        );
        cx.notify();
    }

    fn row(&self, i: usize, commit: &TimelineCommit, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let selected = self.selected.as_deref() == Some(commit.sha.as_str());
        let (icon, color, place): (_, gpui::Hsla, _) = match commit.presence {
            Presence::Both => (IconName::GitCommitHorizontal, p.text_faint.into(), None),
            Presence::Local => (
                IconName::ArrowUp,
                p.warning.into(),
                Some(msg!("github-commits-local")),
            ),
            Presence::Remote => (
                IconName::ArrowDown,
                p.info.into(),
                Some(msg!("github-commits-remote")),
            ),
        };
        let picked = commit.clone();
        let author = if commit.login.is_empty() {
            commit.author.clone()
        } else {
            commit.login.clone()
        };
        div()
            .id(("github-commit", i))
            .accessible(Role::ListItem, commit.title.clone())
            .aria_selected(selected)
            .tab_index(0)
            .flex()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(7.0))
            .border_b_1()
            .border_color(p.border)
            .cursor_pointer()
            .hover(|s| s.bg(p.surface_hover))
            .focus_visible(|s| s.bg(p.surface_hover))
            .when(selected, |d| d.bg(theme.accent_subtle()))
            .child(
                div()
                    .pt(px(2.0))
                    .child(Icon::new(icon).size(IconSize::Sm).color(color)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.0))
                    .child(
                        div()
                            .truncate()
                            .text_size(text_px(text::SM.size))
                            .child(commit.title.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .text_size(text_px(text::XS.size))
                            .text_color(p.text_faint)
                            .child(div().min_w_0().truncate().child(author))
                            .child(RelativeTime::new(("github-commit-at", i), commit.at))
                            .when(commit.verified, |d| {
                                d.child(
                                    Icon::new(IconName::ShieldCheck)
                                        .size(IconSize::Xs)
                                        .color(p.success),
                                )
                            })
                            .child(div().flex_1())
                            .when_some(place, |d, place| {
                                d.child(div().flex_none().text_color(color).child(t(&place, cx)))
                            }),
                    ),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected = Some(picked.sha.clone());
                cx.emit(CommitChosen(picked.clone()));
                cx.notify();
            }))
            .into_any_element()
    }

    /// The commits under their day, and where both histories part.
    fn rows(&self, timeline: &Timeline, theme: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let format = Format::of(cx);
        let mut rows = Vec::new();
        let mut previous = String::new();
        let shown = |c: &TimelineCommit| self.author.is_empty() || c.author == self.author;
        for (i, commit) in timeline.commits.iter().enumerate() {
            if timeline.fork.as_ref() == Some(&commit.sha) {
                rows.push(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(12.0))
                        .py(px(6.0))
                        .border_b_1()
                        .border_color(theme.palette.border)
                        .bg(theme.palette.warning.alpha(0.1))
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.warning)
                        .child(Icon::new(IconName::GitBranch).size(IconSize::Xs))
                        .child(t(&msg!("github-commits-fork"), cx))
                        .into_any_element(),
                );
                // The day is said again below.
                previous.clear();
            }
            if !shown(commit) {
                continue;
            }
            let day = format.date(commit.at);
            if day != previous {
                rows.push(
                    div()
                        .px(px(12.0))
                        .pt(px(10.0))
                        .pb(px(4.0))
                        .border_b_1()
                        .border_color(theme.palette.border)
                        .text_size(text_px(text::XS.size))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.palette.text_muted)
                        .child(day.clone())
                        .into_any_element(),
                );
                previous = day;
            }
            rows.push(self.row(i, commit, theme, cx));
        }
        if timeline.more {
            rows.push(
                div()
                    .flex()
                    .justify_center()
                    .p(px(8.0))
                    .child(
                        Button::new("github-commits-more", msg!("git-history-more"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .loading(self.reading_more)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pages += 1;
                                this.reading_more = true;
                                this.load_timeline(false, cx);
                            })),
                    )
                    .into_any_element(),
            );
        }
        rows
    }

    fn body(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let error = match (&self.refs, &self.timeline) {
            (Loading::Failed(e), _) | (_, Loading::Failed(e)) => Some(e),
            _ => None,
        };
        if let Some(e) = error {
            return ErrorState::new("github-commits-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.load(true, cx)))
                .into_any_element();
        }
        let Loading::Ready(timeline) = &self.timeline else {
            return div().p(px(16.0)).child(Spinner::new()).into_any_element();
        };
        if timeline.commits.is_empty() {
            return div()
                .p(px(16.0))
                .child(EmptyState::new(
                    IconName::GitCommitHorizontal,
                    msg!("github-commits-empty"),
                ))
                .into_any_element();
        }
        let note = match timeline.at {
            BranchAt::Both => None,
            BranchAt::Here => Some(msg!("github-commits-unpublished")),
            BranchAt::There => Some(msg!("github-commits-notHere")),
            BranchAt::Offline => Some(msg!("github-commits-offline")),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .when_some(note, |d, note| {
                d.child(
                    div()
                        .px(px(12.0))
                        .py(px(6.0))
                        .border_b_1()
                        .border_color(theme.palette.border)
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_muted)
                        .child(t(&note, cx)),
                )
            })
            .child(
                div()
                    .id("github-commits-list")
                    .accessible(Role::List, t(&msg!("git-desktop-commits"), cx))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(self.rows(timeline, theme, cx))
                    .scrollbar(),
            )
            .into_any_element()
    }
}

impl Render for CommitList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if matches!(self.refs, Loading::Idle) {
            self.load(false, cx);
        }
        let theme = cx.global::<Theme>().clone();
        let body = self.body(&theme, cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap(px(6.0))
                    .p(px(8.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().flex_1().min_w_0().child(self.branches.clone()))
                            .child(
                                IconButton::new(
                                    "github-commits-compare",
                                    IconName::GitCompare,
                                    msg!("github-commits-compare"),
                                )
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Loading::Ready(refs) = &this.refs {
                                        this.selected = None;
                                        cx.emit(CompareAsked {
                                            refs: refs.clone(),
                                            branch: this.branch.clone(),
                                        });
                                        cx.notify();
                                    }
                                })),
                            )
                            .child(
                                IconButton::new(
                                    "github-commits-refresh",
                                    IconName::RefreshCw,
                                    msg!("github-pulls-refresh"),
                                )
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, _, cx| this.load(true, cx))),
                            ),
                    )
                    .child(self.authors.clone()),
            )
            .child(body)
    }
}

/// The files of a commit or of a comparison, ready to draw.
struct Files {
    diff: Rc<Prepared>,
    /// The files without a diff: pictures, or too large.
    without: Vec<String>,
    /// Some files are missing.
    cut: bool,
}

impl Files {
    fn render(&self, id: &'static str, theme: &Theme, cx: &gpui::App) -> AnyElement {
        let mut notes = Vec::new();
        if self.cut {
            notes.push(msg!("github-commits-cut"));
        }
        if !self.without.is_empty() {
            notes.push(msg!("github-pulls-withoutDiff", files = self.without.join(", ")));
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .children(notes.iter().map(|note| {
                div()
                    .px(px(16.0))
                    .py(px(6.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .child(faint_line(t(note, cx), theme))
            }))
            .child(if self.diff.is_empty() {
                div()
                    .p(px(16.0))
                    .child(faint_line(t(&msg!("github-commits-noFiles"), cx), theme))
                    .into_any_element()
            } else {
                diff::render(id, &self.diff, Layout::Unified, theme)
            })
            .into_any_element()
    }
}

/// Files read in the background.
struct ReadFiles {
    diff: Prepared,
    without: Vec<String>,
    cut: bool,
}

impl ReadFiles {
    fn of(files: &[PullFile]) -> Self {
        let (parsed, without) = file_diffs(files);
        Self {
            diff: diff::prepare(parsed, true),
            without,
            cut: nexora_github::files_cut(files),
        }
    }

    fn ready(self) -> Files {
        Files {
            diff: Rc::new(self.diff),
            without: self.without,
            cut: self.cut,
        }
    }
}

/// What a commit says and changes.
struct Read<F> {
    /// The rest of its message, after the title.
    body: String,
    additions: u32,
    deletions: u32,
    files: F,
}

/// What GitHub says of the commit, else what this computer does: a commit
/// not pushed, or no connection.
fn read_commit(
    github: &GitHubService,
    project: &str,
    commit: &TimelineCommit,
) -> Result<Read<ReadFiles>, AppError> {
    let remote = if commit.presence == Presence::Local {
        None
    } else {
        match github.remote_commit(project, &commit.sha) {
            Ok(c) => Some(c),
            Err(e) if commit.presence == Presence::Remote => return Err(e),
            Err(_) => None,
        }
    };
    if let Some(c) = remote {
        let message = &c.commit.commit.message;
        let body = message.split_once('\n').map_or("", |(_, rest)| rest.trim());
        return Ok(Read {
            body: body.to_string(),
            additions: c.stats.additions,
            deletions: c.stats.deletions,
            files: ReadFiles::of(&c.files),
        });
    }
    let c = github.local_commit(project, &commit.sha)?;
    Ok(Read {
        body: String::new(),
        additions: c.files.iter().map(|f| f.additions).sum(),
        deletions: c.files.iter().map(|f| f.deletions).sum(),
        files: ReadFiles {
            diff: diff::prepare(c.files, true),
            without: Vec::new(),
            cut: c.truncated,
        },
    })
}

/// Two branches, tags or commits side by side.
struct Compare {
    base: Entity<Select>,
    head: Entity<Select>,
    result: Loading<(Range, Files)>,
    _changed: [Subscription; 2],
}

enum Content {
    Nothing,
    Commit(Box<TimelineCommit>, Loading<Read<Files>>),
    Compare(Compare),
}

/// The commit chosen, or a comparison.
pub struct CommitView {
    github: GitHubService,
    project: String,
    /// `https://github.com/owner/name`, when it is on GitHub.
    page: Option<String>,
    content: Content,
    reading: u64,
}

impl std::fmt::Debug for CommitView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommitView")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

/// The branches, then the tags.
fn ref_options(refs: &TimelineRefs) -> Vec<SelectOption> {
    names(&refs.branches)
        .into_iter()
        .chain(
            refs.tags
                .iter()
                .map(|n| SelectOption::new(n.clone(), Text::data(n.clone())).icon(IconName::Tag)),
        )
        .collect()
}

impl CommitView {
    /// Nothing chosen yet.
    pub fn new(github: GitHubService, project: String, page: Option<String>, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            this.reading += 1;
            this.content = Content::Nothing;
            cx.notify();
        });
        Self {
            github,
            project,
            page,
            content: Content::Nothing,
            reading: 0,
        }
    }

    /// What was asked for is read.
    #[cfg(test)]
    pub(crate) fn is_ready(&self) -> bool {
        match &self.content {
            Content::Nothing => false,
            Content::Commit(_, shown) => matches!(shown, Loading::Ready(_)),
            Content::Compare(compare) => matches!(compare.result, Loading::Ready(_)),
        }
    }

    /// Shows a commit of the history.
    pub fn show(&mut self, commit: TimelineCommit, cx: &mut Context<Self>) {
        self.reading += 1;
        let reading = self.reading;
        let (github, project, wanted) = (self.github.clone(), self.project.clone(), commit.clone());
        self.content = Content::Commit(Box::new(commit), Loading::Busy);
        crate::views::instant::github(
            self,
            &github,
            true,
            cx,
            move |github| read_commit(github, &project, &wanted),
            move |this, result, cx| {
                if this.reading == reading
                    && let Content::Commit(_, shown) = &mut this.content
                {
                    *shown = match result {
                        Ok(read) => Loading::Ready(Read {
                            body: read.body,
                            additions: read.additions,
                            deletions: read.deletions,
                            files: read.files.ready(),
                        }),
                        Err(e) => Loading::Failed(e),
                    };
                    cx.notify();
                }
            },
        );
        cx.notify();
    }

    /// Compares `branch` with the default one; both can be changed.
    pub fn compare(&mut self, refs: &TimelineRefs, branch: &str, cx: &mut Context<Self>) {
        let options = ref_options(refs);
        let mut select = |id: &'static str, label: Msg, value: &str| {
            let (options, value) = (options.clone(), SharedString::from(value.to_string()));
            cx.new(|cx| Select::new(id, label, options, Some(value), cx).searchable())
        };
        let base = select("github-compare-base", msg!("github-newPull-base"), &refs.default);
        let head = select("github-compare-head", msg!("github-commits-head"), branch);
        let changed = [&base, &head].map(|s| {
            cx.subscribe(s, |this: &mut Self, _, _: &SelectChanged, cx| {
                this.load_compare(cx);
            })
        });
        self.content = Content::Compare(Compare {
            base,
            head,
            result: Loading::Idle,
            _changed: changed,
        });
        self.load_compare(cx);
    }

    fn load_compare(&mut self, cx: &mut Context<Self>) {
        self.reading += 1;
        let reading = self.reading;
        let Content::Compare(compare) = &mut self.content else {
            return;
        };
        let value = |s: &Entity<Select>| s.read(cx).value().map_or_default(ToString::to_string);
        let (base, head) = (value(&compare.base), value(&compare.head));
        if base == head {
            // Nothing to ask.
            compare.result = Loading::Idle;
            cx.notify();
            return;
        }
        compare.result = Loading::Busy;
        let (github, project) = (self.github.clone(), self.project.clone());
        crate::views::instant::github(
            self,
            &github,
            true,
            cx,
            move |github| {
                github.compare_refs(&project, &base, &head).map(|range| {
                    let files = ReadFiles::of(&range.files);
                    (range, files)
                })
            },
            move |this, result, cx| {
                if this.reading == reading
                    && let Content::Compare(compare) = &mut this.content
                {
                    compare.result = match result {
                        Ok((range, files)) => Loading::Ready((range, files.ready())),
                        Err(e) => Loading::Failed(e),
                    };
                    cx.notify();
                }
            },
        );
        cx.notify();
    }

    /// Who wrote a commit, when, where it is and how many lines it changes.
    fn about(commit: &TimelineCommit, shown: &Loading<Read<Files>>, theme: &Theme) -> gpui::Div {
        let p = theme.palette;
        let badge = match commit.presence {
            Presence::Both => None,
            Presence::Local => Some(Badge::new(msg!("github-commits-local")).tone(Tone::Warning)),
            Presence::Remote => Some(Badge::new(msg!("github-commits-remote")).tone(Tone::Info)),
        };
        let author = if commit.login.is_empty() || commit.login == commit.author {
            commit.author.clone()
        } else {
            format!("{} ({})", commit.author, commit.login)
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .text_size(text_px(text::XS.size))
            .text_color(p.text_muted)
            .child(author)
            .child(RelativeTime::new("github-commit-when", commit.at))
            .child(
                div()
                    .font(nexora_ui::fonts::mono())
                    .child(commit.sha.chars().take(7).collect::<String>()),
            )
            .when(commit.verified, |d| {
                d.child(Badge::new(msg!("github-commits-verified")).tone(Tone::Success))
            })
            .children(badge)
            .when_some(
                match shown {
                    Loading::Ready(read) => Some((read.additions, read.deletions)),
                    _ => None,
                },
                |d, (additions, deletions)| {
                    d.child(div().text_color(p.success).child(format!("+{additions}")))
                        .child(div().text_color(p.danger).child(format!("−{deletions}")))
                },
            )
    }

    fn commit(
        &self,
        commit: &TimelineCommit,
        shown: &Loading<Read<Files>>,
        theme: &Theme,
        cx: &gpui::App,
    ) -> AnyElement {
        let p = theme.palette;
        let sha = commit.sha.clone();
        let web = self
            .page
            .as_ref()
            .filter(|_| commit.presence != Presence::Local)
            .map(|page| format!("{page}/commit/{}", commit.sha));
        let title = div()
            .flex()
            .items_start()
            .gap(px(8.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(text_px(text::BASE.size))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(commit.title.clone()),
            )
            .child(
                IconButton::new("github-commit-copy", IconName::Copy, msg!("github-commits-copy"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(sha.clone()));
                        Toasts::success(msg!("github-commits-copied"), ToastOptions::default(), cx);
                    }),
            )
            .when_some(web, |d, url| {
                d.child(
                    IconButton::new(
                        "github-commit-web",
                        IconName::ExternalLink,
                        msg!("github-table-openOnGitHub"),
                    )
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(move |_, _, cx| super::external::open(&url, cx)),
                )
            });
        let about = Self::about(commit, shown, theme);
        let message = match shown {
            Loading::Ready(read) if !read.body.is_empty() => Some(read.body.clone()),
            _ => None,
        };
        let body = match shown {
            Loading::Idle | Loading::Busy => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loading::Failed(e) => ErrorState::new("github-commit-error", e).into_any_element(),
            Loading::Ready(read) => read.files.render("github-commit-diff", theme, cx),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap(px(6.0))
                    .px(px(16.0))
                    .py(px(10.0))
                    .border_b_1()
                    .border_color(p.border)
                    .child(title)
                    .child(about)
                    .when_some(message, |d, message| {
                        d.child(
                            div()
                                .id("github-commit-message")
                                .max_h(px(140.0))
                                .overflow_y_scroll()
                                .text_size(text_px(text::SM.size))
                                .text_color(p.text_muted)
                                .child(message),
                        )
                    }),
            )
            .child(body)
            .into_any_element()
    }

    /// The commits of a comparison, oldest first, above its files.
    fn range_commits(range: &Range, theme: &Theme) -> AnyElement {
        let p = theme.palette;
        div()
            .id("github-compare-commits")
            .flex_none()
            .max_h(px(180.0))
            .overflow_y_scroll()
            .border_b_1()
            .border_color(p.border)
            .children(range.commits.iter().map(|c| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(16.0))
                    .py(px(5.0))
                    .text_size(text_px(text::SM.size))
                    .child(
                        Icon::new(IconName::GitCommitHorizontal)
                            .size(IconSize::Sm)
                            .color(p.text_faint),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(c.title().to_string()))
                    .child(faint_line(c.commit.author.name.clone(), theme))
                    .child(
                        div()
                            .font(nexora_ui::fonts::mono())
                            .text_size(text_px(text::XS.size))
                            .text_color(p.text_faint)
                            .child(c.sha.chars().take(7).collect::<String>()),
                    )
            }))
            .scrollbar()
            .into_any_element()
    }

    fn comparison(compare: &Compare, theme: &Theme, cx: &gpui::App) -> AnyElement {
        let p = theme.palette;
        let choice = |label: Msg, select: &Entity<Select>| {
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .flex_col()
                .gap(px(4.0))
                .child(faint_line(t(&label, cx), theme))
                .child(select.clone())
        };
        let body = match &compare.result {
            Loading::Idle => div()
                .p(px(16.0))
                .child(EmptyState::new(IconName::GitCompare, msg!("github-commits-same")))
                .into_any_element(),
            Loading::Busy => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loading::Failed(e) => ErrorState::new("github-compare-error", e).into_any_element(),
            Loading::Ready((range, files)) => div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .flex_none()
                        .px(px(16.0))
                        .py(px(8.0))
                        .border_b_1()
                        .border_color(p.border)
                        .text_size(text_px(text::SM.size))
                        .child(t(
                            &msg!(
                                "github-commits-range",
                                ahead = i64::from(range.ahead_by),
                                behind = i64::from(range.behind_by)
                            ),
                            cx,
                        )),
                )
                .when(!range.commits.is_empty(), |d| {
                    d.child(Self::range_commits(range, theme))
                })
                .child(files.render("github-compare-diff", theme, cx))
                .into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_end()
                    .gap(px(12.0))
                    .px(px(16.0))
                    .py(px(10.0))
                    .border_b_1()
                    .border_color(p.border)
                    .child(choice(msg!("github-newPull-base"), &compare.base))
                    .child(choice(msg!("github-commits-head"), &compare.head)),
            )
            .child(body)
            .into_any_element()
    }
}

impl Render for CommitView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let content = match &self.content {
            Content::Nothing => div()
                .flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(
                    EmptyState::new(IconName::GitCommitHorizontal, msg!("github-commits-none"))
                        .description(msg!("github-commits-noneHint")),
                )
                .into_any_element(),
            Content::Commit(commit, shown) => self.commit(commit, shown, &theme, cx),
            Content::Compare(compare) => Self::comparison(compare, &theme, cx),
        };
        div().rounded(px(radius::MD)).size_full().min_h_0().child(content)
    }
}

#[cfg(test)]
mod tests {
    use super::author_options;
    use crate::github::{Presence, TimelineCommit};

    #[test]
    fn each_author_is_offered_once_by_name() {
        let by = |author: &str| TimelineCommit {
            sha: String::new(),
            title: String::new(),
            author: author.into(),
            login: String::new(),
            at: 0,
            verified: false,
            presence: Presence::Both,
        };
        let options = author_options(&[by("zoe"), by("Ada"), by("zoe"), by("")]);
        let values: Vec<_> = options.iter().map(|o| o.value.to_string()).collect();
        assert_eq!(values, ["", "Ada", "zoe"]);
    }
}
