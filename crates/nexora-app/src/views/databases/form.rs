//! The form of a database.

use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement,
    ParentElement, Render, Styled, Subscription, Window, div,
};
use nexora_core::AppError;
use nexora_databases::{Connection, Draft, Kind};
use nexora_i18n::{Msg, Text, msg};
use nexora_secrets::Secret;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::Checkbox;
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::{Button, ButtonVariant, IconName};

use crate::databases::DatabaseService;

/// The form was closed; the connection it saved, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Closed(pub Option<String>);

/// What the form waits for, or was told.
enum Said {
    Nothing,
    Testing,
    Saving,
    Works,
    Failed(AppError),
}

/// Adds or changes a connection. It opens itself when created.
pub(super) struct ConnectionForm {
    service: DatabaseService,
    id: Option<String>,
    kind: Entity<Select>,
    name: Entity<TextField>,
    file: Entity<TextField>,
    host: Entity<TextField>,
    port: Entity<TextField>,
    database: Entity<TextField>,
    user: Entity<TextField>,
    password: Entity<TextField>,
    tls: bool,
    writable: bool,
    said: Said,
    closed: bool,
    /// Browse, encryption, changes, test, cancel, save.
    focus: [FocusHandle; 6],
    subscriptions: Vec<Subscription>,
}

impl EventEmitter<Closed> for ConnectionForm {}

fn chosen(kind: &Entity<Select>, cx: &App) -> Kind {
    kind.read(cx)
        .value()
        .and_then(|v| Kind::from_id(v))
        .unwrap_or(Kind::Sqlite)
}

impl ConnectionForm {
    pub(super) fn new(
        service: DatabaseService,
        connection: Option<Connection>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (id, draft) = match connection {
            Some(c) => (Some(c.id), Some(c.draft)),
            None => (None, None),
        };
        let was = |get: fn(&Draft) -> String| draft.as_ref().map_or_default(get);
        let file = draft.as_ref().is_none_or(|d| d.kind == Kind::Sqlite);
        let field = |name: Msg, hint: Text, value: String, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut field = TextField::new(name, hint, window, cx);
                field.set_text(&value, window, cx);
                field
            })
        };
        let kinds = Kind::ALL.map(|k| SelectOption::new(k.id(), Text::data(k.name())));
        let current = draft.as_ref().map_or(Kind::Sqlite, |d| d.kind);
        let kind = cx.new(|cx| {
            let value = Some(current.id().into());
            Select::new("database-kind", msg!("databases-kind"), kinds.to_vec(), value, cx)
        });
        let none = || Text::data("");
        let database = |yes: bool| {
            if file == yes {
                was(|d| d.database.clone())
            } else {
                String::new()
            }
        };
        let port = draft.as_ref().filter(|d| d.port != 0).map(|d| d.port.to_string());
        let host = if file {
            "localhost".into()
        } else {
            was(|d| d.host.clone())
        };
        let password_hint = if id.is_some() {
            msg!("databases-passwordKept").into()
        } else {
            none()
        };
        let mut this = Self {
            service,
            kind,
            name: field(
                msg!("databases-name"),
                none(),
                was(|d| d.name.clone()),
                window,
                cx,
            ),
            file: field(msg!("databases-file"), none(), database(true), window, cx),
            host: field(msg!("databases-host"), none(), host, window, cx),
            port: field(
                msg!("databases-port"),
                none(),
                port.unwrap_or_default(),
                window,
                cx,
            ),
            database: field(msg!("databases-database"), none(), database(false), window, cx),
            user: field(
                msg!("databases-user"),
                none(),
                was(|d| d.user.clone()),
                window,
                cx,
            ),
            password: cx.new(|cx| TextField::masked(msg!("databases-password"), password_hint, window, cx)),
            tls: draft.as_ref().is_some_and(|d| d.tls),
            writable: draft.as_ref().is_some_and(|d| d.writable),
            id,
            said: Said::Nothing,
            closed: false,
            focus: std::array::from_fn(|_| cx.focus_handle()),
            subscriptions: Vec::new(),
        };
        this.listen(window, cx);
        dialog::open(this.focus_order(cx), window, cx);
        this
    }

    fn listen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut all = vec![cx.subscribe_in(
            &self.kind,
            window,
            |this: &mut Self, kind, _: &SelectChanged, window, cx| {
                // The usual port of the server chosen.
                let port = chosen(kind, cx).port();
                let port = if port == 0 {
                    String::new()
                } else {
                    port.to_string()
                };
                this.port.update(cx, |f, cx| f.set_text(&port, window, cx));
                this.said = Said::Nothing;
                dialog::set_focus_order(this.focus_order(cx), cx);
                cx.notify();
            },
        )];
        for field in self.fields() {
            all.push(cx.subscribe(field, |this: &mut Self, _, _: &Changed, cx| {
                this.said = Said::Nothing;
                cx.notify();
            }));
            all.push(
                cx.subscribe_in(field, window, |this: &mut Self, _, _: &Submitted, window, cx| {
                    this.save(window, cx);
                }),
            );
        }
        self.subscriptions = all;
    }

    fn fields(&self) -> [&Entity<TextField>; 7] {
        [
            &self.name,
            &self.file,
            &self.host,
            &self.port,
            &self.database,
            &self.user,
            &self.password,
        ]
    }

    /// The elements shown, in order.
    fn focus_order(&self, cx: &App) -> Vec<FocusHandle> {
        let [browse, tls, writable, test, cancel, save] = self.focus.clone();
        let mut order = vec![self.kind.focus_handle(cx), self.name.focus_handle(cx)];
        if chosen(&self.kind, cx) == Kind::Sqlite {
            order.extend([self.file.focus_handle(cx), browse]);
        } else {
            for field in [&self.host, &self.port, &self.database, &self.user, &self.password] {
                order.push(field.focus_handle(cx));
            }
            order.push(tls);
        }
        order.extend([writable, test, cancel, save]);
        order
    }

    fn draft(&self, cx: &App) -> Draft {
        let text = |field: &Entity<TextField>| field.read(cx).text(cx).to_string();
        let kind = chosen(&self.kind, cx);
        Draft {
            name: text(&self.name),
            kind,
            host: text(&self.host),
            port: text(&self.port).trim().parse().unwrap_or(0),
            database: text(if kind == Kind::Sqlite {
                &self.file
            } else {
                &self.database
            }),
            user: text(&self.user),
            tls: self.tls,
            writable: self.writable,
        }
    }

    /// The password typed; `None`: the one already kept.
    fn typed(&self, cx: &App) -> Option<Secret> {
        let password = self.password.read(cx).text(cx);
        (!password.is_empty()).then(|| Secret::new(password))
    }

    fn busy(&self) -> bool {
        matches!(self.said, Said::Testing | Said::Saving)
    }

    fn close(&mut self, saved: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.closed {
            self.closed = true;
            dialog::close(window, cx);
            cx.emit(Closed(saved));
        }
    }

    fn test(&mut self, cx: &mut Context<Self>) {
        let (service, id) = (self.service.clone(), self.id.clone());
        let (draft, password) = (self.draft(cx), self.typed(cx));
        self.said = Said::Testing;
        let task = cx.background_spawn(async move { service.test(id.as_deref(), draft, password) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                // Changed meanwhile: the answer is about something else.
                if matches!(this.said, Said::Testing) {
                    this.said = result.map_or_else(Said::Failed, |()| Said::Works);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        let (service, id) = (self.service.clone(), self.id.clone());
        let (draft, password) = (self.draft(cx), self.typed(cx));
        self.said = Said::Saving;
        let task = cx.background_spawn(async move { service.save(id.as_deref(), draft, password.as_ref()) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(id) => this.close(Some(id), window, cx),
                    Err(e) => this.said = Said::Failed(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn browse(window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t(&msg!("databases-browse"), cx)),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = chosen.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.file
                        .update(cx, |f, cx| f.set_text(&path.to_string_lossy(), window, cx));
                });
            }
        })
        .detach();
    }

    /// What is wrong with a field, said under it.
    fn wrong(&self, field: &str) -> Option<Text> {
        let Said::Failed(e) = &self.said else { return None };
        let same = e.params().get("field").is_some_and(|f| f == field);
        same.then(|| match field {
            "file" => msg!("databases-wrongFile").into(),
            "password" => msg!("databases-passwordAgain").into(),
            _ => msg!("databases-wrong").into(),
        })
    }

    fn server(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .child(div().flex_1().min_w_0().child(
                        Field::new(msg!("databases-host"), self.host.clone()).error(self.wrong("host")),
                    ))
                    .child(div().w(px(110.0)).flex_none().child(
                        Field::new(msg!("databases-port"), self.port.clone()).error(self.wrong("port")),
                    )),
            )
            .child(
                Field::new(msg!("databases-database"), self.database.clone())
                    .description(msg!("databases-databaseHint"))
                    .error(self.wrong("database")),
            )
            .child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .child(div().flex_1().min_w_0().child(
                        Field::new(msg!("databases-user"), self.user.clone()).error(self.wrong("user")),
                    ))
                    .child(
                        div().flex_1().min_w_0().child(
                            Field::new(msg!("databases-password"), self.password.clone())
                                .error(self.wrong("password")),
                        ),
                    ),
            )
            .child(
                Checkbox::new("database-tls", msg!("databases-tls"), self.tls)
                    .track_focus(&self.focus[1])
                    .on_change(Self::switch(|this| &mut this.tls, cx)),
            )
            .into_any_element()
    }

    /// What a checkbox changes.
    fn switch(
        which: fn(&mut Self) -> &mut bool,
        cx: &mut Context<Self>,
    ) -> impl Fn(bool, &mut Window, &mut App) + 'static {
        let this = cx.entity().downgrade();
        move |on, _, cx| {
            let _ = this.update(cx, |this, cx| {
                *which(this) = on;
                this.said = Said::Nothing;
                cx.notify();
            });
        }
    }

    fn file_field(&self, cx: &mut Context<Self>) -> AnyElement {
        Field::new(
            msg!("databases-file"),
            div()
                .flex()
                .gap(px(8.0))
                .child(div().flex_1().min_w_0().child(self.file.clone()))
                .child(
                    Button::new("database-browse", msg!("databases-browse"))
                        .icon(IconName::FolderOpen)
                        .variant(ButtonVariant::Secondary)
                        .track_focus(&self.focus[0])
                        .on_click(cx.listener(|_, _, window, cx| Self::browse(window, cx))),
                ),
        )
        .error(self.wrong("file"))
        .into_any_element()
    }

    /// What the database said, when it is not about a field.
    fn said(&self, cx: &App) -> Option<AnyElement> {
        let p = cx.global::<Theme>().palette;
        let (message, color) = match &self.said {
            Said::Works => (msg!("databases-works"), p.success),
            Said::Failed(e) if !e.params().contains_key("field") => (Msg::error(e), p.danger),
            _ => return None,
        };
        let line = div().text_size(text_px(text::SM.size)).text_color(color);
        Some(line.child(t(&message, cx)).into_any_element())
    }

    fn footer(&self, cx: &mut Context<Self>) -> AnyElement {
        let [_, _, _, test, cancel, save] = &self.focus;
        div()
            .flex()
            .flex_1()
            .gap(px(8.0))
            .child(
                Button::new("database-test", msg!("databases-test"))
                    .variant(ButtonVariant::Secondary)
                    .loading(matches!(self.said, Said::Testing))
                    .disabled(self.busy())
                    .track_focus(test)
                    .on_click(cx.listener(|this, _, _, cx| this.test(cx))),
            )
            .child(div().flex_1())
            .child(
                Button::new("database-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .track_focus(cancel)
                    .on_click(cx.listener(|this, _, window, cx| this.close(None, window, cx))),
            )
            .child(
                Button::new("database-save", msg!("databases-save"))
                    .variant(ButtonVariant::Primary)
                    .loading(matches!(self.said, Said::Saving))
                    .disabled(self.busy())
                    .track_focus(save)
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
            .into_any_element()
    }
}

impl Render for ConnectionForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let place = if chosen(&self.kind, cx) == Kind::Sqlite {
            self.file_field(cx)
        } else {
            self.server(cx)
        };
        let title = if self.id.is_some() {
            msg!("databases-editTitle")
        } else {
            msg!("databases-newTitle")
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .child(
                        div()
                            .w(px(180.0))
                            .flex_none()
                            .child(Field::new(msg!("databases-kind"), self.kind.clone())),
                    )
                    .child(div().flex_1().min_w_0().child(
                        Field::new(msg!("databases-name"), self.name.clone()).error(self.wrong("name")),
                    )),
            )
            .child(place)
            .child(
                Checkbox::new("database-writable", msg!("databases-writable"), self.writable)
                    .track_focus(&self.focus[2])
                    .on_change(Self::switch(|this| &mut this.writable, cx)),
            )
            .children(self.said(cx));
        Dialog::new(title)
            .size(DialogSize::Md)
            .body(body)
            .footer(self.footer(cx))
            .on_close(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.close(None, window, cx));
            })
    }
}
