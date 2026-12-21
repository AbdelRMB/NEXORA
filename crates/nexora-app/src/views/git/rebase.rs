//! Replaying the current branch on another one, like GitHub Desktop: the
//! branch is chosen in the dialog, which shows before anything is done
//! the commits replayed, those they are put on, the first one that would
//! stop on a conflict and whether a force push will be needed.

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_git::{Branch, RebaseForecast, RebasePreview};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::px;
use nexora_ui::theme::Theme;
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::feedback::{ErrorState, Skeleton};
use nexora_widgets::field::Field;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::{Button, ButtonVariant, IconName};

use super::desktop::short;
use super::merge::{LIST, commit_rows, file_row, list, notice, offered};
use super::{Loaded, faint};
use crate::git::GitService;

/// What the dialog asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RebaseOutcome {
    /// Replay the current branch.
    Rebase {
        /// The branch it is put on.
        onto: String,
        /// Put the uncommitted changes aside meanwhile.
        autostash: bool,
    },
    /// Closed without rebasing.
    Closed,
}

/// The dialog that replays the current branch on another one.
pub struct RebaseDialog {
    service: GitService,
    project: String,
    current: String,
    select: Entity<Select>,
    onto: Option<String>,
    /// There is no other branch.
    none: bool,
    preview: Loaded<RebasePreview>,
    /// Ignores a preview that comes back after another branch was chosen.
    generation: u64,
    cancel: FocusHandle,
    confirm: FocusHandle,
    closed: bool,
    _select: Subscription,
}

impl std::fmt::Debug for RebaseDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RebaseDialog")
            .field("onto", &self.onto)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<RebaseOutcome> for RebaseDialog {}

/// The color of a sentence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tone {
    Muted,
    Success,
    Warning,
}

/// How the replay is expected to go, in one sentence.
fn summary(preview: &RebasePreview, onto: &str, current: &str) -> (IconName, Tone, Msg) {
    let (onto, current) = (onto.to_string(), current.to_string());
    let count = i64::from(preview.replayed);
    if preview.incoming == 0 {
        return (
            IconName::CircleCheck,
            Tone::Muted,
            msg!("git-rebase-upToDate", branch = onto, current = current),
        );
    }
    if preview.replayed == 0 {
        return (
            IconName::CircleCheck,
            Tone::Success,
            msg!("git-rebase-forward", branch = onto, current = current),
        );
    }
    match &preview.forecast {
        RebaseForecast::Clean => (
            IconName::CircleCheck,
            Tone::Success,
            msg!(
                "git-rebase-clean",
                count = count,
                branch = onto,
                current = current
            ),
        ),
        RebaseForecast::Stops { hash, .. } => (
            IconName::AlertTriangle,
            Tone::Warning,
            msg!("git-rebase-stops", hash = short(hash)),
        ),
        RebaseForecast::Unknown => (
            IconName::Info,
            Tone::Muted,
            msg!(
                "git-rebase-unknown",
                count = count,
                branch = onto,
                current = current
            ),
        ),
    }
}

impl RebaseDialog {
    /// A dialog replaying `current`, on `onto` first (when it can be
    /// chosen).
    pub fn new(
        service: GitService,
        project: String,
        current: String,
        onto: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let select = cx.new(|cx| {
            Select::new(
                "git-rebase-branch",
                msg!("git-rebase-branch"),
                Vec::new(),
                onto.clone().map(SharedString::from),
                cx,
            )
            .searchable()
        });
        let subscription = cx.subscribe(&select, |this: &mut Self, _, e: &SelectChanged, cx| {
            this.choose(e.0.to_string(), cx);
        });
        let (s, p) = (service.clone(), project.clone());
        let task = cx.background_spawn(async move { s.branches(&p) });
        cx.spawn(async move |this, cx| {
            let result: Result<Vec<Branch>, AppError> = task.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(branches) => this.offer(&offered(&branches), cx),
                Err(e) => {
                    this.preview = Loaded::Failed(e);
                    cx.notify();
                }
            });
        })
        .detach();
        let (cancel, confirm) = (cx.focus_handle(), cx.focus_handle());
        let first = select.focus_handle(cx);
        dialog::open(vec![first.clone(), cancel.clone(), confirm.clone()], window, cx);
        window.focus(&first, cx);
        Self {
            service,
            project,
            current,
            select,
            onto,
            none: false,
            preview: Loaded::Loading,
            generation: 0,
            cancel,
            confirm,
            closed: false,
            _select: subscription,
        }
    }

    /// Fills the list, and previews the branch asked or the first one.
    fn offer(&mut self, names: &[String], cx: &mut Context<Self>) {
        let first = self
            .onto
            .clone()
            .filter(|b| names.contains(b))
            .or_else(|| names.first().cloned());
        let options = names
            .iter()
            .map(|n| SelectOption::new(n.clone(), Text::data(n.clone())))
            .collect();
        let value = first.clone().map(SharedString::from);
        self.select.update(cx, |s, cx| {
            s.set_options(options, cx);
            s.set_value(value, cx);
        });
        if let Some(branch) = first {
            self.choose(branch, cx);
        } else {
            self.none = true;
            cx.notify();
        }
    }

    fn choose(&mut self, onto: String, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.onto = Some(onto.clone());
        self.preview = Loaded::Loading;
        let (service, project) = (self.service.clone(), self.project.clone());
        let task = cx.background_spawn(async move { service.rebase_preview(&project, &onto) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.generation == generation {
                    this.preview = match result {
                        Ok(p) => Loaded::Ready(p),
                        Err(e) => Loaded::Failed(e),
                    };
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn finish(&mut self, outcome: RebaseOutcome, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed {
            return;
        }
        self.closed = true;
        dialog::close(window, cx);
        cx.emit(outcome);
    }

    fn rebase(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let (Some(onto), Loaded::Ready(p)) = (self.onto.clone(), &self.preview) {
            let autostash = p.local_changes;
            self.finish(RebaseOutcome::Rebase { onto, autostash }, window, cx);
        }
    }

    fn lists(preview: &RebasePreview, onto: &str, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let stop = match &preview.forecast {
            RebaseForecast::Stops { hash, files } => Some((hash.as_str(), files)),
            _ => None,
        };
        let replayed = list(
            "git-rebase-commits",
            t(
                &msg!("git-rebase-commits", count = i64::from(preview.replayed)),
                cx,
            ),
            commit_rows(
                "git-rebase-time",
                &preview.commits,
                stop.map(|(h, _)| h),
                theme,
                cx,
            ),
            theme,
        );
        // The files in conflict say more than the commits of the branch.
        let beside = if let Some((_, files)) = stop {
            let count = i64::try_from(files.len()).unwrap_or(i64::MAX);
            list(
                "git-rebase-files",
                t(&msg!("git-rebase-files", count = count), cx),
                files.iter().map(|f| file_row(f, None, theme)).collect(),
                theme,
            )
        } else {
            list(
                "git-rebase-incoming",
                t(
                    &msg!(
                        "git-rebase-incoming",
                        count = i64::from(preview.incoming),
                        branch = onto.to_string()
                    ),
                    cx,
                ),
                commit_rows("git-rebase-base", &preview.incoming_commits, None, theme, cx),
                theme,
            )
        };
        div()
            .flex()
            .gap(px(12.0))
            // Without a commit to replay, the new ones take the whole width.
            .when(preview.replayed > 0, |d| d.child(replayed))
            .child(beside)
            .into_any_element()
    }

    /// What else happens: a force push, merges lost, changes put aside.
    fn consequences(preview: &RebasePreview) -> Vec<Msg> {
        let mut lines = Vec::new();
        if preview.replayed > 0 {
            lines.push(if preview.pushed > 0 {
                msg!("git-rebase-pushed", count = i64::from(preview.pushed))
            } else {
                msg!("git-rebase-hashes")
            });
        }
        if preview.merges > 0 {
            lines.push(msg!("git-rebase-merges", count = i64::from(preview.merges)));
        }
        if preview.local_changes {
            lines.push(msg!("git-rebase-localChanges"));
        }
        lines
    }

    fn body(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let detail: AnyElement = match (&self.preview, &self.onto) {
            _ if self.none => faint(t(&msg!("git-rebase-noBranch"), cx), theme).into_any_element(),
            (Loaded::Failed(e), _) => ErrorState::new("git-rebase-error", e).into_any_element(),
            (Loaded::Ready(p), Some(onto)) => {
                let (icon, tone, message) = summary(p, onto, &self.current);
                let color = match tone {
                    Tone::Muted => theme.palette.text_muted,
                    Tone::Success => theme.palette.success,
                    Tone::Warning => theme.palette.warning,
                };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(notice(icon, color, t(&message, cx)))
                    .when(p.incoming > 0, |d| {
                        d.child(Self::lists(p, onto, theme, cx)).child(
                            div().flex().flex_col().gap(px(4.0)).children(
                                Self::consequences(p)
                                    .iter()
                                    .map(|m| faint(t(m, cx), theme).into_any_element()),
                            ),
                        )
                    })
                    .into_any_element()
            }
            _ => Skeleton::new("git-rebase-loading", LIST + 48.0).into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(Field::new(msg!("git-rebase-branch"), self.select.clone()))
            .child(detail)
            .into_any_element()
    }
}

impl Render for RebaseDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        let ready = matches!(&self.preview, Loaded::Ready(p) if p.incoming > 0) && !self.none;
        let label = self.onto.clone().map_or_else(
            || msg!("git-branches-rebase"),
            |onto| msg!("git-rebase-confirm", branch = onto),
        );
        Dialog::new(msg!("git-rebase-title", current = self.current.clone()))
            .size(DialogSize::Lg)
            .body(self.body(&theme, cx))
            .footer(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(
                        Button::new("git-rebase-cancel", msg!("ui-confirm-cancel"))
                            .variant(ButtonVariant::Secondary)
                            .track_focus(&self.cancel)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.finish(RebaseOutcome::Closed, window, cx);
                            })),
                    )
                    .child(
                        Button::new("git-rebase-confirm", label)
                            .variant(ButtonVariant::Primary)
                            .track_focus(&self.confirm)
                            .disabled(!ready)
                            .on_click(cx.listener(|this, _, window, cx| this.rebase(window, cx))),
                    ),
            )
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.finish(RebaseOutcome::Closed, window, cx));
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{RebaseDialog, Tone, summary};
    use nexora_git::{RebaseForecast, RebasePreview};

    #[test]
    fn the_sentence_follows_the_preview() {
        let tone = |p: &RebasePreview| summary(p, "main", "topic").1;
        let mut p = RebasePreview::default();
        assert_eq!(tone(&p), Tone::Muted, "nothing to do");
        p.incoming = 2;
        assert_eq!(tone(&p), Tone::Success, "moves forward");
        p.replayed = 1;
        assert_eq!(tone(&p), Tone::Muted, "not foreseen");
        p.forecast = RebaseForecast::Clean;
        assert_eq!(tone(&p), Tone::Success);
        p.forecast = RebaseForecast::Stops {
            hash: "a".repeat(40),
            files: vec!["a.txt".into()],
        };
        assert_eq!(tone(&p), Tone::Warning);
    }

    #[test]
    fn the_consequences_are_all_told() {
        let told = |p: &RebasePreview| RebaseDialog::consequences(p).len();
        let mut p = RebasePreview {
            incoming: 1,
            ..RebasePreview::default()
        };
        assert_eq!(told(&p), 0);
        p.replayed = 1;
        p.merges = 1;
        p.local_changes = true;
        assert_eq!(told(&p), 3);
    }
}
