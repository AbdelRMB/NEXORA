//! The main window inside a project: its own sidebar, the project switcher
//! of the top bar, and the way back to the global view. Nothing stops when
//! the window goes elsewhere: the terminals live in the application.

use gpui::{
    AnyElement, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};
use nexora_i18n::{Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};
use uuid::Uuid;

use crate::chrome::{keys_of, project_glyph, separator, sidebar_entry};
use crate::commands::Action;
use crate::extensions;
use crate::nav::{ProjectTab, Route};
use crate::shell::{Pinned, Shell};

/// The entries of the project switcher: the favorites, then the others
/// opened lately; the project shown is checked.
fn switch_entries(
    favorites: &[Pinned],
    recent: &[Pinned],
    shown: Option<Uuid>,
    search_keys: Option<String>,
) -> Vec<MenuEntry> {
    let entry = |p: &Pinned| {
        let icon = if shown == Some(p.id) {
            IconName::Check
        } else {
            IconName::FolderGit2
        };
        MenuEntry::Item(MenuItem::new(p.id.to_string(), Text::data(p.title.clone())).icon(icon))
    };
    let others: Vec<&Pinned> = recent
        .iter()
        .filter(|p| favorites.iter().all(|f| f.id != p.id))
        .collect();
    let mut entries = Vec::new();
    if !favorites.is_empty() {
        entries.push(MenuEntry::Label(msg!("projects-favorites-title").into()));
        entries.extend(favorites.iter().map(entry));
    }
    if !others.is_empty() {
        entries.push(MenuEntry::Label(msg!("shell-project-recent").into()));
        entries.extend(others.into_iter().map(entry));
    }
    if !entries.is_empty() {
        entries.push(MenuEntry::Separator);
    }
    let mut search = MenuItem::new("search", msg!("shell-project-search")).icon(IconName::Search);
    if let Some(keys) = search_keys {
        search = search.shortcut(keys);
    }
    entries.push(MenuEntry::Item(search));
    entries.push(MenuEntry::Item(
        MenuItem::new("global", msg!("shell-project-global")).icon(IconName::ArrowLeft),
    ));
    entries
}

impl Shell {
    fn project_name(&self) -> gpui::SharedString {
        self.project_title().unwrap_or_default()
    }

    /// The left of the top bar inside a project: back to the global view,
    /// the project, and what is shown of it.
    pub(crate) fn project_place(&self, _: Uuid, tab: ProjectTab, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let name = self.project_name();
        div()
            .id("project-place")
            .accessible(Role::Navigation, t(&msg!("shell-breadcrumb"), cx))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(8.0))
            .child(
                Button::new("global-view", msg!("shell-project-global"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(IconName::ArrowLeft)
                    .tooltip(msg!("shell-project-globalHint"))
                    .on_click(cx.listener(|this, _, window, cx| this.go_global(window, cx))),
            )
            .child(separator(&theme))
            .child(
                div()
                    .min_w_0()
                    .child(
                        Button::new("switch-project", Text::data(name.to_string()))
                            .variant(ButtonVariant::Secondary)
                            .size(ButtonSize::Sm)
                            .icon(IconName::FolderGit2)
                            .trailing_icon(IconName::ChevronDown)
                            .accessible_name(msg!("shell-project-switch", name = name.to_string()))
                            .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                                this.open_project_menu(e.is_keyboard(), window, cx);
                            })),
                    )
                    .child(self.project_menu.clone()),
            )
            .child(
                Icon::new(IconName::ChevronRight)
                    .size(IconSize::Xs)
                    .color(theme.palette.text_faint),
            )
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(t(&tab.label(), cx)),
            )
    }

    fn open_project_menu(&mut self, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let shown = match self.route() {
            Route::Project(id, _) => Some(id),
            _ => None,
        };
        let entries = switch_entries(&self.favorites, &self.recent, shown, keys_of("projects.goTo", cx));
        self.project_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_below(keyboard, window, cx);
        });
    }

    pub(crate) fn on_project_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match chosen.0.as_ref() {
            "search" => self.run(Action::GoToProject, window, cx),
            "global" => self.go_global(window, cx),
            id => {
                let shown = matches!(self.route(), Route::Project(p, _) if p.to_string() == id);
                if !shown && let Some(route) = crate::views::projects::project::route_of(self.services(), id)
                {
                    self.navigate(route, window, cx);
                }
            }
        }
    }

    /// The sidebar of a project: its parts, in place of the pages.
    pub(crate) fn project_sidebar(
        &self,
        (id, current): (Uuid, ProjectTab),
        collapsed: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let name = self.project_name();
        let language = self
            .favorites
            .iter()
            .chain(&self.recent)
            .find(|p| p.id == id)
            .map_or_default(|p| p.language.clone());
        let pad = px(if collapsed { 6.0 } else { 8.0 });
        let link = |tab: ProjectTab, cx: &mut Context<Self>| {
            sidebar_entry(
                ("project-nav", tab as usize),
                Icon::new(tab.icon()).size(IconSize::Md).into_any_element(),
                (t(&tab.label(), cx), None),
                tab == current,
                collapsed,
                &theme,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.navigate(Route::Project(id, tab), window, cx);
            }))
            .into_any_element()
        };
        let mut links = Vec::new();
        for tab in ProjectTab::ALL {
            if tab != ProjectTab::Settings && (tab == current || extensions::has_tab(tab, cx)) {
                links.push(link(tab, cx));
            }
        }
        let settings = link(ProjectTab::Settings, cx);
        div()
            .id("project-sidebar")
            .accessible(
                Role::Navigation,
                t(&msg!("shell-project-sidebar", name = name.to_string()), cx),
            )
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .py(px(8.0))
            .bg(theme.palette.bg_subtle)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(32.0))
                    .px(pad)
                    .mb(px(8.0))
                    .map(|d| {
                        if collapsed {
                            d.justify_center()
                        } else {
                            d.pl(px(16.0))
                        }
                    })
                    .child(project_glyph(&language))
                    .when(!collapsed, |d| {
                        d.child(
                            div()
                                .flex_1()
                                .truncate()
                                .text_size(text_px(text::SM.size))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name),
                        )
                    }),
            )
            .child(
                div()
                    .id("project-sidebar-main")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(pad)
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .children(links)
                    .scrollbar(),
            )
            .child(div().px(pad).flex().flex_col().child(settings))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pinned(id: u128, title: &str) -> Pinned {
        Pinned {
            id: Uuid::from_u128(id),
            title: title.into(),
            language: String::new(),
        }
    }

    #[test]
    fn a_favorite_is_offered_once() {
        let entries = switch_entries(
            &[pinned(1, "one")],
            &[pinned(1, "one"), pinned(2, "two")],
            Some(Uuid::from_u128(2)),
            None,
        );
        let ids: Vec<String> = entries
            .iter()
            .filter_map(|e| match e {
                MenuEntry::Item(i) => Some(i.id.to_string()),
                _ => None,
            })
            .collect();
        assert_eq!(
            ids,
            [
                Uuid::from_u128(1).to_string(),
                Uuid::from_u128(2).to_string(),
                "search".into(),
                "global".into()
            ]
        );
    }
}
