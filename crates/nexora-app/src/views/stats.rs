//! The *Statistics* page: what the catalogue holds, the commits, the tasks,
//! the terminals and the time of a period, and what the application uses.
//! Everything is computed on this computer.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Task, WeakEntity, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::{AppError, ErrorCode, EventName};
use nexora_i18n::{Msg, format, msg};
use nexora_monitoring::period::monday;
use nexora_monitoring::resources::{Owner, Sampler, Use};
use nexora_monitoring::{Period, buckets};
use nexora_ui::i18n::{language, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::chart::{BarChart, DayGrid, Point, RankedBars};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::feedback::{ErrorState, Spinner};
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::servers::{self, ServersView};
use crate::nav::{Page, Route, SettingsSection};
use crate::shell::Shell;
use crate::startup::Services;
use crate::stats::{Counted, MAX_LISTED, Report, STATS_CHANGED, Stats};

/// Between two measures of the resources.
const SAMPLE_EVERY: Duration = Duration::from_secs(2);
/// Wait after a change before reading again.
const RELOAD_DELAY: Duration = Duration::from_millis(400);

const RELOAD_ON: &[EventName] = &[
    STATS_CHANGED,
    crate::projects::CATALOGUE_CHANGED,
    crate::tasks::TASKS_CHANGED,
    crate::workspaces::WORKSPACE_SWITCHED,
    nexora_discovery::events::COMPLETED,
    nexora_core::events::SETTINGS_CHANGED,
];

/// How NEXORA itself is doing.
#[derive(Clone, Debug, Default)]
struct Health {
    /// How long the last complete search took, in milliseconds.
    scan: Option<i64>,
    /// How long the last reading of every repository took.
    git: Option<Duration>,
    /// Requests to GitHub left, and in all.
    quota: Option<(i64, i64)>,
    usage: crate::storage::Usage,
}

/// The *Statistics* page.
pub struct StatsView {
    services: Arc<Services>,
    shell: WeakEntity<Shell>,
    period: Period,
    report: Option<Report>,
    health: Health,
    error: Option<AppError>,
    uses: Vec<Use>,
    servers: Entity<ServersView>,
    counting: bool,
    loading: Option<Task<()>>,
    pending: Option<Task<()>>,
    _sampling: Task<()>,
}

impl std::fmt::Debug for StatsView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StatsView")
            .field("period", &self.period)
            .finish_non_exhaustive()
    }
}

/// Measures the resources again and again until `keep` says no.
pub(crate) fn sample<V: 'static>(
    stats: Stats,
    cx: &mut Context<V>,
    keep: impl Fn(&mut V, Vec<Use>, &mut Context<V>) + 'static,
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        let mut sampler = Sampler::default();
        // The processor needs two measures: the second comes soon.
        let mut wait = Duration::from_millis(400);
        loop {
            let stats = stats.clone();
            let work = cx.background_spawn(async move {
                let uses = stats.resources(&mut sampler);
                (sampler, uses)
            });
            let uses;
            (sampler, uses) = work.await;
            let shown = this.update(cx, |this, cx| {
                if let Ok(uses) = uses {
                    keep(this, uses, cx);
                }
            });
            if shown.is_err() {
                return;
            }
            cx.background_executor().timer(wait).await;
            wait = SAMPLE_EVERY;
        }
    })
}

#[allow(clippy::cast_precision_loss, reason = "a count shown")]
fn number(n: u64, cx: &App) -> String {
    format::number(n as f64, language(cx))
}

#[allow(clippy::cast_precision_loss, reason = "a duration shown")]
fn duration(millis: u64, cx: &App) -> String {
    format::duration(millis as f64, language(cx))
}

/// Time spent: hours and minutes, never days.
fn spent(millis: u64, cx: &App) -> SharedString {
    let minutes = millis / 60_000;
    if minutes < 60 {
        return t(&msg!("views-stats-minutes", minutes = minutes), cx);
    }
    t(
        &msg!(
            "views-stats-hours",
            hours = minutes / 60,
            minutes = format!("{:02}", minutes % 60)
        ),
        cx,
    )
}

fn owner_name(owner: &Owner, cx: &App) -> SharedString {
    match owner {
        Owner::App => t(&msg!("views-stats-ownerApp"), cx),
        Owner::Terminal(name) if name.is_empty() => t(&msg!("views-stats-ownerTerminal"), cx),
        Owner::Terminal(name) => name.clone().into(),
        Owner::Tools => t(&msg!("views-stats-ownerTools"), cx),
    }
}

fn percent(cpu: Option<f64>, cx: &App) -> SharedString {
    cpu.map_or_else(
        || "…".into(),
        |cpu| {
            t(
                &msg!(
                    "views-stats-percent",
                    value = format::number_with(cpu * 100.0, language(cx), 1)
                ),
                cx,
            )
        },
    )
}

/// One line per owner: its name, the processor and the memory.
pub(crate) fn resource_rows(uses: &[Use], cx: &App) -> Div {
    let theme = cx.global::<Theme>().clone();
    let cell = |width: f32| div().w(px(width)).flex_none().whitespace_nowrap().text_right();
    let total_cpu: Option<f64> = uses.iter().map(|u| u.cpu).sum();
    let total_memory: u64 = uses.iter().map(|u| u.memory).sum();
    let line = |name: SharedString, cpu: Option<f64>, memory: u64| {
        div()
            .flex()
            .gap(px(12.0))
            .child(div().flex_1().min_w_0().truncate().child(name))
            .child(cell(84.0).child(percent(cpu, cx)))
            .child(cell(80.0).child(format::bytes(memory, language(cx))))
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .text_size(text_px(text::SM.size))
        .child(
            div()
                .flex()
                .gap(px(12.0))
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_muted)
                .child(div().flex_1())
                .child(cell(84.0).child(t(&msg!("views-stats-cpu"), cx)))
                .child(cell(80.0).child(t(&msg!("views-stats-memory"), cx))),
        )
        .children(
            uses.iter()
                .map(|u| line(owner_name(&u.owner, cx), u.cpu, u.memory)),
        )
        .when(uses.len() > 1, |d| {
            d.child(
                line(t(&msg!("views-stats-total"), cx), total_cpu, total_memory)
                    .pt(px(8.0))
                    .border_t_1()
                    .border_color(theme.palette.border)
                    .font_weight(FontWeight::MEDIUM),
            )
        })
}

/// A titled block of the page.
fn card(title: &Msg, content: impl IntoElement, cx: &App) -> Div {
    let theme = cx.global::<Theme>();
    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .min_w_0()
        .p(px(16.0))
        .rounded(px(radius::LG))
        .border_1()
        .border_color(theme.palette.border)
        .bg(theme.palette.bg_subtle)
        .child(
            div()
                .text_size(text_px(text::SM.size))
                .font_weight(FontWeight::SEMIBOLD)
                .child(t(title, cx)),
        )
        .child(content)
}

/// Cards side by side when the page is wide enough.
fn row(cards: Vec<Div>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_stretch()
        .gap(px(16.0))
        .children(cards.into_iter().map(|c| c.flex_1().flex_basis(px(340.0))))
}

fn quiet(message: &Msg, cx: &App) -> Div {
    div()
        .text_size(text_px(text::SM.size))
        .text_color(cx.global::<Theme>().palette.text_muted)
        .child(t(message, cx))
}

/// A number, what it counts and a detail.
fn tile(title: &Msg, value: impl Into<SharedString>, detail: Option<SharedString>, cx: &App) -> Div {
    let theme = cx.global::<Theme>();
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .flex_1()
        .flex_basis(px(160.0))
        .min_w_0()
        .p(px(16.0))
        .rounded(px(radius::LG))
        .border_1()
        .border_color(theme.palette.border)
        .bg(theme.palette.bg_subtle)
        .child(
            div()
                .truncate()
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_muted)
                .child(t(title, cx)),
        )
        .child(
            div()
                .text_size(text_px(text::XL.size))
                .font_weight(FontWeight::SEMIBOLD)
                .child(value.into()),
        )
        .child(
            div()
                .h(px(16.0))
                .truncate()
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_muted)
                .children(detail),
        )
}

/// The bars of `days`; `said` tells the value of one bar.
pub(crate) fn day_chart(
    id: &'static str,
    title: &Msg,
    days: &BTreeMap<i64, u64>,
    (period, today): (Period, i64),
    said: impl Fn(u64) -> Msg,
    cx: &App,
) -> BarChart {
    let lang = language(cx);
    let bars = buckets(days, period, today);
    let total: u64 = bars.iter().map(|b| b.value).sum();
    let points = bars
        .iter()
        .map(|b| {
            let value = t(&said(b.value), cx);
            let text = if b.first == b.last {
                msg!(
                    "views-stats-dayValue",
                    day = day_name(b.first, cx),
                    value = value.to_string()
                )
            } else {
                msg!(
                    "views-stats-weekValue",
                    first = format::day_month(b.first, lang),
                    last = format::day_month(b.last, lang),
                    value = value.to_string()
                )
            };
            Point {
                text: t(&text, cx),
                value: b.value,
            }
        })
        .collect();
    let first = bars.first().map_or(today, |b| b.first);
    BarChart::new(id, t(title, cx), t(&said(total), cx), points)
        .ends(format::day(first, lang), format::day(today, lang))
}

fn day_name(day: i64, cx: &App) -> String {
    let lang = language(cx);
    format!("{} {}", format::weekday(day, lang), format::day_month(day, lang))
}

/// Every day of the year, one column per week.
fn calendar(days: &BTreeMap<i64, u64>, today: i64, cx: &App) -> DayGrid {
    let lang = language(cx);
    let first = monday(Period::Year.first_day(today));
    let points: Vec<Point> = (first..=today)
        .map(|day| {
            let value = days.get(&day).copied().unwrap_or_default();
            let said = t(&commits_said(value), cx).to_string();
            Point {
                text: t(
                    &msg!("views-stats-dayValue", day = day_name(day, cx), value = said),
                    cx,
                ),
                value,
            }
        })
        .collect();
    // The name of a month above the week of its first day.
    let mut months = Vec::new();
    for (i, day) in (first..=today).enumerate() {
        let (_, month, of_month) = nexora_core::clock::civil_from_days(day);
        if of_month == 1 && (day + 21) <= today {
            months.push((i / 7, format::month_short(month, lang).into()));
        }
    }
    DayGrid::new(
        "stats-calendar",
        t(&msg!("views-stats-calendar"), cx),
        t(&msg!("views-stats-calendar"), cx),
        points,
        months,
        (t(&msg!("views-stats-less"), cx), t(&msg!("views-stats-more"), cx)),
    )
}

pub(crate) fn commits_said(count: u64) -> Msg {
    msg!("views-stats-commitCount", count = count)
}

/// The first names of `rows`, the others together.
pub(crate) fn ranked(rows: &[(String, u64)], max: usize, cx: &App) -> RankedBars {
    let mut out: Vec<(SharedString, Point)> = rows
        .iter()
        .take(max)
        .map(|(name, n)| {
            let name = if name.is_empty() {
                t(&msg!("views-stats-unknown"), cx)
            } else {
                name.clone().into()
            };
            (
                name,
                Point {
                    text: number(*n, cx).into(),
                    value: *n,
                },
            )
        })
        .collect();
    let others: u64 = rows.iter().skip(max).map(|(_, n)| n).sum();
    if others > 0 {
        out.push((
            t(&msg!("views-stats-others", count = rows.len() - max), cx),
            Point {
                text: number(others, cx).into(),
                value: others,
            },
        ));
    }
    RankedBars::new(out)
}

fn by_project(rows: &[Counted], text: impl Fn(u64) -> String) -> RankedBars {
    RankedBars::new(
        rows.iter()
            .take(MAX_LISTED)
            .map(|c| {
                (
                    c.title.clone().into(),
                    Point {
                        text: text(c.value).into(),
                        value: c.value,
                    },
                )
            })
            .collect(),
    )
}

impl StatsView {
    /// The page, on the last 30 days.
    pub fn new(services: &Arc<Services>, shell: WeakEntity<Shell>, cx: &mut Context<Self>) -> Self {
        observe_events(cx, RELOAD_ON, |this: &mut Self, _, cx| this.reload_soon(cx));
        let sampling = sample(services.stats.clone(), cx, |this, uses, cx| {
            this.uses = uses;
            cx.notify();
        });
        let mut this = Self {
            services: services.clone(),
            shell,
            period: Period::default(),
            report: None,
            health: Health::default(),
            error: None,
            uses: Vec::new(),
            servers: cx.new(|cx| ServersView::new(services.stats.clone(), cx)),
            counting: false,
            loading: None,
            pending: None,
            _sampling: sampling,
        };
        this.load(cx);
        this.count(false, cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let (services, period) = (self.services.clone(), self.period);
        let work = cx.background_spawn(async move {
            let report = services.stats.report(period)?;
            Ok::<_, AppError>((report, health(&services)))
        });
        // A task replaced is dropped: only the last answer is shown.
        self.loading = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok((report, health)) => {
                        this.report = Some(report);
                        this.health = health;
                        this.error = None;
                    }
                    Err(e) => this.error = Some(e),
                }
                this.loading = None;
                cx.notify();
            });
        }));
    }

    fn reload_soon(&mut self, cx: &mut Context<Self>) {
        if self.pending.is_some() {
            return;
        }
        self.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RELOAD_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                this.pending = None;
                this.load(cx);
            });
        }));
    }

    /// Counts the commits of the repositories that changed; an event tells
    /// when there is something new.
    fn count(&mut self, force: bool, cx: &mut Context<Self>) {
        if self.counting {
            return;
        }
        self.counting = true;
        let stats = self.services.stats.clone();
        let work = cx.background_spawn(async move { stats.count_commits(force) });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.counting = false;
                if let (Err(e), true) = (&result, force) {
                    Toasts::error(Msg::error(e), ToastOptions::default(), cx);
                }
                this.load(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Writes the report where the user chooses.
    fn export(&self, cx: &mut Context<Self>) {
        let Some(report) = &self.report else { return };
        // The mark tells spreadsheets the text is UTF-8.
        let text = format!("\u{feff}{}", report.csv());
        let folder = std::path::PathBuf::from(crate::discovery::home_dir());
        let chosen = cx.prompt_for_new_path(&folder, Some("nexora-statistics.csv"));
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(path))) = chosen.await else {
                return;
            };
            let result = cx
                .background_spawn(async move {
                    std::fs::write(&path, text)
                        .map_err(|e| AppError::new(ErrorCode::PathAccessDenied).with_cause(e))
                })
                .await;
            cx.update(|cx| super::settings::done(result, msg!("views-stats-exported"), cx));
        })
        .detach();
    }

    fn tiles(report: &Report, cx: &App) -> Div {
        let i = &report.inventory;
        let mut tiles = vec![
            tile(
                &msg!("views-stats-projects"),
                number(i.projects, cx),
                Some(t(&msg!("views-stats-active", count = i.active), cx)),
                cx,
            ),
            tile(
                &msg!("views-stats-repositories"),
                number(i.repositories, cx),
                Some(t(&msg!("views-stats-onGitHub", count = i.github), cx)),
                cx,
            ),
        ];
        if let Some(c) = &report.commits {
            tiles.push(tile(
                &msg!("views-stats-commits"),
                number(c.days.values().sum(), cx),
                Some(t(&msg!("views-stats-inProjects", count = c.projects.len()), cx)),
                cx,
            ));
        }
        if let Some(tasks) = &report.tasks {
            tiles.push(tile(
                &msg!("views-stats-tasksDone"),
                number(tasks.done.values().sum(), cx),
                Some(t(
                    &msg!("views-stats-tasksOpen", open = tasks.open, late = tasks.late),
                    cx,
                )),
                cx,
            ));
        }
        if let Some(time) = &report.time {
            tiles.push(tile(
                &msg!("views-stats-time"),
                spent(time.iter().map(|c| c.value).sum(), cx),
                None,
                cx,
            ));
        }
        div().flex().flex_wrap().gap(px(16.0)).children(tiles)
    }

    fn commits(&self, report: &Report, cx: &App) -> Option<Div> {
        let c = report.commits.as_ref()?;
        let at = (report.period, report.today);
        let title = msg!("views-stats-commits");
        let content = if c.days.is_empty() {
            let message = if self.counting {
                msg!("views-stats-counting")
            } else {
                msg!("views-stats-noCommit")
            };
            quiet(&message, cx).into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(day_chart("stats-commits", &title, &c.days, at, commits_said, cx))
                .when(report.period == Period::Year, |d| {
                    d.child(calendar(&c.days, report.today, cx))
                })
                .into_any_element()
        };
        Some(card(&title, content, cx))
    }

    /// The projects worked on: by commits, and by time when asked for.
    fn projects(&self, report: &Report, cx: &App) -> Div {
        let mut cards = Vec::new();
        if let Some(c) = report.commits.as_ref().filter(|c| !c.projects.is_empty()) {
            cards.push(card(
                &msg!("views-stats-byProject"),
                by_project(&c.projects, |n| number(n, cx)),
                cx,
            ));
        }
        let title = msg!("views-stats-timeByProject");
        cards.push(match &report.time {
            Some(time) if time.is_empty() => card(&title, quiet(&msg!("views-stats-noTime"), cx), cx),
            Some(time) => card(&title, by_project(time, |ms| spent(ms, cx).to_string()), cx),
            None => {
                let shell = self.shell.clone();
                let open = Button::new("stats-time", msg!("views-stats-openPrivacy"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Secondary)
                    .on_click(move |_, window, cx| {
                        let _ = shell.update(cx, |s, cx| {
                            s.navigate(Route::Settings(SettingsSection::Privacy), window, cx);
                        });
                    });
                let content = div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(12.0))
                    .child(quiet(&msg!("views-stats-timeOff"), cx))
                    .child(open);
                card(&title, content, cx)
            }
        });
        row(cards)
    }

    fn inventory(report: &Report, cx: &App) -> Div {
        let i = &report.inventory;
        let lists = [
            (msg!("views-stats-languages"), &i.languages),
            (msg!("views-stats-technologies"), &i.technologies),
            (msg!("views-stats-disks"), &i.disks),
        ];
        row(lists
            .into_iter()
            .filter(|(_, rows)| !rows.is_empty())
            .map(|(title, rows)| card(&title, ranked(rows, 8, cx), cx))
            .collect())
    }

    fn work(report: &Report, cx: &App) -> Div {
        let at = (report.period, report.today);
        let mut cards = Vec::new();
        if let Some(tasks) = &report.tasks {
            let title = msg!("views-stats-tasksDone");
            let content = if tasks.done.is_empty() {
                quiet(&msg!("views-stats-noTask"), cx).into_any_element()
            } else {
                let said = |n| msg!("views-stats-taskCount", count = n);
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(day_chart("stats-tasks", &title, &tasks.done, at, said, cx))
                    .children(tasks.average.map(|ms| {
                        let time = duration(u64::try_from(ms).unwrap_or(0), cx);
                        quiet(&msg!("views-stats-taskAverage", time = time), cx)
                    }))
                    .into_any_element()
            };
            cards.push(card(&title, content, cx));
        }
        if let Some(terminals) = &report.terminals {
            let title = msg!("views-stats-terminals");
            let content = if terminals.days.is_empty() {
                quiet(&msg!("views-stats-noTerminal"), cx).into_any_element()
            } else {
                let said = |n| msg!("views-stats-terminalCount", count = n);
                day_chart("stats-terminals", &title, &terminals.days, at, said, cx).into_any_element()
            };
            cards.push(card(&title, content, cx));
            if !terminals.commands.is_empty() {
                cards.push(card(
                    &msg!("views-stats-commands"),
                    ranked(&terminals.commands, MAX_LISTED, cx),
                    cx,
                ));
            }
        }
        row(cards)
    }

    fn application(&self, cx: &App) -> Div {
        let theme = cx.global::<Theme>().clone();
        let h = &self.health;
        let lang = language(cx);
        let mut facts: Vec<(Msg, String)> = Vec::new();
        if let Some(ms) = h.scan {
            let time = duration(u64::try_from(ms).unwrap_or(0), cx);
            facts.push((msg!("views-stats-healthScan"), time));
        }
        if let Some(git) = h.git {
            let time = duration(u64::try_from(git.as_millis()).unwrap_or(0), cx);
            facts.push((msg!("views-stats-healthGit"), time));
        }
        if let Some((left, limit)) = h.quota {
            let count = |n: i64| number(u64::try_from(n).unwrap_or(0), cx);
            facts.push((
                msg!("views-stats-healthQuota"),
                format!("{} / {}", count(left), count(limit)),
            ));
        }
        facts.push((
            msg!("views-stats-healthDatabase"),
            format::bytes(h.usage.database, lang),
        ));
        facts.push((
            msg!("views-stats-healthCache"),
            format::bytes(h.usage.github_cache, lang),
        ));
        let facts = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .text_size(text_px(text::SM.size))
            .children(facts.into_iter().map(|(name, value)| {
                div()
                    .flex()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_color(theme.palette.text_muted)
                            .child(t(&name, cx)),
                    )
                    .child(div().flex_none().child(value))
            }));
        row(vec![
            card(&msg!("views-stats-resources"), resource_rows(&self.uses, cx), cx),
            card(&msg!("views-stats-health"), facts, cx),
        ])
    }

    fn content(&self, cx: &App) -> Option<AnyElement> {
        let report = self.report.as_ref()?;
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .p(px(24.0))
                .max_w(px(1200.0))
                .child(Self::tiles(report, cx))
                .children(self.commits(report, cx))
                .child(self.projects(report, cx))
                .child(Self::inventory(report, cx))
                .child(Self::work(report, cx))
                .child(self.application(cx))
                .child(card(&servers::title(), self.servers.clone(), cx))
                .into_any_element(),
        )
    }
}

fn health(services: &Services) -> Health {
    let runs = services.discovery.service().runs(20).unwrap_or_default();
    let rate = services
        .github
        .status()
        .map_or_else(|_| nexora_github::RateLimit::default(), |s| s.rate);
    Health {
        scan: runs
            .iter()
            .filter(|r| r.status == "completed" && r.mode == "full_computer")
            .find_map(|r| Some(r.finished_at? - r.started_at)),
        git: services.git.last_refresh(),
        quota: (rate.limit > 0).then_some((rate.remaining, rate.limit)),
        usage: services.storage.usage().unwrap_or_default(),
    }
}

impl Render for StatsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let period = SegmentedControl::new(
            "stats-period",
            msg!("views-stats-period"),
            vec![
                Choice::new(Period::Week.id(), msg!("views-stats-week")),
                Choice::new(Period::Month.id(), msg!("views-stats-month")),
                Choice::new(Period::Year.id(), msg!("views-stats-year")),
            ],
            self.period.id(),
        )
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                if let Some(period) = Period::from_id(&value) {
                    this.period = period;
                    this.load(cx);
                    cx.notify();
                }
            });
        });
        let refresh = IconButton::new("stats-refresh", IconName::RefreshCw, msg!("views-stats-refresh"))
            .loading(self.counting)
            .on_click(cx.listener(|this, _, _, cx| this.count(true, cx)));
        let export = Button::new("stats-export", msg!("views-stats-export"))
            .size(ButtonSize::Sm)
            .variant(ButtonVariant::Secondary)
            .icon(IconName::Download)
            .disabled(self.report.is_none())
            .on_click(cx.listener(|this, _, _, cx| this.export(cx)));
        let actions = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(period)
            .child(export)
            .child(refresh);
        let content = self.content(cx).unwrap_or_else(|| match &self.error {
            Some(e) => ErrorState::new("stats-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.load(cx)))
                .into_any_element(),
            None => div()
                .flex()
                .justify_center()
                .p(px(48.0))
                .child(Spinner::new())
                .into_any_element(),
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                ViewHeader::new(Page::Statistics.icon(), Page::Statistics.label())
                    .description(msg!("views-stats-description"))
                    .action(actions),
            )
            .child(
                div()
                    .id("statistics")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(content)
                    .scrollbar(),
            )
    }
}
