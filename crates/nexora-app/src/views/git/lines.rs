//! Choosing some lines of the diff of a changed file, to stage, unstage or
//! discard them without the rest of the file.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::FluentBuilder};
use nexora_core::ErrorCode;
use nexora_git::{DiffSide, FileDiff, FileStatus, LineAction, LineAt, LineKind};
use nexora_i18n::msg;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::dialog::Confirmation;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant};

use super::diff::Picking;
use super::model::Section;
use super::{GitView, Loaded, notify};

/// The lines chosen in the diff shown.
#[derive(Default)]
pub(super) struct Picked {
    lines: Rc<HashSet<LineAt>>,
    /// The line chosen last: where a choice with Shift starts.
    anchor: Option<LineAt>,
}

/// Every changed line of a hunk.
fn changed(file: &FileDiff, hunk: usize) -> impl Iterator<Item = LineAt> + '_ {
    file.hunks
        .get(hunk)
        .into_iter()
        .flat_map(|h| h.lines.iter().enumerate())
        .filter(|(_, l)| l.kind != LineKind::Context)
        .map(move |(i, _)| (hunk, i))
}

impl Picked {
    /// Chooses or leaves out a line; with `range`, every line since the one
    /// chosen last is chosen.
    fn toggle(&mut self, file: &FileDiff, at: LineAt, range: bool) {
        let mut lines = HashSet::clone(&self.lines);
        match self.anchor.filter(|_| range) {
            Some(from) => {
                let (first, last) = (from.min(at), from.max(at));
                lines.extend(
                    (first.0..=last.0)
                        .flat_map(|h| changed(file, h))
                        .filter(|l| (first..=last).contains(l)),
                );
            }
            None if !lines.remove(&at) => {
                lines.insert(at);
            }
            None => {}
        }
        self.anchor = Some(at);
        self.lines = Rc::new(lines);
    }
}

/// What can be done with lines of a file: nothing for a rename, a mode
/// change, a binary file or a conflict.
fn actions(section: Section, file: &FileDiff) -> &'static [LineAction] {
    let whole = file.binary
        || matches!(file.status, FileStatus::Renamed | FileStatus::Copied)
        || (!file.old_mode.is_empty() && !file.new_mode.is_empty());
    match section {
        _ if whole => &[],
        Section::Staged => &[LineAction::Unstage],
        Section::Changes => &[LineAction::Stage, LineAction::Discard],
        Section::Untracked => &[LineAction::Stage],
        Section::Conflicts => &[],
    }
}

impl GitView {
    fn shown_file(&self) -> Option<&FileDiff> {
        match &self.changes.shown.as_ref()?.diff {
            Loaded::Ready((prepared, None)) => prepared.files().first(),
            _ => None,
        }
    }

    /// How lines are chosen in the diff shown; `None` when they cannot be.
    pub(super) fn picking(&self, cx: &mut Context<Self>) -> Option<Picking> {
        let section = self.changes.shown.as_ref()?.section;
        let actions = actions(section, self.shown_file()?);
        if actions.is_empty() || self.changes.ignore_whitespace {
            return None;
        }
        let (lines, hunks) = (cx.entity().downgrade(), cx.entity().downgrade());
        Some(Picking {
            lines: self.changes.picked.lines.clone(),
            actions,
            on_line: Rc::new(move |at, range, _, cx| {
                let _ = lines.update(cx, |this, cx| {
                    let Some(file) = this.shown_file().cloned() else {
                        return;
                    };
                    this.changes.picked.toggle(&file, at, range);
                    cx.notify();
                });
            }),
            on_hunk: Rc::new(move |hunk, action, window, cx| {
                let _ = hunks.update(cx, |this, cx| {
                    let lines = this.shown_file().map(|f| changed(f, hunk).collect());
                    this.run_lines(lines.unwrap_or_default(), action, window, cx);
                });
            }),
        })
    }

    fn run_lines(
        &mut self,
        lines: HashSet<LineAt>,
        action: LineAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if lines.is_empty() {
            return;
        }
        if action != LineAction::Discard {
            self.apply_lines(lines, action, window, cx);
            return;
        }
        let Some(path) = self.changes.shown.as_ref().map(|s| s.path.clone()) else {
            return;
        };
        let count = i64::try_from(lines.len()).unwrap_or(i64::MAX);
        let mut spec = Confirmation::new(
            msg!("git-lines-discardTitle", count = count),
            msg!("git-discard-confirm"),
        );
        spec.description = Some(msg!("git-lines-discardDescription", path = path).into());
        self.confirm(spec, window, cx, move |this, _, window, cx| {
            this.apply_lines(lines, action, window, cx);
        });
    }

    fn apply_lines(
        &mut self,
        lines: HashSet<LineAt>,
        action: LineAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(file), Some(shown)) = (self.shown_file().cloned(), &self.changes.shown) else {
            return;
        };
        let (path, side): (String, DiffSide) = (shown.path.clone(), super::changes::side_of(shown.section));
        self.changes.picked = Picked::default();
        self.work(
            window,
            cx,
            move |s, id| s.apply_lines(id, &path, side, &file, &lines, action),
            |this, result, _, cx| match result {
                Err(e) if e.code() == ErrorCode::InvalidArgument => {
                    Toasts::error(msg!("git-lines-refused"), ToastOptions::default(), cx);
                    this.reload_shown(false, cx);
                }
                result => {
                    // At once: the next lines are chosen in the diff that is left.
                    this.refresh_shown(cx);
                    notify(result, None, cx);
                }
            },
        );
        cx.notify();
    }

    /// The bar above the diff, while lines are chosen.
    pub(super) fn lines_bar(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let count = self.changes.picked.lines.len();
        let actions = self.picking(cx).filter(|_| count > 0)?.actions;
        let count = i64::try_from(count).unwrap_or(i64::MAX);
        Some(
            div()
                .absolute()
                .bottom(px(12.0))
                .left(px(12.0))
                .right(px(12.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(12.0))
                .py(px(6.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(theme.palette.border_strong)
                .bg(theme.palette.bg_elevated)
                .shadow_md()
                .text_size(text_px(text::SM.size))
                .child(
                    div()
                        .flex_1()
                        .child(t(&msg!("git-lines-count", count = count), cx)),
                )
                .children(actions.iter().map(|&action| {
                    let (id, label) = match action {
                        LineAction::Stage => ("git-lines-stage", msg!("git-lines-stage")),
                        LineAction::Unstage => ("git-lines-unstage", msg!("git-lines-unstage")),
                        LineAction::Discard => ("git-lines-discard", msg!("git-lines-discard")),
                    };
                    Button::new(id, label)
                        .size(ButtonSize::Sm)
                        .when(action == LineAction::Discard, |b| b.variant(ButtonVariant::Ghost))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let lines = HashSet::clone(&this.changes.picked.lines);
                            this.run_lines(lines, action, window, cx);
                        }))
                }))
                .child(
                    Button::new("git-lines-clear", msg!("git-lines-clear"))
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.changes.picked = Picked::default();
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use nexora_git::parse_patch;

    use super::*;

    #[test]
    fn a_range_takes_only_changed_lines() {
        let file = parse_patch(
            "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n@@ -9 +9,2 @@\n j\n+J\n",
        )
        .remove(0);
        let mut picked = Picked::default();
        picked.toggle(&file, (1, 1), false);
        picked.toggle(&file, (0, 2), true);
        assert_eq!(*picked.lines, HashSet::from([(0, 2), (1, 1)]));
        picked.toggle(&file, (1, 1), false);
        assert_eq!(*picked.lines, HashSet::from([(0, 2)]));
        assert_eq!(actions(Section::Changes, &file).len(), 2);
        assert_eq!(actions(Section::Conflicts, &file), &[] as &[LineAction]);
    }
}
