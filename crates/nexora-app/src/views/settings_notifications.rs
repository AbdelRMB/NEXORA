//! Settings › Notifications: how each category is announced, one line per
//! category and one box per channel. The rest of the section (Windows, do
//! not disturb, quiet hours) is drawn from the registry.

use std::sync::Arc;

use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString, Styled,
    Window, div, prelude::FluentBuilder,
};
use nexora_core::events::SETTINGS_CHANGED;
use nexora_i18n::{Msg, msg};
use nexora_settings::Registry;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::Checkbox;
use nexora_widgets::toast::{ToastOptions, Toasts};

use crate::notifications::{Category, Channels};

/// A channel: its identifier, its name, and its switch.
type Channel = (&'static str, Msg, fn(&mut Channels) -> &mut bool);

fn channels() -> [Channel; 4] {
    [
        ("toast", msg!("settings-notifications-toast"), |c| &mut c.toast),
        ("center", msg!("settings-notifications-center"), |c| &mut c.center),
        ("system", msg!("settings-notifications-system"), |c| &mut c.system),
        ("sound", msg!("settings-notifications-sound"), |c| &mut c.sound),
    ]
}

/// The table of the categories.
pub struct NotificationSettings {
    settings: Arc<Registry>,
}

impl std::fmt::Debug for NotificationSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NotificationSettings").finish_non_exhaustive()
    }
}

impl NotificationSettings {
    /// The table, over `settings`.
    pub fn new(settings: Arc<Registry>, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[SETTINGS_CHANGED], |_: &mut Self, _, cx| cx.notify());
        Self { settings }
    }

    fn set(&self, category: Category, channels: Channels, cx: &mut Context<Self>) {
        let value = serde_json::json!(channels.to_setting());
        if let Err(e) = self.settings.set(&[(category.setting(), value)]) {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
        cx.notify();
    }
}

impl Render for NotificationSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let rows = Category::ALL.into_iter().enumerate().map(|(i, category)| {
            let current = Channels::parse(&self.settings.string(category.setting()));
            let name = t(&category.label(), cx);
            div()
                .id(SharedString::from(format!("notify-{}", category.as_str())))
                .accessible(Role::Group, name.clone())
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(16.0))
                .when(i > 0, |d| {
                    d.mt(px(12.0))
                        .pt(px(12.0))
                        .border_t_1()
                        .border_color(theme.palette.border)
                })
                .child(
                    div()
                        .w(px(150.0))
                        .text_size(text_px(text::SM.size))
                        .font_weight(FontWeight::MEDIUM)
                        .child(name),
                )
                .children(channels().into_iter().map(|(id, label, field)| {
                    let on = *field(&mut current.clone());
                    let this = cx.entity().downgrade();
                    Checkbox::new(
                        SharedString::from(format!("notify-{}-{id}", category.as_str())),
                        label,
                        on,
                    )
                    .on_change(move |on, _, cx| {
                        let mut changed = current;
                        *field(&mut changed) = on;
                        let _ = this.update(cx, |this, cx| this.set(category, changed, cx));
                    })
                }))
        });
        div().flex().flex_col().children(rows)
    }
}
