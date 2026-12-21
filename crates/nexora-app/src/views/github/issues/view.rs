//! The issue chosen: its description, its comments and what happened to it,
//! then the actions (comment, close, reopen, edit, sort). Closing and
//! reopening are confirmed first.

use gpui::{
    AnyElement, AnyView, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{ACCOUNT_CHANGED, CloseReason, Issue, IssueEvent, IssueStatus, time_millis};
use nexora_i18n::{Msg, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tone};
use nexora_widgets::input::TextField;
use nexora_widgets::markdown::Markdown;
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconName, IconSize};

use super::form::{IssueDialog, IssueFormClosed};
use super::{status_label, status_look};
use crate::github::{GitHubService, IssueDetail};
use crate::views::github::conversation::{Loading, Message, label_tag, markdown};
use crate::views::github::external;
use crate::views::github::meta::{MetaClosed, MetaDialog, MetaTarget};

/// Narrowest title beside the buttons.
const TITLE_MIN: f32 = 260.0;

/// The issue shown changed on GitHub.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IssueChanged;

/// A line of the conversation.
enum Entry {
    Comment {
        author: String,
        body: Option<Entity<Markdown>>,
    },
    Event(IconName, Msg),
}

/// Rendered once per issue read.
struct Shown {
    /// Everything was read, and nothing is being read again.
    complete: bool,
    /// Only what the list knew: the conversation is being read.
    preview: bool,
    issue: Issue,
    description: Option<Entity<Markdown>>,
    /// Comments and events, oldest first, with their date.
    conversation: Vec<(i64, Entry)>,
}

/// What is sent to GitHub.
enum Action {
    Comment(String),
    Close(CloseReason),
    Reopen,
}

/// The issue chosen.
pub struct IssueView {
    github: GitHubService,
    project: String,
    number: Option<u64>,
    shown: Loading<Shown>,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    comment: Entity<TextField>,
    menu: Entity<Menu>,
    dialog: Option<(AnyView, Subscription)>,
    sending: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<IssueChanged> for IssueView {}

impl std::fmt::Debug for IssueView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IssueView")
            .field("project", &self.project)
            .field("number", &self.number)
            .finish_non_exhaustive()
    }
}

/// The line of an event; none for those that say nothing to a reader
/// (mentions, subscriptions, references).
fn event_line(e: &IssueEvent) -> Option<(IconName, Msg)> {
    let actor = e
        .actor
        .as_ref()
        .map_or_else(|| "ghost".to_string(), |a| a.login.clone());
    let label = || e.label.as_ref().map_or_default(|l| l.name.clone());
    let who = || e.assignee.as_ref().map_or_default(|a| a.login.clone());
    let milestone = || e.milestone.as_ref().map_or_default(|m| m.title.clone());
    Some(match e.event.as_str() {
        "closed" if matches!(e.state_reason.as_deref(), Some("not_planned" | "duplicate")) => (
            IconName::CircleX,
            msg!("github-issues-event-notPlanned", actor = actor),
        ),
        "closed" => (
            IconName::CircleCheck,
            msg!("github-issues-event-closed", actor = actor),
        ),
        "reopened" => (
            IconName::CircleDot,
            msg!("github-issues-event-reopened", actor = actor),
        ),
        "labeled" => (
            IconName::Tag,
            msg!("github-issues-event-labeled", actor = actor, label = label()),
        ),
        "unlabeled" => (
            IconName::Tag,
            msg!("github-issues-event-unlabeled", actor = actor, label = label()),
        ),
        "assigned" => (
            IconName::Plus,
            msg!("github-issues-event-assigned", actor = actor, who = who()),
        ),
        "unassigned" => (
            IconName::Minus,
            msg!("github-issues-event-unassigned", actor = actor, who = who()),
        ),
        "milestoned" => (
            IconName::Plus,
            msg!(
                "github-issues-event-milestoned",
                actor = actor,
                milestone = milestone()
            ),
        ),
        "demilestoned" => (
            IconName::Minus,
            msg!(
                "github-issues-event-demilestoned",
                actor = actor,
                milestone = milestone()
            ),
        ),
        "renamed" => {
            let rename = e.rename.clone().unwrap_or_default();
            (
                IconName::Pencil,
                msg!(
                    "github-issues-event-renamed",
                    actor = actor,
                    from = rename.from,
                    to = rename.to
                ),
            )
        }
        "locked" => (IconName::Lock, msg!("github-issues-event-locked", actor = actor)),
        "unlocked" => (
            IconName::Lock,
            msg!("github-issues-event-unlocked", actor = actor),
        ),
        _ => return None,
    })
}

impl IssueView {
    /// Nothing chosen yet.
    pub fn new(github: GitHubService, project: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            // Nothing of the previous account stays on screen.
            this.shown = Loading::Idle;
            this.load(false, cx);
        });
        let comment = cx.new(|cx| {
            TextField::multiline(
                msg!("github-pulls-comment"),
                msg!("github-pulls-commentPlaceholder"),
                2,
                window,
                cx,
            )
        });
        let menu = cx.new(|cx| Menu::new(msg!("github-issues-closeAs"), Vec::new(), cx));
        let subscriptions = vec![
            cx.subscribe_in(
                &menu,
                window,
                |this: &mut Self, _, chosen: &MenuChosen, window, cx| {
                    let reason = if chosen.0.as_ref() == CloseReason::NotPlanned.as_str() {
                        CloseReason::NotPlanned
                    } else {
                        CloseReason::Completed
                    };
                    this.ask(Action::Close(reason), window, cx);
                },
            ),
            cx.subscribe(&comment, |_, _, _: &Changed, cx| cx.notify()),
        ];
        Self {
            github,
            project,
            number: None,
            shown: Loading::Idle,
            reading: 0,
            comment,
            menu,
            dialog: None,
            sending: false,
            _subscriptions: subscriptions,
        }
    }

    /// Shows the issue `number`: at once what is `known` of it, then
    /// everything. The comment being written was for the previous issue.
    pub fn show(&mut self, number: u64, known: Option<Issue>, window: &mut Window, cx: &mut Context<Self>) {
        let other = self.number != Some(number);
        if other {
            self.comment.update(cx, |f, cx| f.set_text("", window, cx));
        }
        if other || !matches!(self.shown, Loading::Ready(_)) {
            self.shown = match known {
                Some(issue) => Loading::Ready(Shown {
                    complete: false,
                    preview: true,
                    description: markdown(issue.body.as_deref().unwrap_or_default(), cx),
                    issue,
                    conversation: Vec::new(),
                }),
                None => Loading::Busy,
            };
        }
        self.number = Some(number);
        self.load(false, cx);
    }

    fn load(&mut self, force: bool, cx: &mut Context<Self>) {
        let Some(number) = self.number else {
            return;
        };
        if let Loading::Ready(shown) = &mut self.shown {
            shown.complete = false;
        } else {
            self.shown = Loading::Busy;
        }
        self.reading += 1;
        let reading = self.reading;
        let (github, project) = (self.github.clone(), self.project.clone());
        let task = cx.background_spawn(async move { github.issue(&project, number, force) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.reading != reading {
                    return;
                }
                this.shown = match result {
                    Ok(detail) => Loading::Ready(this.read(detail, cx)),
                    Err(e) => Loading::Failed(e),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn read(&self, detail: IssueDetail, cx: &mut Context<Self>) -> Shown {
        let description = match &self.shown {
            // Kept when it did not change: no blink.
            Loading::Ready(s) if s.issue.body == detail.issue.body => s.description.clone(),
            _ => markdown(detail.issue.body.as_deref().unwrap_or_default(), cx),
        };
        let mut conversation: Vec<(i64, Entry)> = detail
            .comments
            .iter()
            .map(|c| {
                let entry = Entry::Comment {
                    author: c.user.login.clone(),
                    body: markdown(&c.body, cx),
                };
                (time_millis(&c.created_at), entry)
            })
            .collect();
        conversation.extend(detail.events.iter().filter_map(|e| {
            let (icon, line) = event_line(e)?;
            Some((time_millis(&e.created_at), Entry::Event(icon, line)))
        }));
        conversation.sort_by_key(|(at, _)| *at);
        Shown {
            complete: true,
            preview: false,
            issue: detail.issue,
            description,
            conversation,
        }
    }

    fn shown_issue(&self) -> Option<&Issue> {
        match &self.shown {
            Loading::Ready(shown) => Some(&shown.issue),
            _ => None,
        }
    }

    /// Reads the issue again after a change, and tells the list.
    fn changed(&mut self, done: Msg, cx: &mut Context<Self>) {
        Toasts::success(done, ToastOptions::default(), cx);
        self.load(true, cx);
        cx.emit(IssueChanged);
    }

    /// Asks before closing or reopening.
    fn ask(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some(number) = self.number.filter(|_| self.dialog.is_none()) else {
            return;
        };
        let (title, confirm, what) = match &action {
            Action::Comment(_) => return,
            Action::Reopen => (
                msg!("github-issues-reopenTitle", number = number),
                msg!("github-pulls-reopen"),
                msg!("github-issues-reopenWhat"),
            ),
            Action::Close(CloseReason::Completed) => (
                msg!("github-issues-closeTitle", number = number),
                msg!("github-pulls-closeConfirm"),
                msg!("github-issues-completedWhat"),
            ),
            Action::Close(CloseReason::NotPlanned) => (
                msg!("github-issues-closeTitle", number = number),
                msg!("github-pulls-closeConfirm"),
                msg!("github-issues-notPlannedWhat"),
            ),
        };
        let mut spec = Confirmation::new(title, confirm);
        spec.danger = false;
        spec.consequences = vec![what.into()];
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let mut action = Some(action);
        let done = cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, window, cx| {
                this.dialog = None;
                if *outcome == ConfirmOutcome::Confirmed
                    && let Some(action) = action.take()
                {
                    this.send(action, window, cx);
                }
                cx.notify();
            },
        );
        self.dialog = Some((dialog.into(), done));
        cx.notify();
    }

    fn send_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let body = self.comment.read(cx).text(cx).trim().to_string();
        if !body.is_empty() && !self.sending {
            self.send(Action::Comment(body), window, cx);
        }
    }

    fn send(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some(number) = self.number else {
            return;
        };
        self.sending = true;
        let (github, project) = (self.github.clone(), self.project.clone());
        let done = match &action {
            Action::Comment(_) => msg!("github-pulls-commented"),
            Action::Close(_) => msg!("github-issues-closed", number = number),
            Action::Reopen => msg!("github-issues-reopened", number = number),
        };
        let comment = matches!(action, Action::Comment(_));
        let task = cx.background_spawn(async move {
            match action {
                Action::Comment(body) => github.comment_pull(&project, number, &body).map(drop),
                Action::Close(reason) => github.close_issue(&project, number, Some(reason)),
                Action::Reopen => github.close_issue(&project, number, None),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result: Result<(), AppError> = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.sending = false;
                match result {
                    Ok(()) => {
                        // Another issue may have been chosen meanwhile.
                        if comment && this.number == Some(number) {
                            this.comment.update(cx, |f, cx| f.set_text("", window, cx));
                        }
                        this.changed(done, cx);
                    }
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn open_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(issue) = self.shown_issue().cloned().filter(|_| self.dialog.is_none()) else {
            return;
        };
        let (github, project) = (self.github.clone(), self.project.clone());
        let dialog = cx.new(|cx| IssueDialog::edit(github, project, &issue, window, cx));
        let done = cx.subscribe(
            &dialog,
            move |this: &mut Self, _, closed: &IssueFormClosed, cx| {
                this.dialog = None;
                if closed.0.is_some() {
                    this.changed(msg!("github-issues-edited", number = issue.number), cx);
                }
                cx.notify();
            },
        );
        self.dialog = Some((dialog.into(), done));
        cx.notify();
    }

    fn open_meta(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self
            .shown_issue()
            .filter(|_| self.dialog.is_none())
            .map(MetaTarget::issue)
        else {
            return;
        };
        let number = self.number.unwrap_or_default();
        let (github, project) = (self.github.clone(), self.project.clone());
        let dialog = cx.new(|cx| MetaDialog::new(github, project, target, window, cx));
        let done = cx.subscribe(&dialog, move |this: &mut Self, _, closed: &MetaClosed, cx| {
            this.dialog = None;
            if closed.0 {
                this.changed(msg!("github-issues-edited", number = number), cx);
            }
            cx.notify();
        });
        self.dialog = Some((dialog.into(), done));
        cx.notify();
    }

    fn header(shown: &Shown, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let issue = &shown.issue;
        let status = issue.status();
        let (icon, color) = status_look(status, theme);
        let tone = match status {
            IssueStatus::Open => Tone::Success,
            IssueStatus::Completed => Tone::Accent,
            IssueStatus::NotPlanned => Tone::Neutral,
        };
        let url = issue.html_url.clone();
        // A form opened on an old value would send it back.
        let ready = shown.complete;
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(6.0))
            .px(px(16.0))
            .py(px(12.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(
                // The buttons go below the title in a narrow window.
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap_x(px(8.0))
                    .gap_y(px(4.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(TITLE_MIN))
                            .text_size(text_px(text::LG.size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{} #{}", issue.title, issue.number)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(
                                Button::new("github-issue-edit", msg!("github-pulls-edit"))
                                    .icon(IconName::Pencil)
                                    .size(ButtonSize::Sm)
                                    .variant(ButtonVariant::Ghost)
                                    .disabled(!ready)
                                    .on_click(cx.listener(|this, _, window, cx| this.open_edit(window, cx))),
                            )
                            .child(
                                Button::new("github-issue-open", msg!("github-pulls-openOnGitHub"))
                                    .icon(IconName::ExternalLink)
                                    .size(ButtonSize::Sm)
                                    .variant(ButtonVariant::Ghost)
                                    .on_click(move |_, _, cx| external::open(&url, cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .text_color(theme.palette.text_muted)
                    .child(Icon::new(icon).size(IconSize::Sm).color(color))
                    .child(Badge::new(status_label(status)).tone(tone))
                    .when(issue.locked, |d| {
                        d.child(Badge::new(msg!("github-issues-locked")).tone(Tone::Warning))
                    })
                    .child(t(
                        &msg!(
                            "github-issues-summary",
                            author = issue.user.login.clone(),
                            count = i64::from(issue.comments)
                        ),
                        cx,
                    )),
            )
            .into_any_element()
    }

    /// Assignees, milestone and labels, and the button that changes them.
    fn meta_line(issue: &Issue, ready: bool, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let item = |label: Msg, value: String, cx: &gpui::App| {
            div()
                .flex()
                .gap(px(4.0))
                .min_w_0()
                .child(div().text_color(theme.palette.text_muted).child(t(&label, cx)))
                .child(if value.is_empty() {
                    div()
                        .text_color(theme.palette.text_muted)
                        .child(t(&msg!("github-pulls-none"), cx))
                } else {
                    div().truncate().child(value)
                })
        };
        let assignees = issue
            .assignees
            .iter()
            .map(|a| a.login.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let milestone = issue.milestone.as_ref().map_or_default(|m| m.title.clone());
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(16.0))
            .gap_y(px(6.0))
            .text_size(text_px(text::SM.size))
            .child(item(msg!("github-pulls-assigneesOf"), assignees, cx))
            .child(item(msg!("github-pulls-milestoneOf"), milestone, cx))
            .when(!issue.labels.is_empty(), |d| {
                d.child(
                    div().flex().flex_wrap().gap(px(4.0)).children(
                        issue
                            .labels
                            .iter()
                            .enumerate()
                            .map(|(i, l)| label_tag(("github-issue-label", i), l)),
                    ),
                )
            })
            .child(
                Button::new("github-issue-meta", msg!("github-issues-metaOpen"))
                    .icon(IconName::Tag)
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .disabled(!ready)
                    .on_click(cx.listener(|this, _, window, cx| this.open_meta(window, cx))),
            )
            .into_any_element()
    }

    fn conversation(shown: &Shown, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let message = |i: usize, author: &str, at: i64, body: Option<&Entity<Markdown>>| Message {
            id: ("github-issue-entry", i),
            author: author.to_string(),
            label: None,
            at,
            body: body.cloned(),
            empty: msg!("github-pulls-noDescription"),
        };
        let issue = &shown.issue;
        let first = message(
            0,
            &issue.user.login,
            issue.created_millis(),
            shown.description.as_ref(),
        );
        // They scroll with the messages, which need the room.
        let meta = Self::meta_line(issue, shown.complete, theme, cx);
        let mut children = vec![meta, first.render(theme, cx)];
        for (i, (at, entry)) in shown.conversation.iter().enumerate() {
            children.push(match entry {
                Entry::Comment { author, body } => {
                    message(i + 1, author, *at, body.as_ref()).render(theme, cx)
                }
                Entry::Event(icon, line) => div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .text_size(text_px(text::SM.size))
                    .text_color(theme.palette.text_muted)
                    .child(
                        Icon::new(*icon)
                            .size(IconSize::Sm)
                            .color(theme.palette.text_muted),
                    )
                    .child(div().min_w_0().child(t(line, cx)))
                    .when(*at > 0, |d| {
                        d.child(
                            div()
                                .flex_none()
                                .text_size(text_px(text::XS.size))
                                .text_color(theme.palette.text_faint)
                                .child(RelativeTime::new(("github-issue-entry", i + 1), *at)),
                        )
                    })
                    .into_any_element(),
            });
        }
        div()
            .id("github-issue-conversation")
            .flex()
            .flex_col()
            .gap(px(12.0))
            .p(px(16.0))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(children)
            .when(shown.preview, |d| d.child(Spinner::new()))
            .scrollbar()
            .into_any_element()
    }

    /// Offers the reasons to close the issue.
    fn open_reasons(&mut self, event: &gpui::ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let entry = |reason: CloseReason, label: Msg, icon: IconName| {
            MenuEntry::Item(MenuItem::new(reason.as_str(), label).icon(icon))
        };
        let entries = vec![
            entry(
                CloseReason::Completed,
                msg!("github-issues-closeCompleted"),
                IconName::CircleCheck,
            ),
            entry(
                CloseReason::NotPlanned,
                msg!("github-issues-closeNotPlanned"),
                IconName::CircleX,
            ),
        ];
        let keyboard = event.is_keyboard();
        self.menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_below(keyboard, window, cx);
        });
    }

    /// The comment box and the buttons below the conversation.
    fn footer(&self, shown: &Shown, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        // Nothing is sent from a state that may be out of date.
        let sending = self.sending || !shown.complete;
        let empty = self.comment.read(cx).text(cx).trim().is_empty();
        let state = if shown.issue.status() == IssueStatus::Open {
            Button::new("github-issue-close", msg!("github-issues-close"))
                .icon(IconName::CircleCheck)
                .on_click(cx.listener(Self::open_reasons))
        } else {
            Button::new("github-issue-reopen", msg!("github-pulls-reopen"))
                .icon(IconName::RotateCcw)
                .on_click(cx.listener(|this, _, window, cx| this.ask(Action::Reopen, window, cx)))
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(8.0))
            .p(px(12.0))
            .border_t_1()
            .border_color(theme.palette.border)
            .child(self.comment.clone())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .child(
                                state
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::Sm)
                                    .disabled(sending),
                            )
                            .child(self.menu.clone()),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("github-issue-comment", msg!("github-pulls-commentSend"))
                            .variant(ButtonVariant::Primary)
                            .size(ButtonSize::Sm)
                            .disabled(empty || sending)
                            .on_click(cx.listener(|this, _, window, cx| this.send_comment(window, cx))),
                    ),
            )
            .into_any_element()
    }
}

impl Render for IssueView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let root = div().flex().flex_col().size_full().min_h_0().min_w_0();
        match &self.shown {
            Loading::Idle => root
                .items_center()
                .justify_center()
                .child(EmptyState::new(IconName::CircleDot, msg!("github-issues-pick"))),
            Loading::Busy => root.p(px(16.0)).child(Spinner::new()),
            Loading::Failed(e) => root.child(
                ErrorState::new("github-issue-error", e)
                    .on_retry(cx.listener(|this, _, _, cx| this.load(true, cx))),
            ),
            Loading::Ready(shown) => root
                .child(Self::header(shown, &theme, cx))
                .child(Self::conversation(shown, &theme, cx))
                .child(self.footer(shown, &theme, cx)),
        }
        .children(self.dialog.as_ref().map(|(d, _)| d.clone()))
    }
}

#[cfg(test)]
mod tests {
    use nexora_github::Actor;

    use super::*;

    #[test]
    fn events_that_say_nothing_are_left_out() {
        let event = |name: &str, reason: Option<&str>| IssueEvent {
            event: name.into(),
            actor: Some(Actor {
                login: "octo".into(),
                ..Actor::default()
            }),
            state_reason: reason.map(String::from),
            ..IssueEvent::default()
        };
        let icon = |e: &IssueEvent| event_line(e).map(|(icon, _)| icon);
        assert_eq!(icon(&event("closed", None)), Some(IconName::CircleCheck));
        assert_eq!(
            icon(&event("closed", Some("not_planned"))),
            Some(IconName::CircleX)
        );
        assert_eq!(icon(&event("labeled", None)), Some(IconName::Tag));
        assert_eq!(icon(&event("subscribed", None)), None);
        assert_eq!(icon(&event("mentioned", None)), None);
    }
}
