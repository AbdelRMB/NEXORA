//! Settings › General › Code editor: the default editor and a custom
//! command line.

use std::sync::Arc;

use gpui::{
    AppContext, Context, Entity, Focusable, IntoElement, ParentElement, Render, SharedString, Styled,
    Subscription, Window, div,
};
use nexora_i18n::{Msg, Text, msg};
use nexora_projects::editors::Editor;
use nexora_settings::definitions as keys;
use nexora_ui::scale::px;
use nexora_ui::text_input::Submitted;
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};

use super::settings::section;
use crate::startup::Services;

/// "The first one found" in the list.
const FIRST_FOUND: &str = "auto";

/// The editor settings.
pub struct EditorSettings {
    services: Arc<Services>,
    editors: Option<Vec<Editor>>,
    default: Entity<Select>,
    custom: Entity<TextField>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for EditorSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EditorSettings").finish_non_exhaustive()
    }
}

/// The choices before the editors found: the first one, and NEXORA.
fn fixed_options() -> Vec<SelectOption> {
    vec![
        SelectOption::new(FIRST_FOUND, msg!("settings-editor-firstFound")),
        SelectOption::new(
            crate::projects::INTEGRATED_EDITOR,
            msg!("settings-editor-integrated"),
        ),
    ]
}

impl EditorSettings {
    /// The section; the editors are detected in the background.
    pub fn new(services: Arc<Services>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let chosen = services.settings.string(keys::EDITOR_DEFAULT);
        let default = cx.new(|cx| {
            Select::new(
                "editor-default",
                msg!("settings-editor-default"),
                fixed_options(),
                Some(SharedString::from(if chosen.is_empty() {
                    FIRST_FOUND.to_string()
                } else {
                    chosen
                })),
                cx,
            )
        });
        let value = services.settings.string(keys::EDITOR_CUSTOM);
        let custom = cx.new(|cx| {
            let mut f = TextField::new(msg!("settings-editor-custom"), Text::data(""), window, cx);
            f.set_text(&value, window, cx);
            f
        });
        let focus = custom.focus_handle(cx);
        let subscriptions = vec![
            cx.subscribe(&default, |this: &mut Self, _, e: &SelectChanged, cx| {
                let value = if e.0.as_ref() == FIRST_FOUND {
                    String::new()
                } else {
                    e.0.to_string()
                };
                this.set(keys::EDITOR_DEFAULT, &value, cx);
            }),
            cx.subscribe(&custom, |this: &mut Self, _, _: &Submitted, cx| this.commit(cx)),
            cx.on_blur(&focus, window, |this, _, cx| this.commit(cx)),
        ];
        let mut this = Self {
            services,
            editors: None,
            default,
            custom,
            _subscriptions: subscriptions,
        };
        this.detect(cx);
        this
    }

    fn detect(&mut self, cx: &mut Context<Self>) {
        let projects = self.services.projects.clone();
        let task = cx.background_spawn(async move { projects.editors().0 });
        cx.spawn(async move |this, cx| {
            let editors = task.await;
            let _ = this.update(cx, |this, cx| {
                let mut options = fixed_options();
                options.extend(
                    editors
                        .iter()
                        .map(|e| SelectOption::new(e.id.clone(), Text::data(e.name.clone()))),
                );
                this.default.update(cx, |s, cx| s.set_options(options, cx));
                this.editors = Some(editors);
                cx.notify();
            });
        })
        .detach();
    }

    fn set(&self, key: &str, value: &str, cx: &mut Context<Self>) {
        if let Err(e) = self.services.settings.set(&[(key, serde_json::json!(value))]) {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
        cx.notify();
    }

    /// Saves the command line when it changed; the editors are detected
    /// again (it may add one).
    fn commit(&mut self, cx: &mut Context<Self>) {
        let value = self.custom.read(cx).text(cx).trim().to_string();
        if value == self.services.settings.string(keys::EDITOR_CUSTOM) {
            return;
        }
        self.set(keys::EDITOR_CUSTOM, &value, cx);
        self.detect(cx);
    }
}

impl Render for EditorSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let none = self.editors.as_ref().is_some_and(Vec::is_empty);
        let mut default = Field::new(
            msg!("settings-editor-default"),
            div().w(px(256.0)).child(self.default.clone()),
        );
        if none {
            default = default.description(msg!("settings-editor-none"));
        }
        section(
            &msg!("settings-editor-title"),
            Some(&msg!("settings-editor-description")),
            div().flex().flex_col().gap(px(14.0)).child(default).child(
                Field::new(msg!("settings-editor-custom"), self.custom.clone())
                    .description(msg!("settings-editor-customDescription")),
            ),
            cx,
        )
    }
}
