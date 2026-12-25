//! The commit form: author, title (50/72), description, amend, warnings,
//! and the dialog that sets the Git identity. The message being written
//! is kept per project.

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, StatefulInteractiveElement, Styled, Subscription,
    Window, div, prelude::FluentBuilder,
};
use nexora_git::{Identity, Warning, WarningReason};
use nexora_i18n::{Lang, Msg, Text, msg};
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Checkbox, Switch};
use nexora_widgets::dialog::{self, Confirmation, Dialog, DialogSize};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use super::model::{Draft, Drafts, TITLE_MAX, TITLE_SOFT, commit_message, drafts_file};
use super::{GitView, faint};
use crate::git::{Details, GitService};

/// Most lines the summary takes before it scrolls.
const TITLE_ROWS: usize = 6;

/// What the commit form remembers.
pub(super) struct State {
    title: Entity<TextField>,
    body: Entity<TextField>,
    draft: Draft,
    drafts: PathBuf,
    amend: bool,
    warnings: Vec<Warning>,
    committing: bool,
    /// The assistant is writing the message.
    suggesting: bool,
    output: Option<String>,
    pub(super) identity: Option<Entity<IdentityDialog>>,
}

impl State {
    pub(super) fn new(
        id: &str,
        data: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<GitView>,
        subscriptions: &mut Vec<Subscription>,
    ) -> Self {
        let drafts = drafts_file(data);
        let draft = Drafts::load(&drafts).drafts.remove(id).unwrap_or_default();
        let title = cx.new(|cx| {
            let mut f = TextField::growing(
                msg!("git-commit-title"),
                msg!("git-commit-titlePlaceholder"),
                TITLE_ROWS,
                window,
                cx,
            );
            f.set_text(&draft.title, window, cx);
            f
        });
        let body = cx.new(|cx| {
            let mut f = TextField::multiline(
                msg!("git-commit-description"),
                msg!("git-commit-descriptionPlaceholder"),
                4,
                window,
                cx,
            );
            f.set_text(&draft.body, window, cx);
            f
        });
        subscriptions.push(cx.subscribe(&title, |this: &mut GitView, _, e: &Changed, cx| {
            this.commit.draft.title.clone_from(&e.0);
            this.save_draft(cx);
        }));
        subscriptions.push(cx.subscribe(&body, |this: &mut GitView, _, e: &Changed, cx| {
            this.commit.draft.body.clone_from(&e.0);
            this.save_draft(cx);
        }));
        subscriptions.push(cx.subscribe_in(
            &title,
            window,
            |this: &mut GitView, _, _: &Submitted, window, cx| this.ask_commit(window, cx),
        ));
        Self {
            title,
            body,
            draft,
            drafts,
            amend: false,
            warnings: Vec::new(),
            committing: false,
            suggesting: false,
            output: None,
            identity: None,
        }
    }
}

impl GitView {
    fn save_draft(&mut self, cx: &mut Context<Self>) {
        let (path, id, draft) = (
            self.commit.drafts.clone(),
            self.id.clone(),
            self.commit.draft.clone(),
        );
        cx.background_spawn(async move {
            if let Err(e) = Drafts::save(&path, &id, &draft) {
                tracing::debug!(error = %e, "commit draft not saved");
            }
        })
        .detach();
        cx.notify();
    }

    /// After a fresh read: the warnings of the staged files.
    pub(super) fn commit_loaded(&mut self, details: &Rc<Details>, cx: &mut Context<Self>) {
        if details.status.counts().staged == 0 {
            self.commit.warnings.clear();
            return;
        }
        let (service, id) = (self.service.clone(), self.id.clone());
        let task = cx.background_spawn(async move { service.commit_warnings(&id) });
        cx.spawn(async move |this, cx| {
            let warnings = task.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                this.commit.warnings = warnings;
                cx.notify();
            });
        })
        .detach();
    }

    fn warning_text(warning: &Warning, cx: &Context<Self>) -> Msg {
        match warning.reason {
            WarningReason::Secret => msg!("git-commit-warnSecret", path = warning.path.clone()),
            WarningReason::Large(size) => msg!(
                "git-commit-warnLarge",
                path = warning.path.clone(),
                size = Format::of(cx).bytes(size)
            ),
        }
    }

    /// Commits, after a confirmation on a protected branch or with
    /// warnings.
    fn ask_commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(details) = self.details.ready().cloned() else {
            return;
        };
        if !self.can_commit(&details) {
            return;
        }
        let protected = details.protected;
        let rewrites = self.commit.amend && head_in_upstream(&details.status);
        if !protected && !rewrites && self.commit.warnings.is_empty() {
            self.do_commit(window, cx);
            return;
        }
        let mut spec = Confirmation::new(msg!("git-commit-confirmTitle"), msg!("git-commit-confirm"));
        spec.danger = rewrites;
        if rewrites {
            spec.consequences.push(
                msg!(
                    "git-commit-amendPushed",
                    upstream = details.status.upstream.clone()
                )
                .into(),
            );
        }
        if protected {
            spec.consequences.push(
                msg!(
                    "git-commit-protected",
                    branch = details.status.head.branch.clone()
                )
                .into(),
            );
        }
        let texts: Vec<Text> = self
            .commit
            .warnings
            .iter()
            .map(|w| Self::warning_text(w, cx).into())
            .collect();
        spec.consequences.extend(texts);
        self.confirm(spec, window, cx, |this, _, window, cx| this.do_commit(window, cx));
    }

    fn can_commit(&self, details: &Details) -> bool {
        let counts = details.status.counts();
        let conflicts = details
            .status
            .entries
            .iter()
            .any(|e| e.kind == nexora_git::EntryKind::Unmerged);
        !self.commit.committing
            && !self.index.provisional
            && !conflicts
            && !self.commit.draft.title.trim().is_empty()
            && (counts.staged > 0 || self.commit.amend)
    }

    fn do_commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.details.ready().is_none() {
            return;
        }
        let message = super::coauthors::with_trailers(
            commit_message(&self.commit.draft.title, &self.commit.draft.body),
            &self.trailers(),
        );
        let amend = self.commit.amend;
        self.commit.committing = true;
        self.commit.output = None;
        self.work(
            window,
            cx,
            move |s, id| s.commit(id, &message, amend),
            move |this, result, window, cx| {
                this.commit.committing = false;
                match result {
                    Ok(_) => {
                        this.commit.amend = false;
                        this.clear_co_authors();
                        this.commit.draft = Draft::default();
                        this.commit.title.update(cx, |f, cx| f.set_text("", window, cx));
                        this.commit.body.update(cx, |f, cx| f.set_text("", window, cx));
                        // Announced by the notifications.
                        this.save_draft(cx);
                    }
                    Err(e) => {
                        // Announced by the notifications; the output of the
                        // hooks is shown under the form.
                        this.commit.output = e.params().get("output").filter(|o| !o.is_empty()).cloned();
                    }
                }
            },
        );
        cx.notify();
    }

    /// Asks Gemini for a message describing the staged changes. A failure
    /// leaves the form as it was and says why.
    fn suggest_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.commit.suggesting || self.details.ready().is_none() {
            return;
        }
        let language = match nexora_ui::i18n::language(cx) {
            Lang::Fr => "French",
            _ => "English",
        };
        self.commit.suggesting = true;
        self.work(
            window,
            cx,
            move |s, id| s.suggest_commit_message(id, language),
            |this, result, window, cx| {
                this.commit.suggesting = false;
                let message = match result {
                    Ok(message) => message,
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                        return;
                    }
                };
                this.commit
                    .title
                    .update(cx, |f, cx| f.set_text(&message.title, window, cx));
                this.commit
                    .body
                    .update(cx, |f, cx| f.set_text(&message.body, window, cx));
                this.commit.draft.title = message.title;
                this.commit.draft.body = message.body;
                this.save_draft(cx);
            },
        );
        cx.notify();
    }

    fn open_identity(&mut self, details: &Details, window: &mut Window, cx: &mut Context<Self>) {
        let (service, id, current) = (self.service.clone(), self.id.clone(), details.identity.clone());
        let dialog = cx.new(|cx| IdentityDialog::new(service, id, &current, window, cx));
        self.subscriptions.push(
            cx.subscribe(&dialog, |this: &mut Self, _, _: &IdentityClosed, cx| {
                this.commit.identity = None;
                cx.notify();
            }),
        );
        self.commit.identity = Some(dialog);
        cx.notify();
    }

    fn on_commit_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if k.key == "enter" && (k.modifiers.control || k.modifiers.platform) {
            self.ask_commit(window, cx);
            cx.stop_propagation();
        }
    }

    #[allow(clippy::too_many_lines, reason = "the parts of the form")]
    pub(super) fn render_commit(
        &mut self,
        details: &Rc<Details>,
        theme: &Theme,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let status = &details.status;
        if status.counts().conflicts > 0 {
            // Nothing can be committed: the room goes to the files.
            return div()
                .flex_none()
                .p(px(12.0))
                .border_t_1()
                .border_color(theme.palette.border)
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_muted)
                .child(t(&msg!("git-commit-conflicts"), cx))
                .into_any_element();
        }
        let branch = if status.head.branch.is_empty() {
            t(&msg!("git-header-detached"), cx).to_string()
        } else {
            status.head.branch.clone()
        };
        let identity = &details.identity;
        let known = !identity.name.is_empty() && !identity.email.is_empty();
        let title_len = self.commit.draft.title.trim().chars().count();
        let staged = status.counts().staged > 0;
        let suggest = IconButton::new(
            "git-commit-suggest",
            IconName::Sparkles,
            msg!("git-commit-suggest"),
        )
        .size(ButtonSize::Sm)
        .variant(ButtonVariant::Ghost)
        .loading(self.commit.suggesting)
        .disabled(!staged || self.index.provisional || self.commit.suggesting || self.commit.committing)
        .on_click(cx.listener(|this, _, window, cx| this.suggest_message(window, cx)));
        let label = if self.commit.amend {
            msg!("git-commit-amendButton", branch = branch)
        } else {
            msg!("git-commit-button", branch = branch)
        };
        let author: AnyElement = if known {
            faint(
                t(
                    &msg!(
                        "git-commit-author",
                        name = identity.name.clone(),
                        email = identity.email.clone()
                    ),
                    cx,
                ),
                theme,
            )
            .flex_1()
            .truncate()
            .into_any_element()
        } else {
            div()
                .flex_1()
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.warning)
                .child(t(&msg!("git-commit-noIdentity"), cx))
                .into_any_element()
        };
        let d = details.clone();
        let warnings: Vec<AnyElement> = self
            .commit
            .warnings
            .iter()
            .map(|w| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.warning)
                    .child(Icon::new(IconName::AlertTriangle).size(IconSize::Xs))
                    .child(t(&Self::warning_text(w, cx), cx))
                    .into_any_element()
            })
            .collect();
        let form = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(8.0))
            .child(
                div().flex().items_center().gap(px(6.0)).child(author).child(
                    Button::new(
                        "git-identity",
                        if known {
                            msg!("git-commit-change")
                        } else {
                            msg!("git-commit-setIdentity")
                        },
                    )
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |this, _, window, cx| this.open_identity(&d, window, cx))),
                ),
            )
            .children(signing(details.signing).map(|(said, fails)| {
                let color = if fails {
                    theme.palette.warning
                } else {
                    theme.palette.text_faint
                };
                let icon = if fails {
                    IconName::AlertTriangle
                } else {
                    IconName::ShieldCheck
                };
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(text_px(text::XS.size))
                    .text_color(color)
                    .child(Icon::new(icon).size(IconSize::Xs).color(color))
                    .child(div().flex_1().min_w_0().child(t(&said, cx)))
            }))
            .when(details.protected, |el| {
                el.child(
                    div()
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.warning)
                        .child(t(
                            &msg!("git-commit-protected", branch = status.head.branch.clone()),
                            cx,
                        )),
                )
            })
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(4.0))
                    .child(div().flex_1().min_w_0().child(self.commit.title.clone()))
                    .child(suggest),
            )
            .when(title_len > TITLE_SOFT, |el| {
                let color = if title_len > TITLE_MAX {
                    theme.palette.danger
                } else {
                    theme.palette.warning
                };
                el.child(div().text_size(text_px(text::XS.size)).text_color(color).child(t(
                    &msg!("git-commit-counter", soft = TITLE_SOFT, max = TITLE_MAX),
                    cx,
                )))
            })
            .child(self.commit.body.clone())
            .children(self.render_extras(theme, cx))
            .children(warnings)
            .child(
                Checkbox::new("git-amend", msg!("git-commit-amend"), self.commit.amend)
                    .disabled(status.head.unborn)
                    .on_change({
                        let this = cx.entity().downgrade();
                        move |on, _, cx| {
                            let _ = this.update(cx, |this, cx| {
                                this.commit.amend = on;
                                cx.notify();
                            });
                        }
                    }),
            )
            .when(self.commit.amend && head_in_upstream(status), |el| {
                el.child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(6.0))
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.warning)
                        .child(Icon::new(IconName::AlertTriangle).size(IconSize::Xs))
                        .child(div().flex_1().min_w_0().child(t(
                            &msg!("git-commit-amendPushed", upstream = status.upstream.clone()),
                            cx,
                        ))),
                )
            })
            .child(
                Button::new("git-commit-button", label)
                    .variant(ButtonVariant::Primary)
                    .icon(IconName::GitCommitHorizontal)
                    .disabled(!self.can_commit(details))
                    .loading(self.commit.committing)
                    .on_click(cx.listener(|this, _, window, cx| this.ask_commit(window, cx))),
            )
            .children(Self::undo_line(details, theme, cx))
            .when_some(self.commit.output.clone(), |el, output| {
                el.child(faint(t(&msg!("git-commit-failedOutput"), cx), theme))
                    .child(
                        div()
                            .max_h(px(120.0))
                            .p(px(6.0))
                            .rounded(px(4.0))
                            .bg(theme.palette.bg_subtle)
                            .font(nexora_ui::fonts::mono())
                            .text_size(text_px(text::XS2.size))
                            .text_color(theme.palette.text_muted)
                            .overflow_hidden()
                            .child(output),
                    )
            });
        // It scrolls when the window is too low for it.
        div()
            .id("git-commit")
            .on_key_down(cx.listener(Self::on_commit_key))
            .min_h_0()
            .border_t_1()
            .border_color(theme.palette.border)
            .overflow_y_scroll()
            .child(form)
            .scrollbar()
            .into_any_element()
    }
}

/// Whether the last commit is already in the upstream branch: amending it
/// rewrites a commit others may have.
fn head_in_upstream(status: &nexora_git::Status) -> bool {
    !status.upstream.is_empty() && !status.head.unborn && status.ahead_behind.is_some_and(|a| a.ahead == 0)
}

impl GitView {
    /// The last commit, when it is not pushed yet, with Undo.
    fn undo_line(details: &Details, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let last = details.last_commit.as_ref()?;
        let status = &details.status;
        let unpushed = status.upstream.is_empty() || status.ahead_behind.is_some_and(|a| a.ahead > 0);
        if !unpushed || status.head.detached {
            return None;
        }
        let subject = last.subject.clone();
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    faint(
                        t(&msg!("git-commit-lastUnpushed", subject = subject.clone()), cx),
                        theme,
                    )
                    .flex_1()
                    .min_w_0()
                    .truncate(),
                )
                .child(
                    Button::new("git-commit-undo", msg!("git-commit-undo"))
                        .size(ButtonSize::Xs)
                        .variant(ButtonVariant::Ghost)
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.ask_undo(&subject, window, cx)),
                        ),
                )
                .into_any_element(),
        )
    }
}

/// What to say of the signature of the next commits, and whether it makes
/// them fail.
fn signing(signing: nexora_git::Signing) -> Option<(Msg, bool)> {
    use nexora_git::{Signing, SigningFormat};
    match signing {
        Signing::Off => None,
        Signing::On(SigningFormat::Gpg) => Some((msg!("git-commit-signedGpg"), false)),
        Signing::On(SigningFormat::Ssh) => Some((msg!("git-commit-signedSsh"), false)),
        Signing::On(SigningFormat::X509) => Some((msg!("git-commit-signedX509"), false)),
        Signing::NoKey(_) => Some((msg!("git-commit-signedNoKey"), true)),
    }
}

/// The identity dialog closed.
#[derive(Clone, Copy, Debug)]
pub struct IdentityClosed;

/// Sets the name and e-mail address of the commits, for this repository or
/// for every repository.
pub struct IdentityDialog {
    service: GitService,
    project: String,
    name: Entity<TextField>,
    email: Entity<TextField>,
    global: bool,
    saving: bool,
    cancel: FocusHandle,
    save: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for IdentityDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IdentityDialog").finish_non_exhaustive()
    }
}

impl EventEmitter<IdentityClosed> for IdentityDialog {}

impl IdentityDialog {
    fn new(
        service: GitService,
        project: String,
        current: &Identity,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = |label: Msg, value: &str, window: &mut Window, cx: &mut Context<Self>| {
            let value = value.to_string();
            cx.new(|cx| {
                let mut f = TextField::new(label, Text::data(""), window, cx);
                f.set_text(&value, window, cx);
                f
            })
        };
        let name = field(msg!("git-identity-name"), &current.name, window, cx);
        let email = field(msg!("git-identity-email"), &current.email, window, cx);
        let subscriptions = vec![
            cx.subscribe(&name, |_, _, _: &Changed, cx| cx.notify()),
            cx.subscribe(&email, |_, _, _: &Changed, cx| cx.notify()),
            cx.subscribe_in(&email, window, |this: &mut Self, _, _: &Submitted, window, cx| {
                this.submit(window, cx);
            }),
        ];
        let (cancel, save) = (cx.focus_handle(), cx.focus_handle());
        let first = name.focus_handle(cx);
        dialog::open(
            vec![
                first.clone(),
                email.focus_handle(cx),
                cancel.clone(),
                save.clone(),
            ],
            window,
            cx,
        );
        window.focus(&first, cx);
        Self {
            service,
            project,
            name,
            email,
            global: current.name.is_empty() && current.email.is_empty(),
            saving: false,
            cancel,
            save,
            _subscriptions: subscriptions,
        }
    }

    fn close(window: &mut Window, cx: &mut Context<Self>) {
        dialog::close(window, cx);
        cx.emit(IdentityClosed);
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let identity = Identity {
            name: self.name.read(cx).text(cx).trim().to_string(),
            email: self.email.read(cx).text(cx).trim().to_string(),
        };
        if self.saving || identity.name.is_empty() || identity.email.is_empty() {
            return;
        }
        self.saving = true;
        let (service, project, global) = (self.service.clone(), self.project.clone(), self.global);
        let task = cx.background_spawn(async move { service.set_identity(&project, &identity, global) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.saving = false;
                match result {
                    Ok(()) => Self::close(window, cx),
                    Err(e) => super::notify(Err(e), None, cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for IdentityDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let empty =
            self.name.read(cx).text(cx).trim().is_empty() || self.email.read(cx).text(cx).trim().is_empty();
        let this = cx.entity().downgrade();
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("identity-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(|_, _, window, cx| Self::close(window, cx))),
            )
            .child(
                Button::new("identity-save", msg!("git-identity-save"))
                    .variant(ButtonVariant::Primary)
                    .disabled(empty)
                    .loading(self.saving)
                    .track_focus(&self.save)
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            );
        let global = self.global;
        Dialog::new(msg!("git-identity-title"))
            .description(msg!("git-identity-description"))
            .size(DialogSize::Sm)
            .body(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(Field::new(msg!("git-identity-name"), self.name.clone()))
                    .child(Field::new(msg!("git-identity-email"), self.email.clone()))
                    .child(
                        Switch::new("identity-global", msg!("git-identity-global"), global).on_change({
                            let this = this.clone();
                            move |on, _, cx| {
                                let _ = this.update(cx, |d, cx| {
                                    d.global = on;
                                    cx.notify();
                                });
                            }
                        }),
                    ),
            )
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |_, cx| Self::close(window, cx));
            })
    }
}
