//! A gist being written: its description, who sees it, and its files.

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{Gist, GistDraft, MAX_GIST_FILES, valid_gist_name};
use nexora_i18n::{Msg, Text, msg};
use nexora_snippets::detect;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::code_editor::CodeEditor;
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::extension;
use crate::github::GitHubService;

/// Height of the text of a file.
const TEXT_HEIGHT: f32 = 260.0;

/// The form is done: the gist saved, or nothing.
#[derive(Clone, Debug)]
pub(super) struct Written(pub(super) Option<Box<Gist>>);

/// A file being written.
struct File {
    /// Tells the files apart on the screen.
    key: usize,
    /// Its name on GitHub, when it is there.
    former: Option<String>,
    name: Entity<TextField>,
    code: Entity<CodeEditor>,
    _changed: [Subscription; 2],
}

/// The form of a gist.
pub(super) struct GistForm {
    github: GitHubService,
    was: Option<Gist>,
    description: Entity<TextField>,
    public: bool,
    files: Vec<File>,
    next: usize,
    /// What the form showed first.
    first: GistDraft,
    busy: bool,
    error: Option<AppError>,
    _changed: Subscription,
}

impl std::fmt::Debug for GistForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GistForm").finish_non_exhaustive()
    }
}

impl EventEmitter<Written> for GistForm {}

impl GistForm {
    /// The form of `was`, or of a new gist.
    pub(super) fn new(
        github: GitHubService,
        was: Option<Gist>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let description = cx.new(|cx| {
            TextField::new(
                msg!("github-gists-description"),
                msg!("github-gists-descriptionHint"),
                window,
                cx,
            )
        });
        let changed = cx.subscribe(&description, |_, _, _: &Changed, cx| cx.notify());
        let mut this = Self {
            github,
            description,
            public: was.as_ref().is_some_and(|g| g.public),
            files: Vec::new(),
            next: 0,
            first: GistDraft::default(),
            busy: false,
            error: None,
            was: None,
            _changed: changed,
        };
        if let Some(gist) = &was {
            let about = gist.description.clone().unwrap_or_default();
            this.description
                .update(cx, |f, cx| f.set_text(&about, window, cx));
            for file in gist.files() {
                let code = file.content.clone().unwrap_or_default();
                this.add(Some(file.filename.clone()), &code, window, cx);
            }
        } else {
            this.add(None, "", window, cx);
        }
        this.was = was;
        this.first = this.draft(cx);
        window.focus(&this.description.focus_handle(cx), cx);
        this
    }

    fn add(&mut self, former: Option<String>, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let name = cx.new(|cx| TextField::new(msg!("github-gists-file"), Text::data("notes.md"), window, cx));
        let shown = former.clone().unwrap_or_default();
        let code = cx.new(|cx| {
            CodeEditor::new(
                msg!("github-gists-content"),
                msg!("github-gists-content"),
                extension(&shown),
                window,
                cx,
            )
        });
        name.update(cx, |f, cx| f.set_text(&shown, window, cx));
        code.update(cx, |c, cx| c.load_text(text, cx));
        let key = self.next;
        self.next += 1;
        let changed = [
            cx.subscribe(&name, move |this: &mut Self, _, _: &Changed, cx| {
                this.colour(key, cx);
            }),
            cx.subscribe(&code, move |this: &mut Self, _, _: &Changed, cx| {
                this.colour(key, cx);
            }),
        ];
        self.files.push(File {
            key,
            former,
            name,
            code,
            _changed: changed,
        });
        cx.notify();
    }

    /// Colours a file by the end of its name, else by what it holds.
    fn colour(&mut self, key: usize, cx: &mut Context<Self>) {
        if let Some(file) = self.files.iter().find(|f| f.key == key) {
            let by_name = extension(file.name.read(cx).text(cx)).to_string();
            let language = if by_name.is_empty() {
                detect(&file.code.read(cx).text(cx)).to_string()
            } else {
                by_name
            };
            file.code.update(cx, |c, cx| c.set_language(&language, cx));
        }
        self.error = None;
        cx.notify();
    }

    fn draft(&self, cx: &gpui::App) -> GistDraft {
        GistDraft {
            description: self.description.read(cx).text(cx).to_string(),
            public: self.public,
            files: self
                .files
                .iter()
                .map(|f| {
                    let name = f.name.read(cx).text(cx).trim().to_string();
                    (f.former.clone(), name, f.code.read(cx).text(cx))
                })
                .collect(),
        }
    }

    /// Something typed would be lost.
    pub(super) fn dirty(&self, cx: &gpui::App) -> bool {
        self.draft(cx) != self.first
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let (github, was, draft) = (self.github.clone(), self.was.clone(), self.draft(cx));
        let task = cx.background_spawn(async move { github.save_gist(was.as_ref(), &draft) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(gist) => {
                        Toasts::success(msg!("github-gists-saved"), ToastOptions::default(), cx);
                        cx.emit(Written(Some(Box::new(gist))));
                    }
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn head(&self, ready: bool, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let title = if self.was.is_some() {
            msg!("github-gists-edit")
        } else {
            msg!("github-gists-new")
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .h(px(44.0))
            .px(px(16.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(&title, cx)),
            )
            .child(
                Button::new("github-gist-cancel", msg!("ui-confirm-cancel"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.busy)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Written(None)))),
            )
            .child(
                Button::new("github-gist-save", msg!("github-pulls-editSave"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Primary)
                    .loading(self.busy)
                    .disabled(self.busy || !ready)
                    .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
            )
    }

    fn visibility(&self, cx: &mut Context<Self>) -> Field {
        let this = cx.entity().downgrade();
        let hint = if self.public {
            msg!("github-gists-publicHint")
        } else {
            msg!("github-gists-secretHint")
        };
        let control = SegmentedControl::new(
            "github-gist-visibility",
            msg!("github-gists-visibility"),
            vec![
                Choice::new("secret", msg!("github-gists-secret")),
                Choice::new("public", msg!("github-gists-public")),
            ],
            if self.public { "public" } else { "secret" },
        )
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.public = value.as_ref() == "public";
                cx.notify();
            });
        });
        Field::new(msg!("github-gists-visibility"), control).description(hint)
    }

    fn file(&self, i: usize, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let file = &self.files[i];
        let name = file.name.read(cx).text(cx).trim().to_string();
        let twice = self.files[..i]
            .iter()
            .any(|f| f.name.read(cx).text(cx).trim() == name);
        let why: Option<Msg> = if name.is_empty() {
            None
        } else if twice {
            Some(msg!("github-gists-twice"))
        } else {
            (!valid_gist_name(&name)).then(|| msg!("github-gists-badName"))
        };
        let key = file.key;
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().w(px(320.0)).child(file.name.clone()))
                    .child(div().flex_1())
                    .when(self.files.len() > 1, |d| {
                        d.child(
                            IconButton::new(
                                ("github-gist-file-remove", key),
                                IconName::Trash2,
                                msg!("github-gists-removeFile"),
                            )
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .disabled(self.busy)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.files.retain(|f| f.key != key);
                                window.focus(&this.description.focus_handle(cx), cx);
                                cx.notify();
                            })),
                        )
                    }),
            )
            .children(why.map(|why| {
                div()
                    .text_size(text_px(text::XS.size))
                    .text_color(p.danger)
                    .child(t(&why, cx))
            }))
            .child(
                div()
                    .h(px(TEXT_HEIGHT))
                    .p(px(8.0))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.bg_subtle)
                    .child(file.code.clone()),
            )
            .into_any_element()
    }
}

impl Render for GistForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let draft = self.draft(cx);
        let ready = draft.files.iter().enumerate().all(|(i, (_, name, text))| {
            valid_gist_name(name)
                && !text.trim().is_empty()
                && !draft.files[..i].iter().any(|(_, n, _)| n == name)
        });
        let files: Vec<AnyElement> = (0..self.files.len()).map(|i| self.file(i, &theme, cx)).collect();
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(self.head(ready, &theme, cx))
            .child(
                div()
                    .id("github-gist-form")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(px(16.0))
                    .p(px(16.0))
                    .overflow_y_scroll()
                    .children(self.error.as_ref().map(|e| {
                        div()
                            .flex_none()
                            .text_size(text_px(text::SM.size))
                            .text_color(theme.palette.danger)
                            .child(t(&Msg::error(e), cx))
                    }))
                    .child(div().flex_none().child(Field::new(
                        msg!("github-gists-description"),
                        self.description.clone(),
                    )))
                    .when(self.was.is_none(), |d| {
                        d.child(div().flex_none().child(self.visibility(cx)))
                    })
                    .children(files)
                    .child(
                        div().flex().flex_none().child(
                            Button::new("github-gist-file-add", msg!("github-gists-addFile"))
                                .icon(IconName::Plus)
                                .size(ButtonSize::Sm)
                                .disabled(self.busy || self.files.len() >= MAX_GIST_FILES)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add(None, "", window, cx);
                                    if let Some(file) = this.files.last() {
                                        window.focus(&file.name.focus_handle(cx), cx);
                                    }
                                })),
                        ),
                    )
                    .scrollbar(),
            )
    }
}
