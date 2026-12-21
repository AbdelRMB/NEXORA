//! Moving the current branch back to a commit: the dialog shows the
//! commits removed, the files concerned and what becomes of their changes
//! in each mode (soft, mixed, hard) before anything is done.

use gpui::{
    AnyElement, AppContext, Context, EventEmitter, FocusHandle, IntoElement, ParentElement, Render, Styled,
    Window, div, prelude::FluentBuilder,
};
use nexora_git::{ResetMode, ResetPreview};
use nexora_i18n::{Msg, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::px;
use nexora_ui::theme::Theme;
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonVariant, IconName};

use super::desktop::short;
use super::merge::{commit_rows, file_row, list, notice};
use super::{GitView, faint};

/// The answer of the dialog: the mode chosen, or nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResetOutcome(pub Option<ResetMode>);

/// The dialog that moves the current branch back to a commit.
pub struct ResetDialog {
    branch: String,
    hash: String,
    preview: ResetPreview,
    mode: ResetMode,
    method: FocusHandle,
    cancel: FocusHandle,
    confirm: FocusHandle,
    closed: bool,
}

impl std::fmt::Debug for ResetDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResetDialog")
            .field("mode", &self.mode)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<ResetOutcome> for ResetDialog {}

const fn mode_id(mode: ResetMode) -> &'static str {
    match mode {
        ResetMode::Soft => "soft",
        ResetMode::Mixed => "mixed",
        ResetMode::Hard => "hard",
    }
}

fn mode_of(id: &str) -> ResetMode {
    match id {
        "soft" => ResetMode::Soft,
        "hard" => ResetMode::Hard,
        _ => ResetMode::Mixed,
    }
}

/// The files listed in a mode, and whether each has uncommitted changes
/// that are lost: a hard reset also undoes those, listed first.
fn files_shown(preview: &ResetPreview, mode: ResetMode) -> Vec<(&str, bool)> {
    let mut files = Vec::new();
    if mode == ResetMode::Hard {
        files.extend(preview.local.iter().map(|f| (f.as_str(), true)));
    }
    let lost = files.len();
    for file in &preview.files {
        if !files[..lost].iter().any(|(f, _)| f == file) {
            files.push((file, false));
        }
    }
    files
}

impl ResetDialog {
    fn new(
        branch: String,
        hash: String,
        preview: ResetPreview,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (method, cancel, confirm) = (cx.focus_handle(), cx.focus_handle(), cx.focus_handle());
        dialog::open(vec![method.clone(), cancel.clone(), confirm.clone()], window, cx);
        window.focus(&cancel, cx);
        Self {
            branch,
            hash,
            preview,
            mode: ResetMode::Mixed,
            method,
            cancel,
            confirm,
            closed: false,
        }
    }

    fn finish(&mut self, mode: Option<ResetMode>, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed {
            return;
        }
        self.closed = true;
        dialog::close(window, cx);
        cx.emit(ResetOutcome(mode));
    }

    /// What becomes of the changes.
    fn explanation(&self) -> Msg {
        match self.mode {
            ResetMode::Soft => msg!("git-reset-softWhat"),
            ResetMode::Mixed => msg!("git-reset-mixedWhat"),
            ResetMode::Hard if self.preview.local.is_empty() => msg!("git-reset-hardWhat"),
            ResetMode::Hard => msg!("git-reset-hardLocal"),
        }
    }

    fn body(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let method = SegmentedControl::new(
            "git-reset-mode",
            msg!("git-reset-mode"),
            vec![
                Choice::new("soft", msg!("git-reset-soft")),
                Choice::new("mixed", msg!("git-reset-mixed")),
                Choice::new("hard", msg!("git-reset-hard")),
            ],
            mode_id(self.mode),
        )
        .fill()
        .track_focus(&self.method)
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.mode = mode_of(value.as_ref());
                cx.notify();
            });
        });
        let (icon, color) = if self.mode == ResetMode::Hard {
            (IconName::AlertTriangle, theme.palette.danger)
        } else {
            (IconName::Info, theme.palette.text_muted)
        };
        let files = files_shown(&self.preview, self.mode);
        let count = i64::try_from(files.len()).unwrap_or(i64::MAX);
        let title = match (self.preview.more_files, self.mode) {
            (true, _) => msg!("git-merge-filesMore", count = count),
            (false, ResetMode::Soft) => msg!("git-reset-filesSoft", count = count),
            (false, ResetMode::Mixed) => msg!("git-reset-filesMixed", count = count),
            (false, ResetMode::Hard) => msg!("git-reset-filesHard", count = count),
        };
        let lost = t(&msg!("git-reset-uncommitted"), cx);
        let rows = files
            .into_iter()
            .map(|(f, local)| file_row(f, local.then(|| lost.clone()), theme))
            .collect();
        let plan = self.preview.plan;
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(method)
            .child(notice(icon, color, t(&self.explanation(), cx)))
            .child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .child(list(
                        "git-reset-commits",
                        t(&msg!("git-reset-commits", count = plan.commits), cx),
                        commit_rows("git-reset-time", &self.preview.commits, None, theme, cx),
                        theme,
                    ))
                    .child(list("git-reset-files", t(&title, cx), rows, theme)),
            )
            .when(plan.pushed > 0, |d| {
                d.child(faint(
                    t(&msg!("git-history-resetPushed", count = plan.pushed), cx),
                    theme,
                ))
            })
            .into_any_element()
    }
}

impl Render for ResetDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        let variant = if self.mode == ResetMode::Hard {
            ButtonVariant::Danger
        } else {
            ButtonVariant::Primary
        };
        Dialog::new(msg!(
            "git-history-resetTitle",
            branch = self.branch.clone(),
            hash = short(&self.hash)
        ))
        .size(DialogSize::Lg)
        .body(self.body(&theme, cx))
        .footer(
            div()
                .flex()
                .gap(px(8.0))
                .child(
                    Button::new("git-reset-cancel", msg!("ui-confirm-cancel"))
                        .variant(ButtonVariant::Secondary)
                        .track_focus(&self.cancel)
                        .on_click(cx.listener(|this, _, window, cx| this.finish(None, window, cx))),
                )
                .child(
                    Button::new("git-reset-confirm", msg!("git-history-resetConfirm"))
                        .variant(variant)
                        .track_focus(&self.confirm)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.finish(Some(this.mode), window, cx);
                        })),
                ),
        )
        .on_close(move |window, cx| {
            let _ = this.update(cx, |d, cx| d.finish(None, window, cx));
        })
    }
}

impl GitView {
    /// Reads what the reset would remove, then asks.
    pub(super) fn ask_reset(&mut self, hash: String, window: &mut Window, cx: &mut Context<Self>) {
        let h = hash.clone();
        self.work(
            window,
            cx,
            move |s, id| s.reset_preview(id, &h),
            move |this, result, window, cx| match result {
                Ok(preview) if preview.plan.commits == 0 => {
                    Toasts::info(msg!("git-history-resetNone"), ToastOptions::default(), cx);
                }
                Ok(preview) => this.open_reset(hash, preview, window, cx),
                Err(e) => super::notify(Err(e), None, cx),
            },
        );
    }

    fn open_reset(
        &mut self,
        hash: String,
        preview: ResetPreview,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let branch = self.branch_or_head();
        let dialog = cx.new(|cx| ResetDialog::new(branch.clone(), hash.clone(), preview, window, cx));
        self.subscriptions.push(cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, _, outcome: &ResetOutcome, window, cx| {
                this.desktop.reset = None;
                if let Some(mode) = outcome.0 {
                    let done = msg!(
                        "git-history-resetDone",
                        branch = branch.clone(),
                        hash = short(&hash)
                    );
                    let hash = hash.clone();
                    this.act(window, cx, move |s, id| s.reset_to(id, &hash, mode), Some(done));
                }
                cx.notify();
            },
        ));
        self.desktop.reset = Some(dialog);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{files_shown, mode_id, mode_of};
    use nexora_git::{ResetMode, ResetPreview};

    #[test]
    fn only_a_hard_reset_lists_the_uncommitted_files() {
        let preview = ResetPreview {
            files: vec!["a".into(), "b".into()],
            local: vec!["b".into(), "c".into()],
            ..ResetPreview::default()
        };
        assert_eq!(
            files_shown(&preview, ResetMode::Soft),
            vec![("a", false), ("b", false)]
        );
        assert_eq!(
            files_shown(&preview, ResetMode::Hard),
            vec![("b", true), ("c", true), ("a", false)]
        );
    }

    #[test]
    fn each_mode_has_its_choice() {
        for mode in [ResetMode::Soft, ResetMode::Mixed, ResetMode::Hard] {
            assert_eq!(mode_of(mode_id(mode)), mode);
        }
    }
}
