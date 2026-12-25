//! A page of the wiki, read or written.

use std::rc::Rc;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Window, div,
};
use nexora_core::AppError;
use nexora_git::{WikiEdit, WikiOutcome, WikiPage, WikiText, wiki_page_named};
use nexora_github::ACCOUNT_CHANGED;
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::code::CodeBlock;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{EmptyState, ErrorState, Spinner};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::markdown::{Markdown, NOTE_LINK, NoteExists, parse_wiki};
use nexora_widgets::markdown_editor::MarkdownEditor;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::super::conversation::Loading;
use super::super::external;
use super::super::reactions::writing;
use super::super::section::{error_line, notice};
use crate::github::GitHubService;

/// The page shown changed: its file, and whether the wiki was written.
#[derive(Clone, Debug)]
pub struct WikiShown {
    pub(super) path: Option<String>,
    pub(super) changed: bool,
}

/// Where to go once what is written may be given up.
#[derive(Clone, Debug)]
enum Goto {
    Page(String),
    /// A new page, with this title.
    New(String),
    /// Out of the form.
    Reading,
}

/// A page read, drawn when it is in Markdown, else as it is written.
struct Shown {
    text: WikiText,
    markdown: Option<Entity<Markdown>>,
    source: Option<Entity<CodeBlock>>,
}

/// The page being written.
#[derive(Clone, Debug, Default)]
struct Form {
    /// The page it replaces and its text; none for a new one.
    before: Option<(String, String)>,
}

/// What is asked before doing it.
#[derive(Clone, Debug)]
enum Asked {
    GiveUp(Goto),
    Delete,
}

/// The page of the wiki chosen.
pub struct WikiView {
    github: GitHubService,
    project: String,
    /// The address of the wiki, and its pages.
    url: String,
    pages: Rc<Vec<WikiPage>>,
    path: Option<String>,
    shown: Loading<Shown>,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    form: Option<Form>,
    title: Entity<TextField>,
    body: Entity<MarkdownEditor>,
    message: Entity<TextField>,
    /// The title and the text the form was opened with.
    opened: (String, String),
    /// The page changed on GitHub meanwhile: saving again replaces it.
    overtaken: bool,
    busy: bool,
    error: Option<AppError>,
    confirm: Option<(Entity<ConfirmDialog>, Subscription)>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for WikiView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WikiView")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<WikiShown> for WikiView {}

impl WikiView {
    /// Nothing chosen yet.
    pub fn new(github: GitHubService, project: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            // What is being written stays.
            this.path = None;
            this.shown = Loading::Idle;
            this.reading += 1;
            cx.notify();
        });
        let title = cx.new(|cx| TextField::new(msg!("github-wiki-title"), Text::data(""), window, cx));
        let message = cx.new(|cx| {
            TextField::new(
                msg!("github-wiki-message"),
                msg!("github-wiki-messageHint"),
                window,
                cx,
            )
        });
        let body = writing(
            &github,
            &project,
            (msg!("github-wiki-text"), msg!("github-wiki-textHint")),
            20,
            window,
            cx,
        );
        let subscriptions = vec![
            cx.subscribe(&title, |_: &mut Self, _, _: &Changed, cx| cx.notify()),
            cx.observe(&body, |_, _, cx| cx.notify()),
        ];
        Self {
            github,
            project,
            url: String::new(),
            pages: Rc::default(),
            path: None,
            shown: Loading::Idle,
            reading: 0,
            form: None,
            title,
            body,
            message,
            opened: (String::new(), String::new()),
            overtaken: false,
            busy: false,
            error: None,
            confirm: None,
            _subscriptions: subscriptions,
        }
    }

    /// The wiki was read: its first page is shown when none is, and the one
    /// shown is read again.
    pub fn read(&mut self, url: String, pages: Rc<Vec<WikiPage>>, cx: &mut Context<Self>) {
        self.url = url;
        self.pages = pages;
        let still = |path: &String| self.pages.iter().any(|p| p.path == *path);
        let path = self.path.clone().filter(still);
        if let Some(path) = path.or_else(|| self.pages.first().map(|p| p.path.clone())) {
            self.open(path, cx);
        } else {
            self.path = None;
            self.shown = Loading::Idle;
        }
        cx.notify();
    }

    fn is_written(&self, cx: &gpui::App) -> bool {
        self.form.is_some()
            && (self.title.read(cx).text(cx) != self.opened.0 || self.body.read(cx).text(cx) != self.opened.1)
    }

    /// Shows the page in the file `path`.
    pub fn show(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        self.go(Goto::Page(path), window, cx);
    }

    /// Opens the form of a new page.
    pub fn write(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.go(Goto::New(String::new()), window, cx);
    }

    /// Goes there, once the user agrees to give up what is written.
    fn go(&mut self, to: Goto, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        if self.is_written(cx) {
            let mut spec = Confirmation::new(msg!("github-wiki-giveUp"), msg!("github-wiki-giveUpConfirm"));
            spec.consequences = vec![msg!("github-wiki-giveUpText").into()];
            self.ask(spec, Asked::GiveUp(to), window, cx);
        } else {
            self.arrive(to, window, cx);
        }
    }

    fn arrive(&mut self, to: Goto, window: &mut Window, cx: &mut Context<Self>) {
        self.form = None;
        self.error = None;
        match to {
            Goto::Page(path) => self.open(path, cx),
            Goto::New(title) => self.fill(None, &title, "", window, cx),
            Goto::Reading => cx.notify(),
        }
    }

    fn ask(&mut self, spec: Confirmation, about: Asked, window: &mut Window, cx: &mut Context<Self>) {
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let answered = cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, window, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    match about.clone() {
                        Asked::GiveUp(to) => this.arrive(to, window, cx),
                        Asked::Delete => this.delete(window, cx),
                    }
                }
                cx.notify();
            },
        );
        self.confirm = Some((dialog, answered));
        cx.notify();
    }

    fn open(&mut self, path: String, cx: &mut Context<Self>) {
        if self.path.as_ref() != Some(&path) {
            self.shown = Loading::Busy;
        }
        self.path = Some(path.clone());
        cx.emit(WikiShown {
            path: Some(path.clone()),
            changed: false,
        });
        self.reading += 1;
        let (reading, github, project) = (self.reading, self.github.clone(), self.project.clone());
        let task = cx.background_spawn(async move {
            let text = github.wiki_page(&project, &path)?;
            let blocks = text.page.markdown.then(|| parse_wiki(&text.text));
            Ok::<_, AppError>((text, blocks))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| this.draw(reading, result, cx));
        })
        .detach();
        cx.notify();
    }

    fn fill(
        &mut self,
        before: Option<(String, String)>,
        title: &str,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.title.update(cx, |f, cx| f.load_text(title, window, cx));
        self.body.update(cx, |f, cx| f.load_text(text, window, cx));
        self.message.update(cx, |f, cx| f.load_text("", window, cx));
        self.opened = (title.to_string(), text.to_string());
        self.overtaken = false;
        self.error = None;
        let focus = if before.is_some() {
            self.body.focus_handle(cx)
        } else {
            self.title.focus_handle(cx)
        };
        self.form = Some(Form { before });
        window.focus(&focus, cx);
        cx.notify();
    }

    fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Loading::Ready(shown) = &self.shown else {
            return;
        };
        let (page, text) = (shown.text.page.clone(), shown.text.text.clone());
        self.fill(Some((page.path, text.clone())), &page.title, &text, window, cx);
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Form { before }) = self.form.clone() else {
            return;
        };
        let title = self.title.read(cx).text(cx).trim().to_string();
        let mut message = self.message.read(cx).text(cx).trim().to_string();
        if message.is_empty() {
            message = t(&msg!("github-wiki-messageSaved", title = title.clone()), cx).to_string();
        }
        let edit = WikiEdit {
            before,
            title,
            text: self.body.read(cx).text(cx).to_string(),
            message,
        };
        let work = move |github: &GitHubService, project: &str| github.save_wiki_page(project, &edit);
        self.send(work, Self::saved, window, cx);
    }

    fn saved(&mut self, outcome: WikiOutcome, cx: &mut Context<Self>) {
        match outcome {
            WikiOutcome::Done(path) => {
                self.form = None;
                self.path = Some(path.clone());
                self.shown = Loading::Busy;
                Toasts::success(msg!("github-wiki-saved"), ToastOptions::default(), cx);
                cx.emit(WikiShown {
                    path: Some(path),
                    changed: true,
                });
            }
            // Saved again, it replaces what is there now.
            WikiOutcome::Changed(now) => {
                self.overtaken = true;
                if let Some(form) = &mut self.form {
                    form.before = form.before.take().and_then(|(path, _)| Some((path, now?)));
                }
            }
        }
    }

    fn ask_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Loading::Ready(shown) = &self.shown else {
            return;
        };
        let title = shown.text.page.title.clone();
        let mut spec = Confirmation::new(
            msg!("github-wiki-deleteTitle", title = title),
            msg!("github-wiki-delete"),
        );
        spec.consequences = vec![msg!("github-wiki-deleteText").into()];
        self.ask(spec, Asked::Delete, window, cx);
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Loading::Ready(shown) = &self.shown else {
            return;
        };
        let (page, seen) = (shown.text.page.clone(), shown.text.text.clone());
        let message = t(&msg!("github-wiki-messageDeleted", title = page.title), cx).to_string();
        let work = move |github: &GitHubService, project: &str| {
            github.delete_wiki_page(project, (&page.path, &seen), &message)
        };
        let after = |this: &mut Self, outcome, cx: &mut Context<Self>| {
            let said = match outcome {
                WikiOutcome::Done(_) => {
                    this.path = None;
                    this.shown = Loading::Idle;
                    msg!("github-wiki-deleted")
                }
                WikiOutcome::Changed(_) => msg!("github-wiki-notDeleted"),
            };
            Toasts::info(said, ToastOptions::default(), cx);
            cx.emit(WikiShown {
                path: this.path.clone(),
                changed: true,
            });
        };
        self.send(work, after, window, cx);
    }

    fn send(
        &mut self,
        work: impl FnOnce(&GitHubService, &str) -> Result<WikiOutcome, AppError> + Send + 'static,
        after: impl FnOnce(&mut Self, WikiOutcome, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let (github, project) = (self.github.clone(), self.project.clone());
        let task = cx.background_spawn(async move { work(&github, &project) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(outcome) => after(this, outcome, cx),
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn form(&self, new: bool, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let ready = !self.title.read(cx).text(cx).trim().is_empty();
        let (heading, save) = match (new, self.overtaken) {
            (_, true) => (msg!("github-wiki-editTitle"), msg!("github-wiki-saveAnyway")),
            (true, _) => (msg!("github-wiki-newTitle"), msg!("github-wiki-create")),
            (false, _) => (msg!("github-wiki-editTitle"), msg!("github-wiki-save")),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(t(&heading, cx)))
            .child(
                Field::new(msg!("github-wiki-title"), self.title.clone())
                    .description(msg!("github-wiki-titleHelp")),
            )
            .child(Field::new(msg!("github-wiki-text"), self.body.clone()))
            .child(Field::new(msg!("github-wiki-message"), self.message.clone()))
            .children(
                self.overtaken
                    .then(|| notice(&msg!("github-wiki-overtaken"), theme, cx)),
            )
            .children(self.error.as_ref().map(|e| error_line(e, theme, cx)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        Button::new("github-wiki-cancel", msg!("ui-confirm-cancel"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .disabled(self.busy)
                            .on_click(cx.listener(|this, _, window, cx| this.go(Goto::Reading, window, cx))),
                    )
                    .child(
                        Button::new("github-wiki-save", save)
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Primary)
                            .loading(self.busy)
                            .disabled(self.busy || !ready)
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                    ),
            )
            .into_any_element()
    }

    fn page(&self, shown: &Shown, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let page = &shown.text.page;
        let name = page.title.replace(' ', "-");
        let url = format!("{}/{}", self.url, external::escaped(&name));
        let button = |id: &'static str, icon: IconName, label: Msg| {
            IconButton::new(id, icon, label)
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
        };
        let body = match (&shown.markdown, &shown.source) {
            _ if shown.text.text.trim().is_empty() => {
                notice(&msg!("github-wiki-empty"), theme, cx).into_any_element()
            }
            (Some(m), _) => m.clone().into_any_element(),
            (_, Some(s)) => s.clone().into_any_element(),
            _ => div().into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(text_px(text::LG.size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(page.title.clone()),
                    )
                    .child(
                        Button::new("github-wiki-edit", msg!("github-wiki-edit"))
                            .icon(IconName::Pencil)
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Secondary)
                            .disabled(self.busy || shown.text.damaged)
                            .on_click(cx.listener(|this, _, window, cx| this.edit(window, cx))),
                    )
                    .child(
                        button("github-wiki-delete", IconName::Trash2, msg!("github-wiki-delete"))
                            .disabled(self.busy)
                            .on_click(cx.listener(|this, _, window, cx| this.ask_delete(window, cx))),
                    )
                    .child(
                        button(
                            "github-wiki-page-open",
                            IconName::ExternalLink,
                            msg!("github-pulls-openOnGitHub"),
                        )
                        .on_click(move |_, _, cx| external::open(&url, cx)),
                    ),
            )
            .children(self.error.as_ref().map(|e| error_line(e, theme, cx)))
            .children(
                shown
                    .text
                    .damaged
                    .then(|| notice(&msg!("github-wiki-damaged"), theme, cx)),
            )
            .child(body)
            .into_any_element()
    }

    /// Draws the page read, unless another one was asked for since.
    fn draw(
        &mut self,
        reading: u64,
        result: Result<(WikiText, Option<Vec<nexora_widgets::markdown::Block>>), AppError>,
        cx: &mut Context<Self>,
    ) {
        if self.reading != reading {
            return;
        }
        self.shown = match result {
            Ok((text, Some(blocks))) => {
                let pages = self.pages.clone();
                let exists: NoteExists = Rc::new(move |name| wiki_page_named(&pages, name).is_some());
                let this = cx.entity().downgrade();
                let markdown = cx.new(|cx| {
                    Markdown::of(blocks, cx)
                        .notes(exists)
                        .on_link(move |target, window, cx| match target.strip_prefix(NOTE_LINK) {
                            Some(name) => {
                                let name = name.to_string();
                                let _ = this.update(cx, |this, cx| this.follow(&name, window, cx));
                            }
                            None => external::open(target, cx),
                        })
                });
                Loading::Ready(Shown {
                    text,
                    markdown: Some(markdown),
                    source: None,
                })
            }
            Ok((text, None)) => {
                let source = cx.new(|cx| CodeBlock::new(text.text.clone(), String::new(), cx));
                Loading::Ready(Shown {
                    text,
                    markdown: None,
                    source: Some(source),
                })
            }
            Err(e) => Loading::Failed(e),
        };
        cx.notify();
    }

    /// Follows a link to a page; one that does not exist is written.
    fn follow(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let to = match wiki_page_named(&self.pages, name) {
            Some(page) => Goto::Page(page.path.clone()),
            None => Goto::New(name.replace('-', " ")),
        };
        self.go(to, window, cx);
    }
}

impl Render for WikiView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let content = if let Some(form) = &self.form {
            self.form(form.before.is_none(), &theme, cx)
        } else {
            match &self.shown {
                Loading::Idle => {
                    return div()
                        .flex()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .child(EmptyState::new(IconName::FileText, msg!("github-wiki-pick")))
                        .into_any_element();
                }
                Loading::Busy => div().child(Spinner::new()).into_any_element(),
                Loading::Failed(e) => ErrorState::new("github-wiki-page-error", e)
                    .on_retry(cx.listener(|this, _, _, cx| {
                        if let Some(path) = this.path.clone() {
                            this.open(path, cx);
                        }
                    }))
                    .into_any_element(),
                Loading::Ready(shown) => self.page(shown, &theme, cx),
            }
        };
        // Each page is read from its start.
        let id = SharedString::from(format!(
            "github-wiki-{}-{}",
            self.path.as_deref().unwrap_or_default(),
            self.form.is_some()
        ));
        div()
            .size_full()
            .child(
                div()
                    .id(id)
                    .size_full()
                    .overflow_y_scroll()
                    .child(div().p(px(16.0)).child(content))
                    .scrollbar(),
            )
            .children(self.confirm.as_ref().map(|(d, _)| d.clone()))
            .into_any_element()
    }
}
