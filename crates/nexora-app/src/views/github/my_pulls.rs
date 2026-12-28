//! The pull requests of the account on every repository: to review, opened
//! by the account, assigned to it. One opens in NEXORA when its repository
//! is on this computer, on GitHub otherwise.

use gpui::{
    AnyElement, Context, EventEmitter, InteractiveElement, IntoElement, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};
use nexora_core::ErrorCode;
use nexora_github::{ACCOUNT_CHANGED, Concern, Subjects};
use nexora_i18n::{Msg, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tone};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use super::conversation::Loading;
use super::live::Live;
use super::notifications::OpenSubject;
use super::pulls::{status_label, status_look};
use crate::github::{GitHubService, MyPull};

/// Labels shown on a row.
const MAX_LABELS: usize = 3;

const fn key(concern: Concern) -> &'static str {
    match concern {
        Concern::Review => "review",
        Concern::Author => "author",
        Concern::Assigned => "assigned",
    }
}

fn label(concern: Concern) -> Msg {
    match concern {
        Concern::Review => msg!("github-mine-review"),
        Concern::Author => msg!("github-mine-author"),
        Concern::Assigned => msg!("github-mine-assigned"),
    }
}

/// The pull requests of the account.
pub struct MyPulls {
    github: GitHubService,
    pulls: Loading<Vec<MyPull>>,
    concern: Concern,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    next: Option<gpui::Task<()>>,
}

impl std::fmt::Debug for MyPulls {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MyPulls")
            .field("concern", &self.concern)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<OpenSubject> for MyPulls {}

impl Live for MyPulls {
    fn next(&mut self) -> &mut Option<gpui::Task<()>> {
        &mut self.next
    }

    fn reread(&mut self, cx: &mut Context<Self>) {
        self.load(true, cx);
    }
}

impl MyPulls {
    /// The view, read when first shown.
    pub fn new(github: GitHubService, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            // Nothing of the previous account stays on screen.
            this.pulls = Loading::Idle;
            this.reading += 1;
            cx.notify();
        });
        Self {
            github,
            pulls: Loading::Idle,
            concern: Concern::Review,
            reading: 0,
            next: None,
        }
    }

    /// Reads the list again (`force`: past the cache). What is shown stays
    /// until the answer.
    pub fn load(&mut self, force: bool, cx: &mut Context<Self>) {
        if !matches!(self.pulls, Loading::Ready(_)) {
            self.pulls = Loading::Busy;
        }
        self.reading += 1;
        let (reading, github) = (self.reading, self.github.clone());
        crate::views::instant::github(
            self,
            &github,
            !force && !matches!(self.pulls, Loading::Ready(_)),
            cx,
            move |github| github.my_pulls(force),
            move |this, result, cx| {
                if this.reading == reading {
                    this.pulls = match result {
                        Ok(list) => Loading::Ready(list),
                        Err(e) => Loading::Failed(e),
                    };
                    cx.notify();
                }
            },
        );
        cx.notify();
    }

    fn row(item: &MyPull, i: usize, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let pull = &item.pull;
        let status = pull.status();
        let (icon, color) = status_look(status, theme);
        let opened = item.clone();
        div()
            .id(("github-mine", i))
            .accessible(Role::Button, pull.title.clone())
            .tab_index(0)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.0))
            .px(px(16.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(p.border)
            .hover(|s| s.bg(p.surface_hover))
            .focus_visible(|s| s.bg(p.surface_hover))
            .cursor_pointer()
            .child(
                Icon::new(icon)
                    .size(IconSize::Sm)
                    .color(color)
                    .label(status_label(status)),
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
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().min_w_0().truncate().child(pull.title.clone()))
                            .children(pull.labels.iter().take(MAX_LABELS).map(|l| {
                                Badge::new(nexora_i18n::Text::data(l.name.clone())).tone(Tone::Neutral)
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .text_size(text_px(text::XS.size))
                            .text_color(p.text_muted)
                            .child(format!("{} #{}", pull.repository(), pull.number))
                            .child("·")
                            .child(pull.user.login.clone())
                            .child("·")
                            .child(RelativeTime::new(("github-mine-at", i), pull.updated_millis())),
                    ),
            )
            .when(pull.comments > 0, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(4.0))
                        .text_size(text_px(text::XS.size))
                        .text_color(p.text_muted)
                        .child(Icon::new(IconName::MessageSquare).size(IconSize::Xs))
                        .child(pull.comments.to_string()),
                )
            })
            .when(item.project.is_none(), |d| {
                d.child(
                    Icon::new(IconName::ExternalLink)
                        .size(IconSize::Xs)
                        .color(p.text_faint)
                        .label(msg!("github-inbox-outside")),
                )
            })
            .on_click(cx.listener(move |_, _, _, cx| match &opened.project {
                Some(project) => cx.emit(OpenSubject(project.clone(), Subjects::Pull(opened.pull.number))),
                None => super::external::open(&opened.pull.html_url, cx),
            }))
            .into_any_element()
    }

    fn body(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let centred = |state: EmptyState| {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .child(state)
                .into_any_element()
        };
        match &self.pulls {
            Loading::Idle | Loading::Busy => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loading::Failed(e) if e.code() == ErrorCode::GitHubNotConnected => centred(
                EmptyState::new(IconName::GitPullRequest, msg!("github-inbox-connect"))
                    .description(msg!("github-mine-connectHint")),
            ),
            Loading::Failed(e) => ErrorState::new("github-mine-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.load(true, cx)))
                .into_any_element(),
            Loading::Ready(list) => {
                let shown: Vec<&MyPull> = list
                    .iter()
                    .filter(|m| m.concerns.contains(&self.concern))
                    .collect();
                if shown.is_empty() {
                    let title = match self.concern {
                        Concern::Review => msg!("github-mine-noReview"),
                        Concern::Author => msg!("github-mine-noAuthor"),
                        Concern::Assigned => msg!("github-mine-noAssigned"),
                    };
                    return centred(EmptyState::new(IconName::GitPullRequest, title));
                }
                div()
                    .id("github-mine-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(
                        shown
                            .into_iter()
                            .enumerate()
                            .map(|(i, item)| Self::row(item, i, theme, cx))
                            .collect::<Vec<_>>(),
                    )
                    .scrollbar()
                    .into_any_element()
            }
        }
    }
}

impl Render for MyPulls {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if matches!(self.pulls, Loading::Idle) {
            self.load(false, cx);
        }
        self.keep_fresh(window, cx);
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        let count = match &self.pulls {
            Loading::Ready(list) => list.iter().filter(|m| m.concerns.contains(&self.concern)).count(),
            _ => 0,
        };
        let which = SegmentedControl::new(
            "github-mine-which",
            msg!("github-mine-which"),
            Concern::ALL
                .into_iter()
                .map(|c| Choice::new(key(c), label(c)))
                .collect(),
            key(self.concern),
        )
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                if let Some(concern) = Concern::ALL.into_iter().find(|c| key(*c) == value.as_ref()) {
                    this.concern = concern;
                    cx.notify();
                }
            });
        });
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(which)
            .child(div().flex_1())
            .when(count > 0, |d| {
                d.child(
                    div()
                        .text_size(text_px(text::SM.size))
                        .text_color(theme.palette.text_muted)
                        .child(t(&msg!("github-mine-count", count = count), cx)),
                )
            })
            .child(
                IconButton::new(
                    "github-mine-refresh",
                    IconName::RefreshCw,
                    msg!("github-pulls-refresh"),
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(|this, _, _, cx| this.load(true, cx))),
            );
        let body = self.body(&theme, cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(bar)
            .child(body)
    }
}
