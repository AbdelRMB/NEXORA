//! The form of a release: tag (existing or new, from a branch or a
//! commit), title, notes (written by GitHub on request), draft and
//! pre-release. Saving sends it to GitHub.

use gpui::{
    AppContext, Context, Entity, EventEmitter, Focusable, IntoElement, ParentElement, Render, Styled, Window,
    div, prelude::FluentBuilder,
};
use nexora_github::{Release, ReleaseDraft};
use nexora_i18n::{Msg, msg};
use nexora_ui::scale::px;
use nexora_ui::text_input::Changed;
use nexora_widgets::choice::Checkbox;
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::feedback::{StatusText, Tone};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::markdown_editor::MarkdownEditor;
use nexora_widgets::{Button, ButtonVariant, IconName};

use crate::github::GitHubService;
use crate::views::github::reactions::writing;

/// The release saved; `None` when the form was closed.
#[derive(Clone, Debug)]
pub struct ReleaseSaved(pub Option<Release>);

/// Makes or changes a release.
#[allow(clippy::struct_excessive_bools, reason = "the boxes of the form")]
pub struct ReleaseDialog {
    github: GitHubService,
    project: String,
    /// The release changed; none for a new one.
    id: Option<u64>,
    tag: Entity<TextField>,
    target: Entity<TextField>,
    name: Entity<TextField>,
    body: Entity<MarkdownEditor>,
    draft: bool,
    prerelease: bool,
    generate: bool,
    busy: bool,
    error: Option<Msg>,
    answered: bool,
    _subscriptions: Vec<gpui::Subscription>,
}

impl std::fmt::Debug for ReleaseDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReleaseDialog").finish_non_exhaustive()
    }
}

impl EventEmitter<ReleaseSaved> for ReleaseDialog {}

impl ReleaseDialog {
    /// The form, filled from `release` when one is changed.
    pub fn new(
        github: GitHubService,
        project: String,
        release: Option<&Release>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = |label: Msg, hint: Msg, value: String, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut f = TextField::new(label, hint, window, cx);
                f.set_text(&value, window, cx);
                f
            })
        };
        let r = release.cloned().unwrap_or_default();
        let tag = field(
            msg!("github-releases-tag"),
            msg!("github-releases-tagHint"),
            r.tag_name.clone(),
            window,
            cx,
        );
        let target = field(
            msg!("github-releases-target"),
            msg!("github-releases-targetHint"),
            if release.is_some() {
                r.target_commitish.clone()
            } else {
                String::new()
            },
            window,
            cx,
        );
        let name = field(
            msg!("github-releases-title"),
            msg!("github-releases-titleHint"),
            r.name.clone().unwrap_or_default(),
            window,
            cx,
        );
        let body = writing(
            &github,
            &project,
            (msg!("github-releases-notes"), msg!("github-releases-notesHint")),
            10,
            window,
            cx,
        );
        body.update(cx, |f, cx| {
            f.set_text(r.body.as_deref().unwrap_or_default(), window, cx);
        });
        let mut subscriptions: Vec<gpui::Subscription> = [&tag, &target, &name]
            .into_iter()
            .map(|f| cx.subscribe(f, |_, _, _: &Changed, cx| cx.notify()))
            .collect();
        subscriptions.push(cx.subscribe(&body, |_, _, _: &Changed, cx| cx.notify()));
        let first = tag.focus_handle(cx);
        dialog::open(
            vec![
                first.clone(),
                target.focus_handle(cx),
                name.focus_handle(cx),
                body.focus_handle(cx),
                cx.focus_handle(),
            ],
            window,
            cx,
        );
        window.focus(&first, cx);
        Self {
            github,
            project,
            id: release.as_ref().map(|r| r.id),
            tag,
            target,
            name,
            body,
            draft: release.as_ref().is_some_and(|r| r.draft),
            prerelease: r.prerelease,
            generate: false,
            busy: false,
            error: None,
            answered: false,
            _subscriptions: subscriptions,
        }
    }

    fn draft_of(&self, cx: &Context<Self>) -> ReleaseDraft {
        let text = |f: &Entity<TextField>| f.read(cx).text(cx).to_string();
        ReleaseDraft {
            tag: text(&self.tag).trim().to_string(),
            target: text(&self.target).trim().to_string(),
            name: text(&self.name).trim().to_string(),
            body: self.body.read(cx).text(cx).to_string(),
            draft: self.draft,
            prerelease: self.prerelease,
            generate_notes: self.generate && self.id.is_none(),
        }
    }

    fn close(&mut self, saved: Option<Release>, window: &mut Window, cx: &mut Context<Self>) {
        if self.answered {
            return;
        }
        self.answered = true;
        dialog::close(window, cx);
        cx.emit(ReleaseSaved(saved));
    }

    /// Asks GitHub for the notes of the tag typed, and puts them in.
    fn fill_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.draft_of(cx);
        if draft.tag.is_empty() || self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let (github, project) = (self.github.clone(), self.project.clone());
        let task =
            cx.background_spawn(async move { github.release_notes(&project, &draft.tag, &draft.target) });
        let body = self.body.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(notes) => body.update(cx, |f, cx| f.set_text(&notes, window, cx)),
                    Err(e) => this.error = Some(Msg::error(&e)),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.draft_of(cx);
        if let Err(e) = draft.validate() {
            self.error = Some(Msg::error(&e));
            cx.notify();
            return;
        }
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let (github, project, id) = (self.github.clone(), self.project.clone(), self.id);
        let task = cx.background_spawn(async move { github.save_release(&project, id, &draft) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(release) => this.close(Some(release), window, cx),
                    Err(e) => this.error = Some(Msg::error(&e)),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for ReleaseDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let check = |id: &'static str, label: Msg, on: bool, set: fn(&mut Self, bool)| {
            let this = this.clone();
            Checkbox::new(id, label, on).on_change(move |on, _, cx| {
                let _ = this.update(cx, |d, cx| {
                    set(d, on);
                    cx.notify();
                });
            })
        };
        let new = self.id.is_none();
        let empty_tag = self.tag.read(cx).text(cx).trim().is_empty();
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("release-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|this, _, window, cx| this.close(None, window, cx))),
            )
            .child(
                Button::new(
                    "release-save",
                    if new {
                        msg!("github-releases-create")
                    } else {
                        msg!("github-releases-save")
                    },
                )
                .variant(ButtonVariant::Primary)
                .disabled(self.busy || empty_tag)
                .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            );
        let close = this.clone();
        Dialog::new(if new {
            msg!("github-releases-newTitle")
        } else {
            msg!("github-releases-editTitle")
        })
        .size(DialogSize::Lg)
        .body(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex_1()
                                .child(Field::new(msg!("github-releases-tag"), self.tag.clone())),
                        )
                        .child(
                            div().flex_1().child(
                                Field::new(msg!("github-releases-target"), self.target.clone())
                                    .description(msg!("github-releases-targetHelp")),
                            ),
                        ),
                )
                .child(Field::new(msg!("github-releases-title"), self.name.clone()))
                .child(Field::new(msg!("github-releases-notes"), self.body.clone()))
                .child(
                    div().flex().child(
                        Button::new("release-generate", msg!("github-releases-generate"))
                            .icon(IconName::Sparkles)
                            .variant(ButtonVariant::Secondary)
                            .disabled(self.busy || empty_tag)
                            .on_click(cx.listener(|this, _, window, cx| this.fill_notes(window, cx))),
                    ),
                )
                .child(check(
                    "release-draft",
                    msg!("github-releases-asDraft"),
                    self.draft,
                    |d, on| d.draft = on,
                ))
                .child(check(
                    "release-prerelease",
                    msg!("github-releases-asPrerelease"),
                    self.prerelease,
                    |d, on| d.prerelease = on,
                ))
                .when(new, |d| {
                    d.child(check(
                        "release-generate-notes",
                        msg!("github-releases-addGenerated"),
                        self.generate,
                        |d, on| d.generate = on,
                    ))
                })
                .children(self.error.clone().map(|e| StatusText::new(Tone::Danger, e))),
        )
        .footer(footer)
        .on_close(move |window, cx| {
            let _ = close.update(cx, |d, cx| d.close(None, window, cx));
        })
    }
}
