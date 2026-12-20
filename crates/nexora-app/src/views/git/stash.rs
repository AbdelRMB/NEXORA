//! The Stashes part: put the changes aside (message, untracked files,
//! staged changes only), list, look at, apply, pop and drop the entries;
//! and the banner that offers back the changes left on a branch.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder,
    uniform_list,
};
use nexora_git::{Stash, StashOptions};
use nexora_i18n::{Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::Checkbox;
use nexora_widgets::data::RelativeTime;
use nexora_widgets::dialog::Confirmation;
use nexora_widgets::feedback::{EmptyState, ErrorState, Spinner};
use nexora_widgets::input::TextField;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::diff::{self, Prepared};
use super::{GitView, Loaded, notify};
use crate::git::{Details, LEFT_CHANGES_PREFIX};

/// Height of a stash row.
const ROW: f32 = 40.0;

/// What the Stashes part remembers.
pub(super) struct State {
    message: Entity<TextField>,
    text: String,
    untracked: bool,
    staged_only: bool,
    list: Loaded<Vec<Stash>>,
    selected: Option<u32>,
    diff: Option<Loaded<Rc<Prepared>>>,
}

impl State {
    pub(super) fn new(
        window: &mut Window,
        cx: &mut Context<GitView>,
        subscriptions: &mut Vec<Subscription>,
    ) -> Self {
        let message = cx.new(|cx| TextField::new(msg!("git-stash-message"), Text::data(""), window, cx));
        subscriptions.push(cx.subscribe(&message, |this: &mut GitView, _, e: &Changed, cx| {
            this.stashes.text.clone_from(&e.0);
            cx.notify();
        }));
        Self {
            message,
            text: String::new(),
            untracked: true,
            staged_only: false,
            list: Loaded::Loading,
            selected: None,
            diff: None,
        }
    }
}

/// The stash left on `branch`, if any.
fn left_on<'a>(stashes: &'a [Stash], branch: &str) -> Option<&'a Stash> {
    let marker = format!("{LEFT_CHANGES_PREFIX}{branch}");
    stashes.iter().find(|s| s.message.ends_with(&marker))
}

impl GitView {
    /// Number of stashes, once read.
    pub(super) fn stash_count(&self) -> usize {
        self.stashes.list.ready().map_or(0, Vec::len)
    }

    /// Reads the stash list (also for the banner of the changes left on
    /// the branch).
    pub(super) fn load_stashes(&mut self, cx: &mut Context<Self>) {
        let (service, id) = (self.service.clone(), self.id.clone());
        let task = cx.background_spawn(async move { service.stashes(&id) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(list) = &result
                    && this
                        .stashes
                        .selected
                        .is_some_and(|i| !list.iter().any(|s| s.index == i))
                {
                    this.stashes.selected = None;
                    this.stashes.diff = None;
                }
                this.stashes.list = match result {
                    Ok(list) => Loaded::Ready(list),
                    Err(e) => Loaded::Failed(e),
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn select_stash(&mut self, index: u32, window: &mut Window, cx: &mut Context<Self>) {
        self.stashes.selected = Some(index);
        self.stashes.diff = Some(Loaded::Loading);
        self.work(
            window,
            cx,
            move |s, id| s.stash_diff(id, index),
            move |this, result, _, _| {
                if this.stashes.selected != Some(index) {
                    return;
                }
                this.stashes.diff = Some(match result {
                    Ok(files) => Loaded::Ready(Rc::new(diff::prepare(files, true))),
                    Err(e) => Loaded::Failed(e),
                });
            },
        );
        cx.notify();
    }

    fn save_stash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let options = StashOptions {
            message: self.stashes.text.trim().to_string(),
            untracked: self.stashes.untracked && !self.stashes.staged_only,
            staged_only: self.stashes.staged_only,
        };
        self.work(
            window,
            cx,
            move |s, id| s.stash_push(id, &options),
            |this, result, window, cx| {
                if result.is_ok() {
                    this.stashes.text.clear();
                    this.stashes
                        .message
                        .update(cx, |f, cx| f.set_text("", window, cx));
                }
                notify(result, Some(msg!("git-stash-saved")), cx);
                this.load_stashes(cx);
            },
        );
    }

    fn apply_stash(&mut self, index: u32, pop: bool, window: &mut Window, cx: &mut Context<Self>) {
        let done = if pop {
            msg!("git-stash-popped")
        } else {
            msg!("git-stash-applied")
        };
        self.work(
            window,
            cx,
            move |s, id| s.stash_apply(id, index, pop),
            move |this, result, _window, cx| {
                notify(result, Some(done), cx);
                this.load_stashes(cx);
            },
        );
    }

    fn ask_drop(&mut self, stash: &Stash, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(msg!("git-stash-dropTitle"), msg!("git-stash-dropConfirm"));
        spec.consequences = vec![msg!("git-stash-dropLost", message = stash.message.clone()).into()];
        let index = stash.index;
        self.confirm(spec, window, cx, move |this, _, window, cx| {
            this.work(
                window,
                cx,
                move |s, id| s.stash_drop(id, index),
                |this, result, _window, cx| {
                    notify(result, None, cx);
                    this.load_stashes(cx);
                },
            );
        });
    }

    /// The banner shown when changes were left on the current branch.
    pub(super) fn left_changes_banner(
        &self,
        details: &Details,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let branch = &details.status.head.branch;
        let list = self.stashes.list.ready()?;
        let stash = left_on(list, branch)?;
        let (index, dropped) = (stash.index, stash.clone());
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(12.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(theme.palette.border)
                .bg(theme.palette.info.alpha(0.08))
                .text_color(theme.palette.info)
                .text_size(text_px(text::XS.size))
                .child(nexora_widgets::Icon::new(IconName::Archive))
                .child(
                    div()
                        .flex_1()
                        .child(t(&msg!("git-left-message", branch = branch.clone()), cx)),
                )
                .child(
                    Button::new("git-left-restore", msg!("git-left-restore"))
                        .size(ButtonSize::Xs)
                        .variant(ButtonVariant::Secondary)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.work(
                                window,
                                cx,
                                move |s, id| s.stash_apply(id, index, true),
                                |this, result, _window, cx| {
                                    notify(result, Some(msg!("git-left-restored")), cx);
                                    this.load_stashes(cx);
                                },
                            );
                        })),
                )
                .child(
                    Button::new("git-left-discard", msg!("git-left-discard"))
                        .size(ButtonSize::Xs)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let branch = this
                                .details
                                .ready()
                                .map_or_else(String::new, |d| d.status.head.branch.clone());
                            let mut spec =
                                Confirmation::new(msg!("git-left-discardTitle"), msg!("git-left-discard"));
                            spec.consequences = vec![msg!("git-left-discardWhat", branch = branch).into()];
                            let index = dropped.index;
                            this.confirm(spec, window, cx, move |this, _, window, cx| {
                                this.work(
                                    window,
                                    cx,
                                    move |s, id| s.stash_drop(id, index),
                                    |this, result, _window, cx| {
                                        notify(result, None, cx);
                                        this.load_stashes(cx);
                                    },
                                );
                            });
                        })),
                )
                .into_any_element(),
        )
    }

    fn stash_row(&self, stash: &Stash, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let index = stash.index;
        let id = |part: &str| SharedString::from(format!("git-stash-{part}-{index}"));
        let selected = self.stashes.selected == Some(index);
        let dropped = stash.clone();
        div()
            .id(id("row"))
            .h(px(ROW))
            .w_full()
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(10.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .cursor_pointer()
            .hover(|s| s.bg(theme.palette.surface_hover))
            .when(selected, |d| d.bg(theme.accent_subtle()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(text_px(text::XS.size))
                            .child(stash.message.clone()),
                    )
                    .child(
                        div()
                            .text_size(text_px(text::XS2.size))
                            .text_color(theme.palette.text_faint)
                            .child(RelativeTime::new(id("date"), stash.date.saturating_mul(1000))),
                    ),
            )
            .child(
                Button::new(id("apply"), msg!("git-stash-apply"))
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.apply_stash(index, false, window, cx)),
                    ),
            )
            .child(
                Button::new(id("pop"), msg!("git-stash-pop"))
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Secondary)
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.apply_stash(index, true, window, cx)),
                    ),
            )
            .child(
                IconButton::new(id("drop"), IconName::Trash2, msg!("git-stash-drop"))
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |this, _, window, cx| this.ask_drop(&dropped, window, cx))),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.select_stash(index, window, cx)))
            .into_any_element()
    }

    fn stash_form(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let other = this.clone();
        let clean = self.details.ready().is_none_or(|d| d.status.is_clean());
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(10.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(
                div()
                    .text_size(text_px(text::SM.size))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(&msg!("git-stash-title"), cx)),
            )
            .child(
                div()
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_muted)
                    .child(t(&msg!("git-stash-description"), cx)),
            )
            .child(self.stashes.message.clone())
            .child(
                Checkbox::new(
                    "git-stash-untracked",
                    msg!("git-stash-untracked"),
                    self.stashes.untracked,
                )
                .disabled(self.stashes.staged_only)
                .on_change(move |on, _, cx: &mut App| {
                    let _ = this.update(cx, |this, cx| {
                        this.stashes.untracked = on;
                        cx.notify();
                    });
                }),
            )
            .child(
                Checkbox::new(
                    "git-stash-staged",
                    msg!("git-stash-stagedOnly"),
                    self.stashes.staged_only,
                )
                .on_change(move |on, _, cx: &mut App| {
                    let _ = other.update(cx, |this, cx| {
                        this.stashes.staged_only = on;
                        cx.notify();
                    });
                }),
            )
            .child(
                Button::new("git-stash-save", msg!("git-stash-save"))
                    .icon(IconName::Archive)
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Primary)
                    .disabled(clean)
                    .on_click(cx.listener(|this, _, window, cx| this.save_stash(window, cx))),
            )
            .into_any_element()
    }

    pub(super) fn render_stashes(
        &mut self,
        theme: &Theme,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let list: AnyElement = match &self.stashes.list {
            Loaded::Loading => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loaded::Failed(e) => ErrorState::new("git-stashes-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.load_stashes(cx)))
                .into_any_element(),
            Loaded::Ready(list) if list.is_empty() => div()
                .p(px(16.0))
                .child(
                    EmptyState::new(IconName::Archive, msg!("git-stash-empty"))
                        .description(msg!("git-stash-emptyDescription")),
                )
                .into_any_element(),
            Loaded::Ready(list) => {
                let list = Rc::new(list.clone());
                let count = list.len();
                // Built on every call: the list calls again to measure a row.
                uniform_list(
                    "git-stash-list",
                    count,
                    cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                        let theme = cx.global::<Theme>().clone();
                        range
                            .map(|i| this.stash_row(&list[i], &theme, cx))
                            .collect::<Vec<_>>()
                    }),
                )
                .flex_1()
                .min_h_0()
                .scrollbar()
                .into_any_element()
            }
        };
        let detail: AnyElement = match &self.stashes.diff {
            None => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(EmptyState::new(IconName::FileDiff, msg!("git-stash-label")))
                .into_any_element(),
            Some(Loaded::Loading) => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Some(Loaded::Failed(e)) => ErrorState::new("git-stash-diff-error", e).into_any_element(),
            Some(Loaded::Ready(prepared)) => {
                diff::render("git-stash-diff", prepared, self.changes_layout(), theme)
            }
        };
        div()
            .flex()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .w(px(380.0))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .border_r_1()
                    .border_color(theme.palette.border)
                    .child(self.stash_form(theme, cx))
                    .child(list),
            )
            .child(div().flex().flex_col().flex_1().min_w_0().min_h_0().child(detail))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_changes_left_on_a_branch_are_found() {
        let stash = |index, message: &str| Stash {
            index,
            message: message.into(),
            ..Stash::default()
        };
        let list = [
            stash(0, "On feature: wip"),
            stash(1, "On main: NEXORA: changes left on main"),
        ];
        assert_eq!(left_on(&list, "main").map(|s| s.index), Some(1));
        assert!(left_on(&list, "feature").is_none());
    }
}
