//! The cells of the Projects list and the cards of the card layout.

use std::ops::Range;

use gpui::{
    AnyElement, App, FontWeight, HighlightStyle, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, StyledText, WeakEntity, Window, div, prelude::FluentBuilder,
};
use nexora_i18n::{Text, msg};
use nexora_projects::{Project, Source, Status};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::data::{Column, RelativeTime, now_millis};
use nexora_widgets::feedback::{Badge, Tone};
use nexora_widgets::tech_icon::{TechIcon, tech_name};
use nexora_widgets::{ButtonSize, Icon, IconButton, IconName, IconSize};

use super::catalog::short_path;
use super::{Item, ProjectsView};

/// Byte ranges of the characters at `indices` (positions in characters),
/// consecutive characters merged.
#[must_use]
pub fn char_ranges(text: &str, indices: &[usize]) -> Vec<Range<usize>> {
    let starts: Vec<(usize, char)> = text.char_indices().collect();
    let mut out: Vec<Range<usize>> = Vec::new();
    for &i in indices {
        let Some(&(start, c)) = starts.get(i) else {
            continue;
        };
        let end = start + c.len_utf8();
        match out.last_mut() {
            Some(last) if last.end == start => last.end = end,
            _ => out.push(start..end),
        }
    }
    out
}

/// `text` with the characters found by the search in bold, accent colour.
pub(crate) fn highlighted(text: &str, indices: &[usize], cx: &App) -> StyledText {
    let accent = cx.global::<Theme>().accent.color;
    let style = HighlightStyle {
        color: Some(accent.into()),
        font_weight: Some(FontWeight::BOLD),
        ..HighlightStyle::default()
    };
    StyledText::new(text.to_string())
        .with_highlights(char_ranges(text, indices).into_iter().map(|r| (r, style)))
}

fn status_badge(project: &Project) -> Option<Badge> {
    (project.status != Status::Active).then(|| {
        Badge::new(nexora_i18n::Msg::dynamic(
            nexora_i18n::msg_prefix!("projects-status-"),
            project.status.as_str(),
        ))
        .tone(Tone::Warning)
    })
}

fn name_cell(item: &Item, cx: &App) -> AnyElement {
    let p = &item.project;
    div()
        .flex()
        .min_w_0()
        .items_center()
        .gap(px(6.0))
        .child(
            div()
                // The name keeps some room: the badges give way first.
                .min_w(px(96.0))
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child(highlighted(p.title(), &item.matched.title, cx)),
        )
        .child(badges(item))
        .into_any_element()
}

/// The badges after the name of a project, clipped when the cell is short.
fn badges(item: &Item) -> AnyElement {
    let p = &item.project;
    let modules = p.workspace.modules.len();
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .min_w_0()
        .overflow_hidden()
        .children(status_badge(p))
        .when(p.source == Source::Manual, |d| {
            d.child(Badge::new(msg!("projects-manual")))
        })
        .when(modules > 0, |d| {
            d.child(
                Badge::new(msg!(
                    "projects-workspace",
                    kind = tech_name(&p.workspace.kind),
                    count = modules
                ))
                .shrink(),
            )
        })
        .when(p.submodules > 0, |d| {
            d.child(Badge::new(msg!("projects-submodules", count = p.submodules)).shrink())
        })
        .into_any_element()
}

pub(crate) fn git_cell(project: &Project, cx: &App) -> AnyElement {
    let palette = &cx.global::<Theme>().palette;
    let Some(git) = project.git.as_ref().filter(|g| g.kind != "bare") else {
        return div().into_any_element();
    };
    if !git.error_code.is_empty() {
        return div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .text_size(text_px(text::XS.size))
            .text_color(palette.warning)
            .child(Icon::new(IconName::AlertTriangle).size(IconSize::Xs))
            .child(t(&msg!("projects-git-unavailable"), cx))
            .into_any_element();
    }
    if git.checked_at == 0 {
        return div()
            .text_size(text_px(text::XS.size))
            .text_color(palette.text_faint)
            .child(t(&msg!("projects-git-unknown"), cx))
            .into_any_element();
    }
    let changes = git.staged + git.unstaged + git.untracked + git.conflicts;
    let count = |value: i64, symbol: &str, color: nexora_ui::theme::Rgb| {
        (value > 0).then(|| div().text_color(color).child(format!("{symbol}{value}")))
    };
    let label = format!(
        "{} {}",
        t(
            &msg!(
                "projects-git-summary",
                conflicts = git.conflicts,
                staged = git.staged,
                modified = git.unstaged,
                untracked = git.untracked
            ),
            cx
        ),
        if git.has_ahead_behind {
            t(
                &msg!("projects-git-sync", ahead = git.ahead, behind = git.behind),
                cx,
            )
        } else {
            t(&msg!("projects-git-noUpstream"), cx)
        }
    );
    div()
        .id(gpui::SharedString::from(format!("git-{}", project.id)))
        .flex()
        .items_center()
        .gap(px(8.0))
        .text_size(text_px(text::XS.size))
        .tooltip(nexora_widgets::tooltip::tooltip(Text::data(label), None))
        .map(|d| {
            if changes == 0 {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .text_color(palette.text_faint)
                        .child(Icon::new(IconName::Check).size(IconSize::Xs))
                        .child(t(&msg!("projects-git-clean"), cx)),
                )
            } else {
                d.child(
                    div()
                        .flex()
                        .gap(px(6.0))
                        .children(count(git.conflicts, "!", palette.git_conflict))
                        .children(count(git.staged, "+", palette.git_added))
                        .children(count(git.unstaged, "~", palette.git_modified))
                        .children(count(git.untracked, "?", palette.git_untracked)),
                )
            }
        })
        .when(git.has_ahead_behind && (git.ahead > 0 || git.behind > 0), |d| {
            d.child(
                div()
                    .flex()
                    .gap(px(4.0))
                    .text_color(palette.text_muted)
                    .when(git.ahead > 0, |d| d.child(format!("↑{}", git.ahead)))
                    .when(git.behind > 0, |d| d.child(format!("↓{}", git.behind))),
            )
        })
        .into_any_element()
}

fn github_cell(item: &Item, cx: &App) -> AnyElement {
    let project = &item.project;
    let palette = &cx.global::<Theme>().palette;
    match project.remote.as_ref().filter(|r| r.is_github()) {
        Some(remote) => div()
            .flex()
            .min_w_0()
            .items_center()
            .gap(px(6.0))
            .child(
                TechIcon::new("github")
                    .size(IconSize::Sm)
                    .color(palette.text_muted),
            )
            .child(
                div()
                    .truncate()
                    .child(format!("{}/{}", remote.owner, remote.repo)),
            )
            .when_some(item.ci, |d, state| {
                d.child(crate::views::github::badges::ci(
                    gpui::ElementId::Name(format!("project-ci-{}", item.id).into()),
                    state,
                    cx,
                ))
            })
            .when(remote.clones > 1, |d| {
                d.child(Badge::new(msg!("projects-clones", count = remote.clones)))
            })
            .into_any_element(),
        None => div()
            .truncate()
            .text_size(text_px(text::XS.size))
            .text_color(palette.text_faint)
            .child(t(&msg!("projects-notOnGitHub"), cx))
            .into_any_element(),
    }
}

fn language_cell(language: &str, cx: &App) -> AnyElement {
    if language.is_empty() {
        return div().into_any_element();
    }
    div()
        .flex()
        .min_w_0()
        .items_center()
        .gap(px(6.0))
        .text_color(cx.global::<Theme>().palette.text_muted)
        .child(TechIcon::new(language.to_string()).size(IconSize::Sm))
        .child(div().truncate().child(tech_name(language)))
        .into_any_element()
}

pub(crate) fn branch_cell(project: &Project, cx: &App) -> AnyElement {
    let Some(git) = &project.git else {
        return div().into_any_element();
    };
    if git.detached {
        return div()
            .truncate()
            .italic()
            .text_size(text_px(text::XS.size))
            .text_color(cx.global::<Theme>().palette.text_muted)
            .child(t(&msg!("projects-git-detached"), cx))
            .into_any_element();
    }
    div()
        .truncate()
        .font(nexora_ui::fonts::mono())
        .text_size(text_px(text::XS.size))
        .child(git.branch.clone())
        .into_any_element()
}

fn favorite_button(item: &Item, view: &WeakEntity<ProjectsView>, cx: &App) -> AnyElement {
    let p = item.project.clone();
    let label = if p.favorite {
        msg!("projects-favorite-remove", name = p.title().to_string())
    } else {
        msg!("projects-favorite-add", name = p.title().to_string())
    };
    let palette = &cx.global::<Theme>().palette;
    let view = view.clone();
    div()
        .text_color(if p.favorite {
            palette.warning
        } else {
            palette.text_faint
        })
        .child(
            IconButton::new(
                gpui::SharedString::from(format!("fav-{}", p.id)),
                IconName::Star,
                label,
            )
            .size(ButtonSize::Xs)
            .pressed(p.favorite)
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                let p = p.clone();
                let _ = view.update(cx, |v, cx| {
                    v.set_favorites(std::slice::from_ref(&p), !p.favorite, cx);
                });
            }),
        )
        .into_any_element()
}

fn actions_button(item: &Item, view: &WeakEntity<ProjectsView>) -> AnyElement {
    let id = item.id.clone();
    let label = msg!("projects-actions", name = item.project.title().to_string());
    let view = view.clone();
    IconButton::new(
        gpui::SharedString::from(format!("more-{id}")),
        IconName::MoreHorizontal,
        label,
    )
    // The menu opens where the tooltip would show: its name stays for screen readers.
    .no_tooltip()
    .size(ButtonSize::Xs)
    .on_click(move |e: &gpui::ClickEvent, window, cx| {
        cx.stop_propagation();
        let position = e.position();
        let _ = view.update(cx, |v, cx| {
            let targets = v.targets_for(&id);
            v.open_row_menu(targets, position, window, cx);
        });
    })
    .into_any_element()
}

/// The columns of the list.
#[allow(clippy::too_many_lines, reason = "one entry per column")]
pub(crate) fn columns(view: &WeakEntity<ProjectsView>) -> Vec<Column<Item>> {
    let fav = view.clone();
    let more = view.clone();
    vec![
        Column::new(
            "favorite",
            msg!("projects-columns-favorite"),
            36.0,
            move |item: &Item, _, cx| favorite_button(item, &fav, cx),
        )
        .min_width(36.0)
        .hide_header(),
        Column::new(
            "name",
            msg!("projects-columns-name"),
            260.0,
            |item: &Item, _, cx| name_cell(item, cx),
        )
        .min_width(120.0),
        Column::new(
            "path",
            msg!("projects-columns-path"),
            200.0,
            |item: &Item, _, cx| {
                div()
                    .truncate()
                    .font(nexora_ui::fonts::mono())
                    .text_size(text_px(text::XS.size))
                    .text_color(cx.global::<Theme>().palette.text_faint)
                    .child(short_path(&item.project.path))
                    .into_any_element()
            },
        ),
        Column::new(
            "language",
            msg!("projects-columns-language"),
            120.0,
            |item: &Item, _, cx| language_cell(&item.project.language, cx),
        ),
        Column::new(
            "branch",
            msg!("projects-columns-branch"),
            120.0,
            |item: &Item, _, cx| branch_cell(&item.project, cx),
        ),
        Column::new(
            "git",
            msg!("projects-columns-git"),
            120.0,
            |item: &Item, _, cx| git_cell(&item.project, cx),
        ),
        Column::new(
            "github",
            msg!("projects-columns-github"),
            180.0,
            |item: &Item, _, cx| github_cell(item, cx),
        ),
        Column::new(
            "tags",
            msg!("projects-columns-tags"),
            140.0,
            |item: &Item, _, _| {
                div()
                    .flex()
                    .min_w_0()
                    .gap(px(4.0))
                    .overflow_hidden()
                    .children(
                        item.project
                            .tags
                            .iter()
                            .map(|tag| Badge::new(Text::data(tag.name.clone()))),
                    )
                    .into_any_element()
            },
        ),
        Column::new(
            "opened",
            msg!("projects-columns-opened"),
            110.0,
            |item: &Item, _, _| {
                if item.project.last_opened_at == 0 {
                    return div().into_any_element();
                }
                RelativeTime::new(
                    gpui::SharedString::from(format!("opened-{}", item.id)),
                    item.project.last_opened_at,
                )
                .now(now_millis())
                .into_any_element()
            },
        )
        .align_end(),
        Column::new(
            "actions",
            msg!("projects-columns-actions"),
            44.0,
            move |item: &Item, _, _| actions_button(item, &more),
        )
        .min_width(44.0)
        .hide_header(),
    ]
}

/// A card of the card layout.
pub(crate) fn card(
    item: &Item,
    selected: bool,
    view: &WeakEntity<ProjectsView>,
    _: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = cx.global::<Theme>().clone();
    let p = item.project.clone();
    let open = view.clone();
    let menu = view.clone();
    let id = item.id.clone();
    div()
        .id(gpui::SharedString::from(format!("card-{}", p.id)))
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(8.0))
        .p(px(12.0))
        .rounded(px(radius::LG))
        .border_1()
        .border_color(if selected {
            gpui::Hsla::from(theme.accent.color)
        } else {
            gpui::Hsla::from(theme.palette.border)
        })
        .bg(theme.palette.bg_subtle)
        .hover(|s| s.bg(theme.palette.surface_hover))
        .cursor_pointer()
        .on_click(move |e, window, cx| {
            if e.click_count() >= 2 {
                let p = p.clone();
                let _ = open.update(cx, |v, cx| v.activate(&p, window, cx));
            }
        })
        .on_mouse_down(gpui::MouseButton::Right, move |e, window, cx| {
            let id = id.clone();
            let _ = menu.update(cx, |v, cx| {
                let targets = v.targets_for(&id);
                v.open_row_menu(targets, e.position, window, cx);
            });
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(favorite_button(item, view, cx))
                .child(name_cell(item, cx))
                .child(div().flex_1())
                .child(actions_button(item, view)),
        )
        .child(
            div()
                .truncate()
                .font(nexora_ui::fonts::mono())
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_faint)
                .child(short_path(&item.project.path)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .text_size(text_px(text::SM.size))
                .child(language_cell(&item.project.language, cx))
                .child(git_cell(&item.project, cx)),
        )
        .child(github_cell(item, cx))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_cover_whole_characters() {
        assert_eq!(char_ranges("api", &[0, 1, 2]), vec![0..3]);
        assert_eq!(char_ranges("été-x", &[0, 2, 4]), [0..2, 3..5, 6..7]);
        assert_eq!(char_ranges("a", &[5]), Vec::<Range<usize>>::new());
    }
}
