//! Makes a project without Git a repository: the first branch, and a
//! `.gitignore` proposed from the technologies detected in it.

use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::Checkbox;
use nexora_widgets::dialog::{Dialog, DialogSize};
use nexora_widgets::feedback::Spinner;
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::tech_icon::tech_name;
use nexora_widgets::{Button, ButtonVariant};

use crate::git::{GitService, InitProposal};

/// Visible lines of the `.gitignore`.
const GITIGNORE_ROWS: usize = 12;

/// The dialog was closed; `true` when the repository was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InitClosed(pub bool);

/// The form that makes a project a repository.
pub struct InitDialog {
    service: GitService,
    project: String,
    proposal: Option<InitProposal>,
    branch: Entity<TextField>,
    gitignore: Entity<TextField>,
    with_gitignore: bool,
    busy: bool,
    error: Option<AppError>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for InitDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InitDialog")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<InitClosed> for InitDialog {}

impl InitDialog {
    /// The form of `project`; the proposal is read in the background.
    pub fn new(service: GitService, project: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let branch = cx.new(|cx| TextField::new(msg!("git-init-branch"), Text::data("main"), window, cx));
        branch.update(cx, |f, cx| f.load_text("main", window, cx));
        let gitignore = cx.new(|cx| {
            TextField::multiline(
                msg!("git-init-gitignore"),
                Text::data(""),
                GITIGNORE_ROWS,
                window,
                cx,
            )
        });
        let subscriptions = vec![
            cx.subscribe(&branch, |_, _, _: &Changed, cx| cx.notify()),
            cx.subscribe(&gitignore, |_, _, _: &Changed, cx| cx.notify()),
        ];
        let (s, id) = (service.clone(), project.clone());
        let task = cx.background_spawn(async move { s.init_proposal(&id) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(proposal) => {
                        this.gitignore
                            .update(cx, |f, cx| f.load_text(&proposal.gitignore, window, cx));
                        this.with_gitignore = !proposal.has_gitignore;
                        this.proposal = Some(proposal);
                    }
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        Self {
            service,
            project,
            proposal: None,
            branch,
            gitignore,
            with_gitignore: true,
            busy: false,
            error: None,
            _subscriptions: subscriptions,
        }
    }

    fn branch_name(&self, cx: &App) -> String {
        self.branch.read(cx).text(cx).trim().to_string()
    }

    fn branch_valid(&self, cx: &App) -> bool {
        nexora_git::validate_ref(&self.branch_name(cx)).is_ok()
    }

    fn init(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.proposal.is_none() || !self.branch_valid(cx) {
            return;
        }
        self.busy = true;
        self.error = None;
        let branch = self.branch_name(cx);
        let gitignore = if self.with_gitignore {
            self.gitignore.read(cx).text(cx).to_string()
        } else {
            String::new()
        };
        let (service, id) = (self.service.clone(), self.project.clone());
        let task = cx.background_spawn(async move { service.init_repository(&id, &branch, &gitignore) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(()) => cx.emit(InitClosed(true)),
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn hint(m: &Msg, theme: &Theme, cx: &App) -> gpui::Div {
        div()
            .text_size(text_px(text::SM.size))
            .text_color(theme.palette.text_muted)
            .child(t(m, cx))
    }

    fn body(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let Some(proposal) = &self.proposal else {
            return div().p(px(16.0)).child(Spinner::new()).into_any_element();
        };
        let branch = Field::new(msg!("git-init-branch"), self.branch.clone())
            .description(msg!("git-init-branchHint"))
            .error((!self.branch_valid(cx)).then(|| msg!("git-init-branchInvalid").into()));
        let ignored: AnyElement = if proposal.has_gitignore {
            Self::hint(&msg!("git-init-gitignoreKept"), theme, cx).into_any_element()
        } else {
            let this = cx.entity().downgrade();
            let from = if proposal.technologies.is_empty() {
                msg!("git-init-gitignoreCommon")
            } else {
                msg!(
                    "git-init-gitignoreFrom",
                    technologies = proposal
                        .technologies
                        .iter()
                        .map(|t| tech_name(t))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            };
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    Checkbox::new(
                        "git-init-with-gitignore",
                        msg!("git-init-addGitignore"),
                        self.with_gitignore,
                    )
                    .on_change(move |on, _, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.with_gitignore = on;
                            cx.notify();
                        });
                    }),
                )
                .when(self.with_gitignore, |d| {
                    d.child(Self::hint(&from, theme, cx))
                        .child(self.gitignore.clone())
                })
                .into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(Self::hint(&msg!("git-init-what"), theme, cx))
            .child(branch)
            .child(ignored)
            .into_any_element()
    }
}

impl Render for InitDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let body = self.body(&theme, cx);
        let error = self.error.as_ref().map(|e| {
            div()
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.danger)
                .child(t(&Msg::error(e), cx))
        });
        let ready = self.proposal.is_some() && self.branch_valid(cx) && !self.busy;
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("git-init-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.busy)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(InitClosed(false)))),
            )
            .child(
                Button::new("git-init-confirm", msg!("git-init-confirm"))
                    .variant(ButtonVariant::Primary)
                    .disabled(!ready)
                    .loading(self.busy)
                    .on_click(cx.listener(|this, _, _, cx| this.init(cx))),
            );
        let this = cx.entity().downgrade();
        Dialog::new(msg!("git-init-title"))
            .size(DialogSize::Md)
            .body(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(body)
                    .when_some(error, ParentElement::child),
            )
            .footer(footer)
            .on_close(move |_, cx| {
                let _ = this.update(cx, |_, cx| cx.emit(InitClosed(false)));
            })
    }
}
