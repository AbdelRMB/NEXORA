//! GitHub Actions of the current repository: the last runs with filters on
//! the left, the run chosen on the right ([`view`]) with the log of its
//! jobs ([`log`]). Text from GitHub is shown as data.

use std::time::Duration;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Task, Window, div,
    prelude::FluentBuilder,
};
use nexora_github::{ACCOUNT_CHANGED, Run, RunFilter, RunState, RunStatusFilter};
use nexora_i18n::{Msg, Text, format, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{language, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::data::{RelativeTime, now_millis};
use nexora_widgets::feedback::{EmptyState, ErrorState, Spinner, Tone};
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use self::start::{StartClosed, StartDialog};
use super::conversation::Loading;
use crate::git::{OPERATION_COMPLETED, OperationCompleted};
use crate::github::{FOLLOW_EVERY, GitHubService, WORKFLOW_COMPLETED, WorkflowCompleted};
use crate::views::prompt::{Prompt, PromptAnswer, PromptDialog};

pub mod artifacts;
pub mod log;
pub mod start;
pub mod view;

/// After a push, the list is read again this many times even if nothing
/// runs yet: GitHub takes a moment to start the workflows.
const READS_AFTER_PUSH: u8 = 4;

/// A run was chosen in the list.
#[derive(Clone, Debug)]
pub struct RunSelected(pub Run);

/// The icon and colour of a state.
pub(crate) fn state_look(state: RunState, theme: &Theme) -> (IconName, gpui::Hsla) {
    let p = &theme.palette;
    match state {
        RunState::Success => (IconName::CircleCheck, p.success.into()),
        RunState::Failure => (IconName::CircleX, p.danger.into()),
        RunState::Running => (IconName::LoaderCircle, p.warning.into()),
        RunState::Queued => (IconName::Circle, p.warning.into()),
        RunState::ActionRequired => (IconName::AlertTriangle, p.warning.into()),
        RunState::Cancelled => (IconName::CircleX, p.text_muted.into()),
        RunState::Skipped => (IconName::Circle, p.text_muted.into()),
    }
}

const fn state_tone(state: RunState) -> Tone {
    match state {
        RunState::Success => Tone::Success,
        RunState::Failure => Tone::Danger,
        RunState::Running | RunState::Queued | RunState::ActionRequired => Tone::Warning,
        RunState::Cancelled | RunState::Skipped => Tone::Neutral,
    }
}

pub(crate) fn state_label(state: RunState) -> Msg {
    match state {
        RunState::Success => msg!("github-actions-state-success"),
        RunState::Failure => msg!("github-actions-state-failure"),
        RunState::Running => msg!("github-actions-state-running"),
        RunState::Queued => msg!("github-actions-state-queued"),
        RunState::ActionRequired => msg!("github-actions-state-actionRequired"),
        RunState::Cancelled => msg!("github-actions-state-cancelled"),
        RunState::Skipped => msg!("github-actions-state-skipped"),
    }
}

/// A duration in the language shown.
fn duration_text(millis: i64, cx: &gpui::App) -> String {
    // Whole seconds: GitHub gives no more.
    #[allow(clippy::cast_precision_loss, reason = "a duration of hours at most")]
    let rounded = (millis / 1000 * 1000) as f64;
    format::duration(rounded, language(cx))
}

/// The list of runs.
pub struct RunList {
    github: GitHubService,
    project: String,
    runs: Loading<Vec<Run>>,
    filter: RunFilter,
    workflows: Entity<Select>,
    branches: Entity<Select>,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    selected: Option<u64>,
    /// Reads left after a push, or a workflow started here.
    expecting: u8,
    start: Option<(Entity<StartDialog>, Subscription)>,
    /// The files of the workflows, and a new one.
    files: Entity<Menu>,
    naming: Option<(Entity<PromptDialog>, Subscription)>,
    /// The next read of runs that move; none while the list is not shown.
    next: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for RunList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunList")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

/// The entry of the menu that makes a new file: never a path.
const NEW_FILE: &str = ":new";

impl EventEmitter<RunSelected> for RunList {}

/// `any`, then the values `of` gives for `runs`, by name.
fn options(any: Msg, runs: &[Run], of: impl Fn(&Run) -> &str) -> Vec<SelectOption> {
    let mut names: Vec<&str> = runs.iter().map(of).filter(|n| !n.is_empty()).collect();
    names.sort_by_key(|n| (n.to_lowercase(), *n));
    names.dedup();
    std::iter::once(SelectOption::new("", any))
        .chain(
            names
                .into_iter()
                .map(|n| SelectOption::new(n.to_string(), Text::data(n.to_string()))),
        )
        .collect()
}

/// Gives `options` to `select`; clears `chosen` when it is not there any
/// more, or it would hide everything without saying why.
fn offer(
    select: &Entity<Select>,
    chosen: &mut String,
    options: Vec<SelectOption>,
    cx: &mut Context<RunList>,
) {
    if !options.iter().any(|o| o.value.as_ref() == chosen.as_str()) {
        chosen.clear();
    }
    let value = chosen.clone();
    select.update(cx, |s, cx| {
        s.set_options(options, cx);
        s.set_value(Some(value.into()), cx);
    });
}

impl RunList {
    /// The runs of `project`; read when first shown.
    pub fn new(github: GitHubService, project: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let workflows = cx.new(|cx| {
            Select::new(
                "github-actions-workflow",
                msg!("github-actions-workflow"),
                options(msg!("github-actions-anyWorkflow"), &[], Run::workflow),
                Some("".into()),
                cx,
            )
        });
        let branches = cx.new(|cx| {
            Select::new(
                "github-actions-branch",
                msg!("github-actions-branch"),
                options(msg!("github-actions-anyBranch"), &[], Run::branch),
                Some("".into()),
                cx,
            )
            .searchable()
        });
        let files = cx.new(|cx| Menu::new(msg!("github-actions-files"), Vec::new(), cx));
        let subscriptions = vec![
            cx.subscribe_in(
                &files,
                window,
                |this: &mut Self, _, chosen: &MenuChosen, window, cx| match chosen.0.as_ref() {
                    NEW_FILE => this.ask_name(window, cx),
                    path => crate::shell::open_in_files(&this.project, path.to_string(), None, window, cx),
                },
            ),
            cx.subscribe(&workflows, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.filter.workflow = e.0.to_string();
                cx.notify();
            }),
            cx.subscribe(&branches, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.filter.branch = e.0.to_string();
                cx.notify();
            }),
        ];
        observe_events(
            cx,
            &[ACCOUNT_CHANGED, WORKFLOW_COMPLETED, OPERATION_COMPLETED],
            |this: &mut Self, event, cx| this.on_event(event, cx),
        );
        Self {
            github,
            project,
            runs: Loading::Idle,
            filter: RunFilter::default(),
            workflows,
            branches,
            reading: 0,
            selected: None,
            expecting: 0,
            start: None,
            files,
            naming: None,
            next: None,
            _subscriptions: subscriptions,
        }
    }

    fn on_event(&mut self, event: &nexora_core::Event, cx: &mut Context<Self>) {
        if matches!(self.runs, Loading::Idle) {
            return;
        }
        if event.name == ACCOUNT_CHANGED {
            // Nothing of the previous account stays on screen.
            self.runs = Loading::Busy;
            self.load(false, cx);
        } else if let Some(done) = event.payload::<WorkflowCompleted>() {
            if done.project_id == self.project {
                self.load(true, cx);
            }
        } else if let Some(done) = event.payload::<OperationCompleted>()
            && done.operation == "push"
            && done.error.is_none()
            && done.project_id == self.project
        {
            self.expecting = READS_AFTER_PUSH;
            self.next = None;
            cx.notify();
        }
    }

    /// Reads the list again (from GitHub when `force`). What is shown stays
    /// until the answer.
    pub fn load(&mut self, force: bool, cx: &mut Context<Self>) {
        if !matches!(self.runs, Loading::Ready(_)) {
            self.runs = Loading::Busy;
        }
        self.next = None;
        self.reading += 1;
        let reading = self.reading;
        let (github, project) = (self.github.clone(), self.project.clone());
        crate::views::instant::github(
            self,
            &github,
            !force && !matches!(self.runs, Loading::Ready(_)),
            cx,
            move |github| github.runs(&project, force),
            move |this, result, cx| {
                if this.reading != reading {
                    return;
                }
                match result {
                    Ok(list) => {
                        let any = msg!("github-actions-anyWorkflow");
                        let workflows = options(any, &list, Run::workflow);
                        let any = msg!("github-actions-anyBranch");
                        let branches = options(any, &list, Run::branch);
                        offer(&this.workflows, &mut this.filter.workflow, workflows, cx);
                        offer(&this.branches, &mut this.filter.branch, branches, cx);
                        this.runs = Loading::Ready(list);
                    }
                    Err(e) => this.runs = Loading::Failed(e),
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Plans the next read while something runs. Called when drawn: a list
    /// that is not shown asks for nothing.
    fn plan(&mut self, cx: &mut Context<Self>) {
        let Loading::Ready(list) = &self.runs else {
            return;
        };
        let moving = list.iter().any(|r| r.state().is_active());
        if self.next.is_some() || !(moving || self.expecting > 0) {
            return;
        }
        // Sooner right after a push or a start.
        let wait = if self.expecting > 0 {
            Duration::from_secs(8)
        } else {
            FOLLOW_EVERY
        };
        self.next = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| {
                this.expecting = this.expecting.saturating_sub(1);
                this.load(true, cx);
            });
        }));
    }

    /// Opens the dialog that starts a workflow.
    fn open_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.start.is_some() {
            return;
        }
        let (github, project) = (self.github.clone(), self.project.clone());
        let dialog = cx.new(|cx| StartDialog::new(github, project, window, cx));
        let closed = cx.subscribe(&dialog, |this: &mut Self, _, closed: &StartClosed, cx| {
            this.start = None;
            if closed.0 {
                this.expecting = READS_AFTER_PUSH;
                this.next = None;
            }
            cx.notify();
        });
        self.start = Some((dialog, closed));
        cx.notify();
    }

    /// Lists the files of the workflows, to open one in the editor.
    fn open_files(&self, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (github, project) = (self.github.clone(), self.project.clone());
        let task = cx.background_spawn(async move { github.workflow_files(&project) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(paths) => {
                    let mut entries: Vec<MenuEntry> = paths
                        .into_iter()
                        .map(|p| {
                            let name = p.rsplit('/').next().unwrap_or_default().to_string();
                            MenuEntry::Item(MenuItem::new(p, Text::data(name)).icon(IconName::FileCode2))
                        })
                        .collect();
                    if !entries.is_empty() {
                        entries.push(MenuEntry::Separator);
                    }
                    let new = MenuItem::new(NEW_FILE, msg!("github-actions-newFile"));
                    entries.push(MenuEntry::Item(new.icon(IconName::Plus)));
                    this.files.update(cx, |m, cx| {
                        m.set_entries(entries, cx);
                        m.open_below(keyboard, window, cx);
                    });
                }
                Err(e) => {
                    Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                }
            });
        })
        .detach();
    }

    /// Asks for the name of a new workflow, then opens its file.
    fn ask_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = Prompt {
            title: msg!("github-actions-newFileTitle").into(),
            description: Some(msg!("github-actions-newFileHint").into()),
            label: msg!("github-workflows-name").into(),
            hint: Text::data("Build"),
            confirm: msg!("github-actions-newFileCreate").into(),
        };
        let dialog = cx.new(|cx| PromptDialog::new(prompt, window, cx));
        let done = cx.subscribe_in(
            &dialog,
            window,
            |this: &mut Self, _, answer: &PromptAnswer, window, cx| {
                this.naming = None;
                if let Some(name) = answer.0.clone() {
                    this.create(name, window, cx);
                }
                cx.notify();
            },
        );
        self.naming = Some((dialog, done));
        cx.notify();
    }

    fn create(&self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let (github, project) = (self.github.clone(), self.project.clone());
        let task = cx.background_spawn(async move { github.new_workflow(&project, &name) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(path) => crate::shell::open_in_files(&this.project, path, None, window, cx),
                Err(e) => {
                    Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                }
            });
        })
        .detach();
    }

    fn select(&mut self, run: Run, cx: &mut Context<Self>) {
        self.selected = Some(run.id);
        cx.emit(RunSelected(run));
        cx.notify();
    }

    fn row(&self, run: &Run, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let index = usize::try_from(run.id).unwrap_or(usize::MAX);
        let (icon, color) = state_look(run.state(), theme);
        let name = format!("{} #{}", run.workflow(), run.run_number);
        let took = run.duration(now_millis()).map(|d| duration_text(d, cx));
        let small = || {
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_muted)
        };
        let picked = run.clone();
        div()
            .id(("github-run", index))
            .accessible(Role::ListItem, name.clone())
            .aria_selected(self.selected == Some(run.id))
            .tab_index(0)
            .focus_visible(|s| s.bg(theme.palette.surface_hover))
            .flex()
            .gap(px(10.0))
            .px(px(12.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .when(self.selected == Some(run.id), |d| {
                d.bg(theme.palette.surface_hover)
            })
            .hover(|s| s.bg(theme.palette.surface_hover))
            .cursor_pointer()
            .child(
                div()
                    .pt(px(2.0))
                    .child(Icon::new(icon).size(IconSize::Sm).color(color)),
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
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(run.display_title.clone()),
                    )
                    .child(small().child(div().min_w_0().truncate().child(name)).when(
                        !run.branch().is_empty(),
                        |d| {
                            d.child("\u{b7}")
                                .child(div().min_w_0().truncate().child(run.branch().to_string()))
                        },
                    ))
                    .child(
                        small()
                            .child(t(&state_label(run.state()), cx))
                            .child("\u{b7}")
                            .child(RelativeTime::new(
                                ("github-run-created", index),
                                run.created_millis(),
                            ))
                            .when_some(took, |d, took| d.child("\u{b7}").child(took)),
                    ),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.select(picked.clone(), cx)))
            .into_any_element()
    }

    fn body(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        match &self.runs {
            Loading::Idle | Loading::Busy => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loading::Failed(e) => ErrorState::new("github-actions-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.load(true, cx)))
                .into_any_element(),
            Loading::Ready(list) => {
                let rows: Vec<AnyElement> = list
                    .iter()
                    .filter(|r| self.filter.matches(r))
                    .map(|r| self.row(r, theme, cx))
                    .collect();
                if rows.is_empty() {
                    let state = if list.is_empty() {
                        EmptyState::new(IconName::Play, msg!("github-actions-empty"))
                            .description(msg!("github-actions-emptyHint"))
                    } else {
                        EmptyState::new(IconName::Play, msg!("github-actions-noMatch"))
                    };
                    return div().p(px(16.0)).child(state).into_any_element();
                }
                div()
                    .id("github-actions-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows)
                    .scrollbar()
                    .into_any_element()
            }
        }
    }

    fn status_control(&self, cx: &mut Context<Self>) -> SegmentedControl {
        let this = cx.entity().downgrade();
        SegmentedControl::new(
            "github-actions-status",
            msg!("github-actions-statusLabel"),
            vec![
                Choice::new("all", msg!("github-actions-status-all")),
                Choice::new("active", msg!("github-actions-status-active")),
                Choice::new("failed", msg!("github-actions-status-failed")),
            ],
            match self.filter.status {
                RunStatusFilter::All => "all",
                RunStatusFilter::Active => "active",
                RunStatusFilter::Failed => "failed",
            },
        )
        .fill()
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.filter.status = match value.as_ref() {
                    "active" => RunStatusFilter::Active,
                    "failed" => RunStatusFilter::Failed,
                    _ => RunStatusFilter::All,
                };
                cx.notify();
            });
        })
    }
}

impl Render for RunList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if matches!(self.runs, Loading::Idle) {
            self.load(false, cx);
        }
        self.plan(cx);
        let theme = cx.global::<Theme>().clone();
        let body = self.body(&theme, cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap(px(6.0))
                    .p(px(8.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(div().flex_1().child(self.status_control(cx)))
                            .child(
                                IconButton::new(
                                    "github-actions-start",
                                    IconName::Play,
                                    msg!("github-actions-start"),
                                )
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, window, cx| this.open_start(window, cx))),
                            )
                            .child(
                                div()
                                    .child(
                                        IconButton::new(
                                            "github-actions-files",
                                            IconName::FileCode2,
                                            msg!("github-actions-files"),
                                        )
                                        .size(ButtonSize::Sm)
                                        .variant(ButtonVariant::Ghost)
                                        .on_click(cx.listener(
                                            |this, event: &gpui::ClickEvent, window, cx| {
                                                this.open_files(event.is_keyboard(), window, cx);
                                            },
                                        )),
                                    )
                                    .child(self.files.clone()),
                            )
                            .child(
                                IconButton::new(
                                    "github-actions-refresh",
                                    IconName::RefreshCw,
                                    msg!("github-pulls-refresh"),
                                )
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, _, cx| this.load(true, cx))),
                            ),
                    )
                    .child(self.workflows.clone())
                    .child(self.branches.clone()),
            )
            .child(body)
            .children(self.start.as_ref().map(|(d, _)| d.clone()))
            .children(self.naming.as_ref().map(|(d, _)| d.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_branch_is_offered_once_after_all_of_them() {
        let run = |branch: Option<&str>| Run {
            head_branch: branch.map(String::from),
            ..Run::default()
        };
        let runs = [run(Some("main")), run(None), run(Some("Dev")), run(Some("main"))];
        let offered = options(msg!("github-actions-anyBranch"), &runs, Run::branch);
        let values: Vec<&str> = offered.iter().map(|o| o.value.as_ref()).collect();
        assert_eq!(values, ["", "Dev", "main"]);
    }
}
