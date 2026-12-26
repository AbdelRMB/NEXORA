//! Modal dialogs. The rest of the window is inert while one is open, Tab
//! stays inside it, Escape and the close button dismiss it, and the focus
//! goes back to the element that opened it.
//!
//! [`Dialog`] draws a dialog whose content the view owns; the view registers
//! its focusable elements with [`open`] and calls [`close`]. [`ConfirmDialog`]
//! is a complete confirmation before an irreversible operation.

use std::rc::Rc;

use crate::scroll::Scrollable as _;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_i18n::{Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::layers::{self, FocusTrap, Modals};
use nexora_ui::scale::px;
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{radius, text};

use crate::IconName;
use crate::button::{Button, ButtonSize, ButtonVariant, IconButton};
use crate::input::TextField;
use crate::style::{text_size, theme, tr};

/// The width of a dialog.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DialogSize {
    /// 400 px.
    Sm,
    /// 520 px.
    #[default]
    Md,
    /// 720 px.
    Lg,
}

impl DialogSize {
    fn width(self) -> f32 {
        match self {
            DialogSize::Sm => 400.0,
            DialogSize::Md => 520.0,
            DialogSize::Lg => 720.0,
        }
    }
}

/// Where the pointer was when the last dialog opened.
struct OpenedUnder(Option<gpui::Point<gpui::Pixels>>);

impl gpui::Global for OpenedUnder {}

/// Whether a dialog opened and the pointer did not move since: what it was
/// over is now behind the dialog.
pub(crate) fn covers_pointer(window: &Window, cx: &App) -> bool {
    cx.try_global::<OpenedUnder>()
        .is_some_and(|o| o.0 == Some(window.mouse_position()))
}

/// Registers an opened dialog: its focusable elements, in Tab order, the
/// first of which gets the focus. The focused element when it opened gets
/// the focus back on [`close`].
pub fn open(handles: Vec<FocusHandle>, window: &mut Window, cx: &mut App) {
    cx.set_global(OpenedUnder(Some(window.mouse_position())));
    let restore = window.focused(cx);
    Modals::push(FocusTrap::new(handles, restore), window, cx);
}

/// Gives the topmost dialog a new Tab order (its content was reordered).
pub fn set_focus_order(handles: Vec<FocusHandle>, cx: &mut App) {
    Modals::set_top_handles(handles, cx);
}

/// Closes the topmost dialog and gives the focus back.
pub fn close(window: &mut Window, cx: &mut App) {
    cx.set_global(OpenedUnder(None));
    Modals::pop(window, cx);
}

/// Dismissal of a dialog (Escape, close button).
pub type OnClose = Rc<dyn Fn(&mut Window, &mut App)>;

/// A modal dialog: title, optional description, content and footer.
#[derive(IntoElement)]
pub struct Dialog {
    title: Text,
    description: Option<Text>,
    size: DialogSize,
    body: Option<AnyElement>,
    footer: Option<AnyElement>,
    close_focus: Option<FocusHandle>,
    on_close: Option<OnClose>,
}

impl std::fmt::Debug for Dialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Dialog")
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

impl Dialog {
    /// A dialog titled `title`.
    #[must_use]
    pub fn new(title: impl Into<Text>) -> Self {
        Self {
            title: title.into(),
            description: None,
            size: DialogSize::Md,
            body: None,
            footer: None,
            close_focus: None,
            on_close: None,
        }
    }

    /// A line below the title.
    #[must_use]
    pub fn description(mut self, description: impl Into<Text>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// The width.
    #[must_use]
    pub fn size(mut self, size: DialogSize) -> Self {
        self.size = size;
        self
    }

    /// The content (scrolls when too tall).
    #[must_use]
    pub fn body(mut self, body: impl IntoElement) -> Self {
        self.body = Some(body.into_any_element());
        self
    }

    /// The buttons, aligned right.
    #[must_use]
    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }

    /// Dismisses the dialog on Escape (and with the close button, if shown).
    #[must_use]
    pub fn on_close(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }

    /// Shows a close button in the header; `focus` is its handle, to put in
    /// the focus trap.
    #[must_use]
    pub fn close_button(mut self, focus: &FocusHandle) -> Self {
        self.close_focus = Some(focus.clone());
        self
    }
}

impl RenderOnce for Dialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let title = tr(&self.title, cx);
        let scrim = gpui::black().opacity(if theme.mode == nexora_ui::theme::Mode::Dark {
            0.6
        } else {
            0.35
        });
        let escape = self.on_close.clone();
        let close = self.on_close.zip(self.close_focus).map(|(handler, focus)| {
            IconButton::new("dialog-close", IconName::X, msg!("ui-dialog-close"))
                .size(ButtonSize::Xs)
                .no_tooltip()
                .track_focus(&focus)
                .on_click(move |_, window, cx| handler(window, cx))
        });
        let focus = window.use_keyed_state("dialog-focus", cx, |_, cx| cx.focus_handle());
        let focus = focus.read(cx).clone();
        Modals::draw(&focus, window, cx);
        let panel = div()
            .id("dialog")
            .track_focus(&focus)
            // It only bounds Tab: a click beside its elements leaves them the
            // focus.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .accessible(Role::Dialog, title.clone())
            .occlude()
            .flex()
            .flex_col()
            .w(px(self.size.width()))
            .max_w_full()
            .max_h(gpui::relative(0.85))
            .rounded(px(radius::LG))
            .border_1()
            .border_color(theme.palette.border)
            .bg(theme.palette.bg_elevated)
            .shadow_xl()
            .text_color(theme.palette.text)
            .when_some(escape, |d, handler| {
                d.on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        handler(window, cx);
                    }
                })
            })
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(12.0))
                    .px(px(16.0))
                    .pt(px(14.0))
                    .pb(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                text_size(div(), text::BASE)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .when_some(self.description, |d, desc| {
                                d.child(
                                    text_size(div(), text::SM)
                                        .mt(px(2.0))
                                        .text_color(theme.palette.text_muted)
                                        .child(tr(&desc, cx)),
                                )
                            }),
                    )
                    .when_some(close, ParentElement::child),
            )
            .when_some(self.body, |d, body| {
                d.child(
                    div()
                        .id("dialog-body")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .px(px(16.0))
                        .pb(px(16.0))
                        .child(body)
                        .scrollbar(),
                )
            })
            .when_some(self.footer, |d, footer| {
                d.child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.0))
                        .px(px(16.0))
                        .py(px(10.0))
                        .border_t_1()
                        .border_color(theme.palette.border)
                        .child(footer),
                )
            });
        layers::modal(window, scrim, panel)
    }
}

/// The answer of a confirmation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmOutcome {
    /// The operation is confirmed.
    Confirmed,
    /// Cancelled (button, Escape).
    Cancelled,
}

/// A confirmation before an irreversible operation: what will happen, an
/// optional text to type (a branch name…), Cancel focused first. It opens
/// itself when created and closes when it answers; the view drops it then.
pub struct ConfirmDialog {
    title: Text,
    description: Option<Text>,
    consequences: Vec<Text>,
    confirm_label: Text,
    confirmation: Option<SharedString>,
    danger: bool,
    field: Option<Entity<TextField>>,
    typed: String,
    options: [Option<(Text, bool)>; 2],
    option_focus: [FocusHandle; 2],
    cancel_focus: FocusHandle,
    confirm_focus: FocusHandle,
    answered: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for ConfirmDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfirmDialog")
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<ConfirmOutcome> for ConfirmDialog {}

/// How a [`ConfirmDialog`] is built.
#[derive(Clone, Debug)]
pub struct Confirmation {
    /// The question.
    pub title: Text,
    /// A sentence below it.
    pub description: Option<Text>,
    /// What will happen, one item each.
    pub consequences: Vec<Text>,
    /// The label of the confirm button.
    pub confirm_label: Text,
    /// A text to type before the button is enabled.
    pub confirmation_text: Option<SharedString>,
    /// Destructive (red button); default true.
    pub danger: bool,
    /// A checkbox below the consequences and its initial state; read it
    /// with [`ConfirmDialog::option_checked`] once confirmed.
    pub option: Option<(Text, bool)>,
    /// A second checkbox, read with [`ConfirmDialog::other_checked`].
    pub other: Option<(Text, bool)>,
}

impl Confirmation {
    /// A destructive confirmation titled `title`, confirmed by `confirm_label`.
    #[must_use]
    pub fn new(title: impl Into<Text>, confirm_label: impl Into<Text>) -> Self {
        Self {
            title: title.into(),
            description: None,
            consequences: Vec::new(),
            confirm_label: confirm_label.into(),
            confirmation_text: None,
            danger: true,
            option: None,
            other: None,
        }
    }
}

impl ConfirmDialog {
    /// Opens a confirmation.
    pub fn new(spec: Confirmation, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let cancel_focus = cx.focus_handle();
        let confirm_focus = cx.focus_handle();
        let option_focus = [cx.focus_handle(), cx.focus_handle()];
        let options = [spec.option, spec.other];
        let mut subscriptions = Vec::new();
        let field = spec.confirmation_text.as_ref().map(|text| {
            let label: Text = msg!("ui-confirm-typeToConfirm", text = text.to_string()).into();
            let field = cx.new(|cx| TextField::new(label, Text::data(""), window, cx));
            subscriptions.push(cx.subscribe(&field, |this: &mut Self, _, e: &Changed, cx| {
                this.typed.clone_from(&e.0);
                cx.notify();
            }));
            subscriptions.push(cx.subscribe_in(
                &field,
                window,
                |this: &mut Self, _, _: &Submitted, window, cx| {
                    if !this.blocked() {
                        this.answer(ConfirmOutcome::Confirmed, window, cx);
                    }
                },
            ));
            field
        });
        let mut handles = Vec::new();
        if let Some(field) = &field {
            handles.push(field.focus_handle(cx));
        }
        for (option, focus) in options.iter().zip(&option_focus) {
            if option.is_some() {
                handles.push(focus.clone());
            }
        }
        handles.extend([cancel_focus.clone(), confirm_focus.clone()]);
        open(handles, window, cx);
        window.focus(&cancel_focus, cx);
        Self {
            title: spec.title,
            description: spec.description,
            consequences: spec.consequences,
            confirm_label: spec.confirm_label,
            confirmation: spec.confirmation_text,
            danger: spec.danger,
            field,
            typed: String::new(),
            options,
            option_focus,
            cancel_focus,
            confirm_focus,
            answered: false,
            _subscriptions: subscriptions,
        }
    }

    /// The state of the checkbox of [`Confirmation::option`] (false without
    /// one).
    #[must_use]
    pub fn option_checked(&self) -> bool {
        self.checked(0)
    }

    /// The state of the checkbox of [`Confirmation::other`] (false without
    /// one).
    #[must_use]
    pub fn other_checked(&self) -> bool {
        self.checked(1)
    }

    fn checked(&self, n: usize) -> bool {
        self.options[n].as_ref().is_some_and(|(_, checked)| *checked)
    }

    /// Whether the text to type is still missing.
    #[must_use]
    pub fn blocked(&self) -> bool {
        self.confirmation
            .as_ref()
            .is_some_and(|t| self.typed != t.as_ref())
    }

    /// Answers once: closes the dialog and emits the outcome.
    pub fn answer(&mut self, outcome: ConfirmOutcome, window: &mut Window, cx: &mut Context<Self>) {
        if self.answered || (outcome == ConfirmOutcome::Confirmed && self.blocked()) {
            return;
        }
        self.answered = true;
        close(window, cx);
        cx.emit(outcome);
    }
}

impl Render for ConfirmDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let blocked = self.blocked();
        let cancel = cx.listener(|this, _, window, cx| this.answer(ConfirmOutcome::Cancelled, window, cx));
        let confirm = cx.listener(|this, _, window, cx| this.answer(ConfirmOutcome::Confirmed, window, cx));
        let body = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                text_size(div(), text::SM)
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .text_color(theme.palette.text_muted)
                    .when_some(self.description.as_ref(), |d, desc| d.child(tr(desc, cx)))
                    .children(
                        self.consequences
                            .iter()
                            .map(|c| {
                                // A long consequence wraps inside the dialog.
                                div()
                                    .flex()
                                    .gap(px(6.0))
                                    .child(div().flex_none().child("•"))
                                    .child(div().flex_1().min_w_0().child(tr(c, cx)))
                            })
                            .collect::<Vec<_>>(),
                    ),
            )
            .when_some(self.field.clone(), |d, field| {
                let label = msg!(
                    "ui-confirm-typeToConfirm",
                    text = self.confirmation.clone().unwrap_or_default().to_string()
                );
                d.child(crate::field::Field::new(label, field))
            })
            .children(self.options.iter().enumerate().filter_map(|(n, option)| {
                let (label, checked) = option.clone()?;
                let this = cx.entity().downgrade();
                let id = ["confirm-option", "confirm-other"][n];
                Some(
                    crate::choice::Checkbox::new(id, label, checked)
                        .track_focus(&self.option_focus[n])
                        .on_change(move |value, _, cx| {
                            let _ = this.update(cx, |d, cx| {
                                if let Some(option) = d.options[n].as_mut() {
                                    option.1 = value;
                                }
                                cx.notify();
                            });
                        }),
                )
            }));
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("confirm-cancel", msg!("ui-confirm-cancel"))
                    .track_focus(&self.cancel_focus)
                    .on_click(cancel),
            )
            .child(
                Button::new("confirm-ok", self.confirm_label.clone())
                    .variant(if self.danger {
                        ButtonVariant::Danger
                    } else {
                        ButtonVariant::Primary
                    })
                    .disabled(blocked)
                    .track_focus(&self.confirm_focus)
                    .on_click(confirm),
            );
        let this = cx.entity().downgrade();
        Dialog::new(self.title.clone())
            .size(DialogSize::Sm)
            .body(body)
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.answer(ConfirmOutcome::Cancelled, window, cx));
            })
    }
}
