//! The layout of GitHub Desktop, used by the current repository of the
//! GitHub section: a left column with the Changes and History tabs (the
//! changed files and the commit form, or the commits), the diff or the
//! commit on the right. The toolbar (repository, branch, fetch, pull,
//! push) belongs to the section; this view then draws no header of its own.

use std::rc::Rc;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};
use nexora_git::PushOptions;
use nexora_i18n::{Msg, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::{Button, ButtonVariant, Icon, IconName, IconSize};

use super::{GitView, Tab, faint};
use crate::git::Details;

/// Width of the left column. Its tabs go on a second line when they do not
/// fit.
const SIDEBAR_WIDTH: f32 = 400.0;

/// What the branch needs next: the button of the toolbar, and the
/// suggestion when there is nothing to commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncStep {
    /// It has no upstream: publish it.
    Publish,
    /// It is behind.
    Pull,
    /// It is ahead.
    Push,
    /// Up to date, as far as known.
    Fetch,
}

/// The next step of a branch; `None` without remote, detached or unborn.
#[must_use]
pub fn next_step(details: &Details) -> Option<SyncStep> {
    let status = &details.status;
    let (ahead, behind) = status.ahead_behind.map_or((0, 0), |a| (a.ahead, a.behind));
    if details.remotes.is_empty() || status.head.detached || status.head.unborn {
        None
    } else if status.upstream.is_empty() {
        Some(SyncStep::Publish)
    } else if behind > 0 {
        Some(SyncStep::Pull)
    } else if ahead > 0 {
        Some(SyncStep::Push)
    } else {
        Some(SyncStep::Fetch)
    }
}

impl GitView {
    /// Draws the layout of GitHub Desktop: no header (the toolbar of the
    /// section replaces it), the tabs in the left column.
    pub fn use_desktop_layout(&mut self, cx: &mut Context<Self>) {
        self.desktop_layout = true;
        cx.notify();
    }

    /// Adds the Pull requests tab: `list` in the left column, `detail` on
    /// the right.
    pub fn with_pull_requests(&mut self, list: gpui::AnyView, detail: gpui::AnyView, cx: &mut Context<Self>) {
        self.pull_requests = Some((list, detail));
        cx.notify();
    }

    /// Adds the Issues tab, laid out the same way.
    pub fn with_issues(&mut self, list: gpui::AnyView, detail: gpui::AnyView, cx: &mut Context<Self>) {
        self.issues = Some((list, detail));
        cx.notify();
    }

    /// Adds the Actions tab, laid out the same way.
    pub fn with_actions(&mut self, list: gpui::AnyView, detail: gpui::AnyView, cx: &mut Context<Self>) {
        self.actions = Some((list, detail));
        cx.notify();
    }

    /// Shows the discussions in their tab, laid out the same way.
    pub fn with_discussions(&mut self, list: gpui::AnyView, detail: gpui::AnyView, cx: &mut Context<Self>) {
        self.discussions = Some((list, detail));
        cx.notify();
    }

    /// Shows the wiki in its tab, laid out the same way.
    pub fn with_wiki(&mut self, list: gpui::AnyView, detail: gpui::AnyView, cx: &mut Context<Self>) {
        self.wiki = Some((list, detail));
        cx.notify();
    }

    /// Shows the releases in their tab: `list` on the left, `detail`
    /// on the right.
    pub fn with_releases(&mut self, list: gpui::AnyView, detail: gpui::AnyView, cx: &mut Context<Self>) {
        self.releases = Some((list, detail));
        cx.notify();
    }

    /// Adds the Commits tab, laid out the same way.
    pub fn with_commits(&mut self, list: gpui::AnyView, detail: gpui::AnyView, cx: &mut Context<Self>) {
        self.commits = Some((list, detail));
        cx.notify();
    }

    /// Adds the Code tab, laid out the same way.
    pub fn with_code(&mut self, list: gpui::AnyView, detail: gpui::AnyView, cx: &mut Context<Self>) {
        self.code = Some((list, detail));
        cx.notify();
    }

    /// The status read last, if any.
    #[must_use]
    pub fn current_details(&self) -> Option<Rc<Details>> {
        self.details.ready().cloned()
    }

    /// The network operation running (`fetch`, `pull`, `push`), if any.
    #[must_use]
    pub fn running(&self) -> Option<&'static str> {
        self.busy
    }

    /// Runs a step, with the confirmations of the view (publishing, a push
    /// rejected, a pull over local changes).
    pub fn run_step(&mut self, step: SyncStep, window: &mut Window, cx: &mut Context<Self>) {
        match step {
            SyncStep::Publish => self.publish(window, cx),
            SyncStep::Pull => self.pull(false, window, cx),
            SyncStep::Push => self.push(PushOptions::default(), window, cx),
            SyncStep::Fetch => self.fetch(window, cx),
        }
        cx.notify();
    }

    fn desktop_tab(
        &self,
        tab: Tab,
        label: &Msg,
        count: Option<usize>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.tab == tab
            || (tab == Tab::Changes && matches!(self.tab, Tab::Stashes | Tab::Branches | Tab::Tags));
        div()
            .id(("git-desktop-tab", tab as usize))
            .accessible(Role::Tab, t(label, cx))
            .aria_selected(selected)
            .tab_index(0)
            .focus_visible(|s| s.bg(theme.palette.surface_hover))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .px(px(9.0))
            .h(px(36.0))
            .border_b_2()
            .border_color(if selected {
                theme.accent.color.into()
            } else {
                gpui::transparent_black()
            })
            .text_color(if selected {
                theme.palette.text
            } else {
                theme.palette.text_muted
            })
            .when(selected, |d| d.font_weight(FontWeight::SEMIBOLD))
            .hover(|s| s.bg(theme.palette.surface_hover))
            .cursor_pointer()
            .child(t(label, cx))
            .when_some(count.filter(|c| *c > 0), |d, count| {
                d.child(
                    div()
                        .px(px(6.0))
                        .rounded(px(999.0))
                        .bg(theme.palette.surface_hover)
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_muted)
                        .child(count.to_string()),
                )
            })
            .on_click(cx.listener(move |this, _, window, cx| this.show(tab, window, cx)))
            .into_any_element()
    }

    fn desktop_tabs(&self, details: &Details, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("git-desktop-tabs")
            .accessible(Role::TabList, t(&msg!("git-desktop-tabs"), cx))
            .flex()
            .flex_wrap()
            .flex_none()
            .border_b_1()
            .border_color(theme.palette.border)
            .child(self.desktop_tab(
                Tab::Changes,
                &msg!("git-desktop-changes"),
                Some(details.status.entries.len()),
                theme,
                cx,
            ))
            .child(self.desktop_tab(Tab::History, &msg!("git-desktop-history"), None, theme, cx))
            .when(self.code.is_some(), |d| {
                d.child(self.desktop_tab(Tab::Code, &msg!("git-desktop-code"), None, theme, cx))
            })
            .when(self.commits.is_some(), |d| {
                d.child(self.desktop_tab(Tab::Commits, &msg!("git-desktop-commits"), None, theme, cx))
            })
            .when(self.pull_requests.is_some(), |d| {
                d.child(self.desktop_tab(
                    Tab::PullRequests,
                    &msg!("git-desktop-pullRequests"),
                    None,
                    theme,
                    cx,
                ))
            })
            .when(self.issues.is_some(), |d| {
                d.child(self.desktop_tab(Tab::Issues, &msg!("git-desktop-issues"), None, theme, cx))
            })
            .when(self.actions.is_some(), |d| {
                d.child(self.desktop_tab(Tab::Actions, &msg!("git-desktop-actions"), None, theme, cx))
            })
            .when(self.releases.is_some(), |d| {
                d.child(self.desktop_tab(Tab::Releases, &msg!("git-desktop-releases"), None, theme, cx))
            })
            .when(self.discussions.is_some(), |d| {
                d.child(self.desktop_tab(
                    Tab::Discussions,
                    &msg!("git-desktop-discussions"),
                    None,
                    theme,
                    cx,
                ))
            })
            .when(self.wiki.is_some(), |d| {
                d.child(self.desktop_tab(Tab::Wiki, &msg!("git-desktop-wiki"), None, theme, cx))
            })
            .into_any_element()
    }

    /// "Stashed changes", under the files, as in GitHub Desktop.
    fn stashed_changes_row(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let count = self.stash_count();
        if count == 0 {
            return None;
        }
        let selected = self.tab == Tab::Stashes;
        Some(
            div()
                .id("git-desktop-stashes")
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.0))
                .h(px(34.0))
                .px(px(12.0))
                .border_t_1()
                .border_color(theme.palette.border)
                .when(selected, |d| d.bg(theme.palette.surface_hover))
                .hover(|s| s.bg(theme.palette.surface_hover))
                .cursor_pointer()
                .child(
                    Icon::new(IconName::Archive)
                        .size(IconSize::Sm)
                        .color(theme.palette.text_muted),
                )
                .child(div().flex_1().child(t(&msg!("git-desktop-stashed"), cx)))
                .child(
                    div()
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_faint)
                        .child(count.to_string()),
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    let tab = if this.tab == Tab::Stashes {
                        Tab::Changes
                    } else {
                        Tab::Stashes
                    };
                    this.show(tab, window, cx);
                }))
                .into_any_element(),
        )
    }

    /// The whole view in the layout of GitHub Desktop.
    pub(super) fn render_desktop(
        &mut self,
        details: &Rc<Details>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut sidebar: Vec<AnyElement> = vec![self.desktop_tabs(details, theme, cx)];
        let given = match self.tab {
            Tab::PullRequests => self.pull_requests.clone(),
            Tab::Issues => self.issues.clone(),
            Tab::Actions => self.actions.clone(),
            Tab::Releases => self.releases.clone(),
            Tab::Discussions => self.discussions.clone(),
            Tab::Wiki => self.wiki.clone(),
            Tab::Code => self.code.clone(),
            Tab::Commits => self.commits.clone(),
            _ => None,
        };
        let main = if let Some((list, detail)) = given {
            sidebar.push(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .into_any_element(),
            );
            detail.into_any_element()
        } else if self.tab == Tab::History {
            sidebar.extend(self.history_sidebar(details, theme, window, cx));
            self.history_main(theme, cx)
        } else {
            let mut changes = self.changes_sidebar(details, theme, window, cx);
            // The commit form stays at the bottom, the stashes just above.
            let form = changes.pop();
            sidebar.extend(changes);
            sidebar.extend(self.stashed_changes_row(theme, cx));
            sidebar.extend(form);
            match self.tab {
                Tab::Stashes => self.render_stashes(theme, window, cx),
                Tab::Branches => self.render_branches(details, theme, window, cx),
                Tab::Tags => self.render_tags(theme, window, cx),
                _ => self.changes_main(details, theme, cx),
            }
        };
        div()
            .flex()
            .flex_1()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .w(px(SIDEBAR_WIDTH))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .border_r_1()
                    .border_color(theme.palette.border)
                    .children(sidebar),
            )
            .child(div().flex().flex_col().flex_1().min_w_0().min_h_0().child(main))
            .into_any_element()
    }

    /// "No local changes" and what to do next, as in GitHub Desktop.
    pub(super) fn no_local_changes(
        &self,
        details: &Details,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let status = &details.status;
        let (ahead, behind) = status.ahead_behind.map_or((0, 0), |a| (a.ahead, a.behind));
        let suggestion = next_step(details);
        let card = suggestion.map(|s| {
            let count = i64::from(if s == SyncStep::Pull { behind } else { ahead });
            let (title, description, button, icon) = match s {
                SyncStep::Publish => (
                    msg!("git-desktop-publishTitle"),
                    msg!("git-desktop-publishDescription"),
                    msg!("git-desktop-publishButton"),
                    IconName::Upload,
                ),
                SyncStep::Pull => (
                    msg!("git-desktop-pullTitle"),
                    msg!("git-desktop-pullDescription", count = count),
                    msg!("git-desktop-pullButton"),
                    IconName::ArrowDown,
                ),
                SyncStep::Push => (
                    msg!("git-desktop-pushTitle"),
                    msg!("git-desktop-pushDescription", count = count),
                    msg!("git-desktop-pushButton"),
                    IconName::ArrowUp,
                ),
                SyncStep::Fetch => (
                    msg!("git-desktop-fetchTitle"),
                    msg!("git-desktop-fetchDescription"),
                    msg!("git-desktop-fetchButton"),
                    IconName::RefreshCw,
                ),
            };
            div()
                .flex()
                .items_center()
                .gap(px(16.0))
                .w_full()
                .max_w(px(560.0))
                .p(px(16.0))
                .rounded(px(radius::LG))
                .border_1()
                .border_color(theme.palette.border)
                .bg(theme.palette.bg_subtle)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(4.0))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(t(&title, cx)))
                        .child(faint(t(&description, cx), theme)),
                )
                .child(
                    Button::new("git-desktop-suggestion", button)
                        .icon(icon)
                        .variant(if s == SyncStep::Fetch {
                            ButtonVariant::Secondary
                        } else {
                            ButtonVariant::Primary
                        })
                        .loading(self.busy.is_some())
                        .disabled(self.busy.is_some())
                        .on_click(cx.listener(move |this, _, window, cx| this.run_step(s, window, cx))),
                )
        });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(16.0))
            .p(px(32.0))
            .child(
                Icon::new(IconName::FileDiff)
                    .size(IconSize::Lg)
                    .color(theme.palette.text_faint),
            )
            .child(
                div()
                    .text_size(text_px(text::XL.size))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(&msg!("git-desktop-noChanges"), cx)),
            )
            .child(
                div()
                    .max_w(px(560.0))
                    .text_center()
                    .text_color(theme.palette.text_muted)
                    .child(t(&msg!("git-desktop-noChangesDescription"), cx)),
            )
            .children(card)
            .into_any_element()
    }
}
