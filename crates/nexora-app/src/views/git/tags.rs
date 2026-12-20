//! The Tags part: every local tag, those the remote does not have yet,
//! a new tag on the current commit, sending one or all of them, deleting
//! one after a confirmation.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder, uniform_list,
};
use nexora_core::AppError;
use nexora_git::TagRef;
use nexora_i18n::msg;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tone};
use nexora_widgets::input::TextField;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::desktop::short;
use super::{GitView, Loaded};

/// Height of a tag row.
const ROW: f32 = 48.0;

/// What the remote has: unknown while it is asked, or when it cannot be.
#[derive(Debug, Default)]
enum Remote {
    #[default]
    Asking,
    Known(HashSet<String>),
    /// No remote, or it did not answer: nothing is marked.
    Unknown,
}

/// What the Tags part remembers.
pub(super) struct State {
    filter: Entity<TextField>,
    text: String,
    list: Loaded<Vec<TagRef>>,
    remote: Remote,
    pub(super) loaded_once: bool,
}

impl State {
    pub(super) fn new(
        window: &mut Window,
        cx: &mut Context<GitView>,
        subscriptions: &mut Vec<Subscription>,
    ) -> Self {
        let filter =
            cx.new(|cx| TextField::new(msg!("git-tags-filter"), msg!("git-tags-filter"), window, cx));
        subscriptions.push(cx.subscribe(&filter, |this: &mut GitView, _, e: &Changed, cx| {
            this.tags.text = e.0.trim().to_lowercase();
            cx.notify();
        }));
        Self {
            filter,
            text: String::new(),
            list: Loaded::Loading,
            remote: Remote::Asking,
            loaded_once: false,
        }
    }
}

/// The tags whose name or subject contain `filter` (lower case).
fn matching(list: &[TagRef], filter: &str) -> Vec<TagRef> {
    list.iter()
        .filter(|t| {
            filter.is_empty()
                || t.name.to_lowercase().contains(filter)
                || t.subject.to_lowercase().contains(filter)
        })
        .cloned()
        .collect()
}

impl GitView {
    /// Reads the local tags, then asks the remote which ones it has.
    pub(super) fn load_tags(&mut self, cx: &mut Context<Self>) {
        self.tags.loaded_once = true;
        let (service, id) = (self.service.clone(), self.id.clone());
        let task = cx.background_spawn(async move { service.tags(&id) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.tags.list = match result {
                    Ok(list) => Loaded::Ready(list),
                    Err(e) => Loaded::Failed(e),
                };
                cx.notify();
            });
        })
        .detach();
        self.load_remote_tags(cx);
    }

    fn load_remote_tags(&mut self, cx: &mut Context<Self>) {
        self.tags.remote = Remote::Asking;
        let (service, id) = (self.service.clone(), self.id.clone());
        let task = cx.background_spawn(async move { service.remote_tags(&id) });
        cx.spawn(async move |this, cx| {
            let result: Result<Option<Vec<String>>, AppError> = task.await;
            let _ = this.update(cx, |this, cx| {
                this.tags.remote = match result {
                    Ok(Some(names)) => Remote::Known(names.into_iter().collect()),
                    Ok(None) | Err(_) => Remote::Unknown,
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn push_all_tags(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.act(
            window,
            cx,
            crate::git::GitService::push_all_tags,
            Some(msg!("git-tags-allPushed")),
        );
    }

    /// Whether the remote is known not to have `tag`.
    fn local_only(&self, tag: &str) -> bool {
        matches!(&self.tags.remote, Remote::Known(names) if !names.contains(tag))
    }

    fn tag_row(&self, index: usize, tag: &TagRef, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let id = |part: &str| SharedString::from(format!("git-tag-{part}-{index}"));
        let local = self.local_only(&tag.name);
        let (pushed, deleted) = (tag.name.clone(), tag.name.clone());
        let line = if tag.subject.is_empty() {
            short(&tag.commit)
        } else {
            format!("{} \u{b7} {}", short(&tag.commit), tag.subject)
        };
        div()
            .id(id("row"))
            .h(px(ROW))
            .w_full()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .hover(|s| s.bg(theme.palette.surface_hover))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(text_px(text::SM.size))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(tag.name.clone()),
                            )
                            .when(tag.annotated, |d| d.child(Badge::new(msg!("git-tags-annotated"))))
                            .when(local, |d| {
                                d.child(Badge::new(msg!("git-tags-localOnly")).tone(Tone::Warning))
                            }),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_muted)
                            .child(line),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_faint)
                    .child(RelativeTime::new(id("date"), tag.date.saturating_mul(1000))),
            )
            .when(local, |d| {
                d.child(
                    IconButton::new(
                        id("push"),
                        IconName::Upload,
                        msg!("git-tags-push", tag = tag.name.clone()),
                    )
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.push_tag(pushed.clone(), window, cx);
                    })),
                )
            })
            .child(
                IconButton::new(
                    id("delete"),
                    IconName::Trash2,
                    msg!("git-tags-delete", tag = tag.name.clone()),
                )
                .size(ButtonSize::Xs)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.ask_delete_tag(deleted.clone(), window, cx);
                })),
            )
            .into_any_element()
    }

    fn tags_header(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let head = self
            .details
            .ready()
            .filter(|d| !d.status.head.unborn)
            .map(|d| d.status.head.commit.clone());
        let any_local = self
            .tags
            .list
            .ready()
            .is_some_and(|l| l.iter().any(|t| self.local_only(&t.name)));
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(12.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(text_px(text::SM.size))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(t(&msg!("git-tags-title"), cx)),
                            )
                            .child(
                                div()
                                    .text_size(text_px(text::XS.size))
                                    .text_color(theme.palette.text_muted)
                                    .child(t(&msg!("git-tags-description"), cx)),
                            ),
                    )
                    .child(
                        Button::new("git-tags-pushAll", msg!("git-tags-pushAll"))
                            .icon(IconName::Upload)
                            .size(ButtonSize::Sm)
                            .variant(if any_local {
                                ButtonVariant::Secondary
                            } else {
                                ButtonVariant::Ghost
                            })
                            .disabled(matches!(self.tags.remote, Remote::Unknown) && !any_local)
                            .on_click(cx.listener(|this, _, window, cx| this.push_all_tags(window, cx))),
                    )
                    .child(
                        Button::new("git-tags-new", msg!("git-tags-new"))
                            .icon(IconName::Plus)
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Primary)
                            .disabled(head.is_none())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(hash) = head.clone() {
                                    this.ask_tag(hash, window, cx);
                                }
                            })),
                    ),
            )
            .child(self.tags.filter.clone())
            .into_any_element()
    }

    pub(super) fn render_tags(
        &mut self,
        theme: &Theme,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let list: AnyElement = match &self.tags.list {
            Loaded::Loading => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loaded::Failed(e) => ErrorState::new("git-tags-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.load_tags(cx)))
                .into_any_element(),
            Loaded::Ready(list) if list.is_empty() => div()
                .p(px(16.0))
                .child(
                    EmptyState::new(IconName::Tag, msg!("git-tags-empty"))
                        .description(msg!("git-tags-emptyDescription")),
                )
                .into_any_element(),
            Loaded::Ready(list) => {
                let shown = Rc::new(matching(list, &self.tags.text));
                if shown.is_empty() {
                    div()
                        .p(px(16.0))
                        .text_size(text_px(text::SM.size))
                        .text_color(theme.palette.text_muted)
                        .child(t(&msg!("git-tags-noMatch"), cx))
                        .into_any_element()
                } else {
                    let count = shown.len();
                    // Built on every call: the list calls again to measure a row.
                    uniform_list(
                        "git-tag-list",
                        count,
                        cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                            let theme = cx.global::<Theme>().clone();
                            range
                                .map(|i| this.tag_row(i, &shown[i], &theme, cx))
                                .collect::<Vec<_>>()
                        }),
                    )
                    .flex_1()
                    .min_h_0()
                    .scrollbar()
                    .into_any_element()
                }
            }
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(self.tags_header(theme, cx))
            .child(list)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_found_by_name_or_subject() {
        let tag = |name: &str, subject: &str| TagRef {
            name: name.into(),
            subject: subject.into(),
            ..TagRef::default()
        };
        let list = [tag("v1.0", "First release"), tag("beta-2", "Second")];
        assert_eq!(matching(&list, "").len(), 2);
        assert_eq!(matching(&list, "release")[0].name, "v1.0");
        assert_eq!(matching(&list, "beta")[0].name, "beta-2");
        assert_eq!(matching(&list, "zzz").len(), 0);
    }
}
