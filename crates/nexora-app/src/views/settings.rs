//! The settings: *General* (language, folders) and *Appearance*
//! (theme, accent, size, density, transparency, animations, sidebar and
//! panels). Every control writes the registry at once;
//! the numbers take their bounds from the registry definitions.

use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Toggled, WeakEntity,
    Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_core::events::SETTINGS_CHANGED;
use nexora_i18n::{Lang, Msg, Text, msg};
use nexora_settings::definitions;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{ACCENT_PRESETS, Rgb, Theme, radius, text};
use nexora_widgets::choice::{Choice, SegmentedControl, Switch};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::EmptyState;
use nexora_widgets::field::Field;
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::input::TextField;
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use super::settings_generic::GenericSettings;
use super::settings_transfer::{self, SettingsTransfer};
use crate::commands::Action;
use crate::nav::{Page, Route, SettingsSection};
use crate::shell::Shell;
use crate::startup::Services;

/// The choice of a language: its name, in its own language; one not wholly
/// translated says so.
fn language_option(lang: Lang) -> SelectOption {
    let label = match nexora_i18n::completeness(lang) {
        100 => Text::data(lang.name()),
        percent => msg!(
            "settings-general-languagePartial",
            language = lang.name(),
            percent = i64::from(percent)
        )
        .into(),
    };
    SelectOption::new(lang.tag(), label)
}

pub(crate) fn accent_label(id: &str) -> Msg {
    match id {
        "blue" => msg!("settings-appearance-accents-blue"),
        "teal" => msg!("settings-appearance-accents-teal"),
        "green" => msg!("settings-appearance-accents-green"),
        "orange" => msg!("settings-appearance-accents-orange"),
        "pink" => msg!("settings-appearance-accents-pink"),
        _ => msg!("settings-appearance-accents-indigo"),
    }
}

/// The settings view, on one section.
pub struct SettingsView {
    section: SettingsSection,
    shell: WeakEntity<Shell>,
    services: Arc<Services>,
    language: Entity<Select>,
    custom_accent: Entity<TextField>,
    projects: Option<Entity<super::settings_projects::ProjectsSettings>>,
    workspaces: Option<Entity<super::settings_workspaces::WorkspacesSettings>>,
    github: Option<Entity<super::github::settings::GitHubSettings>>,
    gemini: Option<Entity<super::settings_gemini::GeminiSettings>>,
    terminal: Option<Entity<super::settings_terminal::TerminalSettings>>,
    editor: Option<Entity<super::settings_editor::EditorSettings>>,
    shortcuts: Option<Entity<super::settings_shortcuts::ShortcutSettings>>,
    notifications: Option<Entity<super::settings_notifications::NotificationSettings>>,
    updates: Option<Entity<super::settings_updates::UpdateSettings>>,
    storage: Option<Entity<super::settings_storage::StorageSettings>>,
    transfer: Option<Entity<SettingsTransfer>>,
    generic: Option<Entity<GenericSettings>>,
    /// Size, density and transparency (Appearance).
    size: Option<Entity<GenericSettings>>,
    search: Entity<TextField>,
    results: Vec<(SettingsSection, Entity<GenericSettings>)>,
    confirm: Option<Entity<ConfirmDialog>>,
    /// The page is built again, with the values that changed.
    redraw: bool,
    subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for SettingsView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsView")
            .field("section", &self.section)
            .finish_non_exhaustive()
    }
}

impl SettingsView {
    /// The settings, open on `section`.
    #[allow(
        clippy::too_many_lines,
        reason = "the controls of every section, one after the other"
    )]
    pub fn new(
        section: SettingsSection,
        shell: WeakEntity<Shell>,
        services: Arc<Services>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = services.settings.clone();
        let system = Lang::from_locale(&nexora_platform::locale::user_locale());
        let mut options = vec![SelectOption::new(
            "system",
            msg!("settings-general-languageSystem", language = system.name()),
        )];
        options.extend(Lang::TRANSLATED.iter().map(|l| language_option(*l)));
        if nexora_platform::env::DEV_BUILD {
            options.push(SelectOption::new(
                "en-XA",
                msg!("settings-general-languagePseudo"),
            ));
        }
        let current = SharedString::from(settings.string(definitions::LANGUAGE));
        let language = cx.new(|cx| {
            Select::new(
                "language",
                msg!("settings-general-languageLabel"),
                options,
                Some(current),
                cx,
            )
        });
        let custom_accent = cx.new(|cx| {
            TextField::new(
                msg!("settings-appearance-customAccent"),
                msg!("settings-appearance-customAccentPlaceholder"),
                window,
                cx,
            )
        });
        let search = cx.new(|cx| {
            TextField::new(
                msg!("settings-search-label"),
                msg!("settings-search-placeholder"),
                window,
                cx,
            )
        });
        let mut subscriptions = vec![
            cx.subscribe_in(
                &search,
                window,
                |this: &mut Self, field, _: &Changed, window, cx| {
                    let query = field.read(cx).text(cx).to_string();
                    this.find(&query, window, cx);
                },
            ),
            cx.subscribe(&language, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.set(definitions::LANGUAGE, serde_json::json!(e.0.as_ref()), cx);
            }),
            cx.subscribe(&custom_accent, |this: &mut Self, field, _: &Changed, cx| {
                let value = field.read(cx).text(cx).trim().to_string();
                if let Some(color) = Rgb::parse(&value) {
                    this.set(definitions::ACCENT, serde_json::json!(color.to_hex()), cx);
                }
            }),
        ];
        observe_events(cx, &[SETTINGS_CHANGED], |this: &mut Self, _, cx| {
            let value = SharedString::from(this.services.settings.string(definitions::LANGUAGE));
            this.language.update(cx, |s, cx| s.set_value(Some(value), cx));
            cx.notify();
        });
        subscriptions.shrink_to_fit();
        Self {
            section,
            projects: (section == SettingsSection::Projects).then(|| {
                cx.new(|cx| super::settings_projects::ProjectsSettings::new(services.clone(), window, cx))
            }),
            editor: (section == SettingsSection::General).then(|| {
                cx.new(|cx| super::settings_editor::EditorSettings::new(services.clone(), window, cx))
            }),
            terminal: (section == SettingsSection::Terminal).then(|| {
                cx.new(|cx| super::settings_terminal::TerminalSettings::new(services.clone(), window, cx))
            }),
            shortcuts: (section == SettingsSection::Shortcuts).then(|| {
                let settings = services.settings.clone();
                cx.new(|cx| super::settings_shortcuts::ShortcutSettings::new(settings, window, cx))
            }),
            notifications: (section == SettingsSection::Notifications).then(|| {
                cx.new(|cx| {
                    super::settings_notifications::NotificationSettings::new(services.settings.clone(), cx)
                })
            }),
            updates: (section == SettingsSection::Updates).then(|| {
                cx.new(|cx| super::settings_updates::UpdateSettings::new(services.clone(), shell.clone(), cx))
            }),
            storage: (section == SettingsSection::Storage).then(|| {
                cx.new(|cx| {
                    super::settings_storage::StorageSettings::new(services.clone(), shell.clone(), window, cx)
                })
            }),
            workspaces: (section == SettingsSection::Workspaces).then(|| {
                cx.new(|cx| {
                    super::settings_workspaces::WorkspacesSettings::new(
                        services.clone(),
                        shell.clone(),
                        window,
                        cx,
                    )
                })
            }),
            gemini: (section == SettingsSection::Git).then(|| {
                cx.new(|cx| {
                    super::settings_gemini::GeminiSettings::new(services.assistant.clone(), window, cx)
                })
            }),
            github: (section == SettingsSection::GitHub).then(|| {
                cx.new(|cx| {
                    super::github::settings::GitHubSettings::new(services.clone(), shell.clone(), window, cx)
                })
            }),
            transfer: (section == SettingsSection::Advanced)
                .then(|| cx.new(|_| SettingsTransfer::new(services.settings.clone(), shell.clone()))),
            generic: generic_keys(section)
                .map(|keys| match keys {
                    // Windows never starts a copy that can be moved.
                    [first, rest @ ..]
                        if *first == definitions::START_WITH_SYSTEM
                            && crate::startup::portable().is_some() =>
                    {
                        rest
                    }
                    all => all,
                })
                .map(|keys| cx.new(|cx| GenericSettings::new(&services, keys, window, cx))),
            size: (section == SettingsSection::Appearance)
                .then(|| cx.new(|cx| GenericSettings::new(&services, APPEARANCE_SIZE, window, cx))),
            search,
            results: Vec::new(),
            shell,
            services,
            language,
            custom_accent,
            confirm: None,
            redraw: false,
            subscriptions,
        }
    }

    /// Shows the settings matching `query` instead of the section.
    fn find(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        let services = self.services.clone();
        let found: Vec<&'static str> = {
            let definitions: Vec<_> = services.settings.schema().copied().collect();
            super::settings_generic::search(&definitions, query, |m| t(m, cx).to_string())
                .into_iter()
                .map(|d| d.key)
                .collect()
        };
        self.results = SettingsSection::ALL
            .into_iter()
            .filter(|s| {
                services
                    .extensions
                    .offers(nexora_plugins::Point::Settings, s.id())
            })
            .filter_map(|section| {
                let keys: Vec<&'static str> = found
                    .iter()
                    .copied()
                    .filter(|k| {
                        services
                            .settings
                            .definition(k)
                            .is_some_and(|d| super::settings_generic::section_of(d) == section)
                    })
                    .collect();
                (!keys.is_empty()).then(|| {
                    (
                        section,
                        cx.new(|cx| GenericSettings::new(&services, &keys, window, cx)),
                    )
                })
            })
            .collect();
        cx.notify();
    }

    fn results(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.results.is_empty() {
            return vec![
                EmptyState::new(IconName::SearchX, msg!("settings-search-none"))
                    .description(msg!("settings-search-noneDescription"))
                    .into_any_element(),
            ];
        }
        self.results
            .iter()
            .map(|(section, rows)| {
                let target = *section;
                let shell = self.shell.clone();
                let title = div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(text_px(text::SM.size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(Icon::new(section.icon()).size(IconSize::Sm))
                            .child(t(&section.label(), cx)),
                    )
                    .child(
                        Button::new(
                            ("open-section", *section as usize),
                            msg!("settings-search-openSection"),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Xs)
                        .on_click(move |_, window, cx| {
                            let _ = shell.update(cx, |s, cx| s.navigate(Route::Settings(target), window, cx));
                        }),
                    );
                div()
                    .flex()
                    .flex_col()
                    .mb(px(24.0))
                    .child(title)
                    .child(rows.clone())
                    .into_any_element()
            })
            .collect()
    }

    fn set(&self, key: &str, value: serde_json::Value, cx: &mut Context<Self>) {
        if let Err(e) = self.services.settings.set(&[(key, value)]) {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
        cx.notify();
    }

    fn nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let sections: Vec<_> = SettingsSection::ALL
            .into_iter()
            .filter(|s| crate::extensions::has_section(*s, cx))
            .collect();
        let searching = !self.results.is_empty() || !self.search.read(cx).text(cx).trim().is_empty();
        div()
            .id("settings-sections")
            .accessible(Role::Navigation, t(&msg!("settings-sections-label"), cx))
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(2.0))
            .w(px(208.0))
            .p(px(8.0))
            .border_r_1()
            .border_color(theme.palette.border)
            .child(div().mb(px(8.0)).child(self.search.clone()))
            .children(sections.into_iter().map(|section| {
                let active = section == self.section && !searching;
                let label = t(&section.label(), cx);
                let shell = self.shell.clone();
                div()
                    .id(("section", section as usize))
                    .accessible(Role::Link, label.clone())
                    .aria_selected(active)
                    .tab_index(0)
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(28.0))
                    .px(px(8.0))
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .map(|d| {
                        if active {
                            d.bg(theme.palette.surface).text_color(theme.palette.text)
                        } else {
                            d.text_color(theme.palette.text_muted)
                        }
                    })
                    .hover(|s| s.bg(theme.palette.surface_hover).text_color(theme.palette.text))
                    .focus_visible(|s| s.border_1().border_color(theme.accent.color))
                    .child(Icon::new(section.icon()).size(IconSize::Sm))
                    .child(label)
                    .on_click(move |_, window, cx| {
                        let _ = shell.update(cx, |s, cx| s.navigate(Route::Settings(section), window, cx));
                    })
            }))
            .child(self.extensions_link(&theme, cx))
    }

    /// The extensions have their own page: the same one opens from here.
    fn extensions_link(&self, theme: &Theme, cx: &App) -> impl IntoElement + use<> {
        let label = t(&Page::Extensions.label(), cx);
        let shell = self.shell.clone();
        let p = theme.palette;
        div()
            .id("section-extensions")
            .accessible(Role::Link, label.clone())
            .tab_index(0)
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(28.0))
            .px(px(8.0))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .text_color(p.text_muted)
            .hover(move |s| s.bg(p.surface_hover).text_color(p.text))
            .focus_visible(|s| s.border_1().border_color(theme.accent.color))
            .child(Icon::new(Page::Extensions.icon()).size(IconSize::Sm))
            .child(label)
            .child(div().flex_1())
            .child(Icon::new(IconName::ArrowRight).size(IconSize::Sm))
            .on_click(move |_, window, cx| {
                let _ = shell.update(cx, |s, cx| s.navigate(Route::Page(Page::Extensions), window, cx));
            })
    }

    #[allow(clippy::too_many_lines, reason = "one builder per section, in screen order")]
    fn general(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let language = section(
            &msg!("settings-general-language"),
            Some(&msg!("settings-general-languageDescription")),
            div().w(px(256.0)).child(Field::new(
                msg!("settings-general-languageLabel"),
                self.language.clone(),
            )),
            cx,
        );
        let paths = &self.services.paths;
        let rows: [(Msg, SharedString, bool); 3] = [
            (
                msg!("settings-general-version"),
                crate::views::dashboard::VERSION.into(),
                false,
            ),
            (
                msg!("settings-general-dataFolder"),
                paths.data.display().to_string().into(),
                true,
            ),
            (
                msg!("settings-general-logsFolder"),
                paths.logs.display().to_string().into(),
                true,
            ),
        ];
        let theme = cx.global::<Theme>().clone();
        let about = section(
            &msg!("settings-general-about"),
            None,
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .children(rows.into_iter().map(|(label, value, mono)| {
                    div()
                        .flex()
                        .gap(px(24.0))
                        .child(
                            div()
                                .w(px(140.0))
                                .flex_none()
                                .text_color(theme.palette.text_faint)
                                .child(t(&label, cx)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .when(mono, |d| {
                                    d.font(nexora_ui::fonts::mono()).text_size(text_px(text::XS.size))
                                })
                                .child(value),
                        )
                })),
            cx,
        );
        let editor = self
            .editor
            .clone()
            .map_or_else(|| div().into_any_element(), IntoElement::into_any_element);
        let startup = self.generic.clone().map_or_else(
            || div().into_any_element(),
            |rows| section(&msg!("settings-general-startup"), None, rows, cx),
        );
        vec![language, startup, editor, about]
    }

    fn generic_section(&self, title: &Msg, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.generic
            .clone()
            .map(|rows| section(title, None, rows, cx))
            .into_iter()
            .collect()
    }

    /// Asks before `then`, which clears something.
    fn ask(
        &mut self,
        spec: Confirmation,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let confirm = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        self.subscriptions.push(cx.subscribe_in(
            &confirm,
            window,
            move |this, _, outcome: &ConfirmOutcome, window, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    then(this, cx);
                }
                if std::mem::take(&mut this.redraw) {
                    let shell = this.shell.clone();
                    window.defer(cx, move |window, cx| {
                        let _ = shell.update(cx, |s, cx| s.redraw_page(window, cx));
                    });
                }
                cx.notify();
            },
        ));
        self.confirm = Some(confirm);
        cx.notify();
    }

    /// The settings of the section shown that are not at their default. The
    /// shortcuts have a button of their own.
    fn modified_here(&self) -> Vec<&'static str> {
        if matches!(
            self.section,
            SettingsSection::Shortcuts | SettingsSection::Advanced
        ) {
            return Vec::new();
        }
        let settings = &self.services.settings;
        let keys: Vec<&'static str> = settings
            .schema()
            .filter(|d| super::settings_generic::section_of(d) == self.section)
            .map(|d| d.key)
            .collect();
        settings_transfer::modified(settings, &keys)
    }

    fn header(&self, searching: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let reset = (!searching && !self.modified_here().is_empty()).then(|| {
            Button::new("reset-section", msg!("settings-reset-section"))
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .icon(IconName::RotateCcw)
                .on_click(cx.listener(|this, _, window, cx| this.reset_section(window, cx)))
        });
        ViewHeader::new(Page::Settings.icon(), Page::Settings.label()).action(div().children(reset))
    }

    fn reset_section(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let keys = self.modified_here();
        let name = t(&self.section.label(), cx).to_string();
        let title = msg!("settings-reset-sectionTitle", section = name);
        let spec = settings_transfer::reset_confirmation(title, &keys);
        self.ask(spec, window, cx, move |this, cx| {
            done(
                this.services.settings.reset(&keys),
                msg!("settings-reset-done"),
                cx,
            );
            this.redraw = true;
        });
    }

    fn clear_search_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let spec = Confirmation::new(
            msg!("settings-privacy-searchClearTitle"),
            msg!("settings-privacy-clear"),
        );
        self.ask(spec, window, cx, |this, cx| {
            let file = crate::search::file(&this.services.paths.data);
            let cleared = match std::fs::remove_file(&file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(AppError::internal(e)),
                _ => Ok(()),
            };
            done(cleared, msg!("settings-privacy-searchCleared"), cx);
        });
    }

    fn clear_notifications(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let spec = Confirmation::new(
            msg!("settings-privacy-notificationsClearTitle"),
            msg!("settings-privacy-clear"),
        );
        self.ask(spec, window, cx, |this, cx| {
            let center = this.services.notifications.clone();
            let task = cx.background_spawn(async move { center.clear() });
            cx.spawn(async move |_, cx| {
                let result = task.await;
                cx.update(|cx| done(result, msg!("settings-privacy-notificationsCleared"), cx));
            })
            .detach();
        });
    }

    fn forget_secrets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(
            msg!("settings-privacy-secretsTitle"),
            msg!("settings-privacy-secretsConfirm"),
        );
        spec.consequences = vec![
            msg!("settings-privacy-secretsGitHub").into(),
            msg!("settings-privacy-secretsGemini").into(),
            msg!("settings-privacy-secretsVariables").into(),
        ];
        self.ask(spec, window, cx, |this, cx| {
            let (storage, github) = (this.services.storage.clone(), this.services.github.clone());
            let task = cx.background_spawn(async move {
                github.logout()?;
                storage.forget_secrets().map(drop)
            });
            cx.spawn(async move |_, cx| {
                let result = task.await;
                cx.update(|cx| done(result, msg!("settings-privacy-secretsCleared"), cx));
            })
            .detach();
        });
    }

    /// Writes the diagnostic file where the user chooses.
    fn export_diagnostic(&self, cx: &mut Context<Self>) {
        let storage = self.services.storage.clone();
        let folder = std::path::PathBuf::from(crate::discovery::home_dir());
        let chosen = cx.prompt_for_new_path(&folder, Some("nexora-diagnostic.txt"));
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(path))) = chosen.await else {
                return;
            };
            let result = cx
                .background_spawn(async move { storage.write_diagnostic(&path) })
                .await;
            cx.update(|cx| done(result, msg!("settings-advanced-diagnosticDone"), cx));
        })
        .detach();
    }

    /// A switch per kind of statistic. What cannot be counted again is
    /// only forgotten after a confirmation.
    fn statistics(&self, cx: &mut Context<Self>) -> AnyElement {
        use crate::stats::Topic;
        let theme = cx.global::<Theme>().clone();
        let rows: Vec<_> = Topic::ALL
            .into_iter()
            .enumerate()
            .map(|(i, topic)| {
                let key = topic.key();
                let on = self.services.settings.bool(key);
                let this = cx.entity().downgrade();
                let switch = Switch::new(key, super::settings_generic::label(key), on)
                    .description(super::settings_generic::description(key))
                    .on_change(move |on, window, cx| {
                        let _ = this.update(cx, |this, cx| this.set_statistic(topic, on, window, cx));
                    });
                div()
                    .when(i > 0, |d| {
                        d.mt(px(12.0))
                            .pt(px(12.0))
                            .border_t_1()
                            .border_color(theme.palette.border)
                    })
                    .child(switch)
            })
            .collect();
        section(
            &msg!("settings-privacy-statsTitle"),
            Some(&msg!("settings-privacy-statsDescription")),
            div().flex().flex_col().children(rows),
            cx,
        )
    }

    fn set_statistic(
        &mut self,
        topic: crate::stats::Topic,
        on: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::stats::Topic;
        let set = move |this: &mut Self, cx: &mut Context<Self>| {
            this.set(topic.key(), serde_json::json!(on), cx);
        };
        if on || matches!(topic, Topic::Commits | Topic::Tasks) {
            set(self, cx);
            return;
        }
        let mut spec = Confirmation::new(
            super::settings_generic::label(topic.key()),
            msg!("settings-privacy-statsConfirm"),
        );
        spec.description = Some(msg!("settings-privacy-statsForget").into());
        self.ask(spec, window, cx, set);
    }

    #[allow(clippy::too_many_lines, reason = "one tree, one row per kind of data")]
    fn privacy(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.global::<Theme>().clone();
        let points = [
            msg!("settings-privacy-localData"),
            msg!("settings-privacy-localSecrets"),
            msg!("settings-privacy-localNetwork"),
            msg!("settings-privacy-localTelemetry"),
        ];
        let local = section(
            &msg!("settings-privacy-localTitle"),
            Some(&msg!("settings-privacy-localDescription")),
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .children(points.iter().map(|point| {
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.0))
                        .text_size(text_px(text::SM.size))
                        .child(
                            div()
                                .flex_none()
                                .pt(px(2.0))
                                .text_color(theme.palette.success)
                                .child(Icon::new(IconName::Check).size(IconSize::Sm)),
                        )
                        .child(div().flex_1().min_w_0().child(t(point, cx)))
                })),
            cx,
        );
        let search_button = Button::new("clear-search", msg!("settings-privacy-clear"))
            .icon(IconName::Trash2)
            .on_click(cx.listener(|this, _, window, cx| this.clear_search_history(window, cx)))
            .into_any_element();
        let notifications_button = Button::new("clear-notifications", msg!("settings-privacy-clear"))
            .icon(IconName::Trash2)
            .on_click(cx.listener(|this, _, window, cx| this.clear_notifications(window, cx)))
            .into_any_element();
        let secrets_button = Button::new("forget-secrets", msg!("settings-privacy-clear"))
            .icon(IconName::Trash2)
            .on_click(cx.listener(|this, _, window, cx| this.forget_secrets(window, cx)))
            .into_any_element();
        let rows = vec![
            action_row(
                0,
                &msg!("settings-privacy-search"),
                msg!("settings-privacy-searchDescription"),
                search_button,
                cx,
            ),
            action_row(
                1,
                &msg!("settings-privacy-notifications"),
                msg!("settings-privacy-notificationsDescription"),
                notifications_button,
                cx,
            ),
            action_row(
                2,
                &msg!("settings-privacy-secrets"),
                msg!("settings-privacy-secretsDescription"),
                secrets_button,
                cx,
            ),
        ];
        let clear = section(
            &msg!("settings-privacy-clearTitle"),
            Some(&msg!("settings-privacy-clearDescription")),
            div().flex().flex_col().children(rows),
            cx,
        );
        let mut sections = vec![local, self.statistics(cx)];
        sections.extend(self.generic_section(&msg!("settings-privacy-historyTitle"), cx));
        sections.push(clear);
        sections
    }

    fn advanced(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut sections = self.generic_section(&msg!("settings-advanced-logs"), cx);
        let theme = cx.global::<Theme>().clone();
        let paths = &self.services.paths;
        let folders = [
            (
                "reveal-logs",
                msg!("settings-general-logsFolder"),
                paths.logs.clone(),
            ),
            (
                "reveal-data",
                msg!("settings-general-dataFolder"),
                paths.data.clone(),
            ),
        ];
        let rows = folders.into_iter().enumerate().map(|(i, (id, label, path))| {
            let shown = path.display().to_string();
            div()
                .flex()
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
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.0))
                        .child(div().text_size(text_px(text::SM.size)).child(t(&label, cx)))
                        .child(
                            div()
                                .truncate()
                                .font(nexora_ui::fonts::mono())
                                .text_size(text_px(text::XS.size))
                                .text_color(theme.palette.text_muted)
                                .child(shown),
                        ),
                )
                .child(
                    Button::new(id, msg!("settings-advanced-reveal"))
                        .variant(ButtonVariant::Ghost)
                        .icon(IconName::FolderOpen)
                        .on_click(move |_, _, cx| {
                            if let Err(e) = nexora_platform::shell::reveal(&path) {
                                Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                            }
                        }),
                )
        });
        sections.push(section(
            &msg!("settings-advanced-folders"),
            Some(&msg!("settings-advanced-foldersDescription")),
            div().flex().flex_col().children(rows),
            cx,
        ));
        let export = Button::new("export-diagnostic", msg!("settings-advanced-diagnosticExport"))
            .icon(IconName::Download)
            .on_click(cx.listener(|this, _, _, cx| this.export_diagnostic(cx)));
        sections.push(section(
            &msg!("settings-advanced-diagnostic"),
            None,
            action_row(
                0,
                &msg!("settings-advanced-diagnosticTitle"),
                msg!("settings-advanced-diagnosticDescription"),
                export,
                cx,
            ),
            cx,
        ));
        if let Some(transfer) = self.transfer.clone() {
            sections.push(section(&msg!("settings-transfer-title"), None, transfer, cx));
        }
        sections
    }

    #[allow(clippy::too_many_lines, reason = "one builder per section, in screen order")]
    fn appearance(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let settings = self.services.settings.clone();
        let theme = cx.global::<Theme>().clone();
        let themes = vec![
            Choice::new("system", msg!("settings-appearance-themeSystem")),
            Choice::new("dark", msg!("settings-appearance-themeDark")),
            Choice::new("light", msg!("settings-appearance-themeLight")),
        ];
        let this = cx.entity().downgrade();
        let set_theme = this.clone();
        let theme_section = section(
            &msg!("settings-appearance-theme"),
            Some(&msg!("settings-appearance-themeDescription")),
            div().flex().child(
                SegmentedControl::new(
                    "theme",
                    msg!("settings-appearance-theme"),
                    themes,
                    settings.string(definitions::THEME),
                )
                .on_change(move |value, _, cx| {
                    let _ = set_theme.update(cx, |this, cx| {
                        this.set(definitions::THEME, serde_json::json!(value.as_ref()), cx);
                    });
                }),
            ),
            cx,
        );
        let current = Rgb::parse(&settings.string(definitions::ACCENT));
        let swatches = ACCENT_PRESETS.iter().enumerate().map(|(i, (id, color))| {
            let selected = current == Some(*color);
            let label = t(&accent_label(id), cx);
            let color = *color;
            let set_accent = this.clone();
            div()
                .id(("accent", i))
                .accessible(Role::RadioButton, label)
                .aria_toggled(if selected { Toggled::True } else { Toggled::False })
                .tab_index(0)
                .flex()
                .items_center()
                .justify_center()
                .size(px(24.0))
                .rounded_full()
                .cursor_pointer()
                .bg(color)
                .text_color(color.readable_foreground())
                .when(selected, |d| d.border_2().border_color(theme.palette.text))
                .focus_visible(|s| s.border_2().border_color(theme.palette.text))
                .when(selected, |d| {
                    d.child(Icon::new(IconName::Check).size(IconSize::Xs))
                })
                .on_click(move |_, _, cx| {
                    let _ = set_accent.update(cx, |this, cx| {
                        this.set(definitions::ACCENT, serde_json::json!(color.to_hex()), cx);
                    });
                })
        });
        let accent = section(
            &msg!("settings-appearance-accent"),
            Some(&msg!("settings-appearance-accentDescription")),
            div()
                .id("accents")
                .accessible(Role::RadioGroup, t(&msg!("settings-appearance-accent"), cx))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .children(swatches)
                .child(div().w(px(1.0)).h(px(20.0)).mx(px(4.0)).bg(theme.palette.border))
                .child(div().w(px(128.0)).child(self.custom_accent.clone())),
            cx,
        );
        let set_motion = this;
        let motion = section(
            &msg!("settings-appearance-motion"),
            None,
            Switch::new(
                "reduce-motion",
                msg!("settings-appearance-reduceMotion"),
                settings.bool(definitions::REDUCE_MOTION),
            )
            .description(msg!("settings-appearance-reduceMotionDescription"))
            .on_change(move |on, _, cx| {
                let _ = set_motion.update(cx, |this, cx| {
                    this.set(definitions::REDUCE_MOTION, serde_json::json!(on), cx);
                });
            }),
            cx,
        );
        let terminal = section(
            &msg!("settings-appearance-terminal"),
            Some(&msg!("settings-appearance-terminalDescription")),
            div().flex().child(
                div()
                    .id("terminal-preview")
                    .accessible(Role::Image, t(&msg!("settings-appearance-terminalPreview"), cx))
                    .flex()
                    .gap(px(4.0))
                    .p(px(8.0))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(theme.palette.border)
                    .bg(theme.palette.bg)
                    .children(
                        theme
                            .palette
                            .ansi
                            .iter()
                            .map(|c| div().size(px(16.0)).rounded(px(radius::SM)).bg(*c)),
                    ),
            ),
            cx,
        );
        let size = self.size.clone().map(|rows| {
            section(
                &msg!("settings-appearance-size"),
                Some(&msg!("settings-appearance-sizeDescription")),
                rows,
                cx,
            )
        });
        let customize = self.shell.clone();
        let reset = self.shell.clone();
        let layout = section(
            &msg!("settings-appearance-layout"),
            Some(&msg!("settings-appearance-layoutDescription")),
            div()
                .flex()
                .gap(px(8.0))
                .child(
                    Button::new("customize-sidebar", msg!("settings-appearance-customizeSidebar"))
                        .icon(IconName::PanelLeft)
                        .on_click(move |_, window, cx| {
                            let _ = customize.update(cx, |s, cx| s.run(Action::CustomizeSidebar, window, cx));
                        }),
                )
                .child(
                    Button::new("reset-panels", msg!("settings-appearance-resetPanels"))
                        .variant(ButtonVariant::Ghost)
                        .icon(IconName::RotateCcw)
                        .on_click(move |_, _, cx| {
                            let _ = reset.update(cx, Shell::reset_panels);
                        }),
                ),
            cx,
        );
        let mut sections = vec![theme_section, accent];
        sections.extend(size);
        sections.extend([motion, layout, terminal]);
        sections
    }
}

/// The size settings of the Appearance section.
const APPEARANCE_SIZE: &[&str] = &[
    definitions::SCALE,
    definitions::FONT_SIZE,
    definitions::DENSITY,
    definitions::TRANSPARENCY,
];

/// The settings of a section drawn by [`GenericSettings`].
fn generic_keys(section: SettingsSection) -> Option<&'static [&'static str]> {
    match section {
        SettingsSection::Git => Some(&[
            definitions::GIT_PATH,
            definitions::GIT_PULL_STRATEGY,
            definitions::GIT_AUTO_FETCH,
            definitions::GIT_AUTO_FETCH_INTERVAL,
            definitions::GIT_PROTECTED_BRANCHES,
        ]),
        SettingsSection::Advanced => Some(&[definitions::LOG_LEVEL]),
        SettingsSection::Privacy => Some(&[definitions::SEARCH_HISTORY, definitions::CHECK_DEPENDENCIES]),
        SettingsSection::Notifications => Some(&[
            definitions::NOTIFY_SYSTEM_ALWAYS,
            definitions::DO_NOT_DISTURB,
            definitions::QUIET_HOURS,
            definitions::QUIET_FROM,
            definitions::QUIET_TO,
            definitions::QUIET_LETS_ERRORS,
        ]),
        SettingsSection::General => Some(&[
            definitions::START_WITH_SYSTEM,
            definitions::START_PAGE,
            definitions::EDITOR_AUTO_SAVE,
            definitions::EDITOR_AUTO_SAVE_DELAY,
            definitions::EDITOR_FONT_FAMILY,
            definitions::EDITOR_FONT_SIZE,
            definitions::EDITOR_LINE_HEIGHT,
            definitions::EDITOR_WHITESPACE,
            definitions::EDITOR_INDENT_GUIDES,
            definitions::EDITOR_WORD_WRAP,
            definitions::EDITOR_LIGATURES,
            definitions::EDITOR_MINIMAP,
            definitions::EDITOR_INLINE_BLAME,
            definitions::EDITOR_SUGGEST,
            definitions::EDITOR_FORMAT_ON_SAVE,
            definitions::EDITOR_INLAY_HINTS,
            definitions::EDITOR_LANGUAGE_SERVERS,
            definitions::EDITOR_INSERT_SPACES,
            definitions::EDITOR_TAB_SIZE,
            definitions::EDITOR_TIDY,
            definitions::EDITOR_OUTLINE,
            definitions::WORKSPACE_TERMINALS,
        ]),
        _ => None,
    }
}

/// A line of a section: what a button does, and the button.
pub(super) fn action_row(
    i: usize,
    title: &Msg,
    description: impl Into<Text>,
    button: impl IntoElement,
    cx: &App,
) -> gpui::Div {
    let theme = cx.global::<Theme>();
    div()
        .flex()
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
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(4.0))
                .child(div().text_size(text_px(text::SM.size)).child(t(title, cx)))
                .child(
                    div()
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_muted)
                        .child(nexora_ui::i18n::text(&description.into(), cx)),
                ),
        )
        .child(div().flex_none().child(button))
}

/// A toast with the result of clearing something.
pub(super) fn done(result: Result<(), AppError>, cleared: Msg, cx: &mut App) {
    match result {
        Ok(()) => {
            Toasts::success(cleared, ToastOptions::default(), cx);
        }
        Err(e) => {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
    }
}

pub(crate) fn section(
    title: &Msg,
    description: Option<&Msg>,
    content: impl IntoElement,
    cx: &App,
) -> AnyElement {
    let theme = cx.global::<Theme>();
    div()
        .flex()
        .flex_col()
        .mb(px(32.0))
        .child(
            div()
                .text_size(text_px(text::SM.size))
                .font_weight(FontWeight::SEMIBOLD)
                .child(t(title, cx)),
        )
        .when_some(description, |d, desc| {
            d.child(
                div()
                    .mt(px(2.0))
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_muted)
                    .child(t(desc, cx)),
            )
        })
        .child(
            div()
                .mt(px(12.0))
                .p(px(16.0))
                .rounded(px(radius::LG))
                .border_1()
                .border_color(theme.palette.border)
                .bg(theme.palette.bg_subtle)
                .child(content),
        )
        .into_any_element()
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let searching = !self.search.read(cx).text(cx).trim().is_empty();
        let sections = match self.section {
            _ if searching => self.results(cx),
            SettingsSection::General => self.general(cx),
            SettingsSection::Appearance => self.appearance(cx),
            SettingsSection::Projects => self
                .projects
                .clone()
                .map(IntoElement::into_any_element)
                .into_iter()
                .collect(),
            SettingsSection::Workspaces => self
                .workspaces
                .clone()
                .map(IntoElement::into_any_element)
                .into_iter()
                .collect(),
            SettingsSection::Terminal => self
                .terminal
                .clone()
                .map(IntoElement::into_any_element)
                .into_iter()
                .collect(),
            SettingsSection::GitHub => self
                .github
                .clone()
                .map(IntoElement::into_any_element)
                .into_iter()
                .collect(),
            SettingsSection::Updates => self
                .updates
                .clone()
                .map(IntoElement::into_any_element)
                .into_iter()
                .collect(),
            SettingsSection::Storage => self
                .storage
                .clone()
                .map(IntoElement::into_any_element)
                .into_iter()
                .collect(),
            SettingsSection::Git => {
                let gemini = self.gemini.clone().map(IntoElement::into_any_element);
                gemini
                    .into_iter()
                    .chain(self.generic_section(&msg!("settings-git-title"), cx))
                    .collect()
            }
            SettingsSection::Shortcuts => self
                .shortcuts
                .clone()
                .map(|list| {
                    section(
                        &msg!("settings-shortcuts-title"),
                        Some(&msg!("settings-shortcuts-description")),
                        list,
                        cx,
                    )
                })
                .into_iter()
                .collect(),
            SettingsSection::Notifications => {
                let table = self.notifications.clone().map(|table| {
                    section(
                        &msg!("settings-notifications-title"),
                        Some(&msg!("settings-notifications-description")),
                        table,
                        cx,
                    )
                });
                table
                    .into_iter()
                    .chain(self.generic_section(&msg!("settings-notifications-when"), cx))
                    .collect()
            }
            SettingsSection::Privacy => self.privacy(cx),
            SettingsSection::Advanced => self.advanced(cx),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.header(searching, cx))
            .child(
                div().flex().flex_1().min_h_0().child(self.nav(cx)).child(
                    div()
                        .id("settings-content")
                        .flex_1()
                        .min_w_0()
                        .overflow_y_scroll()
                        .child(div().max_w(px(720.0)).p(px(24.0)).children(sections))
                        .scrollbar(),
                ),
            )
            .when_some(self.confirm.clone(), ParentElement::child)
    }
}
