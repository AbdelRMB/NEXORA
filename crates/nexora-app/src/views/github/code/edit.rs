//! A file written on GitHub without a clone: created, changed or renamed.
//! Nothing is sent before the commit dialog is confirmed.

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use nexora_files::{Encoding, encode};
use nexora_github::{FileChange, TreeEntry};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::editor::{Editor, EditorEvent};
use nexora_widgets::feedback::{Badge, EmptyState};
use nexora_widgets::input::TextField;
use nexora_widgets::markdown::Markdown;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use super::super::conversation::markdown;
use super::commit::{CommitClosed, CommitDialog, Proposal};
use super::{At, CodeOpened};
use crate::github::{CodeCommit, GitHubService};
use crate::views::files::language_of;
use crate::views::git::model::split_path;

/// The file as it was read.
#[derive(Clone, Debug)]
pub struct Original {
    /// Where it is.
    pub entry: TreeEntry,
    /// Its text and how it is written; `None`: it can only be renamed.
    pub text: Option<(String, Encoding)>,
}

/// The editor was left.
#[derive(Clone, Debug)]
pub enum EditClosed {
    /// Without a commit; what to show instead, if something was chosen.
    Left(Option<CodeOpened>),
    /// With this commit; the file at this path.
    Committed(CodeCommit, String),
}

/// A path as typed: `/` between folders, none at the start.
fn clean(path: &str) -> String {
    path.trim().replace('\\', "/").trim_start_matches('/').to_string()
}

fn is_document(path: &str) -> bool {
    matches!(language_of(path).as_str(), "md" | "markdown")
}

/// What is shown below the path.
enum Shown {
    Editor,
    Preview(Entity<Markdown>),
    /// The preview of nothing.
    Empty,
}

/// The editor.
pub struct FileEdit {
    github: GitHubService,
    project: String,
    at: At,
    original: Option<Original>,
    path: Entity<TextField>,
    editor: Entity<Editor>,
    shown: Shown,
    /// Chosen while something was not committed.
    leaving: Option<CodeOpened>,
    asking: bool,
    dialog: Option<(Entity<CommitDialog>, Subscription)>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for FileEdit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileEdit")
            .field("project", &self.project)
            .field("at", &self.at)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<EditClosed> for FileEdit {}

impl FileEdit {
    /// Opens the editor on `original`, or on a new file.
    pub fn new(
        github: GitHubService,
        project: String,
        at: At,
        original: Option<Original>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let path =
            cx.new(|cx| TextField::new(msg!("github-edit-path"), msg!("github-edit-pathHint"), window, cx));
        let editor = cx.new(|cx| Editor::new(msg!("github-code-content"), window, cx));
        let name = original.as_ref().map_or_default(|o| o.entry.path.clone());
        path.update(cx, |f, cx| f.set_text(&name, window, cx));
        let content = original
            .as_ref()
            .map_or(Some(""), |o| o.text.as_ref().map(|(text, _)| text.as_str()));
        let format = nexora_editor::Format::default();
        editor.update(cx, |e, cx| {
            e.open(
                content.unwrap_or_default(),
                &language_of(&name),
                content.is_none(),
                &format,
                cx,
            );
        });
        let first = if name.is_empty() || content.is_none() {
            path.focus_handle(cx)
        } else {
            editor.focus_handle(cx)
        };
        window.focus(&first, cx);
        let subscriptions = vec![
            cx.subscribe(&path, |_, _, _: &Changed, cx| cx.notify()),
            cx.subscribe_in(
                &editor,
                window,
                |this: &mut Self, _, e: &EditorEvent, window, cx| match e {
                    EditorEvent::Save => this.propose(window, cx),
                    EditorEvent::Changed => cx.notify(),
                    _ => {}
                },
            ),
        ];
        Self {
            github,
            project,
            at,
            original,
            path,
            editor,
            shown: Shown::Editor,
            leaving: None,
            asking: false,
            dialog: None,
            _subscriptions: subscriptions,
        }
    }

    fn typed_path(&self, cx: &gpui::App) -> String {
        clean(self.path.read(cx).text(cx))
    }

    /// Whether the text can be edited, and not only the path.
    fn has_text(&self) -> bool {
        self.original.as_ref().is_none_or(|o| o.text.is_some())
    }

    /// Something typed would be lost.
    pub fn is_changed(&self, cx: &gpui::App) -> bool {
        let before = self.original.as_ref().map_or("", |o| o.entry.path.as_str());
        self.editor.read(cx).is_modified() || self.typed_path(cx) != before
    }

    /// What the commit changes; none when there is nothing to commit, or
    /// when the text cannot be written as the file is.
    fn changes(&self, cx: &gpui::App) -> Vec<FileChange> {
        let path = self.typed_path(cx);
        if path.is_empty() {
            return Vec::new();
        }
        let write = |encoding, executable| {
            encode(&self.editor.read(cx).text(), encoding).map(|content| FileChange::Write {
                path: path.clone(),
                content,
                executable,
            })
        };
        let Some(o) = &self.original else {
            return write(Encoding::Utf8, false).into_iter().collect();
        };
        let from = o.entry.path.clone();
        let moved = path != from;
        let modified = self.editor.read(cx).is_modified();
        match &o.text {
            Some((_, encoding)) if modified => {
                let Some(new) = write(*encoding, o.entry.executable) else {
                    return Vec::new();
                };
                if moved {
                    vec![new, FileChange::Delete { path: from }]
                } else {
                    vec![new]
                }
            }
            _ if moved => vec![FileChange::Move {
                from,
                to: path,
                blob: o.entry.sha.clone(),
                executable: o.entry.executable,
            }],
            _ => Vec::new(),
        }
    }

    /// The message proposed for the commit.
    fn title(&self, path: &str) -> Msg {
        let name = split_path(path).1.to_string();
        match &self.original {
            None => msg!("github-edit-createMessage", name = name),
            Some(o) if o.entry.path != path => msg!(
                "github-edit-renameMessage",
                from = o.entry.path.clone(),
                to = path.to_string()
            ),
            Some(_) => msg!("github-edit-updateMessage", name = name),
        }
    }

    /// Opens the commit dialog.
    fn propose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let changes = self.changes(cx);
        if changes.is_empty() || self.dialog.is_some() {
            return;
        }
        let path = self.typed_path(cx);
        let new = self.original.as_ref().is_none_or(|o| o.entry.path != path);
        let what = Proposal {
            at: self.at.clone(),
            title: t(&self.title(&path), cx).to_string(),
            changes,
            new_path: new.then(|| path.clone()),
        };
        let (github, project) = (self.github.clone(), self.project.clone());
        let dialog = cx.new(|cx| CommitDialog::new(github, project, what, window, cx));
        let done = cx.subscribe(&dialog, move |this: &mut Self, _, closed: &CommitClosed, cx| {
            this.dialog = None;
            if let Some(made) = closed.0.clone() {
                this.editor.update(cx, Editor::mark_saved);
                cx.emit(EditClosed::Committed(made, path.clone()));
            }
            cx.notify();
        });
        self.dialog = Some((dialog, done));
        cx.notify();
    }

    /// Leaves for `next`; asks first when something would be lost.
    pub fn leave(&mut self, next: Option<CodeOpened>, cx: &mut Context<Self>) {
        if self.is_changed(cx) {
            self.leaving = next;
            self.asking = true;
        } else {
            cx.emit(EditClosed::Left(next));
        }
        cx.notify();
    }

    fn show_preview(&mut self, on: bool, cx: &mut Context<Self>) {
        self.shown = if on {
            markdown(&self.editor.read(cx).text(), cx).map_or(Shown::Empty, Shown::Preview)
        } else {
            Shown::Editor
        };
        cx.notify();
    }

    /// The question asked before what was typed is lost.
    fn question(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = theme.palette;
        let message = t(&msg!("github-edit-notCommitted"), cx);
        self.asking.then(|| {
            div()
                .id("github-edit-question")
                .accessible(Role::Alert, message.clone())
                .flex()
                .flex_wrap()
                .flex_none()
                .items_center()
                .gap(px(8.0))
                .px(px(16.0))
                .py(px(8.0))
                .border_b_1()
                .border_color(p.border)
                .bg(p.surface)
                .child(div().flex_1().text_color(p.warning).child(message))
                .child(
                    Button::new("github-edit-keep", msg!("github-edit-keep"))
                        .size(ButtonSize::Sm)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.asking = false;
                            this.leaving = None;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("github-edit-discard", msg!("github-edit-discard"))
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Danger)
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.emit(EditClosed::Left(this.leaving.take()));
                        })),
                )
                .into_any_element()
        })
    }

    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        let fill = || div().flex().flex_col().flex_1().min_h_0().min_w_0();
        match &self.shown {
            _ if !self.has_text() => fill()
                .items_center()
                .justify_center()
                .child(EmptyState::new(IconName::File, msg!("github-edit-pathOnly")))
                .into_any_element(),
            Shown::Preview(view) => fill()
                .child(
                    div()
                        .id("github-edit-preview")
                        .flex_1()
                        .min_h_0()
                        .p(px(16.0))
                        .overflow_y_scroll()
                        .child(view.clone())
                        .scrollbar(),
                )
                .into_any_element(),
            Shown::Empty => fill()
                .p(px(16.0))
                .child(t(&msg!("files-empty"), cx))
                .into_any_element(),
            Shown::Editor => fill().child(self.editor.clone()).into_any_element(),
        }
    }
}

impl Render for FileEdit {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let p = theme.palette;
        let ready = !self.changes(cx).is_empty();
        let document = self.has_text() && is_document(&self.typed_path(cx));
        if !document {
            self.shown = Shown::Editor;
        }
        let this = cx.entity().downgrade();
        let modes = document.then(|| {
            SegmentedControl::new(
                "github-edit-mode",
                msg!("github-edit-mode"),
                vec![
                    Choice::new("edit", msg!("github-edit-write")),
                    Choice::new("preview", msg!("github-edit-preview")),
                ],
                if matches!(self.shown, Shown::Editor) {
                    "edit"
                } else {
                    "preview"
                },
            )
            .on_change(move |value, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.show_preview(value.as_ref() == "preview", cx);
                });
            })
        });
        let question = self.question(&theme, cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .flex_none()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(16.0))
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(p.border)
                    .child(div().flex_1().min_w(px(200.0)).child(self.path.clone()))
                    .child(Badge::new(Text::data(self.at.label.clone())))
                    .children(modes)
                    .child(
                        Button::new("github-edit-leave", msg!("ui-confirm-cancel"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|this, _, _, cx| this.leave(None, cx))),
                    )
                    .child(
                        Button::new("github-edit-propose", msg!("github-edit-propose"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Primary)
                            .disabled(!ready)
                            .on_click(cx.listener(|this, _, window, cx| this.propose(window, cx))),
                    ),
            )
            .children(question)
            .child(self.body(cx))
            .child(
                div()
                    .flex_none()
                    .px(px(16.0))
                    .py(px(4.0))
                    .border_t_1()
                    .border_color(p.border)
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_muted)
                    .child(t(&msg!("github-edit-hint"), cx)),
            )
            .children(self.dialog.as_ref().map(|(d, _)| d.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_path_is_that_of_a_repository() {
        assert_eq!(clean(" /docs\\a b.md "), "docs/a b.md");
        assert_eq!(clean("/"), "");
    }
}
