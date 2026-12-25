//! The issue chosen: its description, its comments and what happened to it,
//! then the actions (comment, close, reopen, edit, sort). Closing and
//! reopening are confirmed first.

use gpui::{
    AnyElement, AnyView, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{
    ACCOUNT_CHANGED, CloseReason, CrossReference, Echoes, Issue, IssueEvent, IssueStatus, Reactions,
    time_millis,
};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tone};
use nexora_widgets::markdown::Markdown;
use nexora_widgets::markdown_editor::MarkdownEditor;
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use super::super::live::Live;
use super::form::{IssueDialog, IssueFormClosed};
use super::{status_label, status_look};
use crate::github::{GitHubService, IssueDetail};
use crate::views::github::conversation::{Loading, Message, label_tag, markdown};
use crate::views::github::external;
use crate::views::github::meta::{MetaClosed, MetaDialog, MetaTarget};
use crate::views::github::reactions::{
    Reacting, Reacts, event_line, people_of, reactions, reference, writing,
};
use crate::views::prompt::{Prompt, PromptAnswer, PromptDialog};

/// Narrowest title beside the buttons.
const TITLE_MIN: f32 = 260.0;

/// The issue shown changed on GitHub.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IssueChanged;

/// A line of the conversation.
enum Entry {
    Comment {
        /// REST identifier.
        id: u64,
        author: String,
        body: Option<Entity<Markdown>>,
    },
    Event(IconName, Msg),
    Reference(CrossReference),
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
    /// Pinned, and whether it may be deleted.
    flags: nexora_github::IssueFlags,
    /// Its sub-issues.
    sub_issues: Vec<Issue>,
    /// The types an issue may have here.
    types: Vec<nexora_github::IssueType>,
    /// The reactions.
    echoes: Echoes,
}

/// What is sent to GitHub.
enum Action {
    Comment(String),
    Close(CloseReason),
    Reopen,
    /// Locked (`true`) or unlocked.
    Lock(bool),
    /// Pinned (`true`) or unpinned, with the GraphQL identifier.
    Pin(bool, String),
    /// Moved to a repository (`owner/name`), with the GraphQL identifier.
    Transfer(String, String),
    /// Deleted, with the GraphQL identifier.
    Delete(String),
    /// The issue of this number made a sub-issue.
    AddSub(u64),
    /// The sub-issue of this number and REST identifier taken away.
    RemoveSub(u64, u64),
    /// Its type, or none.
    SetType(Option<String>),
}

/// The issue chosen.
pub struct IssueView {
    github: GitHubService,
    project: String,
    number: Option<u64>,
    shown: Loading<Shown>,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    next: Option<gpui::Task<()>>,
    comment: Entity<MarkdownEditor>,
    reacting: Reacting,
    menu: Entity<Menu>,
    /// Lock, pin, transfer, delete.
    more: Entity<Menu>,
    /// The types an issue may have.
    types: Entity<Menu>,
    dialog: Option<(AnyView, Subscription)>,
    /// The line of text being asked for.
    prompting: Option<Entity<PromptDialog>>,
    sending: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<IssueChanged> for IssueView {}

impl Live for IssueView {
    fn next(&mut self) -> &mut Option<gpui::Task<()>> {
        &mut self.next
    }

    fn reread(&mut self, cx: &mut Context<Self>) {
        // Nothing while it is read for another reason.
        if let (Some(number), Loading::Ready(shown)) = (self.number, &self.shown)
            && shown.complete
        {
            self.fetch(number, true, true, cx);
        }
    }
}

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
fn event_of(e: &IssueEvent) -> Option<(IconName, Msg)> {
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

impl Reacts for IssueView {
    fn github(&self) -> &GitHubService {
        &self.github
    }

    fn reacting(&mut self) -> &mut Reacting {
        &mut self.reacting
    }

    fn echoes(&mut self) -> Option<&mut Echoes> {
        match &mut self.shown {
            Loading::Ready(shown) => Some(&mut shown.echoes),
            _ => None,
        }
    }
}

impl IssueView {
    /// Nothing chosen yet.
    pub fn new(github: GitHubService, project: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            // Nothing of the previous account stays on screen.
            this.shown = Loading::Idle;
            this.load(false, cx);
        });
        let comment = writing(
            &github,
            &project,
            (
                msg!("github-pulls-comment"),
                msg!("github-pulls-commentPlaceholder"),
            ),
            2,
            window,
            cx,
        );
        let menu = cx.new(|cx| Menu::new(msg!("github-issues-closeAs"), Vec::new(), cx));
        let more = cx.new(|cx| Menu::new(msg!("github-issues-more"), Vec::new(), cx));
        let types = cx.new(|cx| Menu::new(msg!("github-issues-typeOf"), Vec::new(), cx));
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
            cx.subscribe_in(
                &more,
                window,
                |this: &mut Self, _, chosen: &MenuChosen, window, cx| this.more_chosen(&chosen.0, window, cx),
            ),
            cx.subscribe_in(
                &types,
                window,
                |this: &mut Self, _, chosen: &MenuChosen, window, cx| {
                    let kind = chosen.0.strip_prefix("type:").map(str::to_string);
                    this.ask(Action::SetType(kind), window, cx);
                },
            ),
        ];
        Self {
            github,
            project,
            number: None,
            shown: Loading::Idle,
            reading: 0,
            next: None,
            comment,
            reacting: Reacting::new(cx),
            menu,
            more,
            types,
            dialog: None,
            prompting: None,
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
                    flags: nexora_github::IssueFlags::default(),
                    sub_issues: Vec::new(),
                    types: Vec::new(),
                    echoes: Echoes::default(),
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
        self.fetch(number, force, false, cx);
    }

    /// Reads it; `quiet`: a failure, or an answer that says nothing new,
    /// leaves what is shown.
    fn fetch(&mut self, number: u64, force: bool, quiet: bool, cx: &mut Context<Self>) {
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
                if quiet
                    && let Loading::Ready(shown) = &this.shown
                    && result
                        .as_ref()
                        .map_or(true, |d| d.issue.updated_at == shown.issue.updated_at)
                {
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
                    id: c.id,
                    author: c.user.login.clone(),
                    body: markdown(&c.body, cx),
                };
                (time_millis(&c.created_at), entry)
            })
            .collect();
        conversation.extend(detail.events.iter().filter_map(|e| {
            let (icon, line) = event_of(e)?;
            Some((time_millis(&e.created_at), Entry::Event(icon, line)))
        }));
        let references = detail.echoes.references.iter();
        conversation.extend(references.map(|r| (r.at, Entry::Reference(r.clone()))));
        conversation.sort_by_key(|(at, _)| *at);
        let people = people_of(&detail.issue.user.login, &detail.comments);
        self.comment.update(cx, |c, _| c.set_near(people));
        Shown {
            complete: true,
            preview: false,
            issue: detail.issue,
            description,
            conversation,
            flags: detail.flags,
            sub_issues: detail.sub_issues,
            types: detail.types,
            echoes: detail.echoes,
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
            Action::Lock(true) => (
                msg!("github-issues-lockTitle", number = number),
                msg!("github-issues-lock"),
                msg!("github-issues-lockWhat"),
            ),
            Action::Lock(false) => (
                msg!("github-issues-unlockTitle", number = number),
                msg!("github-issues-unlock"),
                msg!("github-issues-unlockWhat"),
            ),
            Action::Pin(true, _) => (
                msg!("github-issues-pinTitle", number = number),
                msg!("github-issues-pin"),
                msg!("github-issues-pinWhat"),
            ),
            Action::Pin(false, _) => (
                msg!("github-issues-unpinTitle", number = number),
                msg!("github-issues-unpin"),
                msg!("github-issues-unpinWhat"),
            ),
            Action::Transfer(target, _) => (
                msg!(
                    "github-issues-transferTitle",
                    number = number,
                    repository = target.clone()
                ),
                msg!("github-issues-transfer"),
                msg!("github-issues-transferWhat", repository = target.clone()),
            ),
            Action::Delete(_) => (
                msg!("github-issues-deleteTitle", number = number),
                msg!("github-issues-delete"),
                msg!("github-issues-deleteWhat"),
            ),
            Action::AddSub(child) => (
                msg!("github-issues-addSubTitle", number = number, child = *child),
                msg!("github-issues-addSub"),
                msg!("github-issues-addSubWhat", child = *child),
            ),
            Action::RemoveSub(child, _) => (
                msg!("github-issues-removeSubTitle", number = number, child = *child),
                msg!("github-issues-removeSub"),
                msg!("github-issues-removeSubWhat", child = *child),
            ),
            Action::SetType(kind) => (
                msg!("github-issues-typeTitle", number = number),
                msg!("github-issues-typeConfirm"),
                match kind {
                    Some(kind) => msg!("github-issues-typeWhat", kind = kind.clone()),
                    None => msg!("github-issues-typeNone"),
                },
            ),
        };
        let mut spec = Confirmation::new(title, confirm);
        spec.danger = matches!(action, Action::Delete(_));
        if matches!(action, Action::Delete(_)) {
            spec.confirmation_text = Some(format!("#{number}").into());
        }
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
            Action::Lock(true) => msg!("github-issues-lockedDone", number = number),
            Action::Lock(false) => msg!("github-issues-unlocked", number = number),
            Action::Pin(true, _) => msg!("github-issues-pinned", number = number),
            Action::Pin(false, _) => msg!("github-issues-unpinned", number = number),
            Action::Transfer(target, _) => msg!(
                "github-issues-transferred",
                number = number,
                repository = target.clone()
            ),
            Action::Delete(_) => msg!("github-issues-deleted", number = number),
            Action::AddSub(_) | Action::RemoveSub(..) | Action::SetType(_) => {
                msg!("github-issues-edited", number = number)
            }
        };
        let comment = matches!(action, Action::Comment(_));
        // The issue is no longer in this repository.
        let gone = matches!(action, Action::Transfer(..) | Action::Delete(_));
        let task = cx.background_spawn(async move {
            match action {
                Action::Comment(body) => github.comment_pull(&project, number, &body).map(drop),
                Action::Close(reason) => github.close_issue(&project, number, Some(reason)),
                Action::Reopen => github.close_issue(&project, number, None),
                Action::Lock(lock) => github.lock_issue(&project, number, lock.then_some(None)),
                Action::Pin(pin, node) => github.pin_issue(&node, pin),
                Action::Transfer(target, node) => github.transfer_issue(&node, &target).map(drop),
                Action::Delete(node) => github.delete_issue(&node),
                Action::AddSub(child) => github.add_sub_issue(&project, number, child),
                Action::RemoveSub(_, id) => github.remove_sub_issue(&project, number, id),
                Action::SetType(kind) => github.set_issue_type(&project, number, kind.as_deref()),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result: Result<(), AppError> = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.sending = false;
                match result {
                    Ok(()) if gone => {
                        Toasts::success(done, ToastOptions::default(), cx);
                        if this.number == Some(number) {
                            this.number = None;
                            this.shown = Loading::Idle;
                        }
                        cx.emit(IssueChanged);
                    }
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

    /// Opens the menu of the other actions.
    fn open_more(&mut self, event: &gpui::ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Loading::Ready(shown) = &self.shown else {
            return;
        };
        let item = |value: &'static str, label: Msg, icon: IconName| {
            MenuEntry::Item(MenuItem::new(value, label).icon(icon))
        };
        let mut entries = vec![
            item("branch", msg!("github-issues-branch"), IconName::GitBranch),
            item("task", msg!("tasks-fromThis"), IconName::ListTodo),
            MenuEntry::Separator,
            if shown.issue.locked {
                item("unlock", msg!("github-issues-unlock"), IconName::Lock)
            } else {
                item("lock", msg!("github-issues-lock"), IconName::Lock)
            },
            if shown.flags.pinned {
                item("unpin", msg!("github-issues-unpin"), IconName::Pin)
            } else {
                item("pin", msg!("github-issues-pin"), IconName::Pin)
            },
            item("sub", msg!("github-issues-addSub"), IconName::Plus),
            item("transfer", msg!("github-issues-transfer"), IconName::ArrowRight),
        ];
        if shown.flags.can_delete {
            entries.push(item("delete", msg!("github-issues-delete"), IconName::Trash2));
        }
        let keyboard = event.is_keyboard();
        self.more.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_below(keyboard, window, cx);
        });
    }

    fn more_chosen(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(issue) = self.shown_issue().cloned() else {
            return;
        };
        let node = issue.node_id.clone();
        match value {
            "task" => {
                let link = nexora_tasks::Link {
                    kind: nexora_tasks::LinkKind::Issue,
                    reference: issue.html_url,
                    title: issue.title,
                    project_id: Some(self.project.clone()),
                };
                crate::shell::task_about(link, cx);
            }
            "branch" => self.ask_branch(&issue, window, cx),
            "lock" => self.ask(Action::Lock(true), window, cx),
            "unlock" => self.ask(Action::Lock(false), window, cx),
            "pin" => self.ask(Action::Pin(true, node), window, cx),
            "unpin" => self.ask(Action::Pin(false, node), window, cx),
            "delete" => self.ask(Action::Delete(node), window, cx),
            "transfer" => self.prompt(
                Prompt {
                    title: msg!("github-issues-transferTitleAsk", number = issue.number).into(),
                    description: Some(msg!("github-issues-transferHelp").into()),
                    label: msg!("github-issues-transferTo").into(),
                    hint: msg!("github-issues-transferHint").into(),
                    confirm: msg!("github-issues-next").into(),
                },
                move |this, text, window, cx| {
                    if text
                        .split_once('/')
                        .is_some_and(|(o, n)| !o.trim().is_empty() && !n.trim().is_empty())
                    {
                        this.ask(Action::Transfer(text, node.clone()), window, cx);
                    } else {
                        Toasts::error(msg!("github-issues-transferBad"), ToastOptions::default(), cx);
                    }
                },
                window,
                cx,
            ),
            "sub" => self.prompt(
                Prompt {
                    title: msg!("github-issues-addSubAsk", number = issue.number).into(),
                    description: None,
                    label: msg!("github-issues-subNumber").into(),
                    hint: Text::data("42"),
                    confirm: msg!("github-issues-next").into(),
                },
                |this, text, window, cx| match text.trim_start_matches('#').parse::<u64>() {
                    Ok(child) if child > 0 && Some(child) != this.number => {
                        this.ask(Action::AddSub(child), window, cx);
                    }
                    _ => {
                        Toasts::error(msg!("github-issues-subBad"), ToastOptions::default(), cx);
                    }
                },
                window,
                cx,
            ),
            _ => {}
        }
    }

    /// Asks for the name of the branch that answers the issue, then creates
    /// it here. The pull request opened from it will close the issue.
    fn ask_branch(&mut self, issue: &Issue, window: &mut Window, cx: &mut Context<Self>) {
        let proposed = crate::github::branch_for_issue(issue.number, &issue.title);
        self.prompt(
            Prompt {
                title: msg!("github-issues-branchTitle", number = issue.number).into(),
                description: Some(msg!("github-issues-branchHelp").into()),
                label: msg!("github-issues-branchName").into(),
                hint: Text::data(proposed.clone()),
                confirm: msg!("github-issues-branchCreate").into(),
            },
            |this, name, _, cx| {
                let (github, project, branch) = (this.github.clone(), this.project.clone(), name.clone());
                let task = cx.background_spawn(async move { github.start_branch(&project, &branch) });
                cx.spawn(async move |_, cx| {
                    let result = task.await;
                    cx.update(|cx| match result {
                        Ok(()) => {
                            let done = msg!("github-issues-branchDone", branch = name);
                            Toasts::success(done, ToastOptions::default(), cx);
                        }
                        Err(e) => {
                            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                        }
                    });
                })
                .detach();
            },
            window,
            cx,
        );
        if let Some(dialog) = self.prompting.as_ref() {
            dialog.update(cx, |d, cx| d.fill(&proposed, window, cx));
        }
    }

    /// Asks for a line of text, then gives it to `then`.
    fn prompt(
        &mut self,
        prompt: Prompt,
        then: impl Fn(&mut Self, String, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog.is_some() {
            return;
        }
        let dialog = cx.new(|cx| PromptDialog::new(prompt, window, cx));
        let done = cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, _, answer: &PromptAnswer, window, cx| {
                this.dialog = None;
                this.prompting = None;
                if let Some(text) = answer.0.clone() {
                    then(this, text, window, cx);
                }
                cx.notify();
            },
        );
        self.prompting = Some(dialog.clone());
        self.dialog = Some((dialog.into(), done));
        cx.notify();
    }

    /// Offers the types an issue may have.
    fn open_types(&mut self, event: &gpui::ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Loading::Ready(shown) = &self.shown else {
            return;
        };
        let mut entries: Vec<MenuEntry> = shown
            .types
            .iter()
            .map(|k| {
                MenuEntry::Item(MenuItem::new(
                    format!("type:{}", k.name),
                    Text::data(k.name.as_str()),
                ))
            })
            .collect();
        if shown.issue.issue_type.is_some() {
            entries.push(MenuEntry::Item(MenuItem::new(
                "none",
                msg!("github-issues-typeClear"),
            )));
        }
        let keyboard = event.is_keyboard();
        self.types.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_below(keyboard, window, cx);
        });
    }

    /// The sub-issues, and how many are done.
    fn sub_issues(shown: &Shown, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if shown.sub_issues.is_empty() {
            return None;
        }
        let done = shown
            .sub_issues
            .iter()
            .filter(|i| i.status() != IssueStatus::Open)
            .count();
        let count = |n: usize| i64::try_from(n).unwrap_or(i64::MAX);
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .p(px(8.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(theme.palette.border)
                .text_size(text_px(text::SM.size))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(t(
                    &msg!(
                        "github-issues-subIssues",
                        done = count(done),
                        total = count(shown.sub_issues.len())
                    ),
                    cx,
                )))
                .children(shown.sub_issues.iter().enumerate().map(|(i, sub)| {
                    let (icon, color) = status_look(sub.status(), theme);
                    let (number, id) = (sub.number, sub.id);
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(Icon::new(icon).size(IconSize::Sm).color(color))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(format!("#{} {}", sub.number, sub.title)),
                        )
                        .child(
                            IconButton::new(
                                ("github-issue-sub-remove", i),
                                IconName::X,
                                msg!("github-issues-removeSub"),
                            )
                            .size(ButtonSize::Xs)
                            .variant(ButtonVariant::Ghost)
                            .disabled(!shown.complete)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.ask(Action::RemoveSub(number, id), window, cx);
                            })),
                        )
                }))
                .into_any_element(),
        )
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
    fn meta_line(&self, shown: &Shown, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let (issue, ready) = (&shown.issue, shown.complete);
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
            .when(!shown.types.is_empty() || issue.issue_type.is_some(), |d| {
                d.child(item(
                    msg!("github-issues-typeOf"),
                    issue.issue_type.as_ref().map_or_default(|k| k.name.clone()),
                    cx,
                ))
                .child(
                    div()
                        .child(
                            Button::new("github-issue-type", msg!("github-issues-typeChange"))
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .disabled(!ready || shown.types.is_empty())
                                .on_click(cx.listener(Self::open_types)),
                        )
                        .child(self.types.clone()),
                )
            })
            .when(issue.locked, |d| {
                d.child(Badge::new(msg!("github-issues-lockedBadge")).tone(Tone::Warning))
            })
            .when(shown.flags.pinned, |d| {
                d.child(Badge::new(msg!("github-issues-pinnedBadge")).tone(Tone::Accent))
            })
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

    fn conversation(&self, shown: &Shown, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let echoes = &shown.echoes;
        let message = |i: usize,
                       author: &str,
                       at: i64,
                       body: Option<&Entity<Markdown>>,
                       to: Option<&Reactions>,
                       cx: &mut Context<Self>| {
            Message {
                id: ("github-issue-entry", i),
                author: author.to_string(),
                label: None,
                at,
                body: body.cloned(),
                empty: msg!("github-pulls-noDescription"),
                reactions: reactions(i, to, theme, cx),
            }
            .render(theme, cx)
        };
        let issue = &shown.issue;
        let first = message(
            0,
            &issue.user.login,
            issue.created_millis(),
            shown.description.as_ref(),
            Some(&echoes.description),
            cx,
        );
        let entries: Vec<AnyElement> = shown
            .conversation
            .iter()
            .enumerate()
            .map(|(i, (at, entry))| match entry {
                Entry::Comment { id, author, body } => {
                    message(i + 1, author, *at, body.as_ref(), echoes.comments.get(id), cx)
                }
                Entry::Event(icon, line) => {
                    event_line(i, *icon, div().min_w_0().child(t(line, cx)), *at, theme).into_any_element()
                }
                Entry::Reference(r) => reference(i, r, &issue.html_url, theme, cx),
            })
            .collect();
        // They scroll with the messages, which need the room.
        let mut children = vec![self.meta_line(shown, theme, cx)];
        children.extend(Self::sub_issues(shown, theme, cx));
        children.push(first);
        children.extend(entries);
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
                    .child(
                        div()
                            .child(
                                IconButton::new(
                                    "github-issue-more",
                                    IconName::MoreHorizontal,
                                    msg!("github-issues-more"),
                                )
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .disabled(sending)
                                .on_click(cx.listener(Self::open_more)),
                            )
                            .child(self.more.clone()),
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.keep_fresh(window, cx);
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
                .child(self.conversation(shown, &theme, cx))
                .child(self.footer(shown, &theme, cx))
                .child(self.reacting.menu()),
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
        let icon = |e: &IssueEvent| event_of(e).map(|(icon, _)| icon);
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
