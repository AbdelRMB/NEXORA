//! The Worktrees part: the folders where branches of the repository are
//! checked out (add, open as a project, remove), and its submodules
//! (download, put back on the expected commit).

use std::path::PathBuf;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_git::{Branch, SubmoduleRef, SubmoduleState, Worktree};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible as _;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::dialog::{self, Confirmation, Dialog, DialogSize};
use nexora_widgets::feedback::{Badge, ErrorState, Spinner, Tone};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::desktop::short;
use super::{GitView, Loaded, notify};
use crate::git::GitService;
use crate::views::github::create::{error_line, folder_field};

/// What the Worktrees part remembers.
pub(super) struct State {
    list: Loaded<Vec<Worktree>>,
    submodules: Loaded<Vec<SubmoduleRef>>,
    loaded_once: bool,
    /// Submodules being downloaded.
    updating: bool,
    pub(super) adding: Option<(Entity<AddDialog>, Subscription)>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            list: Loaded::Loading,
            submodules: Loaded::Loading,
            loaded_once: false,
            updating: false,
            adding: None,
        }
    }
}

impl GitView {
    /// Reads the worktrees and the submodules.
    pub(super) fn load_worktrees(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.worktrees.loaded_once = true;
        self.work(window, cx, GitService::worktrees, |this, trees, _, _| {
            this.worktrees.list = match trees {
                Ok(list) => Loaded::Ready(list),
                Err(e) => Loaded::Failed(e),
            };
        });
        self.work(window, cx, GitService::submodules, |this, submodules, _, _| {
            this.worktrees.submodules = match submodules {
                Ok(list) => Loaded::Ready(list),
                Err(e) => Loaded::Failed(e),
            };
        });
    }

    /// Reads them again once they were shown: another part changed them.
    pub(super) fn refresh_worktrees(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.worktrees.loaded_once {
            self.load_worktrees(window, cx);
        }
    }

    fn ask_worktree(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let main = self
            .worktrees
            .list
            .ready()
            .and_then(|l| l.first())
            .map_or_else(PathBuf::new, |t| t.path.clone());
        let (service, id) = (self.service.clone(), self.id.clone());
        let dialog = cx.new(|cx| AddDialog::new(service, id, &main, window, cx));
        let subscription = cx.subscribe_in(
            &dialog,
            window,
            |this: &mut Self, _, closed: &AddClosed, window, cx| {
                this.worktrees.adding = None;
                if let Some(branch) = &closed.0 {
                    notify(
                        Ok(()),
                        Some(msg!("git-worktrees-added", branch = branch.clone())),
                        cx,
                    );
                    this.load_worktrees(window, cx);
                }
                cx.notify();
            },
        );
        self.worktrees.adding = Some((dialog, subscription));
        cx.notify();
    }

    fn open_worktree(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.work(
            window,
            cx,
            move |s, id| s.open_worktree(id, &path),
            |_, result, window, cx| match result {
                Ok(project) => crate::shell::open_git_of(&project, window, cx),
                Err(e) => notify(Err(e), None, cx),
            },
        );
    }

    fn ask_remove_worktree(&mut self, tree: &Worktree, window: &mut Window, cx: &mut Context<Self>) {
        let path = tree.path.clone();
        let mut spec = Confirmation::new(
            msg!(
                "git-worktrees-removeTitle",
                name = folder_name(&tree.path).to_string()
            ),
            msg!("git-worktrees-removeConfirm"),
        );
        spec.consequences = if tree.missing {
            vec![msg!("git-worktrees-forgetWhat").into()]
        } else {
            vec![
                msg!("git-worktrees-removeWhat").into(),
                match &tree.branch {
                    Some(branch) => msg!("git-worktrees-branchKept", branch = branch.clone()),
                    None => msg!("git-worktrees-commitLost", hash = short(&tree.commit)),
                }
                .into(),
            ]
        };
        self.confirm(spec, window, cx, move |this, _, window, cx| {
            this.act(
                window,
                cx,
                move |s, id| s.remove_worktree(id, &path),
                Some(msg!("git-worktrees-removed")),
            );
        });
    }

    /// Downloads submodules; all of them when `paths` is empty.
    fn update_submodules(&mut self, paths: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.worktrees.updating {
            return;
        }
        self.worktrees.updating = true;
        self.work(
            window,
            cx,
            move |s, id| s.update_submodules(id, paths),
            |this, result, window, cx| {
                this.worktrees.updating = false;
                notify(result, Some(msg!("git-submodules-updated")), cx);
                this.load_worktrees(window, cx);
            },
        );
        cx.notify();
    }

    /// Asks first when one would leave the commit it is on.
    fn ask_update_submodules(&mut self, paths: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let leaves = self.worktrees.submodules.ready().is_some_and(|l| {
            l.iter()
                .any(|s| s.state == SubmoduleState::Moved && (paths.is_empty() || paths.contains(&s.path)))
        });
        if !leaves {
            self.update_submodules(paths, window, cx);
            return;
        }
        let mut spec = Confirmation::new(
            msg!("git-submodules-backTitle"),
            msg!("git-submodules-backConfirm"),
        );
        spec.consequences = vec![msg!("git-submodules-backWhat").into()];
        self.confirm(spec, window, cx, move |this, _, window, cx| {
            this.update_submodules(paths, window, cx);
        });
    }

    fn worktree_row(index: usize, tree: &Worktree, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let id = |part: &str| SharedString::from(format!("git-worktree-{part}-{index}"));
        let name = folder_name(&tree.path).to_string();
        let checked_out = tree.branch.clone().unwrap_or_else(|| short(&tree.commit));
        let (open, remove) = (tree.path.clone(), tree.clone());
        let badges = [
            (tree.current, msg!("git-worktrees-current"), Tone::Info),
            (
                tree.main && !tree.current,
                msg!("git-worktrees-main"),
                Tone::Neutral,
            ),
            (tree.locked, msg!("git-worktrees-locked"), Tone::Neutral),
            (tree.missing, msg!("git-worktrees-missing"), Tone::Warning),
        ];
        let badges: Vec<(Msg, Tone)> = badges
            .into_iter()
            .filter(|(shown, ..)| *shown)
            .map(|(_, label, tone)| (label, tone))
            .collect();
        let mut said = vec![SharedString::from(checked_out.clone())];
        said.extend(badges.iter().map(|(label, _)| t(label, cx)));
        row(id("row"), &said, theme)
            .child(two_lines(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(name_line(checked_out))
                    .children(
                        badges
                            .into_iter()
                            .map(|(label, tone)| Badge::new(label).tone(tone)),
                    ),
                tree.path.to_string_lossy().into_owned(),
                theme,
            ))
            .when(!tree.current && !tree.missing, |d| {
                d.child(
                    Button::new(id("open"), msg!("git-worktrees-open"))
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Secondary)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_worktree(open.clone(), window, cx);
                        })),
                )
            })
            .when(!tree.current && !tree.main && !tree.locked, |d| {
                d.child(
                    IconButton::new(
                        id("remove"),
                        IconName::Trash2,
                        msg!("git-worktrees-remove", name = name),
                    )
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.ask_remove_worktree(&remove, window, cx);
                    })),
                )
            })
            .into_any_element()
    }

    fn submodule_row(
        &self,
        index: usize,
        module: &SubmoduleRef,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = |part: &str| SharedString::from(format!("git-submodule-{part}-{index}"));
        let path = module.path.clone();
        let (label, tone, action) = match module.state {
            SubmoduleState::Missing => (
                msg!("git-submodules-missing"),
                Tone::Warning,
                Some(msg!("git-submodules-download")),
            ),
            SubmoduleState::UpToDate => (msg!("git-submodules-upToDate"), Tone::Neutral, None),
            SubmoduleState::Moved => (
                msg!("git-submodules-moved"),
                Tone::Warning,
                Some(msg!("git-submodules-back")),
            ),
        };
        let line = if module.url.is_empty() {
            short(&module.commit)
        } else {
            format!("{} \u{b7} {}", short(&module.commit), module.url)
        };
        let said = [SharedString::from(module.path.clone()), t(&label, cx)];
        row(id("row"), &said, theme)
            .child(two_lines(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(name_line(module.path.clone()))
                    .child(Badge::new(label).tone(tone)),
                line,
                theme,
            ))
            .when_some(action, |d, action| {
                d.child(
                    Button::new(id("update"), action)
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Secondary)
                        .disabled(self.worktrees.updating)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.ask_update_submodules(vec![path.clone()], window, cx);
                        })),
                )
            })
            .into_any_element()
    }

    fn submodules_section(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rows: Vec<AnyElement> = match &self.worktrees.submodules {
            // Most repositories have none: nothing is said about them.
            Loaded::Loading => return None,
            Loaded::Ready(list) if list.is_empty() => return None,
            Loaded::Ready(list) => list
                .iter()
                .enumerate()
                .map(|(i, m)| self.submodule_row(i, m, theme, cx))
                .collect(),
            Loaded::Failed(e) => vec![
                ErrorState::new("git-submodules-error", e)
                    .on_retry(cx.listener(|this, _, window, cx| this.load_worktrees(window, cx)))
                    .into_any_element(),
            ],
        };
        let late = self
            .worktrees
            .submodules
            .ready()
            .is_some_and(|l| l.iter().any(|m| m.state != SubmoduleState::UpToDate));
        let all = Button::new("git-submodules-all", msg!("git-submodules-all"))
            .icon(IconName::Download)
            .size(ButtonSize::Sm)
            .variant(ButtonVariant::Secondary)
            .disabled(!late)
            .loading(self.worktrees.updating)
            .on_click(cx.listener(|this, _, window, cx| {
                this.ask_update_submodules(Vec::new(), window, cx);
            }));
        Some(
            div()
                .flex()
                .flex_col()
                .child(section(
                    &msg!("git-submodules-title"),
                    &msg!("git-submodules-description"),
                    all,
                    theme,
                    cx,
                ))
                .children(rows)
                .into_any_element(),
        )
    }

    pub(super) fn render_worktrees(&mut self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let trees: Vec<AnyElement> = match &self.worktrees.list {
            Loaded::Loading => vec![div().p(px(16.0)).child(Spinner::new()).into_any_element()],
            Loaded::Failed(e) => vec![
                ErrorState::new("git-worktrees-error", e)
                    .on_retry(cx.listener(|this, _, window, cx| this.load_worktrees(window, cx)))
                    .into_any_element(),
            ],
            Loaded::Ready(list) => list
                .iter()
                .enumerate()
                .map(|(i, tree)| Self::worktree_row(i, tree, theme, cx))
                .collect(),
        };
        let unborn = self.details.ready().is_none_or(|d| d.status.head.unborn);
        let add = Button::new("git-worktrees-new", msg!("git-worktrees-new"))
            .icon(IconName::Plus)
            .size(ButtonSize::Sm)
            .variant(ButtonVariant::Primary)
            .disabled(unborn || self.worktrees.list.ready().is_none())
            .on_click(cx.listener(|this, _, window, cx| this.ask_worktree(window, cx)));
        div()
            .id("git-worktrees")
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .overflow_y_scroll()
            .child(section(
                &msg!("git-worktrees-title"),
                &msg!("git-worktrees-description"),
                add,
                theme,
                cx,
            ))
            .children(trees)
            .children(self.submodules_section(theme, cx))
            .scrollbar()
            .into_any_element()
    }
}

/// The last part of a path.
fn folder_name(path: &std::path::Path) -> SharedString {
    path.file_name()
        .map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy())
        .into_owned()
        .into()
}

fn section(
    title: &Msg,
    description: &Msg,
    action: Button,
    theme: &Theme,
    cx: &mut Context<GitView>,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .p(px(12.0))
        .border_b_1()
        .border_color(theme.palette.border)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(text_px(text::SM.size))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t(title, cx)),
                )
                .child(
                    div()
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_muted)
                        .child(t(description, cx)),
                ),
        )
        .child(action)
}

/// A row; screen readers say `said`: its name, then its states.
fn row(id: SharedString, said: &[SharedString], theme: &Theme) -> gpui::Stateful<gpui::Div> {
    let hover = theme.palette.surface_hover;
    div()
        .id(id)
        .accessible(Role::ListItem, said.join(", "))
        .flex_none()
        .min_h(px(48.0))
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .border_b_1()
        .border_color(theme.palette.border)
        .hover(move |s| s.bg(hover))
}

fn name_line(name: String) -> gpui::Div {
    div()
        .min_w_0()
        .truncate()
        .text_size(text_px(text::SM.size))
        .font_weight(FontWeight::MEDIUM)
        .child(name)
}

fn two_lines(first: gpui::Div, second: String, theme: &Theme) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(2.0))
        .child(first.min_w_0())
        .child(
            div()
                .truncate()
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_muted)
                .child(second),
        )
}

/// The form was closed; with the branch checked out in the new folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct AddClosed(Option<String>);

/// The form that checks a branch out in a new folder. It opens itself when
/// created.
pub(super) struct AddDialog {
    service: GitService,
    project: String,
    /// The name of the main folder: the new one starts with it.
    prefix: String,
    known: Vec<Branch>,
    branch_field: Entity<TextField>,
    branch: String,
    name_field: Entity<TextField>,
    name: String,
    /// The user wrote the folder name: it no longer follows the branch.
    named: bool,
    parent: String,
    busy: bool,
    error: Option<AppError>,
    cancel: FocusHandle,
    confirm: FocusHandle,
    closed: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<AddClosed> for AddDialog {}

/// The folder proposed for a branch: `app` and `fix/one` give `app-fix-one`.
fn proposed(prefix: &str, branch: &str) -> String {
    if branch.is_empty() {
        return String::new();
    }
    let name: String = branch
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    format!("{prefix}-{}", name.trim_end_matches(['.', ' ']))
}

/// Whether `branch` exists here, or on a remote under the same name.
fn exists(known: &[Branch], branch: &str) -> bool {
    known.iter().any(|b| {
        if b.remote {
            b.name.split_once('/').is_some_and(|(_, name)| name == branch)
        } else {
            b.name == branch
        }
    })
}

impl AddDialog {
    fn new(
        service: GitService,
        project: String,
        main: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let branch_field =
            cx.new(|cx| TextField::new(msg!("git-worktrees-branch"), Text::data(""), window, cx));
        let name_field =
            cx.new(|cx| TextField::new(msg!("git-worktrees-folder"), Text::data(""), window, cx));
        let subscriptions = vec![
            cx.subscribe_in(
                &branch_field,
                window,
                |this: &mut Self, _, e: &Changed, window, cx| {
                    this.branch = e.0.trim().to_string();
                    this.error = None;
                    if !this.named {
                        this.name = proposed(&this.prefix, &this.branch);
                        let name = this.name.clone();
                        this.name_field.update(cx, |f, cx| f.load_text(&name, window, cx));
                    }
                    cx.notify();
                },
            ),
            cx.subscribe(&name_field, |this: &mut Self, _, e: &Changed, cx| {
                this.named = this.named || e.0 != this.name;
                this.name.clone_from(&e.0);
                cx.notify();
            }),
        ];
        let (cancel, confirm) = (cx.focus_handle(), cx.focus_handle());
        let first = branch_field.focus_handle(cx);
        dialog::open(vec![first.clone(), cancel.clone(), confirm.clone()], window, cx);
        window.focus(&first, cx);
        let (s, id) = (service.clone(), project.clone());
        let task = cx.background_spawn(async move { s.branches(&id) });
        cx.spawn(async move |this, cx| {
            let known = task.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                this.known = known;
                cx.notify();
            });
        })
        .detach();
        Self {
            service,
            project,
            prefix: folder_name(main).to_string(),
            known: Vec::new(),
            branch_field,
            branch: String::new(),
            name_field,
            name: String::new(),
            named: false,
            parent: main
                .parent()
                .map_or_else(String::new, |p| p.to_string_lossy().into_owned()),
            busy: false,
            error: None,
            cancel,
            confirm,
            closed: false,
            _subscriptions: subscriptions,
        }
    }

    fn close(&mut self, branch: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed || (self.busy && branch.is_none()) {
            return;
        }
        self.closed = true;
        dialog::close(window, cx);
        cx.emit(AddClosed(branch));
    }

    fn valid(&self) -> bool {
        nexora_git::validate_ref(&self.branch).is_ok()
    }

    fn ready(&self) -> bool {
        self.valid() && !self.name.trim().is_empty() && !self.parent.is_empty()
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || !self.ready() {
            return;
        }
        self.busy = true;
        self.error = None;
        let (service, id) = (self.service.clone(), self.project.clone());
        let (parent, name) = (self.parent.clone(), self.name.trim().to_string());
        let (branch, create) = (self.branch.clone(), !exists(&self.known, &self.branch));
        let task = cx.background_spawn(async move {
            service
                .add_worktree(&id, parent, name, branch.clone(), create)
                .map(|()| branch)
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(branch) => this.close(Some(branch), window, cx),
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for AddDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hint = if self.branch.is_empty() {
            msg!("git-worktrees-branchHint")
        } else if exists(&self.known, &self.branch) {
            msg!("git-worktrees-branchExists")
        } else {
            msg!("git-worktrees-branchNew")
        };
        let invalid = !self.branch.is_empty() && !self.valid();
        let body = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                Field::new(msg!("git-worktrees-branch"), self.branch_field.clone())
                    .description(hint)
                    .error(invalid.then(|| msg!("git-init-branchInvalid").into())),
            )
            .child(folder_field(&self.parent, cx, |this: &mut Self, path, _| {
                this.parent = path;
            }))
            .child(Field::new(msg!("git-worktrees-folder"), self.name_field.clone()))
            .children(error_line("git-worktrees-add-error", self.error.as_ref(), cx));
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("git-worktrees-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.busy)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(|this, _, window, cx| this.close(None, window, cx))),
            )
            .child(
                Button::new("git-worktrees-add", msg!("git-worktrees-add"))
                    .variant(ButtonVariant::Primary)
                    .disabled(!self.ready())
                    .loading(self.busy)
                    .track_focus(&self.confirm)
                    .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
            );
        let this = cx.entity().downgrade();
        Dialog::new(msg!("git-worktrees-new"))
            .size(DialogSize::Md)
            .body(body)
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.close(None, window, cx));
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_follows_the_branch() {
        assert_eq!(proposed("app", "fix/one"), "app-fix-one");
        assert_eq!(proposed("app", "what?"), "app-what-");
        assert_eq!(proposed("app", ""), "");
    }

    #[test]
    fn a_branch_of_a_remote_is_known_too() {
        let branch = |name: &str, remote| Branch {
            name: name.into(),
            remote,
            ..Branch::default()
        };
        let known = [branch("main", false), branch("origin/fix/one", true)];
        assert!(exists(&known, "main") && exists(&known, "fix/one"));
        assert!(!exists(&known, "origin/fix/one") && !exists(&known, "new"));
    }
}
