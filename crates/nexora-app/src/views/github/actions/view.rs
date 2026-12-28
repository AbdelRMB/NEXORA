//! The run chosen: its jobs and their steps, the log of a job, and running
//! it again after a confirmation. Read again while it runs.

use std::collections::HashSet;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Task, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{ACCOUNT_CHANGED, Job, Run, RunState, Step};
use nexora_i18n::{Msg, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::data::{RelativeTime, now_millis};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner};
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconName, IconSize};

use super::artifacts::Artifacts;
use super::log::JobLogView;
use super::{duration_text, state_label, state_look, state_tone};
use crate::github::{FOLLOW_EVERY, GitHubService};
use crate::views::github::conversation::Loading;
use crate::views::github::external;

/// Narrowest title beside the buttons.
const TITLE_MIN: f32 = 260.0;

/// The run shown was started again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunChanged;

/// The run chosen.
pub struct RunView {
    github: GitHubService,
    project: String,
    /// The run, as the list or the last read knows it.
    run: Option<Run>,
    jobs: Loading<Vec<Job>>,
    /// Jobs whose steps are shown.
    open: HashSet<u64>,
    /// The log shown in place of the jobs, with the name of its job.
    log: Option<(String, Entity<JobLogView>)>,
    /// What the run left, shown below its jobs.
    artifacts: Entity<Artifacts>,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    /// The next read of a run that moves; none while it is not shown.
    next: Option<Task<()>>,
    menu: Entity<Menu>,
    dialog: Option<(Entity<ConfirmDialog>, Subscription)>,
    sending: bool,
    _menu: Subscription,
}

impl EventEmitter<RunChanged> for RunView {}

impl std::fmt::Debug for RunView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunView")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl RunView {
    /// Nothing chosen yet.
    pub fn new(github: GitHubService, project: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            // Nothing of the previous account stays on screen.
            this.run = None;
            this.log = None;
            this.reading += 1;
            cx.notify();
        });
        let menu = cx.new(|cx| {
            let entry = |id: &'static str, label| MenuEntry::Item(MenuItem::new(id, label));
            let entries = vec![
                entry("failed", msg!("github-actions-rerunFailed")),
                entry("all", msg!("github-actions-rerunAll")),
            ];
            Menu::new(msg!("github-actions-rerun"), entries, cx)
        });
        let chosen = cx.subscribe_in(&menu, window, |this, _, chosen: &MenuChosen, window, cx| {
            this.ask_rerun(chosen.0.as_ref() == "failed", window, cx);
        });
        let artifacts = cx.new(|_| Artifacts::new(github.clone(), project.clone()));
        Self {
            github,
            project,
            run: None,
            jobs: Loading::Idle,
            open: HashSet::new(),
            log: None,
            artifacts,
            reading: 0,
            next: None,
            menu,
            dialog: None,
            sending: false,
            _menu: chosen,
        }
    }

    /// Shows `run`: at once what the list knows, then its jobs.
    pub fn show(&mut self, run: Run, cx: &mut Context<Self>) {
        self.log = None;
        if self.run.as_ref().map(|r| r.id) != Some(run.id) {
            self.jobs = Loading::Busy;
            self.open.clear();
        }
        self.run = Some(run);
        self.load(false, cx);
    }

    /// Reads the run and its jobs. What is shown stays until the answer.
    fn load(&mut self, force: bool, cx: &mut Context<Self>) {
        let Some(id) = self.run.as_ref().map(|r| r.id) else {
            return;
        };
        if !matches!(self.jobs, Loading::Ready(_)) {
            self.jobs = Loading::Busy;
        }
        self.next = None;
        self.artifacts.update(cx, |a, cx| a.show(id, force, cx));
        self.reading += 1;
        let reading = self.reading;
        let (github, project) = (self.github.clone(), self.project.clone());
        crate::views::instant::github(
            self,
            &github,
            !force && !matches!(self.jobs, Loading::Ready(_)),
            cx,
            move |github| github.run(&project, id, force),
            move |this, result, cx| {
                if this.reading != reading {
                    return;
                }
                match result {
                    Ok(detail) => {
                        // The steps of what failed or runs are what one looks for.
                        if !matches!(this.jobs, Loading::Ready(_)) {
                            let failed = detail
                                .jobs
                                .iter()
                                .filter(|j| matches!(j.state(), RunState::Failure | RunState::Running));
                            this.open.extend(failed.map(|j| j.id));
                        }
                        this.run = Some(detail.run);
                        this.jobs = Loading::Ready(detail.jobs);
                    }
                    Err(e) => this.jobs = Loading::Failed(e),
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Plans the next read while the run moves. Called when drawn: a view
    /// that is not shown asks for nothing.
    fn plan(&mut self, cx: &mut Context<Self>) {
        let moving = self.run.as_ref().is_some_and(|r| r.state().is_active());
        if !moving || self.next.is_some() || !matches!(self.jobs, Loading::Ready(_)) {
            return;
        }
        self.next = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FOLLOW_EVERY).await;
            let _ = this.update(cx, |this, cx| this.load(true, cx));
        }));
    }

    fn open_log(&mut self, job: &Job, window: &mut Window, cx: &mut Context<Self>) {
        let (github, project, id) = (self.github.clone(), self.project.clone(), job.id);
        let view = cx.new(|cx| JobLogView::new(github, project, id, window, cx));
        self.log = Some((job.name.clone(), view));
        cx.notify();
    }

    /// Asks before running again.
    fn ask_rerun(&mut self, failed_only: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(run) = self.run.as_ref().filter(|_| self.dialog.is_none()) else {
            return;
        };
        let title = msg!(
            "github-actions-rerunTitle",
            workflow = run.workflow().to_string(),
            number = run.run_number.to_string()
        );
        let mut spec = Confirmation::new(title, msg!("github-actions-rerun"));
        spec.danger = false;
        let what = if failed_only {
            msg!("github-actions-rerunFailedWhat")
        } else {
            msg!("github-actions-rerunAllWhat")
        };
        spec.consequences = vec![what.into()];
        let id = run.id;
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let done = cx.subscribe(
            &dialog,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.dialog = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    this.rerun(id, failed_only, cx);
                }
                cx.notify();
            },
        );
        self.dialog = Some((dialog, done));
        cx.notify();
    }

    /// Asks before cancelling.
    fn ask_cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(run) = self.run.as_ref().filter(|_| self.dialog.is_none()) else {
            return;
        };
        let title = msg!(
            "github-actions-cancelTitle",
            workflow = run.workflow().to_string(),
            number = run.run_number.to_string()
        );
        let mut spec = Confirmation::new(title, msg!("github-actions-cancel"));
        spec.consequences = vec![msg!("github-actions-cancelWhat").into()];
        let id = run.id;
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let done = cx.subscribe(
            &dialog,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.dialog = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    let (github, project) = (this.github.clone(), this.project.clone());
                    let work = move || github.cancel_run(&project, id);
                    this.send(work, msg!("github-actions-cancelDone"), cx);
                }
                cx.notify();
            },
        );
        self.dialog = Some((dialog, done));
        cx.notify();
    }

    fn rerun(&mut self, id: u64, failed_only: bool, cx: &mut Context<Self>) {
        let (github, project) = (self.github.clone(), self.project.clone());
        let work = move || github.rerun(&project, id, failed_only);
        self.send(work, msg!("github-actions-rerunDone"), cx);
    }

    /// Sends a change of the run to GitHub, says `done`, then reads it again.
    fn send(
        &mut self,
        work: impl FnOnce() -> Result<(), AppError> + Send + 'static,
        done: Msg,
        cx: &mut Context<Self>,
    ) {
        self.sending = true;
        let task = cx.background_spawn(async move { work() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.sending = false;
                match result {
                    Ok(()) => {
                        Toasts::success(done, ToastOptions::default(), cx);
                        this.log = None;
                        this.load(true, cx);
                        cx.emit(RunChanged);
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

    fn header(&self, run: &Run, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let state = run.state();
        let (icon, color) = state_look(state, theme);
        let url = run.html_url.clone();
        let again = !state.is_active();
        let failed = state == RunState::Failure;
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(6.0))
            .px(px(16.0))
            .py(px(12.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(
                // The buttons go below the title in a narrow window.
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap_x(px(8.0))
                    .gap_y(px(4.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(TITLE_MIN))
                            .text_size(text_px(text::LG.size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(run.display_title.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .when(!again, |d| {
                                d.child(
                                    Button::new("github-run-cancel", msg!("github-actions-cancel"))
                                        .icon(IconName::CircleX)
                                        .size(ButtonSize::Sm)
                                        .variant(ButtonVariant::Ghost)
                                        .disabled(self.sending)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.ask_cancel(window, cx);
                                        })),
                                )
                            })
                            .when(again, |d| {
                                d.child(
                                    div()
                                        .child(
                                            Button::new("github-run-again", msg!("github-actions-rerun"))
                                                .icon(IconName::RotateCw)
                                                .size(ButtonSize::Sm)
                                                .variant(ButtonVariant::Ghost)
                                                .disabled(self.sending)
                                                .on_click(cx.listener(move |this, event, window, cx| {
                                                    this.choose_rerun(failed, event, window, cx);
                                                })),
                                        )
                                        .child(self.menu.clone()),
                                )
                            })
                            .child(
                                Button::new("github-run-open", msg!("github-pulls-openOnGitHub"))
                                    .icon(IconName::ExternalLink)
                                    .size(ButtonSize::Sm)
                                    .variant(ButtonVariant::Ghost)
                                    .on_click(move |_, _, cx| external::open(&url, cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .text_color(theme.palette.text_muted)
                    .child(Icon::new(icon).size(IconSize::Sm).color(color))
                    .child(Badge::new(state_label(state)).tone(state_tone(state)))
                    .child(format!("{} #{}", run.workflow(), run.run_number))
                    .when(run.run_attempt > 1, |d| {
                        d.child(t(
                            &msg!("github-actions-attempt", number = run.run_attempt.to_string()),
                            cx,
                        ))
                    })
                    .child(RelativeTime::new("github-run-at", run.created_millis())),
            )
            .child(Self::facts(run, theme, cx))
            .into_any_element()
    }

    /// The branch, the commit, the event, who started the run, how long it took.
    fn facts(run: &Run, theme: &Theme, cx: &gpui::App) -> gpui::Div {
        let sha: String = run.head_sha.chars().take(7).collect();
        let took = run.duration(now_millis()).map(|d| duration_text(d, cx));
        let actor = run.actor.as_ref().map_or_default(|a| a.login.clone());
        let part = |label: Msg, value: String, cx: &gpui::App| {
            (!value.is_empty()).then(|| {
                div()
                    .flex()
                    .gap(px(4.0))
                    .min_w_0()
                    .child(div().text_color(theme.palette.text_muted).child(t(&label, cx)))
                    .child(div().min_w_0().truncate().child(value))
            })
        };
        div()
            .flex()
            .flex_wrap()
            .gap_x(px(16.0))
            .gap_y(px(4.0))
            .text_size(text_px(text::SM.size))
            .children(part(
                msg!("github-actions-branchOf"),
                run.branch().to_string(),
                cx,
            ))
            .children(part(msg!("github-actions-commitOf"), sha, cx))
            .children(part(msg!("github-actions-eventOf"), run.event.clone(), cx))
            .children(part(msg!("github-actions-actorOf"), actor, cx))
            .children(part(
                msg!("github-actions-durationOf"),
                took.unwrap_or_default(),
                cx,
            ))
    }

    /// Offers what to run again; without a failure there is no choice.
    fn choose_rerun(
        &mut self,
        failed: bool,
        event: &gpui::ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if failed {
            let keyboard = event.is_keyboard();
            self.menu.update(cx, |m, cx| m.open_below(keyboard, window, cx));
        } else {
            self.ask_rerun(false, window, cx);
        }
    }

    fn toggle(&mut self, job: u64, cx: &mut Context<Self>) {
        if !self.open.remove(&job) {
            self.open.insert(job);
        }
        cx.notify();
    }

    fn job(&self, job: &Job, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let index = usize::try_from(job.id).unwrap_or(usize::MAX);
        let state = job.state();
        let (icon, color) = state_look(state, theme);
        let open = self.open.contains(&job.id);
        let now = now_millis();
        let took = job.duration(now).map(|d| duration_text(d, cx));
        let id = job.id;
        let with_log = job.clone();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .rounded(px(radius::MD))
            .border_1()
            .border_color(theme.palette.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .pr(px(6.0))
                    .child(
                        div()
                            .id(("github-job", index))
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(px(8.0))
                            .px(px(12.0))
                            .py(px(8.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.palette.surface_hover))
                            .on_click(cx.listener(move |this, _, _, cx| this.toggle(id, cx)))
                            .child(
                                Icon::new(if open {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .size(IconSize::Sm)
                                .color(theme.palette.text_muted),
                            )
                            .child(Icon::new(icon).size(IconSize::Sm).color(color))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(job.name.clone()),
                            )
                            .children(took.map(|took| small(took, theme))),
                    )
                    // GitHub gives the log once the job has ended.
                    .when(!state.is_active() && state != RunState::Skipped, |d| {
                        d.child(
                            Button::new(("github-job-log", index), msg!("github-actions-log"))
                                .icon(IconName::SquareTerminal)
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_log(&with_log, window, cx);
                                })),
                        )
                    }),
            )
            .when(open, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .py(px(4.0))
                        .border_t_1()
                        .border_color(theme.palette.border)
                        .when(job.steps.is_empty(), |d| {
                            d.child(
                                div()
                                    .px(px(12.0))
                                    .py(px(4.0))
                                    .child(small(t(&msg!("github-actions-noSteps"), cx).to_string(), theme)),
                            )
                        })
                        .children(job.steps.iter().map(|s| step(s, now, theme, cx))),
                )
            })
            .into_any_element()
    }

    fn jobs(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        match &self.jobs {
            Loading::Idle | Loading::Busy => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loading::Failed(e) => ErrorState::new("github-run-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.load(true, cx)))
                .into_any_element(),
            Loading::Ready(jobs) if jobs.is_empty() => div()
                .p(px(16.0))
                .child(EmptyState::new(IconName::Play, msg!("github-actions-noJobs")))
                .into_any_element(),
            Loading::Ready(jobs) => div()
                .id("github-run-jobs")
                .flex()
                .flex_col()
                .gap(px(8.0))
                .p(px(16.0))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(jobs.iter().map(|j| self.job(j, theme, cx)))
                .child(self.artifacts.clone())
                .scrollbar()
                .into_any_element(),
        }
    }
}

fn small(value: String, theme: &Theme) -> gpui::Div {
    div()
        .flex_none()
        .text_size(text_px(text::XS.size))
        .text_color(theme.palette.text_muted)
        .child(value)
}

fn step(s: &Step, now: i64, theme: &Theme, cx: &gpui::App) -> AnyElement {
    let (icon, color) = state_look(s.state(), theme);
    let took = s
        .duration(now)
        .filter(|_| s.state() != RunState::Skipped)
        .map(|d| duration_text(d, cx));
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .pl(px(36.0))
        .pr(px(12.0))
        .py(px(4.0))
        .text_size(text_px(text::SM.size))
        .child(Icon::new(icon).size(IconSize::Sm).color(color))
        .child(div().flex_1().min_w_0().truncate().child(s.name.clone()))
        .children(took.map(|took| small(took, theme)))
        .into_any_element()
}

impl Render for RunView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.plan(cx);
        let theme = cx.global::<Theme>().clone();
        let root = div().flex().flex_col().size_full().min_h_0().min_w_0();
        let Some(run) = self.run.clone() else {
            return root
                .items_center()
                .justify_center()
                .child(EmptyState::new(IconName::Play, msg!("github-actions-pick")));
        };
        if let Some((name, log)) = &self.log {
            return root
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(12.0))
                        .py(px(8.0))
                        .border_b_1()
                        .border_color(theme.palette.border)
                        .child(
                            Button::new("github-log-back", msg!("github-actions-log-back"))
                                .icon(IconName::ArrowLeft)
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.log = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name.clone()),
                        ),
                )
                .child(div().flex_1().min_h_0().child(log.clone()));
        }
        root.child(self.header(&run, &theme, cx))
            .child(self.jobs(&theme, cx))
            .children(self.dialog.as_ref().map(|(d, _)| d.clone()))
    }
}
