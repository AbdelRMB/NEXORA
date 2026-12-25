//! The list of the extensions, installed ones first.

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder,
};
use nexora_i18n::{Msg, msg};
use nexora_plugins::State;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::feedback::{Badge, Spinner, Tone};
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::scroll::Scrollable;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use super::{ExtensionsView, Item, Remote};

impl ExtensionsView {
    pub(super) fn side(&self, items: &[Item], cx: &mut Context<Self>) -> AnyElement {
        let words = self.search.read(cx).text(cx).trim().to_lowercase();
        let found: Vec<&Item> = items.iter().filter(|i| i.matches(&words)).collect();
        let part = |installed: bool| -> Vec<&Item> {
            found
                .iter()
                .copied()
                .filter(|i| i.installed == installed)
                .collect()
        };
        let (installed, others) = (part(true), part(false));
        let parts = [
            (
                msg!("views-extensions-partInstalled", count = installed.len()),
                installed,
            ),
            (
                msg!("views-extensions-partAvailable", count = others.len()),
                others,
            ),
        ];
        let nothing = found.is_empty() && !matches!(self.remote, Remote::Reading);
        let theme = cx.global::<Theme>().clone();
        let lists: Vec<AnyElement> = parts
            .into_iter()
            .filter(|(_, items)| !items.is_empty())
            .map(|(title, items)| {
                let rows: Vec<AnyElement> = items.into_iter().map(|i| self.row(i, cx)).collect();
                part_of(&title, rows, cx)
            })
            .collect();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().p(px(12.0)).pb(px(8.0)).child(self.search.clone()))
            .child(
                div()
                    .id("extensions-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .px(px(8.0))
                            .pb(px(12.0))
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .children(lists)
                            .when(nothing, |d| {
                                d.child(
                                    div()
                                        .px(px(8.0))
                                        .text_size(text_px(text::SM.size))
                                        .text_color(theme.palette.text_muted)
                                        .child(t(&msg!("views-extensions-nothing"), cx)),
                                )
                            })
                            .children(self.remote_state(cx)),
                    )
                    .scrollbar(),
            )
            .into_any_element()
    }

    /// Why the extensions of the catalogue are not there.
    fn remote_state(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let theme = cx.global::<Theme>().clone();
        let line = div()
            .px(px(8.0))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.0))
            .text_size(text_px(text::SM.size))
            .text_color(theme.palette.text_muted);
        match &self.remote {
            Remote::Absent | Remote::Ready(_) => None,
            Remote::Reading => Some(
                line.child(Spinner::new().label(msg!("views-extensions-loading")))
                    .into_any_element(),
            ),
            Remote::Failed(e) => Some(
                line.child(t(&msg!("views-extensions-offline"), cx))
                    .child(t(&Msg::error(e), cx))
                    .child(
                        Button::new("extensions-retry", msg!("ui-errorState-retry"))
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|this, _, _, cx| this.read_catalogue(true, cx))),
                    )
                    .into_any_element(),
            ),
        }
    }

    fn row(&self, item: &Item, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let p = theme.palette;
        let chosen = self.open.as_ref().is_some_and(|(id, _)| *id == item.id);
        let id = item.id.clone();
        let state = item.here.as_ref().filter(|_| item.installed).map(|e| e.state);
        let badge = match state {
            Some(State::Disabled) => Some((msg!("views-extensions-off"), Tone::Neutral)),
            Some(State::Incompatible) => Some((msg!("views-extensions-incompatible"), Tone::Warning)),
            Some(State::Failed) => Some((msg!("views-extensions-failed"), Tone::Danger)),
            _ => None,
        };
        div()
            .id(SharedString::from(format!("extension-{}", item.id)))
            .accessible(Role::ListItem, item.name.clone())
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(8.0))
            .py(px(6.0))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .hover(move |s| s.bg(p.surface_hover))
            .when(chosen, |d| d.bg(p.surface_hover))
            .on_click(cx.listener(move |this, _, _, cx| this.show(&id, cx)))
            .child(tile(item.icon, 32.0, IconSize::Md, &theme))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(item.name.clone()),
                            )
                            .children(badge.map(|(label, tone)| Badge::new(label).tone(tone))),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(text_px(text::SM.size))
                            .text_color(p.text_muted)
                            .child(item.about.clone()),
                    ),
            )
            .children(
                self.install_button("row", item, cx)
                    .map(|b| div().flex_none().child(b.variant(ButtonVariant::Secondary))),
            )
            .into_any_element()
    }

    /// Installs or updates `item`, when there is something to install;
    /// `place`: where the button is.
    pub(super) fn install_button(&self, place: &str, item: &Item, cx: &Context<Self>) -> Option<Button> {
        let newer = item.newer().is_some();
        if item.installed && !newer {
            return None;
        }
        let (label, name) = if newer {
            (
                msg!("views-extensions-update"),
                msg!("views-extensions-updateName", name = item.name.to_string()),
            )
        } else {
            (
                msg!("views-extensions-installConfirm"),
                msg!("views-extensions-installName", name = item.name.to_string()),
            )
        };
        let wanted = item.clone();
        let button = Button::new(
            SharedString::from(format!("extension-{place}-install-{}", item.id)),
            label,
        )
        .accessible_name(name)
        .size(ButtonSize::Sm)
        .variant(ButtonVariant::Primary)
        .loading(self.fetching.as_ref() == Some(&item.id))
        .disabled(self.fetching.is_some())
        .on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            this.install(&wanted, window, cx);
        }));
        Some(button)
    }
}

fn part_of(title: &Msg, rows: Vec<AnyElement>, cx: &gpui::App) -> AnyElement {
    let theme = cx.global::<Theme>();
    let name = t(title, cx);
    div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .px(px(8.0))
                .py(px(4.0))
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_faint)
                .child(name.clone()),
        )
        .child(
            div()
                .id(name.clone())
                .accessible(Role::List, name)
                .flex()
                .flex_col()
                .gap(px(2.0))
                .children(rows),
        )
        .into_any_element()
}

/// The icon of an extension, on a tile.
pub(super) fn tile(icon: IconName, width: f32, size: IconSize, theme: &Theme) -> AnyElement {
    div()
        .size(px(width))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(radius::MD))
        .border_1()
        .border_color(theme.palette.border)
        .bg(theme.palette.bg_subtle)
        .child(Icon::new(icon).size(size))
        .into_any_element()
}
