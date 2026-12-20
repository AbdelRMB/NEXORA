//! The repository list of the toolbar, as in GitHub Desktop: a drop-down
//! under "Current repository", with a filter, the repositories grouped by
//! owner, the current one ticked.

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, Focusable, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Pixels, Point, Render, Role, ScrollHandle,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_i18n::msg;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, TextInput};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::IconName;
use nexora_widgets::dialog;
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::scroll::Scrollable as _;

use crate::commands::rank;
use crate::github::Repo;

/// The list closed, with the project chosen when one was.
#[derive(Clone, Debug)]
pub struct RepoPicked(pub Option<String>);

/// A line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Line {
    /// The name of an owner, above its repositories.
    Owner(String),
    /// A repository (index into the list).
    Repo(usize),
}

/// The drop-down.
pub struct RepoPicker {
    input: Entity<TextInput>,
    repos: Vec<Repo>,
    current: Option<String>,
    lines: Vec<Line>,
    /// Position of the active repository among the repository lines.
    active: usize,
    anchor: Point<Pixels>,
    scroll: ScrollHandle,
    answered: bool,
    _changed: Subscription,
}

impl std::fmt::Debug for RepoPicker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RepoPicker")
            .field("repos", &self.repos.len())
            .finish_non_exhaustive()
    }
}

impl EventEmitter<RepoPicked> for RepoPicker {}

/// The name shown for a repository: `name` on GitHub, else the project.
fn repo_name(r: &Repo) -> String {
    if r.name.is_empty() {
        r.title.clone()
    } else {
        r.name.clone()
    }
}

/// The lines for `repos` filtered by `query`: grouped by owner (owners in
/// alphabetical order, case ignored), best matches first inside a group
/// when searching, by name otherwise.
fn lines_for(repos: &[Repo], query: &str) -> Vec<Line> {
    let texts: Vec<String> = repos
        .iter()
        .map(|r| format!("{} {} {}", repo_name(r), r.owner, r.title))
        .collect();
    let mut found = rank(&texts, query);
    if query.trim().is_empty() {
        found.sort_by_key(|&i| repo_name(&repos[i]).to_lowercase());
    }
    let mut owners: Vec<String> = found.iter().map(|&i| repos[i].owner.clone()).collect();
    owners.sort_by_key(|o| o.to_lowercase());
    owners.dedup();
    let mut lines = Vec::new();
    for owner in owners {
        lines.push(Line::Owner(owner.clone()));
        lines.extend(
            found
                .iter()
                .filter(|&&i| repos[i].owner == owner)
                .map(|&i| Line::Repo(i)),
        );
    }
    lines
}

impl RepoPicker {
    /// Opens the list at `anchor` (window coordinates), the focus in its
    /// filter.
    pub fn new(
        repos: Vec<Repo>,
        current: Option<String>,
        anchor: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            TextInput::new(
                msg!("github-toolbar-repoFilterLabel"),
                msg!("github-toolbar-repoFilter"),
                cx,
            )
        });
        let changed = cx.subscribe(&input, |this: &mut Self, _, _: &Changed, cx| this.refilter(cx));
        dialog::open(vec![input.focus_handle(cx)], window, cx);
        let mut this = Self {
            input,
            repos,
            current,
            lines: Vec::new(),
            active: 0,
            anchor,
            scroll: ScrollHandle::new(),
            answered: false,
            _changed: changed,
        };
        this.refilter(cx);
        this
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        let query = self.input.read(cx).text().trim().to_string();
        self.lines = lines_for(&self.repos, &query);
        self.active = if query.is_empty() {
            self.repo_lines()
                .iter()
                .position(|&i| Some(&self.repos[i].project_id) == self.current.as_ref())
                .unwrap_or(0)
        } else {
            0
        };
        cx.notify();
    }

    /// The repositories shown, in order.
    fn repo_lines(&self) -> Vec<usize> {
        self.lines
            .iter()
            .filter_map(|l| match l {
                Line::Repo(i) => Some(*i),
                Line::Owner(_) => None,
            })
            .collect()
    }

    fn answer(&mut self, project: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.answered {
            return;
        }
        self.answered = true;
        dialog::close(window, cx);
        cx.emit(RepoPicked(project));
    }

    fn choose(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.repos.get(index).map(|r| r.project_id.clone());
        if project.is_some() {
            self.answer(project, window, cx);
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.repo_lines();
        let count = shown.len();
        match event.keystroke.key.as_str() {
            "down" if count > 0 => self.active = (self.active + 1) % count,
            "up" if count > 0 => self.active = (self.active + count - 1) % count,
            "enter" => {
                cx.stop_propagation();
                if let Some(&index) = shown.get(self.active) {
                    self.choose(index, window, cx);
                }
                return;
            }
            "escape" => {
                cx.stop_propagation();
                self.answer(None, window, cx);
                return;
            }
            _ => return,
        }
        cx.stop_propagation();
        if let Some(line) = shown
            .get(self.active)
            .and_then(|i| self.lines.iter().position(|l| *l == Line::Repo(*i)))
        {
            self.scroll.scroll_to_item(line);
        }
        cx.notify();
    }

    fn repo_row(&self, index: usize, active: bool, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let repo = &self.repos[index];
        let current = Some(&repo.project_id) == self.current.as_ref();
        let name = repo_name(repo);
        // Several clones of one repository: the folder tells them apart.
        let twin = self
            .repos
            .iter()
            .filter(|r| r.owner == repo.owner && repo_name(r) == name)
            .count()
            > 1;
        let icon = if repo.fork {
            IconName::GitFork
        } else if repo.visibility == "private" || repo.visibility == "internal" {
            IconName::Lock
        } else {
            IconName::FolderGit2
        };
        div()
            .id(("repo-picker-row", index))
            .accessible(Role::ListBoxOption, name.clone())
            .aria_selected(active)
            .when(active, StatefulInteractiveElement::aria_active_descendant)
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(30.0))
            .px(px(8.0))
            .rounded(px(radius::SM))
            .when(active, |d| d.bg(theme.palette.surface_hover))
            .hover(|s| s.bg(theme.palette.surface_hover))
            .child(div().w(px(14.0)).when(current, |d| {
                d.child(
                    Icon::new(IconName::Check)
                        .size(IconSize::Sm)
                        .color(theme.accent.color),
                )
            }))
            .child(Icon::new(icon).size(IconSize::Sm).color(theme.palette.text_muted))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when(current, |d| d.font_weight(FontWeight::SEMIBOLD))
                    .child(name),
            )
            .when(twin, |d| {
                d.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_faint)
                        .child(repo.path.clone()),
                )
            })
            .on_click(cx.listener(move |this, _, window, cx| this.choose(index, window, cx)))
            .into_any_element()
    }
}

impl Render for RepoPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let label = t(&msg!("github-toolbar-repoListLabel"), cx);
        let active = self.repo_lines().get(self.active).copied();
        let mut rows: Vec<AnyElement> = Vec::new();
        for line in self.lines.clone() {
            rows.push(match line {
                Line::Owner(owner) => div()
                    .px(px(8.0))
                    .pt(px(8.0))
                    .pb(px(2.0))
                    .text_size(text_px(text::XS.size))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.palette.text_muted)
                    .child(owner)
                    .into_any_element(),
                Line::Repo(index) => self.repo_row(index, active == Some(index), &theme, cx),
            });
        }
        let empty = rows.is_empty();
        let panel = div()
            .id("repo-picker")
            .accessible(Role::Dialog, label.clone())
            .occlude()
            .w(px(380.0))
            .flex()
            .flex_col()
            .rounded(px(radius::LG))
            .border_1()
            .border_color(theme.palette.border)
            .bg(theme.palette.bg_elevated)
            .shadow_xl()
            .text_color(theme.palette.text)
            .text_size(text_px(text::SM.size))
            .capture_key_down(cx.listener(Self::on_key))
            .on_mouse_down_out(
                cx.listener(|this, _: &gpui::MouseDownEvent, window, cx| this.answer(None, window, cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(40.0))
                    .px(px(10.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .child(
                        Icon::new(IconName::Search)
                            .size(IconSize::Sm)
                            .color(theme.palette.text_faint),
                    )
                    .child(div().flex_1().child(self.input.clone())),
            )
            .child(
                div()
                    .id("repo-picker-list")
                    .accessible(Role::ListBox, label)
                    .overflow_y_scroll()
                    .max_h(px(460.0))
                    .p(px(4.0))
                    .when(empty, |d| {
                        d.child(
                            div()
                                .py(px(16.0))
                                .flex()
                                .justify_center()
                                .text_color(theme.palette.text_faint)
                                .child(t(&msg!("github-toolbar-repoNone"), cx)),
                        )
                    })
                    .children(rows)
                    .scrollbar_for(&self.scroll),
            );
        nexora_ui::layers::floating(
            nexora_ui::layers::Layer::Dropdown,
            self.anchor,
            gpui::Anchor::TopLeft,
            panel,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Line, Repo, lines_for};

    fn repo(owner: &str, name: &str) -> Repo {
        Repo {
            project_id: format!("{owner}/{name}"),
            owner: owner.into(),
            name: name.into(),
            ..Repo::default()
        }
    }

    #[test]
    fn repositories_are_grouped_by_owner_and_sorted_by_name() {
        let repos = vec![repo("zed", "b"), repo("Abdel", "nexora"), repo("zed", "a")];
        assert_eq!(
            lines_for(&repos, ""),
            vec![
                Line::Owner("Abdel".into()),
                Line::Repo(1),
                Line::Owner("zed".into()),
                Line::Repo(2),
                Line::Repo(0),
            ]
        );
        assert_eq!(
            lines_for(&repos, "nex"),
            vec![Line::Owner("Abdel".into()), Line::Repo(1)]
        );
        assert_eq!(lines_for(&repos, "zzzz"), Vec::<Line>::new());
    }
}
