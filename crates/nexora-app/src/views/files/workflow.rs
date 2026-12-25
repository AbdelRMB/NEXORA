//! The mistakes of a workflow of GitHub Actions, told above its text while
//! it is written.

use gpui::{Context, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder};
use nexora_github::{Fault, WorkflowProblem, is_workflow_file, workflow_problems};
use nexora_i18n::{Msg, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconName, IconSize};

use super::preview::FilePreview;

/// A mistake, in words.
fn words(p: &WorkflowProblem) -> Msg {
    let name = p.name.clone();
    match p.fault {
        Fault::Tab => msg!("files-workflow-tab"),
        Fault::NoTrigger => msg!("files-workflow-noTrigger"),
        Fault::UnknownEvent => msg!("files-workflow-unknownEvent", name = name),
        Fault::NoJobs => msg!("files-workflow-noJobs"),
        Fault::NoRunner => msg!("files-workflow-noRunner", name = name),
        Fault::NoSteps => msg!("files-workflow-noSteps", name = name),
        Fault::UnknownNeed => msg!("files-workflow-unknownNeed", name = name),
        Fault::EmptyStep => msg!("files-workflow-emptyStep"),
        Fault::DoubleStep => msg!("files-workflow-doubleStep"),
        Fault::Duplicate => msg!("files-workflow-duplicate", name = name),
        Fault::OpenExpression => msg!("files-workflow-openExpression"),
    }
}

/// The mistake to show with the cursor at `line`: the one there, or the
/// next one, or the first.
fn shown(problems: &[WorkflowProblem], line: usize) -> usize {
    problems.iter().position(|p| p.line >= line).unwrap_or(0)
}

impl FilePreview {
    /// Reads the workflow again.
    pub(super) fn find_problems(&mut self, cx: &mut Context<Self>) {
        self.problems = if self.editing.is_some() && is_workflow_file(&self.path) {
            workflow_problems(&self.editor.read(cx).text())
        } else {
            Vec::new()
        };
    }

    /// The cursor on the mistake shown, or on the next one when it is there.
    fn next_problem(&mut self, cx: &mut Context<Self>) {
        let line = self.cursor(cx).0;
        let mut i = shown(&self.problems, line);
        if self.problems.get(i).is_some_and(|p| p.line == line) {
            i = shown(&self.problems, line + 1);
        }
        if let Some(line) = self.problems.get(i).map(|p| p.line) {
            self.editor.update(cx, |e, cx| e.go_to(line, 1, cx));
        }
        cx.notify();
    }

    pub(super) fn workflow_bar(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let line = self.cursor(cx).0;
        let p = self.problems.get(shown(&self.problems, line))?;
        let count = self.problems.len();
        let what = t(&words(p), cx).to_string();
        let what = msg!("files-workflow-at", line = p.line, what = what);
        let alone = count == 1 && p.line == line;
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.0))
                .px(px(16.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(theme.palette.border)
                .bg(theme.palette.warning.alpha(0.12))
                .text_size(text_px(text::SM.size))
                .child(
                    Icon::new(IconName::AlertTriangle)
                        .size(IconSize::Sm)
                        .color(theme.palette.warning),
                )
                .child(
                    div()
                        .flex_none()
                        .child(t(&msg!("files-workflow-count", count = count), cx)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(theme.palette.text_muted)
                        .child(t(&what, cx)),
                )
                .when(!alone, |d| {
                    d.child(
                        Button::new("file-workflow-next", msg!("files-workflow-next"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|this, _, _, cx| this.next_problem(cx))),
                    )
                })
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_mistake_follows_the_cursor() {
        let at = |line| WorkflowProblem {
            line,
            fault: Fault::Tab,
            name: String::new(),
        };
        let all = [at(2), at(5)];
        assert_eq!([1, 2, 3, 6].map(|line| shown(&all, line)), [0, 0, 1, 0]);
    }
}
