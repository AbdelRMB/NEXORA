//! The review of the pull request shown, beside its files: lines chosen in
//! the diff are commented (a suggestion proposes code), threads are
//! answered and resolved, files are marked viewed, and the review being
//! written stays on this computer until it is sent.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_github::{DraftComment, ReviewEvent, ReviewState, ReviewThread, Side};
use nexora_i18n::{Msg, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::dialog::Confirmation;
use nexora_widgets::feedback::{Badge, Spinner, Tone};
use nexora_widgets::markdown_editor::MarkdownEditor;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::super::reactions::writing;
use super::actions::Action;
use super::{PullView, Shown};
use crate::github::{GitHubService, PendingReview};
use crate::views::git::diff::{Commenting, LineRef, line_ref};

/// Width of the panel.
const PANEL: f32 = 360.0;

/// The review of the pull request shown.
pub(super) struct Review {
    /// The threads and files viewed, when read.
    state: Option<Result<ReviewState, Msg>>,
    /// The pull request they belong to.
    number: Option<u64>,
    /// The review being written.
    pending: PendingReview,
    /// The lines chosen: file, side (old), first and last.
    chosen: Option<(usize, bool, u32, u32)>,
    /// The comment on the lines chosen.
    pub(super) comment: Entity<MarkdownEditor>,
    /// The summary of the review.
    pub(super) summary: Entity<MarkdownEditor>,
    /// The answer being written, and the thread it answers.
    pub(super) reply: Entity<MarkdownEditor>,
    replying: Option<String>,
    show_resolved: bool,
    /// The summary field must show the review read.
    summary_stale: bool,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    _subscriptions: Vec<Subscription>,
}

impl Review {
    pub(super) fn new(
        github: &GitHubService,
        project: &str,
        window: &mut Window,
        cx: &mut Context<PullView>,
    ) -> Self {
        let comment = writing(
            github,
            project,
            (msg!("github-review-comment"), msg!("github-review-commentHint")),
            4,
            window,
            cx,
        );
        let summary = writing(
            github,
            project,
            (msg!("github-review-summary"), msg!("github-review-summaryHint")),
            3,
            window,
            cx,
        );
        let reply = writing(
            github,
            project,
            (msg!("github-review-reply"), msg!("github-review-replyHint")),
            2,
            window,
            cx,
        );
        let subscriptions = vec![
            cx.subscribe(&comment, |_: &mut PullView, _, _: &Changed, cx| cx.notify()),
            cx.subscribe(&reply, |_: &mut PullView, _, _: &Changed, cx| cx.notify()),
            cx.subscribe(&summary, |this: &mut PullView, field, _: &Changed, cx| {
                let body = field.read(cx).text(cx).to_string();
                if this.review.pending.body != body {
                    this.review.pending.body = body;
                    this.keep_review(cx);
                }
            }),
        ];
        Self {
            state: None,
            number: None,
            pending: PendingReview::default(),
            chosen: None,
            comment,
            summary,
            reply,
            replying: None,
            show_resolved: false,
            summary_stale: false,
            reading: 0,
            _subscriptions: subscriptions,
        }
    }
}

/// The text of the lines `from..=to` of a side of a file, as they are in
/// the diff.
fn lines_text(shown: &Shown, file: usize, left: bool, from: u32, to: u32) -> String {
    let Some(diff) = shown.diff.files().get(file) else {
        return String::new();
    };
    diff.hunks
        .iter()
        .flat_map(|h| &h.lines)
        .filter(|l| {
            let at = line_ref(file, l);
            at.left == left && (from..=to).contains(&at.line)
        })
        .map(|l| l.text.trim_end_matches(['\r', '\n']).to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

fn where_of(path: &str, start: Option<u32>, line: Option<u32>) -> String {
    match (start, line) {
        (Some(s), Some(l)) => format!("{path}:{s}-{l}"),
        (None, Some(l)) => format!("{path}:{l}"),
        _ => path.to_string(),
    }
}

impl PullView {
    /// Reads the threads and the files viewed of the pull request shown,
    /// and the review being written for it.
    pub(super) fn load_review(&mut self, cx: &mut Context<Self>) {
        let Some(number) = self.number else {
            return;
        };
        if self.review.number != Some(number) {
            self.review.number = Some(number);
            self.review.state = None;
            self.review.chosen = None;
            self.review.replying = None;
            self.review.pending = self.github.pending_review(&self.project, number);
            self.review.summary_stale = true;
        }
        self.review.reading += 1;
        let reading = self.review.reading;
        let (github, project) = (self.github.clone(), self.project.clone());
        let task = cx.background_spawn(async move { github.review_state(&project, number) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.review.reading != reading || this.review.number != Some(number) {
                    return;
                }
                this.review.state = Some(result.map_err(|e| Msg::error(&e)));
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Shows the summary of the review read in its field.
    pub(super) fn sync_summary(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.review.summary_stale) {
            let body = self.review.pending.body.clone();
            self.review
                .summary
                .update(cx, |f, cx| f.set_text(&body, window, cx));
        }
    }

    /// Writes the review being written down, off the interface.
    fn keep_review(&self, cx: &mut Context<Self>) {
        let Some(number) = self.review.number else {
            return;
        };
        let (github, project, pending) = (
            self.github.clone(),
            self.project.clone(),
            self.review.pending.clone(),
        );
        cx.background_spawn(async move {
            if let Err(e) = github.keep_review(&project, number, &pending) {
                tracing::warn!(error = %e, "review draft not kept");
            }
        })
        .detach();
    }

    /// A line of the diff is clicked: chosen, or with Shift the lines from
    /// the one chosen to it.
    fn choose_line(&mut self, at: LineRef, extend: bool, cx: &mut Context<Self>) {
        self.review.chosen = match self.review.chosen {
            Some((file, left, from, to)) if extend && file == at.file && left == at.left => {
                Some((file, left, from.min(at.line), to.max(at.line)))
            }
            Some((file, left, from, to))
                if file == at.file && left == at.left && from == at.line && to == at.line =>
            {
                None
            }
            _ => Some((at.file, at.left, at.line, at.line)),
        };
        cx.notify();
    }

    /// Adds the comment written on the lines chosen to the review.
    fn add_comment(&mut self, shown: &Shown, window: &mut Window, cx: &mut Context<Self>) {
        let Some((file, left, from, to)) = self.review.chosen else {
            return;
        };
        let body = self.review.comment.read(cx).text(cx).trim().to_string();
        let Some(path) = shown.diff.files().get(file).map(|f| f.path.clone()) else {
            return;
        };
        if body.is_empty() {
            return;
        }
        self.review.pending.comments.push(DraftComment {
            path,
            line: to,
            start_line: (from < to).then_some(from),
            side: if left { Side::Left } else { Side::Right },
            body,
        });
        self.review.chosen = None;
        self.review.comment.update(cx, |f, cx| f.set_text("", window, cx));
        self.keep_review(cx);
        cx.notify();
    }

    /// Puts the lines chosen in a suggestion block, to be changed.
    fn suggest(&mut self, shown: &Shown, window: &mut Window, cx: &mut Context<Self>) {
        let Some((file, false, from, to)) = self.review.chosen else {
            return;
        };
        let code = lines_text(shown, file, false, from, to);
        let mut body = self.review.comment.read(cx).text(cx).to_string();
        if !body.is_empty() && !body.ends_with('\n') {
            body.push('\n');
        }
        body.push_str(&nexora_github::suggestion(&code));
        self.review
            .comment
            .update(cx, |f, cx| f.set_text(&body, window, cx));
        cx.notify();
    }

    fn drop_comment(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.review.pending.comments.len() {
            self.review.pending.comments.remove(index);
            self.keep_review(cx);
            cx.notify();
        }
    }

    /// A file is marked viewed or not: shown at once, sent to GitHub.
    fn mark_viewed(&mut self, path: String, viewed: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(node) = self.shown_pull().map(|p| p.node_id.clone()) else {
            return;
        };
        if let Some(Ok(state)) = &mut self.review.state {
            state.viewed.insert(path.clone(), viewed);
        }
        let github = self.github.clone();
        let task = cx.background_spawn({
            let path = path.clone();
            async move { github.set_file_viewed(&node, &path, viewed) }
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Err(e) = task.await {
                let _ = this.update(cx, |this, cx| {
                    if let Some(Ok(state)) = &mut this.review.state {
                        state.viewed.insert(path, !viewed);
                    }
                    Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    fn send_reply(&mut self, thread: &ReviewThread, window: &mut Window, cx: &mut Context<Self>) {
        let body = self.review.reply.read(cx).text(cx).trim().to_string();
        let Some(first) = thread.comments.first() else {
            return;
        };
        if body.is_empty() || self.actions.sending {
            return;
        }
        self.send(Action::Reply(first.id, body), window, cx);
    }

    /// Called once a reply is sent.
    pub(super) fn replied(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.review.replying = None;
        self.review.reply.update(cx, |f, cx| f.set_text("", window, cx));
    }

    /// Asks before the review is sent.
    fn ask_submit(&mut self, shown: &Shown, event: ReviewEvent, window: &mut Window, cx: &mut Context<Self>) {
        let pull = &shown.detail.pull;
        let (title, confirm) = match event {
            ReviewEvent::Comment => (
                msg!("github-review-sendCommentTitle"),
                msg!("github-review-sendComment"),
            ),
            ReviewEvent::Approve => (msg!("github-review-approveTitle"), msg!("github-review-approve")),
            ReviewEvent::RequestChanges => (
                msg!("github-review-requestChangesTitle"),
                msg!("github-review-requestChanges"),
            ),
        };
        let mut spec = Confirmation::new(title, confirm);
        spec.danger = false;
        spec.consequences = vec![
            msg!(
                "github-review-sendWhat",
                number = pull.number,
                count = i64::try_from(self.review.pending.comments.len()).unwrap_or(i64::MAX)
            )
            .into(),
        ];
        self.ask(spec, Action::Review(pull.head.sha.clone(), event), window, cx);
    }

    /// Called once the review is sent: nothing of it stays here.
    pub(super) fn reviewed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.review.pending = PendingReview::default();
        self.review.summary.update(cx, |f, cx| f.set_text("", window, cx));
    }

    /// The options of the diff to comment it.
    pub(super) fn commenting(&self, cx: &mut Context<Self>) -> Commenting {
        let mut marks: HashMap<(String, bool, u32), usize> = HashMap::new();
        let mut viewed = HashSet::new();
        if let Some(Ok(state)) = &self.review.state {
            for thread in &state.threads {
                if let Some(line) = thread.line {
                    *marks
                        .entry((thread.path.clone(), thread.side == Side::Left, line))
                        .or_default() += thread.comments.len();
                }
            }
            viewed.extend(state.viewed.iter().filter(|(_, v)| **v).map(|(p, _)| p.clone()));
        }
        for c in &self.review.pending.comments {
            *marks
                .entry((c.path.clone(), c.side == Side::Left, c.line))
                .or_default() += 1;
        }
        let this = cx.entity().downgrade();
        let on_line = {
            let this = this.clone();
            Rc::new(
                move |at: LineRef, extend: bool, _: &mut Window, cx: &mut gpui::App| {
                    let _ = this.update(cx, |v: &mut PullView, cx| v.choose_line(at, extend, cx));
                },
            )
        };
        let on_viewed = Rc::new(
            move |file: usize, on: bool, window: &mut Window, cx: &mut gpui::App| {
                let _ = this.update(cx, |v: &mut PullView, cx| {
                    let path = match &v.shown {
                        super::Loading::Ready(s) => s.diff.files().get(file).map(|f| f.path.clone()),
                        _ => None,
                    };
                    if let Some(path) = path {
                        v.mark_viewed(path, on, window, cx);
                    }
                });
            },
        );
        Commenting {
            chosen: self.review.chosen,
            marks: Rc::new(marks),
            viewed: Rc::new(viewed),
            on_line,
            on_viewed,
        }
    }

    /// The panel beside the files.
    #[allow(
        clippy::too_many_lines,
        reason = "the comment, the threads, the drafts, then the sending"
    )]
    pub(super) fn review_panel(&self, shown: &Shown, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let ready = shown.stage == super::Stage::Complete && !self.actions.sending;
        let section = |title: Msg, cx: &mut Context<Self>| {
            div()
                .pt(px(8.0))
                .text_size(text_px(text::XS.size))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_muted)
                .child(t(&title, cx))
        };
        let chosen = self.review.chosen.and_then(|(file, left, from, to)| {
            let path = shown.diff.files().get(file)?.path.clone();
            Some((path, left, from, to))
        });
        let chosen_part = chosen.map(|(path, left, from, to)| {
            let empty = self.review.comment.read(cx).text(cx).trim().is_empty();
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(section(
                    msg!(
                        "github-review-on",
                        place = where_of(&path, (from < to).then_some(from), Some(to)),
                        side = if left { "old" } else { "new" }
                    ),
                    cx,
                ))
                .child(self.review.comment.clone())
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(6.0))
                        .child(
                            Button::new("github-review-add", msg!("github-review-add"))
                                .icon(IconName::Plus)
                                .size(ButtonSize::Sm)
                                .disabled(empty)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let super::Loading::Ready(s) =
                                        std::mem::replace(&mut this.shown, super::Loading::Busy)
                                    {
                                        this.add_comment(&s, window, cx);
                                        this.shown = super::Loading::Ready(s);
                                    }
                                })),
                        )
                        .when(!left, |d| {
                            d.child(
                                Button::new("github-review-suggest", msg!("github-review-suggest"))
                                    .icon(IconName::Pencil)
                                    .size(ButtonSize::Sm)
                                    .variant(ButtonVariant::Ghost)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let super::Loading::Ready(s) =
                                            std::mem::replace(&mut this.shown, super::Loading::Busy)
                                        {
                                            this.suggest(&s, window, cx);
                                            this.shown = super::Loading::Ready(s);
                                        }
                                    })),
                            )
                        })
                        .child(
                            Button::new("github-review-unchoose", msg!("github-review-unchoose"))
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.review.chosen = None;
                                    cx.notify();
                                })),
                        ),
                )
        });
        let threads: Vec<ReviewThread> = match &self.review.state {
            Some(Ok(state)) => state
                .threads
                .iter()
                .filter(|th| self.review.show_resolved || !th.resolved)
                .cloned()
                .collect(),
            _ => Vec::new(),
        };
        let resolved = match &self.review.state {
            Some(Ok(state)) => state.threads.iter().filter(|th| th.resolved).count(),
            _ => 0,
        };
        let threads_part = match &self.review.state {
            None => div().child(Spinner::new()).into_any_element(),
            Some(Err(e)) => div()
                .text_size(text_px(text::XS.size))
                .text_color(p.danger)
                .child(t(e, cx))
                .into_any_element(),
            Some(Ok(_)) if threads.is_empty() => div()
                .text_size(text_px(text::XS.size))
                .text_color(p.text_faint)
                .child(t(&msg!("github-review-noThreads"), cx))
                .into_any_element(),
            Some(Ok(_)) => div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .children(threads.into_iter().enumerate().map(|(i, thread)| {
                    let replying = self.review.replying.as_deref() == Some(thread.id.as_str());
                    let id = thread.id.clone();
                    let resolve_id = thread.id.clone();
                    let resolved = thread.resolved;
                    let th = thread.clone();
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .p(px(8.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(p.border)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .text_size(text_px(text::XS.size))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(where_of(&thread.path, thread.start_line, thread.line)),
                                )
                                .when(thread.outdated, |d| {
                                    d.child(Badge::new(msg!("github-review-outdated")).tone(Tone::Neutral))
                                })
                                .when(resolved, |d| {
                                    d.child(Badge::new(msg!("github-review-resolved")).tone(Tone::Success))
                                }),
                        )
                        .children(thread.comments.iter().map(|c| {
                            div()
                                .flex()
                                .flex_col()
                                .text_size(text_px(text::XS.size))
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_muted)
                                        .child(c.author.clone()),
                                )
                                .child(div().text_color(p.text).child(c.body.clone()))
                        }))
                        .when(replying, |d| {
                            let empty = self.review.reply.read(cx).text(cx).trim().is_empty();
                            d.child(self.review.reply.clone()).child(
                                div()
                                    .flex()
                                    .gap(px(6.0))
                                    .child(
                                        Button::new(
                                            ("github-review-send-reply", i),
                                            msg!("github-review-sendReply"),
                                        )
                                        .size(ButtonSize::Xs)
                                        .disabled(empty || !ready)
                                        .on_click(cx.listener(
                                            move |this, _, window, cx| {
                                                this.send_reply(&th, window, cx);
                                            },
                                        )),
                                    )
                                    .child(
                                        Button::new(
                                            ("github-review-cancel-reply", i),
                                            msg!("github-review-cancel"),
                                        )
                                        .size(ButtonSize::Xs)
                                        .variant(ButtonVariant::Ghost)
                                        .on_click(cx.listener(
                                            |this, _, _, cx| {
                                                this.review.replying = None;
                                                cx.notify();
                                            },
                                        )),
                                    ),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .when(!replying, |d| {
                                    d.child(
                                        Button::new(("github-review-reply", i), msg!("github-review-reply"))
                                            .size(ButtonSize::Xs)
                                            .variant(ButtonVariant::Ghost)
                                            .disabled(!ready)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.review.replying = Some(id.clone());
                                                cx.notify();
                                            })),
                                    )
                                })
                                .child(
                                    Button::new(
                                        ("github-review-resolve", i),
                                        if resolved {
                                            msg!("github-review-unresolve")
                                        } else {
                                            msg!("github-review-resolve")
                                        },
                                    )
                                    .size(ButtonSize::Xs)
                                    .variant(ButtonVariant::Ghost)
                                    .disabled(!ready)
                                    .on_click(cx.listener(
                                        move |this, _, window, cx| {
                                            this.send(
                                                Action::Resolve(resolve_id.clone(), !resolved),
                                                window,
                                                cx,
                                            );
                                        },
                                    )),
                                ),
                        )
                }))
                .into_any_element(),
        };
        let drafts = self.review.pending.comments.clone();
        let count = i64::try_from(drafts.len()).unwrap_or(i64::MAX);
        let summary_empty = self.review.pending.body.trim().is_empty();
        let submit =
            |id: &'static str, label: Msg, event: ReviewEvent, enabled: bool, cx: &mut Context<Self>| {
                Button::new(id, label)
                    .size(ButtonSize::Sm)
                    .variant(if event == ReviewEvent::Approve {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .disabled(!ready || !enabled)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let super::Loading::Ready(s) =
                            std::mem::replace(&mut this.shown, super::Loading::Busy)
                        {
                            this.ask_submit(&s, event, window, cx);
                            this.shown = super::Loading::Ready(s);
                        }
                    }))
            };
        div()
            .w(px(PANEL))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .child(
                div()
                    .id("github-review-scroll")
                    .flex_1()
                    .min_h_0()
                    .p(px(12.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .overflow_y_scroll()
                    .children(chosen_part)
                    .when(self.review.chosen.is_none(), |d| {
                        d.child(
                            div()
                                .text_size(text_px(text::XS.size))
                                .text_color(p.text_faint)
                                .child(t(&msg!("github-review-howTo"), cx)),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(div().flex_1().child(section(msg!("github-review-threads"), cx)))
                            .when(resolved > 0, |d| {
                                let label = if self.review.show_resolved {
                                    msg!("github-review-hideResolved")
                                } else {
                                    msg!(
                                        "github-review-showResolved",
                                        count = i64::try_from(resolved).unwrap_or(0)
                                    )
                                };
                                d.child(
                                    Button::new("github-review-toggle-resolved", label)
                                        .size(ButtonSize::Xs)
                                        .variant(ButtonVariant::Ghost)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.review.show_resolved = !this.review.show_resolved;
                                            cx.notify();
                                        })),
                                )
                            }),
                    )
                    .child(threads_part)
                    .child(section(msg!("github-review-pending", count = count), cx))
                    .children(drafts.iter().enumerate().map(|(i, c)| {
                        div()
                            .flex()
                            .items_start()
                            .gap(px(6.0))
                            .text_size(text_px(text::XS.size))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div().font_weight(FontWeight::SEMIBOLD).truncate().child(where_of(
                                            &c.path,
                                            c.start_line,
                                            Some(c.line),
                                        )),
                                    )
                                    .child(div().text_color(p.text_muted).child(c.body.clone())),
                            )
                            .child(
                                IconButton::new(
                                    ("github-review-drop", i),
                                    IconName::Trash2,
                                    msg!("github-review-drop"),
                                )
                                .size(ButtonSize::Xs)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(move |this, _, _, cx| this.drop_comment(i, cx))),
                            )
                    }))
                    .scrollbar(),
            )
            .child(
                div()
                    .p(px(12.0))
                    .border_t_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(self.review.summary.clone())
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(6.0))
                            .child(submit(
                                "github-review-send-comment",
                                msg!("github-review-sendComment"),
                                ReviewEvent::Comment,
                                count > 0 || !summary_empty,
                                cx,
                            ))
                            .child(submit(
                                "github-review-send-approve",
                                msg!("github-review-approve"),
                                ReviewEvent::Approve,
                                true,
                                cx,
                            ))
                            .child(submit(
                                "github-review-send-changes",
                                msg!("github-review-requestChanges"),
                                ReviewEvent::RequestChanges,
                                !summary_empty,
                                cx,
                            )),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::where_of;

    #[test]
    fn places_name_a_line_or_a_range() {
        assert_eq!(where_of("a.rs", None, Some(4)), "a.rs:4");
        assert_eq!(where_of("a.rs", Some(2), Some(4)), "a.rs:2-4");
        assert_eq!(where_of("a.rs", None, None), "a.rs");
    }
}
