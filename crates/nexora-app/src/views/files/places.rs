//! The panel under the files: the problems of the project, or the places
//! where a name is used. Each row opens its place.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, uniform_list,
};
use nexora_i18n::{Msg, Text, msg};
use nexora_lsp::Severity;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::feedback::EmptyState;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{ButtonSize, Icon, IconButton, IconName, IconSize};

use super::FilesView;
use super::assist::{first_line, icon};
use super::state::icon_of;

const ROW: f32 = 26.0;
const HEIGHT: f32 = 200.0;

/// A place of the project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Spot {
    pub path: String,
    /// Line and column, from 1.
    pub at: (usize, usize),
    pub severity: Option<Severity>,
    /// The problem, or the text of the line.
    pub text: String,
    /// Who found it.
    pub source: String,
}

/// What the panel shows.
pub(super) struct Places {
    title: Msg,
    /// The problems, read again when they change.
    problems: bool,
    rows: Rc<Vec<Spot>>,
}

impl FilesView {
    /// The problems of the project, the worst first in each file.
    fn problem_rows(&self) -> Vec<Spot> {
        let mut rows = Vec::new();
        for (path, mut problems) in self.code_help.all_problems(&self.project) {
            problems.retain(|p| p.severity < Severity::Hint);
            problems.sort_by_key(|p| (p.severity, p.range.start));
            rows.extend(problems.into_iter().map(|p| Spot {
                path: path.clone(),
                at: (p.range.start.line + 1, p.range.start.unit + 1),
                severity: Some(p.severity),
                text: first_line(&p.message),
                source: p.source,
            }));
        }
        rows
    }

    /// Shows the problems, or hides them.
    pub(super) fn toggle_problems(&mut self, cx: &mut Context<Self>) {
        self.places = if self.places.as_ref().is_some_and(|p| p.problems) {
            None
        } else {
            Some(Places {
                title: msg!("files-problems-title"),
                problems: true,
                rows: Rc::new(self.problem_rows()),
            })
        };
        cx.notify();
    }

    /// Reads the problems shown again.
    pub(super) fn refresh_problems(&mut self, cx: &mut Context<Self>) {
        if self.places.as_ref().is_some_and(|p| p.problems) {
            let rows = Rc::new(self.problem_rows());
            if let Some(places) = &mut self.places {
                places.rows = rows;
            }
            cx.notify();
        }
    }

    /// Shows the places found.
    pub(super) fn show_places(&mut self, title: Msg, rows: Vec<Spot>, cx: &mut Context<Self>) {
        self.places = Some(Places {
            title,
            problems: false,
            rows: Rc::new(rows),
        });
        cx.notify();
    }

    pub(super) fn open_spot(&mut self, spot: &Spot, window: &mut Window, cx: &mut Context<Self>) {
        self.open(&spot.path, true, Some(spot.at), window, cx);
        if let Some(preview) = self.active_preview() {
            preview.update(cx, |p, cx| p.focus_text(window, cx));
        }
    }

    pub(super) fn places_panel(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let places = self.places.as_ref()?;
        let rows = places.rows.clone();
        let list = if rows.is_empty() {
            let empty = if places.problems {
                EmptyState::new(IconName::CircleCheck, msg!("files-problems-none"))
            } else {
                EmptyState::new(IconName::SearchX, msg!("files-noResult"))
            };
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(empty)
                .into_any_element()
        } else {
            uniform_list(
                "files-places",
                rows.len(),
                cx.processor(move |_, range: Range<usize>, _, cx| {
                    let theme = cx.global::<Theme>().clone();
                    range
                        .map(|i| place_row(i, &rows[i], &theme, cx))
                        .collect::<Vec<_>>()
                }),
            )
            .flex_1()
            .min_h_0()
            .scrollbar()
            .into_any_element()
        };
        Some(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .h(px(HEIGHT))
                .border_t_1()
                .border_color(theme.palette.border)
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(12.0))
                        .py(px(4.0))
                        .text_size(text_px(text::SM.size))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .child(div().flex_1().min_w_0().truncate().child(t(&places.title, cx)))
                        .child(
                            IconButton::new("files-places-close", IconName::X, msg!("files-places-close"))
                                .size(ButtonSize::Sm)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.places = None;
                                    cx.notify();
                                })),
                        ),
                )
                .child(list)
                .into_any_element(),
        )
    }
}

fn place_row(i: usize, spot: &Spot, theme: &Theme, cx: &mut Context<FilesView>) -> AnyElement {
    let p = theme.palette;
    let color = match spot.severity {
        Some(Severity::Error) => p.danger,
        Some(Severity::Warning) => p.warning,
        Some(_) => p.info,
        None => p.text_muted,
    };
    let place = format!("{}:{}", spot.path, spot.at.0);
    let name = Text::data(format!("{} {place}", spot.text));
    let open = spot.clone();
    div()
        .id(("files-place", i))
        .accessible(Role::ListItem, nexora_ui::i18n::text(&name, cx))
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(ROW))
        .px(px(12.0))
        .text_size(text_px(text::SM.size))
        .cursor_pointer()
        .hover(|s| s.bg(p.surface_hover))
        .child(
            Icon::new(spot.severity.map_or_else(|| icon_of(&spot.path), icon))
                .size(IconSize::Sm)
                .color(color),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .when(spot.severity.is_none(), |d| d.font(nexora_ui::fonts::mono()))
                .child(SharedString::from(spot.text.clone())),
        )
        .when(!spot.source.is_empty(), |d| {
            d.child(
                div()
                    .flex_none()
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_faint)
                    .child(spot.source.clone()),
            )
        })
        .child(
            div()
                .flex_none()
                .max_w(px(320.0))
                .truncate()
                .text_size(text_px(text::XS.size))
                .text_color(p.text_muted)
                .child(place),
        )
        .on_click(cx.listener(move |this, _, window, cx| this.open_spot(&open, window, cx)))
        .into_any_element()
}
