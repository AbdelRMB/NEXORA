//! The forms of the terminal profiles and saved commands.

use std::collections::BTreeMap;

use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_i18n::{Msg, Text, msg};
use nexora_terminal::Shell;
use nexora_terminal::store::{Command, DIR_MODES, PROFILE_KINDS, Profile};
use nexora_ui::scale::px;
use nexora_ui::text_input::Changed;
use nexora_widgets::choice::Checkbox;
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::{Button, ButtonVariant};

use super::area::shell_label;
use crate::terminals::TerminalService;

/// The form was closed; `true` when something was saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Saved(pub bool);

fn field<V: 'static>(name: Msg, value: &str, window: &mut Window, cx: &mut Context<V>) -> Entity<TextField> {
    let value = value.to_string();
    cx.new(|cx| {
        let mut f = TextField::new(name, Text::data(""), window, cx);
        f.set_text(&value, window, cx);
        f
    })
}

fn text_of(field: &Entity<TextField>, cx: &gpui::App) -> String {
    field.read(cx).text(cx).to_string()
}

/// `NAME=value` lines; the others are ignored.
fn parse_env(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.to_string()))
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

fn footer<V: 'static>(
    cancel: &FocusHandle,
    save: &FocusHandle,
    busy: bool,
    cx: &mut Context<V>,
    on_cancel: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
    on_save: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> impl IntoElement {
    div()
        .flex()
        .gap(px(8.0))
        .child(
            Button::new("form-cancel", msg!("ui-confirm-cancel"))
                .variant(ButtonVariant::Ghost)
                .track_focus(cancel)
                .on_click(cx.listener(move |this, _, window, cx| on_cancel(this, window, cx))),
        )
        .child(
            Button::new("form-save", msg!("terminal-profiles-save"))
                .variant(ButtonVariant::Primary)
                .loading(busy)
                .track_focus(save)
                .on_click(cx.listener(move |this, _, window, cx| on_save(this, window, cx))),
        )
}

/// Creates or edits a profile. It opens itself when created.
pub struct ProfileForm {
    service: TerminalService,
    profile: Profile,
    name: Entity<TextField>,
    kind: Entity<Select>,
    shell: Entity<Select>,
    args: Entity<TextField>,
    dir_mode: Entity<Select>,
    dir_value: Entity<TextField>,
    env: Entity<TextField>,
    startup: Entity<TextField>,
    error: Option<AppError>,
    busy: bool,
    cancel: FocusHandle,
    save: FocusHandle,
    closed: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for ProfileForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProfileForm").finish_non_exhaustive()
    }
}

impl EventEmitter<Saved> for ProfileForm {}

impl ProfileForm {
    /// Edits `profile` (empty id: a new one).
    #[allow(clippy::too_many_lines, reason = "one layout, read top to bottom")]
    pub fn new(
        service: TerminalService,
        profile: Profile,
        shells: &[Shell],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = field(msg!("terminal-profiles-name"), &profile.name, window, cx);
        let kinds = PROFILE_KINDS
            .iter()
            .map(|k| {
                SelectOption::new(
                    *k,
                    Msg::dynamic(nexora_i18n::msg_prefix!("terminal-profiles-kinds-"), k),
                )
            })
            .collect();
        let kind_value = Some(SharedString::from(if profile.kind.is_empty() {
            "general".to_string()
        } else {
            profile.kind.clone()
        }));
        let kind = cx.new(|cx| {
            Select::new(
                "profile-kind",
                msg!("terminal-profiles-kind"),
                kinds,
                kind_value,
                cx,
            )
        });
        let mut shell_options = vec![SelectOption::new("", msg!("terminal-profiles-defaultShell"))];
        shell_options.extend(
            shells
                .iter()
                .filter(|s| s.error.is_none())
                .map(|s| SelectOption::new(s.id.clone(), shell_label(s))),
        );
        let shell_value = Some(SharedString::from(profile.shell_id.clone()));
        let shell = cx.new(|cx| {
            Select::new(
                "profile-shell",
                msg!("terminal-profiles-shell"),
                shell_options,
                shell_value,
                cx,
            )
        });
        let args = field(msg!("terminal-profiles-args"), &profile.args, window, cx);
        let modes = DIR_MODES
            .iter()
            .map(|m| {
                SelectOption::new(
                    *m,
                    Msg::dynamic(nexora_i18n::msg_prefix!("terminal-profiles-modes-"), m),
                )
            })
            .collect();
        let mode_value = Some(SharedString::from(if profile.dir_mode.is_empty() {
            "project".to_string()
        } else {
            profile.dir_mode.clone()
        }));
        let dir_mode = cx.new(|cx| {
            Select::new(
                "profile-dir",
                msg!("terminal-profiles-dirMode"),
                modes,
                mode_value,
                cx,
            )
        });
        let dir_value = field(msg!("terminal-profiles-folder"), &profile.dir_value, window, cx);
        let env_text: String = profile
            .env
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("\n");
        let env = cx.new(|cx| {
            let mut f = TextField::multiline(msg!("terminal-profiles-env"), Text::data(""), 4, window, cx);
            f.set_text(&env_text, window, cx);
            f
        });
        let startup = field(msg!("terminal-profiles-startup"), &profile.startup, window, cx);
        let subscriptions = vec![
            cx.subscribe(&dir_mode, |this: &mut Self, _, _: &SelectChanged, cx| {
                dialog::set_focus_order(this.focus_order(cx), cx);
                cx.notify();
            }),
            cx.subscribe(&name, |this: &mut Self, _, _: &Changed, cx| {
                this.error = None;
                cx.notify();
            }),
        ];
        let (cancel, save) = (cx.focus_handle(), cx.focus_handle());
        let first = name.focus_handle(cx);
        let this = Self {
            service,
            profile,
            name,
            kind,
            shell,
            args,
            dir_mode,
            dir_value,
            env,
            startup,
            error: None,
            busy: false,
            cancel,
            save,
            closed: false,
            _subscriptions: subscriptions,
        };
        dialog::open(this.focus_order(cx), window, cx);
        window.focus(&first, cx);
        this
    }

    /// The fields shown, in order (the folder only when it is asked).
    fn focus_order(&self, cx: &gpui::App) -> Vec<FocusHandle> {
        let mut order = vec![
            self.name.focus_handle(cx),
            self.kind.focus_handle(cx),
            self.shell.focus_handle(cx),
            self.args.focus_handle(cx),
            self.dir_mode.focus_handle(cx),
        ];
        if matches!(self.mode(cx).as_str(), "relative" | "custom") {
            order.push(self.dir_value.focus_handle(cx));
        }
        order.extend([
            self.env.focus_handle(cx),
            self.startup.focus_handle(cx),
            self.cancel.clone(),
            self.save.clone(),
        ]);
        order
    }

    fn close(&mut self, saved: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed {
            return;
        }
        self.closed = true;
        dialog::close(window, cx);
        cx.emit(Saved(saved));
    }

    fn mode(&self, cx: &gpui::App) -> String {
        self.dir_mode
            .read(cx)
            .value()
            .map_or_else(|| "project".to_string(), ToString::to_string)
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let mode = self.mode(cx);
        let profile = Profile {
            name: text_of(&self.name, cx),
            kind: self
                .kind
                .read(cx)
                .value()
                .map_or_else(|| "general".to_string(), ToString::to_string),
            shell_id: self.shell.read(cx).value().map_or_default(ToString::to_string),
            args: text_of(&self.args, cx).trim().to_string(),
            dir_value: if matches!(mode.as_str(), "relative" | "custom") {
                text_of(&self.dir_value, cx).trim().to_string()
            } else {
                String::new()
            },
            dir_mode: mode,
            env: parse_env(&text_of(&self.env, cx)),
            startup: text_of(&self.startup, cx).trim().to_string(),
            ..self.profile.clone()
        };
        self.busy = true;
        let service = self.service.clone();
        let task = cx.background_spawn(async move { service.store().save_profile(profile) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(_) => this.close(true, window, cx),
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for ProfileForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = self.mode(cx);
        let error_for = |f: &str| {
            self.error
                .as_ref()
                .filter(|e| e.params().get("field").is_some_and(|x| x == f))
                .map(|e| Text::from(Msg::error(e)))
        };
        let other_error = self
            .error
            .as_ref()
            .filter(|e| {
                !e.params()
                    .get("field")
                    .is_some_and(|f| ["name", "args", "dir", "env", "startup"].contains(&f.as_str()))
            })
            .map(|e| Text::from(Msg::error(e)));
        let title = if self.profile.id.is_empty() {
            msg!("terminal-profiles-newTitle")
        } else {
            msg!("terminal-profiles-editTitle", name = self.profile.name.clone())
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(Field::new(msg!("terminal-profiles-name"), self.name.clone()).error(error_for("name")))
            .child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .child(Field::new(msg!("terminal-profiles-kind"), self.kind.clone())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .child(Field::new(msg!("terminal-profiles-shell"), self.shell.clone())),
                    ),
            )
            .child(
                Field::new(msg!("terminal-profiles-args"), self.args.clone())
                    .description(msg!("terminal-profiles-argsHelp"))
                    .error(error_for("args")),
            )
            .child(Field::new(
                msg!("terminal-profiles-dirMode"),
                self.dir_mode.clone(),
            ))
            .when(matches!(mode.as_str(), "relative" | "custom"), |d| {
                let label = if mode == "relative" {
                    msg!("terminal-profiles-subfolder")
                } else {
                    msg!("terminal-profiles-folder")
                };
                d.child(Field::new(label, self.dir_value.clone()).error(error_for("dir")))
            })
            .child(
                Field::new(msg!("terminal-profiles-env"), self.env.clone())
                    .description(msg!("terminal-profiles-envHelp"))
                    .error(error_for("env")),
            )
            .child(
                Field::new(msg!("terminal-profiles-startup"), self.startup.clone())
                    .description(msg!("terminal-profiles-startupHelp"))
                    .error(error_for("startup").or(other_error)),
            );
        let this = cx.entity().downgrade();
        Dialog::new(title)
            .size(DialogSize::Md)
            .body(body)
            .footer(footer(
                &self.cancel,
                &self.save,
                self.busy,
                cx,
                |this: &mut Self, window, cx| this.close(false, window, cx),
                Self::submit,
            ))
            .on_close(move |window, cx| {
                let _ = this.update(cx, |f, cx| f.close(false, window, cx));
            })
    }
}

/// Creates or edits a saved command. It opens itself when created.
#[allow(clippy::struct_excessive_bools, reason = "states of the form")]
pub struct CommandForm {
    service: TerminalService,
    command: Command,
    name: Entity<TextField>,
    text: Entity<TextField>,
    dir: Entity<TextField>,
    profile: Entity<Select>,
    favorite: bool,
    button: bool,
    error: Option<AppError>,
    busy: bool,
    cancel: FocusHandle,
    save: FocusHandle,
    closed: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for CommandForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandForm").finish_non_exhaustive()
    }
}

impl EventEmitter<Saved> for CommandForm {}

impl CommandForm {
    /// Edits `command` (empty id: a new one); `profiles` can be chosen.
    pub fn new(
        service: TerminalService,
        command: Command,
        profiles: &[Profile],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = field(msg!("terminal-commands-name"), &command.name, window, cx);
        let text = field(msg!("terminal-commands-command"), &command.command, window, cx);
        let dir = field(msg!("terminal-commands-dir"), &command.dir, window, cx);
        let mut options = vec![SelectOption::new("", msg!("terminal-profiles-defaultShell"))];
        options.extend(
            profiles
                .iter()
                .map(|p| SelectOption::new(p.id.clone(), Text::data(p.name.clone()))),
        );
        let value = Some(SharedString::from(command.profile_id.clone()));
        let profile = cx.new(|cx| {
            Select::new(
                "command-profile",
                msg!("terminal-commands-profile"),
                options,
                value,
                cx,
            )
        });
        let subscriptions = vec![cx.subscribe(&text, |this: &mut Self, _, _: &Changed, cx| {
            this.error = None;
            cx.notify();
        })];
        let (cancel, save) = (cx.focus_handle(), cx.focus_handle());
        let first = name.focus_handle(cx);
        let order = vec![
            first.clone(),
            text.focus_handle(cx),
            dir.focus_handle(cx),
            profile.focus_handle(cx),
            cancel.clone(),
            save.clone(),
        ];
        dialog::open(order, window, cx);
        window.focus(&first, cx);
        Self {
            service,
            favorite: command.favorite,
            button: command.button,
            command,
            name,
            text,
            dir,
            profile,
            error: None,
            busy: false,
            cancel,
            save,
            closed: false,
            _subscriptions: subscriptions,
        }
    }

    fn close(&mut self, saved: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed {
            return;
        }
        self.closed = true;
        dialog::close(window, cx);
        cx.emit(Saved(saved));
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let command = Command {
            name: text_of(&self.name, cx),
            command: text_of(&self.text, cx).trim().to_string(),
            dir: text_of(&self.dir, cx).trim().to_string(),
            profile_id: self.profile.read(cx).value().map_or_default(ToString::to_string),
            favorite: self.favorite,
            button: self.button,
            ..self.command.clone()
        };
        self.busy = true;
        let service = self.service.clone();
        let task = cx.background_spawn(async move { service.store().save_command(command) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(_) => this.close(true, window, cx),
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for CommandForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let error_for = |f: &str| {
            self.error
                .as_ref()
                .filter(|e| e.params().get("field").is_some_and(|x| x == f))
                .map(|e| Text::from(Msg::error(e)))
        };
        let other = self
            .error
            .as_ref()
            .filter(|e| {
                !e.params()
                    .get("field")
                    .is_some_and(|f| ["name", "command", "dir"].contains(&f.as_str()))
            })
            .map(|e| Text::from(Msg::error(e)));
        let editing = !self.command.id.is_empty();
        let title = if editing {
            msg!("terminal-commands-editTitle", name = self.command.name.clone())
        } else {
            msg!("terminal-commands-newTitle")
        };
        let this = cx.entity().downgrade();
        let (fav, btn) = (this.clone(), this.clone());
        let mut command_field = Field::new(msg!("terminal-commands-command"), self.text.clone())
            .error(error_for("command").or(other));
        if editing {
            command_field = command_field.description(msg!("terminal-commands-reapprove"));
        }
        let body = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(Field::new(msg!("terminal-commands-name"), self.name.clone()).error(error_for("name")))
            .child(command_field)
            .child(
                Field::new(msg!("terminal-commands-dir"), self.dir.clone())
                    .description(msg!("terminal-commands-dirHelp"))
                    .error(error_for("dir")),
            )
            .child(Field::new(
                msg!("terminal-commands-profile"),
                self.profile.clone(),
            ))
            .child(
                Checkbox::new(
                    "command-favorite",
                    msg!("terminal-commands-favorite"),
                    self.favorite,
                )
                .on_change(move |on, _, cx| {
                    let _ = fav.update(cx, |f, cx| {
                        f.favorite = on;
                        cx.notify();
                    });
                }),
            )
            .child(
                Checkbox::new("command-button", msg!("terminal-commands-button"), self.button).on_change(
                    move |on, _, cx| {
                        let _ = btn.update(cx, |f, cx| {
                            f.button = on;
                            cx.notify();
                        });
                    },
                ),
            );
        Dialog::new(title)
            .size(DialogSize::Md)
            .body(body)
            .footer(footer(
                &self.cancel,
                &self.save,
                self.busy,
                cx,
                |this: &mut Self, window, cx| this.close(false, window, cx),
                Self::submit,
            ))
            .on_close(move |window, cx| {
                let _ = this.update(cx, |f, cx| f.close(false, window, cx));
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_lines_become_variables() {
        let env = parse_env("PORT=3000\nNODE_ENV=dev=x\n\nbad\n =x");
        assert_eq!(env.len(), 2);
        assert_eq!(env["NODE_ENV"], "dev=x");
    }
}
