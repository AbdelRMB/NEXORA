//! "Go to a project" (Ctrl+P): a fuzzy search over the catalogue; Enter
//! opens the project on its last tab.

use std::sync::Arc;

use gpui::{
    AppContext, Context, Entity, EventEmitter, Focusable, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, Role, ScrollHandle, StatefulInteractiveElement, Styled,
    Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_i18n::msg;
use nexora_projects::Project;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, TextInput};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::IconName;
use nexora_widgets::dialog;
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::tech_icon::TechIcon;

use super::catalog::{Criteria, Row, Sort, SortKey, filter_projects, short_path, sort_rows};
use super::cells::highlighted;
use crate::commands::Action;
use crate::dialogs::{DialogDone, scrim};
use crate::startup::Services;

/// At most this many projects are listed.
const MAX_RESULTS: usize = 50;

/// The dialog.
pub struct GoToProject {
    services: Arc<Services>,
    input: Entity<TextInput>,
    projects: Vec<Project>,
    rows: Vec<Row>,
    active: usize,
    scroll: ScrollHandle,
    _changed: Subscription,
}

impl std::fmt::Debug for GoToProject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GoToProject")
            .field("rows", &self.rows.len())
            .finish_non_exhaustive()
    }
}

impl EventEmitter<DialogDone> for GoToProject {}

impl GoToProject {
    /// Opens the dialog, the focus in its search field; the catalogue is
    /// read in the background.
    pub fn new(services: Arc<Services>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input =
            cx.new(|cx| TextInput::new(msg!("projects-goTo-label"), msg!("projects-goTo-placeholder"), cx));
        let changed = cx.subscribe(&input, |this: &mut Self, _, _: &Changed, cx| this.refilter(cx));
        dialog::open(vec![input.focus_handle(cx)], window, cx);
        let projects = services.projects.clone();
        let task = cx.background_spawn(async move { projects.catalogue() });
        cx.spawn(async move |this, cx| {
            let catalogue = task.await;
            let _ = this.update(cx, |this, cx| {
                match catalogue {
                    Ok(list) => this.projects = list,
                    Err(e) => tracing::warn!(error = %e, "cannot read the projects"),
                }
                this.refilter(cx);
            });
        })
        .detach();
        Self {
            services,
            input,
            projects: Vec::new(),
            rows: Vec::new(),
            active: 0,
            scroll: ScrollHandle::new(),
            _changed: changed,
        }
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        let query = self.input.read(cx).text().to_string();
        let criteria = Criteria {
            text: query.clone(),
            ..Criteria::default()
        };
        // No "recent" filter here: the time does not matter.
        let mut rows = filter_projects(&self.projects, &criteria, 0);
        let sort = Sort {
            key: SortKey::Opened,
            descending: true,
        };
        sort_rows(&mut rows, &self.projects, sort, !query.trim().is_empty());
        rows.truncate(MAX_RESULTS);
        self.rows = rows;
        self.active = 0;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    fn finish(action: Option<Action>, window: &mut Window, cx: &mut Context<Self>) {
        dialog::close(window, cx);
        cx.emit(DialogDone(action));
    }

    fn open(&mut self, position: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.rows.get(position).and_then(|r| self.projects.get(r.index)) else {
            return;
        };
        if let Some(route) = super::project::route_of(&self.services, &project.id) {
            Self::finish(Some(Action::Go(route)), window, cx);
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.rows.len();
        match event.keystroke.key.as_str() {
            "down" if count > 0 => self.active = (self.active + 1) % count,
            "up" if count > 0 => self.active = (self.active + count - 1) % count,
            "pagedown" => self.active = (self.active + 8).min(count.saturating_sub(1)),
            "pageup" => self.active = self.active.saturating_sub(8),
            "enter" => {
                cx.stop_propagation();
                self.open(self.active, window, cx);
                return;
            }
            "escape" => {
                cx.stop_propagation();
                Self::finish(None, window, cx);
                return;
            }
            _ => return,
        }
        cx.stop_propagation();
        self.scroll.scroll_to_item(self.active);
        cx.notify();
    }
}

impl Render for GoToProject {
    #[allow(clippy::too_many_lines, reason = "one tree: search field and rows")]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let label = t(&msg!("projects-goTo-label"), cx);
        let rows: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(position, row)| {
                let project = self.projects.get(row.index)?;
                let active = position == self.active;
                let title = project.title().to_string();
                let icon = if project.language.is_empty() {
                    Icon::new(IconName::FolderGit2)
                        .size(IconSize::Sm)
                        .color(theme.palette.text_muted)
                        .into_any_element()
                } else {
                    TechIcon::new(project.language.clone())
                        .size(IconSize::Sm)
                        .into_any_element()
                };
                Some(
                    div()
                        .id(("project", position))
                        .accessible(Role::ListBoxOption, title.clone())
                        .aria_selected(active)
                        .when(active, StatefulInteractiveElement::aria_active_descendant)
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .h(px(36.0))
                        .px(px(8.0))
                        .rounded(px(radius::MD))
                        .when(active, |d| d.bg(theme.palette.surface_hover))
                        .hover(|s| s.bg(theme.palette.surface_hover))
                        .child(icon)
                        .child(
                            div()
                                .flex_shrink_0()
                                .max_w(px(280.0))
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(highlighted(&title, &row.matched.title, cx)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .justify_end()
                                .truncate()
                                .font(nexora_ui::fonts::mono())
                                .text_size(text_px(text::XS.size))
                                .text_color(theme.palette.text_faint)
                                .child(short_path(&project.path)),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| this.open(position, window, cx))),
                )
            })
            .collect();
        let empty = rows.is_empty();
        let panel = div()
            .id("go-to-project")
            .accessible(Role::Dialog, label.clone())
            .occlude()
            .self_start()
            .mt(px(72.0))
            .w(px(640.0))
            .max_w_full()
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
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(44.0))
                    .px(px(12.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .text_size(text_px(text::BASE.size))
                    .child(
                        Icon::new(IconName::Search)
                            .size(IconSize::Md)
                            .color(theme.palette.text_faint),
                    )
                    .child(div().flex_1().child(self.input.clone())),
            )
            .child(
                div()
                    .id("go-to-project-list")
                    .accessible(Role::ListBox, label)
                    .overflow_y_scroll()
                    .max_h(px(420.0))
                    .p(px(4.0))
                    .when(empty, |d| {
                        d.child(
                            div()
                                .py(px(24.0))
                                .flex()
                                .justify_center()
                                .text_color(theme.palette.text_faint)
                                .child(t(&msg!("projects-noResult"), cx)),
                        )
                    })
                    .children(rows)
                    .scrollbar_for(&self.scroll),
            );
        nexora_ui::layers::modal(window, scrim(&theme), panel)
    }
}
