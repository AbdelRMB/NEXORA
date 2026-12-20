//! Reorder, squash, reword or drop a commit of the history, from its menu.
//! Nothing is confirmed when the change only moves local commits; a drop,
//! or commits already pushed, are.

use gpui::{Context, Window};
use nexora_git::{ResetPlan, Rewrite};
use nexora_i18n::{Msg, msg};
use nexora_widgets::IconName;
use nexora_widgets::dialog::Confirmation;
use nexora_widgets::menu::{MenuEntry, MenuItem};

use super::GitView;
use super::desktop::short;
use crate::views::projects::name_dialog::NameSpec;

/// The longest subject typed (the commit form allows 72).
const MAX_SUBJECT: usize = 200;

/// The entries that change the history around a commit.
pub(super) fn rewrite_entries() -> Vec<MenuEntry> {
    let item =
        |id: &'static str, label: Msg, icon: IconName| MenuEntry::Item(MenuItem::new(id, label).icon(icon));
    vec![
        MenuEntry::Separator,
        item("moveUp", msg!("git-rewrite-moveUp"), IconName::ArrowUp),
        item("moveDown", msg!("git-rewrite-moveDown"), IconName::ArrowDown),
        item("squash", msg!("git-rewrite-squash"), IconName::Merge),
        item("reword", msg!("git-rewrite-reword"), IconName::Pencil),
        MenuEntry::Item(
            MenuItem::new("drop", msg!("git-rewrite-drop"))
                .icon(IconName::Trash2)
                .danger(),
        ),
    ]
}

impl GitView {
    /// Runs an entry of [`rewrite_entries`].
    pub(super) fn rewrite_action(
        &mut self,
        action: &str,
        hash: String,
        subject: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            "moveUp" => self.ask_rewrite(Rewrite::MoveUp(hash), window, cx),
            "moveDown" => self.ask_rewrite(Rewrite::MoveDown(hash), window, cx),
            "squash" => self.ask_rewrite(Rewrite::Squash(hash), window, cx),
            "drop" => self.ask_rewrite(Rewrite::Drop(hash), window, cx),
            "reword" => self.ask_reword(hash, subject, window, cx),
            _ => {}
        }
    }

    fn ask_reword(&mut self, hash: String, subject: &str, window: &mut Window, cx: &mut Context<Self>) {
        let spec = NameSpec {
            title: msg!("git-rewrite-rewordTitle", hash = short(&hash)),
            description: Some(msg!("git-rewrite-rewordWhat")),
            label: msg!("git-rewrite-subject"),
            confirm: msg!("git-rewrite-rewordConfirm"),
            max: MAX_SUBJECT,
            note: None,
            option: None,
            check: None,
        };
        let old = subject.trim().to_string();
        self.ask_name_note(spec, window, cx, move |this, text, _, _, window, cx| {
            // The same summary: nothing to rewrite.
            if text.trim() != old {
                this.ask_rewrite(Rewrite::Reword(hash, text.trim().to_string()), window, cx);
            }
        });
        if let Some(dialog) = &self.branches.naming {
            dialog.update(cx, |d, cx| d.set_value(subject, window, cx));
        }
    }

    /// Reads what the change rewrites, then asks when it must.
    fn ask_rewrite(&mut self, change: Rewrite, window: &mut Window, cx: &mut Context<Self>) {
        let read = change.clone();
        self.work(
            window,
            cx,
            move |s, id| s.rewrite_plan(id, &read),
            move |this, result, window, cx| match result {
                Ok(plan) if plan.pushed > 0 || matches!(change, Rewrite::Drop(_)) => {
                    this.confirm_rewrite(change, plan, window, cx);
                }
                Ok(_) => this.run_rewrite(change, window, cx),
                Err(e) => super::notify(Err(e), None, cx),
            },
        );
    }

    fn confirm_rewrite(
        &mut self,
        change: Rewrite,
        plan: ResetPlan,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let drop = matches!(change, Rewrite::Drop(_));
        let branch = self.branch_or_head();
        let mut spec = if drop {
            Confirmation::new(msg!("git-rewrite-dropTitle"), msg!("git-rewrite-dropConfirm"))
        } else {
            Confirmation::new(
                msg!("git-rewrite-title", branch = branch.clone()),
                msg!("git-rewrite-confirm"),
            )
        };
        spec.danger = true;
        if drop {
            spec.consequences.push(msg!("git-rewrite-dropWhat").into());
        }
        spec.consequences
            .push(msg!("git-rewrite-commits", count = plan.commits, branch = branch).into());
        if plan.pushed > 0 {
            spec.consequences
                .push(msg!("git-history-resetPushed", count = plan.pushed).into());
        }
        self.confirm(spec, window, cx, move |this, _, window, cx| {
            this.run_rewrite(change, window, cx);
        });
    }

    fn run_rewrite(&mut self, change: Rewrite, window: &mut Window, cx: &mut Context<Self>) {
        let done = match &change {
            Rewrite::MoveUp(_) | Rewrite::MoveDown(_) => msg!("git-rewrite-moved"),
            Rewrite::Squash(_) => msg!("git-rewrite-squashed"),
            Rewrite::Reword(_, _) => msg!("git-rewrite-reworded"),
            Rewrite::Drop(_) => msg!("git-rewrite-dropped"),
        };
        self.act(window, cx, move |s, id| s.rewrite(id, &change), Some(done));
    }
}
