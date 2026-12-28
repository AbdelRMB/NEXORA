//! The issues of the current repository: a list with filters on the left,
//! the issue chosen on the right ([`view`]) and the form that opens or
//! changes one ([`form`]). Text from GitHub is shown as data.

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_github::{ACCOUNT_CHANGED, Issue, IssueFilter, IssueStatus, PullState};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::feedback::{EmptyState, ErrorState, Spinner};
use nexora_widgets::input::SearchInput;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use super::conversation::{Loading, label_tag};
use super::live::Live;
use crate::github::GitHubService;

pub mod form;
pub mod view;

/// Labels shown on a line of the list.
const MAX_LABELS: usize = 3;

/// An issue was chosen in the list.
#[derive(Clone, Debug)]
pub struct IssueSelected {
    /// Its number.
    pub number: u64,
    /// What the list knows of it, shown while the rest is read.
    pub known: Option<Issue>,
}

/// The button that opens a new issue was pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewIssueRequested;

/// The button that shows the labels and milestones was pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SortingRequested;

/// Which issues of the list are shown, beyond their state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Quick {
    All,
    Mine,
    Assigned,
}

/// The icon and colour of an issue's status.
fn status_look(status: IssueStatus, theme: &Theme) -> (IconName, gpui::Hsla) {
    match status {
        IssueStatus::Open => (IconName::CircleDot, theme.palette.success.into()),
        IssueStatus::Completed => (IconName::CircleCheck, theme.accent.color.into()),
        IssueStatus::NotPlanned => (IconName::CircleX, theme.palette.text_muted.into()),
    }
}

fn status_label(status: IssueStatus) -> Msg {
    match status {
        IssueStatus::Open => msg!("github-issues-status-open"),
        IssueStatus::Completed => msg!("github-issues-status-completed"),
        IssueStatus::NotPlanned => msg!("github-issues-status-notPlanned"),
    }
}

/// The list of issues.
pub struct IssueList {
    github: GitHubService,
    project: String,
    state: PullState,
    quick: Quick,
    login: Option<String>,
    search: Entity<SearchInput>,
    text: String,
    labels: Entity<Select>,
    label: String,
    issues: Loading<Vec<Issue>>,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    next: Option<gpui::Task<()>>,
    selected: Option<u64>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for IssueList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IssueList")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<IssueSelected> for IssueList {}

impl Live for IssueList {
    fn next(&mut self) -> &mut Option<gpui::Task<()>> {
        &mut self.next
    }

    fn reread(&mut self, cx: &mut Context<Self>) {
        self.fetch(true, true, cx);
    }
}

impl EventEmitter<NewIssueRequested> for IssueList {}
impl EventEmitter<SortingRequested> for IssueList {}

/// Every label, then those of `issues`, by name.
fn label_options(issues: &[Issue]) -> Vec<SelectOption> {
    let mut names: Vec<&String> = issues
        .iter()
        .flat_map(|i| i.labels.iter())
        .map(|l| &l.name)
        .collect();
    names.sort_by_key(|n| (n.to_lowercase(), *n));
    names.dedup();
    std::iter::once(SelectOption::new("", msg!("github-issues-anyLabel")))
        .chain(
            names
                .into_iter()
                .map(|n| SelectOption::new(n.clone(), Text::data(n.clone()))),
        )
        .collect()
}

impl IssueList {
    /// The issues of `project`; read when first shown.
    pub fn new(github: GitHubService, project: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            SearchInput::new(
                msg!("github-issues-search"),
                msg!("github-issues-search"),
                window,
                cx,
            )
        });
        let labels = cx.new(|cx| {
            Select::new(
                "github-issues-label",
                msg!("github-issues-labelFilter"),
                label_options(&[]),
                Some("".into()),
                cx,
            )
            .searchable()
        });
        let subscriptions = vec![
            cx.subscribe(&search, |this: &mut Self, _, e: &Changed, cx| {
                this.text = e.0.trim().to_string();
                cx.notify();
            }),
            cx.subscribe(&labels, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.label = e.0.to_string();
                cx.notify();
            }),
        ];
        // Connected or disconnected meanwhile: the list shown is out of date.
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            if !matches!(this.issues, Loading::Idle) {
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
            labels,
            label: String::new(),
            issues: Loading::Idle,
            reading: 0,
            next: None,
            selected: None,
            _subscriptions: subscriptions,
        }
    }

    /// Reads the list again (from GitHub when `force`).
    pub fn load(&mut self, force: bool, cx: &mut Context<Self>) {
        if !(force && matches!(self.issues, Loading::Ready(_))) {
            self.issues = Loading::Busy;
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
                github.issues(&project, state, force).map(|l| (l, login))
            },
            move |this, result, cx| {
                if this.reading != reading {
                    return;
                }
                match result {
                    Ok((list, login)) => {
                        this.login = login;
                        this.offer_labels(&list, cx);
                        this.issues = Loading::Ready(list);
                    }
                    Err(_) if quiet => {}
                    Err(e) => this.issues = Loading::Failed(e),
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Offers the labels of `list`; a label chosen that none has any more
    /// would hide everything without saying why.
    fn offer_labels(&mut self, list: &[Issue], cx: &mut Context<Self>) {
        let options = label_options(list);
        if !options.iter().any(|o| o.value.as_ref() == self.label) {
            self.label.clear();
        }
        let chosen = self.label.clone();
        self.labels.update(cx, |s, cx| {
            s.set_options(options, cx);
            s.set_value(Some(chosen.into()), cx);
        });
    }

    /// Shows the issue just opened, in a list read again.
    pub fn show_created(&mut self, issue: Issue, cx: &mut Context<Self>) {
        self.state = PullState::Open;
        self.quick = Quick::All;
        self.label.clear();
        self.load(true, cx);
        self.selected = Some(issue.number);
        cx.emit(IssueSelected {
            number: issue.number,
            known: Some(issue),
        });
    }

    fn filter(&self) -> IssueFilter {
        let me = |quick: Quick| {
            if self.quick == quick {
                self.login.clone().unwrap_or_default()
            } else {
                String::new()
            }
        };
        IssueFilter {
            author: me(Quick::Mine),
            assignee: me(Quick::Assigned),
            label: self.label.clone(),
            text: self.text.clone(),
        }
    }

    /// Shows the issue `number`, in the list or not.
    pub fn select(&mut self, number: u64, cx: &mut Context<Self>) {
        self.selected = Some(number);
        let known = match &self.issues {
            Loading::Ready(list) => list.iter().find(|i| i.number == number).cloned(),
            _ => None,
        };
        cx.emit(IssueSelected { number, known });
        cx.notify();
    }

    fn row(&self, issue: &Issue, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let number = issue.number;
        let index = usize::try_from(number).unwrap_or(usize::MAX);
        let (icon, color) = status_look(issue.status(), theme);
        let by = t(
            &msg!(
                "github-pulls-openedBy",
                number = number.to_string(),
                author = issue.user.login.clone()
            ),
            cx,
        );
        div()
            .id(("github-issue", index))
            .accessible(Role::ListItem, issue.title.clone())
            .aria_selected(self.selected == Some(number))
            .tab_index(0)
            .focus_visible(|s| s.bg(theme.palette.surface_hover))
            .flex()
            .gap(px(10.0))
            .px(px(12.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .when(self.selected == Some(number), |d| {
                d.bg(theme.palette.surface_hover)
            })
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
                            .child(issue.title.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_muted)
                            .child(div().min_w_0().truncate().child(by))
                            .child("\u{b7}")
                            .child(div().flex_none().child(RelativeTime::new(
                                ("github-issue-updated", index),
                                issue.updated_millis(),
                            )))
                            .when(issue.comments > 0, |d| {
                                d.child(div().flex_1()).child(
                                    div()
                                        .flex()
                                        .flex_none()
                                        .items_center()
                                        .gap(px(4.0))
                                        .child(
                                            Icon::new(IconName::MessageSquare)
                                                .size(IconSize::Xs)
                                                .color(theme.palette.text_muted),
                                        )
                                        .child(issue.comments.to_string()),
                                )
                            }),
                    )
                    .when(!issue.labels.is_empty(), |d| {
                        d.child(Self::row_labels(issue, theme))
                    }),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.select(number, cx)))
            .into_any_element()
    }

    /// The first labels of an issue, and how many more it has.
    fn row_labels(issue: &Issue, theme: &Theme) -> gpui::Div {
        let more = issue.labels.len().saturating_sub(MAX_LABELS);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(4.0))
            .pt(px(2.0))
            .children(
                issue
                    .labels
                    .iter()
                    .take(MAX_LABELS)
                    .enumerate()
                    .map(|(i, l)| label_tag(("github-issue-row-label", i), l)),
            )
            .when(more > 0, |d| {
                d.child(
                    div()
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_muted)
                        .child(format!("+{more}")),
                )
            })
    }

    fn body(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let empty = |title: Msg| {
            div()
                .p(px(16.0))
                .child(EmptyState::new(IconName::CircleDot, title))
                .into_any_element()
        };
        match &self.issues {
            Loading::Idle | Loading::Busy => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loading::Failed(e) if e.params().contains_key("gone") => empty(msg!("github-issues-disabled")),
            Loading::Failed(e) => ErrorState::new("github-issues-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.load(true, cx)))
                .into_any_element(),
            Loading::Ready(list) => {
                let filter = self.filter();
                let rows: Vec<AnyElement> = list
                    .iter()
                    .filter(|i| filter.matches(i))
                    .map(|i| self.row(i, theme, cx))
                    .collect();
                if rows.is_empty() {
                    return empty(if list.is_empty() {
                        msg!("github-issues-empty")
                    } else {
                        msg!("github-issues-noMatch")
                    });
                }
                div()
                    .id("github-issues-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows)
                    .scrollbar()
                    .into_any_element()
            }
        }
    }

    fn state_control(&self, cx: &mut Context<Self>) -> SegmentedControl {
        let this = cx.entity().downgrade();
        SegmentedControl::new(
            "github-issues-state",
            msg!("github-pulls-stateLabel"),
            vec![
                Choice::new("open", msg!("github-pulls-state-open")),
                Choice::new("closed", msg!("github-pulls-state-closed")),
                Choice::new("all", msg!("github-pulls-state-all")),
            ],
            self.state.as_str(),
        )
        .fill()
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.state = match value.as_ref() {
                    "closed" => PullState::Closed,
                    "all" => PullState::All,
                    _ => PullState::Open,
                };
                this.load(false, cx);
            });
        })
    }

    fn quick_control(&self, cx: &mut Context<Self>) -> SegmentedControl {
        let this = cx.entity().downgrade();
        SegmentedControl::new(
            "github-issues-quick",
            msg!("github-pulls-quickLabel"),
            vec![
                Choice::new("all", msg!("github-pulls-quick-all")),
                Choice::new("mine", msg!("github-pulls-quick-mine")),
                Choice::new("assigned", msg!("github-issues-quick-assigned")),
            ],
            match self.quick {
                Quick::All => "all",
                Quick::Mine => "mine",
                Quick::Assigned => "assigned",
            },
        )
        .fill()
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.quick = match value.as_ref() {
                    "mine" => Quick::Mine,
                    "assigned" => Quick::Assigned,
                    _ => Quick::All,
                };
                cx.notify();
            });
        })
    }
}

impl Render for IssueList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if matches!(self.issues, Loading::Idle) {
            self.load(false, cx);
        }
        self.keep_fresh(window, cx);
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
                            .gap(px(4.0))
                            .child(div().flex_1().child(self.search.clone()))
                            .child(
                                IconButton::new(
                                    "github-issues-refresh",
                                    IconName::RefreshCw,
                                    msg!("github-pulls-refresh"),
                                )
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, _, cx| this.load(true, cx))),
                            ),
                    )
                    .child(self.state_control(cx))
                    .child(self.quick_control(cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(div().flex_1().min_w_0().child(self.labels.clone()))
                            .child(
                                IconButton::new(
                                    "github-issues-sorting",
                                    IconName::Tag,
                                    msg!("github-sorting-title"),
                                )
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(SortingRequested))),
                            ),
                    )
                    .child(
                        Button::new("github-issues-new", msg!("github-newIssue-button"))
                            .icon(IconName::Plus)
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(NewIssueRequested))),
                    ),
            )
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use nexora_github::Label;

    use super::*;

    #[test]
    fn each_label_is_offered_once_after_all_of_them() {
        let issue = |labels: &[&str]| Issue {
            labels: labels
                .iter()
                .map(|l| Label {
                    name: (*l).into(),
                    ..Label::default()
                })
                .collect(),
            ..Issue::default()
        };
        let options = label_options(&[issue(&["ui", "Bug"]), issue(&["ui"])]);
        let values: Vec<&str> = options.iter().map(|o| o.value.as_ref()).collect();
        assert_eq!(values, ["", "Bug", "ui"]);
    }
}
