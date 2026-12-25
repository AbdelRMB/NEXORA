//! GitHub beyond this computer: its search, the organizations of the
//! account and its repositories not cloned yet on the left; a repository,
//! a file, a conversation or someone on the right, one leading to another.

mod detail;

use std::collections::HashMap;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::{AppError, ErrorCode};
use nexora_github::{ACCOUNT_CHANGED, CodeHit, Hit, Hits, Membership, Repository, SearchKind, Subjects};
use nexora_i18n::{Msg, format, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{language, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::code::CodeBlock;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tone};
use nexora_widgets::input::{SearchInput, TextField};
use nexora_widgets::markdown::Markdown;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use super::conversation::{Loading, markdown};
use super::notifications::OpenSubject;
use super::repositories::OpenHere;
use super::stars::CloneUrl;
use crate::github::{ExploreHome, GitHubService, OrgChange, PersonPage, RemoteRepository, RemoteSubject};

/// Width of the list.
const LIST_WIDTH: f32 = 420.0;
/// Lines shown of a file at most: GitHub shows the rest.
const MAX_LINES: usize = 1_000;
/// Places remembered to come back to.
const MAX_TRAIL: usize = 50;

/// What the right side shows.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Place {
    /// A repository, `owner/name`.
    Repository(String),
    /// A file.
    File(CodeHit),
    /// An issue or a pull request of a repository.
    Subject(String, u64),
    /// Someone, or an organization.
    Person(String),
}

/// The same, once read.
enum Detail {
    Repository(Box<RemoteRepository>, Option<Entity<Markdown>>),
    /// The file, its text if it is some, and lines or bytes missing.
    File(CodeHit, Option<Entity<CodeBlock>>, bool),
    /// The conversation, its texts in the same order.
    Subject(String, Box<RemoteSubject>, Vec<Option<Entity<Markdown>>>),
    Person(Box<PersonPage>),
}

/// What is read in the background.
enum Read {
    Repository(Box<RemoteRepository>),
    File(CodeHit, Option<String>, bool),
    Subject(String, Box<RemoteSubject>),
    Person(Box<PersonPage>),
}

fn read(github: &GitHubService, place: Place) -> Result<Read, AppError> {
    Ok(match place {
        Place::Repository(name) => Read::Repository(Box::new(github.remote_repository(&name)?)),
        Place::File(file) => {
            let (text, partial) = github.remote_file(&file)?;
            Read::File(file, text, partial)
        }
        Place::Subject(repo, number) => {
            let subject = github.remote_subject(&repo, number)?;
            Read::Subject(repo, Box::new(subject))
        }
        Place::Person(login) => Read::Person(Box::new(github.person_page(&login)?)),
    })
}

/// A search answered, and the projects of this computer by repository.
type Answer = (Hits, HashMap<String, String>);

/// The page.
pub struct ExploreView {
    github: GitHubService,
    kind: SearchKind,
    search: Entity<SearchInput>,
    /// What was searched; empty: the home is shown.
    words: String,
    home: Loading<ExploreHome>,
    answer: Loading<Answer>,
    /// The places opened, the current one last.
    trail: Vec<Place>,
    detail: Loading<Detail>,
    /// Raised by each read: an older one that ends later is ignored.
    list_reading: u64,
    detail_reading: u64,
    /// Someone to invite to an organization.
    invite: Entity<TextField>,
    invite_admin: bool,
    confirm: Option<(Entity<ConfirmDialog>, Subscription)>,
    busy: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for ExploreView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExploreView").finish_non_exhaustive()
    }
}

impl EventEmitter<CloneUrl> for ExploreView {}
impl EventEmitter<OpenHere> for ExploreView {}
impl EventEmitter<OpenSubject> for ExploreView {}

/// A count, in the language of the interface.
#[allow(clippy::cast_precision_loss, reason = "a count shown")]
fn count(n: i64, cx: &gpui::App) -> String {
    format::number(n as f64, language(cx))
}

fn kind_label(kind: SearchKind) -> Msg {
    match kind {
        SearchKind::Repositories => msg!("github-page-repositories"),
        SearchKind::Code => msg!("github-explore-code"),
        SearchKind::Issues => msg!("github-explore-issues"),
        SearchKind::Pulls => msg!("github-explore-pulls"),
        SearchKind::People => msg!("github-explore-people"),
    }
}

impl ExploreView {
    /// The view, read when first shown.
    pub fn new(github: GitHubService, window: &mut Window, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            // Nothing of the previous account stays on screen.
            this.home = Loading::Idle;
            this.answer = Loading::Idle;
            this.words.clear();
            this.trail.clear();
            this.detail = Loading::Idle;
            this.confirm = None;
            this.list_reading += 1;
            this.detail_reading += 1;
            cx.notify();
        });
        let search = cx.new(|cx| {
            SearchInput::new(
                msg!("github-explore-search"),
                msg!("github-explore-searchHint"),
                window,
                cx,
            )
        });
        let invite = cx.new(|cx| {
            TextField::new(
                msg!("github-org-invitee"),
                msg!("github-org-inviteeHint"),
                window,
                cx,
            )
        });
        let subscriptions = vec![
            // The searches are few a minute: one is sent on Enter, not
            // while typing.
            cx.subscribe(&search, |this: &mut Self, _, e: &Submitted, cx| {
                this.words = e.0.trim().to_string();
                this.run(cx);
            }),
            cx.subscribe(&search, |this: &mut Self, _, e: &Changed, cx| {
                if e.0.trim().is_empty() && !this.words.is_empty() {
                    this.words.clear();
                    this.answer = Loading::Idle;
                    this.list_reading += 1;
                    cx.notify();
                }
            }),
            cx.subscribe(&invite, |_: &mut Self, _, _: &Changed, cx| cx.notify()),
        ];
        Self {
            github,
            kind: SearchKind::default(),
            search,
            words: String::new(),
            home: Loading::Idle,
            answer: Loading::Idle,
            trail: Vec::new(),
            detail: Loading::Idle,
            list_reading: 0,
            detail_reading: 0,
            invite,
            invite_admin: false,
            confirm: None,
            busy: false,
            _subscriptions: subscriptions,
        }
    }

    fn load_home(&mut self, force: bool, cx: &mut Context<Self>) {
        self.home = Loading::Busy;
        self.list_reading += 1;
        let (reading, github) = (self.list_reading, self.github.clone());
        let task = cx.background_spawn(async move { github.explore_home(force) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.home = match result {
                    // Asked by the account before, or a search came.
                    _ if this.list_reading != reading => Loading::Idle,
                    Ok(home) => Loading::Ready(home),
                    Err(e) => Loading::Failed(e),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn run(&mut self, cx: &mut Context<Self>) {
        self.list_reading += 1;
        if self.words.is_empty() {
            self.answer = Loading::Idle;
            cx.notify();
            return;
        }
        self.answer = Loading::Busy;
        let (reading, github) = (self.list_reading, self.github.clone());
        let (kind, words) = (self.kind, self.words.clone());
        let task = cx.background_spawn(async move { github.explore(kind, &words) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.list_reading == reading {
                    this.answer = match result {
                        Ok(answer) => Loading::Ready(answer),
                        Err(e) => Loading::Failed(e),
                    };
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn open(&mut self, place: Place, cx: &mut Context<Self>) {
        if self.trail.last() != Some(&place) {
            self.trail.push(place);
            if self.trail.len() > MAX_TRAIL {
                self.trail.remove(0);
            }
        }
        self.load_detail(cx);
    }

    /// Shows an issue or a pull request of any repository.
    pub fn open_subject(&mut self, repository: String, number: u64, cx: &mut Context<Self>) {
        self.open(Place::Subject(repository, number), cx);
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        self.trail.pop();
        self.load_detail(cx);
    }

    fn load_detail(&mut self, cx: &mut Context<Self>) {
        self.detail_reading += 1;
        self.confirm = None;
        let Some(place) = self.trail.last().cloned() else {
            self.detail = Loading::Idle;
            cx.notify();
            return;
        };
        self.detail = Loading::Busy;
        let (reading, github) = (self.detail_reading, self.github.clone());
        let task = cx.background_spawn(async move { read(&github, place) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.detail_reading != reading {
                    return;
                }
                this.detail = match result {
                    Ok(read) => Loading::Ready(Self::arrange(read, cx)),
                    Err(e) => Loading::Failed(e),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Prepares what was read to be drawn.
    fn arrange(read: Read, cx: &mut Context<Self>) -> Detail {
        match read {
            Read::Repository(page) => {
                let readme = page.readme.as_ref().and_then(|r| markdown(&r.text, cx));
                Detail::Repository(page, readme)
            }
            Read::File(file, text, partial) => {
                let long = text.as_ref().is_some_and(|t| t.lines().count() > MAX_LINES);
                let code = text.map(|t| {
                    let shown = if long {
                        t.lines().take(MAX_LINES).collect::<Vec<_>>().join("\n")
                    } else {
                        t
                    };
                    let end = file.path.rsplit_once('.').map_or("", |(_, end)| end);
                    let language = end.to_string();
                    cx.new(|cx| CodeBlock::new(shown, language, cx))
                });
                Detail::File(file, code, partial || long)
            }
            Read::Subject(repo, subject) => {
                let first = subject.issue.body.clone().unwrap_or_default();
                let texts = std::iter::once(first)
                    .chain(subject.comments.iter().map(|c| c.body.clone()))
                    .collect::<Vec<_>>();
                let texts = texts.iter().map(|text| markdown(text, cx)).collect();
                Detail::Subject(repo, subject, texts)
            }
            Read::Person(page) => Detail::Person(page),
        }
    }

    /// Sends a change in the background, says `done`, then does `after`.
    fn send<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&GitHubService) -> Result<T, AppError> + Send + 'static,
        done: Option<Msg>,
        after: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        let github = self.github.clone();
        let task = cx.background_spawn(async move { work(&github) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(value) => {
                        if let Some(done) = done {
                            Toasts::success(done, ToastOptions::default(), cx);
                        }
                        after(this, value, cx);
                    }
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Changes an organization, then reads again what shows it.
    fn change_org(&mut self, org: String, change: OrgChange, done: Msg, cx: &mut Context<Self>) {
        let joined = change == OrgChange::Join;
        self.send(
            move |github| github.change_org(&org, &change),
            Some(done),
            move |this, (), cx| {
                if joined {
                    this.home = Loading::Idle;
                }
                if matches!(this.trail.last(), Some(Place::Person(_))) {
                    this.load_detail(cx);
                }
            },
            cx,
        );
    }

    /// Asks before changing an organization.
    fn ask_org(
        &mut self,
        spec: Confirmation,
        org: String,
        change: OrgChange,
        done: Msg,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let confirm = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let mut change = Some((org, change, done));
        let answered = cx.subscribe(
            &confirm,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed
                    && let Some((org, change, done)) = change.take()
                {
                    this.change_org(org, change, done, cx);
                }
                cx.notify();
            },
        );
        self.confirm = Some((confirm, answered));
        cx.notify();
    }

    /// A line that leads somewhere.
    fn line(
        &self,
        id: impl Into<gpui::ElementId>,
        (icon, name): (IconName, &str),
        about: Vec<AnyElement>,
        place: Place,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let p = theme.palette;
        let picked = self.trail.last() == Some(&place);
        div()
            .id(id)
            .accessible(Role::ListItem, name.to_string())
            .aria_selected(picked)
            .tab_index(0)
            .focus_visible(|s| s.bg(p.surface_hover))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.0))
            .px(px(12.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(p.border)
            .cursor_pointer()
            .when(picked, |d| d.bg(p.surface_hover))
            .hover(|s| s.bg(p.surface_hover))
            .on_click(cx.listener(move |this, _, _, cx| this.open(place.clone(), cx)))
            .child(Icon::new(icon).size(IconSize::Sm).color(p.text_muted))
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
                            .font_weight(FontWeight::MEDIUM)
                            .child(name.to_string()),
                    )
                    .when(!about.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(text_px(text::XS.size))
                                .text_color(p.text_muted)
                                .children(about),
                        )
                    }),
            )
    }

    fn repository(
        &self,
        id: (&'static str, usize),
        r: &Repository,
        here: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut about: Vec<AnyElement> = Vec::new();
        if r.private {
            about.push(Badge::new(msg!("github-visibility-private")).into_any_element());
        }
        if r.archived {
            let badge = Badge::new(msg!("github-code-archived")).tone(Tone::Warning);
            about.push(badge.into_any_element());
        }
        if here {
            let badge = Badge::new(msg!("github-explore-here")).tone(Tone::Success);
            about.push(badge.into_any_element());
        }
        if r.stars > 0 {
            about.push(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(3.0))
                    .child(
                        Icon::new(IconName::Star)
                            .size(IconSize::Xs)
                            .color(theme.palette.text_muted),
                    )
                    .child(count(r.stars, cx))
                    .into_any_element(),
            );
        }
        if let Some(d) = r.description.clone().filter(|d| !d.is_empty()) {
            about.push(div().min_w_0().truncate().child(d).into_any_element());
        }
        let place = Place::Repository(r.full_name.clone());
        self.line(id, (IconName::FolderGit2, &r.full_name), about, place, theme, cx)
            .into_any_element()
    }

    fn hit(
        &self,
        i: usize,
        hit: &Hit,
        here: &HashMap<String, String>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = ("github-explore-hit", i);
        let plain = |text: String| div().min_w_0().truncate().child(text).into_any_element();
        match hit {
            Hit::Repository(r) => {
                let here = here.contains_key(&r.full_name.to_lowercase());
                self.repository(id, r, here, theme, cx)
            }
            Hit::Code(c) => self
                .line(
                    id,
                    (IconName::FileCode2, &c.path),
                    vec![plain(c.repository.clone())],
                    Place::File(c.clone()),
                    theme,
                    cx,
                )
                .into_any_element(),
            Hit::Subject(s) => {
                let repo = s.repository().to_string();
                let icon = if self.kind == SearchKind::Pulls {
                    IconName::GitPullRequest
                } else {
                    IconName::CircleDot
                };
                let about = format!("{repo} #{} · {}", s.number, s.user.login);
                let project = here.get(&repo.to_lowercase()).cloned();
                let state = if s.state == "closed" {
                    Badge::new(msg!("github-explore-closed"))
                } else {
                    Badge::new(msg!("github-explore-open")).tone(Tone::Success)
                };
                let place = Place::Subject(repo, s.number);
                let line = self.line(
                    id,
                    (icon, &s.title),
                    vec![state.into_any_element(), plain(about)],
                    place,
                    theme,
                    cx,
                );
                // One on this computer opens where it can be answered.
                let subject = if self.kind == SearchKind::Pulls {
                    Subjects::Pull(s.number)
                } else {
                    Subjects::Issue(s.number)
                };
                line.when_some(project, |d, project| {
                    d.child(
                        IconButton::new(
                            ("github-explore-here", i),
                            IconName::ArrowRight,
                            msg!("github-explore-openHere"),
                        )
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.stop_propagation();
                            cx.emit(OpenSubject(project.clone(), subject.clone()));
                        })),
                    )
                })
                .into_any_element()
            }
            Hit::Person(who) => {
                let (icon, what) = if who.organization {
                    (IconName::Blocks, msg!("github-explore-organization"))
                } else {
                    (IconName::Smile, msg!("github-explore-person"))
                };
                let what = plain(t(&what, cx).to_string());
                let place = Place::Person(who.login.clone());
                self.line(id, (icon, &who.login), vec![what], place, theme, cx)
                    .into_any_element()
            }
        }
    }

    fn organization(&self, i: usize, m: &Membership, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let mut about = Vec::new();
        if m.pending {
            let badge = Badge::new(msg!("github-org-invited")).tone(Tone::Warning);
            about.push(badge.into_any_element());
        } else if m.admin {
            about.push(Badge::new(msg!("github-org-admin")).into_any_element());
        }
        if !m.description.is_empty() {
            let words = m.description.clone();
            about.push(div().min_w_0().truncate().child(words).into_any_element());
        }
        let place = Place::Person(m.login.clone());
        let org = m.login.clone();
        self.line(
            ("github-explore-org", i),
            (IconName::Blocks, &m.login),
            about,
            place,
            theme,
            cx,
        )
        .when(m.pending, |d| {
            d.child(
                Button::new(("github-org-join", i), msg!("github-org-join"))
                    .size(ButtonSize::Sm)
                    .disabled(self.busy)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        let done = msg!("github-org-joined", name = org.clone());
                        this.change_org(org.clone(), OrgChange::Join, done, cx);
                    })),
            )
        })
        .into_any_element()
    }

    fn list(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let heading = |label: &Msg, cx: &gpui::App| {
            div()
                .px(px(12.0))
                .pt(px(12.0))
                .pb(px(6.0))
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.text_muted)
                .child(t(label, cx))
                .into_any_element()
        };
        let wait = || div().p(px(16.0)).child(Spinner::new()).into_any_element();
        let mut lines: Vec<AnyElement> = Vec::new();
        if self.words.is_empty() {
            let home = match &self.home {
                Loading::Idle | Loading::Busy => return wait(),
                Loading::Failed(e) => {
                    return ErrorState::new("github-explore-error", e)
                        .on_retry(cx.listener(|this, _, _, cx| this.load_home(true, cx)))
                        .into_any_element();
                }
                Loading::Ready(home) => home,
            };
            if !home.organizations.is_empty() {
                lines.push(heading(&msg!("github-explore-organizations"), cx));
                let orgs = home.organizations.iter().enumerate();
                lines.extend(orgs.map(|(i, m)| self.organization(i, m, theme, cx)));
            }
            lines.push(heading(&msg!("github-explore-away"), cx));
            if home.away.is_empty() {
                lines.push(
                    div()
                        .px(px(12.0))
                        .text_size(text_px(text::SM.size))
                        .text_color(theme.palette.text_faint)
                        .child(t(&msg!("github-explore-noneAway"), cx))
                        .into_any_element(),
                );
            }
            let away = home.away.iter().enumerate();
            lines.extend(away.map(|(i, r)| self.repository(("github-explore-away", i), r, false, theme, cx)));
        } else {
            let (hits, here) = match &self.answer {
                Loading::Idle | Loading::Busy => return wait(),
                Loading::Failed(e) => {
                    return ErrorState::new("github-explore-error", e)
                        .on_retry(cx.listener(|this, _, _, cx| this.run(cx)))
                        .into_any_element();
                }
                Loading::Ready(answer) => answer,
            };
            if hits.items.is_empty() {
                return div()
                    .p(px(16.0))
                    .child(EmptyState::new(IconName::SearchX, msg!("github-explore-none")))
                    .into_any_element();
            }
            let total = i64::try_from(hits.total).unwrap_or(i64::MAX);
            lines.push(heading(
                &msg!("github-explore-total", count = count(total, cx)),
                cx,
            ));
            let items = hits.items.iter().enumerate();
            lines.extend(items.map(|(i, h)| self.hit(i, h, here, theme, cx)));
        }
        div()
            // Each list is read from its start.
            .id(SharedString::from(format!(
                "github-explore-{}-{}",
                self.kind.as_str(),
                self.words
            )))
            .accessible(Role::List, t(&msg!("github-page-explore"), cx))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(lines)
            .scrollbar()
            .into_any_element()
    }

    fn side(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let p = theme.palette;
        let this = cx.entity().downgrade();
        let kinds = SegmentedControl::new(
            "github-explore-kind",
            msg!("github-explore-kind"),
            SearchKind::ALL
                .map(|k| Choice::new(k.as_str(), kind_label(k)))
                .to_vec(),
            self.kind.as_str(),
        )
        .fill()
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.kind = SearchKind::parse(value.as_ref()).unwrap_or_default();
                // What is typed is searched, even without Enter.
                this.words = this.search.read(cx).text(cx).trim().to_string();
                this.run(cx);
            });
        });
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(LIST_WIDTH))
            .min_h_0()
            .border_r_1()
            .border_color(p.border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap(px(6.0))
                    .p(px(8.0))
                    .border_b_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(div().flex_1().child(self.search.clone()))
                            .child(
                                IconButton::new(
                                    "github-explore-refresh",
                                    IconName::RefreshCw,
                                    msg!("github-pulls-refresh"),
                                )
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.words.is_empty() {
                                        this.load_home(true, cx);
                                    } else {
                                        this.run(cx);
                                    }
                                })),
                            ),
                    )
                    .child(kinds),
            )
            .child(self.list(theme, cx))
    }
}

impl Render for ExploreView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.words.is_empty() && matches!(self.home, Loading::Idle) {
            self.load_home(false, cx);
        }
        let theme = cx.global::<Theme>().clone();
        let root = div().flex().size_full().min_h_0().min_w_0();
        if let Loading::Failed(e) = &self.home
            && e.code() == ErrorCode::GitHubNotConnected
        {
            return root.items_center().justify_center().child(
                EmptyState::new(IconName::Search, msg!("github-inbox-connect"))
                    .description(msg!("github-explore-connectHint")),
            );
        }
        root.child(self.side(&theme, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(self.main(&theme, cx)),
            )
            .children(self.confirm.as_ref().map(|(c, _)| c.clone()))
    }
}
