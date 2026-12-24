//! Settings › Storage: what NEXORA keeps on the disk, its backups, the
//! clean-up of the database and the reset of the application.

use std::sync::Arc;

use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_db::backups::{BackupFile, BackupKind};
use nexora_i18n::{Msg, Text, msg};
use nexora_settings::{Kind, definitions};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::choice::Switch;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{Badge, ErrorState};
use nexora_widgets::field::Field;
use nexora_widgets::input::{NumberChanged, NumberInput};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use super::settings::{action_row, done, section};
use crate::shell::Shell;
use crate::startup::Services;
use crate::storage::Usage;

/// What to type before a reset.
const RESET_WORD: &str = "NEXORA";

fn kind_label(kind: BackupKind) -> Msg {
    match kind {
        BackupKind::Daily => msg!("settings-backups-kinds-daily"),
        BackupKind::Manual => msg!("settings-backups-kinds-manual"),
        BackupKind::Migration => msg!("settings-backups-kinds-migration"),
        BackupKind::BeforeRestore => msg!("settings-backups-kinds-beforeRestore"),
        BackupKind::BeforeUpdate => msg!("settings-backups-kinds-beforeUpdate"),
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

/// The storage section.
pub struct StorageSettings {
    services: Arc<Services>,
    shell: WeakEntity<Shell>,
    keep: Entity<NumberInput>,
    usage: Option<Usage>,
    backups: BackupList,
    creating: bool,
    compacting: bool,
    confirm: Option<Entity<ConfirmDialog>>,
    subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for StorageSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StorageSettings")
            .field("usage", &self.usage)
            .finish_non_exhaustive()
    }
}

impl StorageSettings {
    /// The section, reading the sizes and the backups.
    pub fn new(
        services: Arc<Services>,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = services.settings.clone();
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
        let subscriptions = vec![cx.subscribe(&keep, |this: &mut Self, _, e: &NumberChanged, cx| {
            if let Some(v) = e.0 {
                #[allow(clippy::cast_possible_truncation, reason = "bounded by the field")]
                this.set(definitions::BACKUP_KEEP, serde_json::json!(v.round() as i64), cx);
            }
        })];
        let mut this = Self {
            services,
            shell,
            keep,
            usage: None,
            backups: BackupList::Loading,
            creating: false,
            compacting: false,
            confirm: None,
            subscriptions,
        };
        this.load_backups(cx);
        this
    }

    fn set(&self, key: &str, value: serde_json::Value, cx: &mut Context<Self>) {
        if let Err(e) = self.services.settings.set(&[(key, value)]) {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
        cx.notify();
    }

    fn load_usage(cx: &mut Context<Self>, storage: crate::storage::Storage) {
        let task = cx.background_spawn(async move { storage.usage() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(usage) => this.usage = Some(usage),
                    Err(e) => tracing::warn!(error = %e, "sizes not read"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_backups(&mut self, cx: &mut Context<Self>) {
        Self::load_usage(cx, self.services.storage.clone());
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

    fn compact(&mut self, cx: &mut Context<Self>) {
        if self.compacting {
            return;
        }
        self.compacting = true;
        cx.notify();
        let storage = self.services.storage.clone();
        let task = cx.background_spawn(async move { storage.compact() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.compacting = false;
                match result {
                    Ok(freed) => {
                        let size = Format::of(cx).bytes(freed);
                        Toasts::success(
                            msg!("settings-storage-compacted", size = size),
                            ToastOptions::default(),
                            cx,
                        );
                    }
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
                Self::load_usage(cx, this.services.storage.clone());
                cx.notify();
            });
        })
        .detach();
    }

    fn clear_cache(cx: &mut Context<Self>, storage: crate::storage::Storage) {
        let cleaned = storage.clone();
        let task = cx.background_spawn(async move { cleaned.clear_github_cache() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |_, cx| {
                done(result, msg!("settings-storage-cacheCleared"), cx);
                Self::load_usage(cx, storage);
            });
        })
        .detach();
    }

    fn ask_reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(
            msg!("settings-storage-resetTitle"),
            msg!("settings-storage-resetConfirm"),
        );
        spec.consequences = vec![
            msg!("settings-storage-resetData").into(),
            msg!("settings-storage-resetSecrets").into(),
            msg!("settings-storage-resetProjects").into(),
        ];
        spec.confirmation_text = Some(RESET_WORD.into());
        spec.option = Some((msg!("settings-storage-resetBackups").into(), false));
        let confirm = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        self.subscriptions.push(cx.subscribe_in(
            &confirm,
            window,
            |this, dialog, outcome: &ConfirmOutcome, window, cx| {
                let backups = dialog.read(cx).option_checked();
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    this.reset(backups, window, cx);
                }
                cx.notify();
            },
        ));
        self.confirm = Some(confirm);
        cx.notify();
    }

    fn reset(&mut self, backups: bool, window: &mut Window, cx: &mut Context<Self>) {
        match self.services.storage.request_reset(backups) {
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

    fn sizes(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let format = Format::of(cx);
        let usage = self.usage;
        let size = move |get: fn(&Usage) -> u64| -> SharedString {
            usage.map_or_else(|| "…".into(), |u| format.bytes(get(&u)).into())
        };
        let data = self.services.paths.data.clone();
        let rows: [(Msg, SharedString); 4] = [
            (msg!("settings-storage-database"), size(|u| u.database)),
            (msg!("settings-storage-githubCache"), size(|u| u.github_cache)),
            (msg!("settings-storage-backups"), size(|u| u.backups)),
            (msg!("settings-storage-logs"), size(|u| u.logs)),
        ];
        let reveal = Button::new("reveal-storage", msg!("settings-advanced-reveal"))
            .variant(ButtonVariant::Ghost)
            .icon(IconName::FolderOpen)
            .on_click({
                let data = data.clone();
                move |_, _, cx| {
                    if let Err(e) = nexora_platform::shell::reveal(&data) {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
            });
        let list = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .children(rows.into_iter().enumerate().map(|(i, (label, value))| {
                div()
                    .flex()
                    .gap(px(24.0))
                    // A part of the line above.
                    .when(i == 1, |d| d.pl(px(12.0)))
                    .text_size(text_px(text::SM.size))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_color(theme.palette.text_muted)
                            .child(t(&label, cx)),
                    )
                    .child(div().flex_none().child(value))
            }));
        section(
            &msg!("settings-storage-usage"),
            Some(&msg!("settings-storage-usageDescription")),
            div().flex().flex_col().child(list).child(action_row(
                1,
                &msg!("settings-general-dataFolder"),
                Text::data(data.display().to_string()),
                reveal,
                cx,
            )),
            cx,
        )
    }

    fn backups(&self, cx: &mut Context<Self>) -> AnyElement {
        let settings = self.services.settings.clone();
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
        section(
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
        )
    }

    fn maintenance(&self, cx: &mut Context<Self>) -> AnyElement {
        let compact = Button::new("compact", msg!("settings-storage-compact"))
            .loading(self.compacting)
            .on_click(cx.listener(|this, _, _, cx| this.compact(cx)));
        let clear = Button::new("clear-github-cache", msg!("settings-storage-cacheClear"))
            .icon(IconName::Trash2)
            .on_click(cx.listener(|this, _, _, cx| Self::clear_cache(cx, this.services.storage.clone())));
        section(
            &msg!("settings-storage-maintenance"),
            Some(&msg!("settings-storage-maintenanceDescription")),
            div()
                .flex()
                .flex_col()
                .child(action_row(
                    0,
                    &msg!("settings-storage-compactTitle"),
                    msg!("settings-storage-compactDescription"),
                    compact,
                    cx,
                ))
                .child(action_row(
                    1,
                    &msg!("settings-storage-cacheTitle"),
                    msg!("settings-storage-cacheDescription"),
                    clear,
                    cx,
                )),
            cx,
        )
    }

    fn danger(cx: &mut Context<Self>) -> AnyElement {
        let reset = Button::new("reset-app", msg!("settings-storage-reset"))
            .variant(ButtonVariant::Danger)
            .on_click(cx.listener(|this, _, window, cx| this.ask_reset(window, cx)));
        section(
            &msg!("settings-storage-danger"),
            None,
            action_row(
                0,
                &msg!("settings-storage-resetName"),
                msg!("settings-storage-resetDescription"),
                reset,
                cx,
            ),
            cx,
        )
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
}

impl Render for StorageSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .child(self.sizes(cx))
            .child(self.backups(cx))
            .child(self.maintenance(cx))
            .child(Self::danger(cx))
            .when_some(self.confirm.clone(), ParentElement::child)
    }
}
