//! The Branches part: local and remote branches, switching (leaving the
//! local changes on the branch, or bringing them along), creating,
//! renaming and deleting, here or on the remote.

use std::rc::Rc;

use gpui::{
    AnyElement, AppContext, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
    uniform_list,
};
use nexora_core::ErrorCode;
use nexora_git::Branch;
use nexora_i18n::{Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::dialog::Confirmation;
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tone};
use nexora_widgets::input::SearchInput;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::picker::{BranchPicker, Pick, Picked};
use super::{GitView, Loaded, faint, notify};
use crate::git::{Details, GitService};
use crate::views::projects::name_dialog::{NameDialog, NameSpec, Named};

/// Longest branch name typed, in characters.
pub(super) const MAX_NAME: usize = 200;

/// Whether git accepts `name` as a branch name.
fn valid_branch_name(name: &str) -> bool {
    nexora_git::validate_ref(name).is_ok()
}
/// Branches in the "recent" group.
const RECENT: usize = 5;
/// Height of a branch row.
const ROW: f32 = 40.0;

/// A line of the branch list.
enum Line {
    /// The title of a group (local, remote).
    Title(Text),
    /// A branch.
    /// A branch; `true` in the "recent" group, which repeats local ones.
    Branch(Branch, bool),
}

/// What the Branches part remembers.
pub(super) struct State {
    search: Entity<SearchInput>,
    text: String,
    pub(super) list: Loaded<Vec<Branch>>,
    pub(super) naming: Option<Entity<NameDialog>>,
}

impl State {
    pub(super) fn new(
        window: &mut Window,
        cx: &mut Context<GitView>,
        subscriptions: &mut Vec<Subscription>,
    ) -> Self {
        let search = cx.new(|cx| {
            SearchInput::new(
                msg!("git-branches-search"),
                msg!("git-branches-search"),
                window,
                cx,
            )
        });
        subscriptions.push(cx.subscribe(&search, |this: &mut GitView, _, e: &Changed, cx| {
            this.branches.text = e.0.trim().to_lowercase();
            cx.notify();
        }));
        Self {
            search,
            text: String::new(),
            list: Loaded::Loading,
            naming: None,
        }
    }
}

/// `origin/feature` → `feature`.
fn local_name(remote_branch: &str) -> &str {
    remote_branch.split_once('/').map_or(remote_branch, |(_, b)| b)
}

impl GitView {
    /// Puts the focus in the search field of the branches.
    pub(super) fn branches_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus: FocusHandle = self.branches.search.focus_handle(cx);
        window.focus(&focus, cx);
    }

    /// Types `name` in the search field.
    pub(super) fn search_branch(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.branches.text = name.to_lowercase();
        let input = self.branches.search.read(cx).input().clone();
        input.update(cx, |i, cx| i.set_text(name, window, cx));
    }

    pub(super) fn load_branches(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.work(window, cx, GitService::branches, |this, result, _, _| {
            this.branches.list = match result {
                Ok(list) => Loaded::Ready(list),
                Err(e) => Loaded::Failed(e),
            };
        });
    }

    /// Switches to a branch; with local changes, asks whether they stay on
    /// the current branch (stashed) or come along.
    fn ask_switch(&mut self, branch: &Branch, window: &mut Window, cx: &mut Context<Self>) {
        let Some(details) = self.details.ready().cloned() else {
            return;
        };
        let target = branch.name.clone();
        let remote = branch.remote;
        let shown = if remote {
            local_name(&target).to_string()
        } else {
            target.clone()
        };
        if details.status.is_clean() {
            self.switch(target, shown, remote, false, window, cx);
            return;
        }
        let current = details.status.head.branch.clone();
        let mut spec = Confirmation::new(msg!("git-branches-changesTitle"), msg!("git-branches-checkout"));
        spec.danger = false;
        spec.description = Some(msg!("git-branches-changesDescription", branch = current.clone()).into());
        spec.consequences = vec![msg!("git-branches-changesHelp").into()];
        spec.option = Some((msg!("git-branches-leave", branch = current).into(), true));
        self.confirm(spec, window, cx, move |this, leave, window, cx| {
            this.switch(target, shown, remote, leave, window, cx);
        });
    }

    fn switch(
        &mut self,
        target: String,
        shown: String,
        remote: bool,
        leave: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = target.clone();
        self.work(
            window,
            cx,
            move |s, id| s.switch(id, &name, remote, leave),
            move |this, result, window, cx| match result {
                Err(e) if e.code() == ErrorCode::GitDirty && !leave => {
                    let mut spec = Confirmation::new(
                        msg!("git-branches-dirtyTitle"),
                        msg!("git-branches-stashAndSwitch"),
                    );
                    spec.danger = false;
                    spec.description = Some(msg!("git-branches-dirtyDescription").into());
                    this.confirm(spec, window, cx, move |this, _, window, cx| {
                        this.switch(target, shown, remote, true, window, cx);
                    });
                }
                other => {
                    notify(other, Some(msg!("git-branches-switched", branch = shown)), cx);
                    this.load_branches(window, cx);
                }
            },
        );
    }

    fn ask_name(
        &mut self,
        spec: NameSpec,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, String, bool, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.ask_name_note(spec, window, cx, move |this, name, _, option, window, cx| {
            then(this, name, option, window, cx);
        });
    }

    /// Asks for a name and, when the spec has one, a note.
    pub(super) fn ask_name_note(
        &mut self,
        spec: NameSpec,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, String, String, bool, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let dialog = cx.new(|cx| NameDialog::new(spec, window, cx));
        let mut then = Some(then);
        self.subscriptions.push(cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, _, named: &Named, window, cx| {
                this.branches.naming = None;
                if let (Some(name), Some(then)) = (named.0.clone(), then.take()) {
                    then(this, name, named.1.clone(), named.2, window, cx);
                }
                cx.notify();
            },
        ));
        self.branches.naming = Some(dialog);
        cx.notify();
    }

    /// Opens the branch picker (Ctrl+Shift+B): a branch chosen is switched
    /// to, a name typed becomes a new branch.
    pub fn open_branch_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_branch_picker_at(None, window, cx);
    }

    /// Opens the branch picker, as a drop-down at `anchor` (window
    /// coordinates) when given, else centred.
    pub fn open_branch_picker_at(
        &mut self,
        anchor: Option<gpui::Point<gpui::Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.picker.is_some() {
            return;
        }
        let (service, id) = (self.service.clone(), self.id.clone());
        let picker = cx.new(|cx| {
            let picker = BranchPicker::new(service, id, window, cx);
            match anchor {
                Some(at) => picker.anchored_at(at),
                None => picker,
            }
        });
        let done = cx.subscribe_in(
            &picker,
            window,
            |this: &mut Self, _, picked: &Picked, window, cx| {
                this.picker = None;
                match picked.0.clone() {
                    Some(Pick::Switch(branch)) if !branch.current => this.ask_switch(&branch, window, cx),
                    Some(Pick::Create(name)) => this.ask_new_branch_named(&name, "", window, cx),
                    _ => {}
                }
                cx.notify();
            },
        );
        self.picker = Some((picker, done));
        cx.notify();
    }

    pub(super) fn ask_new_branch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_new_branch_named("", "", window, cx);
    }

    /// Asks for the name of a new branch (filled with `name`), created at
    /// `start` (empty: `HEAD`) and checked out unless unticked.
    pub(super) fn ask_new_branch_named(
        &mut self,
        name: &str,
        start: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let spec = NameSpec {
            title: msg!("git-branches-newTitle"),
            description: Some(if start.is_empty() {
                msg!("git-branches-fromHead")
            } else {
                msg!("git-branches-fromBranch", branch = start.to_string())
            }),
            label: msg!("git-branches-name"),
            confirm: msg!("git-branches-create"),
            max: MAX_NAME,
            note: None,
            option: Some((msg!("git-branches-switchToIt"), true)),
            check: Some((valid_branch_name, msg!("git-branches-invalidName"))),
        };
        let from = start.to_string();
        self.ask_name(spec, window, cx, move |this, name, checkout, window, cx| {
            let name = name.replace(' ', "-");
            let created = name.clone();
            this.work(
                window,
                cx,
                move |s, id| s.create_branch(id, &name, &from, checkout),
                move |this, result, window, cx| {
                    notify(result, Some(msg!("git-branches-created", branch = created)), cx);
                    this.load_branches(window, cx);
                },
            );
        });
        if let Some(dialog) = self.branches.naming.clone().filter(|_| !name.is_empty()) {
            dialog.update(cx, |d, cx| d.set_value(name, window, cx));
        }
    }

    /// Asks for the new name of a branch; the current branch, when it is
    /// published, can be published again under that name.
    pub(super) fn ask_rename(
        &mut self,
        branch: &str,
        published: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let spec = NameSpec {
            title: msg!("git-branches-renameTitle", branch = branch.to_string()),
            description: None,
            label: msg!("git-branches-newName"),
            confirm: msg!("git-branches-rename"),
            max: MAX_NAME,
            note: None,
            option: published.then(|| (msg!("git-branches-publishRenamed"), false)),
            check: Some((valid_branch_name, msg!("git-branches-invalidName"))),
        };
        let from = branch.to_string();
        self.ask_name(spec, window, cx, move |this, to, publish, window, cx| {
            let to = to.replace(' ', "-");
            let renamed = to.clone();
            this.work(
                window,
                cx,
                move |s, id| {
                    s.rename_branch(id, &from, &to)?;
                    if publish {
                        s.push(
                            id,
                            nexora_git::PushOptions {
                                set_upstream: true,
                                remote: String::new(),
                                force_with_lease: false,
                                tags: false,
                            },
                        )?;
                    }
                    Ok(())
                },
                move |this, result, window, cx| {
                    notify(result, Some(msg!("git-branches-renamed", branch = renamed)), cx);
                    this.load_branches(window, cx);
                },
            );
        });
        if let Some(dialog) = self.branches.naming.clone() {
            dialog.update(cx, |d, cx| d.set_value(branch, window, cx));
        }
    }

    /// Deletes a local branch after a confirmation; a branch whose commits
    /// exist nowhere else asks a second time.
    fn ask_delete(&mut self, branch: &str, window: &mut Window, cx: &mut Context<Self>) {
        let name = branch.to_string();
        let mut spec = Confirmation::new(
            msg!("git-branches-unmergedTitle", branch = name.clone()),
            msg!("git-branches-deleteAction"),
        );
        spec.consequences = vec![msg!("git-branches-deleted", branch = name.clone()).into()];
        self.confirm(spec, window, cx, move |this, _, window, cx| {
            this.delete_branch(name, false, window, cx);
        });
    }

    pub(super) fn delete_branch(
        &mut self,
        name: String,
        force: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let branch = name.clone();
        self.work(
            window,
            cx,
            move |s, id| s.delete_branch(id, &branch, force),
            move |this, result, window, cx| match result {
                Err(e) if e.code() == ErrorCode::GitBranchNotMerged && !force => {
                    let count = e
                        .params()
                        .get("count")
                        .and_then(|c| c.parse::<i64>().ok())
                        .unwrap_or(1);
                    let mut spec = Confirmation::new(
                        msg!("git-branches-unmergedTitle", branch = name.clone()),
                        msg!("git-branches-deleteAnyway"),
                    );
                    spec.consequences = vec![msg!("git-branches-unmergedLost", count = count).into()];
                    spec.confirmation_text = Some(name.clone().into());
                    this.confirm(spec, window, cx, move |this, _, window, cx| {
                        this.delete_branch(name, true, window, cx);
                    });
                }
                other => {
                    notify(other, Some(msg!("git-branches-deleted", branch = name)), cx);
                    this.load_branches(window, cx);
                }
            },
        );
    }

    fn ask_delete_remote(&mut self, branch: &str, window: &mut Window, cx: &mut Context<Self>) {
        let name = branch.to_string();
        let mut spec = Confirmation::new(
            msg!("git-branches-remoteDeleteTitle", branch = name.clone()),
            msg!("git-branches-deleteOnRemote"),
        );
        spec.consequences = vec![msg!("git-branches-remoteDeleteEveryone").into()];
        spec.confirmation_text = Some(local_name(&name).to_string().into());
        self.confirm(spec, window, cx, move |this, _, window, cx| {
            let branch = name.clone();
            this.work(
                window,
                cx,
                move |s, id| s.delete_remote_branch(id, &branch),
                move |this, result, window, cx| {
                    notify(result, Some(msg!("git-branches-deleted", branch = name)), cx);
                    this.load_branches(window, cx);
                },
            );
        });
    }

    #[allow(clippy::too_many_lines, reason = "the cells and actions of a row")]
    fn branch_row(branch: &Branch, recent: bool, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let group = if recent {
            "recent"
        } else if branch.remote {
            "r"
        } else {
            "l"
        };
        let key = format!("{group}-{}", branch.name);
        let id = |part: &str| SharedString::from(format!("git-branch-{part}-{key}"));
        let ahead_behind = branch.ahead_behind.map(|a| {
            t(
                &msg!(
                    "git-branches-aheadBehind",
                    ahead = i64::from(a.ahead),
                    behind = i64::from(a.behind)
                ),
                cx,
            )
        });
        let (switched, renamed, deleted) = (branch.clone(), branch.name.clone(), branch.name.clone());
        let menu_branch = branch.name.clone();
        // Publishing again under the new name is offered for the current
        // branch when it has an upstream.
        let published = branch.current && !branch.upstream.is_empty();
        let remote = branch.remote;
        div()
            .id(id("row"))
            .h(px(ROW))
            .w_full()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .hover(|s| s.bg(theme.palette.surface_hover))
            .child(nexora_widgets::Icon::new(IconName::GitBranch))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .text_size(text_px(text::XS.size))
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(if branch.current {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .child(branch.name.clone()),
                            )
                            .when(branch.current, |d| {
                                d.child(Badge::new(msg!("git-branches-current")).tone(Tone::Success))
                            })
                            .when(branch.upstream_gone, |d| {
                                d.child(Badge::new(msg!("git-branches-gone")).tone(Tone::Warning))
                            })
                            .when_some(ahead_behind, |d, text| d.child(faint(text, theme))),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .text_size(text_px(text::XS2.size))
                            .text_color(theme.palette.text_faint)
                            .child(div().min_w_0().truncate().child(branch.subject.clone()))
                            .when(branch.date > 0, |d| {
                                d.child(RelativeTime::new(id("date"), branch.date.saturating_mul(1000)))
                            }),
                    ),
            )
            .when(!branch.current, |d| {
                d.child(
                    Button::new(id("checkout"), msg!("git-branches-checkout"))
                        .size(ButtonSize::Xs)
                        .variant(ButtonVariant::Secondary)
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.ask_switch(&switched, window, cx)),
                        ),
                )
            })
            .when(!branch.current, |d| {
                d.child(
                    IconButton::new(
                        id("actions"),
                        IconName::MoreHorizontal,
                        msg!("git-branches-actions", branch = branch.name.clone()),
                    )
                    // The menu opens where the tooltip would show: its name stays for screen readers.
                    .no_tooltip()
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_branch_menu(&menu_branch, window, cx);
                    })),
                )
            })
            .when(!remote, |d| {
                d.child(
                    IconButton::new(id("rename"), IconName::Pencil, msg!("git-branches-renameAction"))
                        .size(ButtonSize::Xs)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.ask_rename(&renamed, published, window, cx);
                        })),
                )
            })
            .when(!branch.current, |d| {
                d.child(
                    IconButton::new(
                        id("delete"),
                        IconName::Trash2,
                        if remote {
                            msg!("git-branches-deleteRemoteAction")
                        } else {
                            msg!("git-branches-deleteAction")
                        },
                    )
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if remote {
                            this.ask_delete_remote(&deleted, window, cx);
                        } else {
                            this.ask_delete(&deleted, window, cx);
                        }
                    })),
                )
            })
            .into_any_element()
    }

    fn group_title(title: &Text, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        div()
            .h(px(ROW))
            .flex()
            .items_end()
            .px(px(12.0))
            .pb(px(6.0))
            .text_size(text_px(text::XS.size))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.palette.text_muted)
            .child(nexora_ui::i18n::text(title, cx))
            .into_any_element()
    }

    pub(super) fn render_branches(
        &mut self,
        details: &Rc<Details>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let _ = (details, theme, window);
        let body: AnyElement = match &self.branches.list {
            Loaded::Loading => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loaded::Failed(e) => ErrorState::new("git-branches-error", e)
                .on_retry(cx.listener(|this, _, window, cx| this.load_branches(window, cx)))
                .into_any_element(),
            Loaded::Ready(list) => {
                let text = self.branches.text.clone();
                let shown: Vec<&Branch> = list
                    .iter()
                    .filter(|b| text.is_empty() || b.name.to_lowercase().contains(&text))
                    .collect();
                if shown.is_empty() {
                    div()
                        .p(px(16.0))
                        .child(EmptyState::new(IconName::GitBranch, msg!("git-branches-none")))
                        .into_any_element()
                } else {
                    let mut rows: Vec<Line> = Vec::new();
                    if text.is_empty() {
                        let mut recent: Vec<&Branch> = shown.iter().copied().filter(|b| !b.remote).collect();
                        recent.sort_by_key(|b| std::cmp::Reverse(b.date));
                        recent.truncate(RECENT);
                        if recent.len() > 1 {
                            rows.push(Line::Title(msg!("git-branches-recent").into()));
                            rows.extend(recent.into_iter().map(|b| Line::Branch(b.clone(), true)));
                        }
                    }
                    for (remote, title) in [
                        (false, msg!("git-branches-local")),
                        (true, msg!("git-branches-remote")),
                    ] {
                        let group: Vec<&&Branch> = shown.iter().filter(|b| b.remote == remote).collect();
                        if group.is_empty() {
                            continue;
                        }
                        rows.push(Line::Title(title.into()));
                        rows.extend(group.into_iter().map(|b| Line::Branch((*b).clone(), false)));
                    }
                    let count = rows.len();
                    let rows = Rc::new(rows);
                    // Built on every call: the list calls again to measure a row.
                    uniform_list(
                        "git-branches-list",
                        count,
                        cx.processor(move |_, range: std::ops::Range<usize>, _, cx| {
                            let theme = cx.global::<Theme>().clone();
                            range
                                .map(|i| match &rows[i] {
                                    Line::Title(title) => Self::group_title(title, &theme, cx),
                                    Line::Branch(branch, recent) => {
                                        Self::branch_row(branch, *recent, &theme, cx)
                                    }
                                })
                                .collect::<Vec<_>>()
                        }),
                    )
                    .flex_1()
                    .min_h_0()
                    .scrollbar()
                    .into_any_element()
                }
            }
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .p(px(8.0))
                    .child(div().w(px(320.0)).child(self.branches.search.clone()))
                    .child(div().flex_1())
                    .child(
                        Button::new("git-branch-new", msg!("git-branches-new"))
                            .icon(IconName::GitBranchPlus)
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|this, _, window, cx| this.ask_new_branch(window, cx))),
                    ),
            )
            .child(div().flex().flex_col().flex_1().min_h_0().child(body))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_local_name_of_a_remote_branch() {
        assert_eq!(super::local_name("origin/feature/x"), "feature/x");
        assert_eq!(super::local_name("main"), "main");
    }
}
