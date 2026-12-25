//! The page of GitLab and Bitbucket: the changes, the issues and the
//! pipelines of the repositories the projects come from. Only reads.

mod connect;
mod detail;

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use nexora_core::AppError;
use nexora_forges::{Change, Issue, Kind, Place, Repository, Run, RunState, Stage, Subject};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::Checkbox;
use nexora_widgets::feedback::{Badge, EmptyState, Spinner, Tone};
use nexora_widgets::navigation::{TabItem, Tabs, ViewHeader};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use self::connect::{AccountsClosed, AccountsDialog};
use self::detail::Detail;
use crate::forges::{ForgeProject, ForgeService};
use crate::nav::Page;
use crate::startup::Services;

/// What is listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Changes,
    Issues,
    Runs,
}

impl Part {
    const fn id(self) -> &'static str {
        match self {
            Part::Changes => "changes",
            Part::Issues => "issues",
            Part::Runs => "runs",
        }
    }
}

/// What was read, page after page.
#[derive(Clone)]
enum List {
    Changes(Vec<Change>),
    Issues(Vec<Issue>),
    Runs(Vec<Run>),
}

impl List {
    fn join(&mut self, next: List) {
        match (self, next) {
            (List::Changes(all), List::Changes(next)) => all.extend(next),
            (List::Issues(all), List::Issues(next)) => all.extend(next),
            (List::Runs(all), List::Runs(next)) => all.extend(next),
            (all, next) => *all = next,
        }
    }
}

struct Read {
    list: List,
    more: bool,
    /// The pages read.
    pages: u32,
}

/// The page of GitLab and Bitbucket.
pub struct ForgesView {
    service: ForgeService,
    projects: Option<Result<Vec<ForgeProject>, AppError>>,
    chooser: Entity<Select>,
    chosen: Option<usize>,
    repository: Option<Repository>,
    part: Part,
    /// Also those that are merged or closed.
    all: bool,
    read: Option<Result<Read, AppError>>,
    reading: bool,
    /// The last question asked: the answer of an older one is dropped.
    asked: u64,
    detail: Option<(Subject, Entity<Detail>)>,
    accounts: Option<(Entity<AccountsDialog>, Subscription)>,
    _chosen: Subscription,
}

impl std::fmt::Debug for ForgesView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ForgesView").finish_non_exhaustive()
    }
}

fn stage(stage: Stage, draft: bool) -> (Tone, Msg) {
    match stage {
        Stage::Open if draft => (Tone::Neutral, msg!("forges-stage-draft")),
        Stage::Open => (Tone::Success, msg!("forges-stage-open")),
        Stage::Merged => (Tone::Accent, msg!("forges-stage-merged")),
        Stage::Closed => (Tone::Danger, msg!("forges-stage-closed")),
    }
}

fn run_state(state: RunState) -> (Tone, Msg) {
    match state {
        RunState::Waiting => (Tone::Neutral, msg!("forges-run-waiting")),
        RunState::Running => (Tone::Warning, msg!("forges-run-running")),
        RunState::Passed => (Tone::Success, msg!("forges-run-passed")),
        RunState::Failed => (Tone::Danger, msg!("forges-run-failed")),
        RunState::Stopped => (Tone::Neutral, msg!("forges-run-stopped")),
    }
}

/// How a forge writes a number.
fn number(kind: Kind, subject: Subject) -> String {
    match (kind, subject) {
        (Kind::GitLab, Subject::Change(n)) => format!("!{n}"),
        (_, Subject::Change(n) | Subject::Issue(n)) => format!("#{n}"),
    }
}

/// How long ago, in words; nothing when it is not known.
fn ago(at: i64, cx: &gpui::App) -> String {
    if at == 0 {
        return String::new();
    }
    let now = nexora_widgets::data::now_millis();
    nexora_i18n::format::relative(at, now, nexora_ui::i18n::language(cx))
}

impl ForgesView {
    /// The page, with the first repository found.
    pub fn new(services: &Arc<Services>, cx: &mut Context<Self>) -> Self {
        let chooser = cx.new(|cx| {
            Select::new("repository", msg!("forges-repository"), Vec::new(), None, cx).searchable()
        });
        let chosen = cx.subscribe(&chooser, |this: &mut Self, _, chosen: &SelectChanged, cx| {
            this.open(chosen.0.parse().ok(), cx);
        });
        let mut this = Self {
            service: services.forges.clone(),
            projects: None,
            chooser,
            chosen: None,
            repository: None,
            part: Part::Changes,
            all: false,
            read: None,
            reading: false,
            asked: 0,
            detail: None,
            accounts: None,
            _chosen: chosen,
        };
        observe_events(
            cx,
            &[
                crate::projects::CATALOGUE_CHANGED,
                nexora_discovery::events::PROJECTS_DISCOVERED,
            ],
            |this: &mut Self, _, cx| this.load(false, cx),
        );
        this.load(false, cx);
        this
    }

    fn project(&self) -> Option<&ForgeProject> {
        self.projects.as_ref()?.as_ref().ok()?.get(self.chosen?)
    }

    fn at(&self, index: usize) -> Option<Place> {
        let list = self.projects.as_ref()?.as_ref().ok()?;
        list.get(index).map(|p| p.place.clone())
    }

    fn place(&self) -> Option<Place> {
        self.project().map(|p| p.place.clone())
    }

    /// Reads the repositories; the one shown stays, and is read `again`.
    fn load(&mut self, again: bool, cx: &mut Context<Self>) {
        let service = self.service.clone();
        let task = cx.background_spawn(async move { service.projects() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let shown = this.place();
                let mut next = None;
                if let Ok(list) = &result {
                    let options = list.iter().enumerate().map(|(i, p)| {
                        SelectOption::new(
                            i.to_string(),
                            Text::data(format!("{} · {}", p.name, p.place.path)),
                        )
                    });
                    let options = options.collect();
                    next = list
                        .iter()
                        .position(|p| Some(&p.place) == shown.as_ref())
                        .or_else(|| (!list.is_empty()).then_some(0));
                    this.chooser.update(cx, |s, cx| {
                        s.set_options(options, cx);
                        s.set_value(next.map(|i| i.to_string().into()), cx);
                    });
                }
                this.projects = Some(result);
                let same = shown.is_some() && shown == next.and_then(|i| this.at(i));
                if same && !again {
                    this.chosen = next;
                    cx.notify();
                } else {
                    this.open(next, cx);
                }
            });
        })
        .detach();
    }

    fn open(&mut self, project: Option<usize>, cx: &mut Context<Self>) {
        self.chosen = project;
        self.repository = None;
        self.detail = None;
        let Some(place) = self.place() else {
            self.read = None;
            cx.notify();
            return;
        };
        if place.kind == Kind::Bitbucket && self.part == Part::Issues {
            self.part = Part::Changes;
        }
        let (forges, asked) = (self.service.forges.clone(), place.clone());
        let task = cx.background_spawn(async move { forges.repository(&asked) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                // Its failure is that of the list, said there.
                if let Ok(repository) = result
                    && this.place().as_ref() == Some(&place)
                {
                    this.repository = Some(repository);
                    cx.notify();
                }
            });
        })
        .detach();
        self.read_list(false, cx);
    }

    /// Reads the first page, or the `next` one.
    fn read_list(&mut self, next: bool, cx: &mut Context<Self>) {
        let Some(place) = self.place() else { return };
        self.asked += 1;
        self.reading = true;
        if !next {
            self.read = None;
        }
        let page = match &self.read {
            Some(Ok(read)) => read.pages + 1,
            _ => 1,
        };
        let (asked, forges, part, all) = (self.asked, self.service.forges.clone(), self.part, self.all);
        let task = cx.background_spawn(async move {
            Ok::<_, AppError>(match part {
                Part::Changes => {
                    let page = forges.changes(&place, all, page)?;
                    (List::Changes(page.list), page.more)
                }
                Part::Issues => {
                    let page = forges.issues(&place, all, page)?;
                    (List::Issues(page.list), page.more)
                }
                Part::Runs => {
                    let page = forges.runs(&place, page)?;
                    (List::Runs(page.list), page.more)
                }
            })
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.asked != asked {
                    return;
                }
                this.reading = false;
                match (result, &mut this.read) {
                    (Ok((list, more)), Some(Ok(read))) if page > 1 => {
                        read.list.join(list);
                        read.more = more;
                        read.pages = page;
                    }
                    (Ok((list, more)), read) => {
                        *read = Some(Ok(Read { list, more, pages: 1 }));
                    }
                    // What was read stays.
                    (Err(e), Some(Ok(_))) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                    (Err(e), read) => *read = Some(Err(e)),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn select(&mut self, subject: Subject, title: String, body: &str, cx: &mut Context<Self>) {
        let Some(place) = self.place() else { return };
        let forges = self.service.forges.clone();
        let detail = cx.new(|cx| Detail::new(forges, place, subject, title, body, cx));
        self.detail = Some((subject, detail));
        cx.notify();
    }

    fn open_accounts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let host = self.project().map(|p| (p.place.kind, p.place.host.clone()));
        let forges = self.service.forges.clone();
        let dialog = cx.new(|cx| AccountsDialog::new(forges, host, window, cx));
        let closed = cx.subscribe(&dialog, |this: &mut Self, _, closed: &AccountsClosed, cx| {
            this.accounts = None;
            if closed.0 {
                this.load(true, cx);
            }
            cx.notify();
        });
        self.accounts = Some((dialog, closed));
        cx.notify();
    }
}

/// A line of a list.
struct Line {
    subject: Option<Subject>,
    number: String,
    state: (Tone, Msg),
    title: String,
    under: String,
    labels: Vec<String>,
    comments: u64,
    at: i64,
}

impl ForgesView {
    fn line(&self, line: Line, body: &str, place: &Place, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let p = theme.palette;
        let shown = self.detail.as_ref().map(|(s, _)| *s);
        let selected = line.subject.is_some() && line.subject == shown;
        let (tone, label) = line.state;
        let name = format!("{} {} {}", line.number, line.title, t(&label, cx));
        let small = |text: String| {
            div()
                .flex_none()
                .text_size(text_px(text::XS.size))
                .text_color(p.text_faint)
                .child(text)
        };
        let (title, body) = (line.title.clone(), body.to_string());
        let run = place.run_url(line.number.trim_start_matches('#').parse().unwrap_or(0));
        div()
            .id(SharedString::from(format!("forge-{}", line.number)))
            .accessible(Role::ListItem, name)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(8.0))
            .cursor_pointer()
            .border_b_1()
            .border_color(p.border)
            .hover(move |s| s.bg(p.surface_hover))
            .when(selected, |d| d.bg(p.surface_hover))
            .on_click(cx.listener(move |this, _, _, cx| match line.subject {
                Some(subject) => this.select(subject, title.clone(), &body, cx),
                None => cx.open_url(&run),
            }))
            .child(
                div()
                    .w(px(90.0))
                    .flex_none()
                    .flex()
                    .child(Badge::new(label).tone(tone)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .min_w_0()
                            .child(div().truncate().child(line.title))
                            .children(
                                line.labels
                                    .into_iter()
                                    .take(3)
                                    .map(|l| div().flex_none().child(Badge::new(Text::data(l)))),
                            ),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(text_px(text::XS.size))
                            .text_color(p.text_muted)
                            .child(line.under),
                    ),
            )
            .children(
                (line.comments > 0)
                    .then(|| small(t(&msg!("forges-comments", count = line.comments), cx).to_string())),
            )
            .child(small(ago(line.at, cx)))
            .into_any_element()
    }

    fn lines(&self, read: &Read, place: &Place, theme: &Theme, cx: &Context<Self>) -> Vec<AnyElement> {
        match &read.list {
            List::Changes(list) => list
                .iter()
                .map(|c| {
                    let subject = Subject::Change(c.number);
                    let number = number(place.kind, subject);
                    let line = Line {
                        subject: Some(subject),
                        under: format!("{number} · {} · {} → {}", c.author, c.source, c.target),
                        number,
                        state: stage(c.stage, c.draft),
                        title: c.title.clone(),
                        labels: Vec::new(),
                        comments: c.comments,
                        at: c.updated,
                    };
                    self.line(line, &c.body, place, theme, cx)
                })
                .collect(),
            List::Issues(list) => list
                .iter()
                .map(|i| {
                    let subject = Subject::Issue(i.number);
                    let number = number(place.kind, subject);
                    let line = Line {
                        subject: Some(subject),
                        under: format!("{number} · {}", i.author),
                        number,
                        state: stage(i.stage, false),
                        title: i.title.clone(),
                        labels: i.labels.clone(),
                        comments: i.comments,
                        at: i.updated,
                    };
                    self.line(line, &i.body, place, theme, cx)
                })
                .collect(),
            List::Runs(list) => list
                .iter()
                .map(|r| {
                    let line = Line {
                        subject: None,
                        number: format!("#{}", r.number),
                        state: run_state(r.state),
                        title: if r.branch.is_empty() {
                            format!("#{}", r.number)
                        } else {
                            r.branch.clone()
                        },
                        under: format!("#{} · {}", r.number, r.commit),
                        labels: Vec::new(),
                        comments: 0,
                        at: r.created,
                    };
                    self.line(line, "", place, theme, cx)
                })
                .collect(),
        }
    }

    fn list(&self, read: &Read, place: &Place, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let rows = self.lines(read, place, theme, cx);
        if rows.is_empty() {
            let none = match self.part {
                Part::Changes => msg!("forges-noChange"),
                Part::Issues => msg!("forges-noIssue"),
                Part::Runs => msg!("forges-noRun"),
            };
            return div()
                .flex_1()
                .flex()
                .child(EmptyState::new(Page::Forges.icon(), none))
                .into_any_element();
        }
        div()
            .id("forges-list")
            .accessible(Role::List, t(&Self::part_name(self.part, place.kind), cx))
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .text_size(text_px(text::SM.size))
            .children(rows)
            .children(read.more.then(|| {
                div().flex_none().flex().justify_center().p(px(12.0)).child(
                    Button::new("forges-more", msg!("forges-more"))
                        .size(ButtonSize::Sm)
                        .loading(self.reading)
                        .on_click(cx.listener(|this, _, _, cx| this.read_list(true, cx))),
                )
            }))
            .scrollbar()
            .into_any_element()
    }

    /// The name of a part: each forge has its own for the changes.
    fn part_name(part: Part, kind: Kind) -> Msg {
        match (part, kind) {
            (Part::Changes, Kind::GitLab) => msg!("forges-mergeRequests"),
            (Part::Changes, Kind::Bitbucket) => msg!("forges-pullRequests"),
            (Part::Issues, _) => msg!("forges-issues"),
            (Part::Runs, _) => msg!("forges-pipelines"),
        }
    }

    fn accounts_button(id: &'static str, cx: &Context<Self>) -> Button {
        Button::new(id, msg!("forges-accounts"))
            .icon(IconName::KeyRound)
            .on_click(cx.listener(|this, _, window, cx| this.open_accounts(window, cx)))
    }

    fn failure(e: &AppError, cx: &Context<Self>) -> AnyElement {
        let again = Button::new("forges-again", msg!("forges-again"))
            .icon(IconName::RefreshCw)
            .on_click(cx.listener(|this, _, _, cx| {
                if this.chosen.is_some() {
                    this.open(this.chosen, cx);
                } else {
                    this.load(true, cx);
                }
            }));
        let buttons = div()
            .flex()
            .gap(px(8.0))
            .child(again)
            .child(Self::accounts_button("forges-accounts-again", cx).variant(ButtonVariant::Secondary));
        div()
            .flex_1()
            .flex()
            .child(EmptyState::new(Page::Forges.icon(), Msg::error(e)).action(buttons))
            .into_any_element()
    }

    fn bar(&self, place: &Place, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let url = place.url();
        let about = self.repository.as_ref().map_or_default(|r| r.description.clone());
        let private = self.repository.as_ref().is_some_and(|r| r.private);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(8.0))
            .child(div().w(px(360.0)).flex_none().child(self.chooser.clone()))
            .children(private.then(|| Badge::new(msg!("forges-private"))))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(text_px(text::SM.size))
                    .text_color(theme.palette.text_muted)
                    .child(about),
            )
            .children((self.part != Part::Runs).then(|| {
                Checkbox::new("forges-all", msg!("forges-all"), self.all).on_change(move |on, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.all = on;
                        this.detail = None;
                        this.read_list(false, cx);
                    });
                })
            }))
            .child(
                Button::new("forges-refresh", msg!("forges-refresh"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .icon(IconName::RefreshCw)
                    .loading(self.reading)
                    .on_click(cx.listener(|this, _, _, cx| this.read_list(false, cx))),
            )
            .child(
                Button::new("forges-open", msg!("forges-open", name = place.kind.name()))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .icon(IconName::ExternalLink)
                    .on_click(move |_, _, cx| cx.open_url(&url)),
            )
            .into_any_element()
    }

    fn content(&self, place: &Place, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let parts: Vec<Part> = [Part::Changes, Part::Issues, Part::Runs]
            .into_iter()
            .filter(|p| *p != Part::Issues || place.kind == Kind::GitLab)
            .collect();
        let items = parts
            .iter()
            .map(|p| TabItem::new(p.id(), Self::part_name(*p, place.kind)))
            .collect();
        let tabs = Tabs::new("forges-parts", msg!("forges-parts"), items, self.part.id()).on_select(
            move |value, _, cx| {
                let Some(part) = parts.iter().copied().find(|p| p.id() == value.as_ref()) else {
                    return;
                };
                let _ = this.update(cx, |this, cx| {
                    this.part = part;
                    this.detail = None;
                    this.read_list(false, cx);
                });
            },
        );
        let list = match &self.read {
            Some(Ok(read)) => self.list(read, place, theme, cx),
            Some(Err(e)) => Self::failure(e, cx),
            None => div()
                .flex_1()
                .p(px(16.0))
                .child(Spinner::new())
                .into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(self.bar(place, theme, cx))
            .child(div().flex_none().child(tabs))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .children(self.detail.as_ref().map(|(_, d)| {
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .border_l_1()
                            .border_color(theme.palette.border)
                            .child(d.clone())
                    })),
            )
            .into_any_element()
    }
}

impl Render for ForgesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let body = match (&self.projects, self.place()) {
            (None, _) => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            (Some(Err(e)), _) => Self::failure(e, cx),
            (Some(Ok(_)), None) => div()
                .flex_1()
                .flex()
                .child(
                    EmptyState::new(Page::Forges.icon(), msg!("forges-none"))
                        .description(msg!("forges-noneHint"))
                        .action(Self::accounts_button("forges-accounts-none", cx)),
                )
                .into_any_element(),
            (Some(Ok(_)), Some(place)) => self.content(&place, &theme, cx),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                ViewHeader::new(Page::Forges.icon(), Page::Forges.label())
                    .description(msg!("forges-about"))
                    .action(
                        Self::accounts_button("forges-accounts", cx)
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Secondary),
                    ),
            )
            .child(body)
            .children(self.accounts.as_ref().map(|(d, _)| d.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_forge_writes_its_numbers() {
        assert_eq!(number(Kind::GitLab, Subject::Change(4)), "!4");
        assert_eq!(number(Kind::GitLab, Subject::Issue(4)), "#4");
        assert_eq!(number(Kind::Bitbucket, Subject::Change(4)), "#4");
    }
}
