//! The Extensions page: the modules of the application, what each adds,
//! what it may do, and its switch.

use std::sync::Arc;

use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::ErrorCode;
use nexora_i18n::{Msg, Text, msg};
use nexora_plugins::{API_VERSION, Extension, JournalEntry, Manifest, Origin, Permission, Point, State};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{t, text as tr};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::choice::Switch;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{Badge, Tone};
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::scroll::Scrollable;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use super::extension_page::{ExtensionPage, Left, complain, title_of};
use crate::extensions::EXTENSIONS_CHANGED;
use crate::nav::{Page, ProjectTab, Route, SettingsSection};
use crate::plugins::{Candidate, entries};
use crate::shell::Shell;
use crate::startup::Services;
use crate::views::dashboard::layout::Kind;

/// Width of the page.
const WIDTH: f32 = 760.0;

/// The page of a manifest: its first view that is a page.
fn page_of(manifest: &Manifest) -> Option<Page> {
    manifest.contributes.views.iter().find_map(|v| Page::from_id(v))
}

/// The name of an extension, translated for a module of the application.
pub(crate) fn name_of(manifest: &Manifest) -> Text {
    page_of(manifest).map_or_else(|| Text::data(manifest.name.clone()), |p| p.label().into())
}

fn about(manifest: &Manifest) -> Text {
    match page_of(manifest) {
        Some(Page::GitHub) => msg!("views-extensions-about-github").into(),
        Some(Page::Tasks) => msg!("views-extensions-about-tasks").into(),
        Some(Page::Notes) => msg!("views-extensions-about-notes").into(),
        Some(Page::Snippets) => msg!("views-extensions-about-snippets").into(),
        Some(Page::Environments) => msg!("views-extensions-about-environments").into(),
        Some(Page::Databases) => msg!("views-extensions-about-databases").into(),
        Some(Page::Forges) => msg!("views-extensions-about-forges").into(),
        Some(Page::Docker) => msg!("views-extensions-about-docker").into(),
        Some(Page::Kubernetes) => msg!("views-extensions-about-kubernetes").into(),
        Some(Page::Statistics) => msg!("views-extensions-about-statistics").into(),
        _ => Text::data(manifest.description.clone()),
    }
}

/// What a permission allows.
fn permission_label(permission: &Permission) -> Msg {
    match permission {
        Permission::ProjectsRead => msg!("views-extensions-can-projectsRead"),
        Permission::GitRead => msg!("views-extensions-can-gitRead"),
        Permission::GitWrite => msg!("views-extensions-can-gitWrite"),
        Permission::GitHubRead => msg!("views-extensions-can-githubRead"),
        Permission::GitHubWrite => msg!("views-extensions-can-githubWrite"),
        Permission::TerminalCreate => msg!("views-extensions-can-terminalCreate"),
        Permission::NotificationsSend => msg!("views-extensions-can-notificationsSend"),
        Permission::Network(domain) => msg!("views-extensions-can-network", domain = domain.clone()),
        Permission::StorageOwn => msg!("views-extensions-can-storageOwn"),
        Permission::FilesReadProject => msg!("views-extensions-can-filesReadProject"),
    }
}

/// The names of what an extension adds at a point, as the interface shows
/// them.
fn added(manifest: &Manifest, point: Point, cx: &gpui::App) -> Vec<String> {
    let commands = (point == Point::Command)
        .then(crate::commands::all)
        .unwrap_or_default();
    manifest
        .contributes
        .at(point)
        .iter()
        // Opening the page: said with the pages.
        .filter(|id| point != Point::Command || !id.starts_with("nav."))
        .map(|id| {
            if let Some(title) = manifest
                .titles
                .contains_key(id)
                .then(|| title_of(manifest, id, cx))
            {
                return title;
            }
            let label = match point {
                Point::View => id.strip_prefix("project.").map_or_else(
                    || Page::from_id(id).map(Page::label),
                    |tab| {
                        ProjectTab::from_id(tab).map(|tab| {
                            msg!(
                                "views-extensions-projectTab",
                                name = t(&tab.label(), cx).to_string()
                            )
                        })
                    },
                ),
                Point::Widget => Kind::from_id(id).map(Kind::title),
                Point::Settings => SettingsSection::ALL
                    .into_iter()
                    .find(|s| s.id() == id)
                    .map(SettingsSection::label),
                Point::Command => commands.iter().find(|c| c.id == *id).map(|c| c.title.clone()),
                Point::StatusBarItem | Point::SearchProvider => {
                    return tr(&name_of(manifest), cx).to_string();
                }
            };
            label.map_or_else(|| id.clone(), |l| t(&l, cx).to_string())
        })
        .collect()
}

const fn point_label(point: Point) -> &'static str {
    match point {
        Point::View => "views",
        Point::Command => "commands",
        Point::Widget => "widgets",
        Point::SearchProvider => "search",
        Point::StatusBarItem => "statusBar",
        Point::Settings => "settings",
    }
}

/// A line of the journal.
fn event_label(entry: &JournalEntry, cx: &gpui::App) -> Msg {
    let permission = || {
        entry.detail.parse().map_or_else(
            |_| entry.detail.clone(),
            |p| t(&permission_label(&p), cx).to_string(),
        )
    };
    match entry.kind.as_str() {
        "enabled" => msg!("views-extensions-event-enabled"),
        "disabled" => msg!("views-extensions-event-disabled"),
        "granted" => msg!("views-extensions-event-granted", permission = permission()),
        "revoked" => msg!("views-extensions-event-revoked", permission = permission()),
        "denied" => msg!("views-extensions-event-denied", permission = permission()),
        _ => {
            let code = ErrorCode::parse(&entry.detail).unwrap_or(ErrorCode::Internal);
            let error = nexora_core::AppError::new(code);
            msg!(
                "views-extensions-event-failed",
                error = t(&Msg::error(&error), cx).to_string()
            )
        }
    }
}

/// The page.
pub struct ExtensionsView {
    services: Arc<Services>,
    shell: WeakEntity<Shell>,
    list: Vec<Extension>,
    /// The extension whose details are shown, with its journal.
    open: Option<(String, Vec<JournalEntry>)>,
    confirm: Option<(Entity<ConfirmDialog>, Subscription)>,
    /// The page of an extension, over the list.
    page: Option<(Entity<ExtensionPage>, Subscription)>,
    /// A file is being read.
    reading: bool,
}

/// What an extension the user adds asks for, before it is turned on.
fn consent(manifest: &Manifest, title: Msg, confirm: Msg, fingerprint: &str, cx: &gpui::App) -> Confirmation {
    let mut spec = Confirmation::new(title, confirm);
    spec.description = Some(
        msg!(
            "views-extensions-consent",
            author = manifest.author.clone(),
            version = manifest.version.to_string(),
            key = fingerprint.to_string()
        )
        .into(),
    );
    spec.consequences = manifest
        .permissions
        .iter()
        .map(|p| {
            let name = t(&permission_label(p), cx).to_string();
            if p.sensitive() {
                msg!("views-extensions-asksSensitive", permission = name).into()
            } else {
                msg!("views-extensions-asks", permission = name).into()
            }
        })
        .collect();
    if spec.consequences.is_empty() {
        spec.consequences
            .push(msg!("views-extensions-asksNothing").into());
    }
    spec.danger = false;
    spec
}

impl std::fmt::Debug for ExtensionsView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtensionsView")
            .field("list", &self.list.len())
            .finish_non_exhaustive()
    }
}

impl ExtensionsView {
    /// The page.
    pub fn new(services: Arc<Services>, shell: WeakEntity<Shell>, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[EXTENSIONS_CHANGED], |this: &mut Self, _, cx| {
            this.list = this.services.extensions.list();
            if let Some((id, _)) = this.open.take() {
                this.show(&id, cx);
            }
            cx.notify();
        });
        Self {
            list: services.extensions.list(),
            services,
            shell,
            open: None,
            confirm: None,
            page: None,
            reading: false,
        }
    }

    /// Asks `spec`, then does `then`.
    fn confirm(
        &mut self,
        spec: Confirmation,
        then: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let answered = cx.subscribe(&dialog, move |this, _, outcome: &ConfirmOutcome, cx| {
            this.confirm = None;
            if *outcome == ConfirmOutcome::Confirmed {
                then(this, cx);
            }
            cx.notify();
        });
        self.confirm = Some((dialog, answered));
        cx.notify();
    }

    /// Shows a page of an extension, or runs one of its commands.
    pub fn open_entry(&mut self, key: uuid::Uuid, window: &mut Window, cx: &mut Context<Self>) {
        let found = self.list.iter().find_map(|e| {
            let on = e.origin == Origin::Installed && e.state == State::Enabled;
            let entry = entries(&e.manifest).into_iter().find(|x| on && x.key() == key)?;
            Some((e.manifest.clone(), entry))
        });
        let Some((manifest, entry)) = found else { return };
        let page = cx.new(|cx| ExtensionPage::new(&self.services, &manifest, entry, window, cx));
        let left = cx.subscribe(&page, |this, _, _: &Left, cx| {
            this.page = None;
            cx.notify();
        });
        self.page = Some((page, left));
        cx.notify();
    }

    /// Asks for the file of an extension, then for an agreement.
    fn choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(file) = crate::startup::e2e_pick() {
            self.read_file(file, window, cx);
            return;
        }
        let chosen = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t(&msg!("views-extensions-install"), cx)),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = chosen.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update_in(cx, |this, window, cx| this.read_file(path, window, cx));
            }
        })
        .detach();
    }

    /// Reads the file of an extension and asks for an agreement.
    pub fn read_file(&mut self, path: std::path::PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.reading = true;
        cx.notify();
        let plugins = self.services.plugins.clone();
        let task = cx.background_spawn(async move { plugins.read(&path) });
        cx.spawn_in(window, async move |this, cx| {
            let candidate = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.reading = false;
                match candidate {
                    Ok(candidate) => this.offer(candidate, window, cx),
                    Err(e) => complain(&e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn offer(&mut self, candidate: Candidate, window: &mut Window, cx: &mut Context<Self>) {
        let manifest = &candidate.package.manifest;
        let name = manifest.name.clone();
        let (title, confirm) = if candidate.replaces.is_some() {
            (
                msg!("views-extensions-updateTitle", name = name),
                msg!("views-extensions-update"),
            )
        } else {
            (
                msg!("views-extensions-installTitle", name = name),
                msg!("views-extensions-installConfirm"),
            )
        };
        let spec = consent(manifest, title, confirm, &candidate.package.fingerprint(), cx);
        self.confirm(
            spec,
            move |this, cx| {
                let (plugins, candidate) = (this.services.plugins.clone(), candidate.clone());
                let task = cx.background_spawn(async move { plugins.install(candidate) });
                cx.spawn(async move |this, cx| {
                    let result = task.await;
                    let _ = this.update(cx, |_, cx| match result {
                        Ok(()) => {
                            Toasts::success(msg!("views-extensions-installed"), ToastOptions::default(), cx);
                        }
                        Err(e) => complain(&e, cx),
                    });
                })
                .detach();
            },
            window,
            cx,
        );
    }

    /// Removing an extension removes all it keeps: asked first.
    fn ask_removal(&mut self, id: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(
            msg!("views-extensions-removeTitle", name = name),
            msg!("views-extensions-remove"),
        );
        spec.description = Some(msg!("views-extensions-removeDescription").into());
        self.confirm(
            spec,
            move |this, cx| {
                if let Err(e) = this.services.plugins.uninstall(&id) {
                    complain(&e, cx);
                }
            },
            window,
            cx,
        );
    }

    /// What only an extension the user added has: its pages and commands,
    /// and its removal.
    fn own_buttons(index: usize, e: &Extension, cx: &Context<Self>) -> Vec<Button> {
        if e.origin != Origin::Installed {
            return Vec::new();
        }
        let mut buttons: Vec<Button> = Vec::new();
        if e.state == State::Enabled {
            for (n, entry) in entries(&e.manifest).into_iter().enumerate() {
                let key = entry.key();
                buttons.push(
                    Button::new(
                        SharedString::from(format!("extension-entry-{index}-{n}")),
                        Text::data(title_of(&e.manifest, &entry.id, cx)),
                    )
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Secondary)
                    .on_click(cx.listener(move |this, _, window, cx| this.open_entry(key, window, cx))),
                );
            }
        }
        let (id, name) = (e.manifest.id.clone(), e.manifest.name.clone());
        buttons.push(
            Button::new(("extension-remove", index), msg!("views-extensions-remove"))
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.ask_removal(id.clone(), name.clone(), window, cx);
                })),
        );
        buttons
    }

    fn show(&mut self, id: &str, cx: &mut Context<Self>) {
        match self.services.extensions.journal(id) {
            Ok(journal) => self.open = Some((id.to_string(), journal)),
            Err(e) => {
                Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
            }
        }
        cx.notify();
    }

    fn set(&self, id: &str, on: bool, cx: &mut Context<Self>) {
        if let Err(e) = self.services.extensions.set(id, on) {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
    }

    /// Turning off asks first: a whole part of the application goes.
    fn ask(&mut self, index: usize, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.list.get(index) else { return };
        let id = e.manifest.id.clone();
        if on && e.origin == Origin::Installed {
            let key = self.services.plugins.fingerprint(&id).unwrap_or_default();
            let title = msg!("views-extensions-onTitle", name = e.manifest.name.clone());
            let spec = consent(&e.manifest, title, msg!("views-extensions-turnOn"), &key, cx);
            let accepted = e.manifest.permissions.clone();
            self.confirm(
                spec,
                move |this, cx| {
                    if let Err(e) = this.services.extensions.accept(&id, &accepted) {
                        complain(&e, cx);
                    }
                },
                window,
                cx,
            );
            return;
        }
        if on {
            self.set(&id, true, cx);
            return;
        }
        let mut spec = Confirmation::new(
            msg!(
                "views-extensions-offTitle",
                name = tr(&name_of(&e.manifest), cx).to_string()
            ),
            msg!("views-extensions-offConfirm"),
        );
        spec.description = Some(msg!("views-extensions-offDescription").into());
        spec.danger = false;
        self.confirm(spec, move |this, cx| this.set(&id, false, cx), window, cx);
    }

    fn details(e: &Extension, journal: &[JournalEntry], cx: &Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let lang = nexora_ui::i18n::language(cx);
        let block = |title: Msg, lines: Vec<String>| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(240.0))
                .gap(px(4.0))
                .child(div().text_color(theme.palette.text_faint).child(t(&title, cx)))
                .children(lines.into_iter().map(|l| div().child(SharedString::from(l))))
        };
        let adds = Point::ALL
            .into_iter()
            .filter_map(|point| {
                let names = added(&e.manifest, point, cx);
                (!names.is_empty()).then(|| {
                    t(
                        &Msg::dynamic(
                            nexora_i18n::msg_prefix!("views-extensions-adds-"),
                            point_label(point),
                        )
                        .arg("names", names.join(", ")),
                        cx,
                    )
                    .to_string()
                })
            })
            .collect();
        let can = e
            .manifest
            .permissions
            .iter()
            .map(|p| t(&permission_label(p), cx).to_string())
            .collect();
        let now = nexora_widgets::data::now_millis();
        let events: Vec<String> = journal
            .iter()
            .take(5)
            .map(|j| {
                t(
                    &msg!(
                        "views-extensions-eventLine",
                        event = t(&event_label(j, cx), cx).to_string(),
                        when = nexora_i18n::format::relative(j.at, now, lang)
                    ),
                    cx,
                )
                .to_string()
            })
            .collect();
        div()
            .pl(px(28.0))
            .flex()
            .flex_wrap()
            .gap_x(px(32.0))
            .gap_y(px(12.0))
            .text_size(text_px(text::SM.size))
            .text_color(theme.palette.text_muted)
            .child(block(msg!("views-extensions-addsTitle"), adds))
            .child(block(msg!("views-extensions-canTitle"), can))
            .when(!events.is_empty(), |d| {
                d.child(block(msg!("views-extensions-journalTitle"), events))
            })
            .when(e.origin == Origin::Installed && !e.granted.is_empty(), |d| {
                d.child(Self::given(e, cx))
            })
            .into_any_element()
    }

    /// The permissions given to an extension the user added, to take back.
    fn given(e: &Extension, cx: &Context<Self>) -> AnyElement {
        div()
            .w_full()
            .ml(px(-8.0))
            .flex()
            .flex_wrap()
            .gap(px(4.0))
            .children(e.granted.iter().enumerate().map(|(n, permission)| {
                let (id, taken) = (e.manifest.id.clone(), permission.clone());
                let name = t(&permission_label(permission), cx).to_string();
                Button::new(
                    ("extension-revoke", n),
                    msg!("views-extensions-revoke", permission = name),
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Err(e) = this.services.extensions.revoke(&id, &taken) {
                        complain(&e, cx);
                    }
                }))
            }))
            .into_any_element()
    }

    #[allow(clippy::too_many_lines, reason = "one tree: name, state, actions and switch")]
    fn card(&self, index: usize, e: &Extension, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let page = page_of(&e.manifest);
        let name = tr(&name_of(&e.manifest), cx);
        let open = self
            .open
            .as_ref()
            .filter(|(id, _)| *id == e.manifest.id)
            .map(|(_, journal)| journal.as_slice());
        let state = match e.state {
            State::Enabled | State::Disabled => None,
            State::Incompatible => Some((msg!("views-extensions-incompatible"), Tone::Warning)),
            State::Failed => Some((msg!("views-extensions-failed"), Tone::Danger)),
        };
        let this = cx.entity().downgrade();
        let id = e.manifest.id.clone();
        let is_open = open.is_some();
        let section = e
            .manifest
            .contributes
            .settings
            .iter()
            .find_map(|s| SettingsSection::ALL.into_iter().find(|x| x.id() == s))
            .filter(|_| e.state == State::Enabled);
        let details = Button::new(
            ("extension-details", index),
            if is_open {
                msg!("views-extensions-less")
            } else {
                msg!("views-extensions-details")
            },
        )
        .size(ButtonSize::Sm)
        .variant(ButtonVariant::Ghost)
        .on_click(cx.listener(move |this, _, _, cx| {
            if is_open {
                this.open = None;
                cx.notify();
            } else {
                this.show(&id, cx);
            }
        }));
        div()
            .id(("extension", index))
            .accessible(Role::Group, name.clone())
            .flex()
            .flex_col()
            .gap(px(12.0))
            .p(px(16.0))
            .border_1()
            .border_color(theme.palette.border)
            .rounded(px(radius::LG))
            .bg(theme.palette.bg_subtle)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(12.0))
                    .child(
                        div()
                            .pt(px(2.0))
                            .child(Icon::new(page.map_or(IconName::Blocks, Page::icon)).size(IconSize::Md)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(div().font_weight(gpui::FontWeight::MEDIUM).child(name.clone()))
                                    .child(
                                        div()
                                            .text_size(text_px(text::XS.size))
                                            .text_color(theme.palette.text_faint)
                                            .child(SharedString::from(e.manifest.version.to_string())),
                                    )
                                    .when(e.origin == Origin::Installed, |d| {
                                        d.child(Badge::new(msg!("views-extensions-added")))
                                    })
                                    .when_some(state, |d, (label, tone)| {
                                        d.child(Badge::new(label).tone(tone))
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(text_px(text::SM.size))
                                    .text_color(theme.palette.text_muted)
                                    .child(tr(&about(&e.manifest), cx)),
                            )
                            .child(
                                div()
                                    .pt(px(4.0))
                                    .ml(px(-8.0))
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(4.0))
                                    .child(details)
                                    .children(Self::own_buttons(index, e, cx))
                                    .when_some(section, |d, section| {
                                        let shell = self.shell.clone();
                                        d.child(
                                            Button::new(
                                                ("extension-settings", index),
                                                msg!("views-extensions-settings"),
                                            )
                                            .size(ButtonSize::Sm)
                                            .variant(ButtonVariant::Ghost)
                                            .on_click(
                                                move |_, window, cx| {
                                                    let _ = shell.update(cx, |s, cx| {
                                                        s.navigate(Route::Settings(section), window, cx);
                                                    });
                                                },
                                            ),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        Switch::new(
                            ("extension-switch", index),
                            msg!("views-extensions-switch", name = name.to_string()),
                            e.state == State::Enabled,
                        )
                        .bare()
                        .disabled(e.state == State::Incompatible)
                        .on_change(move |on, window, cx| {
                            let _ = this.update(cx, |this, cx| this.ask(index, on, window, cx));
                        }),
                    ),
            )
            .when_some(open, |d, journal| d.child(Self::details(e, journal, cx)))
            .into_any_element()
    }
}

impl Render for ExtensionsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((page, _)) = &self.page {
            return div().size_full().child(page.clone());
        }
        let theme = cx.global::<Theme>().clone();
        let list = self.list.clone();
        let cards: Vec<_> = list
            .iter()
            .enumerate()
            .map(|(i, e)| self.card(i, e, cx))
            .collect();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                ViewHeader::new(Page::Extensions.icon(), Page::Extensions.label())
                    .description(msg!("views-extensions-description"))
                    .action(
                        Button::new("extension-install", msg!("views-extensions-install"))
                            .size(ButtonSize::Sm)
                            .icon(IconName::Plus)
                            .loading(self.reading)
                            .on_click(cx.listener(|this, _, window, cx| this.choose(window, cx))),
                    ),
            )
            .child(
                div()
                    .id("extensions-content")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .p(px(16.0))
                            .max_w(px(WIDTH))
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .children(cards)
                            .child(
                                div()
                                    .text_size(text_px(text::XS.size))
                                    .text_color(theme.palette.text_faint)
                                    .child(t(
                                        &msg!("views-extensions-api", version = API_VERSION.to_string()),
                                        cx,
                                    )),
                            ),
                    )
                    .scrollbar(),
            )
            .children(self.confirm.as_ref().map(|(d, _)| d.clone()))
    }
}
