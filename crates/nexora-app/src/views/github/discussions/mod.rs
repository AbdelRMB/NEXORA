//! The discussions of the current repository: the list by category on the
//! left; on the right, the one chosen or a new one being written.

mod view;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_github::{ACCOUNT_CHANGED, Discussion, Discussions};
use nexora_i18n::{Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tone};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

pub use self::view::{DiscussionChanged, DiscussionView};
use super::conversation::Loading;
use crate::github::GitHubService;

/// The value of "every category".
const EVERY: &str = "";

/// A discussion was chosen in the list.
#[derive(Clone, Copy, Debug)]
pub struct DiscussionSelected(pub u64);

/// A new discussion is asked for, in a repository with these categories.
#[derive(Clone, Debug)]
pub struct NewDiscussionRequested(pub Discussions);

/// The list of discussions.
pub struct DiscussionList {
    github: GitHubService,
    project: String,
    found: Loading<Discussions>,
    category: String,
    categories: Entity<Select>,
    selected: Option<u64>,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    _changed: Subscription,
}

impl std::fmt::Debug for DiscussionList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DiscussionList")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<DiscussionSelected> for DiscussionList {}
impl EventEmitter<NewDiscussionRequested> for DiscussionList {}

impl DiscussionList {
    /// The discussions of `project`, read when first shown.
    pub fn new(github: GitHubService, project: String, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            this.found = Loading::Idle;
            this.selected = None;
            this.reading += 1;
            cx.notify();
        });
        let categories = cx.new(|cx| {
            Select::new(
                "github-discussions-category",
                msg!("github-discussions-category"),
                vec![SelectOption::new(EVERY, msg!("github-discussions-every"))],
                Some(EVERY.into()),
                cx,
            )
        });
        let changed = cx.subscribe(&categories, |this: &mut Self, _, e: &SelectChanged, cx| {
            this.category = e.0.to_string();
            this.found = Loading::Idle;
            cx.notify();
        });
        Self {
            github,
            project,
            found: Loading::Idle,
            category: EVERY.into(),
            categories,
            selected: None,
            reading: 0,
            _changed: changed,
        }
    }

    /// Reads the discussions again.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.found, Loading::Ready(_)) {
            self.found = Loading::Busy;
        }
        self.reading += 1;
        let (reading, github) = (self.reading, self.github.clone());
        let (project, category) = (self.project.clone(), self.category.clone());
        crate::views::instant::github(
            self,
            &github,
            !matches!(self.found, Loading::Ready(_)),
            cx,
            move |github| {
                let category = (!category.is_empty()).then_some(category.as_str());
                github.discussions(&project, category)
            },
            move |this, result, cx| {
                if this.reading != reading {
                    return;
                }
                this.found = match result {
                    Ok(found) => {
                        this.offer(&found, cx);
                        Loading::Ready(found)
                    }
                    Err(e) => Loading::Failed(e),
                };
                cx.notify();
            },
        );
        cx.notify();
    }

    fn offer(&self, found: &Discussions, cx: &mut Context<Self>) {
        let every = SelectOption::new(EVERY, msg!("github-discussions-every"));
        let categories = found.categories.iter();
        let options = std::iter::once(every)
            .chain(categories.map(|c| SelectOption::new(c.id.clone(), Text::data(c.name.clone()))))
            .collect();
        let chosen = self.category.clone();
        self.categories.update(cx, |s, cx| {
            s.set_options(options, cx);
            s.set_value(Some(chosen.into()), cx);
        });
    }

    /// The discussion `number`, shown, was created or changed.
    pub fn changed(&mut self, number: u64, cx: &mut Context<Self>) {
        self.selected = Some(number);
        self.load(cx);
    }

    fn row(&self, i: usize, d: &Discussion, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let number = d.number;
        let picked = self.selected == Some(number);
        div()
            .id(("github-discussion", i))
            .accessible(Role::ListItem, d.title.clone())
            .aria_selected(picked)
            .tab_index(0)
            .focus_visible(|s| s.bg(p.surface_hover))
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(4.0))
            .px(px(12.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(p.border)
            .cursor_pointer()
            .when(picked, |s| s.bg(p.surface_hover))
            .hover(|s| s.bg(p.surface_hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected = Some(number);
                cx.emit(DiscussionSelected(number));
                cx.notify();
            }))
            .child(div().font_weight(FontWeight::MEDIUM).child(d.title.clone()))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_muted)
                    .child(Badge::new(Text::data(d.category.name.clone())))
                    .when(d.answered, |s| {
                        s.child(Badge::new(msg!("github-discussions-answered")).tone(Tone::Success))
                    })
                    .child(format!("#{number}"))
                    .child(d.author.clone())
                    .child(RelativeTime::new(("github-discussion-at", i), d.at))
                    .child(t(&msg!("github-discussions-comments", count = d.comments), cx)),
            )
            .into_any_element()
    }

    fn body(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let empty = |why| {
            div()
                .p(px(16.0))
                .child(EmptyState::new(IconName::MessageSquare, why))
                .into_any_element()
        };
        match &self.found {
            Loading::Idle | Loading::Busy => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loading::Failed(e) => ErrorState::new("github-discussions-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.load(cx)))
                .into_any_element(),
            Loading::Ready(found) if !found.enabled => empty(msg!("github-discussions-off")),
            Loading::Ready(found) if found.list.is_empty() => empty(msg!("github-discussions-none")),
            Loading::Ready(found) => {
                let list = found.list.iter().enumerate();
                let rows: Vec<AnyElement> = list.map(|(i, d)| self.row(i, d, theme, cx)).collect();
                div()
                    .id("github-discussions-list")
                    .accessible(Role::List, t(&msg!("git-desktop-discussions"), cx))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows)
                    .scrollbar()
                    .into_any_element()
            }
        }
    }
}

impl Render for DiscussionList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if matches!(self.found, Loading::Idle) {
            self.load(cx);
        }
        let theme = cx.global::<Theme>().clone();
        let enabled = matches!(&self.found, Loading::Ready(f) if f.enabled);
        let body = self.body(&theme, cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.0))
                    .p(px(8.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .child(div().flex_1().min_w_0().child(self.categories.clone()))
                    .child(
                        Button::new("github-discussions-new", msg!("github-discussions-new"))
                            .icon(IconName::Plus)
                            .size(ButtonSize::Sm)
                            .disabled(!enabled)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Loading::Ready(found) = &this.found {
                                    let found = found.clone();
                                    cx.emit(NewDiscussionRequested(found));
                                }
                            })),
                    )
                    .child(
                        IconButton::new(
                            "github-discussions-refresh",
                            IconName::RefreshCw,
                            msg!("github-pulls-refresh"),
                        )
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, _, cx| this.load(cx))),
                    ),
            )
            .child(body)
    }
}
