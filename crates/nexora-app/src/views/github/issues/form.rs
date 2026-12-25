//! The form of an issue: a new one, from a template of the repository, then
//! a summary to confirm; or the title and the description of an existing
//! one. Nothing is sent to GitHub before the user confirms or saves.

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{Issue, IssueEdit, NewIssue, PullMeta};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::markdown::Markdown;
use nexora_widgets::markdown_editor::MarkdownEditor;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::{Button, ButtonVariant};

use crate::github::{GitHubService, IssueDraft};
use crate::views::github::conversation::{faint_line, markdown};
use crate::views::github::meta::MetaPicker;
use crate::views::github::reactions::writing;

/// Visible lines of the description.
const BODY_ROWS: usize = 12;
/// Height of the preview, that of the description.
const PREVIEW_HEIGHT: f32 = 250.0;
/// Height of the lists of people and labels: with what is above them, that
/// of the description. The dialog keeps its size from one pane to another.
const META_HEIGHT: f32 = 170.0;

/// The dialog was closed; with the issue opened or changed, if any.
#[derive(Clone, Debug)]
pub struct IssueFormClosed(pub Option<Issue>);

/// What the form is for.
enum Mode {
    /// A new issue: its repository and templates, the labels and people
    /// chosen, and whether the summary is shown.
    New {
        draft: IssueDraft,
        template: Entity<Select>,
        picker: Entity<MetaPicker>,
        confirming: bool,
    },
    /// An issue to change, with the values shown at the start.
    Edit {
        number: u64,
        title: String,
        body: String,
    },
}

/// What is shown under the title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pane {
    Write,
    Preview,
    Meta,
}

/// The dialog.
pub struct IssueDialog {
    github: GitHubService,
    project: String,
    mode: Mode,
    title: Entity<TextField>,
    body: Entity<MarkdownEditor>,
    pane: Pane,
    preview: Option<Entity<Markdown>>,
    busy: bool,
    error: Option<AppError>,
    cancel: FocusHandle,
    confirm: FocusHandle,
    subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for IssueDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IssueDialog")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<IssueFormClosed> for IssueDialog {}

impl IssueDialog {
    /// The form of a new issue.
    pub fn create(
        github: GitHubService,
        project: String,
        draft: IssueDraft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let options = std::iter::once(SelectOption::new("", msg!("github-newIssue-noTemplate")))
            .chain(draft.templates.iter().enumerate().map(|(i, t)| {
                let name: Text = if t.name.is_empty() {
                    msg!("github-newIssue-defaultTemplate").into()
                } else {
                    Text::data(t.name.clone())
                };
                SelectOption::new(i.to_string(), name)
            }))
            .collect();
        let template = cx.new(|cx| {
            Select::new(
                "new-issue-template",
                msg!("github-newIssue-template"),
                options,
                Some("".into()),
                cx,
            )
        });
        let picker = cx.new(|cx| {
            MetaPicker::new(
                github.clone(),
                project.clone(),
                PullMeta::default(),
                None,
                window,
                cx,
            )
            .list_height(META_HEIGHT)
        });
        let chosen = cx.subscribe_in(
            &template,
            window,
            |this: &mut Self, _, e: &SelectChanged, window, cx| {
                this.use_template(e.0.parse().ok(), window, cx);
            },
        );
        let first = (!draft.templates.is_empty()).then_some(0);
        let mode = Mode::New {
            draft,
            template,
            picker,
            confirming: false,
        };
        let mut this = Self::new(github, project, mode, window, cx);
        this.subscriptions.push(chosen);
        this.use_template(first, window, cx);
        this
    }

    /// The form that changes `issue`.
    pub fn edit(
        github: GitHubService,
        project: String,
        issue: &Issue,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let body = issue.body.clone().unwrap_or_default();
        let mode = Mode::Edit {
            number: issue.number,
            title: issue.title.clone(),
            body: body.clone(),
        };
        let this = Self::new(github, project, mode, window, cx);
        this.title
            .update(cx, |f, cx| f.load_text(&issue.title, window, cx));
        this.body.update(cx, |f, cx| f.load_text(&body, window, cx));
        this
    }

    fn new(
        github: GitHubService,
        project: String,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let title = cx.new(|cx| TextField::new(msg!("github-newPull-title"), Text::data(""), window, cx));
        let body = writing(
            &github,
            &project,
            (msg!("github-newPull-body"), msg!("github-newPull-bodyHint")),
            BODY_ROWS,
            window,
            cx,
        );
        let subscriptions = vec![
            cx.subscribe(&title, |_, _, _: &Changed, cx| cx.notify()),
            cx.subscribe(&body, |_, _, _: &Changed, cx| cx.notify()),
        ];
        let this = Self {
            github,
            project,
            mode,
            title,
            body,
            pane: Pane::Write,
            preview: None,
            busy: false,
            error: None,
            cancel: cx.focus_handle(),
            confirm: cx.focus_handle(),
            subscriptions,
        };
        dialog::open(this.focus_order(cx), window, cx);
        window.focus(&this.title.focus_handle(cx), cx);
        this
    }

    /// Fills the form with a template (`None`: a blank issue).
    fn use_template(&mut self, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Mode::New {
            draft,
            template,
            picker,
            ..
        } = &self.mode
        else {
            return;
        };
        let chosen = index
            .and_then(|i| draft.templates.get(i))
            .cloned()
            .unwrap_or_default();
        let value = index.map_or_default(|i| i.to_string());
        template.update(cx, |s, cx| s.set_value(Some(value.into()), cx));
        picker.update(cx, |p, cx| {
            let meta = PullMeta {
                labels: chosen.labels,
                assignees: chosen.assignees,
                ..PullMeta::default()
            };
            p.set(meta, cx);
        });
        self.title
            .update(cx, |f, cx| f.set_text(&chosen.title, window, cx));
        self.body.update(cx, |f, cx| f.set_text(&chosen.body, window, cx));
        if self.pane == Pane::Preview {
            self.show(Pane::Write, cx);
        }
        cx.notify();
    }

    const fn confirming(&self) -> bool {
        matches!(self.mode, Mode::New { confirming: true, .. })
    }

    fn focus_order(&self, cx: &gpui::App) -> Vec<FocusHandle> {
        let mut order = Vec::new();
        if !self.confirming() {
            if let Mode::New { draft, template, .. } = &self.mode
                && !draft.templates.is_empty()
            {
                order.push(template.focus_handle(cx));
            }
            order.push(self.title.focus_handle(cx));
            match (self.pane, &self.mode) {
                (Pane::Write, _) => order.push(self.body.focus_handle(cx)),
                (Pane::Meta, Mode::New { picker, .. }) => order.push(picker.read(cx).filter_focus(cx)),
                _ => {}
            }
        }
        order.push(self.cancel.clone());
        order.push(self.confirm.clone());
        order
    }

    fn texts(&self, cx: &gpui::App) -> (String, String) {
        (
            self.title.read(cx).text(cx).trim().to_string(),
            self.body.read(cx).text(cx).to_string(),
        )
    }

    /// The issue to open, for a new one.
    fn request(&self, picker: &Entity<MetaPicker>, cx: &gpui::App) -> NewIssue {
        let (title, body) = self.texts(cx);
        NewIssue {
            title,
            body,
            meta: picker.read(cx).now().clone(),
        }
    }

    /// Whether the form can go on: everything is valid, and something
    /// changed.
    fn ready(&self, cx: &gpui::App) -> bool {
        match &self.mode {
            Mode::New { picker, .. } => self.request(picker, cx).validate().is_ok(),
            Mode::Edit { title, body, .. } => {
                let edit = self.changes(title, body, cx);
                !edit.is_empty() && edit.validate().is_ok()
            }
        }
    }

    /// The fields that differ from what they were.
    fn changes(&self, title_was: &str, body_was: &str, cx: &gpui::App) -> IssueEdit {
        let (title, body) = self.texts(cx);
        IssueEdit {
            title: (title != title_was.trim()).then_some(title),
            body: (body != body_was).then_some(body),
        }
    }

    fn close(&mut self, done: Option<Issue>, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        dialog::close(window, cx);
        cx.emit(IssueFormClosed(done));
    }

    fn show(&mut self, pane: Pane, cx: &mut Context<Self>) {
        if pane == Pane::Preview {
            let text = self.body.read(cx).text(cx).to_string();
            self.preview = markdown(&text, cx);
        }
        self.pane = pane;
        dialog::set_focus_order(self.focus_order(cx), cx);
        cx.notify();
    }

    /// Goes to the summary, or back to the form.
    fn step(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || (on && !self.ready(cx)) {
            return;
        }
        if let Mode::New { confirming, .. } = &mut self.mode {
            *confirming = on;
        }
        self.error = None;
        dialog::set_focus_order(self.focus_order(cx), cx);
        let first = if on {
            self.cancel.clone()
        } else {
            self.title.focus_handle(cx)
        };
        window.focus(&first, cx);
        cx.notify();
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || !self.ready(cx) {
            return;
        }
        let (github, project) = (self.github.clone(), self.project.clone());
        let task = match &self.mode {
            Mode::New { picker, .. } => {
                let new = self.request(picker, cx);
                cx.background_spawn(async move { github.create_issue(&project, &new) })
            }
            Mode::Edit { number, title, body } => {
                let (number, edit) = (*number, self.changes(title, body, cx));
                cx.background_spawn(async move { github.edit_issue(&project, number, &edit) })
            }
        };
        self.busy = true;
        self.error = None;
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(issue) => this.close(Some(issue), window, cx),
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn preview_pane(&self, theme: &Theme, cx: &gpui::App) -> AnyElement {
        div()
            .id("issue-form-preview")
            .h(px(PREVIEW_HEIGHT))
            .overflow_y_scroll()
            .rounded(px(radius::MD))
            .border_1()
            .border_color(theme.palette.border)
            .child(div().p(px(12.0)).child(match &self.preview {
                Some(view) => view.clone().into_any_element(),
                None => faint_line(t(&msg!("github-pulls-noDescription"), cx), theme).into_any_element(),
            }))
            .scrollbar()
            .into_any_element()
    }

    fn form(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let this = cx.entity().downgrade();
        let mut panes = vec![
            Choice::new("write", msg!("github-newIssue-write")),
            Choice::new("preview", msg!("github-newIssue-preview")),
        ];
        let mut template = None;
        let mut picker = None;
        if let Mode::New {
            draft,
            template: select,
            picker: lists,
            ..
        } = &self.mode
        {
            panes.push(Choice::new("meta", msg!("github-newIssue-meta")));
            picker = Some(lists.clone());
            template = (!draft.templates.is_empty())
                .then(|| Field::new(msg!("github-newIssue-template"), select.clone()));
        }
        let control = SegmentedControl::new(
            "issue-form-pane",
            msg!("github-newPull-body"),
            panes,
            match self.pane {
                Pane::Write => "write",
                Pane::Preview => "preview",
                Pane::Meta => "meta",
            },
        )
        .fill()
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                let pane = match value.as_ref() {
                    "preview" => Pane::Preview,
                    "meta" => Pane::Meta,
                    _ => Pane::Write,
                };
                this.show(pane, cx);
            });
        });
        let content: AnyElement = match (self.pane, picker) {
            (Pane::Meta, Some(picker)) => picker.into_any_element(),
            (Pane::Preview, _) => self.preview_pane(theme, cx),
            _ => self.body.clone().into_any_element(),
        };
        let editing = matches!(self.mode, Mode::Edit { .. });
        let title_bad = editing && self.title.read(cx).text(cx).trim().is_empty();
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .children(template)
            .child(
                Field::new(msg!("github-newPull-title"), self.title.clone())
                    .error(title_bad.then(|| msg!("github-pulls-editTitleEmpty").into())),
            )
            .child(control)
            .child(content)
    }

    fn summary(new: &NewIssue, repository: &str, theme: &Theme, cx: &gpui::App) -> gpui::Div {
        let line = |label: Msg, value: String| {
            (!value.is_empty()).then(|| {
                div()
                    .flex()
                    .gap(px(4.0))
                    .text_size(text_px(text::SM.size))
                    .child(div().text_color(theme.palette.text_muted).child(t(&label, cx)))
                    .child(div().min_w_0().child(value))
            })
        };
        let milestone = new.meta.milestone.map(|_| {
            div()
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.text_muted)
                .child(t(&msg!("github-newIssue-withMilestone"), cx))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(div().child(t(
                &msg!("github-newIssue-willOpen", repository = repository.to_string()),
                cx,
            )))
            .child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(theme.palette.border)
                    .child(new.title.clone()),
            )
            .children(line(msg!("github-issues-labelsOf"), new.meta.labels.join(", ")))
            .children(line(
                msg!("github-pulls-assigneesOf"),
                new.meta.assignees.join(", "),
            ))
            .children(milestone)
            .child(
                div()
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_muted)
                    .child(t(&msg!("github-newIssue-visible"), cx)),
            )
    }
}

impl Render for IssueDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        let confirming = self.confirming();
        let (title, content, left, right) = match &self.mode {
            Mode::New { draft, picker, .. } if confirming => (
                msg!("github-newIssue-confirmTitle"),
                Self::summary(&self.request(picker, cx), &draft.repository, &theme, cx),
                msg!("github-newPull-back"),
                msg!("github-newIssue-create"),
            ),
            Mode::New { .. } => (
                msg!("github-newIssue-dialogTitle"),
                self.form(&theme, cx),
                msg!("ui-confirm-cancel"),
                msg!("github-newPull-review"),
            ),
            Mode::Edit { number, .. } => (
                msg!("github-issues-editTitle", number = *number),
                self.form(&theme, cx),
                msg!("ui-confirm-cancel"),
                msg!("github-pulls-editSave"),
            ),
        };
        let error = self.error.as_ref().map(|e| {
            let message = t(&Msg::error(e), cx);
            div()
                .id("issue-form-error")
                .accessible(Role::Alert, message.clone())
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.danger)
                .child(message)
        });
        let asks_first = matches!(
            self.mode,
            Mode::New {
                confirming: false,
                ..
            }
        );
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("issue-form-cancel", left)
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.busy)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if confirming {
                            this.step(false, window, cx);
                        } else {
                            this.close(None, window, cx);
                        }
                    })),
            )
            .child(
                Button::new("issue-form-confirm", right)
                    .variant(ButtonVariant::Primary)
                    .disabled(!self.ready(cx))
                    .loading(self.busy)
                    .track_focus(&self.confirm)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if asks_first {
                            this.step(true, window, cx);
                        } else {
                            this.send(window, cx);
                        }
                    })),
            );
        Dialog::new(title)
            .size(DialogSize::Lg)
            .body(content.when_some(error, ParentElement::child))
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.close(None, window, cx));
            })
    }
}
