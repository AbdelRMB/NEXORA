//! The details of an extension, and what can be done with it.

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder,
};
use nexora_i18n::{Msg, Text, msg};
use nexora_plugins::{Extension, JournalEntry, Origin, Permission, Point, State};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::feedback::{Badge, Tone};
use nexora_widgets::icon::IconSize;
use nexora_widgets::scroll::Scrollable;
use nexora_widgets::{Button, ButtonSize, ButtonVariant};

use super::list::tile;
use super::{
    ExtensionsView, Item, added, complain, entries, event_label, page_of, permission_label, point_label,
    rating_label, title_of,
};
use crate::nav::{Route, SettingsSection};

/// Width of the details.
const WIDTH: f32 = 760.0;

impl ExtensionsView {
    pub(super) fn detail(&self, item: &Item, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let journal = self.open.as_ref().map_or(&[][..], |(_, j)| j.as_slice());
        let own = item.here.as_ref().is_some_and(|e| e.origin == Origin::Installed);
        let from = if own || item.here.is_none() {
            item.listed
                .is_some()
                .then(|| msg!("views-extensions-fromCatalogue"))
                .or_else(|| Some(msg!("views-extensions-added")))
        } else {
            Some(msg!("views-extensions-included"))
        };
        let state = item.here.as_ref().and_then(|e| match e.state {
            State::Disabled if own => Some((msg!("views-extensions-off"), Tone::Neutral)),
            State::Enabled | State::Disabled => None,
            State::Incompatible => Some((msg!("views-extensions-incompatible"), Tone::Warning)),
            State::Failed => Some((msg!("views-extensions-failed"), Tone::Danger)),
        });
        let about = match &item.here {
            Some(e) => Self::details(e, journal, cx),
            None => Self::asked(item, cx),
        };
        let by = msg!(
            "views-extensions-by",
            author = item.author.to_string(),
            version = item.version.clone()
        );
        div()
            .id("extension-detail")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .p(px(24.0))
                    .max_w(px(WIDTH))
                    .flex()
                    .flex_col()
                    .gap(px(20.0))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(16.0))
                            .child(tile(item.icon, 56.0, IconSize::Lg, &theme))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .text_size(text_px(text::XL.size))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(item.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .items_center()
                                            .gap(px(8.0))
                                            .text_size(text_px(text::SM.size))
                                            .text_color(theme.palette.text_muted)
                                            .child(t(&by, cx))
                                            .children(item.listed.as_ref().and_then(|l| l.rating).map(|r| {
                                                let rating = t(&rating_label(r, cx), cx);
                                                div()
                                                    .id("extension-rating")
                                                    .accessible(Role::Label, rating.clone())
                                                    .child(rating)
                                            }))
                                            .children(from.map(Badge::new))
                                            .children(
                                                state.map(|(label, tone)| Badge::new(label).tone(tone)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .pt(px(8.0))
                                            .flex()
                                            .flex_wrap()
                                            .gap(px(8.0))
                                            .children(self.install_button("detail", item, cx))
                                            .children(self.buttons(item, cx)),
                                    ),
                            ),
                    )
                    .child(div().child(item.about.clone()))
                    .child(div().h(px(1.0)).bg(theme.palette.border))
                    .child(about),
            )
            .scrollbar()
            .into_any_element()
    }

    /// What can be done with an extension that is installed.
    fn buttons(&self, item: &Item, cx: &Context<Self>) -> Vec<Button> {
        let Some(e) = item.here.as_ref().filter(|_| item.installed) else {
            return Vec::new();
        };
        let on = e.state == State::Enabled;
        let mut buttons = if on { self.places(e, cx) } else { Vec::new() };
        if e.origin == Origin::Installed {
            let wanted = e.clone();
            if on {
                buttons.push(
                    Button::new("extension-off", msg!("views-extensions-offConfirm")).on_click(
                        cx.listener(move |this, _, _, cx| this.set(&wanted.manifest.id, false, cx)),
                    ),
                );
            } else if e.state != State::Incompatible {
                buttons.push(
                    Button::new("extension-on", msg!("views-extensions-turnOn"))
                        .on_click(cx.listener(move |this, _, window, cx| this.turn_on(&wanted, window, cx))),
                );
            }
        } else if !on {
            let id = item.id.clone();
            buttons.push(
                Button::new("extension-on", msg!("views-extensions-turnOn"))
                    .on_click(cx.listener(move |this, _, _, cx| this.set(&id, true, cx))),
            );
        }
        let (wanted, own) = (item.clone(), e.origin == Origin::Installed);
        buttons.push(
            Button::new("extension-remove", msg!("views-extensions-remove"))
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(move |this, _, window, cx| {
                    if own {
                        this.ask_removal(wanted.id.clone(), wanted.name.to_string(), window, cx);
                    } else {
                        this.ask_module_removal(&wanted, window, cx);
                    }
                })),
        );
        buttons.into_iter().map(|b| b.size(ButtonSize::Sm)).collect()
    }

    /// The pages, the commands and the settings of an extension that is on.
    fn places(&self, e: &Extension, cx: &Context<Self>) -> Vec<Button> {
        let mut buttons = Vec::new();
        let go = |id: &'static str, label: Msg, route: Route| {
            let shell = self.shell.clone();
            Button::new(id, label).on_click(move |_, window, cx| {
                let _ = shell.update(cx, |s, cx| s.navigate(route, window, cx));
            })
        };
        if e.origin == Origin::Installed {
            for (n, entry) in entries(&e.manifest).into_iter().enumerate() {
                let key = entry.key();
                let title = Text::data(title_of(&e.manifest, &entry.id, cx));
                buttons.push(
                    Button::new(("extension-entry", n), title)
                        .on_click(cx.listener(move |this, _, window, cx| this.open_entry(key, window, cx))),
                );
            }
        } else if let Some(page) = page_of(&e.manifest) {
            buttons.push(go(
                "extension-open",
                msg!("views-extensions-open"),
                Route::of(page),
            ));
        }
        let mut settings = e.manifest.contributes.settings.iter();
        let section = settings.find_map(|s| SettingsSection::ALL.into_iter().find(|x| x.id() == s));
        if let Some(section) = section {
            buttons.push(go(
                "extension-settings",
                msg!("views-extensions-settings"),
                Route::Settings(section),
            ));
        }
        buttons
    }

    /// What an extension that is not installed asks for.
    fn asked(item: &Item, cx: &Context<Self>) -> AnyElement {
        let permissions = item.listed.iter().flat_map(|l| &l.permissions);
        let mut lines: Vec<String> = permissions
            .map(|p| match p.parse::<Permission>() {
                Ok(known) => t(&permission_label(&known), cx).to_string(),
                Err(_) => p.clone(),
            })
            .collect();
        if lines.is_empty() {
            lines.push(t(&msg!("views-extensions-asksNothing"), cx).to_string());
        }
        block(&msg!("views-extensions-canTitle"), lines, cx).into_any_element()
    }

    fn details(e: &Extension, journal: &[JournalEntry], cx: &Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let lang = nexora_ui::i18n::language(cx);
        let adds = Point::ALL
            .into_iter()
            .filter_map(|point| {
                let names = added(&e.manifest, point, cx);
                (!names.is_empty()).then(|| {
                    t(
                        &Msg::dynamic(
                            nexora_i18n::msg_prefix!("views-extensions-adds-"),
                            point_label(point),
                        )
                        .arg("names", names.join(", ")),
                        cx,
                    )
                    .to_string()
                })
            })
            .collect();
        let can = e
            .manifest
            .permissions
            .iter()
            .map(|p| t(&permission_label(p), cx).to_string())
            .collect();
        let now = nexora_widgets::data::now_millis();
        let events: Vec<String> = journal
            .iter()
            .take(5)
            .map(|j| {
                t(
                    &msg!(
                        "views-extensions-eventLine",
                        event = t(&event_label(j, cx), cx).to_string(),
                        when = nexora_i18n::format::relative(j.at, now, lang)
                    ),
                    cx,
                )
                .to_string()
            })
            .collect();
        div()
            .flex()
            .flex_wrap()
            .gap_x(px(32.0))
            .gap_y(px(12.0))
            .text_size(text_px(text::SM.size))
            .text_color(theme.palette.text_muted)
            .child(block(&msg!("views-extensions-addsTitle"), adds, cx))
            .child(block(&msg!("views-extensions-canTitle"), can, cx))
            .when(!events.is_empty(), |d| {
                d.child(block(&msg!("views-extensions-journalTitle"), events, cx))
            })
            .when(e.origin == Origin::Installed && !e.granted.is_empty(), |d| {
                d.child(Self::given(e, cx))
            })
            .into_any_element()
    }

    /// The permissions given to an extension the user added, to take back.
    fn given(e: &Extension, cx: &Context<Self>) -> AnyElement {
        div()
            .w_full()
            .ml(px(-8.0))
            .flex()
            .flex_wrap()
            .gap(px(4.0))
            .children(e.granted.iter().enumerate().map(|(n, permission)| {
                let (id, taken) = (e.manifest.id.clone(), permission.clone());
                let name = t(&permission_label(permission), cx).to_string();
                Button::new(
                    ("extension-revoke", n),
                    msg!("views-extensions-revoke", permission = name),
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Err(e) = this.services.extensions.revoke(&id, &taken) {
                        complain(&e, cx);
                    }
                }))
            }))
            .into_any_element()
    }
}

/// A title and the lines under it.
fn block(title: &Msg, lines: Vec<String>, cx: &gpui::App) -> gpui::Div {
    let theme = cx.global::<Theme>();
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(240.0))
        .gap(px(4.0))
        .text_size(text_px(text::SM.size))
        .text_color(theme.palette.text_muted)
        .child(div().text_color(theme.palette.text_faint).child(t(title, cx)))
        .children(lines.into_iter().map(|l| div().child(SharedString::from(l))))
}
