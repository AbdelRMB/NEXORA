//! The *Environments* page: the development tools found on the computer
//! (version, path, every installation), a link to install the missing ones
//! (nothing is installed here), the version managers, and on demand the
//! folders of `PATH` and the variables of the system.

use std::collections::HashSet;
use std::sync::Arc;

use gpui::{
    AppContext, Context, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};
use nexora_core::{AppError, EventName};
use nexora_environments::envvars::{PathEntry, SystemVar};
use nexora_environments::{Detected, Manager, State};
use nexora_i18n::{Msg, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::feedback::{Badge, EmptyState, Spinner, StatusText, Tone};
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use crate::environments::{ENVIRONMENTS_CHANGED, EnvService};
use crate::nav::Page;
use crate::startup::Services;

const RELOAD_ON: &[EventName] = &[ENVIRONMENTS_CHANGED];

/// The *Environments* page.
pub struct EnvironmentsPage {
    service: EnvService,
    tools: Option<Vec<Detected>>,
    busy: bool,
    error: Option<AppError>,
    /// Tools whose installations are shown.
    open: HashSet<String>,
    path: Option<Vec<PathEntry>>,
    managers: Vec<Manager>,
    vars: Option<Vec<SystemVar>>,
}

impl std::fmt::Debug for EnvironmentsPage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EnvironmentsPage").finish_non_exhaustive()
    }
}

/// How a state is shown.
pub(crate) fn state_text(tool: &Detected) -> (Tone, Msg) {
    match tool.state {
        State::Installed => (
            Tone::Success,
            msg!(
                "views-environments-installed",
                version = tool.version.clone().unwrap_or_default()
            ),
        ),
        State::Missing => (Tone::Neutral, msg!("views-environments-missing")),
        State::StoreAlias => (Tone::Warning, msg!("views-environments-storeAlias")),
        State::Failed => (Tone::Danger, msg!("views-environments-failed")),
    }
}

impl EnvironmentsPage {
    /// The page; the tools come from the cache, or are read again when it
    /// is stale.
    pub fn new(services: &Arc<Services>, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        observe_events(cx, RELOAD_ON, |this: &mut Self, _: &nexora_core::Event, cx| {
            if !this.busy {
                this.load(false, cx);
            }
        });
        let mut this = Self {
            service: services.environments.clone(),
            tools: None,
            busy: false,
            error: None,
            open: HashSet::new(),
            path: None,
            managers: Vec::new(),
            vars: None,
        };
        this.load(false, cx);
        this
    }

    /// Reads the tools: from the cache unless `again`.
    fn load(&mut self, again: bool, cx: &mut Context<Self>) {
        self.busy = true;
        let service = self.service.clone();
        let task = cx.background_spawn(async move {
            let tools = if again { service.refresh() } else { service.tools() };
            (tools, service.managers())
        });
        cx.spawn(async move |this, cx| {
            let (result, managers) = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                this.managers = managers;
                match result {
                    Ok(tools) => {
                        this.tools = Some(tools);
                        this.error = None;
                    }
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn toggle(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.open.remove(id) {
            self.open.insert(id.to_string());
        }
        cx.notify();
    }

    fn toggle_path(&mut self, cx: &mut Context<Self>) {
        self.path = match self.path {
            Some(_) => None,
            None => Some(self.service.path_entries()),
        };
        cx.notify();
    }

    fn toggle_vars(&mut self, cx: &mut Context<Self>) {
        self.vars = match self.vars {
            Some(_) => None,
            None => Some(self.service.system_vars()),
        };
        cx.notify();
    }

    /// The version managers: their folder, and the versions of each tool.
    fn managers_section(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let p = cx.global::<Theme>().palette;
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(16.0))
                    .pt(px(16.0))
                    .pb(px(8.0))
                    .text_size(text_px(text::SM.size))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(t(&msg!("views-environments-managers"), cx)),
            )
            .child(
                div()
                    .id("env-managers")
                    .accessible(Role::List, t(&msg!("views-environments-managers"), cx))
                    .border_t_1()
                    .border_color(p.border)
                    .children(self.managers.iter().map(|m| {
                        div()
                            .id(SharedString::from(format!("env-manager-{}", m.id)))
                            .accessible(Role::ListItem, m.name)
                            .flex()
                            .items_start()
                            .gap(px(12.0))
                            .pl(px(44.0))
                            .pr(px(16.0))
                            .py(px(8.0))
                            .border_b_1()
                            .border_color(p.border)
                            .child(
                                div()
                                    .w(px(140.0))
                                    .flex_none()
                                    .text_size(text_px(text::SM.size))
                                    .child(m.name),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(6.0))
                                    .text_size(text_px(text::XS.size))
                                    .text_color(p.text_muted)
                                    .child(div().truncate().child(m.path.to_string_lossy().into_owned()))
                                    .when(m.held.is_empty(), |d| {
                                        d.child(t(&msg!("views-environments-noVersions"), cx))
                                    })
                                    .children(m.held.iter().map(|h| {
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(h.tool)
                                            .children(
                                                h.versions
                                                    .iter()
                                                    .map(|v| Badge::new(nexora_i18n::Text::data(v.clone()))),
                                            )
                                    })),
                            )
                    })),
            )
    }

    /// The variables of the system, on demand.
    fn vars_section(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let p = cx.global::<Theme>().palette;
        let shown = self.vars.is_some();
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(6.0))
            .px(px(16.0))
            .pb(px(12.0))
            .child(
                Button::new(
                    "env-vars",
                    if shown {
                        msg!("views-environments-hideVars")
                    } else {
                        msg!("views-environments-showVars")
                    },
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Secondary)
                .icon(if shown {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                })
                .on_click(cx.listener(|this, _, _, cx| this.toggle_vars(cx))),
            )
            .when_some(self.vars.clone(), |d, vars| {
                d.child(
                    div()
                        .px(px(8.0))
                        .text_size(text_px(text::XS.size))
                        .text_color(p.text_muted)
                        .child(t(&msg!("views-environments-varsHint"), cx)),
                )
                .children(vars.into_iter().enumerate().map(|(i, v)| {
                    div()
                        .id(("env-var", i))
                        .accessible(Role::ListItem, v.key.clone())
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(8.0))
                        .py(px(2.0))
                        .text_size(text_px(text::XS.size))
                        .font_family(nexora_ui::fonts::MONO)
                        .child(div().w(px(260.0)).flex_none().truncate().child(v.key))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(p.text_muted)
                                .child(v.shown),
                        )
                        .when(v.hidden, |d| {
                            d.child(
                                Icon::new(IconName::Lock)
                                    .size(IconSize::Xs)
                                    .color(p.text_faint)
                                    .label(msg!("views-environments-hidden")),
                            )
                        })
                }))
            })
    }

    #[allow(clippy::too_many_lines, reason = "a row and its installations")]
    fn row(&self, tool: &Detected, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.global::<Theme>().clone();
        let p = theme.palette;
        let Some(info) = nexora_environments::catalog::tool(&tool.id) else {
            return div().into_any_element();
        };
        let (tone, state) = state_text(tool);
        let open = self.open.contains(&tool.id);
        let many = tool.installs.len() > 1;
        let id = tool.id.clone();
        let path = tool
            .active()
            .map_or_else(String::new, |i| i.path.to_string_lossy().into_owned());
        let label = format!("{} {}", info.name, t(&state, cx));
        let docs = info.docs;
        div()
            .flex()
            .flex_col()
            .border_b_1()
            .border_color(p.border)
            .child(
                div()
                    .id(SharedString::from(format!("env-tool-{id}")))
                    .accessible(Role::ListItem, label)
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(16.0))
                    .py(px(8.0))
                    .when(!tool.installs.is_empty(), |d| {
                        d.cursor_pointer()
                            .hover(|s| s.bg(p.surface_hover))
                            .on_click(gpui_click(id.clone(), cx))
                    })
                    .child(
                        div()
                            .w(px(16.0))
                            .flex_none()
                            .when(!tool.installs.is_empty(), |d| {
                                d.child(
                                    Icon::new(if open {
                                        IconName::ChevronDown
                                    } else {
                                        IconName::ChevronRight
                                    })
                                    .size(IconSize::Sm)
                                    .color(p.text_muted),
                                )
                            }),
                    )
                    .child(
                        div()
                            .w(px(140.0))
                            .flex_none()
                            .text_size(text_px(text::SM.size))
                            .child(info.name),
                    )
                    .child(div().w(px(170.0)).flex_none().child(StatusText::new(tone, state)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(text_px(text::XS.size))
                            .text_color(p.text_muted)
                            .child(path),
                    )
                    .when(many, |d| {
                        d.child(Badge::new(msg!(
                            "views-environments-installs",
                            count = tool.installs.len()
                        )))
                    })
                    .when(tool.state != State::Installed, |d| {
                        d.child(
                            Button::new(
                                SharedString::from(format!("env-docs-{id}")),
                                msg!("views-environments-install"),
                            )
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .icon(IconName::ExternalLink)
                            .on_click(move |_, _, cx| cx.open_url(docs)),
                        )
                    }),
            )
            .when(open, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .pl(px(44.0))
                        .pr(px(16.0))
                        .pb(px(8.0))
                        .children(tool.installs.iter().enumerate().map(|(i, install)| {
                            let note = if install.store_alias {
                                Some((Tone::Warning, msg!("views-environments-aliasNote")))
                            } else if i == 0 {
                                Some((Tone::Accent, msg!("views-environments-active")))
                            } else {
                                None
                            };
                            let path = install.path.to_string_lossy().into_owned();
                            let label = match &note {
                                Some((_, m)) => format!("{path} {}", t(m, cx)),
                                None => path.clone(),
                            };
                            div()
                                .id(SharedString::from(format!("env-install-{id}-{i}")))
                                .accessible(Role::ListItem, label)
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(text_px(text::XS.size))
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .font_family(nexora_ui::fonts::MONO)
                                        .child(path),
                                )
                                .children(note.map(|(tone, m)| Badge::new(m).tone(tone)))
                        }))
                        .when_some(tool.error.clone(), |d, code| {
                            d.child(
                                div()
                                    .text_size(text_px(text::XS.size))
                                    .text_color(p.danger)
                                    .child(code),
                            )
                        }),
                )
            })
            .into_any_element()
    }

    fn path_section(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.global::<Theme>().clone();
        let p = theme.palette;
        let shown = self.path.is_some();
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(6.0))
            .px(px(16.0))
            .py(px(12.0))
            .child(
                Button::new(
                    "env-path",
                    if shown {
                        msg!("views-environments-hidePath")
                    } else {
                        msg!("views-environments-showPath")
                    },
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Secondary)
                .icon(if shown {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                })
                .on_click(cx.listener(|this, _, _, cx| this.toggle_path(cx))),
            )
            .when_some(self.path.clone(), |d, entries| {
                d.children(entries.into_iter().enumerate().map(|(i, e)| {
                    let path = e.path.to_string_lossy().into_owned();
                    div()
                        .id(("env-path-entry", i))
                        .accessible(Role::ListItem, path.clone())
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(8.0))
                        .py(px(2.0))
                        .rounded(px(radius::SM))
                        .text_size(text_px(text::XS.size))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_family(nexora_ui::fonts::MONO)
                                .when(e.missing, |d| d.text_color(p.text_muted))
                                .child(path),
                        )
                        .when(e.duplicate, |d| {
                            d.child(Badge::new(msg!("views-environments-duplicate")).tone(Tone::Warning))
                        })
                        .when(e.missing, |d| {
                            d.child(Badge::new(msg!("views-environments-notFound")).tone(Tone::Danger))
                        })
                }))
            })
    }
}

fn gpui_click(
    id: String,
    cx: &Context<EnvironmentsPage>,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static {
    cx.listener(move |this, _, _, cx| this.toggle(&id, cx))
}

impl Render for EnvironmentsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.global::<Theme>().palette;
        let refresh = IconButton::new(
            "env-refresh",
            IconName::RefreshCw,
            msg!("views-environments-refresh"),
        )
        .disabled(self.busy)
        .on_click(cx.listener(|this, _, _, cx| this.load(true, cx)));
        let rows: Vec<_> = self
            .tools
            .iter()
            .flatten()
            .map(|tool| self.row(tool, cx).into_any_element())
            .collect();
        let found = self
            .tools
            .iter()
            .flatten()
            .filter(|t| t.state == State::Installed)
            .count();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                ViewHeader::new(Page::Environments.icon(), Page::Environments.label())
                    .description(msg!("views-environments-description"))
                    .action(refresh),
            )
            .child(
                div()
                    .id("environments")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .when_some(self.error.as_ref(), |d, e| {
                        d.child(
                            div()
                                .id("env-error")
                                .accessible(Role::Alert, t(&Msg::error(e), cx))
                                .px(px(16.0))
                                .py(px(8.0))
                                .text_color(p.danger)
                                .child(t(&Msg::error(e), cx)),
                        )
                    })
                    .when(self.tools.is_none() && self.busy, |d| {
                        d.child(
                            div()
                                .p(px(24.0))
                                .flex()
                                .justify_center()
                                .child(Spinner::new().label(msg!("views-environments-reading"))),
                        )
                    })
                    .when(self.tools.as_ref().is_some_and(Vec::is_empty), |d| {
                        d.child(EmptyState::new(
                            IconName::FileKey,
                            msg!("views-environments-none"),
                        ))
                    })
                    .when(self.tools.is_some(), |d| {
                        d.child(
                            div()
                                .px(px(16.0))
                                .py(px(8.0))
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(text_px(text::XS.size))
                                .text_color(p.text_muted)
                                .child(t(
                                    &msg!("views-environments-summary", found = found, total = rows.len()),
                                    cx,
                                ))
                                .when(self.busy, |d| d.child(Spinner::new().size(IconSize::Sm))),
                        )
                        .child(
                            div()
                                .id("env-tools")
                                .accessible(Role::List, t(&msg!("views-environments-tools"), cx))
                                .border_t_1()
                                .border_color(p.border)
                                .children(rows),
                        )
                        .when(!self.managers.is_empty(), |d| d.child(self.managers_section(cx)))
                        .child(self.path_section(cx))
                        .child(self.vars_section(cx))
                    }),
            )
    }
}
