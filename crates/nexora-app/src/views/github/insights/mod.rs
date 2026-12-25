//! What GitHub knows of a repository beyond its code: its security
//! alerts, its statistics and its packages.

mod packages;
mod security;
mod stats;

use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, IntoElement, ParentElement, Render, Styled,
    Window, div,
};
use nexora_i18n::{Msg, msg};
use nexora_ui::scale::px;
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::navigation::{TabItem, Tabs};
use nexora_widgets::{Button, ButtonVariant};

use self::packages::Packages;
use self::security::Security;
use self::stats::Stats;
use super::section::Section as _;
use crate::github::GitHubService;

/// The dialog was closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InsightsClosed;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Security,
    Stats,
    Packages,
}

impl Part {
    const ALL: [Self; 3] = [Self::Security, Self::Stats, Self::Packages];

    const fn key(self) -> &'static str {
        match self {
            Self::Security => "security",
            Self::Stats => "stats",
            Self::Packages => "packages",
        }
    }

    const fn label(self) -> Msg {
        match self {
            Self::Security => msg!("github-insights-security"),
            Self::Stats => msg!("github-insights-stats"),
            Self::Packages => msg!("github-insights-packages"),
        }
    }
}

/// The security, the statistics and the packages of a repository.
pub struct InsightsDialog {
    github: GitHubService,
    project: String,
    part: Part,
    security: Entity<Security>,
    /// Read when first shown.
    stats: Option<Entity<Stats>>,
    packages: Option<Entity<Packages>>,
    close: FocusHandle,
}

impl std::fmt::Debug for InsightsDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InsightsDialog")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<InsightsClosed> for InsightsDialog {}

impl InsightsDialog {
    /// The dialog of the repository of `project`, on its security.
    pub fn new(github: GitHubService, project: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let close = cx.focus_handle();
        dialog::open(vec![close.clone()], window, cx);
        window.focus(&close, cx);
        let (g, p, home) = (github.clone(), project.clone(), close.clone());
        let security = cx.new(|cx| Security::new(g, p, home, window, cx));
        Self {
            github,
            project,
            part: Part::Security,
            security,
            stats: None,
            packages: None,
            close,
        }
    }

    /// A change is being sent, or confirmed.
    fn held(&self, cx: &gpui::App) -> bool {
        let security = self.security.read(cx).state();
        let packages = self.packages.as_ref().map(|p| p.read(cx).state());
        security.busy || security.confirm.is_some() || packages.is_some_and(|s| s.busy || s.confirm.is_some())
    }

    fn close(window: &mut Window, cx: &mut Context<Self>) {
        dialog::close(window, cx);
        cx.emit(InsightsClosed);
    }

    fn choose(&mut self, part: Part, window: &mut Window, cx: &mut Context<Self>) {
        self.part = part;
        let (github, project, home) = (self.github.clone(), self.project.clone(), self.close.clone());
        match part {
            Part::Stats if self.stats.is_none() => {
                self.stats = Some(cx.new(|cx| Stats::new(github, project, home, window, cx)));
            }
            Part::Packages if self.packages.is_none() => {
                self.packages = Some(cx.new(|cx| Packages::new(github, project, home, window, cx)));
            }
            _ => {}
        }
        cx.notify();
    }
}

impl Render for InsightsDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let tabs = Tabs::new(
            "github-insights-parts",
            msg!("github-insights-title"),
            Part::ALL.map(|p| TabItem::new(p.key(), p.label())).to_vec(),
            self.part.key(),
        )
        .on_select(move |value, window, cx| {
            let _ = this.update(cx, |this, cx| {
                if let Some(part) = Part::ALL.into_iter().find(|p| p.key() == value.as_ref()) {
                    this.choose(part, window, cx);
                }
            });
        });
        let content = match self.part {
            Part::Security => Some(self.security.clone().into_any_element()),
            Part::Stats => self.stats.clone().map(IntoElement::into_any_element),
            Part::Packages => self.packages.clone().map(IntoElement::into_any_element),
        };
        let footer = div().child(
            Button::new("github-insights-close", msg!("ui-dialog-close"))
                .variant(ButtonVariant::Ghost)
                .track_focus(&self.close)
                .on_click(cx.listener(|this, _, window, cx| {
                    if !this.held(cx) {
                        Self::close(window, cx);
                    }
                })),
        );
        let this = cx.entity().downgrade();
        Dialog::new(msg!("github-insights-title"))
            .size(DialogSize::Lg)
            .body(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(tabs)
                    .children(content),
            )
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |this, cx| {
                    if !this.held(cx) {
                        Self::close(window, cx);
                    }
                });
            })
    }
}
