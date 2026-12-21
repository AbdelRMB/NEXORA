//! Starting a workflow by hand: the workflow, the branch and the inputs its
//! file declares; and turning a workflow on or off. Nothing is sent to
//! GitHub before the user presses the button that says so.

use std::collections::BTreeMap;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::{AppError, ErrorCode};
use nexora_github::{InputKind, Workflow, WorkflowInput};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::Checkbox;
use nexora_widgets::dialog::{self, Dialog};
use nexora_widgets::feedback::Spinner;
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonVariant};

use crate::github::{GitHubService, WorkflowChoices};
use crate::views::github::conversation::{Loading, faint_line};

/// Tallest list of inputs before it scrolls.
const INPUTS_HEIGHT: f32 = 320.0;

/// The dialog was closed; whether a workflow was started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartClosed(pub bool);

/// How an input is filled.
enum Control {
    Text(Entity<TextField>),
    Choice(Entity<Select>),
    Check(bool, FocusHandle),
}

/// The dialog.
pub struct StartDialog {
    github: GitHubService,
    project: String,
    choices: Loading<WorkflowChoices>,
    workflow: Entity<Select>,
    branch: Entity<Select>,
    /// The inputs of the workflow on the branch; `None`: it cannot be
    /// started by hand.
    inputs: Loading<Option<Vec<(WorkflowInput, Control)>>>,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    /// The dialog asks whether to turn the workflow off.
    turning_off: bool,
    busy: bool,
    error: Option<AppError>,
    cancel: FocusHandle,
    toggle: FocusHandle,
    confirm: FocusHandle,
    subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for StartDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StartDialog")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<StartClosed> for StartDialog {}

impl StartDialog {
    /// Opens the dialog and reads the workflows of `project`.
    pub fn new(github: GitHubService, project: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let workflow = cx.new(|cx| {
            Select::new(
                "start-workflow",
                msg!("github-actions-workflow"),
                Vec::new(),
                None,
                cx,
            )
        });
        let branch = cx.new(|cx| {
            Select::new(
                "start-branch",
                msg!("github-actions-branch"),
                Vec::new(),
                None,
                cx,
            )
            .searchable()
        });
        let changed = |this: &mut Self,
                       _: &Entity<Select>,
                       _: &SelectChanged,
                       window: &mut Window,
                       cx: &mut Context<Self>| {
            this.read_inputs(window, cx);
        };
        let subscriptions = vec![
            cx.subscribe_in(&workflow, window, changed),
            cx.subscribe_in(&branch, window, changed),
        ];
        let this = Self {
            github,
            project,
            choices: Loading::Busy,
            workflow,
            branch,
            inputs: Loading::Idle,
            reading: 0,
            turning_off: false,
            busy: false,
            error: None,
            cancel: cx.focus_handle(),
            toggle: cx.focus_handle(),
            confirm: cx.focus_handle(),
            subscriptions,
        };
        dialog::open(this.focus_order(cx), window, cx);
        window.focus(&this.cancel, cx);
        this.read_choices(window, cx);
        this
    }

    fn read_choices(&self, window: &mut Window, cx: &mut Context<Self>) {
        let (github, project) = (self.github.clone(), self.project.clone());
        let task = cx.background_spawn(async move { github.workflow_choices(&project) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(choices) => this.offer(choices, window, cx),
                    Err(e) => this.choices = Loading::Failed(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows what can be chosen, starting with the first workflow that runs
    /// and the current branch.
    fn offer(&mut self, choices: WorkflowChoices, window: &mut Window, cx: &mut Context<Self>) {
        let first = choices
            .workflows
            .iter()
            .find(|w| w.enabled())
            .or(choices.workflows.first())
            .map(|w| w.id.to_string().into());
        let workflows = choices
            .workflows
            .iter()
            .map(|w| SelectOption::new(w.id.to_string(), Text::data(w.name.clone())))
            .collect();
        let branches = choices
            .branches
            .iter()
            .map(|b| SelectOption::new(b.clone(), Text::data(b.clone())))
            .collect();
        let branch = choices.branch.clone();
        self.workflow.update(cx, |s, cx| {
            s.set_options(workflows, cx);
            s.set_value(first, cx);
        });
        self.branch.update(cx, |s, cx| {
            s.set_options(branches, cx);
            s.set_value(Some(branch.into()), cx);
        });
        self.choices = Loading::Ready(choices);
        self.read_inputs(window, cx);
        window.focus(&self.workflow.focus_handle(cx), cx);
    }

    /// The workflow chosen.
    fn chosen(&self, cx: &gpui::App) -> Option<Workflow> {
        let Loading::Ready(choices) = &self.choices else {
            return None;
        };
        let id = self.workflow.read(cx).value()?.parse::<u64>().ok()?;
        choices.workflows.iter().find(|w| w.id == id).cloned()
    }

    fn branch_chosen(&self, cx: &gpui::App) -> String {
        self.branch.read(cx).value().map_or_default(ToString::to_string)
    }

    /// Reads the inputs of the workflow on the branch.
    fn read_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reading += 1;
        self.error = None;
        self.inputs = Loading::Idle;
        let (reading, branch) = (self.reading, self.branch_chosen(cx));
        let Some(workflow) = self.chosen(cx).filter(Workflow::enabled) else {
            self.reorder(cx);
            return;
        };
        self.inputs = Loading::Busy;
        let (github, project) = (self.github.clone(), self.project.clone());
        let task = cx.background_spawn(async move { github.workflow_inputs(&project, &workflow, &branch) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.reading != reading {
                    return;
                }
                this.inputs = match result {
                    Ok(inputs) => {
                        let controls = inputs.map(|list| {
                            list.into_iter()
                                .enumerate()
                                .map(|(i, input)| {
                                    let control = this.control(i, &input, window, cx);
                                    (input, control)
                                })
                                .collect()
                        });
                        Loading::Ready(controls)
                    }
                    Err(e) => Loading::Failed(e),
                };
                this.reorder(cx);
            });
        })
        .detach();
        self.reorder(cx);
    }

    fn control(
        &mut self,
        index: usize,
        input: &WorkflowInput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Control {
        match &input.kind {
            InputKind::Boolean => Control::Check(input.default == "true", cx.focus_handle()),
            InputKind::Choice(options) => {
                let options = options
                    .iter()
                    .map(|o| SelectOption::new(o.clone(), Text::data(o.clone())))
                    .collect();
                let (name, value) = (Text::data(input.name.clone()), input.default.clone());
                Control::Choice(
                    cx.new(|cx| Select::new(("start-input", index), name, options, Some(value.into()), cx)),
                )
            }
            InputKind::Text | InputKind::Number => {
                let (name, value) = (Text::data(input.name.clone()), input.default.clone());
                let field = cx.new(|cx| TextField::new(name, Text::data(""), window, cx));
                field.update(cx, |f, cx| f.load_text(&value, window, cx));
                self.subscriptions
                    .push(cx.subscribe(&field, |_, _, _: &Changed, cx| cx.notify()));
                Control::Text(field)
            }
        }
    }

    fn focus_order(&self, cx: &gpui::App) -> Vec<FocusHandle> {
        let mut order = Vec::new();
        if matches!(self.choices, Loading::Ready(_)) && !self.turning_off {
            order.push(self.workflow.focus_handle(cx));
            order.push(self.branch.focus_handle(cx));
            if let Loading::Ready(Some(inputs)) = &self.inputs {
                order.extend(inputs.iter().map(|(_, c)| match c {
                    Control::Text(f) => f.focus_handle(cx),
                    Control::Choice(s) => s.focus_handle(cx),
                    Control::Check(_, focus) => focus.clone(),
                }));
            }
            order.push(self.toggle.clone());
        }
        order.push(self.cancel.clone());
        order.push(self.confirm.clone());
        order
    }

    fn reorder(&self, cx: &mut Context<Self>) {
        dialog::set_focus_order(self.focus_order(cx), cx);
        cx.notify();
    }

    /// The values to send; `None` when one of them is refused or the
    /// workflow cannot be started.
    fn values(&self, cx: &gpui::App) -> Option<BTreeMap<String, String>> {
        let Loading::Ready(Some(inputs)) = &self.inputs else {
            return None;
        };
        let mut out = BTreeMap::new();
        for (input, control) in inputs {
            let value = value_of(control, cx);
            if !input.accepts(&value) {
                return None;
            }
            // Left empty: GitHub uses the default of the file.
            if !value.is_empty() {
                out.insert(input.name.clone(), value);
            }
        }
        Some(out)
    }

    fn close(&mut self, started: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        dialog::close(window, cx);
        cx.emit(StartClosed(started));
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(workflow), Some(values)) = (self.chosen(cx), self.values(cx)) else {
            return;
        };
        let (github, project, branch) = (self.github.clone(), self.project.clone(), self.branch_chosen(cx));
        let work = move || github.start_workflow(&project, workflow.id, &branch, &values);
        self.send(
            work,
            |this, window, cx| {
                Toasts::success(msg!("github-actions-startDone"), ToastOptions::default(), cx);
                this.close(true, window, cx);
            },
            window,
            cx,
        );
    }

    /// Turns the workflow chosen on or off.
    fn turn(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workflow) = self.chosen(cx) else {
            return;
        };
        let (github, project, id) = (self.github.clone(), self.project.clone(), workflow.id);
        let work = move || github.enable_workflow(&project, id, on);
        self.send(
            work,
            move |this, window, cx| {
                this.turning_off = false;
                if let Loading::Ready(choices) = &mut this.choices
                    && let Some(w) = choices.workflows.iter_mut().find(|w| w.id == id)
                {
                    w.state = if on { "active" } else { "disabled_manually" }.into();
                }
                this.read_inputs(window, cx);
            },
            window,
            cx,
        );
    }

    /// Sends a change to GitHub, then goes on with `done`.
    fn send(
        &mut self,
        work: impl FnOnce() -> Result<(), AppError> + Send + 'static,
        done: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let task = cx.background_spawn(async move { work() });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(()) => done(this, window, cx),
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn ask_turning_off(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.turning_off = on;
        self.error = None;
        self.reorder(cx);
        window.focus(&self.cancel, cx);
    }

    fn input_row(
        index: usize,
        input: &WorkflowInput,
        control: &Control,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = if input.description.is_empty() {
            input.name.clone()
        } else {
            input.description.clone()
        };
        let refused = !input.accepts(&value_of(control, cx));
        let field = |body: AnyElement| {
            let label = if input.required {
                format!("{label} *")
            } else {
                label.clone()
            };
            // An empty value that is needed only keeps the button disabled.
            let error = (refused && !value_of(control, cx).trim().is_empty())
                .then(|| msg!("github-actions-inputNumber").into());
            Field::new(Text::data(label), body)
                .error(error)
                .into_any_element()
        };
        match control {
            Control::Text(f) => field(f.clone().into_any_element()),
            Control::Choice(s) => field(s.clone().into_any_element()),
            Control::Check(on, focus) => {
                let this = cx.entity().downgrade();
                Checkbox::new(("start-check", index), Text::data(label), *on)
                    .track_focus(focus)
                    .on_change(move |on, _, cx| {
                        let _ = this.update(cx, |this, cx| {
                            if let Loading::Ready(Some(inputs)) = &mut this.inputs
                                && let Some((_, Control::Check(value, _))) = inputs.get_mut(index)
                            {
                                *value = on;
                            }
                            cx.notify();
                        });
                    })
                    .into_any_element()
            }
        }
    }

    fn inputs_pane(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let line = |m: Msg, cx: &gpui::App| Some(faint_line(t(&m, cx), theme).into_any_element());
        if self.chosen(cx).is_some_and(|w| !w.enabled()) {
            return line(msg!("github-actions-workflowOff"), cx);
        }
        match &self.inputs {
            Loading::Idle => None,
            Loading::Busy => Some(Spinner::new().into_any_element()),
            Loading::Failed(e) if e.code() == ErrorCode::GitHubNotFound => {
                line(msg!("github-actions-notOnBranch"), cx)
            }
            Loading::Failed(e) => line(Msg::error(e), cx),
            Loading::Ready(None) => line(msg!("github-actions-notByHand"), cx),
            Loading::Ready(Some(inputs)) if inputs.is_empty() => None,
            Loading::Ready(Some(inputs)) => {
                let rows: Vec<AnyElement> = inputs
                    .iter()
                    .enumerate()
                    .map(|(i, (input, control))| Self::input_row(i, input, control, cx))
                    .collect();
                Some(
                    div()
                        .id("start-inputs")
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .max_h(px(INPUTS_HEIGHT))
                        .overflow_y_scroll()
                        .children(rows)
                        .scrollbar()
                        .into_any_element(),
                )
            }
        }
    }

    fn body(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let body = div().flex().flex_col().gap(px(12.0));
        match &self.choices {
            Loading::Idle | Loading::Busy => body.child(Spinner::new()),
            Loading::Failed(e) => body.child(faint_line(t(&Msg::error(e), cx), theme)),
            Loading::Ready(c) if c.workflows.is_empty() => {
                body.child(faint_line(t(&msg!("github-actions-noWorkflow"), cx), theme))
            }
            Loading::Ready(_) if self.turning_off => {
                let name = self.chosen(cx).map_or_default(|w| w.name);
                body.child(t(&msg!("github-actions-turnOffWhat", workflow = name), cx))
            }
            Loading::Ready(_) => body
                .child(Field::new(msg!("github-actions-workflow"), self.workflow.clone()))
                .child(Field::new(msg!("github-actions-branch"), self.branch.clone()))
                .children(self.inputs_pane(theme, cx)),
        }
    }

    fn footer(&self, cx: &mut Context<Self>) -> gpui::Div {
        let turning_off = self.turning_off;
        let enabled = self.chosen(cx).map(|w| w.enabled());
        let back = Button::new("start-cancel", msg!("ui-confirm-cancel"))
            .variant(ButtonVariant::Ghost)
            .disabled(self.busy)
            .track_focus(&self.cancel)
            .on_click(cx.listener(move |this, _, window, cx| {
                if turning_off {
                    this.ask_turning_off(false, window, cx);
                } else {
                    this.close(false, window, cx);
                }
            }));
        let confirm = match enabled {
            Some(_) if turning_off => Button::new("start-off", msg!("github-actions-turnOff"))
                .variant(ButtonVariant::Danger)
                .on_click(cx.listener(|this, _, window, cx| this.turn(false, window, cx))),
            Some(false) => Button::new("start-on", msg!("github-actions-turnOn"))
                .variant(ButtonVariant::Primary)
                .on_click(cx.listener(|this, _, window, cx| this.turn(true, window, cx))),
            _ => Button::new("start-run", msg!("github-actions-startRun"))
                .variant(ButtonVariant::Primary)
                .disabled(self.values(cx).is_none())
                .on_click(cx.listener(|this, _, window, cx| this.start(window, cx))),
        };
        div()
            .flex()
            .gap(px(8.0))
            .when(enabled == Some(true) && !turning_off, |d| {
                d.child(
                    Button::new("start-turn-off", msg!("github-actions-turnOffAsk"))
                        .variant(ButtonVariant::Ghost)
                        .disabled(self.busy)
                        .track_focus(&self.toggle)
                        .on_click(cx.listener(|this, _, window, cx| this.ask_turning_off(true, window, cx))),
                )
            })
            .child(back)
            .child(confirm.loading(self.busy).track_focus(&self.confirm))
    }
}

/// What an input holds.
fn value_of(control: &Control, cx: &gpui::App) -> String {
    match control {
        Control::Text(f) => f.read(cx).text(cx).trim().to_string(),
        Control::Choice(s) => s.read(cx).value().map_or_default(ToString::to_string),
        Control::Check(on, _) => on.to_string(),
    }
}

impl Render for StartDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        let title = if self.turning_off {
            msg!("github-actions-turnOffTitle")
        } else {
            msg!("github-actions-start")
        };
        let error = self.error.as_ref().map(|e| {
            let message = t(&Msg::error(e), cx);
            div()
                .id("start-error")
                .accessible(Role::Alert, message.clone())
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.danger)
                .child(message)
        });
        let body = self.body(&theme, cx).when_some(error, ParentElement::child);
        Dialog::new(title)
            .body(body)
            .footer(self.footer(cx))
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.close(false, window, cx));
            })
    }
}
