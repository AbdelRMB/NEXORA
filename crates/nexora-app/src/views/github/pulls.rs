//! The pull requests of the current repository: a list with filters on the
//! left, the pull request chosen on the right (conversation, commits, files
//! changed, checks). Read only; text from GitHub is shown as data, its
//! Markdown rendered without HTML, its links opened after a confirmation.

use std::rc::Rc;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_git::{FileDiff, parse_patch};
use nexora_github::{
    ACCOUNT_CHANGED, Blocker, CheckState, Echoes, PullFilter, PullRequest, PullState, PullStatus,
};
use nexora_i18n::{Msg, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tone};
use nexora_widgets::input::SearchInput;
use nexora_widgets::markdown::Markdown;
use nexora_widgets::navigation::{TabItem, Tabs};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use super::conversation::{Loading, Message, faint_line, label_tag, markdown};
use super::live::Live;
use super::reactions::{Reacting, Reacts, people_of, reactions, reference};
use crate::github::{GitHubService, PullDetail};
use crate::views::git::diff::{self, Layout, Prepared};

mod actions;
mod edit;
mod merge;
mod review;

/// A pull request was chosen in the list.
#[derive(Clone, Debug)]
pub struct PullSelected {
    /// Its number.
    pub number: u64,
    /// What the list knows of it, shown while the rest is read.
    pub known: Option<PullRequest>,
}

/// The pull request shown changed on GitHub (commented, closed, merged…).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PullChanged;

/// The branch of the pull request shown is to be checked out.
#[derive(Clone, Debug)]
pub struct CheckoutPullRequested(pub nexora_git::PullCheckout);

/// The button that opens a new pull request was pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewPullRequested;

/// Which pull requests of the list are shown, beyond their state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Quick {
    All,
    Mine,
    ReviewRequested,
}

/// The icon and colour of a pull request's status.
pub(crate) fn status_look(status: PullStatus, theme: &Theme) -> (IconName, gpui::Hsla) {
    match status {
        PullStatus::Open => (IconName::GitPullRequest, theme.palette.success.into()),
        PullStatus::Draft => (IconName::GitPullRequest, theme.palette.text_muted.into()),
        PullStatus::Merged => (IconName::Merge, theme.accent.color.into()),
        PullStatus::Closed => (IconName::GitPullRequest, theme.palette.danger.into()),
    }
}

pub(crate) fn status_label(status: PullStatus) -> Msg {
    match status {
        PullStatus::Open => msg!("github-pulls-status-open"),
        PullStatus::Draft => msg!("github-pulls-status-draft"),
        PullStatus::Merged => msg!("github-pulls-status-merged"),
        PullStatus::Closed => msg!("github-pulls-status-closed"),
    }
}

/// The list of pull requests.
pub struct PullList {
    github: GitHubService,
    project: String,
    state: PullState,
    quick: Quick,
    login: Option<String>,
    search: Entity<SearchInput>,
    text: String,
    pulls: Loading<Vec<PullRequest>>,
    selected: Option<u64>,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    next: Option<gpui::Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for PullList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PullList")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<PullSelected> for PullList {}

impl Live for PullList {
    fn next(&mut self) -> &mut Option<gpui::Task<()>> {
        &mut self.next
    }

    fn reread(&mut self, cx: &mut Context<Self>) {
        self.fetch(true, true, cx);
    }
}

impl EventEmitter<NewPullRequested> for PullList {}

impl PullList {
    /// The pull requests of `project`; read when first shown.
    pub fn new(github: GitHubService, project: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            SearchInput::new(
                msg!("github-pulls-search"),
                msg!("github-pulls-search"),
                window,
                cx,
            )
        });
        let subscriptions = vec![cx.subscribe(&search, |this: &mut Self, _, e: &Changed, cx| {
            this.text = e.0.trim().to_string();
            cx.notify();
        })];
        // Connected or disconnected meanwhile: the list shown is out of date.
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            if !matches!(this.pulls, Loading::Idle) {
                this.load(false, cx);
            }
        });
        Self {
            github,
            project,
            state: PullState::Open,
            quick: Quick::All,
            login: None,
            search,
            text: String::new(),
            pulls: Loading::Idle,
            selected: None,
            reading: 0,
            next: None,
            _subscriptions: subscriptions,
        }
    }

    /// Reads the list again (from GitHub when `force`).
    pub fn load(&mut self, force: bool, cx: &mut Context<Self>) {
        if !(force && matches!(self.pulls, Loading::Ready(_))) {
            self.pulls = Loading::Busy;
        }
        self.fetch(force, false, cx);
    }

    /// Reads them; `quiet`: a failure leaves what is shown.
    fn fetch(&mut self, force: bool, quiet: bool, cx: &mut Context<Self>) {
        self.reading += 1;
        let reading = self.reading;
        let (github, project, state) = (self.github.clone(), self.project.clone(), self.state);
        crate::views::instant::github(
            self,
            &github,
            !force && !quiet,
            cx,
            move |github| {
                let login = github.login_of(&project).ok().flatten();
                github.pull_requests(&project, state, force).map(|l| (l, login))
            },
            move |this, result, cx| {
                if this.reading != reading {
                    return;
                }
                match result {
                    Ok((list, login)) => {
                        this.login = login;
                        this.pulls = Loading::Ready(list);
                    }
                    Err(_) if quiet => {}
                    Err(e) => this.pulls = Loading::Failed(e),
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Shows the pull request just opened, in a list read again.
    pub fn show_created(&mut self, number: u64, cx: &mut Context<Self>) {
        self.state = PullState::Open;
        self.quick = Quick::All;
        self.load(true, cx);
        self.select(number, cx);
    }

    fn filter(&self) -> PullFilter {
        let me = self.login.clone().unwrap_or_default();
        PullFilter {
            author: if self.quick == Quick::Mine {
                me.clone()
            } else {
                String::new()
            },
            review_requested: if self.quick == Quick::ReviewRequested {
                me
            } else {
                String::new()
            },
            text: self.text.clone(),
        }
    }

    /// Shows the pull request `number`, in the list or not.
    pub fn select(&mut self, number: u64, cx: &mut Context<Self>) {
        self.selected = Some(number);
        let known = match &self.pulls {
            Loading::Ready(list) => list.iter().find(|p| p.number == number).cloned(),
            _ => None,
        };
        cx.emit(PullSelected { number, known });
        cx.notify();
    }

    fn row(&self, pull: &PullRequest, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let number = pull.number;
        let selected = self.selected == Some(number);
        let (icon, color) = status_look(pull.status(), theme);
        let by = t(
            &msg!(
                "github-pulls-openedBy",
                number = number.to_string(),
                author = pull.user.login.clone()
            ),
            cx,
        );
        div()
            .id(("github-pull", usize::try_from(number).unwrap_or(usize::MAX)))
            .accessible(Role::ListItem, pull.title.clone())
            .aria_selected(selected)
            .tab_index(0)
            .focus_visible(|s| s.bg(theme.palette.surface_hover))
            .flex()
            .gap(px(10.0))
            .px(px(12.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .when(selected, |d| d.bg(theme.palette.surface_hover))
            .hover(|s| s.bg(theme.palette.surface_hover))
            .cursor_pointer()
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
                    .gap(px(2.0))
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(pull.title.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(4.0))
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_muted)
                            .child(by)
                            .child("\u{b7}")
                            .child(RelativeTime::new(
                                ("github-pull-updated", usize::try_from(number).unwrap_or(0)),
                                pull.updated_millis(),
                            )),
                    )
                    .child(faint_line(pull.head.branch.clone(), theme).truncate()),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.select(number, cx)))
            .into_any_element()
    }
}

impl Render for PullList {
    #[allow(clippy::too_many_lines, reason = "the filters and the list")]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if matches!(self.pulls, Loading::Idle) {
            self.load(false, cx);
        }
        self.keep_fresh(window, cx);
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        let state = SegmentedControl::new(
            "github-pulls-state",
            msg!("github-pulls-stateLabel"),
            vec![
                Choice::new("open", msg!("github-pulls-state-open")),
                Choice::new("closed", msg!("github-pulls-state-closed")),
                Choice::new("all", msg!("github-pulls-state-all")),
            ],
            self.state.as_str(),
        )
        .fill()
        .on_change({
            let this = this.clone();
            move |value, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.state = match value.as_ref() {
                        "closed" => PullState::Closed,
                        "all" => PullState::All,
                        _ => PullState::Open,
                    };
                    this.load(false, cx);
                });
            }
        });
        let quick = SegmentedControl::new(
            "github-pulls-quick",
            msg!("github-pulls-quickLabel"),
            vec![
                Choice::new("all", msg!("github-pulls-quick-all")),
                Choice::new("mine", msg!("github-pulls-quick-mine")),
                Choice::new("review", msg!("github-pulls-quick-review")),
            ],
            match self.quick {
                Quick::All => "all",
                Quick::Mine => "mine",
                Quick::ReviewRequested => "review",
            },
        )
        .fill()
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.quick = match value.as_ref() {
                    "mine" => Quick::Mine,
                    "review" => Quick::ReviewRequested,
                    _ => Quick::All,
                };
                cx.notify();
            });
        });
        let body: AnyElement = match &self.pulls {
            Loading::Idle | Loading::Busy => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loading::Failed(e) => ErrorState::new("github-pulls-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.load(true, cx)))
                .into_any_element(),
            Loading::Ready(list) => {
                let filter = self.filter();
                let shown: Vec<PullRequest> = list.iter().filter(|p| filter.matches(p)).cloned().collect();
                if shown.is_empty() {
                    div()
                        .p(px(16.0))
                        .child(EmptyState::new(
                            IconName::GitPullRequest,
                            msg!("github-pulls-empty"),
                        ))
                        .into_any_element()
                } else {
                    let rows: Vec<AnyElement> = shown.iter().map(|p| self.row(p, &theme, cx)).collect();
                    div()
                        .id("github-pulls-list")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .children(rows)
                        .scrollbar()
                        .into_any_element()
                }
            }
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
                    .gap(px(6.0))
                    .p(px(8.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(div().flex_1().child(self.search.clone()))
                            .child(
                                IconButton::new(
                                    "github-pulls-refresh",
                                    IconName::RefreshCw,
                                    msg!("github-pulls-refresh"),
                                )
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, _, cx| this.load(true, cx))),
                            ),
                    )
                    .child(state)
                    .child(quick)
                    .child(
                        Button::new("github-pulls-new", msg!("github-newPull-button"))
                            .icon(IconName::Plus)
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(NewPullRequested))),
                    ),
            )
            .child(body)
    }
}

/// The parts of a pull request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Conversation,
    Commits,
    Files,
    Checks,
}

impl Part {
    const ALL: [Part; 4] = [Part::Conversation, Part::Commits, Part::Files, Part::Checks];

    const fn id(self) -> &'static str {
        match self {
            Part::Conversation => "conversation",
            Part::Commits => "commits",
            Part::Files => "files",
            Part::Checks => "checks",
        }
    }
}

/// A message of the conversation: a comment or a review.
struct Entry {
    /// REST identifier.
    id: u64,
    author: String,
    at: i64,
    review: Option<String>,
    body: Option<Entity<Markdown>>,
}

/// How much of the pull request shown was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// Only what the list knew: the rest is being read.
    Preview,
    /// Everything, being read again.
    Updating,
    /// Everything.
    Complete,
}

/// Rendered once per pull request read.
struct Shown {
    stage: Stage,
    detail: PullDetail,
    description: Option<Entity<Markdown>>,
    conversation: Vec<Entry>,
    diff: Rc<Prepared>,
    /// Files without a diff GitHub could send (binary, too large).
    without_diff: Vec<String>,
}

/// Nothing moved on GitHub from one read to the other: nothing is drawn
/// again.
fn same(shown: &PullDetail, read: &PullDetail) -> bool {
    let counts = |d: &PullDetail| (d.comments.len(), d.reviews.len(), d.commits.len());
    let state = |d: &PullDetail| {
        let pull = &d.pull;
        (pull.updated_at.clone(), pull.head.sha.clone(), pull.mergeable)
    };
    shown.checks == read.checks && counts(shown) == counts(read) && state(shown) == state(read)
}

impl Live for PullView {
    fn next(&mut self) -> &mut Option<gpui::Task<()>> {
        &mut self.next
    }

    fn reread(&mut self, cx: &mut Context<Self>) {
        // Nothing while it is read for another reason.
        if let (Some(number), Loading::Ready(shown)) = (self.number, &self.shown)
            && shown.stage == Stage::Complete
        {
            let head = shown.detail.pull.head.sha.clone();
            self.fetch(number, Some(head), true, true, cx);
        }
    }
}

/// The pull request chosen.
pub struct PullView {
    github: GitHubService,
    project: String,
    number: Option<u64>,
    part: Part,
    shown: Loading<Shown>,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    next: Option<gpui::Task<()>>,
    actions: actions::Actions,
    review: review::Review,
}

impl Reacts for PullView {
    fn github(&self) -> &GitHubService {
        &self.github
    }

    fn reacting(&mut self) -> &mut Reacting {
        &mut self.actions.reacting
    }

    fn echoes(&mut self) -> Option<&mut Echoes> {
        match &mut self.shown {
            Loading::Ready(shown) => Some(&mut shown.detail.echoes),
            _ => None,
        }
    }
}

impl EventEmitter<CheckoutPullRequested> for PullView {}
impl EventEmitter<PullChanged> for PullView {}

impl std::fmt::Debug for PullView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PullView")
            .field("project", &self.project)
            .field("number", &self.number)
            .finish_non_exhaustive()
    }
}

/// `path` written so that the patch parser reads it back whatever it holds
/// (spaces, quotes, line breaks): quoted and escaped as Git does.
fn quote_path(path: &str) -> String {
    if !path
        .chars()
        .any(|c| c == '"' || c == '\\' || c.is_whitespace() || c.is_control())
    {
        return path.to_string();
    }
    let mut out = String::from("\"");
    for c in path.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The files of a pull request as parsed diffs, and the paths of those
/// GitHub sends without a diff.
pub(super) fn file_diffs(files: &[nexora_github::PullFile]) -> (Vec<FileDiff>, Vec<String>) {
    use std::fmt::Write as _;
    // `a/` or `b/` before a path, inside its quotes when it has some.
    let side = |prefix: &str, p: &str| match p.strip_prefix('"') {
        Some(rest) => format!("\"{prefix}/{rest}"),
        None => format!("{prefix}/{p}"),
    };
    let mut text = String::new();
    let mut without = Vec::new();
    for file in files {
        let Some(patch) = file.patch.as_deref().filter(|p| !p.is_empty()) else {
            without.push(file.filename.clone());
            continue;
        };
        let new = quote_path(&file.filename);
        let old = quote_path(file.previous_filename.as_deref().unwrap_or(&file.filename));
        let (a, b) = (side("a", &old), side("b", &new));
        let _ = writeln!(text, "diff --git {a} {b}");
        let _ = match file.status.as_str() {
            "added" => write!(text, "new file mode 100644\n--- /dev/null\n+++ {b}\n"),
            "removed" => write!(text, "deleted file mode 100644\n--- {a}\n+++ /dev/null\n"),
            _ if file.previous_filename.is_some() => {
                write!(text, "rename from {old}\nrename to {new}\n--- {a}\n+++ {b}\n")
            }
            _ => write!(text, "--- {a}\n+++ {b}\n"),
        };
        text.push_str(patch);
        if !patch.ends_with('\n') {
            text.push('\n');
        }
    }
    (parse_patch(&text), without)
}

fn review_label(state: &str) -> Option<Msg> {
    match state {
        "APPROVED" => Some(msg!("github-pulls-review-approved")),
        "CHANGES_REQUESTED" => Some(msg!("github-pulls-review-changes")),
        "COMMENTED" => Some(msg!("github-pulls-review-commented")),
        "DISMISSED" => Some(msg!("github-pulls-review-dismissed")),
        _ => None,
    }
}

impl PullView {
    /// Nothing chosen yet.
    pub fn new(github: GitHubService, project: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            // Nothing of the previous account stays on screen.
            this.shown = if this.number.is_some() {
                Loading::Busy
            } else {
                Loading::Idle
            };
            this.load(false, cx);
        });
        let actions = actions::Actions::new(&github, &project, window, cx);
        let review = review::Review::new(&github, &project, window, cx);
        Self {
            github,
            project,
            reading: 0,
            next: None,
            number: None,
            part: Part::Conversation,
            shown: Loading::Idle,
            actions,
            review,
        }
    }

    /// Shows the pull request `number`: at once what is `known` of it, then
    /// everything.
    pub fn show(&mut self, number: u64, known: Option<PullRequest>, cx: &mut Context<Self>) {
        if self.number != Some(number) || !matches!(self.shown, Loading::Ready(_)) {
            self.shown = match known {
                Some(pull) => Loading::Ready(Shown {
                    stage: Stage::Preview,
                    description: markdown(pull.body.as_deref().unwrap_or_default(), cx),
                    detail: PullDetail {
                        pull,
                        ..PullDetail::default()
                    },
                    conversation: Vec::new(),
                    diff: Rc::new(diff::prepare(Vec::new(), true)),
                    without_diff: Vec::new(),
                }),
                None => Loading::Busy,
            };
        }
        self.number = Some(number);
        self.load(false, cx);
    }

    fn load(&mut self, force: bool, cx: &mut Context<Self>) {
        let Some(number) = self.number else {
            return;
        };
        let head = if let Loading::Ready(shown) = &mut self.shown {
            if shown.stage == Stage::Complete {
                shown.stage = Stage::Updating;
            }
            Some(shown.detail.pull.head.sha.clone())
        } else {
            self.shown = Loading::Busy;
            None
        };
        self.fetch(number, head, force, false, cx);
    }

    /// Reads it; `quiet`: a failure, or an answer that says nothing new,
    /// leaves what is shown.
    fn fetch(&mut self, number: u64, head: Option<String>, force: bool, quiet: bool, cx: &mut Context<Self>) {
        self.reading += 1;
        let reading = self.reading;
        let (github, project) = (self.github.clone(), self.project.clone());
        let task = cx.background_spawn(async move {
            github
                .pull_request(&project, number, head.as_deref(), force)
                .map(|detail| {
                    let (files, without) = file_diffs(&detail.files);
                    (detail, diff::prepare(files, true), without)
                })
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.reading != reading {
                    return;
                }
                if quiet
                    && let Loading::Ready(shown) = &this.shown
                    && result
                        .as_ref()
                        .map_or(true, |(detail, ..)| same(&shown.detail, detail))
                {
                    return;
                }
                this.shown = match result {
                    Ok((detail, prepared, without_diff)) => {
                        let description = match &this.shown {
                            // Kept when it did not change: no blink.
                            Loading::Ready(s) if s.detail.pull.body == detail.pull.body => {
                                s.description.clone()
                            }
                            _ => markdown(detail.pull.body.as_deref().unwrap_or_default(), cx),
                        };
                        let mut conversation: Vec<Entry> = detail
                            .comments
                            .iter()
                            .map(|c| Entry {
                                id: c.id,
                                author: c.user.login.clone(),
                                at: nexora_github::time_millis(&c.created_at),
                                review: None,
                                body: markdown(&c.body, cx),
                            })
                            .collect();
                        conversation.extend(detail.reviews.iter().filter(|r| r.state != "PENDING").map(
                            |r| Entry {
                                id: r.id,
                                author: r.user.login.clone(),
                                at: nexora_github::time_millis(r.submitted_at.as_deref().unwrap_or_default()),
                                review: Some(r.state.clone()),
                                body: markdown(&r.body, cx),
                            },
                        ));
                        conversation.sort_by_key(|e| e.at);
                        let people = people_of(&detail.pull.user.login, &detail.comments);
                        this.set_near(&people, cx);
                        Loading::Ready(Shown {
                            stage: Stage::Complete,
                            detail,
                            description,
                            conversation,
                            diff: Rc::new(prepared),
                            without_diff,
                        })
                    }
                    Err(e) => Loading::Failed(e),
                };
                if this.part == Part::Files && matches!(this.shown, Loading::Ready(_)) {
                    this.load_review(cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Checks the branch out; none when the fork was deleted.
    fn checkout_button(pull: &PullRequest, cx: &mut Context<Self>) -> Option<Button> {
        let (head, base) = pull.head.repo.as_ref().zip(pull.base.repo.as_ref())?;
        let checkout = nexora_git::PullCheckout {
            number: pull.number,
            branch: pull.head.branch.clone(),
            base: base.full_name.clone(),
            head: head.full_name.clone(),
        };
        // Conflicts are resolved here, once the branch is checked out.
        let label = if pull.status() == PullStatus::Open && pull.mergeable == Some(false) {
            msg!("github-pulls-resolveHere")
        } else {
            msg!("github-pulls-checkout")
        };
        Some(
            Button::new("github-pull-checkout", label)
                .icon(IconName::GitBranch)
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Secondary)
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(CheckoutPullRequested(checkout.clone()));
                })),
        )
    }

    fn header(shown: &Shown, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let pull = &shown.detail.pull;
        let status = pull.status();
        // The list knows neither the commits nor the lines of a pull request.
        let counted = shown.stage != Stage::Preview;
        // A form opened on an old value would send it back.
        let ready = shown.stage == Stage::Complete;
        let (icon, color) = status_look(status, theme);
        let tone = match status {
            PullStatus::Open => Tone::Success,
            PullStatus::Draft => Tone::Neutral,
            PullStatus::Merged => Tone::Accent,
            PullStatus::Closed => Tone::Danger,
        };
        let url = pull.html_url.clone();
        let wants = msg!(
            "github-pulls-wantsToMerge",
            author = pull.user.login.clone(),
            count = i64::from(pull.commits),
            base = pull.base.branch.clone(),
            head = pull.head.label.clone()
        );
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .px(px(16.0))
            .py(px(12.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(text_px(text::LG.size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{} #{}", pull.title, pull.number)),
                    )
                    .children(Self::checkout_button(pull, cx))
                    .child(
                        Button::new("github-pull-edit", msg!("github-pulls-edit"))
                            .icon(IconName::Pencil)
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .disabled(!ready)
                            .on_click(cx.listener(|this, _, window, cx| this.open_edit(window, cx))),
                    )
                    .child(
                        Button::new("github-pull-open", msg!("github-pulls-openOnGitHub"))
                            .icon(IconName::ExternalLink)
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .on_click(move |_, _, cx| super::external::open(&url, cx)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .text_color(theme.palette.text_muted)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(Icon::new(icon).size(IconSize::Sm).color(color))
                            .child(Badge::new(status_label(status)).tone(tone)),
                    )
                    .when(counted, |d| {
                        d.child(t(&wants, cx))
                            .child(
                                div()
                                    .text_color(theme.palette.success)
                                    .child(format!("+{}", pull.additions)),
                            )
                            .child(
                                div()
                                    .text_color(theme.palette.danger)
                                    .child(format!("\u{2212}{}", pull.deletions)),
                            )
                    })
                    .when(!counted, |d| d.child(pull.head.label.clone())),
            )
            .child(Self::meta_line(&shown.detail, ready, theme, cx))
            .into_any_element()
    }

    /// Reviewers, assignees, milestone and labels, and the button that
    /// changes them.
    fn meta_line(detail: &PullDetail, ready: bool, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let pull = &detail.pull;
        let owners = detail.code_owners();
        let names = |list: &[nexora_github::Actor]| {
            list.iter()
                .map(|a| a.login.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let item = |label: Msg, value: Option<String>, cx: &mut Context<Self>| {
            div()
                .flex()
                .gap(px(4.0))
                .min_w_0()
                .child(div().text_color(theme.palette.text_muted).child(t(&label, cx)))
                .child(match value.filter(|v| !v.is_empty()) {
                    Some(v) => div().truncate().child(v),
                    None => div()
                        .text_color(theme.palette.text_muted)
                        .child(t(&msg!("github-pulls-none"), cx)),
                })
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(16.0))
            .gap_y(px(6.0))
            .text_size(text_px(text::SM.size))
            .child(item(
                msg!("github-pulls-reviewersOf"),
                Some(names(&pull.requested_reviewers)),
                cx,
            ))
            .when(!owners.is_empty(), |d| {
                d.child(item(msg!("github-pulls-ownersOf"), Some(owners.join(", ")), cx))
            })
            .child(item(
                msg!("github-pulls-assigneesOf"),
                Some(names(&pull.assignees)),
                cx,
            ))
            .child(item(
                msg!("github-pulls-milestoneOf"),
                pull.milestone.as_ref().map(|m| m.title.clone()),
                cx,
            ))
            .when(!pull.labels.is_empty(), |d| {
                d.child(
                    div().flex().flex_wrap().gap(px(4.0)).children(
                        pull.labels
                            .iter()
                            .enumerate()
                            .map(|(i, l)| label_tag(("github-pull-label", i), l)),
                    ),
                )
            })
            .child(
                Button::new("github-pull-meta", msg!("github-pulls-metaOpen"))
                    .icon(IconName::Tag)
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .disabled(!ready)
                    .on_click(cx.listener(|this, _, window, cx| this.open_meta(window, cx))),
            )
            .into_any_element()
    }

    fn tabs(&self, shown: &Shown, cx: &mut Context<Self>) -> AnyElement {
        let d = &shown.detail;
        let count = |n: usize| {
            if shown.stage == Stage::Preview {
                "\u{2026}".to_string()
            } else {
                n.to_string()
            }
        };
        let items = Part::ALL
            .iter()
            .map(|part| {
                let label = match part {
                    Part::Conversation => msg!(
                        "github-pulls-tab-conversation",
                        count = count(shown.conversation.len())
                    ),
                    Part::Commits => msg!("github-pulls-tab-commits", count = count(d.commits.len())),
                    Part::Files => {
                        msg!("github-pulls-tab-files", count = count(d.files.len()))
                    }
                    Part::Checks => msg!("github-pulls-tab-checks", count = count(d.checks.items.len())),
                };
                TabItem::new(part.id(), label)
            })
            .collect();
        let this = cx.entity().downgrade();
        div()
            .px(px(12.0))
            .pt(px(6.0))
            .child(
                Tabs::new(
                    "github-pull-tabs",
                    msg!("github-pulls-parts"),
                    items,
                    self.part.id(),
                )
                .on_select(move |value, _, cx| {
                    let Some(part) = Part::ALL.into_iter().find(|p| p.id() == value.as_ref()) else {
                        return;
                    };
                    let _ = this.update(cx, |this, cx| {
                        this.part = part;
                        if part == Part::Files {
                            this.load_review(cx);
                        }
                        cx.notify();
                    });
                }),
            )
            .into_any_element()
    }

    #[allow(
        clippy::too_many_lines,
        reason = "the cards, then the state of the checks and the merge"
    )]
    fn conversation(shown: &Shown, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let pull = &shown.detail.pull;
        let empty = || msg!("github-pulls-noDescription");
        let echoes = &shown.detail.echoes;
        let description = Message {
            id: ("github-pull-entry", 0),
            author: pull.user.login.clone(),
            label: None,
            at: pull.created_millis(),
            body: shown.description.clone(),
            empty: empty(),
            reactions: reactions(0, Some(&echoes.description), theme, cx),
        };
        let mut children = vec![description.render(theme, cx)];
        let mut references = echoes.references.iter().enumerate().peekable();
        for (i, entry) in shown.conversation.iter().enumerate() {
            while let Some((n, r)) = references.next_if(|(_, r)| r.at < entry.at) {
                children.push(reference(n, r, &pull.html_url, theme, cx));
            }
            let label = entry.review.as_deref().and_then(review_label);
            if entry.body.is_none() && label.is_none() {
                continue;
            }
            let of = if entry.review.is_some() {
                &echoes.reviews
            } else {
                &echoes.comments
            };
            let message = Message {
                id: ("github-pull-entry", i + 1),
                author: entry.author.clone(),
                label,
                at: entry.at,
                body: entry.body.clone(),
                empty: empty(),
                reactions: reactions(i + 1, of.get(&entry.id), theme, cx),
            };
            children.push(message.render(theme, cx));
        }
        children.extend(references.map(|(n, r)| reference(n, r, &pull.html_url, theme, cx)));
        let checks = &shown.detail.checks;
        let blockers: Vec<Msg> = nexora_github::blockers(pull, checks)
            .into_iter()
            .filter(|b| {
                !matches!(
                    b,
                    Blocker::Conflicts | Blocker::ChecksFailed | Blocker::ChecksPending
                )
            })
            .map(|b| match b {
                Blocker::Draft => msg!("github-pulls-blocked-draft"),
                Blocker::Behind => msg!("github-pulls-blocked-behind"),
                Blocker::Rules => msg!("github-pulls-blocked-rules"),
                _ => msg!("github-pulls-blocked-computing"),
            })
            .collect();
        let auto = pull
            .auto_merge
            .as_ref()
            .map(|a| msg!("github-pulls-autoOn", method = a.merge_method.clone()));
        let merge = match (pull.status(), pull.mergeable) {
            (PullStatus::Open | PullStatus::Draft, Some(true)) => {
                Some((msg!("github-pulls-mergeable"), Tone::Success))
            }
            (PullStatus::Open | PullStatus::Draft, Some(false)) => {
                Some((msg!("github-pulls-conflicts"), Tone::Danger))
            }
            _ => None,
        };
        let checks_line = match checks.state {
            CheckState::None => None,
            CheckState::Success => Some((msg!("github-pulls-checks-success"), Tone::Success)),
            CheckState::Pending => Some((msg!("github-pulls-checks-pending"), Tone::Warning)),
            CheckState::Failure => Some((msg!("github-pulls-checks-failure"), Tone::Danger)),
        };
        div()
            .id("github-pull-conversation")
            .flex()
            .flex_col()
            .gap(px(12.0))
            .p(px(16.0))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(children)
            .when(shown.stage == Stage::Preview, |d| d.child(Spinner::new()))
            .when(
                checks_line.is_some() || merge.is_some() || !blockers.is_empty() || auto.is_some(),
                |d| {
                    d.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.0))
                            .children(checks_line.map(|(m, tone)| Badge::new(m).tone(tone)))
                            .children(merge.map(|(m, tone)| Badge::new(m).tone(tone)))
                            .children(blockers.into_iter().map(|m| Badge::new(m).tone(Tone::Warning)))
                            .children(auto.map(|m| Badge::new(m).tone(Tone::Accent))),
                    )
                },
            )
            .scrollbar()
            .into_any_element()
    }

    fn commits(shown: &Shown, theme: &Theme) -> AnyElement {
        div()
            .id("github-pull-commits")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(shown.detail.commits.iter().map(|c| {
                let author = c
                    .author
                    .as_ref()
                    .map_or_else(|| c.commit.author.name.clone(), |a| a.login.clone());
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(16.0))
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .child(
                        Icon::new(IconName::GitCommitHorizontal)
                            .size(IconSize::Sm)
                            .color(theme.palette.text_muted),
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
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(c.title().to_string()),
                            )
                            .child(faint_line(author, theme)),
                    )
                    .child(
                        div()
                            .font_family("monospace")
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_muted)
                            .child(c.sha.chars().take(7).collect::<String>()),
                    )
            }))
            .scrollbar()
            .into_any_element()
    }

    fn files(&self, shown: &Shown, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let commenting = self.commenting(cx);
        let diff = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .when(!shown.without_diff.is_empty(), |d| {
                d.child(
                    div()
                        .px(px(16.0))
                        .py(px(6.0))
                        .border_b_1()
                        .border_color(theme.palette.border)
                        .child(faint_line(
                            t(
                                &msg!("github-pulls-withoutDiff", files = shown.without_diff.join(", ")),
                                cx,
                            ),
                            theme,
                        )),
                )
            })
            .child(diff::render_commenting(
                "github-pull-diff",
                &shown.diff,
                Layout::Unified,
                commenting,
                theme,
            ));
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .child(diff)
            .child(self.review_panel(shown, theme, cx))
            .into_any_element()
    }

    fn checks(shown: &Shown, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let checks = &shown.detail.checks;
        if checks.items.is_empty() {
            return div()
                .p(px(16.0))
                .child(EmptyState::new(
                    IconName::CircleCheck,
                    msg!("github-pulls-noChecks"),
                ))
                .into_any_element();
        }
        div()
            .id("github-pull-checks")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(checks.items.iter().enumerate().map(|(i, c)| {
                let (icon, color): (IconName, gpui::Hsla) = match c.state {
                    CheckState::Success => (IconName::CircleCheck, theme.palette.success.into()),
                    CheckState::Pending | CheckState::None => {
                        (IconName::Circle, theme.palette.warning.into())
                    }
                    CheckState::Failure => (IconName::CircleX, theme.palette.danger.into()),
                };
                let url = c.url.clone();
                let rerun = c.rerun.map(|r| (r, c.name.clone()));
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(16.0))
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .child(Icon::new(icon).size(IconSize::Sm).color(color))
                    .child(div().flex_1().min_w_0().truncate().child(c.name.clone()))
                    .child(faint_line(c.detail.clone(), theme))
                    .when(super::external::is_github_url(&url), |d| {
                        d.child(
                            IconButton::new(
                                ("github-check-open", i),
                                IconName::ExternalLink,
                                msg!("github-pulls-openCheck"),
                            )
                            .size(ButtonSize::Xs)
                            .variant(ButtonVariant::Ghost)
                            .on_click(move |_, _, cx| super::external::open(&url, cx)),
                        )
                    })
                    .children(rerun.map(|(rerun, name)| {
                        IconButton::new(
                            ("github-check-rerun", i),
                            IconName::RefreshCw,
                            msg!("github-pulls-rerun"),
                        )
                        .size(ButtonSize::Xs)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.ask_rerun(name.clone(), rerun, window, cx);
                        }))
                    }))
            }))
            .scrollbar()
            .into_any_element()
    }
}

impl Render for PullView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        self.keep_fresh(window, cx);
        self.sync_summary(window, cx);
        if matches!(self.shown, Loading::Ready(_)) {
            return self.render_ready(&theme, cx);
        }
        let root = div().flex().flex_col().size_full().min_h_0().min_w_0();
        match &self.shown {
            Loading::Idle => root
                .items_center()
                .justify_center()
                .child(EmptyState::new(
                    IconName::GitPullRequest,
                    msg!("github-pulls-pick"),
                ))
                .into_any_element(),
            Loading::Busy => root.p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loading::Failed(e) => root
                .child(
                    ErrorState::new("github-pull-error", e)
                        .on_retry(cx.listener(|this, _, _, cx| this.load(true, cx))),
                )
                .into_any_element(),
            Loading::Ready(_) => div().into_any_element(),
        }
    }
}

impl PullView {
    fn render_ready(&mut self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let Loading::Ready(shown) = std::mem::replace(&mut self.shown, Loading::Busy) else {
            return div().into_any_element();
        };
        let body = match self.part {
            Part::Conversation => div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(Self::conversation(&shown, theme, cx))
                .child(self.actions_footer(&shown, theme, cx))
                .child(self.actions.reacting.menu())
                .into_any_element(),
            _ if shown.stage == Stage::Preview => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Part::Commits => Self::commits(&shown, theme),
            Part::Files => self.files(&shown, theme, cx),
            Part::Checks => Self::checks(&shown, theme, cx),
        };
        let out = div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(Self::header(&shown, theme, cx))
            .child(self.tabs(&shown, cx))
            .child(div().flex().flex_col().flex_1().min_h_0().child(body))
            .children(self.actions.dialogs())
            .into_any_element();
        self.shown = Loading::Ready(shown);
        out
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use nexora_git::FileStatus;
    use nexora_github::PullFile;

    use super::{ACCOUNT_CHANGED, Loading, PullList, file_diffs, quote_path};

    #[gpui::test]
    fn the_list_is_read_again_when_the_account_changes(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        let paths =
            nexora_platform::paths::AppPaths::resolve(|key| (key == "NEXORA_DATA_DIR").then(|| root.clone()))
                .unwrap();
        let services = crate::startup::start(paths).unwrap();
        cx.update(|cx| {
            cx.set_global(nexora_ui::theme::Theme::default());
            nexora_ui::state::BusBridge::install(&services.bus, cx);
        });
        let github = services.github.clone();
        let (list, cx) = cx.add_window_view(move |window, cx| {
            PullList::new(github, uuid::Uuid::nil().to_string(), window, cx)
        });
        let publish = || {
            services.bus.publish(
                ACCOUNT_CHANGED,
                nexora_github::AccountChanged {
                    connected: false,
                    status: String::new(),
                },
            );
        };
        cx.run_until_parked();
        // Shown with an account, then disconnected.
        list.update(cx, |l, _| l.pulls = Loading::Ready(Vec::new()));
        publish();
        cx.executor().advance_clock(std::time::Duration::from_millis(50));
        cx.run_until_parked();
        assert!(list.read_with(cx, |l, _| matches!(l.pulls, Loading::Failed(_))));
    }

    fn file(name: &str, status: &str, previous: Option<&str>, patch: Option<&str>) -> PullFile {
        PullFile {
            filename: name.into(),
            previous_filename: previous.map(String::from),
            status: status.into(),
            patch: patch.map(String::from),
            ..PullFile::default()
        }
    }

    #[test]
    fn paths_are_quoted_only_when_needed() {
        assert_eq!(quote_path("src/a.rs"), "src/a.rs");
        assert_eq!(quote_path("my file.txt"), "\"my file.txt\"");
        assert_eq!(quote_path("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
    }

    #[test]
    fn github_patches_become_diffs_with_their_status() {
        let (diffs, without) = file_diffs(&[
            file("src/a.rs", "modified", None, Some("@@ -1 +1,2 @@\n-a\n+b\n+c")),
            file("new.txt", "added", None, Some("@@ -0,0 +1 @@\n+hello")),
            file("old.txt", "removed", None, Some("@@ -1 +0,0 @@\n-bye")),
            file(
                "dir/b name.rs",
                "renamed",
                Some("b.rs"),
                Some("@@ -1 +1 @@\n-x\n+y"),
            ),
            file("logo.png", "added", None, None),
        ]);
        assert_eq!(without, ["logo.png"]);
        assert_eq!(diffs.len(), 4);
        assert_eq!(diffs[0].path, "src/a.rs");
        assert_eq!((diffs[0].additions, diffs[0].deletions), (2, 1));
        assert_eq!(diffs[1].status, FileStatus::Added);
        assert_eq!(diffs[2].status, FileStatus::Deleted);
        assert_eq!(diffs[3].status, FileStatus::Renamed);
        assert_eq!(diffs[3].path, "dir/b name.rs");
        assert_eq!(diffs[3].old_path, "b.rs");
    }

    #[test]
    fn a_file_name_cannot_inject_lines_into_the_patch() {
        let (diffs, _) = file_diffs(&[file(
            "evil\n+++ b/other",
            "modified",
            None,
            Some("@@ -1 +1 @@\n-a\n+b"),
        )]);
        assert_eq!(diffs.len(), 1);
        assert_eq!(diffs[0].path, "evil\n+++ b/other");
    }
}
