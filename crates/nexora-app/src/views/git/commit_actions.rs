//! The actions of the menu of a commit that move the branch or HEAD
//! (reset, checkout), copy its hash or open it on GitHub.

use gpui::{ClipboardItem, Context, Window};
use nexora_git::{ResetMode, ResetPlan};
use nexora_i18n::msg;
use nexora_widgets::dialog::Confirmation;
use nexora_widgets::toast::{ToastOptions, Toasts};

use nexora_widgets::IconName;
use nexora_widgets::menu::{MenuEntry, MenuItem};

use super::GitView;
use super::desktop::short;

/// Menu ids of the tags of a commit: the prefix, then the tag.
pub(super) const PUSH_TAG: &str = "pushTag:";
pub(super) const DELETE_TAG: &str = "deleteTag:";

/// The entries of the tags of a commit: push it, delete it.
pub(super) fn tag_entries(tags: &[String]) -> Vec<MenuEntry> {
    let mut entries = Vec::new();
    for tag in tags {
        entries.push(MenuEntry::Separator);
        entries.push(MenuEntry::Item(
            MenuItem::new(
                format!("{PUSH_TAG}{tag}"),
                msg!("git-tags-push", tag = tag.clone()),
            )
            .icon(IconName::Upload),
        ));
        let mut delete = MenuItem::new(
            format!("{DELETE_TAG}{tag}"),
            msg!("git-tags-delete", tag = tag.clone()),
        )
        .icon(IconName::Trash2);
        delete.danger = true;
        entries.push(MenuEntry::Item(delete));
    }
    entries
}
use crate::views::github::external;

impl GitView {
    /// The page of the repository on GitHub, when it has one: the menu of
    /// a commit then opens the commit there.
    pub fn with_web_page(&mut self, page: Option<String>) {
        self.web_page = page.filter(|p| external::is_github_url(p));
    }

    pub(super) fn has_web_page(&self) -> bool {
        self.web_page.is_some()
    }

    /// Checks the branch of a pull request out.
    pub fn checkout_pull(
        &mut self,
        pull: nexora_git::PullCheckout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let done = msg!("github-pulls-checkedOut", branch = pull.local_branch());
        self.act(window, cx, move |s, id| s.checkout_pull(id, pull), Some(done));
    }

    pub(super) fn copy_path(path: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(path));
        Toasts::success(msg!("git-changes-pathCopied"), ToastOptions::default(), cx);
    }

    pub(super) fn copy_hash(hash: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(hash.to_string()));
        Toasts::success(msg!("git-history-hashCopied"), ToastOptions::default(), cx);
    }

    /// Asks before opening the commit on GitHub (the address is shown).
    pub(super) fn open_on_github(&self, hash: &str, cx: &mut Context<Self>) {
        if let Some(page) = &self.web_page {
            external::open(&format!("{}/commit/{hash}", page.trim_end_matches('/')), cx);
        }
    }

    /// Asks before opening `path`, as it is on `branch`, on GitHub.
    pub(super) fn open_file_on_github(&self, branch: &str, path: &str, cx: &mut Context<Self>) {
        if let Some(page) = &self.web_page {
            external::open(&file_url(page, branch, path), cx);
        }
    }

    pub(super) fn push_tag(&mut self, tag: String, window: &mut Window, cx: &mut Context<Self>) {
        let t = tag.clone();
        self.act(
            window,
            cx,
            move |s, id| s.push_tag(id, &t, false),
            Some(msg!("git-tags-pushed", tag = tag)),
        );
    }

    pub(super) fn ask_delete_tag(&mut self, tag: String, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(
            msg!("git-tags-deleteTitle", tag = tag.clone()),
            msg!("git-tags-deleteConfirm"),
        );
        spec.consequences = vec![msg!("git-tags-deleteWhat").into()];
        spec.option = Some((msg!("git-tags-deleteRemote").into(), false));
        self.confirm(spec, window, cx, move |this, remote, window, cx| {
            let t = tag.clone();
            this.act(
                window,
                cx,
                move |s, id| {
                    s.delete_tag(id, &t)?;
                    if remote { s.push_tag(id, &t, true) } else { Ok(()) }
                },
                Some(msg!("git-tags-deleted", tag = tag)),
            );
        });
    }

    pub(super) fn ask_checkout_commit(&mut self, hash: String, window: &mut Window, cx: &mut Context<Self>) {
        let s = short(&hash);
        let mut spec = Confirmation::new(
            msg!("git-history-checkoutTitle", hash = s.clone()),
            msg!("git-history-checkout"),
        );
        spec.danger = false;
        spec.consequences = vec![msg!("git-history-checkoutWhat").into()];
        self.confirm(spec, window, cx, move |this, _, window, cx| {
            this.act(
                window,
                cx,
                move |s, id| s.checkout_commit(id, &hash),
                Some(msg!("git-history-checkedOut", hash = s)),
            );
        });
    }

    /// Reads what the reset would remove, then asks.
    pub(super) fn ask_reset(&mut self, hash: String, window: &mut Window, cx: &mut Context<Self>) {
        let h = hash.clone();
        self.work(
            window,
            cx,
            move |s, id| s.reset_plan(id, &h),
            move |this, result, window, cx| match result {
                Ok(plan) if plan.commits == 0 => {
                    Toasts::info(msg!("git-history-resetNone"), ToastOptions::default(), cx);
                }
                Ok(plan) => this.confirm_reset(hash, plan, window, cx),
                Err(e) => super::notify(Err(e), None, cx),
            },
        );
    }

    fn confirm_reset(&mut self, hash: String, plan: ResetPlan, window: &mut Window, cx: &mut Context<Self>) {
        let (s, branch) = (short(&hash), self.branch_or_head());
        let mut spec = Confirmation::new(
            msg!(
                "git-history-resetTitle",
                branch = branch.clone(),
                hash = s.clone()
            ),
            msg!("git-history-resetConfirm"),
        );
        spec.consequences = vec![
            msg!(
                "git-history-resetCommits",
                count = plan.commits,
                branch = branch.clone()
            )
            .into(),
            msg!("git-history-resetKeep").into(),
        ];
        if plan.pushed > 0 {
            spec.consequences
                .push(msg!("git-history-resetPushed", count = plan.pushed).into());
        }
        spec.option = Some((msg!("git-history-resetHard").into(), false));
        self.confirm(spec, window, cx, move |this, hard, window, cx| {
            let mode = if hard { ResetMode::Hard } else { ResetMode::Mixed };
            this.act(
                window,
                cx,
                move |s, id| s.reset_to(id, &hash, mode),
                Some(msg!("git-history-resetDone", branch = branch, hash = s)),
            );
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_a_page_on_github_is_kept() {
        let ok = "https://github.com/octo/app";
        assert!(crate::views::github::external::is_github_url(ok));
        assert!(!crate::views::github::external::is_github_url(
            "https://evil.example/octo"
        ));
    }
}

/// The page of `path` on `branch`: both escaped, the `/` of the path
/// kept.
fn file_url(page: &str, branch: &str, path: &str) -> String {
    format!(
        "{}/blob/{}/{}",
        page.trim_end_matches('/'),
        external::escaped(branch),
        external::escaped(path.trim_start_matches('/'))
    )
}

#[cfg(test)]
mod file_url_tests {
    use super::file_url;

    #[test]
    fn a_file_on_github_has_an_escaped_address() {
        assert_eq!(
            file_url("https://github.com/o/r/", "feat/x#1", "src/a b.rs"),
            "https://github.com/o/r/blob/feat/x%231/src/a%20b.rs"
        );
    }
}
