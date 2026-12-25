//! The *Requests* tab of a project: its HTTP requests by folder, the one
//! written, and what the server answered. What is written is kept by
//! itself; nothing is sent without a click.

mod answer;
mod list;

use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Render, Role, Styled, Subscription, Window, div,
};
use nexora_core::AppError;
use nexora_environments::Profile;
use nexora_i18n::{Msg, Text, msg};
use nexora_requests::{Answer, Draft, METHODS, Request};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::code_editor::CodeEditor;
use nexora_widgets::code_view::CodeView;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{EmptyState, ErrorState, Spinner};
use nexora_widgets::input::TextField;
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::navigation::{TabItem, Tabs, TabsVariant};
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use crate::requests::RequestService;

/// How long after the last key what is written is kept.
const SAVE_AFTER: Duration = Duration::from_millis(600);
/// The item of the import menu that asks for a file.
const CHOOSE: &str = "choose";

/// The user asks for the variables of the project.
#[derive(Clone, Copy, Debug)]
pub struct OpenVariables;

/// The part of the request written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Headers,
    Body,
}

/// The fields of the request opened.
struct Form {
    method: Entity<Select>,
    url: Entity<TextField>,
    name: Entity<TextField>,
    folder: Entity<TextField>,
    headers: Entity<CodeEditor>,
    body: Entity<CodeEditor>,
}

impl Form {
    fn new(window: &mut Window, cx: &mut Context<RequestsView>) -> Self {
        let options = METHODS
            .iter()
            .map(|m| SelectOption::new(*m, Text::data(*m)))
            .collect();
        let line = |name: Msg, hint: Text, window: &mut Window, cx: &mut Context<RequestsView>| {
            cx.new(|cx| TextField::new(name, hint, window, cx))
        };
        Self {
            method: cx.new(|cx| Select::new("request-method", msg!("requests-method"), options, None, cx)),
            url: line(
                msg!("requests-url"),
                Text::data("http://localhost:3000/"),
                window,
                cx,
            ),
            name: line(msg!("requests-name"), Text::data(""), window, cx),
            folder: line(
                msg!("requests-folder"),
                msg!("requests-folderHint").into(),
                window,
                cx,
            ),
            headers: cx.new(|cx| {
                let hint = Text::data("Accept: application/json");
                CodeEditor::new(msg!("requests-headers"), hint, "text", window, cx)
            }),
            body: cx.new(|cx| {
                CodeEditor::new(
                    msg!("requests-body"),
                    msg!("requests-bodyHint"),
                    "json",
                    window,
                    cx,
                )
            }),
        }
    }

    fn read(&self, cx: &gpui::App) -> Draft {
        Draft {
            folder: self.folder.read(cx).text(cx).to_string(),
            name: self.name.read(cx).text(cx).to_string(),
            method: self
                .method
                .read(cx)
                .value()
                .map_or_else(|| METHODS[0].to_string(), ToString::to_string),
            url: self.url.read(cx).text(cx).to_string(),
            headers: self.headers.read(cx).text(cx),
            body: self.body.read(cx).text(cx),
        }
    }

    fn write(&self, draft: &Draft, window: &mut Window, cx: &mut Context<RequestsView>) {
        self.method
            .update(cx, |s, cx| s.set_value(Some(draft.method.clone().into()), cx));
        for (field, text) in [
            (&self.url, &draft.url),
            (&self.name, &draft.name),
            (&self.folder, &draft.folder),
        ] {
            field.update(cx, |f, cx| f.set_text(text, window, cx));
        }
        self.headers.update(cx, |e, cx| e.load_text(&draft.headers, cx));
        self.body.update(cx, |e, cx| e.load_text(&draft.body, cx));
    }
}

/// What became of the request sent.
enum Sent {
    Nothing,
    Waiting,
    Answered(Answer),
    Failed(AppError),
}

/// The requests of a project.
pub struct RequestsView {
    service: RequestService,
    project: String,
    /// `None` until they are read.
    requests: Option<Result<Vec<Request>, AppError>>,
    profiles: Vec<Profile>,
    profile: Entity<Select>,
    /// The request opened: its id.
    opened: Option<String>,
    /// What is kept of it.
    kept: Draft,
    form: Form,
    part: Part,
    /// Why what is written is not kept.
    refused: Option<AppError>,
    /// The last key: an older timer does nothing.
    edits: u64,
    sent: Sent,
    /// The last request sent: the answer of an older one is dropped.
    sending: u64,
    answer_part: answer::Part,
    answer_text: Entity<CodeView>,
    import: Entity<Menu>,
    confirm: Option<(Entity<ConfirmDialog>, Subscription)>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<OpenVariables> for RequestsView {}

impl std::fmt::Debug for RequestsView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RequestsView").finish_non_exhaustive()
    }
}

impl RequestsView {
    /// The requests of `project`.
    pub fn new(
        service: RequestService,
        project: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let form = Form::new(window, cx);
        let profile =
            cx.new(|cx| Select::new("request-profile", msg!("requests-profile"), Vec::new(), None, cx));
        let import = cx.new(|cx| Menu::new(msg!("requests-import"), Vec::new(), cx));
        let mut subscriptions = vec![
            cx.subscribe(&form.method, |this: &mut Self, _, _: &SelectChanged, cx| {
                this.edited(cx);
            }),
            cx.subscribe(&form.headers, |this: &mut Self, _, _: &Changed, cx| {
                this.edited(cx);
            }),
            cx.subscribe(&form.body, |this: &mut Self, _, _: &Changed, cx| this.edited(cx)),
            cx.subscribe(&form.url, |this: &mut Self, _, _: &Submitted, cx| this.send(cx)),
            cx.subscribe(&profile, |_, _, _: &SelectChanged, cx| cx.notify()),
            cx.subscribe(&import, |this: &mut Self, _, chosen: &MenuChosen, cx| {
                if chosen.0.as_ref() == CHOOSE {
                    Self::choose_file(cx);
                } else {
                    this.import_file(PathBuf::from(chosen.0.as_ref()), cx);
                }
            }),
        ];
        for field in [&form.url, &form.name, &form.folder] {
            subscriptions.push(cx.subscribe(field, |this: &mut Self, _, _: &Changed, cx| this.edited(cx)));
        }
        subscriptions.push(cx.on_release(|this, cx| {
            let _ = this.keep(cx);
        }));
        let answer_text = cx.new(|cx| CodeView::new(msg!("requests-answer"), cx));
        let mut this = Self {
            service,
            project,
            requests: None,
            profiles: Vec::new(),
            profile,
            opened: None,
            kept: Draft::default(),
            form,
            part: Part::Headers,
            refused: None,
            edits: 0,
            sent: Sent::Nothing,
            sending: 0,
            answer_part: answer::Part::Body,
            answer_text,
            import,
            confirm: None,
            _subscriptions: subscriptions,
        };
        this.load(None, window, cx);
        this
    }

    /// Reads the requests, then opens `open`, or the first one when none is.
    fn load(&mut self, open: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let (service, project) = (self.service.clone(), self.project.clone());
        let task = cx.background_spawn(async move {
            let list = service.list(&project)?;
            let profiles = service.profiles(&project)?;
            let files = service.descriptions(&project).unwrap_or_default();
            Ok::<_, AppError>((list, profiles, files))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok((list, profiles, files)) => {
                        this.set_profiles(profiles, cx);
                        this.set_files(&files, cx);
                        let there = |id: &String| list.iter().any(|r| r.id == *id);
                        let next = open
                            .or_else(|| this.opened.clone())
                            .filter(there)
                            .or_else(|| list.first().map(|r| r.id.clone()));
                        this.requests = Some(Ok(list));
                        if next != this.opened {
                            this.show(next, window, cx);
                        }
                    }
                    Err(e) => this.requests = Some(Err(e)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn set_profiles(&mut self, profiles: Vec<Profile>, cx: &mut Context<Self>) {
        let options = profiles
            .iter()
            .map(|p| SelectOption::new(p.id.clone(), Text::data(p.name.clone())))
            .collect();
        self.profile.update(cx, |s, cx| {
            let chosen = s
                .value()
                .filter(|v| profiles.iter().any(|p| p.id == v.as_ref()))
                .cloned();
            let first = profiles
                .iter()
                .find(|p| p.is_default)
                .or_else(|| profiles.first());
            s.set_options(options, cx);
            s.set_value(chosen.or_else(|| first.map(|p| p.id.clone().into())), cx);
        });
        self.profiles = profiles;
    }

    fn set_files(&self, files: &[String], cx: &mut Context<Self>) {
        let mut entries: Vec<MenuEntry> = files
            .iter()
            .map(|f| {
                MenuItem::new(f.clone(), Text::data(f.clone()))
                    .icon(IconName::FileText)
                    .into()
            })
            .collect();
        entries.push(
            MenuItem::new(CHOOSE, msg!("requests-importChoose"))
                .icon(IconName::FolderOpen)
                .into(),
        );
        self.import.update(cx, |m, cx| m.set_entries(entries, cx));
    }

    fn list(&self) -> &[Request] {
        match &self.requests {
            Some(Ok(list)) => list,
            _ => &[],
        }
    }

    /// Shows a request, or none; what was written is already kept.
    fn show(&mut self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let found = self.list().iter().find(|r| Some(&r.id) == id.as_ref());
        self.kept = found.map_or_default(|r| r.draft.clone());
        self.opened = id;
        self.refused = None;
        self.forget_answer();
        let draft = self.kept.clone();
        self.part = if draft.body.is_empty() {
            Part::Headers
        } else {
            Part::Body
        };
        self.form.write(&draft, window, cx);
        cx.notify();
    }

    fn forget_answer(&mut self) {
        self.sending += 1;
        self.sent = Sent::Nothing;
    }

    /// Opens another request, once what is written is kept.
    fn open(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.opened.as_deref() == Some(id) || !self.keep(cx) {
            return;
        }
        self.show(Some(id.to_string()), window, cx);
    }

    fn edited(&mut self, cx: &mut Context<Self>) {
        self.edits += 1;
        let edit = self.edits;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_AFTER).await;
            let _ = this.update(cx, |this, cx| {
                if this.edits == edit {
                    this.keep(cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Keeps what is written; `false` when it cannot be, and says why.
    fn keep(&mut self, cx: &mut gpui::App) -> bool {
        let Some(id) = self.opened.clone() else {
            return true;
        };
        let draft = self.form.read(cx);
        if draft == self.kept {
            self.refused = None;
            return true;
        }
        if let Err(e) = self.service.save(&id, draft.clone()) {
            self.refused = Some(e);
            return false;
        }
        self.refused = None;
        self.kept.clone_from(&draft);
        if let Some(Ok(list)) = &mut self.requests
            && let Some(request) = list.iter_mut().find(|r| r.id == id)
        {
            request.draft = draft;
        }
        true
    }

    fn add(&mut self, draft: Draft, window: &mut Window, cx: &mut Context<Self>) {
        if !self.keep(cx) {
            cx.notify();
            return;
        }
        match self.service.add(&self.project, draft) {
            Ok(id) => self.load(Some(id), window, cx),
            Err(e) => {
                Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
            }
        }
    }

    fn add_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let draft = Draft {
            name: t(&msg!("requests-newName"), cx).to_string(),
            method: METHODS[0].to_string(),
            ..Draft::default()
        };
        self.add(draft, window, cx);
    }

    fn duplicate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut draft = self.form.read(cx);
        draft.name = t(&msg!("requests-copyName", name = draft.name.trim()), cx).to_string();
        self.add(draft, window, cx);
    }

    fn ask_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.opened.clone() else { return };
        let name = self.kept.name.clone();
        let spec = Confirmation::new(msg!("requests-deleteTitle", name = name), msg!("requests-delete"));
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let answered = cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, window, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    match this.service.delete(&id) {
                        Ok(()) => {
                            this.opened = None;
                            this.load(None, window, cx);
                        }
                        Err(e) => {
                            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                        }
                    }
                }
                cx.notify();
            },
        );
        self.confirm = Some((dialog, answered));
        cx.notify();
    }

    fn choose_file(cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t(&msg!("requests-import"), cx)),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = chosen.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |this, cx| this.import_file(path, cx));
            }
        })
        .detach();
    }

    fn import_file(&mut self, file: PathBuf, cx: &mut Context<Self>) {
        let (service, project) = (self.service.clone(), self.project.clone());
        let task = cx.background_spawn(async move {
            let count = service.import(&project, &file)?;
            Ok::<_, AppError>((count, service.list(&project)?))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok((count, list)) => {
                        // What is being written stays as it is.
                        this.requests = Some(Ok(list));
                        Toasts::success(
                            msg!("requests-imported", count = count),
                            ToastOptions::default(),
                            cx,
                        );
                    }
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        if self.opened.is_none() || !self.keep(cx) {
            cx.notify();
            return;
        }
        self.sending += 1;
        self.sent = Sent::Waiting;
        let sending = self.sending;
        let (service, draft) = (self.service.clone(), self.kept.clone());
        let profile = self.profile.read(cx).value().map(ToString::to_string);
        let task = cx.background_spawn(async move { service.send(profile.as_deref(), &draft) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.sending != sending {
                    return;
                }
                this.sent = match result {
                    Ok(answer) => {
                        this.show_answer(&answer, cx);
                        Sent::Answered(answer)
                    }
                    Err(e) => Sent::Failed(e),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl RequestsView {
    /// The method, the address and what sends them.
    fn first_line(&self, cx: &mut Context<Self>) -> AnyElement {
        let send = if matches!(self.sent, Sent::Waiting) {
            Button::new("request-cancel", msg!("requests-cancel"))
                .variant(ButtonVariant::Secondary)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.forget_answer();
                    cx.notify();
                }))
        } else {
            Button::new("request-send", msg!("requests-send"))
                .variant(ButtonVariant::Primary)
                .icon(IconName::Play)
                .on_click(cx.listener(|this, _, _, cx| this.send(cx)))
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .child(div().w(px(120.0)).flex_none().child(self.form.method.clone()))
            .child(div().flex_1().min_w_0().child(self.form.url.clone()))
            .child(send)
            .into_any_element()
    }

    /// The name, the folder and the variables used.
    fn second_line(&self, cx: &mut Context<Self>) -> AnyElement {
        let labelled = |name: Msg, field: AnyElement, cx: &Context<Self>| {
            let muted = cx.global::<Theme>().palette.text_muted;
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_size(text_px(text::XS.size))
                        .text_color(muted)
                        .child(t(&name, cx)),
                )
                .child(field)
        };
        div()
            .flex()
            .flex_none()
            .items_end()
            .gap(px(8.0))
            .child(
                labelled(
                    msg!("requests-name"),
                    self.form.name.clone().into_any_element(),
                    cx,
                )
                .flex_1(),
            )
            .child(
                labelled(
                    msg!("requests-folder"),
                    self.form.folder.clone().into_any_element(),
                    cx,
                )
                .w(px(160.0)),
            )
            .child(
                labelled(
                    msg!("requests-profile"),
                    self.profile.clone().into_any_element(),
                    cx,
                )
                .w(px(130.0)),
            )
            .child(
                IconButton::new(
                    "request-variables",
                    IconName::KeyRound,
                    msg!("requests-variables"),
                )
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(OpenVariables))),
            )
            .child(
                IconButton::new(
                    "request-duplicate",
                    IconName::CopyPlus,
                    msg!("requests-duplicate"),
                )
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(|this, _, window, cx| this.duplicate(window, cx))),
            )
            .child(
                IconButton::new("request-delete", IconName::Trash2, msg!("requests-delete"))
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|this, _, window, cx| this.ask_delete(window, cx))),
            )
            .into_any_element()
    }

    fn editor(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let this = cx.entity().downgrade();
        let tabs = Tabs::new(
            "request-parts",
            msg!("requests-parts"),
            vec![
                TabItem::new("headers", msg!("requests-headers")),
                TabItem::new("body", msg!("requests-body")),
            ],
            if self.part == Part::Headers {
                "headers"
            } else {
                "body"
            },
        )
        .variant(TabsVariant::Pill)
        .on_select(move |value, _, cx| {
            let part = if value == "body" {
                Part::Body
            } else {
                Part::Headers
            };
            let _ = this.update(cx, |this, cx| {
                this.part = part;
                cx.notify();
            });
        });
        let field = match self.part {
            Part::Headers => self.form.headers.clone(),
            Part::Body => self.form.body.clone(),
        };
        let refused = self.refused.as_ref().map(|e| {
            let message = t(&Msg::error(e), cx);
            div()
                .id("request-refused")
                .accessible(Role::Alert, message.clone())
                .flex_none()
                .text_size(text_px(text::SM.size))
                .text_color(p.danger)
                .child(message)
        });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(10.0))
            .p(px(16.0))
            .child(self.first_line(cx))
            .child(self.second_line(cx))
            .children(refused)
            .child(div().flex_none().child(tabs))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .border_1()
                    .border_color(p.border)
                    .rounded(px(6.0))
                    .overflow_hidden()
                    .child(field),
            )
            .into_any_element()
    }

    fn nothing(cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.0))
            .child(
                EmptyState::new(IconName::Cloud, msg!("requests-empty"))
                    .description(msg!("requests-emptyHint"))
                    .action(
                        Button::new("requests-first", msg!("requests-new"))
                            .variant(ButtonVariant::Primary)
                            .size(ButtonSize::Sm)
                            .icon(IconName::Plus)
                            .on_click(cx.listener(|this, _, window, cx| this.add_new(window, cx))),
                    ),
            )
            .into_any_element()
    }
}

impl Render for RequestsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        match &self.requests {
            None => return div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Some(Err(e)) => {
                return ErrorState::new("requests-error", e)
                    .on_retry(cx.listener(|this, _, window, cx| this.load(None, window, cx)))
                    .into_any_element();
            }
            Some(Ok(_)) => {}
        }
        let main = if self.opened.is_some() {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .child(self.editor(&theme, cx))
                .child(self.answer(&theme, cx))
                .into_any_element()
        } else {
            Self::nothing(cx)
        };
        div()
            .id("requests")
            .flex()
            .size_full()
            .min_h_0()
            .child(self.sidebar(&theme, cx))
            .child(main)
            .children(self.confirm.as_ref().map(|(d, _)| d.clone()))
            .into_any_element()
    }
}
