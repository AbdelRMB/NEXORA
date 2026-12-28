//! The notifications of the account: the inbox with its filters; a thread
//! opens in NEXORA when its repository is on this computer, on GitHub
//! otherwise. Threads are marked read or done, or not followed any more.

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::{AppError, ErrorCode};
use nexora_github::{ACCOUNT_CHANGED, Notification, Subjects};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tone};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use super::conversation::Loading;
use super::live::Live;
use crate::github::{GitHubService, InboxThread, ThreadAction};

/// A thread is opened in NEXORA: the project, and what to show there.
#[derive(Clone, Debug)]
pub struct OpenSubject(pub String, pub Subjects);

/// Whether NEXORA has a view for `subject`.
fn shown_here(subject: &Subjects) -> bool {
    matches!(
        subject,
        Subjects::Pull(_)
            | Subjects::Issue(_)
            | Subjects::Release(_)
            | Subjects::Runs
            | Subjects::Discussions
    )
}

/// The icon of what a thread is about.
fn icon_of(subject: &Subjects) -> IconName {
    match subject {
        Subjects::Pull(_) => IconName::GitPullRequest,
        Subjects::Issue(_) => IconName::CircleDot,
        Subjects::Release(_) => IconName::Tag,
        Subjects::Commit(_) => IconName::GitCommitHorizontal,
        Subjects::Runs => IconName::Play,
        Subjects::Discussions => IconName::MessageSquare,
        Subjects::Repository => IconName::FolderGit2,
    }
}

/// Why a thread was received; GitHub may add reasons.
fn reason_label(reason: &str) -> Msg {
    match reason {
        "approval_requested" => msg!("github-inbox-reason-approval"),
        "assign" => msg!("github-inbox-reason-assign"),
        "author" => msg!("github-inbox-reason-author"),
        "comment" => msg!("github-inbox-reason-comment"),
        "ci_activity" => msg!("github-inbox-reason-ci"),
        "invitation" => msg!("github-inbox-reason-invitation"),
        "manual" => msg!("github-inbox-reason-manual"),
        "mention" => msg!("github-inbox-reason-mention"),
        "review_requested" => msg!("github-inbox-reason-review"),
        "security_alert" | "security_advisory_credit" => msg!("github-inbox-reason-security"),
        "state_change" => msg!("github-inbox-reason-state"),
        "subscribed" => msg!("github-inbox-reason-subscribed"),
        "team_mention" => msg!("github-inbox-reason-team"),
        _ => msg!("github-inbox-reason-other"),
    }
}

/// The reasons that ask something of the reader.
fn reason_tone(reason: &str) -> Tone {
    match reason {
        "approval_requested" | "assign" | "mention" | "review_requested" | "team_mention" => Tone::Info,
        "security_alert" => Tone::Danger,
        _ => Tone::Neutral,
    }
}

/// `any`, then each different value `of` gives, labelled by `label`.
fn options(
    any: Msg,
    list: &[InboxThread],
    of: impl Fn(&Notification) -> &str,
    label: impl Fn(&str) -> Text,
) -> Vec<SelectOption> {
    let mut values: Vec<&str> = list
        .iter()
        .map(|i| of(&i.thread))
        .filter(|v| !v.is_empty())
        .collect();
    values.sort_by_key(|v| (v.to_lowercase(), *v));
    values.dedup();
    std::iter::once(SelectOption::new("", any))
        .chain(
            values
                .into_iter()
                .map(|v| SelectOption::new(v.to_string(), label(v))),
        )
        .collect()
}

/// What asks for a confirmation.
#[derive(Clone, Debug)]
enum Ask {
    Unsubscribe(Notification),
    /// Every thread shown.
    ReadAll,
}

/// The inbox.
pub struct Inbox {
    github: GitHubService,
    threads: Loading<Vec<InboxThread>>,
    /// The threads already read too.
    all: bool,
    repository: String,
    reason: String,
    repositories: Entity<Select>,
    reasons: Entity<Select>,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    next: Option<gpui::Task<()>>,
    /// An action is being sent.
    sending: bool,
    dialog: Option<(Entity<ConfirmDialog>, Subscription)>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for Inbox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Inbox")
            .field("all", &self.all)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<OpenSubject> for Inbox {}

impl Live for Inbox {
    fn next(&mut self) -> &mut Option<gpui::Task<()>> {
        &mut self.next
    }

    fn reread(&mut self, cx: &mut Context<Self>) {
        self.load(true, cx);
    }
}

impl Inbox {
    /// The inbox, read when first shown.
    pub fn new(github: GitHubService, cx: &mut Context<Self>) -> Self {
        let repositories = cx.new(|cx| {
            Select::new(
                "github-inbox-repository",
                msg!("github-inbox-repository"),
                vec![SelectOption::new("", msg!("github-inbox-anyRepository"))],
                Some("".into()),
                cx,
            )
            .searchable()
        });
        let reasons = cx.new(|cx| {
            Select::new(
                "github-inbox-reason",
                msg!("github-inbox-reason"),
                vec![SelectOption::new("", msg!("github-inbox-anyReason"))],
                Some("".into()),
                cx,
            )
        });
        let subscriptions = vec![
            cx.subscribe(&repositories, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.repository = e.0.to_string();
                cx.notify();
            }),
            cx.subscribe(&reasons, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.reason = e.0.to_string();
                cx.notify();
            }),
        ];
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            // Nothing of the previous account stays on screen.
            this.threads = Loading::Idle;
            this.reading += 1;
            cx.notify();
        });
        Self {
            github,
            threads: Loading::Idle,
            all: false,
            repository: String::new(),
            reason: String::new(),
            repositories,
            reasons,
            reading: 0,
            next: None,
            sending: false,
            dialog: None,
            _subscriptions: subscriptions,
        }
    }

    /// Reads the inbox again (`force`: past the cache). What is shown stays
    /// until the answer.
    pub fn load(&mut self, force: bool, cx: &mut Context<Self>) {
        if !matches!(self.threads, Loading::Ready(_)) {
            self.threads = Loading::Busy;
        }
        self.reading += 1;
        let (reading, all, github) = (self.reading, self.all, self.github.clone());
        crate::views::instant::github(
            self,
            &github,
            !force && !matches!(self.threads, Loading::Ready(_)),
            cx,
            move |github| github.inbox(all, force),
            move |this, result, cx| {
                if this.reading != reading {
                    return;
                }
                this.threads = match result {
                    Ok(list) => Loading::Ready(list),
                    Err(e) => Loading::Failed(e),
                };
                this.offer(cx);
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Offers the repositories and the reasons of the threads read; a
    /// choice that none has any more is cleared, or it would hide
    /// everything without saying why.
    fn offer(&mut self, cx: &mut Context<Self>) {
        let list: &[InboxThread] = match &self.threads {
            Loading::Ready(list) => list,
            _ => &[],
        };
        let repositories = options(
            msg!("github-inbox-anyRepository"),
            list,
            |n| &n.repository.full_name,
            |v| Text::data(v.to_string()),
        );
        let reasons = options(
            msg!("github-inbox-anyReason"),
            list,
            |n| &n.reason,
            |v| reason_label(v).into(),
        );
        for (select, chosen, options) in [
            (&self.repositories, &mut self.repository, repositories),
            (&self.reasons, &mut self.reason, reasons),
        ] {
            if !options.iter().any(|o| o.value.as_ref() == chosen.as_str()) {
                chosen.clear();
            }
            let value = chosen.clone();
            select.update(cx, |s, cx| {
                s.set_options(options, cx);
                s.set_value(Some(value.into()), cx);
            });
        }
    }

    /// The threads the filters keep.
    fn shown(&self) -> Vec<InboxThread> {
        let Loading::Ready(list) = &self.threads else {
            return Vec::new();
        };
        list.iter()
            .filter(|i| self.repository.is_empty() || i.thread.repository.full_name == self.repository)
            .filter(|i| self.reason.is_empty() || i.thread.reason == self.reason)
            .cloned()
            .collect()
    }

    fn open(&mut self, item: &InboxThread, cx: &mut Context<Self>) {
        if item.thread.unread {
            self.act(item.thread.clone(), ThreadAction::Read, true, cx);
        }
        let subject = item.thread.target();
        match &item.project {
            Some(project) if shown_here(&subject) => cx.emit(OpenSubject(project.clone(), subject)),
            _ => {
                if let Some(url) = item.thread.web_url() {
                    super::external::open(&url, cx);
                }
            }
        }
    }

    /// Applies `action` to the list shown.
    fn applied(&mut self, id: &str, action: ThreadAction) {
        let keep_read = self.all;
        if let Loading::Ready(list) = &mut self.threads {
            match action {
                ThreadAction::Read if keep_read => {
                    for item in list.iter_mut().filter(|i| i.thread.id == id) {
                        item.thread.unread = false;
                    }
                }
                ThreadAction::Read | ThreadAction::Done => list.retain(|i| i.thread.id != id),
                ThreadAction::Unsubscribe => {}
            }
        }
    }

    /// Sends `action`; `quiet`: a failure is only logged.
    fn act(&mut self, thread: Notification, action: ThreadAction, quiet: bool, cx: &mut Context<Self>) {
        let (github, id) = (self.github.clone(), thread.id.clone());
        let task = cx.background_spawn(async move { github.act_on_thread(&thread, action) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        // A list being read may still have it as it was.
                        this.applied(&id, action);
                        if action == ThreadAction::Unsubscribe {
                            Toasts::success(msg!("github-inbox-unsubscribed"), ToastOptions::default(), cx);
                        }
                    }
                    Err(e) if quiet => tracing::info!(error = %e, "thread not marked read"),
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Marks read the unread threads shown: in one request, unless a
    /// reason is chosen, which GitHub cannot filter by.
    fn read_all(&mut self, cx: &mut Context<Self>) {
        let unread: Vec<Notification> = self
            .shown()
            .into_iter()
            .map(|i| i.thread)
            .filter(|n| n.unread)
            .collect();
        let Some(until) = unread.iter().map(Notification::at).max() else {
            return;
        };
        self.sending = true;
        let (github, repository) = (self.github.clone(), self.repository.clone());
        let one_by_one = !self.reason.is_empty();
        let task = cx.background_spawn(async move {
            if one_by_one {
                unread
                    .iter()
                    .try_for_each(|n| github.act_on_thread(n, ThreadAction::Read))
            } else {
                let repository = (!repository.is_empty()).then_some(repository.as_str());
                // A second later: the last thread is included.
                github.read_inbox(repository, until + 1000)
            }
        });
        cx.spawn(async move |this, cx| {
            let result: Result<(), AppError> = task.await;
            let _ = this.update(cx, |this, cx| {
                this.sending = false;
                match result {
                    Ok(()) => {
                        Toasts::success(msg!("github-inbox-allRead"), ToastOptions::default(), cx);
                    }
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
                this.load(true, cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn ask(&mut self, ask: Ask, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            return;
        }
        let spec = match &ask {
            Ask::Unsubscribe(thread) => {
                let mut spec = Confirmation::new(
                    msg!("github-inbox-unsubscribeTitle"),
                    msg!("github-inbox-unsubscribe"),
                );
                spec.description = Some(Text::data(thread.subject.title.clone()));
                spec.consequences = vec![msg!("github-inbox-unsubscribeWhat").into()];
                spec
            }
            Ask::ReadAll => {
                let count = self.shown().iter().filter(|i| i.thread.unread).count();
                let mut spec = Confirmation::new(
                    msg!("github-inbox-readAllTitle", count = count),
                    msg!("github-inbox-readAll"),
                );
                spec.consequences = vec![if self.reason.is_empty() {
                    msg!("github-inbox-readAllWhat").into()
                } else {
                    msg!("github-inbox-readShownWhat").into()
                }];
                spec.danger = false;
                spec
            }
        };
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let done = cx.subscribe(
            &dialog,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.dialog = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    match ask.clone() {
                        Ask::Unsubscribe(thread) => this.act(thread, ThreadAction::Unsubscribe, false, cx),
                        Ask::ReadAll => this.read_all(cx),
                    }
                }
                cx.notify();
            },
        );
        self.dialog = Some((dialog, done));
        cx.notify();
    }

    fn row(item: &InboxThread, i: usize, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let n = &item.thread;
        let subject = n.target();
        let outside = item.project.is_none() || !shown_here(&subject);
        let (opened, read, done, muted) = (item.clone(), n.clone(), n.clone(), n.clone());
        let button = |id: &'static str, icon, label| {
            IconButton::new((id, i), icon, label)
                .size(ButtonSize::Xs)
                .variant(ButtonVariant::Ghost)
        };
        div()
            .id(("github-inbox", i))
            .accessible(Role::Button, n.subject.title.clone())
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(16.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(p.border)
            .hover(|s| s.bg(p.surface_hover))
            .cursor_pointer()
            .child(
                Icon::new(icon_of(&subject))
                    .size(IconSize::Sm)
                    .color(if n.unread {
                        theme.accent.color
                    } else {
                        p.text_faint
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(
                        div()
                            .truncate()
                            .when(n.unread, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .when(!n.unread, |d| d.text_color(p.text_muted))
                            .child(n.subject.title.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .text_size(text_px(text::XS.size))
                            .text_color(p.text_muted)
                            .child(n.repository.full_name.clone())
                            .child(RelativeTime::new(("github-inbox-at", i), n.at()))
                            .child(Badge::new(reason_label(&n.reason)).tone(reason_tone(&n.reason)))
                            .when(outside, |d| {
                                d.child(
                                    Icon::new(IconName::ExternalLink)
                                        .size(IconSize::Xs)
                                        .color(p.text_faint)
                                        .label(msg!("github-inbox-outside")),
                                )
                            }),
                    ),
            )
            .when(n.unread, |d| {
                d.child(
                    button("github-inbox-read", IconName::Check, msg!("github-inbox-read")).on_click(
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.act(read.clone(), ThreadAction::Read, false, cx);
                        }),
                    ),
                )
            })
            .child(
                button("github-inbox-done", IconName::Archive, msg!("github-inbox-done")).on_click(
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.act(done.clone(), ThreadAction::Done, false, cx);
                    }),
                ),
            )
            .child(
                button(
                    "github-inbox-mute",
                    IconName::EyeOff,
                    msg!("github-inbox-unsubscribe"),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.ask(Ask::Unsubscribe(muted.clone()), window, cx);
                })),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.open(&opened, cx)))
            .into_any_element()
    }

    fn body(&self, shown: &[InboxThread], theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let centred = |state: EmptyState| {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .child(state)
                .into_any_element()
        };
        match &self.threads {
            Loading::Idle | Loading::Busy => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loading::Failed(e) if e.code() == ErrorCode::GitHubNotConnected => centred(
                EmptyState::new(IconName::Bell, msg!("github-inbox-connect"))
                    .description(msg!("github-inbox-connectHint")),
            ),
            Loading::Failed(e) if e.code() == ErrorCode::GitHubForbidden => centred(
                EmptyState::new(IconName::Lock, msg!("github-inbox-forbidden"))
                    .description(msg!("github-inbox-forbiddenHint")),
            ),
            Loading::Failed(e) => ErrorState::new("github-inbox-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.load(true, cx)))
                .into_any_element(),
            Loading::Ready(_) if shown.is_empty() => {
                centred(EmptyState::new(IconName::Inbox, msg!("github-inbox-empty")))
            }
            Loading::Ready(_) => div()
                .id("github-inbox-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(
                    shown
                        .iter()
                        .enumerate()
                        .map(|(i, item)| Self::row(item, i, theme, cx))
                        .collect::<Vec<_>>(),
                )
                .scrollbar()
                .into_any_element(),
        }
    }
}

impl Render for Inbox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if matches!(self.threads, Loading::Idle) {
            self.load(false, cx);
        }
        self.keep_fresh(window, cx);
        let theme = cx.global::<Theme>().clone();
        let shown = self.shown();
        let unread = shown.iter().filter(|i| i.thread.unread).count();
        let this = cx.entity().downgrade();
        let which = SegmentedControl::new(
            "github-inbox-which",
            msg!("github-inbox-which"),
            vec![
                Choice::new("unread", msg!("github-inbox-unread")),
                Choice::new("all", msg!("github-inbox-all")),
            ],
            if self.all { "all" } else { "unread" },
        )
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.all = value.as_ref() == "all";
                this.threads = Loading::Busy;
                this.load(false, cx);
            });
        });
        let bar = div()
            .flex()
            .flex_wrap()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(which)
            .child(div().w(px(220.0)).child(self.repositories.clone()))
            .child(div().w(px(180.0)).child(self.reasons.clone()))
            .child(div().flex_1())
            .when(unread > 0, |d| {
                d.child(
                    div()
                        .text_size(text_px(text::SM.size))
                        .text_color(theme.palette.text_muted)
                        .child(t(&msg!("github-inbox-count", count = unread), cx)),
                )
            })
            .child(
                Button::new("github-inbox-read-all", msg!("github-inbox-readAll"))
                    .icon(IconName::Check)
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Secondary)
                    .disabled(unread == 0)
                    .loading(self.sending)
                    .on_click(cx.listener(|this, _, window, cx| this.ask(Ask::ReadAll, window, cx))),
            )
            .child(
                IconButton::new(
                    "github-inbox-refresh",
                    IconName::RefreshCw,
                    msg!("github-pulls-refresh"),
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(|this, _, _, cx| this.load(true, cx))),
            );
        let body = self.body(&shown, &theme, cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(bar)
            .child(body)
            .children(self.dialog.as_ref().map(|(d, _)| d.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filters_offer_each_value_once() {
        let item = |repo: &str| InboxThread {
            thread: Notification {
                repository: nexora_github::ThreadRepository {
                    full_name: repo.into(),
                },
                ..Notification::default()
            },
            project: None,
        };
        let list = [item("b/x"), item("A/y"), item("b/x"), item("")];
        let values: Vec<String> = options(
            msg!("github-inbox-anyRepository"),
            &list,
            |n| &n.repository.full_name,
            |v| Text::data(v.to_string()),
        )
        .into_iter()
        .map(|o| o.value.to_string())
        .collect();
        assert_eq!(values, ["", "A/y", "b/x"]);
    }
}
