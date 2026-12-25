//! The security of a repository: its open alerts, and one of them with
//! what GitHub says of it and how to close it.

use gpui::{
    AnyElement, AppContext, Context, Entity, FocusHandle, Focusable, FontWeight, IntoElement, ParentElement,
    Render, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{Advisory, Alert, AlertKind, Severity};
use nexora_i18n::{Msg, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::feedback::{Badge, Tone};
use nexora_widgets::markdown::Markdown;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::super::conversation::markdown;
use super::super::section::{Section, State, group, line, notice};
use crate::github::{CloseAlert, GitHubService, RepoSecurity};

/// The security of a repository.
pub(super) struct Security {
    state: State<RepoSecurity>,
    /// The alert shown, with its explanation.
    shown: Option<(Alert, Option<Entity<Markdown>>)>,
    reason: Entity<Select>,
    _changed: Subscription,
}

impl std::fmt::Debug for Security {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Security").finish_non_exhaustive()
    }
}

impl Section for Security {
    type Data = RepoSecurity;
    type Change = CloseAlert;
    type Query = ();

    fn state(&self) -> &State<RepoSecurity> {
        &self.state
    }

    fn state_mut(&mut self) -> &mut State<RepoSecurity> {
        &mut self.state
    }

    fn read(github: &GitHubService, project: &str, (): &()) -> Result<RepoSecurity, AppError> {
        github.repo_security(project)
    }

    fn apply(github: &GitHubService, project: &str, change: CloseAlert) -> Result<(), AppError> {
        github.close_alert(project, &change)
    }

    fn done(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.shown = None;
    }
}

fn severity(s: Severity) -> Option<Badge> {
    Some(match s {
        Severity::Unknown => return None,
        Severity::Low => Badge::new(msg!("github-security-low")),
        Severity::Medium => Badge::new(msg!("github-security-medium")).tone(Tone::Warning),
        Severity::High => Badge::new(msg!("github-security-high")).tone(Tone::Danger),
        Severity::Critical => Badge::new(msg!("github-security-critical")).tone(Tone::Danger),
    })
}

/// The title of the alerts of a kind, and what to say without any.
const fn titles(kind: AlertKind) -> (Msg, Msg) {
    match kind {
        AlertKind::Secret => (msg!("github-security-secrets"), msg!("github-security-noSecret")),
        AlertKind::Dependency => (
            msg!("github-security-dependencies"),
            msg!("github-security-noDependency"),
        ),
        AlertKind::Code => (msg!("github-security-code"), msg!("github-security-noCode")),
    }
}

impl Security {
    pub(super) fn new(
        github: GitHubService,
        project: String,
        home: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let reason = cx.new(|cx| {
            Select::new(
                "github-security-reason",
                msg!("github-security-reason"),
                Vec::new(),
                None,
                cx,
            )
        });
        let changed = cx.subscribe(&reason, |_: &mut Self, _, _: &SelectChanged, cx| cx.notify());
        let mut this = Self {
            state: State::new(github, project, home),
            shown: None,
            reason,
            _changed: changed,
        };
        this.load(window, cx);
        this
    }

    fn open(&mut self, alert: Alert, window: &mut Window, cx: &mut Context<Self>) {
        self.state.error = None;
        let options = alert
            .kind
            .reasons()
            .iter()
            .map(|(key, _)| {
                SelectOption::new(
                    *key,
                    Msg::dynamic(nexora_i18n::msg_prefix!("github-security-reason-"), key),
                )
            })
            .collect();
        self.reason.update(cx, |r, cx| {
            r.set_options(options, cx);
            r.set_value(None, cx);
        });
        window.focus(&self.reason.focus_handle(cx), cx);
        let about = markdown(&alert.about, cx);
        self.shown = Some((alert, about));
        cx.notify();
    }

    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shown = None;
        self.state.error = None;
        window.focus(&self.state.home, cx);
        cx.notify();
    }

    fn row(id: usize, a: &Alert, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let at = RelativeTime::new(("github-security-at", id), a.at);
        let about = div()
            .flex()
            .gap(px(6.0))
            .when(!a.place.is_empty(), |d| {
                d.child(div().min_w_0().truncate().child(a.place.clone()))
                    .child("·")
            })
            .child(at)
            .into_any_element();
        let opened = a.clone();
        line(a.title.clone(), Some(about), theme)
            .children(severity(a.severity))
            .child(
                IconButton::new(
                    ("github-security-open", id),
                    IconName::ArrowRight,
                    msg!("github-security-open", name = a.title.clone()),
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open(opened.clone(), window, cx);
                })),
            )
            .into_any_element()
    }

    fn advisory(i: usize, a: &Advisory, theme: &Theme) -> AnyElement {
        let url = a.url.clone();
        let state = match a.state.as_str() {
            "published" => msg!("github-security-published"),
            "closed" | "withdrawn" => msg!("github-security-closed"),
            _ => msg!("github-security-draft"),
        };
        line(a.title.clone(), Some(a.id.clone().into_any_element()), theme)
            .child(Badge::new(state))
            .children(severity(a.severity))
            .child(
                IconButton::new(
                    ("github-security-advisory", i),
                    IconName::ExternalLink,
                    msg!("github-pulls-openOnGitHub"),
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .on_click(move |_, _, cx| super::super::external::open(&url, cx)),
            )
            .into_any_element()
    }

    fn list(data: &RepoSecurity, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let mut parts = Vec::new();
        for (k, (kind, alerts)) in data.alerts.iter().enumerate() {
            let (title, empty) = titles(*kind);
            parts.push(if let Some(alerts) = alerts {
                let rows = alerts.iter().enumerate();
                // The kinds do not share their identifiers.
                let rows = rows
                    .map(|(i, a)| Self::row(k * 1_000 + i, a, theme, cx))
                    .collect();
                group(&title, &empty, rows, theme, cx)
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(text_px(text::SM.size))
                            .text_color(theme.palette.text_muted)
                            .child(t(&title, cx)),
                    )
                    .child(notice(&msg!("github-security-off"), theme, cx))
            });
        }
        let advisories = data.advisories.iter().enumerate();
        let advisories = advisories.map(|(i, a)| Self::advisory(i, a, theme)).collect();
        parts.push(group(
            &msg!("github-security-advisories"),
            &msg!("github-security-noAdvisory"),
            advisories,
            theme,
            cx,
        ));
        div()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .children(parts)
            .into_any_element()
    }

    fn alert(
        &self,
        a: &Alert,
        about: Option<Entity<Markdown>>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chosen = self.reason.read(cx).value().map(ToString::to_string);
        let muted = |text: gpui::SharedString| {
            div()
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.text_muted)
                .child(text)
        };
        let (kind, number, url) = (a.kind, a.number, a.url.clone());
        let ready = chosen.is_some() && !self.state.busy;
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        IconButton::new(
                            "github-security-back",
                            IconName::ArrowLeft,
                            msg!("github-explore-back"),
                        )
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, window, cx| this.leave(window, cx))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(a.title.clone()),
                    )
                    .children(severity(a.severity))
                    .child(
                        IconButton::new(
                            "github-security-site",
                            IconName::ExternalLink,
                            msg!("github-pulls-openOnGitHub"),
                        )
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(move |_, _, cx| super::super::external::open(&url, cx)),
                    ),
            )
            .when(!a.place.is_empty(), |d| d.child(muted(a.place.clone().into())))
            .when(!a.fixed_in.is_empty(), |d| {
                let fixed = msg!("github-security-fixedIn", version = a.fixed_in.clone());
                d.child(muted(t(&fixed, cx)))
            })
            .when(a.kind == AlertKind::Secret, |d| {
                d.child(notice(&msg!("github-security-secretHint"), theme, cx))
            })
            .children(about)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .pt(px(8.0))
                    .child(div().w(px(260.0)).child(self.reason.clone()))
                    .child(
                        Button::new("github-security-close", msg!("github-security-close"))
                            .size(ButtonSize::Sm)
                            .loading(self.state.busy)
                            .disabled(!ready)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(reason) = chosen.clone() {
                                    let change = CloseAlert(kind, number, reason);
                                    this.send(change, msg!("github-security-done"), window, cx);
                                }
                            })),
                    ),
            )
            .into_any_element()
    }
}

impl Render for Security {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let content = match (&self.shown, self.state.ready()) {
            (Some((alert, about)), _) => Some(self.alert(alert, about.clone(), &theme, cx)),
            (None, Some(data)) => Some(Self::list(data, &theme, cx)),
            _ => None,
        };
        self.frame("github-insights-security", content, cx)
    }
}
