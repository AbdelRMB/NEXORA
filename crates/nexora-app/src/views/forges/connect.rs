//! The accounts of the forges: those connected, and how to add one. The
//! user brings an OAuth application of their own, which only reads.

use gpui::{
    AnyElement, App, AppContext, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString, Styled,
    Subscription, Window, div,
};
use nexora_core::{AppError, ErrorCode};
use nexora_forges::{Account, Approval, Forges, Kind};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

/// The dialog was closed; whether an account was added or removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct AccountsClosed(pub bool);

/// The accounts, and a form. It opens itself when created.
pub(super) struct AccountsDialog {
    forges: Forges,
    accounts: Vec<Account>,
    kind: Entity<Select>,
    host: Entity<TextField>,
    /// The application of GitLab, or the key of the consumer of Bitbucket.
    app: Entity<TextField>,
    secret: Entity<TextField>,
    approval: Option<Approval>,
    busy: bool,
    error: Option<AppError>,
    changed: bool,
    closed: bool,
    /// Help, connect, close.
    focus: [FocusHandle; 3],
    subscriptions: Vec<Subscription>,
}

impl EventEmitter<AccountsClosed> for AccountsDialog {}

impl AccountsDialog {
    /// `about`: the forge and the server of the repository shown.
    pub(super) fn new(
        forges: Forges,
        about: Option<(Kind, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (kind, server) = about.unwrap_or_else(|| (Kind::GitLab, Kind::GitLab.public().to_string()));
        let server = if kind == Kind::GitLab {
            server
        } else {
            Kind::GitLab.public().to_string()
        };
        let options =
            [Kind::GitLab, Kind::Bitbucket].map(|k| SelectOption::new(k.id(), Text::data(k.name())));
        let kinds = cx.new(|cx| {
            let value = Some(kind.id().into());
            Select::new("forge-kind", msg!("forges-kind"), options.to_vec(), value, cx)
        });
        let field = |name: Msg, value: &str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut field = TextField::new(name, Text::data(""), window, cx);
                field.set_text(value, window, cx);
                field
            })
        };
        let mut this = Self {
            forges,
            accounts: Vec::new(),
            kind: kinds,
            host: field(msg!("forges-host"), &server, window, cx),
            app: field(msg!("forges-app"), "", window, cx),
            secret: cx.new(|cx| TextField::masked(msg!("forges-secret"), Text::data(""), window, cx)),
            approval: None,
            busy: false,
            error: None,
            changed: false,
            closed: false,
            focus: std::array::from_fn(|_| cx.focus_handle()),
            subscriptions: Vec::new(),
        };
        this.subscriptions.push(
            cx.subscribe(&this.kind, |this: &mut Self, _, _: &SelectChanged, cx| {
                this.error = None;
                dialog::set_focus_order(this.focus_order(cx), cx);
                cx.notify();
            }),
        );
        for field in [&this.host, &this.app, &this.secret] {
            this.subscriptions
                .push(cx.subscribe(field, |this: &mut Self, _, _: &Changed, cx| {
                    this.error = None;
                    cx.notify();
                }));
            this.subscriptions.push(cx.subscribe_in(
                field,
                window,
                |this: &mut Self, _, _: &Submitted, window, cx| this.connect(window, cx),
            ));
        }
        dialog::open(this.focus_order(cx), window, cx);
        this.load(cx);
        this
    }

    fn chosen(&self, cx: &App) -> Kind {
        let value = self.kind.read(cx).value();
        value.and_then(|v| Kind::from_id(v)).unwrap_or(Kind::GitLab)
    }

    fn focus_order(&self, cx: &App) -> Vec<FocusHandle> {
        let [help, connect, close] = self.focus.clone();
        let mut order = vec![self.kind.focus_handle(cx)];
        match self.chosen(cx) {
            Kind::GitLab => order.extend([self.host.focus_handle(cx), self.app.focus_handle(cx)]),
            Kind::Bitbucket => order.extend([self.app.focus_handle(cx), self.secret.focus_handle(cx)]),
        }
        order.extend([help, connect, close]);
        order
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let forges = self.forges.clone();
        let task = cx.background_spawn(async move { forges.accounts() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(list) => this.accounts = list,
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed {
            return;
        }
        self.closed = true;
        if let Some(approval) = self.approval.take() {
            self.forges.give_up(&approval.id);
        }
        dialog::close(window, cx);
        cx.emit(AccountsClosed(self.changed));
    }

    fn disconnect(&mut self, host: String, cx: &mut Context<Self>) {
        let forges = self.forges.clone();
        let task = cx.background_spawn(async move { forges.disconnect(&host) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.changed = true;
                this.error = result.err();
                this.load(cx);
            });
        })
        .detach();
    }

    fn connected(&mut self, account: &Account, cx: &mut Context<Self>) {
        self.changed = true;
        Toasts::success(
            msg!("forges-connected", name = account.host.clone()),
            ToastOptions::default(),
            cx,
        );
        self.load(cx);
    }

    fn connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.approval.is_some() {
            return;
        }
        self.busy = true;
        self.error = None;
        let read = |field: &Entity<TextField>| field.read(cx).text(cx).to_string();
        let (host, app, secret) = (read(&self.host), read(&self.app), read(&self.secret));
        let forges = self.forges.clone();
        match self.chosen(cx) {
            Kind::GitLab => {
                let task = cx.background_spawn(async move { forges.approve(&host, &app) });
                cx.spawn(async move |this, cx| {
                    let result = task.await;
                    let _ = this.update(cx, |this, cx| {
                        this.busy = false;
                        match result {
                            Ok(approval) if this.closed => this.forges.give_up(&approval.id),
                            Ok(approval) => this.wait(approval, cx),
                            Err(e) => this.error = Some(e),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            Kind::Bitbucket => {
                let task = cx.background_spawn(async move { forges.connect_bitbucket(&app, &secret) });
                cx.spawn_in(window, async move |this, cx| {
                    let result = task.await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.busy = false;
                        match result {
                            Ok(account) => {
                                this.secret.update(cx, |f, cx| f.set_text("", window, cx));
                                this.connected(&account, cx);
                            }
                            Err(e) => this.error = Some(e),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }

    fn wait(&mut self, approval: Approval, cx: &mut Context<Self>) {
        let (forges, id) = (self.forges.clone(), approval.id.clone());
        self.approval = Some(approval);
        let asked = id.clone();
        let task = cx.background_spawn(async move { forges.wait(&asked) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.approval.as_ref().is_some_and(|a| a.id == id) {
                    this.approval = None;
                }
                match result {
                    Ok(account) => this.connected(&account, cx),
                    Err(e) if e.code() == ErrorCode::Cancelled => {}
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn accounts(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let p = theme.palette;
        if self.accounts.is_empty() {
            return None;
        }
        let rows = self.accounts.iter().map(|a| {
            let host = a.host.clone();
            div()
                .id(SharedString::from(format!("forge-account-{host}")))
                .accessible(Role::ListItem, format!("{host} {}", a.login))
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(12.0))
                .py(px(6.0))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(a.host.clone()))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(p.text_muted)
                        .child(a.login.clone()),
                )
                .child(
                    Button::new(
                        SharedString::from(format!("forge-disconnect-{host}")),
                        msg!("forges-disconnect"),
                    )
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |this, _, _, cx| this.disconnect(host.clone(), cx))),
                )
        });
        let list = div()
            .id("forge-accounts")
            .accessible(Role::List, t(&msg!("forges-accounts"), cx))
            .flex()
            .flex_col()
            .rounded(px(6.0))
            .border_1()
            .border_color(p.border)
            .text_size(text_px(text::SM.size))
            .children(rows);
        Some(list.into_any_element())
    }

    /// What is wrong with a field, said under it.
    fn wrong(&self, field: &str) -> Option<Text> {
        let e = self.error.as_ref()?;
        let same = e.params().get("field").is_some_and(|f| f == field);
        same.then(|| match field {
            "host" => msg!("forges-wrongHost").into(),
            _ => msg!("forges-wrong").into(),
        })
    }

    fn form(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let kind = self.chosen(cx);
        let (help, page) = match kind {
            Kind::GitLab => {
                let host = self.host.read(cx).text(cx).trim().to_string();
                let host = host
                    .trim_start_matches("https://")
                    .trim_end_matches('/')
                    .to_string();
                (
                    msg!("forges-helpGitlab"),
                    format!("https://{host}/-/user_settings/applications"),
                )
            }
            Kind::Bitbucket => (
                msg!("forges-helpBitbucket"),
                "https://support.atlassian.com/bitbucket-cloud/docs/use-oauth-on-bitbucket-cloud/"
                    .to_string(),
            ),
        };
        let mut form = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(Field::new(msg!("forges-kind"), self.kind.clone()));
        form = match kind {
            Kind::GitLab => form
                .child(Field::new(msg!("forges-host"), self.host.clone()).error(self.wrong("host")))
                .child(Field::new(msg!("forges-app"), self.app.clone()).error(self.wrong("app"))),
            Kind::Bitbucket => form
                .child(Field::new(msg!("forges-key"), self.app.clone()).error(self.wrong("key")))
                .child(Field::new(msg!("forges-secret"), self.secret.clone()).error(self.wrong("secret"))),
        };
        form.child(
            div()
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.text_muted)
                .child(t(&help, cx)),
        )
        .child(
            div().flex().child(
                Button::new("forge-help", msg!("forges-help"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .icon(IconName::ExternalLink)
                    .track_focus(&self.focus[0])
                    .on_click(move |_, _, cx| cx.open_url(&page)),
            ),
        )
        .into_any_element()
    }

    /// The code to enter in the browser.
    fn code(approval: &Approval, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let (code, url) = (approval.code.clone(), approval.url.clone());
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.0))
            .py(px(8.0))
            .child(
                div()
                    .text_size(text_px(text::SM.size))
                    .text_color(theme.palette.text_muted)
                    .child(t(&msg!("forges-enterCode"), cx)),
            )
            .child(
                div()
                    .id("forge-code")
                    .accessible(Role::Status, code.clone())
                    .font(nexora_ui::fonts::mono())
                    .text_size(text_px(28.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(code.clone()),
            )
            .child(
                Button::new("forge-code-open", msg!("forges-copyAndOpen"))
                    .variant(ButtonVariant::Primary)
                    .icon(IconName::Copy)
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
                        cx.open_url(&url);
                    }),
            )
            .into_any_element()
    }
}

impl Render for AccountsDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        let error = self
            .error
            .as_ref()
            .filter(|e| !e.params().contains_key("field"))
            .map(|e| {
                let said = t(&Msg::error(e), cx);
                div()
                    .id("forge-error")
                    .accessible(Role::Alert, said.clone())
                    .text_size(text_px(text::SM.size))
                    .text_color(theme.palette.danger)
                    .child(said)
            });
        let main = match &self.approval {
            Some(approval) => Self::code(approval, &theme, cx),
            None => self.form(&theme, cx),
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .children(self.accounts(&theme, cx))
            .child(main)
            .children(error);
        let [_, connect, close] = &self.focus;
        let footer = div()
            .flex()
            .flex_1()
            .justify_end()
            .gap(px(8.0))
            .child(
                Button::new("forge-close", msg!("forges-close"))
                    .variant(ButtonVariant::Ghost)
                    .track_focus(close)
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
            .children(self.approval.is_none().then(|| {
                Button::new("forge-connect", msg!("forges-connect"))
                    .variant(ButtonVariant::Primary)
                    .loading(self.busy)
                    .track_focus(connect)
                    .on_click(cx.listener(|this, _, window, cx| this.connect(window, cx)))
            }));
        Dialog::new(msg!("forges-accounts"))
            .size(DialogSize::Md)
            .description(msg!("forges-accountsHint"))
            .body(body)
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.close(window, cx));
            })
    }
}
