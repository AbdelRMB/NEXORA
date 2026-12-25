//! The parts of the main window drawn around the views: top bar, sidebar,
//! panels and status bar.

use gpui::{
    AnyElement, Axis, Context, Entity, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, ParentElement, Role, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder,
};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Speed, Theme, radius, text};
use nexora_widgets::feedback::EmptyState;
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::kbd::KbdSequence;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::splitter::{PanelSide, PanelState, Splitter};
use nexora_widgets::tech_icon::TechIcon;
use nexora_widgets::tooltip::tooltip;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use crate::commands::Action;
use crate::nav::{Page, ProjectTab, Route};
use crate::shell::{AppShortcuts, Shell};

/// The keys of a command's shortcut, as registered.
pub(crate) fn keys_of(id: &str, cx: &gpui::App) -> Option<String> {
    cx.try_global::<AppShortcuts>()
        .and_then(|s| s.0.get(id))
        .map(|s| s.keys.clone())
}

fn separator(theme: &Theme) -> impl IntoElement {
    div().w(px(1.0)).h(px(16.0)).mx(px(4.0)).bg(theme.palette.border)
}

impl Shell {
    fn listener_run(
        action: Action,
        cx: &mut Context<Self>,
    ) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static {
        cx.listener(move |this, _, window, cx| this.run(action, window, cx))
    }

    pub(crate) fn topbar(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        div()
            .id("topbar")
            .accessible(Role::Banner, t(&msg!("shell-breadcrumb"), cx))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .h(px(40.0))
            .px(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .bg(theme.palette.bg_subtle)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .child(
                                Button::new("workspace", self.workspace_title())
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::Sm)
                                    .icon(IconName::Layers)
                                    .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                                        this.open_workspaces(e.is_keyboard(), window, cx);
                                    })),
                            )
                            .child(self.workspace_menu.clone()),
                    )
                    .child(separator(&theme))
                    .child(self.breadcrumb(cx)),
            )
            .child(Self::palette_trigger(cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_end()
                    .gap(px(4.0))
                    .child(self.notifications.clone())
                    .child(separator(&theme))
                    .child(Self::panel_toggle(
                        "toggle-sidebar",
                        IconName::PanelLeft,
                        msg!("shell-panels-toggleSidebar"),
                        "layout.toggleSidebar",
                        Action::ToggleSidebar,
                        &self.panels.sidebar.clone(),
                        cx,
                    ))
                    .child(Self::panel_toggle(
                        "toggle-bottom",
                        IconName::PanelBottom,
                        msg!("shell-panels-toggleBottom"),
                        "layout.toggleBottomPanel",
                        Action::ToggleBottom,
                        &self.panels.bottom.clone(),
                        cx,
                    ))
                    .child(Self::panel_toggle(
                        "toggle-right",
                        IconName::PanelRight,
                        msg!("shell-panels-toggleRight"),
                        "layout.toggleRightPanel",
                        Action::ToggleRight,
                        &self.panels.right.clone(),
                        cx,
                    )),
            )
    }

    #[allow(clippy::too_many_arguments, reason = "one call per toggle, all fields differ")]
    fn panel_toggle(
        id: &'static str,
        icon: IconName,
        label: Msg,
        shortcut: &str,
        action: Action,
        state: &Entity<PanelState>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let open = !state.read(cx).is_collapsed();
        let mut button = IconButton::new(id, icon, label)
            .pressed(open)
            .on_click(Self::listener_run(action, cx));
        if let Some(keys) = keys_of(shortcut, cx) {
            button = button.shortcut(keys);
        }
        button
    }

    fn breadcrumb(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let mut crumbs: Vec<(gpui::SharedString, Option<Route>)> = self
            .route()
            .crumbs()
            .into_iter()
            .map(|(label, target)| (t(&label, cx), target))
            .collect();
        if let (Route::Project(id, _), Some(title)) = (self.route(), self.project_title())
            && let Some(at) = crumbs.len().checked_sub(1)
        {
            crumbs.insert(at, (title, Some(Route::Project(id, ProjectTab::Overview))));
        }
        let count = crumbs.len();
        div()
            .id("breadcrumb")
            .accessible(Role::Navigation, t(&msg!("shell-breadcrumb"), cx))
            .flex()
            .min_w_0()
            .items_center()
            .gap(px(4.0))
            .children(crumbs.into_iter().enumerate().map(|(i, (label, target))| {
                let last = i + 1 == count;
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .min_w_0()
                    .when(i > 0, |d| {
                        d.child(
                            Icon::new(IconName::ChevronRight)
                                .size(IconSize::Xs)
                                .color(theme.palette.text_faint),
                        )
                    })
                    .child(match target {
                        Some(route) if !last => div()
                            .id(("crumb", i))
                            .accessible(Role::Link, label.clone())
                            .tab_index(0)
                            .truncate()
                            .cursor_pointer()
                            .rounded(px(radius::SM))
                            .text_color(theme.palette.text_muted)
                            .hover(|s| s.text_color(theme.palette.text))
                            .focus_visible(|s| s.bg(theme.palette.surface_hover))
                            .child(label)
                            .on_click(Self::listener_run(Action::Go(route), cx))
                            .into_any_element(),
                        _ => div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(label)
                            .into_any_element(),
                    })
            }))
    }

    fn palette_trigger(cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let label = t(&msg!("shell-palette-trigger"), cx);
        div()
            .id("palette-trigger")
            .accessible(Role::Button, label.clone())
            .tab_index(0)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .w(px(360.0))
            .h(px(28.0))
            .px(px(8.0))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(theme.palette.border)
            .bg(theme.palette.bg)
            .text_color(theme.palette.text_faint)
            .cursor_pointer()
            .hover(|s| {
                s.border_color(theme.palette.border_strong)
                    .text_color(theme.palette.text_muted)
            })
            .focus_visible(|s| s.border_color(theme.accent.color))
            .child(Icon::new(IconName::Search).size(IconSize::Sm))
            .child(div().flex_1().truncate().child(label))
            .when_some(keys_of("palette.open", cx), |d, keys| {
                d.child(KbdSequence::new(keys))
            })
            .on_click(Self::listener_run(Action::Palette, cx))
    }

    /// Sidebar, main area, bottom and details panels.
    pub(crate) fn workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sidebar_state = self.panels.sidebar.clone();
        let bottom_state = self.panels.bottom.clone();
        let right_state = self.panels.right.clone();
        let collapsed = |s: &Entity<PanelState>, cx: &Context<Self>| s.read(cx).is_collapsed();
        let sidebar = self.sidebar(collapsed(&sidebar_state, cx), cx);
        let bottom = if collapsed(&bottom_state, cx) {
            div().into_any_element()
        } else {
            Self::panel_frame(
                "bottom-panel",
                IconName::SquareTerminal,
                &msg!("shell-panels-bottomTitle"),
                "layout.toggleBottomPanel",
                Action::ToggleBottom,
                div().size_full().min_h_0().child(self.terminal_panel.clone()),
                cx,
            )
        };
        let right = if collapsed(&right_state, cx) {
            div().into_any_element()
        } else {
            Self::panel_frame(
                "right-panel",
                IconName::PanelRight,
                &msg!("shell-panels-rightTitle"),
                "layout.toggleRightPanel",
                Action::ToggleRight,
                EmptyState::new(IconName::PanelRight, msg!("shell-panels-rightEmpty")),
                cx,
            )
        };
        let content = self.content(window, cx);
        Splitter::new(
            "split-sidebar",
            Axis::Horizontal,
            PanelSide::Start,
            &sidebar_state,
            msg!("shell-panels-toggleSidebar"),
            sidebar,
            Splitter::new(
                "split-right",
                Axis::Horizontal,
                PanelSide::End,
                &right_state,
                msg!("shell-panels-toggleRight"),
                right,
                Splitter::new(
                    "split-bottom",
                    Axis::Vertical,
                    PanelSide::End,
                    &bottom_state,
                    msg!("shell-panels-toggleBottom"),
                    bottom,
                    content,
                ),
            ),
        )
    }

    pub(crate) fn content(&self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let route = self.route();
        div()
            .id("content")
            .size_full()
            .overflow_hidden()
            .child(nexora_ui::motion::fade_in(
                div().size_full().child(self.view.clone()),
                gpui::SharedString::from(route.path()),
                Speed::Base,
                &theme,
            ))
    }

    fn sidebar(&self, collapsed: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let visible = self.layout().visible();
        let (settings, main): (Vec<Page>, Vec<Page>) =
            visible.into_iter().partition(|p| *p == Page::Settings);
        let pad = px(if collapsed { 6.0 } else { 8.0 });
        let links = |pages: Vec<Page>, cx: &mut Context<Self>| -> Vec<AnyElement> {
            pages
                .into_iter()
                .map(|page| self.sidebar_link(page, collapsed, cx))
                .collect()
        };
        let (main, soon): (Vec<Page>, Vec<Page>) = main.into_iter().partition(|p| p.available());
        let main = links(main, cx);
        let soon = links(soon, cx);
        let soon = (!soon.is_empty()).then(|| {
            sidebar_group(
                "sidebar-soon",
                &msg!("shell-sidebar-soon"),
                collapsed,
                soon,
                &theme,
                cx,
            )
        });
        let settings = links(settings, cx);
        let favorites = self.sidebar_favorites(collapsed, cx);
        div()
            .id("sidebar")
            .accessible(Role::Navigation, t(&msg!("shell-sidebar-label"), cx))
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .py(px(8.0))
            .bg(theme.palette.bg_subtle)
            .child(
                div()
                    .id("sidebar-main")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(pad)
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .children(main)
                    .children(favorites)
                    .children(soon)
                    .scrollbar(),
            )
            .child(div().px(pad).flex().flex_col().gap(px(2.0)).children(settings))
            .into_any_element()
    }

    /// The favorite projects, under the entries; nothing without favorites.
    fn sidebar_favorites(&self, collapsed: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.favorites.is_empty() {
            return None;
        }
        let theme = cx.global::<Theme>().clone();
        let current = match self.route() {
            Route::Project(id, _) => Some(id),
            _ => None,
        };
        let links = self.favorites.clone().into_iter().enumerate().map(|(i, p)| {
            let active = current == Some(p.id);
            let glyph = if p.language.is_empty() {
                Icon::new(IconName::FolderGit2)
                    .size(IconSize::Md)
                    .into_any_element()
            } else {
                TechIcon::new(p.language.clone())
                    .size(IconSize::Md)
                    .into_any_element()
            };
            let id = p.id.to_string();
            let services = self.services().clone();
            div()
                .id(("favorite", i))
                .accessible(Role::Link, p.title.clone())
                .aria_selected(active)
                .tab_index(0)
                .flex()
                .items_center()
                .gap(px(8.0))
                .h(px(32.0))
                .rounded(px(radius::MD))
                .cursor_pointer()
                .text_size(text_px(text::SM.size))
                .map(|d| {
                    if collapsed {
                        d.justify_center()
                    } else {
                        d.px(px(8.0))
                    }
                })
                .map(|d| {
                    if active {
                        d.bg(theme.palette.surface)
                            .text_color(theme.palette.text)
                            .font_weight(FontWeight::MEDIUM)
                    } else {
                        d.text_color(theme.palette.text_muted)
                    }
                })
                .hover(|s| s.bg(theme.palette.surface_hover).text_color(theme.palette.text))
                .focus_visible(|s| s.border_1().border_color(theme.accent.color))
                .child(glyph)
                .when(!collapsed, |d| {
                    d.child(div().flex_1().truncate().child(p.title.clone()))
                })
                .when(collapsed, |d| {
                    d.tooltip(tooltip(Text::data(p.title.clone()), None))
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(route) = crate::views::projects::project::route_of(&services, &id) {
                        this.navigate(route, window, cx);
                    }
                }))
        });
        let links: Vec<AnyElement> = links.map(IntoElement::into_any_element).collect();
        Some(sidebar_group(
            "sidebar-favorites",
            &msg!("projects-favorites-title"),
            collapsed,
            links,
            &theme,
            cx,
        ))
    }

    fn sidebar_link(&self, page: Page, collapsed: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let label = t(&page.label(), cx);
        let active = self.route().page() == page;
        let shortcut = keys_of(&format!("nav.{}", page.id()), cx);
        div()
            .id(("nav", page as usize))
            .accessible(Role::Link, label.clone())
            .aria_selected(active)
            .tab_index(0)
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(32.0))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .text_size(text_px(text::SM.size))
            .map(|d| {
                if collapsed {
                    d.justify_center()
                } else {
                    d.px(px(8.0))
                }
            })
            .map(|d| {
                if active {
                    d.bg(theme.palette.surface)
                        .text_color(theme.palette.text)
                        .font_weight(FontWeight::MEDIUM)
                } else if page.available() {
                    d.text_color(theme.palette.text_muted)
                } else {
                    d.text_color(theme.palette.text_faint)
                }
            })
            .hover(|s| s.bg(theme.palette.surface_hover).text_color(theme.palette.text))
            .focus_visible(|s| s.border_1().border_color(theme.accent.color))
            .child(Icon::new(page.icon()).size(IconSize::Md))
            .when(!collapsed, |d| {
                d.child(div().flex_1().truncate().child(label.clone()))
            })
            .when(collapsed, |d| {
                d.tooltip(tooltip(page.label(), shortcut.as_deref()))
            })
            .on_click(Self::listener_run(Action::Go(Route::of(page)), cx))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_nav_menu(page, e.position, window, cx);
                }),
            )
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, window, cx| {
                let k = &e.keystroke;
                if k.key == "menu" || (k.key == "f10" && k.modifiers.shift) {
                    cx.stop_propagation();
                    let position = window.mouse_position();
                    this.open_nav_menu(page, position, window, cx);
                }
            }))
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments, reason = "one call per panel, all fields differ")]
    fn panel_frame(
        id: &'static str,
        icon: IconName,
        title: &Msg,
        shortcut: &str,
        action: Action,
        content: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let mut close = IconButton::new((id, 1_usize), IconName::X, msg!("shell-panels-close"))
            .size(ButtonSize::Xs)
            .on_click(Self::listener_run(action, cx));
        if let Some(keys) = keys_of(shortcut, cx) {
            close = close.shortcut(keys);
        }
        div()
            .id(id)
            .accessible(Role::Region, t(title, cx))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.palette.bg_subtle)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(32.0))
                    .pl(px(12.0))
                    .pr(px(4.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .child(Icon::new(icon).size(IconSize::Sm).color(theme.palette.text_muted))
                    .child(
                        div()
                            .flex_1()
                            .text_size(text_px(text::XS.size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.palette.text_muted)
                            .child(t(title, cx)),
                    )
                    .child(close),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .child(content),
            )
            .into_any_element()
    }

    pub(crate) fn status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let pending = cx
            .try_global::<AppShortcuts>()
            .map(|s| s.0.pending_keys().join(" "))
            .filter(|keys| !keys.is_empty());
        let running = self
            .services()
            .terminals
            .list()
            .iter()
            .filter(|s| s.exit_code().is_none())
            .count();
        div()
            .id("status-bar")
            .accessible(Role::ContentInfo, t(&msg!("shell-statusBar-label"), cx))
            .flex()
            .flex_none()
            .items_center()
            .h(px(24.0))
            .border_t_1()
            .border_color(theme.palette.border)
            .bg(theme.palette.bg_subtle)
            .text_size(text_px(text::XS2.size))
            .child(status_item(
                IconName::GitBranch,
                &msg!("shell-statusBar-noProject").into(),
                true,
                &theme,
                cx,
            ))
            .child(status_item(
                IconName::SquareTerminal,
                &msg!("shell-statusBar-terminals", count = running).into(),
                false,
                &theme,
                cx,
            ))
            .child(self.discovery_status.clone())
            .child(self.github_status.clone())
            .child(self.update_status.clone())
            .child(self.jobs.clone())
            .child(div().flex_1())
            .when_some(pending, |d, keys| {
                d.child(div().px(px(8.0)).child(KbdSequence::new(keys)))
            })
            .child(self.resource_status.clone())
    }
}

/// A titled group of sidebar entries, set apart from the ones above it.
fn sidebar_group(
    id: &'static str,
    title: &Msg,
    collapsed: bool,
    links: Vec<AnyElement>,
    theme: &Theme,
    cx: &gpui::App,
) -> AnyElement {
    let title = t(title, cx);
    div()
        .id(id)
        .accessible(Role::Group, title.clone())
        .mt(px(if collapsed { 8.0 } else { 20.0 }))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .map(|d| {
            if collapsed {
                d.child(div().mx(px(4.0)).mb(px(4.0)).h(px(1.0)).bg(theme.palette.border))
            } else {
                d.child(
                    div()
                        .px(px(8.0))
                        .mb(px(4.0))
                        .text_size(text_px(text::XS.size))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.palette.text_faint)
                        .child(title),
                )
            }
        })
        .children(links)
        .into_any_element()
}

fn status_item(icon: IconName, label: &Text, faint: bool, theme: &Theme, cx: &gpui::App) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .h_full()
        .px(px(8.0))
        .text_color(if faint {
            theme.palette.text_faint
        } else {
            theme.palette.text_muted
        })
        .child(Icon::new(icon).size(IconSize::Xs))
        .child(nexora_ui::i18n::text(label, cx))
}
