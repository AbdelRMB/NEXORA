//! The file shown beside the tree: its text, its document, its image, or
//! only what is known of it.

use std::sync::Arc;

use gpui::{
    AnyElement, AppContext, ClipboardItem, Context, Entity, EventEmitter, Focusable, FontWeight, Image,
    ImageFormat, InteractiveElement, IntoElement, KeyDownEvent, ObjectFit, ParentElement, Pixels, Point,
    Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, StyledImage, Subscription,
    Window, div, img, prelude::FluentBuilder,
};
use nexora_core::{AppError, ErrorCode};
use nexora_files::{Content, Encoding, ImageKind, Preview};
use nexora_i18n::{Msg, msg};
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::code_view::{CodeView, LineActivated};
use nexora_widgets::data::{RelativeTime, now_millis};
use nexora_widgets::feedback::{EmptyState, ErrorState, Spinner};
use nexora_widgets::input::SearchInput;
use nexora_widgets::markdown::Markdown;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, Icon, IconButton, IconName, IconSize};

use super::state::icon_of;
use crate::files::Files;
use crate::views::git::model::split_path;

/// What is asked from the preview.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PreviewEvent {
    /// Open the file in the editor, at a line (0: none).
    Editor(u32),
    /// Open the file with the application of Windows.
    System,
    /// Open its menu.
    Menu(Point<Pixels>),
    /// Add it to the favourites, or remove it.
    Favorite,
    /// Show its changes.
    Changes,
    /// Back to the tree, in a narrow window.
    Back,
}

/// The content, ready to draw.
enum Body {
    Text {
        encoding: Encoding,
        partial: bool,
    },
    Image(Arc<Image>),
    /// Why nothing is drawn, and whether another application may do it.
    Nothing {
        why: Msg,
        opens: bool,
    },
}

enum State {
    Loading,
    Failed(AppError),
    Ready { size: u64, modified: i64, body: Body },
}

/// The file shown.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent switches of the display"
)]
pub(super) struct FilePreview {
    files: Files,
    project: String,
    path: String,
    state: State,
    /// Its text, to copy; empty without one.
    text: SharedString,
    code: Entity<CodeView>,
    /// A Markdown file, drawn.
    document: Option<(Entity<Markdown>, ScrollHandle)>,
    /// Shows the text of a document or of a drawing.
    source: bool,
    find: Entity<SearchInput>,
    finding: bool,
    /// Told by the view: the letter of git, favourite, alone on screen.
    pub(super) letter: Option<char>,
    pub(super) favorite: bool,
    pub(super) alone: bool,
    epoch: usize,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PreviewEvent> for FilePreview {}

fn format_of(kind: ImageKind) -> ImageFormat {
    match kind {
        ImageKind::Png => ImageFormat::Png,
        ImageKind::Jpeg => ImageFormat::Jpeg,
        ImageKind::Gif => ImageFormat::Gif,
        ImageKind::Webp => ImageFormat::Webp,
        ImageKind::Bmp => ImageFormat::Bmp,
        ImageKind::Ico => ImageFormat::Ico,
    }
}

/// The language of a file, for its colours: its extension, or its name.
fn language_of(path: &str) -> String {
    let (_, name) = split_path(path);
    let lower = name.to_lowercase();
    match lower.as_str() {
        "dockerfile" | "makefile" => lower,
        ".gitignore" | ".dockerignore" | ".env" | ".editorconfig" => "ini".into(),
        "cargo.lock" => "toml".into(),
        _ => lower.rsplit_once('.').map_or_default(|(_, ext)| ext.to_string()),
    }
}

fn is_document(path: &str) -> bool {
    matches!(language_of(path).as_str(), "md" | "markdown")
}

impl FilePreview {
    pub(super) fn new(files: Files, project: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let code = cx.new(|cx| CodeView::new(msg!("files-content"), cx));
        let find = cx.new(|cx| SearchInput::new(msg!("files-find"), msg!("files-find"), window, cx));
        let subscriptions = vec![
            cx.subscribe(&code, |_, _, e: &LineActivated, cx| {
                cx.emit(PreviewEvent::Editor(e.0));
            }),
            cx.subscribe(&find, |this: &mut Self, _, e: &Changed, cx| {
                this.code.update(cx, |c, cx| c.find(&e.0, cx));
                cx.notify();
            }),
            cx.subscribe(&find, |this: &mut Self, _, _: &Submitted, cx| this.step(1, cx)),
        ];
        Self {
            files,
            project,
            path: String::new(),
            state: State::Loading,
            text: SharedString::default(),
            code,
            document: None,
            source: false,
            find,
            finding: false,
            letter: None,
            favorite: false,
            alone: false,
            epoch: 0,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn path(&self) -> &str {
        &self.path
    }

    /// The line selected, 0 without one.
    pub(super) fn line(&self, cx: &gpui::App) -> u32 {
        self.code.read(cx).selected_line().unwrap_or(0)
    }

    /// Shows another file.
    pub(super) fn show(&mut self, path: &str, cx: &mut Context<Self>) {
        self.path = path.to_string();
        self.state = State::Loading;
        self.source = false;
        self.forget();
        self.load(true, cx);
        cx.notify();
    }

    /// Reads the file again: it may have changed on the disk.
    pub(super) fn reload(&mut self, cx: &mut Context<Self>) {
        self.load(false, cx);
    }

    fn load(&mut self, fresh: bool, cx: &mut Context<Self>) {
        self.epoch += 1;
        let epoch = self.epoch;
        let (files, project, path) = (self.files.clone(), self.project.clone(), self.path.clone());
        let known = match &self.state {
            State::Ready { size, modified, .. } if !fresh => Some((*size, *modified)),
            _ => None,
        };
        let task = cx.background_spawn(async move { files.preview(&project, &path) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.epoch != epoch {
                    return;
                }
                match result {
                    Ok(p) if known == Some((p.size, p.modified)) => return,
                    Ok(preview) => this.ready(preview, fresh, cx),
                    Err(e) => {
                        this.state = State::Failed(e);
                        this.forget();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Nothing of the last file is copied or searched.
    fn forget(&mut self) {
        self.text = SharedString::default();
        self.document = None;
        self.finding = false;
    }

    fn ready(&mut self, preview: Preview, fresh: bool, cx: &mut Context<Self>) {
        let mut source = None;
        let body = match preview.content {
            Content::Text { text, .. } if text.is_empty() => Body::Nothing {
                why: msg!("files-empty"),
                opens: false,
            },
            Content::Text {
                text,
                encoding,
                partial,
            } => {
                source = Some(text);
                Body::Text { encoding, partial }
            }
            Content::Image {
                kind,
                bytes,
                source: drawing,
            } => {
                source = drawing;
                Body::Image(Arc::new(Image::from_bytes(format_of(kind), bytes)))
            }
            Content::TooLarge => Body::Nothing {
                why: msg!("files-imageTooLarge"),
                opens: true,
            },
            Content::Binary => Body::Nothing {
                why: msg!("files-binary"),
                opens: true,
            },
        };
        let text = source.unwrap_or_default();
        if matches!(body, Body::Text { partial: false, .. }) && is_document(&self.path) {
            let old = self.document.take().filter(|_| !fresh);
            self.document = Some(if let Some((document, scroll)) = old {
                document.update(cx, |d, cx| {
                    d.replace(nexora_widgets::markdown::parse(&text), None, cx);
                });
                (document, scroll)
            } else {
                let scroll = ScrollHandle::new();
                let handle = scroll.clone();
                let document = cx.new(|cx| {
                    Markdown::new(&text, cx)
                        .windowed(handle)
                        .on_link(|url, _, cx| crate::views::github::external::open(url, cx))
                });
                (document, scroll)
            });
        } else {
            self.document = None;
        }
        let language = language_of(&self.path);
        self.code
            .update(cx, |c, cx| c.set_text(&text, &language, fresh, cx));
        self.text = text.into();
        self.state = State::Ready {
            size: preview.size,
            modified: preview.modified,
            body,
        };
    }

    /// The text of the file is on screen.
    fn reads_text(&self) -> bool {
        match &self.state {
            State::Ready { body, .. } => match body {
                Body::Text { .. } => self.document.is_none() || self.source,
                Body::Image(_) => self.source,
                Body::Nothing { .. } => false,
            },
            _ => false,
        }
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        self.code.update(cx, |c, cx| c.step(by, cx));
        cx.notify();
    }

    /// Opens the search in the file, or closes it.
    fn set_finding(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.finding = on;
        if on {
            // It looks in the text.
            self.source = true;
            window.focus(&self.find.focus_handle(cx), cx);
        } else {
            self.find.update(cx, |f, cx| f.clear(window, cx));
            window.focus(&self.code.focus_handle(cx), cx);
        }
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = event.keystroke.modifiers;
        match event.keystroke.key.as_str() {
            "f" if m.control && !m.alt && !m.shift && !self.text.is_empty() => {
                self.set_finding(true, window, cx);
            }
            "escape" if self.finding => self.set_finding(false, window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn copy(&self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(self.text.to_string()));
        Toasts::success(msg!("files-copied"), ToastOptions::default(), cx);
    }

    #[allow(clippy::too_many_lines, reason = "one row of buttons")]
    fn head(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (folder, name) = split_path(&self.path);
        let button = |id: &'static str, icon, label| IconButton::new(id, icon, label).size(ButtonSize::Sm);
        let star = button(
            "file-favorite",
            IconName::Star,
            if self.favorite {
                msg!("files-unfavorite")
            } else {
                msg!("files-favorite")
            },
        )
        .pressed(self.favorite);
        let star = if self.favorite {
            star.color(theme.palette.warning.into())
        } else {
            star
        };
        let has_text = !self.text.is_empty();
        let both = self.document.is_some()
            || (has_text
                && matches!(
                    &self.state,
                    State::Ready {
                        body: Body::Image(_),
                        ..
                    }
                ));
        let this = cx.entity().downgrade();
        let views = both.then(|| {
            SegmentedControl::new(
                "file-source",
                msg!("files-display"),
                vec![
                    Choice::new("rendered", msg!("files-rendered")),
                    Choice::new("source", msg!("files-source")),
                ],
                if self.source { "source" } else { "rendered" },
            )
            .on_change(move |value, _, cx| {
                let source = value.as_ref() == "source";
                let _ = this.update(cx, |this, cx| {
                    this.source = source;
                    this.finding &= source;
                    cx.notify();
                });
            })
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .h(px(44.0))
            .px(px(12.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .when(self.alone, |d| {
                d.child(
                    button("file-back", IconName::ArrowLeft, msg!("files-back"))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(PreviewEvent::Back))),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        Icon::new(icon_of(name))
                            .size(IconSize::Sm)
                            .color(theme.palette.text_muted),
                    )
                    .child(
                        div()
                            .flex_shrink(1.0)
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name.to_string()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_faint)
                            .child(folder.to_string()),
                    ),
            )
            .children(views.map(|v| div().flex().flex_none().items_center().mr(px(4.0)).child(v)))
            .when(has_text, |d| {
                d.child(
                    button("file-find", IconName::Search, msg!("files-find"))
                        .pressed(self.finding)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.set_finding(!this.finding, window, cx);
                        })),
                )
                .child(
                    button("file-copy", IconName::Copy, msg!("files-copy"))
                        .on_click(cx.listener(|this, _, _, cx| this.copy(cx))),
                )
            })
            .child(star.on_click(cx.listener(|_, _, _, cx| cx.emit(PreviewEvent::Favorite))))
            .child(
                button("file-more", IconName::MoreHorizontal, msg!("files-actions"))
                    .no_tooltip()
                    .on_click(cx.listener(|_, e: &gpui::ClickEvent, _, cx| {
                        cx.emit(PreviewEvent::Menu(e.position()));
                    })),
            )
            .child(
                Button::new("file-editor", msg!("files-editor"))
                    .size(ButtonSize::Sm)
                    .icon(IconName::ExternalLink)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let line = if this.reads_text() { this.line(cx) } else { 0 };
                        cx.emit(PreviewEvent::Editor(line));
                    })),
            )
    }

    /// Size, date, encoding and lines.
    fn facts(
        &self,
        size: u64,
        modified: i64,
        body: &Body,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let mut facts = vec![Format::of(cx).bytes(size)];
        if let Body::Text { encoding, .. } = body {
            facts.push(encoding.name().to_string());
        }
        if !self.text.is_empty() && !matches!(body, Body::Text { partial: true, .. }) {
            let count = self.code.read(cx).line_count();
            facts.push(t(&msg!("files-lines", count = count), cx).to_string());
        }
        let changes = self.letter.map(|_| {
            Button::new("file-changes", msg!("files-showChanges"))
                .size(ButtonSize::Xs)
                .icon(IconName::FileDiff)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(PreviewEvent::Changes)))
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .h(px(28.0))
            .px(px(16.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .text_size(text_px(text::XS.size))
            .text_color(theme.palette.text_faint)
            .children(facts)
            .when(modified > 0, |d| {
                d.child(RelativeTime::new("file-modified", modified).now(now_millis()))
            })
            .child(div().flex_1())
            .children(changes)
    }

    fn find_bar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (at, count) = self.code.read(cx).results();
        let button = |id: &'static str, icon, label| IconButton::new(id, icon, label).size(ButtonSize::Sm);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .px(px(12.0))
            .py(px(6.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(div().flex_1().min_w_0().child(self.find.clone()))
            .child(
                div()
                    .px(px(4.0))
                    .text_size(text_px(text::SM.size))
                    .text_color(theme.palette.text_muted)
                    .child(format!("{at}/{count}")),
            )
            .child(
                button("file-find-previous", IconName::ChevronUp, msg!("files-previous"))
                    .disabled(count == 0)
                    .on_click(cx.listener(|this, _, _, cx| this.step(-1, cx))),
            )
            .child(
                button("file-find-next", IconName::ChevronDown, msg!("files-next"))
                    .disabled(count == 0)
                    .on_click(cx.listener(|this, _, _, cx| this.step(1, cx))),
            )
            .child(
                button("file-find-close", IconName::X, msg!("files-findClose"))
                    .on_click(cx.listener(|this, _, window, cx| this.set_finding(false, window, cx))),
            )
    }

    fn body(&self, body: &Body, cx: &Context<Self>) -> AnyElement {
        if self.reads_text() {
            return self.code.clone().into_any_element();
        }
        match body {
            Body::Image(image) => div()
                .size_full()
                .p(px(16.0))
                .child(img(image.clone()).size_full().object_fit(ObjectFit::ScaleDown))
                .into_any_element(),
            Body::Text { .. } => {
                let Some((document, scroll)) = &self.document else {
                    return div().into_any_element();
                };
                div()
                    .id(SharedString::from(format!("file-document-{}", self.path)))
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(scroll)
                    .p(px(20.0))
                    .child(document.clone())
                    .into_any_element()
            }
            Body::Nothing { why, opens } => {
                let state = EmptyState::new(IconName::File, why.clone());
                center(if *opens {
                    state.action(
                        Button::new("file-system", msg!("files-openSystem"))
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(PreviewEvent::System))),
                    )
                } else {
                    state
                })
            }
        }
    }

    fn failed(&self, error: &AppError, cx: &Context<Self>) -> AnyElement {
        if error.code() == ErrorCode::PathNotFound {
            let state = EmptyState::new(IconName::File, msg!("files-gone"));
            return center(if self.letter.is_some() {
                state.action(
                    Button::new("file-gone-changes", msg!("files-showChanges"))
                        .size(ButtonSize::Sm)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(PreviewEvent::Changes))),
                )
            } else {
                state
            });
        }
        if error.code() == ErrorCode::PathOutsideRoot {
            return center(
                EmptyState::new(IconName::Link, msg!("files-outside"))
                    .description(msg!("files-outsideDescription")),
            );
        }
        ErrorState::new("file-error", error)
            .on_retry(cx.listener(|this, _, _, cx| {
                let path = this.path.clone();
                this.show(&path, cx);
            }))
            .into_any_element()
    }
}

fn center(child: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .size_full()
        .items_center()
        .justify_center()
        .child(child)
        .into_any_element()
}

impl Render for FilePreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let view = div()
            .id("file-preview")
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .on_key_down(cx.listener(Self::on_key))
            .child(self.head(&theme, cx));
        let content = match &self.state {
            State::Loading => center(Spinner::new()),
            State::Failed(e) => self.failed(e, cx),
            State::Ready { body, .. } => self.body(body, cx),
        };
        let facts = match &self.state {
            State::Ready { size, modified, body } => {
                Some(self.facts(*size, *modified, body, &theme, cx).into_any_element())
            }
            _ => None,
        };
        let partial = matches!(
            &self.state,
            State::Ready {
                body: Body::Text { partial: true, .. },
                ..
            }
        );
        view.children(facts)
            .when(partial, |d| {
                d.child(
                    div()
                        .flex_none()
                        .px(px(16.0))
                        .py(px(6.0))
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.warning)
                        .child(t(&msg!("files-partial"), cx)),
                )
            })
            .when(self.finding, |d| d.child(self.find_bar(&theme, cx)))
            .child(div().flex_1().min_h_0().child(content))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_comes_from_the_name() {
        for (path, language) in [
            ("src/main.rs", "rs"),
            ("Dockerfile", "dockerfile"),
            (".gitignore", "ini"),
            ("a/README.MD", "md"),
            ("LICENSE", ""),
        ] {
            assert_eq!(language_of(path), language, "{path}");
        }
        assert!(is_document("README.md") && !is_document("a.rs"));
    }
}
