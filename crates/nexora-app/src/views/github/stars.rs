//! The repositories the account starred: a filter, its lists of stars, and
//! for each repository its page, a clone, its lists and the star itself.

use gpui::{
    AnyElement, AppContext, ClickEvent, Context, Entity, EventEmitter, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::ErrorCode;
use nexora_github::{ACCOUNT_CHANGED, Starred, Stars};
use nexora_i18n::{Msg, Text, format, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{language, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tone};
use nexora_widgets::input::SearchInput;
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use super::conversation::Loading;
use crate::github::GitHubService;

/// Most repositories drawn: the filter finds the others.
const MAX_SHOWN: usize = 200;
/// The value of "every list".
const EVERY: &str = "";

/// A repository to clone: its URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloneUrl(pub String);

/// The starred repositories.
pub struct StarsView {
    github: GitHubService,
    stars: Loading<Stars>,
    search: Entity<SearchInput>,
    filter: String,
    which: Entity<Select>,
    list: String,
    /// The lists of a repository, and which one it is open for.
    lists: Entity<Menu>,
    listing: String,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for StarsView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StarsView").finish_non_exhaustive()
    }
}

impl EventEmitter<CloneUrl> for StarsView {}

impl StarsView {
    /// The view, read when first shown.
    pub fn new(github: GitHubService, window: &mut Window, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            // Nothing of the previous account stays on screen.
            this.stars = Loading::Idle;
            this.reading += 1;
            cx.notify();
        });
        let search = cx.new(|cx| {
            SearchInput::new(
                msg!("github-stars-filter"),
                msg!("github-stars-filter"),
                window,
                cx,
            )
        });
        let which = cx.new(|cx| {
            Select::new(
                "github-stars-lists",
                msg!("github-stars-lists"),
                vec![SelectOption::new(EVERY, msg!("github-stars-every"))],
                Some(EVERY.into()),
                cx,
            )
        });
        let lists = cx.new(|cx| Menu::new(msg!("github-stars-lists"), Vec::new(), cx));
        let subscriptions = vec![
            cx.subscribe(&search, |this: &mut Self, _, e: &Changed, cx| {
                this.filter = e.0.trim().to_lowercase();
                cx.notify();
            }),
            cx.subscribe(&which, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.list = e.0.to_string();
                cx.notify();
            }),
            cx.subscribe(&lists, |this: &mut Self, _, e: &MenuChosen, cx| {
                this.toggle_list(&e.0, cx);
            }),
        ];
        Self {
            github,
            stars: Loading::Idle,
            search,
            filter: String::new(),
            which,
            list: EVERY.into(),
            lists,
            listing: String::new(),
            reading: 0,
            _subscriptions: subscriptions,
        }
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.stars, Loading::Ready(_)) {
            self.stars = Loading::Busy;
        }
        self.reading += 1;
        let (reading, github) = (self.reading, self.github.clone());
        crate::views::instant::github(
            self,
            &github,
            !matches!(self.stars, Loading::Ready(_)),
            cx,
            GitHubService::stars,
            move |this, result, cx| {
                if this.reading != reading {
                    return;
                }
                this.stars = match result {
                    Ok(stars) => {
                        this.offer_lists(&stars, cx);
                        Loading::Ready(stars)
                    }
                    Err(e) => Loading::Failed(e),
                };
                cx.notify();
            },
        );
        cx.notify();
    }

    fn offer_lists(&mut self, stars: &Stars, cx: &mut Context<Self>) {
        let every = SelectOption::new(EVERY, msg!("github-stars-every"));
        let lists = stars.lists.iter();
        let options = std::iter::once(every)
            .chain(lists.map(|l| SelectOption::new(l.id.clone(), Text::data(l.name.clone()))))
            .collect();
        if !stars.lists.iter().any(|l| l.id == self.list) {
            self.list = EVERY.into();
        }
        let chosen = self.list.clone();
        self.which.update(cx, |w, cx| {
            w.set_options(options, cx);
            w.set_value(Some(chosen.into()), cx);
        });
    }

    fn find(&mut self, id: &str) -> Option<&mut Starred> {
        match &mut self.stars {
            Loading::Ready(stars) => stars.repositories.iter_mut().find(|r| r.id == id),
            _ => None,
        }
    }

    /// Takes a star back: the repository leaves the list once GitHub
    /// agreed.
    fn unstar(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        let github = self.github.clone();
        let sent = id.clone();
        let task = cx.background_spawn(async move { github.star(&sent, false) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        if let Loading::Ready(stars) = &mut this.stars {
                            stars.repositories.retain(|r| r.id != id);
                        }
                        Toasts::success(
                            msg!("github-stars-removed", name = name),
                            ToastOptions::default(),
                            cx,
                        );
                    }
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_lists(&mut self, id: &str, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Loading::Ready(stars) = &self.stars else {
            return;
        };
        let Some(repo) = stars.repositories.iter().find(|r| r.id == id) else {
            return;
        };
        let entries = stars
            .lists
            .iter()
            .map(|l| {
                let item = MenuItem::new(l.id.clone(), Text::data(l.name.clone()));
                MenuEntry::Item(if repo.lists.contains(&l.id) {
                    item.icon(IconName::Check)
                } else {
                    item
                })
            })
            .collect();
        self.listing = id.to_string();
        self.lists.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(event.position(), window, cx);
        });
    }

    fn toggle_list(&mut self, list: &str, cx: &mut Context<Self>) {
        let id = self.listing.clone();
        let Some(repo) = self.find(&id) else {
            return;
        };
        let was = repo.lists.clone();
        if was.iter().any(|l| l == list) {
            repo.lists.retain(|l| l != list);
        } else {
            repo.lists.push(list.to_string());
        }
        let now = repo.lists.clone();
        let github = self.github.clone();
        let sent = id.clone();
        let task = cx.background_spawn(async move { github.set_star_lists(&sent, &now) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Err(e) = result {
                    if let Some(repo) = this.find(&id) {
                        repo.lists = was;
                    }
                    Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn shown<'a>(&self, stars: &'a Stars) -> Vec<&'a Starred> {
        stars
            .repositories
            .iter()
            .filter(|r| self.list == EVERY || r.lists.contains(&self.list))
            .filter(|r| {
                [&r.full_name, &r.description, &r.language]
                    .iter()
                    .any(|text| text.to_lowercase().contains(&self.filter))
            })
            .collect()
    }

    fn row(repo: &Starred, i: usize, lists: bool, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let button = |id: &'static str, icon: IconName, label: Msg| {
            IconButton::new((id, i), icon, label)
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
        };
        let (page, url) = (repo.url.clone(), repo.url.clone());
        let (id, name) = (repo.id.clone(), repo.full_name.clone());
        let listed = repo.id.clone();
        div()
            .id(("github-star", i))
            .accessible(Role::ListItem, repo.full_name.clone())
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.0))
            .px(px(16.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(p.border)
            .hover(|s| s.bg(p.surface_hover))
            .child(facts(repo, theme, cx))
            .child(
                button(
                    "github-star-open",
                    IconName::ExternalLink,
                    msg!("github-stars-open"),
                )
                .on_click(move |_, _, cx| super::external::open(&page, cx)),
            )
            .child(
                button(
                    "github-star-clone",
                    IconName::FolderPlus,
                    msg!("github-page-clone"),
                )
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(CloneUrl(url.clone())))),
            )
            .when(lists, |d| {
                d.child(
                    button("github-star-lists", IconName::List, msg!("github-stars-lists")).on_click(
                        cx.listener(move |this, event: &ClickEvent, window, cx| {
                            this.open_lists(&listed, event, window, cx);
                        }),
                    ),
                )
            })
            .child(
                button("github-star-remove", IconName::Star, msg!("github-star-remove"))
                    .color(p.warning.into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.unstar(id.clone(), name.clone(), cx);
                    })),
            )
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
        let stars = match &self.stars {
            Loading::Idle | Loading::Busy => {
                return div().p(px(16.0)).child(Spinner::new()).into_any_element();
            }
            Loading::Failed(e) if e.code() == ErrorCode::GitHubNotConnected => {
                return centred(
                    EmptyState::new(IconName::Star, msg!("github-inbox-connect"))
                        .description(msg!("github-stars-connectHint")),
                );
            }
            Loading::Failed(e) => {
                return ErrorState::new("github-stars-error", e)
                    .on_retry(cx.listener(|this, _, _, cx| this.load(cx)))
                    .into_any_element();
            }
            Loading::Ready(stars) => stars,
        };
        let shown = self.shown(stars);
        if stars.repositories.is_empty() {
            return centred(
                EmptyState::new(IconName::Star, msg!("github-stars-none"))
                    .description(msg!("github-stars-noneHint")),
            );
        }
        if shown.is_empty() {
            return centred(EmptyState::new(IconName::Star, msg!("github-stars-noMatch")));
        }
        let more = shown.len().saturating_sub(MAX_SHOWN);
        let lists = !stars.lists.is_empty();
        let rows: Vec<AnyElement> = shown
            .into_iter()
            .take(MAX_SHOWN)
            .enumerate()
            .map(|(i, r)| Self::row(r, i, lists, theme, cx))
            .collect();
        div()
            .id("github-stars-list")
            .accessible(Role::List, t(&msg!("github-page-stars"), cx))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(rows)
            .when(more > 0, |d| {
                d.child(
                    div()
                        .p(px(12.0))
                        .text_size(text_px(text::SM.size))
                        .text_color(theme.palette.text_faint)
                        .child(t(&msg!("github-stars-more", count = more), cx)),
                )
            })
            .scrollbar()
            .into_any_element()
    }
}

/// The name of a repository, its language, its stars and its description.
fn facts(repo: &Starred, theme: &Theme, cx: &gpui::App) -> gpui::Div {
    let p = theme.palette;
    #[allow(clippy::cast_precision_loss, reason = "a count shown")]
    let stars = format::number(repo.stars as f64, language(cx));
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
                .gap(px(8.0))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(repo.full_name.clone()),
                )
                .when(repo.archived, |d| {
                    d.child(Badge::new(msg!("github-code-archived")).tone(Tone::Warning))
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .text_size(text_px(text::XS.size))
                .text_color(p.text_muted)
                .when(!repo.language.is_empty(), |d| {
                    d.child(div().flex_none().child(repo.language.clone()))
                })
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(4.0))
                        .child(Icon::new(IconName::Star).size(IconSize::Xs).color(p.text_muted))
                        .child(stars),
                )
                .child(div().min_w_0().truncate().child(repo.description.clone())),
        )
}

impl Render for StarsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if matches!(self.stars, Loading::Idle) {
            self.load(cx);
        }
        let theme = cx.global::<Theme>().clone();
        let (count, lists) = match &self.stars {
            Loading::Ready(stars) => (self.shown(stars).len(), !stars.lists.is_empty()),
            _ => (0, false),
        };
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(div().w(px(280.0)).child(self.search.clone()))
            .when(lists, |d| d.child(div().w(px(200.0)).child(self.which.clone())))
            .child(div().flex_1())
            .when(count > 0, |d| {
                d.child(
                    div()
                        .text_size(text_px(text::SM.size))
                        .text_color(theme.palette.text_muted)
                        .child(t(&msg!("github-stars-count", count = count), cx)),
                )
            })
            .child(
                IconButton::new(
                    "github-stars-refresh",
                    IconName::RefreshCw,
                    msg!("github-pulls-refresh"),
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(|this, _, _, cx| this.load(cx))),
            );
        let body = self.body(&theme, cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(bar)
            .child(body)
            .child(self.lists.clone())
    }
}
