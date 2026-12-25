//! The reviewers, assignees, labels and milestone of a pull request or an
//! issue (which has no reviewers), chosen from the lists of its repository.
//! Only what changed is sent, when the user saves.

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder, rgb,
};
use nexora_core::AppError;
use nexora_github::{Issue, PullMeta};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::choice::{Checkbox, Choice, RadioGroup, SegmentedControl};
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::feedback::Spinner;
use nexora_widgets::input::TextField;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonVariant};

use super::conversation::colour;
use crate::github::{GitHubService, PullChoices, PullDetail};

/// Height of the list: the same for every part, so the dialog does not jump.
const LIST_HEIGHT: f32 = 288.0;

/// The dialog was closed; `true` when something was changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MetaClosed(pub bool);

/// What was chosen in a [`MetaPicker`] changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MetaChanged;

/// The pull request or the issue to change.
#[derive(Clone, Debug)]
pub struct MetaTarget {
    /// Its number.
    number: u64,
    /// Its author, who cannot review it.
    author: String,
    /// What it has now.
    was: PullMeta,
    /// An issue: it has no reviewers.
    issue: bool,
    /// Who could review it, and why.
    hints: Vec<(String, Msg)>,
}

impl MetaTarget {
    /// A pull request.
    #[must_use]
    pub fn pull(detail: &PullDetail) -> Self {
        let pull = &detail.pull;
        let mut hints: Vec<(String, Msg)> = detail
            .code_owners()
            .into_iter()
            // A team (`org/team`) and an address are not people to ask.
            .filter(|o| !o.contains(['/', '@']))
            .map(|o| (o, msg!("github-pulls-codeOwner")))
            .collect();
        for login in &detail.hints.suggested {
            if !hints.iter().any(|(l, _)| l.eq_ignore_ascii_case(login)) {
                hints.push((login.clone(), msg!("github-pulls-suggested")));
            }
        }
        Self {
            hints,
            number: pull.number,
            author: pull.user.login.clone(),
            was: PullMeta::of(pull),
            issue: false,
        }
    }

    /// An issue.
    #[must_use]
    pub fn issue(issue: &Issue) -> Self {
        Self {
            number: issue.number,
            author: issue.user.login.clone(),
            was: issue.meta(),
            issue: true,
            hints: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Reviewers,
    Assignees,
    Labels,
    Milestone,
}

impl Part {
    const fn key(self) -> &'static str {
        match self {
            Self::Reviewers => "reviewers",
            Self::Assignees => "assignees",
            Self::Labels => "labels",
            Self::Milestone => "milestone",
        }
    }
}

/// The lists of a repository, in which people, labels and a milestone are
/// chosen.
pub struct MetaPicker {
    was: PullMeta,
    now: PullMeta,
    /// Who cannot be a reviewer; `None`: an issue, without reviewers.
    author: Option<String>,
    /// Who could review it, and why.
    hints: Vec<(String, Msg)>,
    /// Height of the list.
    height: f32,
    choices: Option<PullChoices>,
    part: Part,
    filter: Entity<TextField>,
    error: Option<AppError>,
    _subscription: Subscription,
}

impl std::fmt::Debug for MetaPicker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MetaPicker")
            .field("now", &self.now)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<MetaChanged> for MetaPicker {}

impl MetaPicker {
    /// The lists of `project`, read in the background, starting from `was`.
    pub fn new(
        github: GitHubService,
        project: String,
        was: PullMeta,
        author: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let filter = cx.new(|cx| {
            TextField::new(
                msg!("github-pulls-metaFilter"),
                msg!("github-pulls-metaFilter"),
                window,
                cx,
            )
        });
        let subscription = cx.subscribe(&filter, |_, _, _: &Changed, cx| cx.notify());
        let task = cx.background_spawn(async move { github.pull_choices(&project) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(choices) => this.choices = Some(choices),
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        Self {
            now: was.clone(),
            was,
            part: if author.is_some() {
                Part::Reviewers
            } else {
                Part::Assignees
            },
            author,
            hints: Vec::new(),
            height: LIST_HEIGHT,
            choices: None,
            filter,
            error: None,
            _subscription: subscription,
        }
    }

    /// The people proposed first as reviewers, and why.
    #[must_use]
    fn hinted(mut self, hints: Vec<(String, Msg)>) -> Self {
        self.hints = hints;
        self
    }

    fn hint(&self, part: Part, login: &str) -> Option<&Msg> {
        let mut hints = self.hints.iter().filter(|_| part == Part::Reviewers);
        hints
            .find(|(l, _)| l.eq_ignore_ascii_case(login))
            .map(|(_, why)| why)
    }

    /// Another height for the list.
    #[must_use]
    pub const fn list_height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// What is chosen.
    #[must_use]
    pub const fn now(&self) -> &PullMeta {
        &self.now
    }

    /// Starts again from `meta` (another template was chosen).
    pub fn set(&mut self, meta: PullMeta, cx: &mut Context<Self>) {
        self.was = meta.clone();
        self.now = meta;
        cx.notify();
    }

    /// The field that filters the lists.
    #[must_use]
    pub fn filter_focus(&self, cx: &gpui::App) -> FocusHandle {
        self.filter.focus_handle(cx)
    }

    fn changed(&self) -> bool {
        let sorted = |l: &[String]| {
            let mut l = l.to_vec();
            l.sort();
            l
        };
        sorted(&self.was.reviewers) != sorted(&self.now.reviewers)
            || sorted(&self.was.assignees) != sorted(&self.now.assignees)
            || sorted(&self.was.labels) != sorted(&self.now.labels)
            || self.was.milestone != self.now.milestone
    }

    /// The list of the part being changed, and what is chosen in it.
    fn list_of(&mut self, part: Part) -> &mut Vec<String> {
        match part {
            Part::Assignees => &mut self.now.assignees,
            Part::Labels => &mut self.now.labels,
            Part::Reviewers | Part::Milestone => &mut self.now.reviewers,
        }
    }

    /// The people of a part: the collaborators and those already chosen;
    /// the author never reviews their own pull request.
    fn people(&self, part: Part) -> Vec<String> {
        let chosen = if part == Part::Reviewers {
            &self.was.reviewers
        } else {
            &self.was.assignees
        };
        let mut people: Vec<String> = self
            .choices
            .iter()
            .flat_map(|c| c.people.iter())
            .chain(chosen)
            .chain(
                self.hints
                    .iter()
                    .filter(|_| part == Part::Reviewers)
                    .map(|(l, _)| l),
            )
            .filter(|l| part != Part::Reviewers || Some(*l) != self.author.as_ref())
            .cloned()
            .collect();
        people.sort_by_key(|l| (self.hint(part, l).is_none(), l.to_lowercase()));
        people.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        people
    }

    fn checklist(&self, part: Part, theme: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let filter = self.filter.read(cx).text(cx).trim().to_lowercase();
        let keep = |name: &str| filter.is_empty() || name.to_lowercase().contains(&filter);
        let items: Vec<(String, Option<u32>)> = if part == Part::Labels {
            let mut labels: Vec<(String, Option<u32>)> = self
                .choices
                .iter()
                .flat_map(|c| c.labels.iter())
                .map(|l| (l.name.clone(), colour(&l.color)))
                .collect();
            // Those of a template may not exist yet: GitHub creates them.
            for name in &self.was.labels {
                if !labels.iter().any(|(l, _)| l == name) {
                    labels.push((name.clone(), None));
                }
            }
            labels
        } else {
            self.people(part).into_iter().map(|l| (l, None)).collect()
        };
        let chosen = match part {
            Part::Assignees => &self.now.assignees,
            Part::Labels => &self.now.labels,
            _ => &self.now.reviewers,
        };
        let this = cx.entity().downgrade();
        items
            .into_iter()
            .filter(|(name, _)| keep(name))
            .enumerate()
            .map(|(i, (name, dot))| {
                let on = chosen.contains(&name);
                let this = this.clone();
                let value = name.clone();
                let why = self.hint(part, &name).map(|why| t(why, cx));
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .py(px(6.0))
                    .child(
                        Checkbox::new(("pull-meta-item", i), Text::data(name), on).on_change(
                            move |on, _, cx| {
                                let _ = this.update(cx, |this, cx| {
                                    let list = this.list_of(part);
                                    list.retain(|v| *v != value);
                                    if on {
                                        list.push(value.clone());
                                    }
                                    cx.emit(MetaChanged);
                                    cx.notify();
                                });
                            },
                        ),
                    )
                    .when_some(why, |d, why| {
                        d.child(
                            div()
                                .flex_none()
                                .text_size(text_px(text::XS.size))
                                .text_color(theme.palette.text_muted)
                                .child(why),
                        )
                    })
                    .when_some(dot, |d, dot| {
                        d.child(
                            div()
                                .flex_none()
                                .size(px(10.0))
                                .rounded_full()
                                .bg(rgb(dot))
                                .border_1()
                                .border_color(theme.palette.border),
                        )
                    })
                    .into_any_element()
            })
            .collect()
    }

    fn milestones(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut options = vec![Choice::new("none", msg!("github-pulls-noMilestone"))];
        options.extend(
            self.choices
                .iter()
                .flat_map(|c| c.milestones.iter())
                .map(|m| Choice::new(m.number.to_string(), Text::data(m.title.clone()))),
        );
        let value = self
            .now
            .milestone
            .map_or_else(|| "none".to_string(), |n| n.to_string());
        let this = cx.entity().downgrade();
        div()
            .p(px(12.0))
            .child(
                RadioGroup::new(
                    "pull-meta-milestone",
                    msg!("github-pulls-milestone"),
                    options,
                    value,
                )
                .on_change(move |value, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.now.milestone = value.parse().ok();
                        cx.emit(MetaChanged);
                        cx.notify();
                    });
                }),
            )
            .into_any_element()
    }

    fn body(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let reviewers = self
            .author
            .is_some()
            .then(|| Choice::new("reviewers", msg!("github-pulls-reviewers")));
        let parts = SegmentedControl::new(
            "pull-meta-part",
            msg!("github-pulls-metaParts"),
            reviewers
                .into_iter()
                .chain([
                    Choice::new("assignees", msg!("github-pulls-assignees")),
                    Choice::new("labels", msg!("github-pulls-labels")),
                    Choice::new("milestone", msg!("github-pulls-milestone")),
                ])
                .collect(),
            self.part.key(),
        )
        .fill()
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.part = match value.as_ref() {
                    "assignees" => Part::Assignees,
                    "labels" => Part::Labels,
                    "milestone" => Part::Milestone,
                    _ => Part::Reviewers,
                };
                cx.notify();
            });
        });
        let list: AnyElement = if self.choices.is_none() && self.error.is_none() {
            div().p(px(16.0)).child(Spinner::new()).into_any_element()
        } else if self.part == Part::Milestone {
            self.milestones(cx)
        } else {
            let rows = self.checklist(self.part, theme, cx);
            let empty = rows.is_empty().then(|| {
                let none = if self.part == Part::Labels {
                    msg!("github-pulls-noLabels")
                } else {
                    msg!("github-pulls-noPeople")
                };
                div()
                    .p(px(12.0))
                    .text_size(text_px(text::SM.size))
                    .text_color(theme.palette.text_muted)
                    .child(t(&none, cx))
            });
            div()
                .flex()
                .flex_col()
                .py(px(4.0))
                .children(rows)
                .children(empty)
                .into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(parts)
            .when(self.part != Part::Milestone, |d| d.child(self.filter.clone()))
            .child(
                div()
                    .id("pull-meta-list")
                    .accessible(Role::List, t(&msg!("github-pulls-metaParts"), cx))
                    .h(px(self.height))
                    .overflow_y_scroll()
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(theme.palette.border)
                    .child(list)
                    .scrollbar(),
            )
            .into_any_element()
    }
}

impl Render for MetaPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let body = self.body(&theme, cx);
        let error = self.error.as_ref().map(|e| error_line(e, &theme, cx));
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(body)
            .when_some(error, ParentElement::child)
    }
}

/// An error in the red of the theme.
fn error_line(e: &AppError, theme: &Theme, cx: &gpui::App) -> gpui::Div {
    div()
        .text_size(text_px(text::SM.size))
        .text_color(theme.palette.danger)
        .child(t(&Msg::error(e), cx))
}

/// The form that changes who reviews a pull request (or handles an issue)
/// and how it is sorted.
pub struct MetaDialog {
    github: GitHubService,
    project: String,
    target: MetaTarget,
    picker: Entity<MetaPicker>,
    busy: bool,
    error: Option<AppError>,
    cancel: FocusHandle,
    save: FocusHandle,
    _subscription: Subscription,
}

impl std::fmt::Debug for MetaDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MetaDialog")
            .field("number", &self.target.number)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<MetaClosed> for MetaDialog {}

impl MetaDialog {
    /// The form of `target`; the lists are read in the background.
    pub fn new(
        github: GitHubService,
        project: String,
        target: MetaTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let picker = cx.new(|cx| {
            let author = (!target.issue).then(|| target.author.clone());
            MetaPicker::new(
                github.clone(),
                project.clone(),
                target.was.clone(),
                author,
                window,
                cx,
            )
            .hinted(target.hints.clone())
        });
        let subscription = cx.subscribe(&picker, |_, _, _: &MetaChanged, cx| cx.notify());
        let this = Self {
            github,
            project,
            target,
            picker,
            busy: false,
            error: None,
            cancel: cx.focus_handle(),
            save: cx.focus_handle(),
            _subscription: subscription,
        };
        let filter = this.picker.read(cx).filter_focus(cx);
        let order = vec![filter.clone(), this.cancel.clone(), this.save.clone()];
        dialog::open(order, window, cx);
        window.focus(&filter, cx);
        this
    }

    fn close(changed: bool, window: &mut Window, cx: &mut Context<Self>) {
        dialog::close(window, cx);
        cx.emit(MetaClosed(changed));
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.picker.read(cx).changed() || self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let (github, project, number) = (self.github.clone(), self.project.clone(), self.target.number);
        let (was, now) = (self.target.was.clone(), self.picker.read(cx).now().clone());
        let task = cx.background_spawn(async move { github.set_pull_meta(&project, number, &was, &now) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(()) => Self::close(true, window, cx),
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for MetaDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let error = self.error.as_ref().map(|e| error_line(e, &theme, cx));
        let can_save = self.picker.read(cx).changed() && !self.busy;
        let title = if self.target.issue {
            msg!("github-issues-metaTitle", number = self.target.number)
        } else {
            msg!("github-pulls-metaTitle", number = self.target.number)
        };
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("pull-meta-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.busy)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(|_, _, window, cx| Self::close(false, window, cx))),
            )
            .child(
                Button::new("pull-meta-save", msg!("github-pulls-editSave"))
                    .variant(ButtonVariant::Primary)
                    .disabled(!can_save)
                    .loading(self.busy)
                    .track_focus(&self.save)
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            );
        let this = cx.entity().downgrade();
        Dialog::new(title)
            .size(DialogSize::Md)
            .body(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(self.picker.clone())
                    .when_some(error, ParentElement::child),
            )
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |_, cx| Self::close(false, window, cx));
            })
    }
}
