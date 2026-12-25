//! The Projects section of the settings: where discovery looks (drives or
//! chosen folders), exclusions, hidden projects, background work and
//! options.

use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled,
    Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_core::events::SETTINGS_CHANGED;
use nexora_db::queries::models::DiscoveryRoot;
use nexora_discovery::{Exclusion, IgnoredPath, Mode, Rule, RuleKind, RuleSource, VolumeState};
use nexora_i18n::{Msg, Text, msg};
use nexora_platform::system::VolumeKind;
use nexora_settings::{Kind, definitions as keys};
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::choice::{Choice, SegmentedControl, Switch};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{Badge, Tone};
use nexora_widgets::field::Field;
use nexora_widgets::input::{NumberChanged, NumberInput, TextField};
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::projects::actions::choose_folder;
use super::settings::section;
use crate::startup::Services;

/// The settings of discovery put back by "Reset".
const DISCOVERY_KEYS: [&str; 14] = [
    keys::DISCOVERY_MODE,
    keys::DISCOVERY_NESTED,
    keys::DISCOVERY_FOLLOW_LINKS,
    keys::DISCOVERY_BARE,
    keys::DISCOVERY_CONCURRENCY,
    keys::DISCOVERY_MAX_DEPTH,
    keys::DISCOVERY_VERIFY_INTERVAL,
    keys::DISCOVERY_WATCH_LIMIT,
    keys::DISCOVERY_RESCAN_INTERVAL,
    keys::DISCOVERY_RESCAN_IDLE,
    keys::DISCOVERY_RESCAN_ON_POWER,
    keys::DISCOVERY_PAUSE_ON_BATTERY,
    keys::DISCOVERY_THROTTLE,
    keys::DISCOVERY_SUBMODULES,
];

/// The number settings, with their label and description.
const NUMBERS: [(&str, &str, Option<&str>); 5] = [
    (
        keys::DISCOVERY_VERIFY_INTERVAL,
        "discovery-settings-verifyInterval",
        Some("discovery-settings-verifyIntervalDescription"),
    ),
    (
        keys::DISCOVERY_WATCH_LIMIT,
        "discovery-settings-watchLimit",
        Some("discovery-settings-watchLimitDescription"),
    ),
    (
        keys::DISCOVERY_RESCAN_INTERVAL,
        "discovery-settings-rescanInterval",
        Some("discovery-settings-rescanIntervalDescription"),
    ),
    (
        keys::DISCOVERY_CONCURRENCY,
        "discovery-settings-concurrency",
        Some("discovery-settings-concurrencyDescription"),
    ),
    (keys::DISCOVERY_MAX_DEPTH, "discovery-settings-maxDepth", None),
];

/// The kinds of rule the user adds.
const USER_KINDS: [RuleKind; 4] = [RuleKind::Path, RuleKind::Name, RuleKind::Suffix, RuleKind::Glob];

fn kind_label(kind: RuleKind) -> Msg {
    let id = match kind {
        RuleKind::Path => "path",
        RuleKind::Name => "name",
        RuleKind::Suffix => "suffix",
        RuleKind::Glob => "glob",
        RuleKind::BuildOutput => "buildOutput",
    };
    Msg::dynamic(nexora_i18n::msg_prefix!("discovery-exclusions-kinds-"), id)
}

fn volume_kind(kind: VolumeKind) -> Msg {
    let id = match kind {
        VolumeKind::Fixed => "fixed",
        VolumeKind::Removable => "removable",
        VolumeKind::Network => "network",
        VolumeKind::Ram => "ram",
        VolumeKind::Optical => "optical",
        VolumeKind::Unknown => "unknown",
    };
    Msg::dynamic(nexora_i18n::msg_prefix!("discovery-volumes-"), id)
}

/// What discovery reads in the background for this page.
#[derive(Debug, Default)]
struct Data {
    volumes: Vec<VolumeState>,
    roots: Vec<DiscoveryRoot>,
    exclusions: Vec<Exclusion>,
    ignored: Vec<IgnoredPath>,
}

/// The Projects section of the settings.
pub struct ProjectsSettings {
    services: Arc<Services>,
    data: Data,
    numbers: Vec<(&'static str, Entity<NumberInput>)>,
    kind: Entity<Select>,
    kind_value: RuleKind,
    pattern: Entity<TextField>,
    scope: String,
    test: Entity<TextField>,
    #[allow(
        clippy::option_option,
        reason = "not checked yet, or checked: skipped by a rule or not"
    )]
    tested: Option<Option<Rule>>,
    built_in: bool,
    confirm: Option<Entity<ConfirmDialog>>,
    tags: Entity<super::settings_tags::TagsManager>,
    subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for ProjectsSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjectsSettings").finish_non_exhaustive()
    }
}

impl ProjectsSettings {
    /// The section, reading its lists in the background.
    pub fn new(services: Arc<Services>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let kind = cx.new(|cx| {
            Select::new(
                "exclusion-kind",
                msg!("discovery-exclusions-kind"),
                USER_KINDS
                    .into_iter()
                    .map(|k| SelectOption::new(k.as_str(), kind_label(k)))
                    .collect(),
                Some(RuleKind::Path.as_str().into()),
                cx,
            )
        });
        let pattern = cx.new(|cx| {
            TextField::new(
                msg!("discovery-exclusions-pattern"),
                msg!("discovery-exclusions-placeholders-path"),
                window,
                cx,
            )
        });
        let test = cx.new(|cx| {
            TextField::new(
                msg!("discovery-exclusions-test"),
                msg!("discovery-exclusions-testPlaceholder"),
                window,
                cx,
            )
        });
        let subscriptions = vec![
            cx.subscribe(&kind, |this: &mut Self, _, e: &SelectChanged, cx| {
                if let Some(k) = USER_KINDS.into_iter().find(|k| k.as_str() == e.0.as_ref()) {
                    this.kind_value = k;
                }
                cx.notify();
            }),
            cx.subscribe(&pattern, |_: &mut Self, _, _: &Changed, cx| cx.notify()),
            cx.subscribe(&test, |this: &mut Self, _, _: &Changed, cx| {
                this.tested = None;
                cx.notify();
            }),
        ];
        observe_events(cx, &[SETTINGS_CHANGED], |_: &mut Self, _, cx| cx.notify());
        let tags = cx.new(|cx| super::settings_tags::TagsManager::new(services.clone(), cx));
        let mut this = Self {
            tags,
            services,
            data: Data::default(),
            numbers: Vec::new(),
            kind,
            kind_value: RuleKind::Path,
            pattern,
            scope: String::new(),
            test,
            tested: None,
            built_in: false,
            confirm: None,
            subscriptions,
        };
        this.build_numbers(window, cx);
        this.load(cx);
        this
    }

    /// The number fields, with the saved values.
    fn build_numbers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.services.settings.clone();
        self.numbers = NUMBERS
            .iter()
            .map(|(key, label, _)| {
                let (min, max) = match settings.definition(key).map(|d| d.kind) {
                    #[allow(clippy::cast_precision_loss, reason = "small bounds")]
                    Some(Kind::Int { min, max }) => (min as f64, max as f64),
                    _ => (0.0, 1000.0),
                };
                #[allow(clippy::cast_precision_loss, reason = "small values")]
                let value = settings.int(key) as f64;
                let label = Msg::dynamic(
                    nexora_i18n::msg_prefix!("discovery-settings-"),
                    &label["discovery-settings-".len()..],
                );
                let input = cx.new(|cx| NumberInput::new(label, Some(value), window, cx).range(min, max));
                let key: &'static str = key;
                self.subscriptions.push(cx.subscribe(
                    &input,
                    move |this: &mut Self, _, e: &NumberChanged, cx| {
                        if let Some(v) = e.0 {
                            #[allow(clippy::cast_possible_truncation, reason = "bounded by the field")]
                            this.set(key, serde_json::json!(v.round() as i64), cx);
                        }
                    },
                ));
                (key, input)
            })
            .collect();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let service = self.services.discovery.service().clone();
        let task = cx.background_spawn(async move {
            Ok::<_, AppError>(Data {
                volumes: service.volumes()?,
                roots: service.roots()?,
                exclusions: service.exclusions()?,
                ignored: service.ignored_paths()?,
            })
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(data) => this.data = data,
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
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

    /// Runs `work` on discovery in the background, then reloads the lists.
    fn run(
        &self,
        work: impl FnOnce(&nexora_discovery::Service) -> Result<Option<Msg>, AppError> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let service = self.services.discovery.service().clone();
        let task = cx.background_spawn(async move { work(&service) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(Some(done)) => {
                        Toasts::success(done, ToastOptions::default(), cx);
                    }
                    Ok(None) => {}
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
                this.load(cx);
            });
        })
        .detach();
    }

    fn scan_now(&self, path: &str, cx: &mut Context<Self>) {
        if let Err(e) = self.services.discovery.scan_folder(path) {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
    }

    fn add_exclusion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pattern = self.pattern.read(cx).text(cx).trim().to_string();
        if pattern.is_empty() {
            return;
        }
        let mut rule = Rule::new(self.kind_value, &pattern, RuleSource::User);
        rule.scope.clone_from(&self.scope);
        self.pattern.update(cx, |f, cx| f.set_text("", window, cx));
        self.scope.clear();
        self.run(
            move |s| {
                s.add_exclusion(rule)
                    .map(|_| Some(msg!("discovery-exclusions-added")))
            },
            cx,
        );
    }

    fn check_path(&mut self, cx: &mut Context<Self>) {
        let path = self.test.read(cx).text(cx).trim().to_string();
        if path.is_empty() {
            return;
        }
        match self.services.discovery.service().test_exclusion(&path) {
            Ok(rule) => self.tested = Some(rule),
            Err(e) => {
                Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
            }
        }
        cx.notify();
    }

    fn toggle_default(&mut self, rule: &Rule, enabled: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (kind, pattern) = (rule.kind, rule.pattern.clone());
        if rule.source == RuleSource::System && !enabled {
            let mut spec = Confirmation::new(
                msg!("discovery-exclusions-systemTitle"),
                msg!("discovery-exclusions-systemConfirm"),
            );
            spec.description = Some(Text::data(pattern.clone()));
            spec.consequences = vec![msg!("discovery-exclusions-systemWarning").into()];
            let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
            self.subscriptions.push(cx.subscribe(
                &dialog,
                move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                    this.confirm = None;
                    if *outcome == ConfirmOutcome::Confirmed {
                        let pattern = pattern.clone();
                        this.run(
                            move |s| s.set_default_exclusion(kind, &pattern, false).map(|()| None),
                            cx,
                        );
                    }
                    cx.notify();
                },
            ));
            self.confirm = Some(dialog);
            cx.notify();
            return;
        }
        self.run(
            move |s| s.set_default_exclusion(kind, &pattern, enabled).map(|()| None),
            cx,
        );
    }

    fn ask_reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(
            msg!("discovery-settings-resetTitle"),
            msg!("discovery-settings-reset"),
        );
        spec.danger = false;
        spec.description = Some(msg!("discovery-settings-resetDescription").into());
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        self.subscriptions.push(cx.subscribe_in(
            &dialog,
            window,
            |this: &mut Self, _, outcome: &ConfirmOutcome, window, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    if let Err(e) = this.services.settings.reset(&DISCOVERY_KEYS) {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                    this.build_numbers(window, cx);
                }
                cx.notify();
            },
        ));
        self.confirm = Some(dialog);
        cx.notify();
    }

    fn switch(
        &self,
        key: &'static str,
        label: Msg,
        description: Option<Msg>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this = cx.entity().downgrade();
        let mut switch = Switch::new(SharedString::from(key), label, self.services.settings.bool(key));
        if let Some(description) = description {
            switch = switch.description(description);
        }
        switch
            .on_change(move |on, _, cx| {
                let _ = this.update(cx, |this, cx| this.set(key, serde_json::json!(on), cx));
            })
            .into_any_element()
    }

    fn number(&self, key: &str, cx: &App) -> AnyElement {
        let Some((_, input)) = self.numbers.iter().find(|(k, _)| *k == key) else {
            return div().into_any_element();
        };
        let (_, label, description) = NUMBERS
            .iter()
            .find(|(k, _, _)| *k == key)
            .copied()
            .unwrap_or_default();
        let theme = cx.global::<Theme>();
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(div().w(px(160.0)).child(Field::new(
                Msg::dynamic(
                    nexora_i18n::msg_prefix!("discovery-settings-"),
                    &label["discovery-settings-".len()..],
                ),
                input.clone(),
            )))
            .when_some(description, |d, desc| {
                d.child(
                    div()
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_faint)
                        .child(t(
                            &Msg::dynamic(
                                nexora_i18n::msg_prefix!("discovery-settings-"),
                                &desc["discovery-settings-".len()..],
                            ),
                            cx,
                        )),
                )
            })
            .into_any_element()
    }

    #[allow(clippy::too_many_lines, reason = "drives or chosen folders, in one section")]
    fn where_to_look(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let mode =
            Mode::parse(&self.services.settings.string(keys::DISCOVERY_MODE)).unwrap_or(Mode::FullComputer);
        let this = cx.entity().downgrade();
        let control = SegmentedControl::new(
            "discovery-mode",
            msg!("discovery-settings-mode"),
            vec![
                Choice::new(
                    Mode::FullComputer.as_str(),
                    msg!("discovery-settings-modes-full_computer"),
                ),
                Choice::new(
                    Mode::SelectedRoots.as_str(),
                    msg!("discovery-settings-modes-selected_roots"),
                ),
            ],
            mode.as_str(),
        )
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.set(keys::DISCOVERY_MODE, serde_json::json!(value.as_ref()), cx);
            });
        });
        let list = if mode == Mode::SelectedRoots {
            let rows = self.data.roots.iter().map(|root| {
                let (scan, remove) = (root.path.clone(), root.id.clone());
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(8.0))
                    .py(px(4.0))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .font(nexora_ui::fonts::mono())
                            .text_size(text_px(text::XS.size))
                            .child(root.path.clone()),
                    )
                    .child(
                        IconButton::new(
                            SharedString::from(format!("scan-{}", root.id)),
                            IconName::FolderSearch,
                            msg!("discovery-settings-scanNow", path = root.path.clone()),
                        )
                        .size(ButtonSize::Xs)
                        .on_click(cx.listener(move |this, _, _, cx| this.scan_now(&scan, cx))),
                    )
                    .child(
                        IconButton::new(
                            SharedString::from(format!("remove-{}", root.id)),
                            IconName::Trash2,
                            msg!("discovery-settings-removeRoot", path = root.path.clone()),
                        )
                        .size(ButtonSize::Xs)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let id = remove.clone();
                            this.run(move |s| s.remove_root(&id).map(|()| None), cx);
                        })),
                    )
            });
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(8.0))
                .map(|d| {
                    if self.data.roots.is_empty() {
                        d.child(
                            div()
                                .text_size(text_px(text::XS.size))
                                .text_color(theme.palette.text_faint)
                                .child(t(&msg!("discovery-settings-noRoots"), cx)),
                        )
                    } else {
                        d.child(
                            div()
                                .w_full()
                                .rounded(px(radius::MD))
                                .border_1()
                                .border_color(theme.palette.border)
                                .children(rows),
                        )
                    }
                })
                .child(
                    Button::new("add-root", msg!("discovery-settings-addRoot"))
                        .size(ButtonSize::Xs)
                        .icon(IconName::FolderPlus)
                        .on_click(cx.listener(|_, _, _, cx| {
                            choose_folder(
                                &msg!("discovery-settings-addRoot"),
                                cx,
                                |this: &mut Self, path, cx| {
                                    this.run(move |s| s.add_root(&path).map(|()| None), cx);
                                },
                            );
                        })),
                )
                .into_any_element()
        } else {
            let format = Format::of(cx);
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .children(self.data.volumes.iter().map(|v| {
                    let this = cx.entity().downgrade();
                    let id = v.id.clone();
                    let root = v.volume.root.to_string_lossy().into_owned();
                    let scan = root.clone();
                    let wsl = nexora_discovery::wsl_distribution(&v.volume.root);
                    let label = if let Some(name) = wsl {
                        msg!("discovery-volumes-wsl", name = name).into()
                    } else if v.volume.label.is_empty() {
                        Text::data(root.clone())
                    } else {
                        Text::data(format!("{root}  {}", v.volume.label))
                    };
                    let description = if wsl.is_some() {
                        msg!("discovery-volumes-wslDescription", path = root.clone())
                    } else {
                        msg!(
                            "discovery-volumes-space",
                            free = format.bytes(v.volume.free),
                            total = format.bytes(v.volume.total)
                        )
                    };
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div().flex_1().min_w_0().child(
                                Switch::new(
                                    SharedString::from(format!("volume-{}", v.id)),
                                    label,
                                    v.included,
                                )
                                .description(description)
                                .on_change(move |on, _, cx| {
                                    let id = id.clone();
                                    let _ = this.update(cx, |this, cx| {
                                        this.run(move |s| s.set_volume_included(&id, on).map(|()| None), cx);
                                    });
                                }),
                            ),
                        )
                        .child(
                            Badge::new(if wsl.is_some() {
                                msg!("discovery-volumes-wslBadge")
                            } else {
                                volume_kind(v.volume.kind)
                            })
                            .tone(if v.volume.kind == VolumeKind::Fixed {
                                Tone::Neutral
                            } else {
                                Tone::Accent
                            }),
                        )
                        .when(!v.present, |d| {
                            d.child(Badge::new(msg!("discovery-volumes-absent")).tone(Tone::Warning))
                        })
                        .when(v.present, |d| {
                            d.child(
                                IconButton::new(
                                    SharedString::from(format!("scan-{}", v.id)),
                                    IconName::FolderSearch,
                                    msg!("discovery-settings-scanNow", path = root.clone()),
                                )
                                .size(ButtonSize::Xs)
                                .on_click(cx.listener(move |this, _, _, cx| this.scan_now(&scan, cx))),
                            )
                        })
                }))
                .into_any_element()
        };
        section(
            &msg!("discovery-settings-search"),
            Some(&msg!("discovery-settings-searchDescription")),
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(div().flex().child(control))
                .child(list),
            cx,
        )
    }

    #[allow(clippy::too_many_lines, reason = "add, test, user rules and built-in rules")]
    fn exclusions(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let faint = |m: Msg, cx: &App| {
            div()
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_faint)
                .child(t(&m, cx))
        };
        let can_add = !self.pattern.read(cx).text(cx).trim().is_empty();
        let add = div()
            .flex()
            .flex_wrap()
            .items_end()
            .gap(px(8.0))
            .child(
                div()
                    .w(px(176.0))
                    .child(Field::new(msg!("discovery-exclusions-kind"), self.kind.clone())),
            )
            .child(div().w(px(240.0)).child(Field::new(
                msg!("discovery-exclusions-pattern"),
                self.pattern.clone(),
            )))
            .when(self.kind_value == RuleKind::Path, |d| {
                d.child(
                    IconButton::new(
                        "exclusion-browse",
                        IconName::FolderOpen,
                        msg!("discovery-exclusions-pathDialog"),
                    )
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(|_, _, _, cx| {
                        choose_folder(
                            &msg!("discovery-exclusions-pathDialog"),
                            cx,
                            |this: &mut Self, path, cx| {
                                let mut rule = Rule::new(RuleKind::Path, &path, RuleSource::User);
                                rule.scope.clear();
                                this.run(
                                    move |s| {
                                        s.add_exclusion(rule)
                                            .map(|_| Some(msg!("discovery-exclusions-added")))
                                    },
                                    cx,
                                );
                            },
                        );
                    })),
                )
            })
            .child(
                Button::new("exclusion-add", msg!("discovery-exclusions-add"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Primary)
                    .disabled(!can_add)
                    .on_click(cx.listener(|this, _, window, cx| this.add_exclusion(window, cx))),
            );
        let scope = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(faint(
                if self.scope.is_empty() {
                    msg!("discovery-exclusions-everywhere")
                } else {
                    msg!("discovery-exclusions-onlyIn", path = self.scope.clone())
                },
                cx,
            ))
            .when(self.kind_value != RuleKind::Path, |d| {
                d.child(
                    Button::new("exclusion-scope", msg!("discovery-exclusions-limit"))
                        .size(ButtonSize::Xs)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|_, _, _, cx| {
                            choose_folder(
                                &msg!("discovery-exclusions-scopeDialog"),
                                cx,
                                |this: &mut Self, path, cx| {
                                    this.scope = path;
                                    cx.notify();
                                },
                            );
                        })),
                )
            })
            .when(!self.scope.is_empty(), |d| {
                d.child(
                    Button::new(
                        "exclusion-everywhere",
                        msg!("discovery-exclusions-everywhereAction"),
                    )
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.scope.clear();
                        cx.notify();
                    })),
                )
            });
        let test = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .child(Field::new(msg!("discovery-exclusions-test"), self.test.clone())),
                    )
                    .child(
                        Button::new("exclusion-test", msg!("discovery-exclusions-testAction"))
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|this, _, _, cx| this.check_path(cx))),
                    ),
            )
            .when_some(self.tested.clone(), |d, rule| {
                d.child(faint(
                    match rule {
                        Some(rule) => msg!(
                            "discovery-exclusions-excludedBy",
                            kind = t(&kind_label(rule.kind), cx).to_string(),
                            pattern = rule.pattern
                        ),
                        None => msg!("discovery-exclusions-notExcluded"),
                    },
                    cx,
                ))
            });
        let user: Vec<&Exclusion> = self
            .data
            .exclusions
            .iter()
            .filter(|e| e.rule.source == RuleSource::User)
            .collect();
        let rule_text = |rule: &Rule, cx: &App| {
            let mut s = format!("{} · {}", t(&kind_label(rule.kind), cx), rule.pattern);
            if !rule.scope.is_empty() {
                s.push_str(" · ");
                s.push_str(&t(
                    &msg!("discovery-exclusions-onlyIn", path = rule.scope.clone()),
                    cx,
                ));
            }
            s
        };
        let user_list = if user.is_empty() {
            faint(msg!("discovery-exclusions-noUserRules"), cx).into_any_element()
        } else {
            div()
                .rounded(px(radius::MD))
                .border_1()
                .border_color(theme.palette.border)
                .children(user.iter().map(|e| {
                    let id = e.rule.id.clone();
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(8.0))
                        .py(px(4.0))
                        .child(
                            div()
                                .flex_1()
                                .truncate()
                                .text_size(text_px(text::XS.size))
                                .child(rule_text(&e.rule, cx)),
                        )
                        .child(
                            IconButton::new(
                                SharedString::from(format!("exclusion-{}", e.rule.id)),
                                IconName::Trash2,
                                msg!("discovery-exclusions-remove", pattern = e.rule.pattern.clone()),
                            )
                            .size(ButtonSize::Xs)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let id = id.clone();
                                this.run(move |s| s.remove_exclusion(&id).map(|()| None), cx);
                            })),
                        )
                }))
                .into_any_element()
        };
        let built_in: Vec<&Exclusion> = self
            .data
            .exclusions
            .iter()
            .filter(|e| e.rule.source != RuleSource::User)
            .collect();
        let off = built_in.iter().filter(|e| !e.enabled).count();
        let built_in_list = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        Button::new(
                            "exclusions-built-in",
                            msg!("discovery-exclusions-builtIn", count = built_in.len()),
                        )
                        .size(ButtonSize::Xs)
                        .variant(ButtonVariant::Ghost)
                        .icon(if self.built_in {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.built_in = !this.built_in;
                            cx.notify();
                        })),
                    )
                    .when(off > 0, |d| {
                        d.child(Badge::new(msg!("discovery-exclusions-off", count = off)).tone(Tone::Warning))
                    }),
            )
            .when(self.built_in, |d| {
                d.children(built_in.iter().enumerate().map(|(i, e)| {
                    let rule = e.rule.clone();
                    let this = cx.entity().downgrade();
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div().flex_1().child(
                                Switch::new(("built-in", i), Text::data(rule_text(&e.rule, cx)), e.enabled)
                                    .on_change(move |on, window, cx| {
                                        let rule = rule.clone();
                                        let _ = this.update(cx, |this, cx| {
                                            this.toggle_default(&rule, on, window, cx);
                                        });
                                    }),
                            ),
                        )
                        .when(e.rule.source == RuleSource::System, |d| {
                            d.child(Badge::new(msg!("discovery-exclusions-system")))
                        })
                }))
            });
        section(
            &msg!("discovery-settings-exclusions"),
            Some(&msg!("discovery-settings-exclusionsDescription")),
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(add)
                .child(scope)
                .child(user_list)
                .child(test)
                .child(built_in_list),
            cx,
        )
    }

    fn hidden(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let format = Format::of(cx);
        let now = nexora_widgets::data::now_millis();
        let body = if self.data.ignored.is_empty() {
            div()
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_faint)
                .child(t(&msg!("discovery-hidden-none"), cx))
                .into_any_element()
        } else {
            div()
                .rounded(px(radius::MD))
                .border_1()
                .border_color(theme.palette.border)
                .children(self.data.ignored.iter().map(|item| {
                    let key = item.key.clone();
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(8.0))
                        .py(px(6.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .font(nexora_ui::fonts::mono())
                                        .text_size(text_px(text::XS.size))
                                        .child(item.path.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(text_px(text::XS.size))
                                        .text_color(theme.palette.text_faint)
                                        .child(format.relative(item.created_at, now)),
                                ),
                        )
                        .child(
                            Button::new(
                                SharedString::from(format!("restore-{}", item.key)),
                                msg!("discovery-hidden-restore"),
                            )
                            .size(ButtonSize::Xs)
                            .icon(IconName::Eye)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let key = key.clone();
                                this.run(
                                    move |s| {
                                        s.restore_ignored(&key).map(|id| {
                                            Some(if id.is_some() {
                                                msg!("discovery-hidden-restored")
                                            } else {
                                                msg!("discovery-hidden-forgotten")
                                            })
                                        })
                                    },
                                    cx,
                                );
                            })),
                        )
                }))
                .into_any_element()
        };
        section(
            &msg!("discovery-settings-hidden"),
            Some(&msg!("discovery-settings-hiddenDescription")),
            body,
            cx,
        )
    }

    fn background(&self, cx: &mut Context<Self>) -> AnyElement {
        let content = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(self.number(keys::DISCOVERY_VERIFY_INTERVAL, cx))
            .child(self.number(keys::DISCOVERY_WATCH_LIMIT, cx))
            .child(self.number(keys::DISCOVERY_RESCAN_INTERVAL, cx))
            .child(self.switch(
                keys::DISCOVERY_RESCAN_IDLE,
                msg!("discovery-settings-rescanWhenIdle"),
                None,
                cx,
            ))
            .child(self.switch(
                keys::DISCOVERY_RESCAN_ON_POWER,
                msg!("discovery-settings-rescanOnPower"),
                None,
                cx,
            ))
            .child(self.switch(
                keys::DISCOVERY_PAUSE_ON_BATTERY,
                msg!("discovery-settings-pauseOnBattery"),
                None,
                cx,
            ))
            .child(self.switch(
                keys::DISCOVERY_THROTTLE,
                msg!("discovery-settings-throttleWhenBusy"),
                Some(msg!("discovery-settings-throttleWhenBusyDescription")),
                cx,
            ));
        section(
            &msg!("discovery-settings-background"),
            Some(&msg!("discovery-settings-backgroundDescription")),
            content,
            cx,
        )
    }

    fn options(&self, cx: &mut Context<Self>) -> AnyElement {
        let content = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(12.0))
            .child(self.switch(
                keys::DISCOVERY_NESTED,
                msg!("discovery-settings-nested"),
                Some(msg!("discovery-settings-nestedDescription")),
                cx,
            ))
            .child(self.switch(
                keys::DISCOVERY_FOLLOW_LINKS,
                msg!("discovery-settings-followSymlinks"),
                Some(msg!("discovery-settings-followSymlinksDescription")),
                cx,
            ))
            .child(self.switch(
                keys::DISCOVERY_SUBMODULES,
                msg!("discovery-settings-submodulesAsProjects"),
                Some(msg!("discovery-settings-submodulesAsProjectsDescription")),
                cx,
            ))
            .child(self.switch(
                keys::DISCOVERY_BARE,
                msg!("discovery-settings-includeBare"),
                None,
                cx,
            ))
            .child(self.number(keys::DISCOVERY_CONCURRENCY, cx))
            .child(self.number(keys::DISCOVERY_MAX_DEPTH, cx))
            .child(
                Button::new("discovery-reset", msg!("discovery-settings-reset"))
                    .icon(IconName::RotateCcw)
                    .on_click(cx.listener(|this, _, window, cx| this.ask_reset(window, cx))),
            );
        section(&msg!("discovery-settings-options"), None, content, cx)
    }
}

impl Render for ProjectsSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .child(self.where_to_look(cx))
            .child(self.exclusions(cx))
            .child(self.tags.clone())
            .child(self.hidden(cx))
            .child(self.background(cx))
            .child(self.options(cx))
            .when_some(self.confirm.clone(), ParentElement::child)
    }
}
