//! Settings › Terminal: shells, appearance, sessions and restoration, copy
//! and paste.

use std::sync::Arc;

use gpui::{
    AnyElement, AppContext, Context, Entity, Focusable, IntoElement, ParentElement, Render, SharedString,
    Styled, Subscription, Window, div,
};
use nexora_core::AppError;
use nexora_i18n::{Msg, Text, msg};
use nexora_settings::{Kind, definitions as keys};
use nexora_terminal::{Shell, ShellKind};
use nexora_ui::i18n::t;
use nexora_ui::scale::px;
use nexora_ui::text_input::Submitted;
use nexora_widgets::choice::Switch;
use nexora_widgets::field::Field;
use nexora_widgets::input::{NumberChanged, NumberInput, TextField};
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{ButtonSize, ButtonVariant, IconButton, IconName};

use super::settings::section;
use super::terminal::area::shell_label;
use crate::startup::Services;

/// "Automatic" in the list of default shells.
const AUTO: &str = "@auto";

/// The number fields: key, label.
const NUMBERS: [(&str, &str); 4] = [
    (keys::TERMINAL_FONT_SIZE, "settings-terminal-fontSize"),
    (keys::TERMINAL_LINE_HEIGHT, "settings-terminal-lineHeight"),
    (keys::TERMINAL_MAX_SESSIONS, "settings-terminal-maxSessions"),
    (keys::TERMINAL_SCROLLBACK, "settings-terminal-scrollback"),
];

/// The text fields: key, label.
const TEXTS: [(&str, &str); 3] = [
    (keys::TERMINAL_CUSTOM_SHELL_PATH, "settings-terminal-customPath"),
    (keys::TERMINAL_CUSTOM_SHELL_ARGS, "settings-terminal-customArgs"),
    (keys::TERMINAL_FONT_FAMILY, "settings-terminal-fontFamily"),
];

/// The settings of the terminals.
pub struct TerminalSettings {
    services: Arc<Services>,
    shells: Vec<Shell>,
    default_shell: Entity<Select>,
    cursor: Entity<Select>,
    right_click: Entity<Select>,
    texts: Vec<(&'static str, Entity<TextField>)>,
    numbers: Vec<(&'static str, Entity<NumberInput>)>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for TerminalSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TerminalSettings").finish_non_exhaustive()
    }
}

fn label(key: &str) -> Msg {
    Msg::dynamic(
        nexora_i18n::msg_prefix!("settings-terminal-"),
        &key["settings-terminal-".len()..],
    )
}

impl TerminalSettings {
    /// The section, with the saved values; the shells are detected in the
    /// background.
    #[allow(clippy::too_many_lines, reason = "one field after the other")]
    pub fn new(services: Arc<Services>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = services.settings.clone();
        let mut subscriptions = Vec::new();
        let chosen = settings.string(keys::TERMINAL_DEFAULT_SHELL);
        let default_shell = cx.new(|cx| {
            Select::new(
                "terminal-default-shell",
                msg!("settings-terminal-defaultShell"),
                vec![SelectOption::new(
                    AUTO,
                    msg!("settings-terminal-defaultShellAuto"),
                )],
                Some(SharedString::from(if chosen.is_empty() {
                    AUTO.to_string()
                } else {
                    chosen
                })),
                cx,
            )
        });
        subscriptions.push(
            cx.subscribe(&default_shell, |this: &mut Self, _, e: &SelectChanged, cx| {
                let value = if e.0.as_ref() == AUTO {
                    String::new()
                } else {
                    e.0.to_string()
                };
                this.set(keys::TERMINAL_DEFAULT_SHELL, serde_json::json!(value), cx);
            }),
        );
        let choices = |values: &[(&str, &str)]| -> Vec<SelectOption> {
            values
                .iter()
                .map(|(v, l)| SelectOption::new(v.to_string(), label(l)))
                .collect()
        };
        let cursor_value = Some(SharedString::from(settings.string(keys::TERMINAL_CURSOR_STYLE)));
        let cursor = cx.new(|cx| {
            Select::new(
                "terminal-cursor",
                msg!("settings-terminal-cursorStyle"),
                choices(&[
                    ("block", "settings-terminal-cursorBlock"),
                    ("bar", "settings-terminal-cursorBar"),
                    ("underline", "settings-terminal-cursorUnderline"),
                ]),
                cursor_value,
                cx,
            )
        });
        let click_value = Some(SharedString::from(settings.string(keys::TERMINAL_RIGHT_CLICK)));
        let right_click = cx.new(|cx| {
            Select::new(
                "terminal-right-click",
                msg!("settings-terminal-rightClick"),
                choices(&[
                    ("copyPaste", "settings-terminal-rightClickCopyPaste"),
                    ("paste", "settings-terminal-rightClickPaste"),
                    ("none", "settings-terminal-rightClickNone"),
                ]),
                click_value,
                cx,
            )
        });
        for (select, key) in [
            (&cursor, keys::TERMINAL_CURSOR_STYLE),
            (&right_click, keys::TERMINAL_RIGHT_CLICK),
        ] {
            subscriptions.push(
                cx.subscribe(select, move |this: &mut Self, _, e: &SelectChanged, cx| {
                    this.set(key, serde_json::json!(e.0.to_string()), cx);
                }),
            );
        }
        let texts = TEXTS
            .iter()
            .map(|(key, name)| {
                let value = settings.string(key);
                let field = cx.new(|cx| {
                    let mut f = TextField::new(label(name), Text::data(""), window, cx);
                    f.set_text(&value, window, cx);
                    f
                });
                let key: &'static str = key;
                subscriptions.push(
                    cx.subscribe(&field, move |this: &mut Self, _, _: &Submitted, cx| {
                        this.commit_text(key, cx);
                    }),
                );
                let focus = field.focus_handle(cx);
                subscriptions.push(cx.on_blur(&focus, window, move |this, _, cx| this.commit_text(key, cx)));
                (key, field)
            })
            .collect();
        let numbers = NUMBERS
            .iter()
            .map(|(key, name)| {
                let (min, max) = match settings.definition(key).map(|d| d.kind) {
                    #[allow(clippy::cast_precision_loss, reason = "small bounds")]
                    Some(Kind::Int { min, max }) => (min as f64, max as f64),
                    _ => (0.0, 1000.0),
                };
                #[allow(clippy::cast_precision_loss, reason = "small values")]
                let value = settings.int(key) as f64;
                let input =
                    cx.new(|cx| NumberInput::new(label(name), Some(value), window, cx).range(min, max));
                let key: &'static str = key;
                subscriptions.push(
                    cx.subscribe(&input, move |this: &mut Self, _, e: &NumberChanged, cx| {
                        if let Some(v) = e.0 {
                            #[allow(clippy::cast_possible_truncation, reason = "bounded by the field")]
                            this.set(key, serde_json::json!(v.round() as i64), cx);
                        }
                    }),
                );
                (key, input)
            })
            .collect();
        let mut this = Self {
            services,
            shells: Vec::new(),
            default_shell,
            cursor,
            right_click,
            texts,
            numbers,
            _subscriptions: subscriptions,
        };
        this.detect(cx);
        this
    }

    /// Detects the shells again (the custom one is checked too).
    fn detect(&mut self, cx: &mut Context<Self>) {
        let terminals = self.services.terminals.clone();
        let task = cx.background_spawn(async move { terminals.shells() });
        cx.spawn(async move |this, cx| {
            let shells = task.await;
            let _ = this.update(cx, |this, cx| {
                let mut options = vec![SelectOption::new(
                    AUTO,
                    msg!("settings-terminal-defaultShellAuto"),
                )];
                options.extend(
                    shells
                        .iter()
                        .filter(|s| s.error.is_none())
                        .map(|s| SelectOption::new(s.id.clone(), shell_label(s))),
                );
                this.default_shell.update(cx, |s, cx| s.set_options(options, cx));
                this.shells = shells;
                cx.notify();
            });
        })
        .detach();
    }

    fn set(&self, key: &str, value: serde_json::Value, cx: &mut Context<Self>) {
        if let Err(e) = self.services.settings.set(&[(key, value)]) {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
        cx.notify();
    }

    /// Saves a text field when it changed; a custom shell is checked again.
    fn commit_text(&mut self, key: &'static str, cx: &mut Context<Self>) {
        let Some((_, field)) = self.texts.iter().find(|(k, _)| *k == key) else {
            return;
        };
        let value = field.read(cx).text(cx).trim().to_string();
        if value == self.services.settings.string(key) {
            return;
        }
        self.set(key, serde_json::json!(value), cx);
        if key != keys::TERMINAL_FONT_FAMILY {
            self.detect(cx);
        }
    }

    fn text(&self, key: &str, description: Option<Text>, error: Option<Text>) -> AnyElement {
        let Some((_, field)) = self.texts.iter().find(|(k, _)| *k == key) else {
            return div().into_any_element();
        };
        let name = TEXTS.iter().find(|(k, _)| *k == key).map_or("", |(_, n)| n);
        let mut f = Field::new(label(name), field.clone()).error(error);
        if let Some(d) = description {
            f = f.description(d);
        }
        f.into_any_element()
    }

    fn number(&self, key: &str, description: Option<Msg>) -> AnyElement {
        let Some((_, input)) = self.numbers.iter().find(|(k, _)| *k == key) else {
            return div().into_any_element();
        };
        let name = NUMBERS.iter().find(|(k, _)| *k == key).map_or("", |(_, n)| n);
        let mut f = Field::new(label(name), div().w(px(120.0)).child(input.clone()));
        if let Some(d) = description {
            f = f.description(d);
        }
        div().flex_1().child(f).into_any_element()
    }

    fn switch(
        &self,
        key: &'static str,
        name: &str,
        description: Option<Msg>,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this = cx.entity().downgrade();
        let mut switch = Switch::new(
            SharedString::from(key),
            label(name),
            self.services.settings.bool(key),
        )
        .disabled(disabled);
        if let Some(d) = description {
            switch = switch.description(d);
        }
        switch
            .on_change(move |on, _, cx| {
                let _ = this.update(cx, |this, cx| this.set(key, serde_json::json!(on), cx));
            })
            .into_any_element()
    }

    /// Why the custom shell cannot be used, if it cannot.
    fn custom_error(&self, cx: &Context<Self>) -> Option<Text> {
        let custom = self.shells.iter().find(|s| s.kind == ShellKind::Custom)?;
        let code = custom.error?;
        let error = AppError::new(code)
            .param("path", custom.path.display().to_string())
            .param("field", "args");
        let reason = t(&Msg::error(&error), cx).to_string();
        Some(msg!("settings-terminal-customError", error = reason).into())
    }
}

impl Render for TerminalSettings {
    #[allow(clippy::too_many_lines, reason = "four sections, read top to bottom")]
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let column = || div().flex().flex_col().gap(px(14.0));
        let row = || div().flex().gap(px(16.0));
        let restore = self.services.settings.bool(keys::TERMINAL_RESTORE);
        let refresh = IconButton::new(
            "terminal-refresh-shells",
            IconName::RefreshCw,
            msg!("settings-terminal-refreshShells"),
        )
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Sm)
        .on_click(cx.listener(|this, _, _, cx| this.detect(cx)));
        let custom_error = self.custom_error(cx);
        let shells = column()
            .child(
                Field::new(
                    msg!("settings-terminal-defaultShell"),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().w(px(320.0)).child(self.default_shell.clone()))
                        .child(refresh),
                )
                .description(msg!("settings-terminal-defaultShellDescription")),
            )
            .child(self.text(
                keys::TERMINAL_CUSTOM_SHELL_PATH,
                Some(msg!("settings-terminal-customPathDescription").into()),
                custom_error,
            ))
            .child(self.text(keys::TERMINAL_CUSTOM_SHELL_ARGS, None, None));
        let appearance = column()
            .child(self.text(
                keys::TERMINAL_FONT_FAMILY,
                Some(msg!("settings-terminal-fontFamilyDescription").into()),
                None,
            ))
            .child(
                row()
                    .child(self.number(keys::TERMINAL_FONT_SIZE, None))
                    .child(self.number(keys::TERMINAL_LINE_HEIGHT, None))
                    .child(div().flex_1().child(Field::new(
                        msg!("settings-terminal-cursorStyle"),
                        div().w(px(144.0)).child(self.cursor.clone()),
                    ))),
            )
            .child(self.switch(
                keys::TERMINAL_CURSOR_BLINK,
                "settings-terminal-cursorBlink",
                None,
                false,
                cx,
            ));
        let sessions = column()
            .child(
                row()
                    .child(self.number(
                        keys::TERMINAL_MAX_SESSIONS,
                        Some(msg!("settings-terminal-maxSessionsDescription")),
                    ))
                    .child(self.number(
                        keys::TERMINAL_SCROLLBACK,
                        Some(msg!("settings-terminal-scrollbackDescription")),
                    )),
            )
            .child(self.switch(
                keys::TERMINAL_RESTORE,
                "settings-terminal-restore",
                Some(msg!("settings-terminal-restoreDescription")),
                false,
                cx,
            ))
            .child(self.switch(
                keys::TERMINAL_RESTORE_CONTENT,
                "settings-terminal-restoreContent",
                Some(msg!("settings-terminal-restoreContentDescription")),
                !restore,
                cx,
            ))
            .child(self.switch(
                keys::TERMINAL_RUN_STARTUP,
                "settings-terminal-runStartupOnRestore",
                Some(msg!("settings-terminal-runStartupOnRestoreDescription")),
                !restore,
                cx,
            ));
        let paste = column()
            .child(self.switch(
                keys::TERMINAL_COPY_ON_SELECT,
                "settings-terminal-copyOnSelect",
                None,
                false,
                cx,
            ))
            .child(Field::new(
                msg!("settings-terminal-rightClick"),
                div().w(px(256.0)).child(self.right_click.clone()),
            ))
            .child(self.switch(
                keys::TERMINAL_WARN_PASTE,
                "settings-terminal-warnPaste",
                Some(msg!("settings-terminal-warnPasteDescription")),
                false,
                cx,
            ));
        let integration = self.switch(
            keys::TERMINAL_INTEGRATION,
            "settings-terminal-integration",
            Some(msg!("settings-terminal-integrationDescription")),
            false,
            cx,
        );
        div()
            .flex()
            .flex_col()
            .child(section(
                &msg!("settings-terminal-shells"),
                Some(&msg!("settings-terminal-shellsDescription")),
                shells,
                cx,
            ))
            .child(section(
                &msg!("settings-terminal-appearance"),
                None,
                appearance,
                cx,
            ))
            .child(section(&msg!("settings-terminal-sessions"), None, sessions, cx))
            .child(section(&msg!("settings-terminal-behaviour"), None, paste, cx))
            .child(section(
                &msg!("settings-terminal-experimental"),
                None,
                integration,
                cx,
            ))
    }
}
