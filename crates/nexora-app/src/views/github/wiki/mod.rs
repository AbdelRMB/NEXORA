//! The wiki of the current repository: its pages on the left; on the right,
//! the one chosen or the one being written.

mod view;

use std::rc::Rc;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_git::WikiPage;
use nexora_github::ACCOUNT_CHANGED;
use nexora_i18n::msg;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::px;
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::Theme;
use nexora_widgets::feedback::{EmptyState, ErrorState, Spinner};
use nexora_widgets::input::TextField;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

pub use self::view::{WikiShown, WikiView};
use super::conversation::Loading;
use super::external;
use super::section::error_line;
use crate::github::{GitHubService, Wiki};

/// The wiki was read: its address and its pages.
#[derive(Clone, Debug)]
pub struct WikiRead(pub String, pub Rc<Vec<WikiPage>>);

/// A page was chosen in the list.
#[derive(Clone, Debug)]
pub struct WikiSelected(pub String);

/// A new page is asked for.
#[derive(Clone, Copy, Debug)]
pub struct NewWikiPage;

/// The list of pages.
pub struct WikiList {
    github: GitHubService,
    project: String,
    found: Loading<Wiki>,
    search: Entity<TextField>,
    /// The page shown on the right.
    shown: Option<String>,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    _search: Subscription,
}

impl std::fmt::Debug for WikiList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WikiList")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<WikiRead> for WikiList {}
impl EventEmitter<WikiSelected> for WikiList {}
impl EventEmitter<NewWikiPage> for WikiList {}

impl WikiList {
    /// The wiki of `project`, read when first shown.
    pub fn new(github: GitHubService, project: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            this.found = Loading::Idle;
            this.reading += 1;
            cx.notify();
        });
        let search =
            cx.new(|cx| TextField::new(msg!("github-wiki-search"), msg!("github-wiki-search"), window, cx));
        let changed = cx.subscribe(&search, |_: &mut Self, _, _: &Changed, cx| cx.notify());
        Self {
            github,
            project,
            found: Loading::Idle,
            search,
            shown: None,
            reading: 0,
            _search: changed,
        }
    }

    /// Reads the wiki again.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.found, Loading::Ready(_)) {
            self.found = Loading::Busy;
        }
        self.reading += 1;
        let (reading, github, project) = (self.reading, self.github.clone(), self.project.clone());
        crate::views::instant::github(
            self,
            &github,
            !matches!(self.found, Loading::Ready(_)),
            cx,
            move |github| github.wiki(&project),
            move |this, result, cx| {
                if this.reading != reading {
                    return;
                }
                this.found = match result {
                    Ok(found) => {
                        if let Some(pages) = &found.pages {
                            cx.emit(WikiRead(found.url.clone(), Rc::new(pages.clone())));
                        }
                        Loading::Ready(found)
                    }
                    Err(e) => Loading::Failed(e),
                };
                cx.notify();
            },
        );
        cx.notify();
    }

    /// The page now shown on the right; the list is read again when it was
    /// written.
    pub fn follow(&mut self, shown: &WikiShown, cx: &mut Context<Self>) {
        self.shown.clone_from(&shown.path);
        if shown.changed {
            self.load(cx);
        }
        cx.notify();
    }

    fn row(&self, i: usize, page: &WikiPage, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let path = page.path.clone();
        let picked = self.shown.as_ref() == Some(&path);
        div()
            .id(("github-wiki-page", i))
            .accessible(Role::ListItem, page.title.clone())
            .aria_selected(picked)
            .tab_index(0)
            .focus_visible(|s| s.bg(p.surface_hover))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(7.0))
            .cursor_pointer()
            .when(picked, |s| s.bg(p.surface_hover).font_weight(FontWeight::MEDIUM))
            .hover(|s| s.bg(p.surface_hover))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(WikiSelected(path.clone()))))
            .child(
                Icon::new(IconName::FileText)
                    .size(IconSize::Sm)
                    .color(p.text_muted),
            )
            .child(div().min_w_0().truncate().child(page.title.clone()))
            .into_any_element()
    }

    fn body(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let (wiki, pages) = match &self.found {
            Loading::Idle | Loading::Busy => {
                return div().p(px(16.0)).child(Spinner::new()).into_any_element();
            }
            Loading::Failed(e) => {
                return ErrorState::new("github-wiki-error", e)
                    .on_retry(cx.listener(|this, _, _, cx| this.load(cx)))
                    .into_any_element();
            }
            Loading::Ready(wiki) => (wiki, wiki.pages.as_deref().unwrap_or_default()),
        };
        if pages.is_empty() {
            let url = wiki.url.clone();
            return div()
                .p(px(16.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.0))
                .child(
                    EmptyState::new(IconName::FileText, msg!("github-wiki-none"))
                        .description(msg!("github-wiki-noneHint")),
                )
                .child(
                    Button::new("github-wiki-open", msg!("github-wiki-first"))
                        .icon(IconName::ExternalLink)
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Secondary)
                        .on_click(move |_, _, cx| external::open(&url, cx)),
                )
                .into_any_element();
        }
        let wanted = self.search.read(cx).text(cx).trim().to_lowercase();
        let kept = pages.iter().enumerate();
        let kept: Vec<_> = kept
            .filter(|(_, p)| p.title.to_lowercase().contains(&wanted))
            .collect();
        if kept.is_empty() {
            return div()
                .p(px(16.0))
                .child(EmptyState::new(IconName::Search, msg!("github-wiki-noMatch")))
                .into_any_element();
        }
        let rows: Vec<AnyElement> = kept.into_iter().map(|(i, p)| self.row(i, p, theme, cx)).collect();
        div()
            .id("github-wiki-list")
            .accessible(Role::List, t(&msg!("git-desktop-wiki"), cx))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(rows)
            .scrollbar()
            .into_any_element()
    }
}

impl Render for WikiList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if matches!(self.found, Loading::Idle) {
            self.load(cx);
        }
        let theme = cx.global::<Theme>().clone();
        let (ready, stale) = match &self.found {
            Loading::Ready(w) => (w.pages.is_some(), w.stale.as_ref()),
            _ => (false, None),
        };
        let stale = stale.map(|e| {
            div()
                .flex_none()
                .p(px(12.0))
                .border_b_1()
                .border_color(theme.palette.border)
                .child(t(&msg!("github-wiki-stale"), cx))
                .child(error_line(e, &theme, cx))
        });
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
                    .child(div().flex_1().min_w_0().child(self.search.clone()))
                    .child(
                        Button::new("github-wiki-new", msg!("github-wiki-new"))
                            .icon(IconName::Plus)
                            .size(ButtonSize::Sm)
                            .disabled(!ready)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(NewWikiPage))),
                    )
                    .child(
                        IconButton::new(
                            "github-wiki-refresh",
                            IconName::RefreshCw,
                            msg!("github-pulls-refresh"),
                        )
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, _, cx| this.load(cx))),
                    ),
            )
            .children(stale)
            .child(body)
    }
}
