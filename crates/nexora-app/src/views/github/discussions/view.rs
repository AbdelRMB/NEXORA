//! A discussion with its comments, or a new one being written.

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{ACCOUNT_CHANGED, DiscussionComment, DiscussionThread, Discussions, Said};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tone};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::markdown::Markdown;
use nexora_widgets::markdown_editor::MarkdownEditor;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::super::conversation::{Loading, Message, markdown};
use super::super::reactions::writing;
use super::super::section::{error_line, notice};
use crate::github::{DiscussionChange, GitHubService};

/// A discussion was created or changed: its number.
#[derive(Clone, Copy, Debug)]
pub struct DiscussionChanged(pub u64);

/// A discussion read, its texts in the order they are shown.
struct Shown {
    thread: DiscussionThread,
    texts: Vec<Option<Entity<Markdown>>>,
}

/// The discussion chosen.
pub struct DiscussionView {
    github: GitHubService,
    project: String,
    number: Option<u64>,
    shown: Loading<Shown>,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    /// The new discussion written: its repository.
    new: Option<Discussions>,
    title: Entity<TextField>,
    category: Entity<Select>,
    body: Entity<MarkdownEditor>,
    comment: Entity<MarkdownEditor>,
    /// The comment answered: its identifier and its author.
    to: Option<(String, String)>,
    busy: bool,
    error: Option<AppError>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for DiscussionView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DiscussionView")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<DiscussionChanged> for DiscussionView {}

impl DiscussionView {
    /// Nothing chosen yet.
    pub fn new(github: GitHubService, project: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            this.number = None;
            this.shown = Loading::Idle;
            this.new = None;
            this.to = None;
            this.reading += 1;
            cx.notify();
        });
        let title = cx.new(|cx| TextField::new(msg!("github-discussions-title"), Text::data(""), window, cx));
        let category = cx.new(|cx| {
            Select::new(
                "github-discussion-category",
                msg!("github-discussions-category"),
                Vec::new(),
                None,
                cx,
            )
        });
        let body = writing(
            &github,
            &project,
            (
                msg!("github-discussions-body"),
                msg!("github-discussions-bodyHint"),
            ),
            12,
            window,
            cx,
        );
        let comment = writing(
            &github,
            &project,
            (
                msg!("github-discussions-comment"),
                msg!("github-discussions-commentHint"),
            ),
            4,
            window,
            cx,
        );
        let subscriptions = vec![
            cx.subscribe(&title, |_: &mut Self, _, _: &Changed, cx| cx.notify()),
            cx.subscribe(&category, |_: &mut Self, _, _: &SelectChanged, cx| cx.notify()),
            cx.observe(&body, |_, _, cx| cx.notify()),
            cx.observe(&comment, |_, _, cx| cx.notify()),
        ];
        Self {
            github,
            project,
            number: None,
            shown: Loading::Idle,
            reading: 0,
            new: None,
            title,
            category,
            body,
            comment,
            to: None,
            busy: false,
            error: None,
            _subscriptions: subscriptions,
        }
    }

    /// Shows the discussion `number`; what was written for a new one stays
    /// in its form.
    pub fn show(&mut self, number: u64, cx: &mut Context<Self>) {
        if self.number != Some(number) {
            self.shown = Loading::Busy;
            self.to = None;
        }
        self.number = Some(number);
        self.new = None;
        self.error = None;
        self.load(cx);
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(number) = self.number else { return };
        self.reading += 1;
        let (reading, github, project) = (self.reading, self.github.clone(), self.project.clone());
        crate::views::instant::github(
            self,
            &github,
            !matches!(self.shown, Loading::Ready(_)),
            cx,
            move |github| github.discussion(&project, number),
            move |this, result, cx| {
                if this.reading != reading {
                    return;
                }
                this.shown = match result {
                    Ok(thread) => {
                        let mut said = vec![thread.said.body.clone()];
                        for c in &thread.comments {
                            said.push(c.said.body.clone());
                            said.extend(c.replies.iter().map(|r| r.body.clone()));
                        }
                        let texts = said.iter().map(|text| markdown(text, cx)).collect();
                        Loading::Ready(Shown { thread, texts })
                    }
                    Err(e) => Loading::Failed(e),
                };
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Opens the form of a new discussion.
    pub fn write(&mut self, found: Discussions, window: &mut Window, cx: &mut Context<Self>) {
        let options = found.categories.iter();
        let options = options
            .map(|c| SelectOption::new(c.id.clone(), Text::data(c.name.clone())))
            .collect();
        self.category.update(cx, |s, cx| {
            let kept = s
                .value()
                .cloned()
                .filter(|v| found.categories.iter().any(|c| c.id == v.as_ref()));
            s.set_options(options, cx);
            s.set_value(kept, cx);
        });
        self.new = Some(found);
        self.error = None;
        window.focus(&self.title.focus_handle(cx), cx);
        cx.notify();
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(new), Some(category)) = (&self.new, self.category.read(cx).value()) else {
            return;
        };
        let (repository, category) = (new.repository.clone(), category.to_string());
        let title = self.title.read(cx).text(cx).to_string();
        let body = self.body.read(cx).text(cx).to_string();
        self.send(
            move |github| github.create_discussion(&repository, &category, &title, &body),
            |this, number, window, cx| {
                this.title.update(cx, |f, cx| f.load_text("", window, cx));
                this.body.update(cx, |f, cx| f.load_text("", window, cx));
                Toasts::success(msg!("github-discussions-created"), ToastOptions::default(), cx);
                this.show(number, cx);
                cx.emit(DiscussionChanged(number));
            },
            window,
            cx,
        );
    }

    /// Sends a change of the discussion shown, then reads it again.
    fn change(&mut self, change: DiscussionChange, said: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.send(
            move |github| github.change_discussion(&change),
            move |this, (), window, cx| {
                if said {
                    this.comment.update(cx, |f, cx| f.load_text("", window, cx));
                    this.to = None;
                }
                this.load(cx);
                if let Some(number) = this.number {
                    cx.emit(DiscussionChanged(number));
                }
            },
            window,
            cx,
        );
    }

    fn send<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&GitHubService) -> Result<T, AppError> + Send + 'static,
        after: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let github = self.github.clone();
        let task = cx.background_spawn(async move { work(&github) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(value) => after(this, value, window, cx),
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn form(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let ready = !self.title.read(cx).text(cx).trim().is_empty()
            && !self.body.read(cx).text(cx).trim().is_empty()
            && self.category.read(cx).value().is_some();
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(&msg!("github-discussions-newTitle"), cx)),
            )
            .child(Field::new(msg!("github-discussions-title"), self.title.clone()))
            .child(Field::new(
                msg!("github-discussions-category"),
                div().w(px(320.0)).child(self.category.clone()),
            ))
            .child(Field::new(msg!("github-discussions-body"), self.body.clone()))
            .children(self.error.as_ref().map(|e| error_line(e, theme, cx)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        Button::new("github-discussion-cancel", msg!("ui-confirm-cancel"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .disabled(self.busy)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.new = None;
                                this.error = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("github-discussion-create", msg!("github-discussions-create"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Primary)
                            .loading(self.busy)
                            .disabled(self.busy || !ready)
                            .on_click(cx.listener(|this, _, window, cx| this.create(window, cx))),
                    ),
            )
            .into_any_element()
    }

    fn message(
        id: usize,
        said: &Said,
        label: Option<Msg>,
        body: Option<Entity<Markdown>>,
        below: Option<AnyElement>,
        theme: &Theme,
        cx: &gpui::App,
    ) -> AnyElement {
        Message {
            id: ("github-discussion-said", id),
            author: if said.author.is_empty() {
                // As GitHub shows an account that is gone.
                "ghost".into()
            } else {
                said.author.clone()
            },
            label,
            at: said.at,
            body,
            empty: msg!("github-pulls-noDescription"),
            reactions: below,
        }
        .render(theme, cx)
    }

    /// The buttons under a comment.
    fn below(
        &self,
        i: usize,
        c: &DiscussionComment,
        locked: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if locked && !c.can_mark {
            return None;
        }
        let button = |id: &'static str, label: Msg| {
            Button::new((id, i), label)
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .disabled(self.busy)
        };
        let to = (c.said.id.clone(), c.said.author.clone());
        let (id, on) = (c.said.id.clone(), !c.answer);
        Some(
            div()
                .flex()
                .gap(px(4.0))
                .when(!locked, |d| {
                    d.child(
                        button("github-discussion-reply", msg!("github-discussions-reply"))
                            .icon(IconName::MessageSquare)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.to = Some(to.clone());
                                window.focus(&this.comment.focus_handle(cx), cx);
                                cx.notify();
                            })),
                    )
                })
                .when(c.can_mark, |d| {
                    let label = if c.answer {
                        msg!("github-discussions-unmark")
                    } else {
                        msg!("github-discussions-mark")
                    };
                    d.child(
                        button("github-discussion-mark", label)
                            .icon(IconName::Check)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let change = DiscussionChange::Answer(id.clone(), on);
                                this.change(change, false, window, cx);
                            })),
                    )
                })
                .into_any_element(),
        )
    }

    fn composer(&self, thread: &DiscussionThread, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        if thread.locked {
            return notice(&msg!("github-discussions-locked"), theme, cx).into_any_element();
        }
        let body = self.comment.read(cx).text(cx).trim().to_string();
        let (id, to) = (thread.said.id.clone(), self.to.clone());
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .children(self.to.as_ref().map(|(_, author)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .text_size(text_px(text::SM.size))
                    .text_color(theme.palette.text_muted)
                    .child(t(&msg!("github-discussions-replyTo", name = author.clone()), cx))
                    .child(
                        IconButton::new(
                            "github-discussion-reply-cancel",
                            IconName::CircleX,
                            msg!("github-discussions-replyCancel"),
                        )
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.to = None;
                            cx.notify();
                        })),
                    )
            }))
            .child(self.comment.clone())
            .children(self.error.as_ref().map(|e| error_line(e, theme, cx)))
            .child(
                div().flex().justify_end().child(
                    Button::new("github-discussion-send", msg!("github-discussions-send"))
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Primary)
                        .loading(self.busy)
                        .disabled(self.busy || body.is_empty())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let to = to.clone().map(|(id, _)| id);
                            let change = DiscussionChange::Comment(id.clone(), to, body.clone());
                            this.change(change, true, window, cx);
                        })),
                ),
            )
            .into_any_element()
    }

    fn thread(&self, shown: &Shown, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let thread = &shown.thread;
        let d = &thread.discussion;
        let url = thread.url.clone();
        let mut texts = shown.texts.iter().cloned();
        let mut next = move || texts.next().flatten();
        let mut messages = vec![Self::message(0, &thread.said, None, next(), None, theme, cx)];
        let mut id = 0;
        for (i, c) in thread.comments.iter().enumerate() {
            id += 1;
            let label = c.answer.then(|| msg!("github-discussions-answer"));
            let below = self.below(i, c, thread.locked, cx);
            messages.push(Self::message(id, &c.said, label, next(), below, theme, cx));
            for reply in &c.replies {
                id += 1;
                let reply = Self::message(id, reply, None, next(), None, theme, cx);
                messages.push(div().flex_none().pl(px(28.0)).child(reply).into_any_element());
            }
        }
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(text_px(text::LG.size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{} #{}", d.title, d.number)),
                    )
                    .child(Badge::new(Text::data(d.category.name.clone())))
                    .when(d.answered, |s| {
                        s.child(Badge::new(msg!("github-discussions-answered")).tone(Tone::Success))
                    })
                    .child(
                        IconButton::new(
                            "github-discussion-open",
                            IconName::ExternalLink,
                            msg!("github-pulls-openOnGitHub"),
                        )
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(move |_, _, cx| super::super::external::open(&url, cx)),
                    ),
            )
            .children(messages)
            .child(self.composer(thread, theme, cx))
            .into_any_element()
    }
}

impl Render for DiscussionView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let content = if self.new.is_some() {
            self.form(&theme, cx)
        } else {
            match &self.shown {
                Loading::Idle => {
                    return div()
                        .flex()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .child(EmptyState::new(
                            IconName::MessageSquare,
                            msg!("github-discussions-pick"),
                        ))
                        .into_any_element();
                }
                Loading::Busy => div().child(Spinner::new()).into_any_element(),
                Loading::Failed(e) => ErrorState::new("github-discussion-error", e)
                    .on_retry(cx.listener(|this, _, _, cx| this.load(cx)))
                    .into_any_element(),
                Loading::Ready(shown) => self.thread(shown, &theme, cx),
            }
        };
        // Each discussion is read from its start.
        let id = SharedString::from(format!(
            "github-discussion-{}-{}",
            self.number.unwrap_or_default(),
            self.new.is_some()
        ));
        div()
            .id(id)
            .size_full()
            .overflow_y_scroll()
            .child(div().p(px(16.0)).child(content))
            .scrollbar()
            .into_any_element()
    }
}
