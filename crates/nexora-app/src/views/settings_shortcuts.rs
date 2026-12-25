//! Settings › Keyboard shortcuts: every command with its keys, changed by
//! typing them, taken away or given back; shared keys are pointed out, and
//! the changes travel in a file.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::events::SETTINGS_CHANGED;
use nexora_i18n::{Msg, msg};
use nexora_settings::{Registry, definitions};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::shortcuts::{KeyPress, Scope};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed as Typed;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::input::SearchInput;
use nexora_widgets::kbd::KbdSequence;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use crate::commands::{self, Action, Command};
use crate::keymap::{self, Capture, Changed, Refusal};

/// The keys being typed for a command.
struct Typing {
    id: String,
    combos: Vec<String>,
}

/// The list of the shortcuts.
pub struct ShortcutSettings {
    settings: Arc<Registry>,
    commands: Vec<Command>,
    changed: Changed,
    search: Entity<SearchInput>,
    typing: Option<Typing>,
    confirm: Option<(Entity<ConfirmDialog>, Subscription)>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for ShortcutSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShortcutSettings").finish_non_exhaustive()
    }
}

fn scope_name(scope: Scope) -> Option<Msg> {
    match scope {
        Scope::Global => None,
        Scope::View => Some(msg!("shell-shortcutsHelp-view")),
        Scope::Dialog => Some(msg!("shell-shortcutsHelp-dialog")),
        Scope::Terminal => Some(msg!("shell-shortcutsHelp-terminal")),
    }
}

impl ShortcutSettings {
    /// The list, over `settings`.
    pub fn new(settings: Arc<Registry>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            SearchInput::new(
                msg!("settings-shortcuts-search"),
                msg!("settings-shortcuts-search"),
                window,
                cx,
            )
        });
        observe_events(cx, &[SETTINGS_CHANGED], |this: &mut Self, _, cx| {
            this.changed = keymap::read(&this.settings.string(definitions::SHORTCUTS));
            cx.notify();
        });
        let subscriptions = vec![
            cx.subscribe(&search, |_, _, _: &Typed, cx| cx.notify()),
            // Left while keys were typed: the shortcuts answer again.
            cx.on_release(|_, cx| cx.default_global::<Capture>().0 = None),
        ];
        Self {
            changed: keymap::read(&settings.string(definitions::SHORTCUTS)),
            settings,
            // The keys of the zoom are fixed: they work everywhere.
            commands: commands::all()
                .into_iter()
                .filter(|c| !matches!(c.action, Action::Zoom(_)))
                .filter(|c| crate::extensions::offers(nexora_plugins::Point::Command, &c.id, cx))
                .collect(),
            search,
            typing: None,
            confirm: None,
            _subscriptions: subscriptions,
        }
    }

    fn keep(&mut self, changed: Changed, cx: &mut Context<Self>) {
        let value = serde_json::json!(keymap::write(&changed));
        match self.settings.set(&[(definitions::SHORTCUTS, value)]) {
            Ok(()) => self.changed = changed,
            Err(e) => {
                Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
            }
        }
        cx.notify();
    }

    /// Every key typed goes to the shortcut of `id` until it is kept.
    fn start(&mut self, id: String, cx: &mut Context<Self>) {
        self.typing = Some(Typing {
            id,
            combos: Vec::new(),
        });
        let this = cx.entity().downgrade();
        cx.default_global::<Capture>().0 = Some(Rc::new(move |press, _, cx| {
            if this.update(cx, |this, cx| this.press(press, cx)).is_err() {
                cx.default_global::<Capture>().0 = None;
            }
        }));
        cx.notify();
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.typing = None;
        cx.default_global::<Capture>().0 = None;
        cx.notify();
    }

    fn press(&mut self, press: &KeyPress, cx: &mut Context<Self>) {
        let Some(typing) = &mut self.typing else {
            self.stop(cx);
            return;
        };
        if !(press.ctrl || press.alt || press.shift || press.meta) {
            match press.key.as_str() {
                "escape" => return self.stop(cx),
                "enter" => return self.accept(cx),
                "backspace" => {
                    typing.combos.pop();
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        let Some(combo) = keymap::typed(press) else {
            return;
        };
        if typing.combos.len() == keymap::MAX_COMBOS {
            typing.combos.clear();
        }
        typing.combos.push(combo);
        cx.notify();
    }

    fn accept(&mut self, cx: &mut Context<Self>) {
        let Some(typing) = &self.typing else { return };
        let keys = typing.combos.join(" ");
        if keymap::check(&keys).is_err() {
            return;
        }
        let mut changed = self.changed.clone();
        changed.insert(typing.id.clone(), keys);
        self.stop(cx);
        self.keep(changed, cx);
    }

    /// Takes the shortcut of a command away.
    fn clear(&mut self, command: &Command, cx: &mut Context<Self>) {
        let mut changed = self.changed.clone();
        if command.keys.is_some() {
            changed.insert(command.id.clone(), String::new());
        } else {
            changed.remove(&command.id);
        }
        self.keep(changed, cx);
    }

    fn reset(&mut self, id: &str, cx: &mut Context<Self>) {
        let mut changed = self.changed.clone();
        changed.remove(id);
        self.keep(changed, cx);
    }

    fn ask_reset_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(
            msg!("settings-shortcuts-resetAllTitle"),
            msg!("settings-shortcuts-resetAll"),
        );
        let count = self.changed.len();
        spec.description = Some(msg!("settings-shortcuts-resetAllDescription", count = count).into());
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let done = cx.subscribe(&dialog, |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
            this.confirm = None;
            if *outcome == ConfirmOutcome::Confirmed {
                this.keep(Changed::new(), cx);
            }
            cx.notify();
        });
        self.confirm = Some((dialog, done));
        cx.notify();
    }

    fn export(&self, cx: &mut Context<Self>) {
        let home = PathBuf::from(crate::discovery::home_dir());
        let chosen = cx.prompt_for_new_path(&home, Some("nexora-shortcuts.json"));
        let text = keymap::export(&self.changed);
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(path))) = chosen.await else {
                return;
            };
            let written = cx
                .background_spawn(async move { std::fs::write(path, text) })
                .await;
            cx.update(|cx| match written {
                Ok(()) => {
                    Toasts::success(msg!("settings-shortcuts-exported"), ToastOptions::default(), cx);
                }
                Err(e) => {
                    let e = nexora_core::AppError::internal(e);
                    Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                }
            });
        })
        .detach();
    }

    /// Adds the changes of a file to those made here.
    fn import(cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t(&msg!("settings-shortcuts-import"), cx)),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let read = async move {
                let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= keymap::MAX_FILE);
                small.then(|| std::fs::read_to_string(&path).ok()).flatten()
            };
            let text = cx.background_spawn(read).await;
            let _ = this.update(cx, |this, cx| this.imported(text.as_deref(), cx));
        })
        .detach();
    }

    fn imported(&mut self, text: Option<&str>, cx: &mut Context<Self>) {
        let Some((changed, left_out)) = text.and_then(|t| keymap::import(t, &self.commands)) else {
            Toasts::error(msg!("settings-shortcuts-notAFile"), ToastOptions::default(), cx);
            return;
        };
        let count = changed.len();
        let mut all = self.changed.clone();
        all.extend(changed);
        self.keep(all, cx);
        let done = msg!("settings-shortcuts-imported", count = count, ignored = left_out);
        Toasts::success(done, ToastOptions::default(), cx);
    }

    /// The commands the search finds, by name or by keys.
    fn found(&self, cx: &gpui::App) -> Vec<&Command> {
        let query = self.search.read(cx).text(cx).trim().to_lowercase();
        let keys = query.replace(' ', "");
        self.commands
            .iter()
            .filter(|c| {
                query.is_empty()
                    || t(&c.title, cx).to_lowercase().contains(&query)
                    || t(&c.group, cx).to_lowercase().contains(&query)
                    || keymap::keys_for(c, &self.changed)
                        .and_then(|k| nexora_ui::shortcuts::parse_sequence(k, false).ok())
                        .is_some_and(|k| k.join("").contains(&keys))
            })
            .collect()
    }

    fn rival_text(&self, id: &str, keys: &str, cx: &gpui::App) -> Option<SharedString> {
        let names: Vec<String> = keymap::rivals(&self.commands, &self.changed, id, keys)
            .iter()
            .map(|c| t(&c.title, cx).to_string())
            .collect();
        let first = names.first()?.clone();
        Some(t(
            &msg!("settings-shortcuts-shared", name = first, more = names.len() - 1),
            cx,
        ))
    }

    /// Under the name of the command: what the keys typed would do.
    fn typing_text(&self, id: &str, combos: &[String], cx: &gpui::App) -> (SharedString, bool) {
        if combos.is_empty() {
            return (t(&msg!("settings-shortcuts-type"), cx), false);
        }
        let keys = combos.join(" ");
        match keymap::check(&keys) {
            Err(Refusal::Taken) => (t(&msg!("settings-shortcuts-taken"), cx), true),
            Err(_) => (t(&msg!("settings-shortcuts-alone"), cx), true),
            Ok(()) => self.rival_text(id, &keys, cx).map_or_else(
                || (t(&msg!("settings-shortcuts-enter"), cx), false),
                |shared| (shared, true),
            ),
        }
    }

    fn row(&self, i: usize, command: &Command, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let p = theme.palette;
        let typing = self.typing.as_ref().filter(|t| t.id == command.id);
        let keys = keymap::keys_for(command, &self.changed).map(str::to_string);
        let note = if let Some(typing) = typing {
            Some(self.typing_text(&command.id, &typing.combos, cx))
        } else if let Some(shared) = keys.as_ref().and_then(|k| self.rival_text(&command.id, k, cx)) {
            Some((shared, true))
        } else {
            scope_name(command.scope).map(|s| (t(&s, cx), false))
        };
        let name = t(&command.title, cx);
        let shown = match typing {
            Some(typing) => Some(typing.combos.join(" ")),
            None => keys.clone(),
        };
        div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .py(px(6.0))
            .when(i > 0, |d| d.border_t_1().border_color(p.border))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(name.clone()))
                    .children(note.map(|(note, warns)| {
                        div()
                            .text_size(text_px(text::XS.size))
                            .text_color(if warns { p.warning } else { p.text_muted })
                            .child(note)
                    })),
            )
            .child(
                div()
                    .id(SharedString::from(format!("keys-{}", command.id)))
                    .accessible(
                        Role::Status,
                        SharedString::from(format!("{name}: {}", shown.clone().unwrap_or_default())),
                    )
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .min_h(px(26.0))
                    .px(px(6.0))
                    .rounded(px(radius::SM))
                    .when(typing.is_some(), |d| {
                        d.min_w(px(96.0)).border_1().border_color(theme.accent.color)
                    })
                    .when_some(shown.filter(|k| !k.is_empty()), |d, keys| {
                        d.child(KbdSequence::new(keys))
                    }),
            )
            .child(self.buttons(command, typing.is_some(), keys.is_some(), cx))
    }

    fn buttons(&self, command: &Command, typing: bool, has: bool, cx: &mut Context<Self>) -> gpui::Div {
        let id = |what: &str| SharedString::from(format!("{what}-{}", command.id));
        let buttons = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .gap(px(2.0))
            .w(px(84.0));
        if typing {
            return buttons
                .child(
                    IconButton::new(id("accept"), IconName::Check, msg!("settings-shortcuts-accept"))
                        .size(ButtonSize::Sm)
                        .on_click(cx.listener(|this, _, _, cx| this.accept(cx))),
                )
                .child(
                    IconButton::new(id("cancel"), IconName::X, msg!("settings-shortcuts-cancel"))
                        .size(ButtonSize::Sm)
                        .on_click(cx.listener(|this, _, _, cx| this.stop(cx))),
                );
        }
        let name = t(&command.title, cx).to_string();
        let (edited, cleared, given_back) = (command.id.clone(), command.clone(), command.id.clone());
        buttons
            .when(self.changed.contains_key(&command.id), |d| {
                d.child(
                    IconButton::new(
                        id("reset"),
                        IconName::RotateCcw,
                        msg!("settings-shortcuts-reset", name = name.clone()),
                    )
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(move |this, _, _, cx| this.reset(&given_back, cx))),
                )
            })
            .when(has, |d| {
                d.child(
                    IconButton::new(
                        id("clear"),
                        IconName::X,
                        msg!("settings-shortcuts-clear", name = name.clone()),
                    )
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(move |this, _, _, cx| this.clear(&cleared, cx))),
                )
            })
            .child(
                IconButton::new(
                    id("edit"),
                    IconName::Pencil,
                    msg!("settings-shortcuts-edit", name = name),
                )
                .size(ButtonSize::Sm)
                .on_click(cx.listener(move |this, _, _, cx| this.start(edited.clone(), cx))),
            )
    }

    fn bar(&self, cx: &mut Context<Self>) -> gpui::Div {
        let button = |id, icon, label: Msg| {
            Button::new(id, label)
                .icon(icon)
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Secondary)
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(self.search.clone())
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(
                        button(
                            "shortcuts-import",
                            IconName::Upload,
                            msg!("settings-shortcuts-import"),
                        )
                        .on_click(cx.listener(|_, _, _, cx| Self::import(cx))),
                    )
                    .child(
                        button(
                            "shortcuts-export",
                            IconName::Download,
                            msg!("settings-shortcuts-export"),
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.export(cx))),
                    )
                    .child(
                        button(
                            "shortcuts-reset",
                            IconName::RotateCcw,
                            msg!("settings-shortcuts-resetAll"),
                        )
                        .disabled(self.changed.is_empty())
                        .on_click(cx.listener(|this, _, window, cx| this.ask_reset_all(window, cx))),
                    ),
            )
    }
}

impl Render for ShortcutSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let mut groups: Vec<(SharedString, Vec<Command>)> = Vec::new();
        for command in self.found(cx) {
            let group = t(&command.group, cx);
            match groups.iter_mut().find(|(g, _)| *g == group) {
                Some((_, list)) => list.push(command.clone()),
                None => groups.push((group, vec![command.clone()])),
            }
        }
        let empty = groups.is_empty();
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(self.bar(cx))
            .when(empty, |d| {
                d.child(
                    div()
                        .text_color(theme.palette.text_muted)
                        .child(t(&msg!("settings-shortcuts-none"), cx)),
                )
            })
            .children(groups.into_iter().map(|(name, commands)| {
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .mb(px(4.0))
                            .text_size(text_px(text::XS.size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.palette.text_faint)
                            .child(name),
                    )
                    .children(
                        commands
                            .iter()
                            .enumerate()
                            .map(|(i, c)| self.row(i, c, &theme, cx))
                            .collect::<Vec<_>>(),
                    )
            }))
            .children(self.confirm.as_ref().map(|(d, _)| d.clone()))
    }
}
