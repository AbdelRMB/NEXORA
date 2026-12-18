//! Asks the user before a command runs: the exact command, its folder and
//! shell, where it runs.

use gpui::{
    Context, EventEmitter, FocusHandle, IntoElement, ParentElement, Render, Styled, Window, div,
    prelude::FluentBuilder,
};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::choice::{Choice, RadioGroup};
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::{Button, ButtonVariant};

/// What the user answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consent {
    /// Not run.
    Cancelled,
    /// Run now.
    Run {
        /// Don't ask again for this text.
        remember: bool,
        /// In the active terminal instead of a new one.
        active: bool,
    },
}

/// What the dialog shows.
#[derive(Clone, Debug)]
pub struct ConsentSpec {
    /// Name of the command.
    pub name: String,
    /// The exact command.
    pub command: String,
    /// The folder it runs in.
    pub folder: String,
    /// The shell.
    pub shell: Msg,
    /// It comes from the project files (never remembered).
    pub detected: bool,
    /// A terminal is active: it can run there.
    pub can_use_active: bool,
}

/// The consent dialog. It opens itself when created.
pub struct ConsentDialog {
    spec: ConsentSpec,
    active: bool,
    cancel: FocusHandle,
    run: FocusHandle,
    remember: FocusHandle,
    answered: bool,
}

impl std::fmt::Debug for ConsentDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConsentDialog")
            .field("name", &self.spec.name)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<Consent> for ConsentDialog {}

impl ConsentDialog {
    /// Opens the dialog, the focus on Cancel.
    pub fn new(spec: ConsentSpec, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (cancel, run, remember) = (cx.focus_handle(), cx.focus_handle(), cx.focus_handle());
        let mut order = vec![cancel.clone(), run.clone()];
        if !spec.detected {
            order.push(remember.clone());
        }
        dialog::open(order, window, cx);
        window.focus(&cancel, cx);
        Self {
            spec,
            active: false,
            cancel,
            run,
            remember,
            answered: false,
        }
    }

    fn answer(&mut self, consent: Consent, window: &mut Window, cx: &mut Context<Self>) {
        if self.answered {
            return;
        }
        self.answered = true;
        dialog::close(window, cx);
        cx.emit(consent);
    }
}

impl Render for ConsentDialog {
    #[allow(clippy::too_many_lines, reason = "one layout, read top to bottom")]
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let row = |label: Msg, value: Text| {
            div()
                .flex()
                .gap(px(12.0))
                .text_size(text_px(text::SM.size))
                .child(
                    div()
                        .w(px(96.0))
                        .flex_shrink_0()
                        .text_color(theme.palette.text_muted)
                        .child(nexora_ui::i18n::t(&label, cx)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(nexora_widgets::style::tr(&value, cx)),
                )
        };
        let active = self.active;
        let this = cx.entity().downgrade();
        let description = if self.spec.detected {
            msg!("terminal-consent-suggestion")
        } else {
            msg!("terminal-consent-first")
        };
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("consent-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.answer(Consent::Cancelled, window, cx);
                    })),
            )
            .when(!self.spec.detected, |d| {
                d.child(
                    Button::new("consent-remember", msg!("terminal-consent-runRemember"))
                        .variant(ButtonVariant::Secondary)
                        .track_focus(&self.remember)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.answer(
                                Consent::Run {
                                    remember: true,
                                    active,
                                },
                                window,
                                cx,
                            );
                        })),
                )
            })
            .child(
                Button::new("consent-run", msg!("terminal-consent-run"))
                    .variant(ButtonVariant::Primary)
                    .track_focus(&self.run)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.answer(
                            Consent::Run {
                                remember: false,
                                active,
                            },
                            window,
                            cx,
                        );
                    })),
            );
        let body = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(px(radius::MD))
                    .bg(theme.palette.bg)
                    .border_1()
                    .border_color(theme.palette.border)
                    .font(nexora_ui::fonts::mono())
                    .text_size(text_px(text::SM.size))
                    .child(self.spec.command.clone()),
            )
            .child(row(
                msg!("terminal-consent-folder"),
                Text::data(self.spec.folder.clone()),
            ))
            .child(row(
                msg!("terminal-consent-shell"),
                self.spec.shell.clone().into(),
            ))
            .when(self.spec.can_use_active, |d| {
                d.child(
                    RadioGroup::new(
                        "consent-where",
                        msg!("terminal-consent-where"),
                        vec![
                            Choice::new("new", msg!("terminal-consent-newTerminal")),
                            Choice::new("active", msg!("terminal-consent-activeTerminal")),
                        ],
                        if active { "active" } else { "new" },
                    )
                    .on_change(move |value, _, cx| {
                        let _ = this.update(cx, |d, cx| {
                            d.active = value.as_ref() == "active";
                            cx.notify();
                        });
                    }),
                )
            });
        let this = cx.entity().downgrade();
        Dialog::new(msg!("terminal-consent-title", name = self.spec.name.clone()))
            .description(description)
            .size(DialogSize::Md)
            .body(body)
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.answer(Consent::Cancelled, window, cx));
            })
    }
}
