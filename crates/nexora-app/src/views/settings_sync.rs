//! Settings › Synchronization: the folder that keeps the computers of the
//! user the same, and those shared with teams.

use gpui::{
    AnyElement, AppContext, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, ParentElement, Render, Role as Aria, SharedString, Styled, Subscription,
    Window, div, prelude::FluentBuilder,
};
use nexora_core::{AppError, ErrorCode};
use nexora_i18n::{Msg, Text, msg};
use nexora_sync::{Role, Space};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::data::now_millis;
use nexora_widgets::dialog::{self, ConfirmDialog, ConfirmOutcome, Confirmation, Dialog, DialogSize};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use super::projects::actions::choose_folder;
use super::settings::section;
use crate::sync::{Outcome, SYNC_CHANGED, Sync};

/// The dialog was closed.
struct Closed;

/// Makes a space, or joins one. It opens itself when created.
struct JoinDialog {
    sync: Sync,
    role: Role,
    name: Entity<TextField>,
    folder: Entity<TextField>,
    key: Entity<TextField>,
    busy: bool,
    error: Option<AppError>,
    closed: bool,
    /// Choose, close, go.
    focus: [FocusHandle; 3],
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Closed> for JoinDialog {}

impl JoinDialog {
    fn new(sync: Sync, role: Role, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| TextField::new(msg!("sync-teamName"), Text::data(""), window, cx));
        let folder = cx.new(|cx| TextField::new(msg!("sync-folder"), Text::data(""), window, cx));
        let key = cx.new(|cx| TextField::masked(msg!("sync-key"), Text::data(""), window, cx));
        let focus: [FocusHandle; 3] = std::array::from_fn(|_| cx.focus_handle());
        let mut subscriptions = Vec::new();
        for field in [&name, &folder, &key] {
            subscriptions.push(cx.subscribe(field, |this: &mut Self, _, _: &Changed, cx| {
                this.error = None;
                cx.notify();
            }));
            subscriptions.push(cx.subscribe_in(
                field,
                window,
                |this: &mut Self, _, _: &Submitted, window, cx| this.join(window, cx),
            ));
        }
        let mut order = Vec::new();
        if role == Role::Team {
            order.push(name.focus_handle(cx));
        }
        order.push(folder.focus_handle(cx));
        order.push(focus[0].clone());
        order.push(key.focus_handle(cx));
        order.extend([focus[1].clone(), focus[2].clone()]);
        dialog::open(order, window, cx);
        Self {
            sync,
            role,
            name,
            folder,
            key,
            busy: false,
            error: None,
            closed: false,
            focus,
            _subscriptions: subscriptions,
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.closed {
            self.closed = true;
            dialog::close(window, cx);
            cx.emit(Closed);
        }
    }

    fn choose(window: &mut Window, cx: &mut Context<Self>) {
        let handle = window.window_handle();
        choose_folder(&msg!("sync-folder"), cx, move |this: &mut Self, path, cx| {
            let folder = this.folder.clone();
            cx.defer(move |cx| {
                let _ = handle.update(cx, |_, window, cx| {
                    folder.update(cx, |f, cx| f.set_text(&path, window, cx));
                });
            });
        });
    }

    fn join(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let read = |field: &Entity<TextField>| field.read(cx).text(cx).trim().to_string();
        let (folder, key) = (read(&self.folder), read(&self.key));
        let name = match self.role {
            // Never shown: there is only one.
            Role::Mine => "-".to_string(),
            Role::Team => read(&self.name),
        };
        let fresh = key.is_empty();
        self.busy = true;
        self.error = None;
        let (sync, role) = (self.sync.clone(), self.role);
        let task = cx.background_spawn(async move { sync.join(role, &name, &folder, &key) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(_) => {
                        let said = if fresh {
                            msg!("sync-started")
                        } else {
                            msg!("sync-joined")
                        };
                        Toasts::success(said, ToastOptions::default(), cx);
                        this.close(window, cx);
                    }
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// What is wrong with a field, said under it.
    fn wrong(&self, field: &str) -> Option<Text> {
        let e = self.error.as_ref()?;
        let param = |name: &str, value: &str| e.params().get(name).is_some_and(|p| p == value);
        match field {
            "name" if param("field", "name") => Some(msg!("sync-wrongName").into()),
            "folder" if param("field", "folder") => Some(msg!("sync-wrongFolder").into()),
            "folder" if param("space", "folder") => Some(msg!("sync-takenFolder").into()),
            "key" if param("field", "key") => Some(msg!("sync-wrongKey").into()),
            "key" if e.code() == ErrorCode::SyncKey => {
                let empty = msg!("sync-needsKey");
                Some(empty.into())
            }
            _ => None,
        }
    }
}

impl Render for JoinDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        let [choose, close, go] = &self.focus;
        let wrongs = ["name", "folder", "key"].map(|f| self.wrong(f));
        let other = self
            .error
            .as_ref()
            .filter(|_| wrongs.iter().all(Option::is_none))
            .map(|e| {
                let said = t(&Msg::error(e), cx);
                div()
                    .id("sync-error")
                    .accessible(Aria::Alert, said.clone())
                    .text_size(text_px(text::SM.size))
                    .text_color(theme.palette.danger)
                    .child(said)
            });
        let [name, folder, key] = wrongs;
        let hint = |m: Msg| {
            div()
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.text_muted)
                .child(t(&m, cx))
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .when(self.role == Role::Team, |d| {
                d.child(Field::new(msg!("sync-teamName"), self.name.clone()).error(name))
            })
            .child(
                Field::new(
                    msg!("sync-folder"),
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(div().flex_1().min_w_0().child(self.folder.clone()))
                        .child(
                            Button::new("sync-choose", msg!("sync-choose"))
                                .variant(ButtonVariant::Secondary)
                                .track_focus(choose)
                                .on_click(cx.listener(|_, _, window, cx| Self::choose(window, cx))),
                        ),
                )
                .error(folder),
            )
            .child(hint(msg!("sync-folderHint")))
            .child(Field::new(msg!("sync-key"), self.key.clone()).error(key))
            .child(hint(msg!("sync-keyHint")))
            .children(other);
        let footer = div()
            .flex()
            .flex_1()
            .justify_end()
            .gap(px(8.0))
            .child(
                Button::new("sync-cancel", msg!("sync-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .track_focus(close)
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
            .child(
                Button::new("sync-go", msg!("sync-go"))
                    .variant(ButtonVariant::Primary)
                    .loading(self.busy)
                    .track_focus(go)
                    .on_click(cx.listener(|this, _, window, cx| this.join(window, cx))),
            );
        let title = match self.role {
            Role::Mine => msg!("sync-mineAdd"),
            Role::Team => msg!("sync-teamAdd"),
        };
        Dialog::new(title)
            .size(DialogSize::Md)
            .body(body)
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.close(window, cx));
            })
    }
}

/// What a confirmation is about.
enum Asked {
    Leave(String),
    Forget(String, String),
}

/// The section.
pub struct SyncSettings {
    sync: Sync,
    spaces: Vec<(Space, Option<Outcome>)>,
    error: Option<AppError>,
    busy: bool,
    join: Option<Entity<JoinDialog>>,
    confirm: Option<Entity<ConfirmDialog>>,
    subscription: Option<Subscription>,
}

impl std::fmt::Debug for SyncSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SyncSettings").finish_non_exhaustive()
    }
}

impl SyncSettings {
    /// The section; the spaces are read in the background.
    pub fn new(sync: Sync, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[SYNC_CHANGED], |this: &mut Self, _, cx| this.load(cx));
        let mut this = Self {
            sync,
            spaces: Vec::new(),
            error: None,
            busy: false,
            join: None,
            confirm: None,
            subscription: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let sync = self.sync.clone();
        let task = cx.background_spawn(async move { sync.list() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(spaces) => {
                        this.spaces = spaces;
                        this.error = None;
                    }
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run(
        &mut self,
        work: impl FnOnce(&Sync) -> Result<(), AppError> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.busy = true;
        let sync = self.sync.clone();
        let task = cx.background_spawn(async move { work(&sync) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                if let Err(e) = result {
                    Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn open_join(&mut self, role: Role, window: &mut Window, cx: &mut Context<Self>) {
        let sync = self.sync.clone();
        let dialog = cx.new(|cx| JoinDialog::new(sync, role, window, cx));
        self.subscription = Some(cx.subscribe(&dialog, |this: &mut Self, _, _: &Closed, cx| {
            this.join = None;
            cx.notify();
        }));
        self.join = Some(dialog);
        cx.notify();
    }

    fn copy_key(&mut self, space: String, cx: &mut Context<Self>) {
        let sync = self.sync.clone();
        let task = cx.background_spawn(async move { sync.key(&space) });
        cx.spawn(async move |_, cx| {
            let result = task.await;
            cx.update(|cx| match result {
                Ok(key) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(key.reveal().to_string()));
                    Toasts::success(msg!("sync-keyCopied"), ToastOptions::default(), cx);
                }
                Err(e) => {
                    Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                }
            });
        })
        .detach();
    }

    fn ask(&mut self, asked: Asked, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (title, action, description) = match &asked {
            Asked::Leave(_) => (
                msg!("sync-leaveTitle"),
                msg!("sync-leave"),
                msg!("sync-leaveDescription"),
            ),
            Asked::Forget(..) => (
                msg!("sync-forgetTitle", name = name.to_string()),
                msg!("sync-forget"),
                msg!("sync-forgetDescription"),
            ),
        };
        let mut spec = Confirmation::new(title, action);
        spec.description = Some(description.into());
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let mut asked = Some(asked);
        self.subscription = Some(cx.subscribe(
            &dialog,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    match asked.take() {
                        Some(Asked::Leave(space)) => this.run(move |s| s.leave(&space), cx),
                        Some(Asked::Forget(space, device)) => {
                            this.run(move |s| s.forget(&space, &device), cx);
                        }
                        None => {}
                    }
                }
                cx.notify();
            },
        ));
        self.confirm = Some(dialog);
        cx.notify();
    }

    /// How the last synchronization went: the message, and whether it
    /// failed.
    fn state(space: &Space, outcome: Option<&Outcome>, cx: &Context<Self>) -> (SharedString, bool) {
        match outcome.map(AsRef::as_ref) {
            Some(Err(e)) => (t(&Msg::error(e), cx), true),
            Some(Ok(done)) if done.refused > 0 => (t(&msg!("sync-refused", count = done.refused), cx), true),
            _ if space.synced_at == 0 => (t(&msg!("sync-never"), cx), false),
            _ => {
                let lang = nexora_ui::i18n::language(cx);
                let when = nexora_i18n::format::relative(space.synced_at, now_millis(), lang);
                (t(&msg!("sync-last", when = when), cx), false)
            }
        }
    }

    fn devices(space: &Space, outcome: Option<&Outcome>, cx: &Context<Self>) -> Option<AnyElement> {
        let theme = cx.global::<Theme>();
        let Some(Ok(done)) = outcome.map(AsRef::as_ref) else {
            return None;
        };
        if done.devices.is_empty() {
            return Some(
                div()
                    .text_color(theme.palette.text_muted)
                    .child(t(&msg!("sync-alone"), cx))
                    .into_any_element(),
            );
        }
        let lang = nexora_ui::i18n::language(cx);
        let rows = done.devices.iter().map(|device| {
            let seen = nexora_i18n::format::relative(device.at, now_millis(), lang);
            let (id, name) = (device.id.clone(), device.name.clone());
            let space = space.id.clone();
            div()
                .id(SharedString::from(format!("sync-device-{id}")))
                .accessible(Aria::ListItem, format!("{name} {seen}"))
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(name.clone())
                .child(
                    div()
                        .flex_1()
                        .text_color(theme.palette.text_muted)
                        .child(t(&msg!("sync-deviceSeen", when = seen), cx)),
                )
                .child(
                    Button::new(
                        SharedString::from(format!("sync-forget-{id}")),
                        msg!("sync-forget"),
                    )
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.ask(Asked::Forget(space.clone(), id.clone()), &name, window, cx);
                    })),
                )
        });
        Some(
            div()
                .id(SharedString::from(format!("sync-devices-{}", space.id)))
                .accessible(Aria::List, t(&msg!("sync-devices"), cx))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .children(rows)
                .into_any_element(),
        )
    }

    fn space(&self, space: &Space, outcome: Option<&Outcome>, cx: &Context<Self>) -> AnyElement {
        let p = &cx.global::<Theme>().palette;
        let (state, bad) = Self::state(space, outcome, cx);
        let id = |name: &str| SharedString::from(format!("sync-{name}-{}", space.id));
        let (copied, left) = (space.id.clone(), space.id.clone());
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .text_size(text_px(text::SM.size))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .when(space.role == Role::Team, |d| {
                        d.child(
                            div()
                                .id(id("name"))
                                .accessible(Aria::Heading, space.name.clone())
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(space.name.clone()),
                        )
                    })
                    .child(div().truncate().child(space.folder.clone()))
                    .child(
                        div()
                            .id(id("state"))
                            .accessible(if bad { Aria::Alert } else { Aria::Status }, state.clone())
                            .text_color(if bad { p.danger } else { p.text_muted })
                            .child(state),
                    ),
            )
            .children(Self::devices(space, outcome, cx))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(
                        Button::new(id("now"), msg!("sync-now"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Secondary)
                            .icon(IconName::RefreshCw)
                            .loading(self.busy)
                            .on_click(cx.listener(|this, _, _, cx| this.run(Sync::sync_all, cx))),
                    )
                    .child(
                        Button::new(id("key"), msg!("sync-copyKey"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Secondary)
                            .icon(IconName::KeyRound)
                            .on_click(cx.listener(move |this, _, _, cx| this.copy_key(copied.clone(), cx))),
                    )
                    .child(
                        Button::new(id("leave"), msg!("sync-leave"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.ask(Asked::Leave(left.clone()), "", window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    fn add(role: Role, cx: &Context<Self>) -> AnyElement {
        let (id, label) = match role {
            Role::Mine => ("sync-add-mine", msg!("sync-mineAdd")),
            Role::Team => ("sync-add-team", msg!("sync-teamAdd")),
        };
        div()
            .flex()
            .child(
                Button::new(id, label)
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Secondary)
                    .icon(IconName::Plus)
                    .on_click(cx.listener(move |this, _, window, cx| this.open_join(role, window, cx))),
            )
            .into_any_element()
    }
}

impl Render for SyncSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let of = |role: Role| {
            let spaces = self.spaces.iter().filter(move |(s, _)| s.role == role);
            spaces
                .map(|(s, o)| self.space(s, o.as_ref(), cx))
                .collect::<Vec<_>>()
        };
        let mut mine = of(Role::Mine);
        if mine.is_empty() {
            mine.push(Self::add(Role::Mine, cx));
        }
        let mut teams = of(Role::Team);
        teams.push(Self::add(Role::Team, cx));
        let error = self.error.as_ref().map(|e| t(&Msg::error(e), cx));
        let column = |list: Vec<AnyElement>| div().flex().flex_col().gap(px(20.0)).children(list);
        div()
            .children(error.map(|e| {
                div()
                    .id("sync-list-error")
                    .accessible(Aria::Alert, e.clone())
                    .child(e)
            }))
            .child(section(
                &msg!("sync-mine"),
                Some(&msg!("sync-mineAbout")),
                column(mine),
                cx,
            ))
            .child(section(
                &msg!("sync-teams"),
                Some(&msg!("sync-teamsAbout")),
                column(teams),
                cx,
            ))
            .children(self.join.clone())
            .children(self.confirm.clone())
    }
}
