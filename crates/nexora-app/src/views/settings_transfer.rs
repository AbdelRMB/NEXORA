//! The settings as a file: exported, imported after a look at what would
//! change, and all put back to their defaults.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::{AppError, ErrorCode};
use nexora_i18n::{Msg, Text, msg};
use nexora_settings::exchange::{self, Change, Import};
use nexora_settings::{Kind, Registry, Value};
use nexora_ui::i18n::{t, text as shown};
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::Checkbox;
use nexora_widgets::dialog::{self, ConfirmDialog, ConfirmOutcome, Confirmation, Dialog, DialogSize};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonVariant, IconName};

use super::settings::{action_row, done};
use super::settings_generic::{label, option};
use crate::shell::Shell;

/// Settings named in a confirmation; the others are counted.
const NAMED: usize = 8;

/// The settings among `keys` that are not at their default.
pub(super) fn modified<'a>(
    settings: &Registry,
    keys: impl IntoIterator<Item = &'a &'static str>,
) -> Vec<&'static str> {
    keys.into_iter()
        .copied()
        .filter(|k| settings.is_modified(k))
        .collect()
}

/// The confirmation before `keys` go back to their defaults.
pub(super) fn reset_confirmation(title: Msg, keys: &[&str]) -> Confirmation {
    let mut spec = Confirmation::new(title, msg!("settings-reset-confirm"));
    spec.description = Some(msg!("settings-reset-description").into());
    spec.consequences = keys.iter().take(NAMED).map(|k| label(k).into()).collect();
    if keys.len() > NAMED {
        spec.consequences
            .push(msg!("settings-reset-more", count = keys.len() - NAMED).into());
    }
    spec
}

/// How a value is shown.
fn value_text(settings: &Registry, key: &str, value: &Value) -> Text {
    // Chosen in a table of their own: the raw value says nothing.
    if let Some(d) = settings.definition(key).filter(|d| d.hidden) {
        return if *value == d.default.value() {
            msg!("settings-transfer-default").into()
        } else {
            msg!("settings-transfer-custom").into()
        };
    }
    match value {
        Value::Bool(true) => msg!("settings-transfer-on").into(),
        Value::Bool(false) => msg!("settings-transfer-off").into(),
        Value::Int(n) => Text::data(n.to_string()),
        Value::String(s) if s.is_empty() => msg!("settings-transfer-none").into(),
        Value::String(s) => match settings.definition(key).map(|d| d.kind) {
            Some(Kind::Enum { .. }) => option(key, s).into(),
            // The row cuts a long one.
            _ => Text::data(s.clone()),
        },
    }
}

/// The settings chosen in the preview; `None` when cancelled.
struct Chosen(Option<Vec<Change>>);

/// What a file would change, setting by setting.
struct Preview {
    settings: Arc<Registry>,
    import: Import,
    picked: Vec<bool>,
    focus: Vec<FocusHandle>,
    answered: bool,
}

impl EventEmitter<Chosen> for Preview {}

impl Preview {
    fn new(settings: Arc<Registry>, import: Import, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // One per setting, then Cancel and Import.
        let focus: Vec<FocusHandle> = (0..import.changes.len() + 2).map(|_| cx.focus_handle()).collect();
        dialog::open(focus.clone(), window, cx);
        window.focus(&focus[0], cx);
        Self {
            settings,
            picked: vec![true; import.changes.len()],
            import,
            focus,
            answered: false,
        }
    }

    fn answer(&mut self, apply: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.answered {
            return;
        }
        self.answered = true;
        dialog::close(window, cx);
        cx.emit(Chosen(apply.then(|| {
            let picked = self.import.changes.iter().zip(&self.picked);
            picked.filter(|(_, p)| **p).map(|(c, _)| c.clone()).collect()
        })));
    }
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let rows = self.import.changes.iter().enumerate().map(|(i, change)| {
            let this = cx.entity().downgrade();
            let from = shown(&value_text(&self.settings, change.key, &change.from), cx);
            let to = shown(&value_text(&self.settings, change.key, &change.to), cx);
            div()
                .flex()
                .items_center()
                .gap(px(16.0))
                .child(
                    div().flex_1().min_w_0().child(
                        Checkbox::new(("change", i), label(change.key), self.picked[i])
                            .track_focus(&self.focus[i])
                            .on_change(move |on, _, cx| {
                                let _ = this.update(cx, |this, cx| {
                                    this.picked[i] = on;
                                    cx.notify();
                                });
                            }),
                    ),
                )
                .child(
                    div()
                        .w(px(240.0))
                        .flex_none()
                        .truncate()
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_muted)
                        .child(SharedString::from(format!("{from} → {to}"))),
                )
        });
        let list = div()
            .id("settings-changes")
            .flex()
            .flex_col()
            .gap(px(8.0))
            .max_h(px(360.0))
            .overflow_y_scroll()
            .children(rows)
            .scrollbar();
        let none = self.picked.iter().all(|p| !p);
        let end = self.focus.len() - 1;
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("transfer-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .track_focus(&self.focus[end - 1])
                    .on_click(cx.listener(|this, _, window, cx| this.answer(false, window, cx))),
            )
            .child(
                Button::new("transfer-apply", msg!("settings-transfer-apply"))
                    .variant(ButtonVariant::Primary)
                    .disabled(none)
                    .track_focus(&self.focus[end])
                    .on_click(cx.listener(|this, _, window, cx| this.answer(true, window, cx))),
            );
        let left_out = self.import.left_out;
        let this = cx.entity().downgrade();
        Dialog::new(msg!("settings-transfer-previewTitle"))
            .size(DialogSize::Lg)
            .description(msg!("settings-transfer-previewDescription"))
            .on_close(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.answer(false, window, cx));
            })
            .body(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(list)
                    .when(left_out > 0, |d| {
                        d.child(
                            div()
                                .text_size(text_px(text::XS.size))
                                .text_color(theme.palette.text_muted)
                                .child(t(&msg!("settings-transfer-leftOut", count = left_out), cx)),
                        )
                    }),
            )
            .footer(footer)
    }
}

/// The rows "export", "import" and "reset everything" of *Advanced*.
pub struct SettingsTransfer {
    settings: Arc<Registry>,
    shell: WeakEntity<Shell>,
    preview: Option<(Entity<Preview>, Subscription)>,
    confirm: Option<(Entity<ConfirmDialog>, Subscription)>,
}

impl std::fmt::Debug for SettingsTransfer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsTransfer").finish_non_exhaustive()
    }
}

impl SettingsTransfer {
    /// The rows.
    #[must_use]
    pub fn new(settings: Arc<Registry>, shell: WeakEntity<Shell>) -> Self {
        Self {
            settings,
            shell,
            preview: None,
            confirm: None,
        }
    }

    fn export(&self, cx: &mut Context<Self>) {
        let home = PathBuf::from(crate::discovery::home_dir());
        let chosen = cx.prompt_for_new_path(&home, Some("nexora-settings.json"));
        let text = exchange::export(&self.settings);
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(path))) = chosen.await else {
                return;
            };
            let written = cx
                .background_spawn(async move { std::fs::write(path, text).map_err(AppError::internal) })
                .await;
            cx.update(|cx| done(written, msg!("settings-transfer-exported"), cx));
        })
        .detach();
    }

    fn import(window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t(&msg!("settings-transfer-import"), cx)),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let read = async move {
                let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= exchange::MAX_FILE);
                small.then(|| std::fs::read_to_string(&path).ok()).flatten()
            };
            let text = cx.background_spawn(read).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.show(text.as_deref().unwrap_or_default(), window, cx);
            });
        })
        .detach();
    }

    /// Shows what the file `text` would change.
    pub(crate) fn show(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let import = match exchange::read(&self.settings, text) {
            Ok(import) => import,
            Err(e) => {
                let newer = e.code() == ErrorCode::InvalidArgument
                    && e.params().get("field").is_some_and(|f| f == "version");
                let why = if newer {
                    msg!("settings-transfer-newer")
                } else {
                    msg!("settings-transfer-notAFile")
                };
                Toasts::error(why, ToastOptions::default(), cx);
                return;
            }
        };
        if import.changes.is_empty() {
            let why = msg!("settings-transfer-nothing", count = import.left_out);
            Toasts::info(why, ToastOptions::default(), cx);
            return;
        }
        let settings = self.settings.clone();
        let preview = cx.new(|cx| Preview::new(settings, import, window, cx));
        let answer = cx.subscribe_in(&preview, window, |this, _, chosen: &Chosen, window, cx| {
            this.preview = None;
            if let Some(changes) = &chosen.0 {
                let values: Vec<_> = changes.iter().map(|c| (c.key, c.to.to_json())).collect();
                let result = this.settings.set(&values);
                let said = msg!("settings-transfer-imported", count = changes.len());
                this.applied(result, said, window, cx);
            }
            cx.notify();
        });
        self.preview = Some((preview, answer));
        cx.notify();
    }

    /// Says it, and draws the page again with the new values.
    fn applied(&self, result: Result<(), AppError>, said: Msg, window: &mut Window, cx: &mut Context<Self>) {
        done(result, said, cx);
        let shell = self.shell.clone();
        window.defer(cx, move |window, cx| {
            let _ = shell.update(cx, |s, cx| s.redraw_page(window, cx));
        });
    }

    #[cfg(test)]
    pub(crate) fn pick_for_test(&self, key: &str, on: bool, cx: &mut Context<Self>) {
        let (preview, _) = self.preview.as_ref().unwrap();
        preview.update(cx, |p, _| {
            let at = p.import.changes.iter().position(|c| c.key == key).unwrap();
            p.picked[at] = on;
        });
    }

    #[cfg(test)]
    pub(crate) fn answer_for_test(&self, apply: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (preview, _) = self.preview.as_ref().unwrap();
        preview.update(cx, |p, cx| p.answer(apply, window, cx));
    }

    fn ask_reset(&mut self, keys: Vec<&'static str>, window: &mut Window, cx: &mut Context<Self>) {
        let spec = reset_confirmation(msg!("settings-reset-allTitle"), &keys);
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let answer = cx.subscribe_in(
            &dialog,
            window,
            move |this, _, outcome: &ConfirmOutcome, window, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    let result = this.settings.reset(&keys);
                    this.applied(result, msg!("settings-reset-done"), window, cx);
                }
                cx.notify();
            },
        );
        self.confirm = Some((dialog, answer));
        cx.notify();
    }
}

impl Render for SettingsTransfer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let keys: Vec<&'static str> = self.settings.schema().map(|d| d.key).collect();
        let changed = modified(&self.settings, &keys);
        let export = Button::new("settings-export", msg!("settings-transfer-export"))
            .icon(IconName::Download)
            .disabled(changed.is_empty())
            .on_click(cx.listener(|this, _, _, cx| this.export(cx)));
        let import = Button::new("settings-import", msg!("settings-transfer-import"))
            .icon(IconName::Upload)
            .on_click(cx.listener(|_, _, window, cx| Self::import(window, cx)));
        let count = changed.len();
        let reset = Button::new("settings-reset", msg!("settings-reset-button"))
            .icon(IconName::RotateCcw)
            .disabled(changed.is_empty())
            .on_click(cx.listener(move |this, _, window, cx| this.ask_reset(changed.clone(), window, cx)));
        div()
            .flex()
            .flex_col()
            .child(action_row(
                0,
                &msg!("settings-transfer-exportTitle"),
                msg!("settings-transfer-exportDescription"),
                export,
                cx,
            ))
            .child(action_row(
                1,
                &msg!("settings-transfer-importTitle"),
                msg!("settings-transfer-importDescription"),
                import,
                cx,
            ))
            .child(action_row(
                2,
                &msg!("settings-reset-all"),
                msg!("settings-reset-allDescription", count = count),
                reset,
                cx,
            ))
            .children(self.preview.as_ref().map(|(p, _)| p.clone()))
            .children(self.confirm.as_ref().map(|(c, _)| c.clone()))
    }
}

#[cfg(test)]
mod tests {
    use nexora_i18n::{Catalog, Lang};

    use super::*;

    #[test]
    fn every_setting_has_a_name_in_a_preview() {
        for lang in [Lang::En, Lang::Fr] {
            let catalog = Catalog::new(lang);
            for d in nexora_settings::definitions::all() {
                let name = catalog.format(&label(d.key));
                assert!(!name.starts_with("settings-keys-"), "{name}");
            }
        }
    }
}
