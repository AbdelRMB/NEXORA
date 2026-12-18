//! The Terminals view: every terminal grouped by project, with a search,
//! next to the terminals themselves.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Context, ElementId, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use nexora_i18n::{Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::IconName;
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::input::SearchInput;
use nexora_widgets::navigation::ViewHeader;

use super::area::TerminalArea;
use super::workspace::{self, Surface, TerminalWorkspace};
use crate::startup::Services;

/// A terminal in the list.
#[derive(Clone, Debug)]
struct Row {
    tab: String,
    session: String,
    title: String,
    dir: String,
    state: Text,
    exit: Option<i32>,
}

/// The Terminals view.
pub struct TerminalsPage {
    services: Arc<Services>,
    workspace: Entity<TerminalWorkspace>,
    area: Entity<TerminalArea>,
    search: Entity<SearchInput>,
    query: String,
    names: HashMap<String, String>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for TerminalsPage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TerminalsPage").finish_non_exhaustive()
    }
}

impl TerminalsPage {
    /// The view; it shows the terminals from now on.
    pub fn new(services: Arc<Services>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let workspace = workspace::workspace(&services, cx);
        let area = cx.new(|cx| TerminalArea::new(workspace.clone(), Surface::Page, window, cx));
        let search = cx.new(|cx| {
            SearchInput::new(
                msg!("terminal-list-search"),
                msg!("terminal-list-search"),
                window,
                cx,
            )
        });
        let subscriptions = vec![
            cx.observe(&workspace, |_, _, cx| cx.notify()),
            cx.subscribe(&search, |this: &mut Self, _, e: &Changed, cx| {
                this.query = e.0.to_lowercase();
                cx.notify();
            }),
        ];
        Self {
            services,
            workspace,
            area,
            search,
            query: String::new(),
            names: HashMap::new(),
            _subscriptions: subscriptions,
        }
    }

    fn project_name(&mut self, id: &str) -> String {
        if let Some(name) = self.names.get(id) {
            return name.clone();
        }
        let name = self
            .services
            .projects
            .repository()
            .get(id)
            .map_or_default(|p| p.name);
        self.names.insert(id.to_string(), name.clone());
        name
    }

    fn row(&self, row: &Row, active: bool, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let ws = self.workspace.clone();
        let area = self.area.clone();
        let (tab, session) = (row.tab.clone(), row.session.clone());
        let state = nexora_widgets::style::tr(&row.state, cx);
        let state_colour = match row.exit {
            Some(0) => theme.palette.success,
            Some(_) => theme.palette.danger,
            None => theme.palette.text_faint,
        };
        div()
            .id(ElementId::Name(format!("terminal-row-{}", row.session).into()))
            .accessible(Role::Button, format!("{}, {}, {}", row.title, row.dir, state))
            .aria_selected(active)
            .tab_index(0)
            .flex()
            .gap(px(8.0))
            .items_center()
            .px(px(10.0))
            .py(px(6.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .cursor_pointer()
            .when(active, |d| d.bg(theme.palette.surface))
            .hover(|s| s.bg(theme.palette.surface_hover))
            .on_click(move |_, window, cx| {
                area.update(cx, TerminalArea::claim);
                ws.update(cx, |w, cx| {
                    w.select_tab(&tab, window, cx);
                    w.focus(&session, window, cx);
                });
            })
            .child(Icon::new(IconName::SquareTerminal).size(IconSize::Sm))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_color(theme.palette.text)
                            .child(row.title.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_faint)
                            .child(row.dir.clone()),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(text_px(text::XS.size))
                    .text_color(state_colour)
                    .child(state),
            )
            .into_any_element()
    }
}

impl Render for TerminalsPage {
    #[allow(
        clippy::too_many_lines,
        reason = "the list of terminals by project, next to them"
    )]
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let (rows, front): (Vec<(String, Row)>, Option<String>) = {
            let w = self.workspace.read(cx);
            let front = w.active_tab(Surface::Page).map(|t| t.active.clone());
            let rows = w
                .all_tabs()
                .iter()
                .flat_map(|tab| {
                    tab.root.leaves().into_iter().filter_map(|id| {
                        let s = w.services().terminals.get(id).ok()?;
                        let (state, exit): (Text, Option<i32>) = if let Some(code) = s.exit_code() {
                            (
                                msg!("terminal-status-exitedShort", code = code).into(),
                                Some(code),
                            )
                        } else if let Some(p) = w.program(id) {
                            (Text::data(p.to_string()), None)
                        } else {
                            (msg!("terminal-list-idle").into(), None)
                        };
                        Some((
                            tab.project_id.clone(),
                            Row {
                                tab: tab.id.clone(),
                                session: s.id.clone(),
                                title: super::area::tab_title(&s, cx),
                                dir: s.dir.display().to_string(),
                                state,
                                exit,
                            },
                        ))
                    })
                })
                .collect();
            (rows, front)
        };
        let mut groups: Vec<(String, Vec<Row>)> = Vec::new();
        for (project, row) in rows {
            if !self.query.is_empty()
                && !row.title.to_lowercase().contains(&self.query)
                && !row.dir.to_lowercase().contains(&self.query)
            {
                continue;
            }
            match groups.iter_mut().find(|(p, _)| *p == project) {
                Some((_, list)) => list.push(row),
                None => groups.push((project, vec![row])),
            }
        }
        groups.sort_by_key(|(p, _)| !p.is_empty());
        let no_project = t(&msg!("terminal-list-noProject"), cx);
        let mut list = div()
            .id("terminal-list")
            .accessible(Role::List, t(&msg!("terminal-list-label"), cx))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(6.0))
            .pb(px(8.0));
        if groups.is_empty() {
            list = list.child(
                div()
                    .px(px(10.0))
                    .py(px(12.0))
                    .text_color(theme.palette.text_faint)
                    .child(t(&msg!("terminal-list-none"), cx)),
            );
        }
        for (project, rows) in &groups {
            let name = if project.is_empty() {
                no_project.to_string()
            } else {
                let name = self.project_name(project);
                if name.is_empty() {
                    no_project.to_string()
                } else {
                    name
                }
            };
            list = list.child(
                div()
                    .px(px(10.0))
                    .pt(px(10.0))
                    .pb(px(4.0))
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_muted)
                    .child(name),
            );
            for row in rows {
                let active = front.as_deref() == Some(row.session.as_str());
                list = list.child(self.row(row, active, &theme, cx));
            }
        }
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div().px(px(24.0)).pt(px(20.0)).pb(px(12.0)).child(
                    ViewHeader::new(IconName::SquareTerminal, msg!("shell-nav-terminals"))
                        .description(msg!("terminal-view-description")),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .border_t_1()
                    .border_color(theme.palette.border)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w(px(280.0))
                            .flex_shrink_0()
                            .border_r_1()
                            .border_color(theme.palette.border)
                            .bg(theme.palette.bg_subtle)
                            .child(div().p(px(8.0)).child(self.search.clone()))
                            .child(list),
                    )
                    .child(div().flex_1().min_w_0().min_h_0().child(self.area.clone())),
            )
    }
}
