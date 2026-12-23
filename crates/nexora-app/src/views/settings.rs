//! The settings: *General* (language, backups, folders) and *Appearance*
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
use nexora_db::backups::{BackupFile, BackupKind};
use nexora_i18n::{Lang, Msg, Text, msg};
use nexora_settings::{Kind, definitions};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{ACCENT_PRESETS, Rgb, Theme, radius, text};
use nexora_widgets::choice::{Choice, SegmentedControl, Switch};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState};
use nexora_widgets::field::Field;
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::input::{NumberChanged, NumberInput, TextField};
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use super::settings_generic::GenericSettings;
use crate::commands::Action;
use crate::nav::{Page, Route, SettingsSection};
use crate::shell::Shell;
use crate::startup::Services;

/// Language names, written in their own language and never translated.
fn language_name(lang: Lang) -> &'static str {
    match lang {
        Lang::Fr => "Français",
        _ => "English",
    }
}

fn kind_label(kind: BackupKind) -> Msg {
    match kind {
        BackupKind::Daily => msg!("settings-backups-kinds-daily"),
        BackupKind::Manual => msg!("settings-backups-kinds-manual"),
        BackupKind::Migration => msg!("settings-backups-kinds-migration"),
        BackupKind::BeforeRestore => msg!("settings-backups-kinds-beforeRestore"),
        BackupKind::BeforeUpdate => msg!("settings-backups-kinds-beforeUpdate"),
    }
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

/// The backups of the folder, newest first.
#[derive(Debug, Default)]
enum BackupList {
    #[default]
    Loading,
    Loaded(Vec<BackupFile>),
    Failed(AppError),
}

/// The settings view, on one section.
pub struct SettingsView {
    section: SettingsSection,
    shell: WeakEntity<Shell>,
    services: Arc<Services>,
    language: Entity<Select>,
    keep: Entity<NumberInput>,
    custom_accent: Entity<TextField>,
    backups: BackupList,
    creating: bool,
    projects: Option<Entity<super::settings_projects::ProjectsSettings>>,
    github: Option<Entity<super::github::settings::GitHubSettings>>,
    gemini: Option<Entity<super::settings_gemini::GeminiSettings>>,
    terminal: Option<Entity<super::settings_terminal::TerminalSettings>>,
    editor: Option<Entity<super::settings_editor::EditorSettings>>,
    notifications: Option<Entity<super::settings_notifications::NotificationSettings>>,
    updates: Option<Entity<super::settings_updates::UpdateSettings>>,
    generic: Option<Entity<GenericSettings>>,
    /// Size, density and transparency (Appearance).
    size: Option<Entity<GenericSettings>>,
    search: Entity<TextField>,
    results: Vec<(SettingsSection, Entity<GenericSettings>)>,
    confirm: Option<Entity<ConfirmDialog>>,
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
        let mut options = vec![
            SelectOption::new(
                "system",
                msg!(
                    "settings-general-languageSystem",
                    language = language_name(system)
                ),
            ),
            SelectOption::new("en", Text::data(language_name(Lang::En))),
            SelectOption::new("fr", Text::data(language_name(Lang::Fr))),
        ];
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
        let (min, max) = match settings.definition(definitions::BACKUP_KEEP).map(|d| d.kind) {
            #[allow(clippy::cast_precision_loss, reason = "small bounds")]
            Some(Kind::Int { min, max }) => (min as f64, max as f64),
            _ => (1.0, 60.0),
        };
        #[allow(clippy::cast_precision_loss, reason = "a small count")]
        let keep_value = settings.int(definitions::BACKUP_KEEP) as f64;
        let keep = cx.new(|cx| {
            NumberInput::new(msg!("settings-backups-keep"), Some(keep_value), window, cx).range(min, max)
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
            cx.subscribe(&keep, |this: &mut Self, _, e: &NumberChanged, cx| {
                if let Some(v) = e.0 {
                    #[allow(clippy::cast_possible_truncation, reason = "bounded by the field")]
                    this.set(definitions::BACKUP_KEEP, serde_json::json!(v.round() as i64), cx);
                }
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
        let mut this = Self {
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
            notifications: (section == SettingsSection::Notifications).then(|| {
                cx.new(|cx| {
                    super::settings_notifications::NotificationSettings::new(services.settings.clone(), cx)
                })
            }),
            updates: (section == SettingsSection::Updates).then(|| {
                cx.new(|cx| super::settings_updates::UpdateSettings::new(services.clone(), shell.clone(), cx))
            }),
            gemini: (section == SettingsSection::Git).then(|| {
                cx.new(|cx| {
                    super::settings_gemini::GeminiSettings::new(services.assistant.clone(), window, cx)
                })
            }),
            github: (section == SettingsSection::GitHub)
                .then(|| cx.new(|cx| super::github::settings::GitHubSettings::new(services.clone(), cx))),
            generic: generic_keys(section)
                .map(|keys| cx.new(|cx| GenericSettings::new(&services, keys, window, cx))),
            size: (section == SettingsSection::Appearance)
                .then(|| cx.new(|cx| GenericSettings::new(&services, APPEARANCE_SIZE, window, cx))),
            search,
            results: Vec::new(),
            shell,
            services,
            language,
            keep,
            custom_accent,
            backups: BackupList::Loading,
            creating: false,
            confirm: None,
            subscriptions,
        };
        if section == SettingsSection::General {
            this.load_backups(cx);
        }
        this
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

    fn load_backups(&mut self, cx: &mut Context<Self>) {
        let backups = self.services.backups();
        let task = cx.background_spawn(async move { backups.list() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.backups = match result {
                    Ok(mut list) => {
                        list.sort_by_key(|b| std::cmp::Reverse(b.created_at));
                        BackupList::Loaded(list)
                    }
                    Err(e) => BackupList::Failed(e),
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn create_backup(&mut self, cx: &mut Context<Self>) {
        if self.creating {
            return;
        }
        self.creating = true;
        cx.notify();
        let backups = self.services.backups();
        let task = cx.background_spawn(async move { backups.create(BackupKind::Manual) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.creating = false;
                match result {
                    Ok(_) => {
                        Toasts::success(msg!("settings-backups-created"), ToastOptions::default(), cx);
                    }
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
                this.load_backups(cx);
            });
        })
        .detach();
    }

    fn ask_restore(&mut self, file: &BackupFile, window: &mut Window, cx: &mut Context<Self>) {
        let date = Format::of(cx).date_time(file.created_at);
        let mut spec = Confirmation::new(
            msg!("settings-backups-restoreTitle", date = date),
            msg!("settings-backups-restoreConfirm"),
        );
        spec.consequences = vec![
            msg!("settings-backups-restoreRestart").into(),
            msg!("settings-backups-restoreKeep").into(),
        ];
        let name = file.name.clone();
        let confirm = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        self.subscriptions.push(cx.subscribe_in(
            &confirm,
            window,
            move |this, _, outcome: &ConfirmOutcome, window, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    this.restore(&name, window, cx);
                }
                cx.notify();
            },
        ));
        self.confirm = Some(confirm);
        cx.notify();
    }

    fn restore(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let scheduled = self
            .services
            .backups()
            .schedule_restore(&self.services.paths.data, name);
        match scheduled {
            Ok(()) => {
                if let Some(shell) = self.shell.upgrade() {
                    shell.update(cx, |s, cx| s.restart(window, cx));
                }
            }
            Err(e) => {
                Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
            }
        }
    }

    fn reveal_backups(&self, cx: &mut Context<Self>) {
        if let Err(e) = nexora_platform::shell::reveal(&self.services.paths.backups) {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
    }

    fn nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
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
            .children(SettingsSection::ALL.into_iter().map(|section| {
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
    }

    #[allow(clippy::too_many_lines, reason = "one builder per section, in screen order")]
    fn general(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let settings = self.services.settings.clone();
        let language = section(
            &msg!("settings-general-language"),
            Some(&msg!("settings-general-languageDescription")),
            div().w(px(256.0)).child(Field::new(
                msg!("settings-general-languageLabel"),
                self.language.clone(),
            )),
            cx,
        );
        let this = cx.entity().downgrade();
        let daily = Switch::new(
            "backup-daily",
            msg!("settings-backups-daily"),
            settings.bool(definitions::BACKUP_DAILY),
        )
        .on_change(move |on, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.set(definitions::BACKUP_DAILY, serde_json::json!(on), cx);
            });
        });
        let backups = section(
            &msg!("settings-backups-title"),
            Some(&msg!("settings-backups-description")),
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(
                            Button::new("backup-create", msg!("settings-backups-create"))
                                .icon(IconName::DatabaseBackup)
                                .loading(self.creating)
                                .on_click(cx.listener(|this, _, _, cx| this.create_backup(cx))),
                        )
                        .child(
                            Button::new("backup-reveal", msg!("settings-backups-reveal"))
                                .variant(ButtonVariant::Ghost)
                                .icon(IconName::FolderOpen)
                                .on_click(cx.listener(|this, _, _, cx| this.reveal_backups(cx))),
                        ),
                )
                .child(self.backup_list(cx))
                .child(daily)
                .child(
                    div()
                        .w(px(256.0))
                        .child(Field::new(msg!("settings-backups-keep"), self.keep.clone())),
                ),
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
        vec![language, startup, editor, backups, about]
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
            move |this, _, outcome: &ConfirmOutcome, _, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    then(this, cx);
                }
                cx.notify();
            },
        ));
        self.confirm = Some(confirm);
        cx.notify();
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
        let row = |i: usize, title: Msg, description: Msg, button: AnyElement, cx: &mut Context<Self>| {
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
                        .child(div().text_size(text_px(text::SM.size)).child(t(&title, cx)))
                        .child(
                            div()
                                .text_size(text_px(text::XS.size))
                                .text_color(theme.palette.text_muted)
                                .child(t(&description, cx)),
                        ),
                )
                .child(div().flex_none().child(button))
        };
        let search_button = Button::new("clear-search", msg!("settings-privacy-clear"))
            .icon(IconName::Trash2)
            .on_click(cx.listener(|this, _, window, cx| this.clear_search_history(window, cx)))
            .into_any_element();
        let notifications_button = Button::new("clear-notifications", msg!("settings-privacy-clear"))
            .icon(IconName::Trash2)
            .on_click(cx.listener(|this, _, window, cx| this.clear_notifications(window, cx)))
            .into_any_element();
        let rows = vec![
            row(
                0,
                msg!("settings-privacy-search"),
                msg!("settings-privacy-searchDescription"),
                search_button,
                cx,
            ),
            row(
                1,
                msg!("settings-privacy-notifications"),
                msg!("settings-privacy-notificationsDescription"),
                notifications_button,
                cx,
            ),
        ];
        let clear = section(
            &msg!("settings-privacy-clearTitle"),
            Some(&msg!("settings-privacy-clearDescription")),
            div().flex().flex_col().children(rows),
            cx,
        );
        let mut sections = vec![local];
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
        sections
    }

    fn backup_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        match &self.backups {
            BackupList::Loading => div().into_any_element(),
            BackupList::Failed(e) => {
                let this = cx.entity().downgrade();
                ErrorState::new("backups-error", e)
                    .on_retry(move |_, _, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.backups = BackupList::Loading;
                            this.load_backups(cx);
                        });
                    })
                    .into_any_element()
            }
            BackupList::Loaded(list) if list.is_empty() => div()
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_faint)
                .child(t(&msg!("settings-backups-none"), cx))
                .into_any_element(),
            BackupList::Loaded(list) => {
                let format = Format::of(cx);
                div()
                    .id("backup-list")
                    .accessible(Role::List, t(&msg!("settings-backups-title"), cx))
                    .flex()
                    .flex_col()
                    .max_h(px(288.0))
                    .overflow_y_scroll()
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(theme.palette.border)
                    .children(list.iter().enumerate().map(|(i, file)| {
                        let restore_file = file.clone();
                        div()
                            .id(("backup", i))
                            .accessible(Role::ListItem, format.date_time(file.created_at))
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .px(px(8.0))
                            .py(px(6.0))
                            .when(i > 0, |d| d.border_t_1().border_color(theme.palette.border))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w_0()
                                    .child(format.date_time(file.created_at))
                                    .child(
                                        div()
                                            .text_size(text_px(text::XS2.size))
                                            .text_color(theme.palette.text_faint)
                                            .child(format.bytes(file.size)),
                                    ),
                            )
                            .child(Badge::new(kind_label(file.kind)))
                            .child(
                                Button::new(("restore", i), msg!("settings-backups-restore"))
                                    .size(ButtonSize::Xs)
                                    .icon(IconName::History)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.ask_restore(&restore_file, window, cx);
                                    })),
                            )
                    }))
                    .scrollbar()
                    .into_any_element()
            }
        }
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
        SettingsSection::Privacy => Some(&[definitions::SEARCH_HISTORY]),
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
            definitions::WORKSPACE_TERMINALS,
        ]),
        _ => None,
    }
}

/// A toast with the result of clearing something.
fn done(result: Result<(), AppError>, cleared: Msg, cx: &mut App) {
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
            SettingsSection::Git => {
                let gemini = self.gemini.clone().map(IntoElement::into_any_element);
                gemini
                    .into_iter()
                    .chain(self.generic_section(&msg!("settings-git-title"), cx))
                    .collect()
            }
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
            .child(ViewHeader::new(Page::Settings.icon(), Page::Settings.label()))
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
