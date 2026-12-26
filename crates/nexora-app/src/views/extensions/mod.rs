//! The Extensions page: those installed and those that can be, what each
//! adds and what it may do. The modules of the application are among them.

use std::sync::Arc;

use gpui::{
    AnyElement, AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled,
    Subscription, WeakEntity, Window, div, prelude::FluentBuilder,
};
use nexora_core::{AppError, ErrorCode};
use nexora_i18n::{Msg, Text, msg};
use nexora_plugins::{Extension, JournalEntry, Manifest, Origin, Permission, Point, State};
use nexora_ui::i18n::{t, text as tr};
use nexora_ui::scale::px;
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::Theme;
use nexora_updates::catalogue::{Listed, Rating};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::EmptyState;
use nexora_widgets::input::SearchInput;
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, IconButton, IconName};

mod detail;
mod list;

use super::extension_page::{ExtensionPage, Left, complain, title_of};
use crate::extensions::EXTENSIONS_CHANGED;
use crate::nav::{Page, ProjectTab, SettingsSection};
use crate::plugins::{Candidate, entries};
use crate::shell::Shell;
use crate::startup::Services;
use crate::views::dashboard::layout::Kind;

/// Width of the list.
const LIST: f32 = 340.0;

/// The page of a manifest: its first view that is a page.
fn page_of(manifest: &Manifest) -> Option<Page> {
    manifest.contributes.views.iter().find_map(|v| Page::from_id(v))
}

/// The name of an extension, translated for a module of the application.
pub(crate) fn name_of(manifest: &Manifest, cx: &gpui::App) -> SharedString {
    page_of(manifest).map_or_else(
        || title_of(manifest, &manifest.id, cx).into(),
        |p| t(&p.label(), cx),
    )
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
                    return name_of(manifest, cx).to_string();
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
            let error = AppError::new(code);
            msg!(
                "views-extensions-event-failed",
                error = t(&Msg::error(&error), cx).to_string()
            )
        }
    }
}

/// The extensions of the catalogue.
enum Remote {
    /// This build has no catalogue.
    Absent,
    /// Being read.
    Reading,
    /// It cannot be read.
    Failed(AppError),
    /// Read.
    Ready(Arc<Vec<Listed>>),
}

/// An extension, installed or not, as the page shows it.
#[derive(Clone)]
struct Item {
    id: String,
    name: SharedString,
    about: SharedString,
    icon: IconName,
    author: SharedString,
    version: String,
    /// It is here: a module of the application, or added by the user.
    here: Option<Extension>,
    /// It is in the catalogue.
    listed: Option<Listed>,
    /// It counts among those installed: a module that is off does not.
    installed: bool,
}

impl Item {
    /// The version of the catalogue, when it is newer.
    fn newer(&self) -> Option<&Listed> {
        self.listed
            .as_ref()
            .filter(|l| self.installed && nexora_updates::is_newer(&l.version, &self.version))
    }

    fn matches(&self, words: &str) -> bool {
        let text = format!("{} {} {}", self.name, self.about, self.author).to_lowercase();
        words.split_whitespace().all(|w| text.contains(w))
    }
}

/// The rating of an extension, as it is written: "4.5 / 5 (12 ratings)".
fn rating_label(rating: Rating, cx: &gpui::App) -> Msg {
    let average = nexora_i18n::format::number_with(rating.average(), nexora_ui::i18n::language(cx), 1);
    msg!(
        "views-extensions-rating",
        average = average,
        count = i64::from(rating.count)
    )
}

/// The page.
pub struct ExtensionsView {
    services: Arc<Services>,
    shell: WeakEntity<Shell>,
    list: Vec<Extension>,
    remote: Remote,
    search: Entity<SearchInput>,
    /// The extension whose details are shown, with its journal.
    open: Option<(String, Vec<JournalEntry>)>,
    /// The extension being downloaded.
    fetching: Option<String>,
    confirm: Option<(Entity<ConfirmDialog>, Subscription)>,
    /// The page of an extension, over the list.
    page: Option<(Entity<ExtensionPage>, Subscription)>,
    /// A file is being read.
    reading: bool,
    _search: Subscription,
}

/// What an extension the user adds asks for, before it is turned on;
/// `fingerprint`: that of its author, unless it comes from the catalogue.
fn consent(
    manifest: &Manifest,
    title: Msg,
    confirm: Msg,
    fingerprint: Option<String>,
    cx: &gpui::App,
) -> Confirmation {
    let mut spec = Confirmation::new(title, confirm);
    let (author, version) = (manifest.author.clone(), manifest.version.to_string());
    spec.description = Some(match fingerprint {
        Some(key) => msg!(
            "views-extensions-consent",
            author = author,
            version = version,
            key = key
        )
        .into(),
        None => msg!(
            "views-extensions-consentListed",
            author = author,
            version = version
        )
        .into(),
    });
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
    pub fn new(
        services: Arc<Services>,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        observe_events(cx, &[EXTENSIONS_CHANGED], |this: &mut Self, _, cx| {
            this.list = this.services.extensions.list();
            if let Some((id, _)) = this.open.take() {
                this.show(&id, cx);
            }
            cx.notify();
        });
        let label = msg!("views-extensions-search");
        let search = cx.new(|cx| SearchInput::new(label.clone(), label, window, cx));
        let typed = cx.subscribe(&search, |_: &mut Self, _, _: &Changed, cx| cx.notify());
        let mut this = Self {
            list: services.extensions.list(),
            remote: Remote::Absent,
            search,
            services,
            shell,
            open: None,
            fetching: None,
            confirm: None,
            page: None,
            reading: false,
            _search: typed,
        };
        this.read_catalogue(false, cx);
        this
    }

    /// Reads the catalogue; `again`: even if it was read a moment ago.
    fn read_catalogue(&mut self, again: bool, cx: &mut Context<Self>) {
        let catalogue = self.services.catalogue.clone();
        if !catalogue.exists() {
            return;
        }
        self.remote = Remote::Reading;
        let task = cx.background_spawn(async move { catalogue.list(again) });
        cx.spawn(async move |this, cx| {
            let read = task.await;
            let _ = this.update(cx, |this, cx| {
                this.remote = match read {
                    Ok(list) => Remote::Ready(list),
                    Err(e) => {
                        tracing::warn!(error = %e, "catalogue of extensions not read");
                        Remote::Failed(e)
                    }
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Every extension, installed ones first, each part by name.
    fn items(&self, cx: &gpui::App) -> Vec<Item> {
        let listed: &[Listed] = match &self.remote {
            Remote::Ready(list) => list,
            _ => &[],
        };
        let french = nexora_ui::i18n::language(cx).tag();
        let mut items: Vec<Item> = self
            .list
            .iter()
            .map(|e| {
                let own = e.origin == Origin::Installed;
                let listed = listed.iter().find(|l| own && l.id == e.manifest.id);
                let about = listed.map_or_else(
                    || tr(&about(&e.manifest), cx),
                    |l| l.description.get(french).to_string().into(),
                );
                Item {
                    id: e.manifest.id.clone(),
                    name: name_of(&e.manifest, cx),
                    about,
                    icon: page_of(&e.manifest).map_or(IconName::Blocks, Page::icon),
                    author: e.manifest.author.clone().into(),
                    version: e.manifest.version.to_string(),
                    installed: own || e.state != State::Disabled,
                    here: Some(e.clone()),
                    listed: listed.cloned(),
                }
            })
            .collect();
        let new = |l: &&Listed| !self.list.iter().any(|e| e.manifest.id == l.id);
        items.extend(listed.iter().filter(new).map(|l| Item {
            id: l.id.clone(),
            name: l.name.get(french).to_string().into(),
            about: l.description.get(french).to_string().into(),
            icon: IconName::Blocks,
            author: l.author.clone().into(),
            version: l.version.clone(),
            here: None,
            listed: Some(l.clone()),
            installed: false,
        }));
        items.sort_by_key(|i| (!i.installed, i.name.to_lowercase()));
        items
    }

    /// Installs an extension that is not, or its newer version.
    fn install(&mut self, item: &Item, window: &mut Window, cx: &mut Context<Self>) {
        let Some(listed) = item.listed.clone() else {
            // A module of the application: it is already on this computer.
            self.set(&item.id, true, cx);
            self.show(&item.id, cx);
            return;
        };
        self.show(&item.id, cx);
        self.fetching = Some(listed.id.clone());
        let (catalogue, plugins) = (self.services.catalogue.clone(), self.services.plugins.clone());
        let task = cx.background_spawn(async move {
            let file = catalogue.file(&listed)?;
            plugins.read_listed(&listed, file)
        });
        cx.spawn_in(window, async move |this, cx| {
            let candidate = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.fetching = None;
                match candidate {
                    Ok(candidate) => this.offer(candidate, window, cx),
                    Err(e) => complain(&e, cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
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
        let name = name_of(manifest, cx).to_string();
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
        let fingerprint = (!candidate.listed).then(|| candidate.package.fingerprint());
        let id = manifest.id.clone();
        let spec = consent(manifest, title, confirm, fingerprint, cx);
        self.confirm(
            spec,
            move |this, cx| {
                let (plugins, candidate) = (this.services.plugins.clone(), candidate.clone());
                let id = id.clone();
                let task = cx.background_spawn(async move { plugins.install(candidate) });
                cx.spawn(async move |this, cx| {
                    let result = task.await;
                    let _ = this.update(cx, |this, cx| match result {
                        Ok(()) => {
                            this.show(&id, cx);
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

    /// Shows the details of an extension; one that is not installed has no
    /// journal.
    fn show(&mut self, id: &str, cx: &mut Context<Self>) {
        let journal = match self.services.extensions.journal(id) {
            Ok(journal) => journal,
            Err(e) => {
                complain(&e, cx);
                Vec::new()
            }
        };
        self.open = Some((id.to_string(), journal));
        cx.notify();
    }

    fn set(&self, id: &str, on: bool, cx: &mut Context<Self>) {
        if let Err(e) = self.services.extensions.set(id, on) {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
    }

    /// Turns an extension the user added back on, once they agree again.
    fn turn_on(&mut self, e: &Extension, window: &mut Window, cx: &mut Context<Self>) {
        let id = e.manifest.id.clone();
        let key = self.services.plugins.fingerprint(&id).unwrap_or_default();
        let title = msg!(
            "views-extensions-onTitle",
            name = name_of(&e.manifest, cx).to_string()
        );
        let spec = consent(&e.manifest, title, msg!("views-extensions-turnOn"), Some(key), cx);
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
    }

    /// Taking a module out asks first: a whole part of the application goes.
    fn ask_module_removal(&mut self, item: &Item, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(
            msg!("views-extensions-removeTitle", name = item.name.to_string()),
            msg!("views-extensions-remove"),
        );
        spec.description = Some(msg!("views-extensions-offDescription").into());
        spec.danger = false;
        let id = item.id.clone();
        self.confirm(spec, move |this, cx| this.set(&id, false, cx), window, cx);
    }
}

impl Render for ExtensionsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((page, _)) = &self.page {
            return div().size_full().child(page.clone());
        }
        let items = self.items(cx);
        let chosen = self
            .open
            .as_ref()
            .and_then(|(id, _)| items.iter().find(|i| i.id == *id));
        let theme = cx.global::<Theme>().clone();
        let reading = matches!(self.remote, Remote::Reading);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                ViewHeader::new(Page::Extensions.icon(), Page::Extensions.label())
                    .description(msg!("views-extensions-description"))
                    .when(self.services.catalogue.exists(), |d| {
                        d.action(
                            IconButton::new(
                                "extensions-refresh",
                                IconName::RefreshCw,
                                msg!("views-extensions-refresh"),
                            )
                            .size(ButtonSize::Sm)
                            .loading(reading)
                            .on_click(cx.listener(|this, _, _, cx| this.read_catalogue(true, cx))),
                        )
                    })
                    .action(
                        Button::new("extension-install", msg!("views-extensions-install"))
                            .size(ButtonSize::Sm)
                            .icon(IconName::FolderOpen)
                            .loading(self.reading)
                            .on_click(cx.listener(|this, _, window, cx| this.choose(window, cx))),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(
                        div()
                            .w(px(LIST))
                            .flex_none()
                            .h_full()
                            .border_r_1()
                            .border_color(theme.palette.border)
                            .child(self.side(&items, cx)),
                    )
                    .child(div().flex_1().min_w_0().h_full().child(match chosen {
                        Some(item) => self.detail(item, cx),
                        None => nothing_chosen(),
                    })),
            )
            .children(self.confirm.as_ref().map(|(d, _)| d.clone()))
    }
}

fn nothing_chosen() -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            EmptyState::new(IconName::Blocks, msg!("views-extensions-choose"))
                .description(msg!("views-extensions-chooseHint")),
        )
        .into_any_element()
}
