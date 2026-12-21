//! Merging a branch into the current one, like GitHub Desktop: the branch
//! is chosen in the dialog, which shows before anything is done the
//! commits that come in, the files they touch and those that would be in
//! conflict, with the choice of a merge commit or a squash.

use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_git::{Branch, Commit, MergeMode, MergePreview};
use nexora_i18n::{Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Rgb, Theme, text};
use nexora_widgets::choice::{Checkbox, Choice, SegmentedControl};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::feedback::{ErrorState, Skeleton};
use nexora_widgets::field::Field;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::{Button, ButtonVariant, Icon, IconName, IconSize};

use super::desktop::short;
use super::{Loaded, faint};
use crate::git::GitService;

/// Height of the lists of commits and files: the dialog does not jump
/// from one branch to another.
pub(super) const LIST: f32 = 176.0;

/// What the dialog asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MergeOutcome {
    /// Merge `branch` into the current branch.
    Merge {
        /// The branch chosen.
        branch: String,
        /// How.
        mode: MergeMode,
    },
    /// Closed without merging.
    Closed,
}

/// The branches offered: every other local branch, then the remote ones.
pub(super) fn offered(branches: &[Branch]) -> Vec<String> {
    let mut names: Vec<&Branch> = branches
        .iter()
        .filter(|b| !b.current && !b.name.ends_with("/HEAD"))
        .collect();
    names.sort_by_key(|b| b.remote);
    names.into_iter().map(|b| b.name.clone()).collect()
}

/// The way chosen.
fn mode(squash: bool, no_ff: bool) -> MergeMode {
    if squash {
        MergeMode::Squash
    } else if no_ff {
        MergeMode::NoFastForward
    } else {
        MergeMode::Merge
    }
}

/// The dialog that merges a branch into the current one.
#[allow(clippy::struct_excessive_bools, reason = "states of the dialog")]
pub struct MergeDialog {
    service: GitService,
    project: String,
    current: String,
    select: Entity<Select>,
    branch: Option<String>,
    /// No branch can be merged.
    none: bool,
    preview: Loaded<MergePreview>,
    /// Ignores a preview that comes back after another branch was chosen.
    generation: u64,
    squash: bool,
    no_ff: bool,
    method: FocusHandle,
    cancel: FocusHandle,
    confirm: FocusHandle,
    closed: bool,
    _select: Subscription,
}

impl std::fmt::Debug for MergeDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MergeDialog")
            .field("branch", &self.branch)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<MergeOutcome> for MergeDialog {}

impl MergeDialog {
    /// A dialog merging into `current`, `branch` chosen first (when it
    /// can be merged).
    pub fn new(
        service: GitService,
        project: String,
        current: String,
        branch: Option<String>,
        squash: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let select = cx.new(|cx| {
            Select::new(
                "git-merge-branch",
                msg!("git-merge-branch"),
                Vec::new(),
                branch.clone().map(SharedString::from),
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
        let (method, cancel, confirm) = (cx.focus_handle(), cx.focus_handle(), cx.focus_handle());
        let first = select.focus_handle(cx);
        dialog::open(
            vec![first.clone(), method.clone(), cancel.clone(), confirm.clone()],
            window,
            cx,
        );
        window.focus(&first, cx);
        Self {
            service,
            project,
            current,
            select,
            branch,
            none: false,
            preview: Loaded::Loading,
            generation: 0,
            squash,
            no_ff: false,
            method,
            cancel,
            confirm,
            closed: false,
            _select: subscription,
        }
    }

    /// Fills the list, and previews the branch asked or the first one.
    fn offer(&mut self, names: &[String], cx: &mut Context<Self>) {
        let first = self
            .branch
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

    fn choose(&mut self, branch: String, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.branch = Some(branch.clone());
        self.preview = Loaded::Loading;
        self.no_ff = false;
        let (service, project) = (self.service.clone(), self.project.clone());
        let task = cx.background_spawn(async move { service.merge_preview(&project, &branch) });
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

    fn finish(&mut self, outcome: MergeOutcome, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed {
            return;
        }
        self.closed = true;
        dialog::close(window, cx);
        cx.emit(outcome);
    }

    fn merge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(branch) = self.branch.clone() {
            let mode = mode(self.squash, self.no_ff);
            self.finish(MergeOutcome::Merge { branch, mode }, window, cx);
        }
    }

    /// What the merge would do, in one sentence with its icon.
    fn summary(&self, preview: &MergePreview, branch: &str, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let p = &theme.palette;
        let current = self.current.clone();
        let count = i64::from(preview.incoming);
        let (icon, color, message) = match &preview.conflicts {
            _ if preview.incoming == 0 => (
                IconName::CircleCheck,
                p.text_muted,
                msg!(
                    "git-merge-upToDate",
                    branch = branch.to_string(),
                    current = current
                ),
            ),
            Some(c) if !c.is_empty() => (
                IconName::AlertTriangle,
                p.warning,
                msg!(
                    "git-merge-conflicts",
                    count = i64::try_from(c.len()).unwrap_or(i64::MAX)
                ),
            ),
            _ if preview.fast_forward && !self.squash && !self.no_ff => (
                IconName::CircleCheck,
                p.success,
                msg!(
                    "git-merge-fastForward",
                    branch = branch.to_string(),
                    current = current
                ),
            ),
            Some(_) => (
                IconName::CircleCheck,
                p.success,
                msg!(
                    "git-merge-clean",
                    count = count,
                    branch = branch.to_string(),
                    current = current
                ),
            ),
            None => (
                IconName::Info,
                p.text_muted,
                msg!(
                    "git-merge-unknown",
                    count = count,
                    branch = branch.to_string(),
                    current = current
                ),
            ),
        };
        notice(icon, color, t(&message, cx))
    }

    fn commits(preview: &MergePreview, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        list(
            "git-merge-commits",
            t(
                &msg!("git-merge-commits", count = i64::from(preview.incoming)),
                cx,
            ),
            commit_rows("git-merge-time", &preview.commits, None, theme, cx),
            theme,
        )
    }

    fn files(preview: &MergePreview, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let conflicts = preview.conflicts.as_deref().unwrap_or_default();
        // The files in conflict come first.
        let mut files: Vec<(&String, bool)> =
            preview.files.iter().map(|f| (f, conflicts.contains(f))).collect();
        files.sort_by_key(|(_, conflict)| !conflict);
        let conflict_label = t(&msg!("git-merge-conflict"), cx);
        let mut rows: Vec<AnyElement> = files
            .into_iter()
            .map(|(path, conflict)| file_row(path, conflict.then(|| conflict_label.clone()), theme))
            .collect();
        if preview.more_files {
            rows.push(faint(t(&msg!("git-merge-moreFiles"), cx), theme).into_any_element());
        }
        let count = i64::try_from(preview.files.len()).unwrap_or(i64::MAX);
        let title = if preview.more_files {
            msg!("git-merge-filesMore", count = count)
        } else {
            msg!("git-merge-files", count = count)
        };
        list("git-merge-files", t(&title, cx), rows, theme)
    }

    fn body(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let method = SegmentedControl::new(
            "git-merge-method",
            msg!("git-merge-method"),
            vec![
                Choice::new("merge", msg!("git-merge-commit")),
                Choice::new("squash", msg!("git-branches-squash")),
            ],
            if self.squash { "squash" } else { "merge" },
        )
        .track_focus(&self.method)
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.squash = value.as_ref() == "squash";
                cx.notify();
            });
        });
        let head = div()
            .flex()
            .items_end()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Field::new(msg!("git-merge-branch"), self.select.clone())),
            )
            .child(Field::new(msg!("git-merge-method"), method));
        let detail: AnyElement = match (&self.preview, &self.branch) {
            _ if self.none => faint(t(&msg!("git-merge-noBranch"), cx), theme).into_any_element(),
            (Loaded::Failed(e), _) => ErrorState::new("git-merge-error", e).into_any_element(),
            (Loaded::Ready(p), Some(branch)) => {
                let this = cx.entity().downgrade();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(self.summary(p, branch, theme, cx))
                    .when(p.incoming > 0, |d| {
                        d.child(
                            div()
                                .flex()
                                .gap(px(12.0))
                                .child(Self::commits(p, theme, cx))
                                .child(Self::files(p, theme, cx)),
                        )
                    })
                    .when(p.incoming > 0, |d| {
                        // One row either way: the dialog keeps its height.
                        let option: AnyElement = if self.squash {
                            faint(t(&msg!("git-branches-squashWhat"), cx), theme).into_any_element()
                        } else {
                            // Without a fast-forward, a merge commit is made anyway.
                            Checkbox::new(
                                "git-merge-noFf",
                                msg!("git-merge-noFf"),
                                self.no_ff || !p.fast_forward,
                            )
                            .disabled(!p.fast_forward)
                            .on_change(move |on, _, cx| {
                                let _ = this.update(cx, |this, cx| {
                                    this.no_ff = on;
                                    cx.notify();
                                });
                            })
                            .into_any_element()
                        };
                        d.child(div().h(px(24.0)).flex().items_center().child(option))
                    })
                    .into_any_element()
            }
            _ => Skeleton::new("git-merge-loading", LIST + 48.0).into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(head)
            .child(detail)
            .into_any_element()
    }
}

/// A sentence about what will happen, with its icon.
pub(super) fn notice(icon: IconName, color: Rgb, message: SharedString) -> AnyElement {
    div()
        .flex()
        .items_start()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(8.0))
        .bg(color.alpha(0.08))
        .text_size(text_px(text::SM.size))
        .child(
            div()
                .pt(px(2.0))
                .text_color(color)
                .child(Icon::new(icon).size(IconSize::Sm)),
        )
        .child(div().flex_1().min_w_0().child(message))
        .into_any_element()
}

/// One row per commit: hash, subject, age. `conflict` is the hash of the
/// commit marked as in conflict.
pub(super) fn commit_rows(
    id: &'static str,
    commits: &[Commit],
    conflict: Option<&str>,
    theme: &Theme,
    cx: &App,
) -> Vec<AnyElement> {
    let label = t(&msg!("git-merge-conflict"), cx);
    commits
        .iter()
        .map(|c| {
            let marked = conflict == Some(c.hash.as_str());
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .h(px(24.0))
                .text_size(text_px(text::SM.size))
                .child(
                    div()
                        .font(nexora_ui::fonts::mono())
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_faint)
                        .child(short(&c.hash)),
                )
                .child(div().flex_1().min_w_0().truncate().child(c.subject.clone()))
                .child(if marked {
                    conflict_mark(label.clone(), theme)
                } else {
                    div()
                        .flex_none()
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_faint)
                        .child(RelativeTime::new(
                            SharedString::from(format!("{id}-{}", c.hash)),
                            c.author_time.saturating_mul(1000),
                        ))
                        .into_any_element()
                })
                .into_any_element()
        })
        .collect()
}

/// The word that marks a commit or a file in conflict.
fn conflict_mark(label: SharedString, theme: &Theme) -> AnyElement {
    div()
        .flex_none()
        .text_size(text_px(text::XS.size))
        .text_color(theme.palette.warning)
        .child(label)
        .into_any_element()
}

/// One row for a file: its name, then its folder.
pub(super) fn file_row(path: &str, conflict: Option<SharedString>, theme: &Theme) -> AnyElement {
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(24.0))
        .text_size(text_px(text::SM.size))
        .child(div().flex_none().child(name.to_string()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_faint)
                .child(dir.to_string()),
        )
        .children(conflict.map(|label| conflict_mark(label, theme)))
        .into_any_element()
}

/// A titled list that scrolls, half of the width.
pub(super) fn list(
    id: &'static str,
    title: SharedString,
    rows: Vec<AnyElement>,
    theme: &Theme,
) -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_muted)
                .child(title),
        )
        .child(
            div()
                .id(id)
                .h(px(LIST))
                .px(px(10.0))
                .py(px(4.0))
                .border_1()
                .border_color(theme.palette.border)
                .rounded(px(8.0))
                .overflow_y_scroll()
                .children(rows)
                .scrollbar(),
        )
        .into_any_element()
}

impl Render for MergeDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        let ready = matches!(&self.preview, Loaded::Ready(p) if p.incoming > 0) && !self.none;
        let branch = self.branch.clone().unwrap_or_default();
        let label = if self.squash {
            msg!("git-branches-squash")
        } else {
            msg!(
                "git-merge-confirm",
                branch = branch,
                current = self.current.clone()
            )
        };
        Dialog::new(msg!("git-merge-title", current = self.current.clone()))
            .size(DialogSize::Lg)
            .body(self.body(&theme, cx))
            .footer(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(
                        Button::new("git-merge-cancel", msg!("ui-confirm-cancel"))
                            .variant(ButtonVariant::Secondary)
                            .track_focus(&self.cancel)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.finish(MergeOutcome::Closed, window, cx);
                            })),
                    )
                    .child(
                        Button::new("git-merge-confirm", label)
                            .variant(ButtonVariant::Primary)
                            .track_focus(&self.confirm)
                            .disabled(!ready)
                            .on_click(cx.listener(|this, _, window, cx| this.merge(window, cx))),
                    ),
            )
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.finish(MergeOutcome::Closed, window, cx));
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{mode, offered};
    use nexora_git::{Branch, MergeMode};

    fn branch(name: &str, remote: bool, current: bool) -> Branch {
        Branch {
            name: name.to_string(),
            remote,
            current,
            ..Branch::default()
        }
    }

    #[test]
    fn the_other_branches_are_offered_locals_first() {
        let list = [
            branch("origin/main", true, false),
            branch("origin/HEAD", true, false),
            branch("main", false, true),
            branch("topic", false, false),
        ];
        assert_eq!(offered(&list), vec!["topic", "origin/main"]);
    }

    #[test]
    fn the_mode_follows_the_choices() {
        assert_eq!(mode(false, false), MergeMode::Merge);
        assert_eq!(mode(false, true), MergeMode::NoFastForward);
        assert_eq!(mode(true, true), MergeMode::Squash);
    }
}
