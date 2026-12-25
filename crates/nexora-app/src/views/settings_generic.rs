//! Settings drawn from the registry: one row per setting with the control of
//! its type (switch, choice, number, text), its description, a "Modified"
//! mark with a reset button, "Restart required", and the error of
//! a refused value under it. Also where every setting is shown, for the
//! search of the settings.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyElement, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_i18n::{Msg, Text, msg};
use nexora_settings::{Definition, Kind, Registry};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Submitted;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::Switch;
use nexora_widgets::feedback::{Badge, Tone};
use nexora_widgets::input::{NumberChanged, NumberInput, TextField};
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::{ButtonSize, ButtonVariant, IconButton, IconName};

use crate::nav::SettingsSection;
use crate::startup::Services;

/// The section that shows the settings of `definition`.
#[must_use]
pub fn section_of(definition: &Definition) -> SettingsSection {
    match definition.category {
        "general" | "editor" => SettingsSection::General,
        "backup" => SettingsSection::Storage,
        "appearance" => SettingsSection::Appearance,
        "discovery" => SettingsSection::Projects,
        "terminal" => SettingsSection::Terminal,
        "git" => SettingsSection::Git,
        "github" => SettingsSection::GitHub,
        "notifications" => SettingsSection::Notifications,
        "shortcuts" => SettingsSection::Shortcuts,
        "search" | "statistics" => SettingsSection::Privacy,
        "updates" => SettingsSection::Updates,
        _ => SettingsSection::Advanced,
    }
}

fn id(key: &str) -> String {
    key.replace('.', "-")
}

/// The name of a setting.
#[must_use]
pub fn label(key: &str) -> Msg {
    Msg::dynamic(nexora_i18n::msg_prefix!("settings-keys-"), &id(key))
}

/// What a setting does.
#[must_use]
pub fn description(key: &str) -> Msg {
    Msg::dynamic(nexora_i18n::msg_prefix!("settings-keyDescriptions-"), &id(key))
}

/// The name of the choice `value` of a setting.
pub(super) fn option(key: &str, value: &str) -> Msg {
    Msg::dynamic(
        nexora_i18n::msg_prefix!("settings-options-"),
        &format!("{}-{value}", id(key)),
    )
}

/// The settings found by `query` in their name, description or key (case
/// and accents of the query ignored), in the order of `definitions`.
pub fn search<'a>(
    definitions: impl IntoIterator<Item = &'a Definition>,
    query: &str,
    text_of: impl Fn(&Msg) -> String,
) -> Vec<&'a Definition> {
    let words: Vec<String> = query.split_whitespace().map(fold).collect();
    if words.is_empty() {
        return Vec::new();
    }
    definitions
        .into_iter()
        .filter(|d| !d.hidden)
        .filter(|d| {
            let haystack = fold(&format!(
                "{} {} {}",
                text_of(&label(d.key)),
                text_of(&description(d.key)),
                d.key
            ));
            words.iter().all(|w| haystack.contains(w.as_str()))
        })
        .collect()
}

/// Lower case without accents, to compare.
fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

enum Control {
    Switch,
    Choice(Entity<Select>),
    Number(Entity<NumberInput>),
    Text(Entity<TextField>),
}

/// A list of settings, drawn from their definitions.
pub struct GenericSettings {
    settings: Arc<Registry>,
    keys: Vec<&'static str>,
    controls: HashMap<&'static str, Control>,
    errors: HashMap<&'static str, AppError>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for GenericSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GenericSettings")
            .field("keys", &self.keys)
            .finish_non_exhaustive()
    }
}

impl GenericSettings {
    /// The rows of `keys`, with their saved values.
    pub fn new(
        services: &Services,
        keys: &[&'static str],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = services.settings.clone();
        let mut subscriptions = Vec::new();
        let mut controls = HashMap::new();
        for &key in keys {
            let Some(def) = settings.definition(key).copied() else {
                continue;
            };
            let control = match def.kind {
                Kind::Bool => Control::Switch,
                Kind::Enum { options } => {
                    let choices = options
                        .iter()
                        .map(|o| SelectOption::new(*o, option(key, o)))
                        .collect();
                    let value = Some(SharedString::from(settings.string(key)));
                    let select = cx.new(|cx| Select::new(id(key), label(key), choices, value, cx));
                    subscriptions.push(cx.subscribe(
                        &select,
                        move |this: &mut Self, _, e: &SelectChanged, cx| {
                            this.set(key, serde_json::json!(e.0.to_string()), cx);
                        },
                    ));
                    Control::Choice(select)
                }
                Kind::Int { min, max } => {
                    #[allow(clippy::cast_precision_loss, reason = "small values")]
                    let (value, min, max) = (settings.int(key) as f64, min as f64, max as f64);
                    let input = cx.new(|cx| {
                        let input = NumberInput::new(label(key), Some(value), window, cx);
                        if max > min { input.range(min, max) } else { input }
                    });
                    subscriptions.push(cx.subscribe(
                        &input,
                        move |this: &mut Self, _, e: &NumberChanged, cx| {
                            if let Some(v) = e.0 {
                                #[allow(clippy::cast_possible_truncation, reason = "bounded by the field")]
                                this.set(key, serde_json::json!(v.round() as i64), cx);
                            }
                        },
                    ));
                    Control::Number(input)
                }
                Kind::String { .. } => {
                    let value = settings.string(key);
                    let field = cx.new(|cx| {
                        let mut f = TextField::new(label(key), Text::data(""), window, cx);
                        f.set_text(&value, window, cx);
                        f
                    });
                    subscriptions.push(
                        cx.subscribe(&field, move |this: &mut Self, _, _: &Submitted, cx| {
                            this.commit_text(key, cx);
                        }),
                    );
                    let focus = field.focus_handle(cx);
                    subscriptions
                        .push(cx.on_blur(&focus, window, move |this, _, cx| this.commit_text(key, cx)));
                    Control::Text(field)
                }
            };
            controls.insert(key, control);
        }
        nexora_ui::state::observe_events(
            cx,
            &[nexora_core::events::SETTINGS_CHANGED],
            |_: &mut Self, _, cx| cx.notify(),
        );
        Self {
            settings,
            keys: keys
                .iter()
                .copied()
                .filter(|k| controls.contains_key(k))
                .collect(),
            controls,
            errors: HashMap::new(),
            _subscriptions: subscriptions,
        }
    }

    fn set(&mut self, key: &'static str, value: serde_json::Value, cx: &mut Context<Self>) {
        match self.settings.set(&[(key, value)]) {
            Ok(()) => {
                self.errors.remove(key);
            }
            Err(e) => {
                self.errors.insert(key, e);
            }
        }
        cx.notify();
    }

    fn commit_text(&mut self, key: &'static str, cx: &mut Context<Self>) {
        let Some(Control::Text(field)) = self.controls.get(key) else {
            return;
        };
        let value = field.read(cx).text(cx).trim().to_string();
        if value != self.settings.string(key) {
            self.set(key, serde_json::json!(value), cx);
        }
    }

    fn reset(&mut self, key: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(e) = self.settings.reset(&[key]) {
            self.errors.insert(key, e);
            cx.notify();
            return;
        }
        self.errors.remove(key);
        match self.controls.get(key) {
            Some(Control::Choice(select)) => {
                let value = SharedString::from(self.settings.string(key));
                select.update(cx, |s, cx| s.set_value(Some(value), cx));
            }
            Some(Control::Number(input)) => {
                #[allow(clippy::cast_precision_loss, reason = "small values")]
                let value = self.settings.int(key) as f64;
                input.update(cx, |i, cx| i.set_value(Some(value), window, cx));
            }
            Some(Control::Text(field)) => {
                let value = self.settings.string(key);
                field.update(cx, |f, cx| f.set_text(&value, window, cx));
            }
            Some(Control::Switch) | None => {}
        }
        cx.notify();
    }

    #[allow(clippy::too_many_lines, reason = "the two layouts of a row")]
    fn row(&self, index: usize, key: &'static str, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let Some(def) = self.settings.definition(key).copied() else {
            return div().into_any_element();
        };
        let modified = self.settings.is_modified(key);
        // Under the description, so the controls share one right edge.
        let marks = (modified || def.requires_restart).then(|| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(4.0))
                .h(px(24.0))
                .when(def.requires_restart, |d| {
                    d.child(Badge::new(msg!("settings-generic-restart")).tone(Tone::Warning))
                })
                .when(modified, |d| {
                    d.child(Badge::new(msg!("settings-generic-modified")).tone(Tone::Info))
                        .child(
                            IconButton::new(
                                ("reset", index),
                                IconName::RotateCcw,
                                msg!("settings-generic-reset"),
                            )
                            .size(ButtonSize::Xs)
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(move |this, _, window, cx| this.reset(key, window, cx))),
                        )
                })
        });
        let error = self.errors.get(key).map(|e| {
            div()
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.danger)
                .child(t(&Msg::error(e), cx))
        });
        let body = match self.controls.get(key) {
            Some(Control::Switch) => {
                let this = cx.entity().downgrade();
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.0))
                    .child(
                        Switch::new(("switch", index), label(key), self.settings.bool(key))
                            .description(description(key))
                            .on_change(move |on, _, cx| {
                                let _ = this.update(cx, |this, cx| this.set(key, serde_json::json!(on), cx));
                            }),
                    )
                    .children(marks)
                    .children(error)
            }
            control => {
                let control = match control {
                    Some(Control::Choice(c)) => c.clone().into_any_element(),
                    Some(Control::Number(c)) => c.clone().into_any_element(),
                    Some(Control::Text(c)) => c.clone().into_any_element(),
                    _ => div().into_any_element(),
                };
                div()
                    .flex()
                    .items_start()
                    .flex_1()
                    .min_w_0()
                    .gap(px(16.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.0))
                            .child(div().text_size(text_px(text::SM.size)).child(t(&label(key), cx)))
                            .child(
                                div()
                                    .text_size(text_px(text::XS.size))
                                    .text_color(theme.palette.text_muted)
                                    .child(t(&description(key), cx)),
                            )
                            .children(marks)
                            .children(error),
                    )
                    .child(div().flex_none().w(px(224.0)).child(control))
            }
        };
        div()
            .id(("setting", index))
            .flex()
            .items_start()
            .when(index > 0, |d| {
                d.mt(px(12.0))
                    .pt(px(12.0))
                    .border_t_1()
                    .border_color(theme.palette.border)
            })
            .child(body)
            .into_any_element()
    }
}

impl Render for GenericSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let keys = self.keys.clone();
        let rows: Vec<AnyElement> = keys
            .into_iter()
            .enumerate()
            .map(|(i, key)| self.row(i, key, &theme, cx))
            .collect();
        div().flex().flex_col().children(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_has_a_section_and_the_search_folds_accents() {
        let all = nexora_settings::definitions::all();
        let git = all.iter().find(|d| d.key == "git.pullStrategy").unwrap();
        assert_eq!(section_of(git), SettingsSection::Git);
        let log = all.iter().find(|d| d.key == "advanced.logLevel").unwrap();
        assert_eq!(section_of(log), SettingsSection::Advanced);
        let text_of = |m: &Msg| match m.key() {
            "settings-keys-git-pullStrategy" => "Stratégie de pull".to_string(),
            _ => String::new(),
        };
        let found = search(&all, "STRATEGIE", text_of);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].key, "git.pullStrategy");
        assert_eq!(
            search(&all, "terminal.fontSize", text_of)[0].key,
            "terminal.fontSize"
        );
        assert_eq!(search(&all, "   ", text_of).len(), 0);
    }
}
