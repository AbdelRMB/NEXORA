//! The statistics of a repository: its commits by week, those who write
//! it, its visits and its clones.

use gpui::{
    AnyElement, Context, Div, FocusHandle, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Window, div, relative,
};
use nexora_core::AppError;
use nexora_github::{Contributor, Traffic};
use nexora_i18n::{Msg, format, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{language, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};

use super::super::section::{Section, State, notice};
use crate::github::{GitHubService, RepoStats};

/// Height of a chart.
const CHART: f32 = 72.0;
/// People shown.
const MAX_PEOPLE: usize = 10;

/// The statistics.
pub(super) struct Stats {
    state: State<RepoStats>,
}

impl std::fmt::Debug for Stats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stats").finish_non_exhaustive()
    }
}

impl Section for Stats {
    type Data = RepoStats;
    type Change = ();
    type Query = ();

    fn state(&self) -> &State<RepoStats> {
        &self.state
    }

    fn state_mut(&mut self) -> &mut State<RepoStats> {
        &mut self.state
    }

    fn read(github: &GitHubService, project: &str, (): &()) -> Result<RepoStats, AppError> {
        github.repo_stats(project)
    }

    fn apply(_: &GitHubService, _: &str, (): ()) -> Result<(), AppError> {
        Ok(())
    }
}

/// The part of `max` that `value` is.
#[allow(clippy::cast_precision_loss, reason = "the size of a bar")]
fn share(value: u64, max: u64) -> f32 {
    if max == 0 { 0.0 } else { value as f32 / max as f32 }
}

fn count(n: u64, cx: &gpui::App) -> String {
    #[allow(clippy::cast_precision_loss, reason = "a count shown")]
    format::number(n as f64, language(cx))
}

/// Bars side by side; `label` says to a screen reader what they show.
fn bars(id: &'static str, values: &[u64], label: SharedString, theme: &Theme) -> impl IntoElement + use<> {
    let max = values.iter().copied().max().unwrap_or_default();
    let (full, empty) = (theme.accent.color, theme.palette.border);
    let bars: Vec<Div> = values
        .iter()
        .map(|v| {
            let bar = div().flex_1().rounded_t(px(2.0));
            if *v == 0 {
                bar.h(px(1.0)).bg(empty)
            } else {
                // The smallest ones stay visible.
                bar.h(px((share(*v, max) * CHART).max(3.0))).bg(full)
            }
        })
        .collect();
    div()
        .id(id)
        .accessible(Role::Image, label)
        .flex()
        .items_end()
        .gap(px(2.0))
        .h(px(CHART))
        .children(bars)
}

fn part(title: &Msg, about: Option<SharedString>, theme: &Theme, cx: &gpui::App) -> Div {
    div().flex().flex_col().gap(px(8.0)).child(
        div()
            .flex()
            .justify_between()
            .text_size(text_px(text::SM.size))
            .child(t(title, cx))
            .children(about.map(|about| div().text_color(theme.palette.text_muted).child(about))),
    )
}

impl Stats {
    pub(super) fn new(
        github: GitHubService,
        project: String,
        home: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            state: State::new(github, project, home),
        };
        this.load(window, cx);
        this
    }

    fn traffic(
        id: &'static str,
        title: &Msg,
        traffic: Option<&Traffic>,
        theme: &Theme,
        cx: &gpui::App,
    ) -> Div {
        let Some(traffic) = traffic else {
            return part(title, None, theme, cx).child(notice(&msg!("github-stats-pushOnly"), theme, cx));
        };
        let about = t(
            &msg!(
                "github-stats-traffic",
                total = count(traffic.total, cx),
                unique = count(traffic.unique, cx)
            ),
            cx,
        );
        let values: Vec<u64> = traffic.days.iter().map(|(_, n)| *n).collect();
        part(title, Some(about.clone()), theme, cx).child(bars(id, &values, about, theme))
    }

    fn person(c: &Contributor, max: u64, theme: &Theme, cx: &gpui::App) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .text_size(text_px(text::SM.size))
            .child(div().w(px(160.0)).flex_none().truncate().child(c.login.clone()))
            .child(
                div().flex_1().child(
                    div()
                        .h(px(8.0))
                        .rounded(px(2.0))
                        .bg(theme.accent.color)
                        .w(relative(share(c.contributions, max).max(0.01))),
                ),
            )
            .child(
                div()
                    .w(px(70.0))
                    .flex_none()
                    .text_right()
                    .text_color(theme.palette.text_muted)
                    .child(count(c.contributions, cx)),
            )
    }

    fn content(stats: &RepoStats, theme: &Theme, cx: &gpui::App) -> AnyElement {
        let commits = msg!("github-stats-commits");
        let weeks = if let Some(weeks) = &stats.weeks {
            let total = count(weeks.iter().sum(), cx);
            let about = t(&msg!("github-stats-year", total = total), cx);
            part(&commits, Some(about.clone()), theme, cx).child(bars(
                "github-stats-weeks",
                weeks,
                about,
                theme,
            ))
        } else {
            part(&commits, None, theme, cx).child(notice(&msg!("github-stats-counting"), theme, cx))
        };
        let people: Vec<&Contributor> = stats
            .contributors
            .iter()
            .filter(|c| !c.login.is_empty())
            .take(MAX_PEOPLE)
            .collect();
        let max = people.iter().map(|c| c.contributions).max().unwrap_or_default();
        let rows: Vec<Div> = people.iter().map(|c| Self::person(c, max, theme, cx)).collect();
        div()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(weeks)
            .child(part(&msg!("github-code-contributors"), None, theme, cx).children(rows))
            .child(Self::traffic(
                "github-stats-views",
                &msg!("github-stats-views"),
                stats.views.as_ref(),
                theme,
                cx,
            ))
            .child(Self::traffic(
                "github-stats-clones",
                &msg!("github-stats-clones"),
                stats.clones.as_ref(),
                theme,
                cx,
            ))
            .into_any_element()
    }
}

impl Render for Stats {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let content = self.state.ready().map(|s| Self::content(s, &theme, cx));
        self.frame("github-insights-stats", content, cx)
    }
}
