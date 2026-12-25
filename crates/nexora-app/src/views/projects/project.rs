//! A project: header (name, path, branch, badges, quick actions) and its
//! tabs. Overview and Settings are ported; the others announce their
//! module.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, ClipboardItem, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription, WeakEntity,
    Window, div, prelude::FluentBuilder,
};
use nexora_core::{AppError, ErrorCode, Event};
use nexora_i18n::{Msg, Text, msg};
use nexora_projects::{Activity, Metadata, Project, Status, TagInfo};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::dialog::ConfirmDialog;
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tag, Tone};
use nexora_widgets::input::TextField;
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::navigation::{TabItem, Tabs};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::tech_icon::{TechIcon, tech_name};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use super::actions::{self, ActionHost};
use super::menus::project_entries;
use super::name_dialog::NameDialog;
use super::state::TabMemory;
use super::{RELOAD_ON, cells};
use crate::extensions::ids;
use crate::nav::{ProjectTab, Route};
use crate::projects::{OpenTarget, Projects, UserStatus};
use crate::shell::Shell;
use crate::startup::Services;
use crate::views::files::{FilesEvent, FilesView};

/// The file of the remembered tabs.
#[must_use]
pub fn tabs_file(data: &std::path::Path) -> std::path::PathBuf {
    data.join("project-tabs.json")
}

impl ProjectView {
    /// The Git tab, when it is the one shown.
    #[must_use]
    pub fn git_view(&self) -> Option<Entity<crate::views::git::GitView>> {
        self.git.clone()
    }

    /// The Files tab, when it is the one shown.
    #[must_use]
    pub fn files_view(&self) -> Option<Entity<FilesView>> {
        self.files.clone()
    }

    /// The Terminals tab, once shown.
    #[must_use]
    pub fn terminals_view(&self) -> Option<Entity<crate::views::terminal::project::ProjectTerminals>> {
        self.terminals.clone()
    }
}

/// The route of a project on the tab it showed last time.
#[must_use]
pub fn route_of(services: &Services, id: &str) -> Option<Route> {
    let uuid = uuid::Uuid::parse_str(id).ok()?;
    let memory = TabMemory::load(&tabs_file(&services.paths.data));
    let tab = memory
        .get(id)
        .and_then(ProjectTab::from_id)
        .unwrap_or(ProjectTab::Overview);
    Some(Route::Project(uuid, tab))
}

/// Recent activity shown on the overview.
const ACTIVITY_SHOWN: usize = 20;
/// The editor value meaning "the default editor".
const DEFAULT_EDITOR: &str = "default";

#[derive(Debug)]
enum Loaded {
    Loading,
    Ready(Rc<Project>),
    Failed(AppError),
}

/// The form of the Settings tab.
struct Form {
    name: Entity<TextField>,
    description: Entity<TextField>,
    color: Entity<TextField>,
    editor: Entity<Select>,
    editor_value: String,
    saving: bool,
}

/// The view of a project.
pub struct ProjectView {
    shell: WeakEntity<Shell>,
    actions: Projects,
    id: String,
    tab: ProjectTab,
    loaded: Loaded,
    loading: bool,
    activity: Vec<Activity>,
    tags: Vec<TagInfo>,
    form: Option<Form>,
    menu: Entity<Menu>,
    tag_menu: Entity<Menu>,
    confirm: Option<Entity<ConfirmDialog>>,
    naming: Option<Entity<NameDialog>>,
    git: Option<Entity<crate::views::git::GitView>>,
    terminals: Option<Entity<crate::views::terminal::project::ProjectTerminals>>,
    tasks: Option<Entity<crate::views::tasks::TasksView>>,
    notes: Option<Entity<crate::views::notes::NotesView>>,
    files: Option<Entity<FilesView>>,
    dependencies: Option<Entity<super::dependencies::DependenciesView>>,
    requests: Option<Entity<crate::views::requests::RequestsView>>,
    /// The environment of the project (Overview: versions; Settings:
    /// variables).
    environment: Option<Entity<super::environment::ProjectEnvironment>>,
    terminal: crate::terminals::TerminalService,
    extensions: crate::extensions::Extensions,
    /// The saved commands with a launch button: identifier and name.
    launchers: Vec<(String, String)>,
    subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for ProjectView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjectView")
            .field("id", &self.id)
            .field("tab", &self.tab)
            .finish_non_exhaustive()
    }
}

impl ActionHost for ProjectView {
    fn projects(&self) -> &Projects {
        &self.actions
    }

    fn set_confirm(&mut self, dialog: Option<Entity<ConfirmDialog>>) {
        self.confirm = dialog;
    }

    fn keep(&mut self, subscription: Subscription) {
        self.subscriptions.push(subscription);
    }

    fn shell(&self) -> WeakEntity<Shell> {
        self.shell.clone()
    }

    fn set_naming(&mut self, dialog: Option<Entity<NameDialog>>) {
        self.naming = dialog;
    }
}

impl ProjectView {
    /// The project `id` on `tab`; the tab is remembered.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "built by the router like the other views"
    )]
    pub fn new(
        id: uuid::Uuid,
        tab: ProjectTab,
        shell: WeakEntity<Shell>,
        services: Arc<Services>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let id = id.to_string();
        let mut memory = TabMemory::load(&tabs_file(&services.paths.data));
        memory.remember(&tabs_file(&services.paths.data), &id, tab.id());
        let menu = cx.new(|cx| Menu::new(msg!("projects-actions", name = ""), Vec::new(), cx));
        let tag_menu = cx.new(|cx| Menu::new(msg!("views-project-settings-addTag"), Vec::new(), cx));
        let subscriptions = vec![
            cx.subscribe_in(
                &menu,
                window,
                |this: &mut Self, _, chosen: &MenuChosen, window, cx| {
                    if let Loaded::Ready(p) = &this.loaded {
                        let targets = [p.clone()];
                        actions::choose(this, chosen.0.as_ref(), &targets, window, cx);
                    }
                },
            ),
            cx.subscribe_in(
                &tag_menu,
                window,
                |this: &mut Self, _, chosen: &MenuChosen, window, cx| {
                    let Loaded::Ready(p) = &this.loaded else {
                        return;
                    };
                    let targets = [p.clone()];
                    if let Some(tag) = chosen.0.strip_prefix("tag:") {
                        actions::set_tag(this, &targets, tag.to_string(), true, cx);
                    } else {
                        actions::ask_new_tag(this, &targets, window, cx);
                    }
                },
            ),
        ];
        observe_events(cx, RELOAD_ON, |this: &mut Self, _: &Event, cx| this.load(cx));
        let mut view = Self {
            shell,
            actions: services.projects.clone(),
            extensions: services.extensions.clone(),
            id,
            tab,
            loaded: Loaded::Loading,
            loading: false,
            activity: Vec::new(),
            tags: Vec::new(),
            form: None,
            menu,
            tag_menu,
            confirm: None,
            naming: None,
            git: None,
            terminals: None,
            tasks: None,
            notes: None,
            files: None,
            dependencies: None,
            requests: None,
            terminal: services.terminal.clone(),
            launchers: Vec::new(),
            environment: None,
            subscriptions,
        };
        view.load(cx);
        if tab == ProjectTab::Git {
            let git = services.git.clone();
            let data = services.paths.data.clone();
            let id = view.id.clone();
            view.git = Some(cx.new(|cx| crate::views::git::GitView::new(id, git, &data, window, cx)));
        }
        if tab == ProjectTab::Terminals
            && let Ok(uuid) = uuid::Uuid::parse_str(&view.id)
        {
            view.terminals = Some(cx.new(|cx| {
                crate::views::terminal::project::ProjectTerminals::new(&services, uuid, window, cx)
            }));
        }
        let off = services
            .extensions
            .missing(Route::Project(uuid::Uuid::nil(), tab))
            .is_some();
        if tab == ProjectTab::Tasks && !off {
            let id = Some(view.id.clone());
            view.tasks = Some(cx.new(|cx| crate::views::tasks::TasksView::new(id, &services, window, cx)));
        }
        if tab == ProjectTab::Notes && !off {
            let id = Some(view.id.clone());
            view.notes = Some(cx.new(|cx| crate::views::notes::NotesView::new(id, &services, window, cx)));
        }
        if tab == ProjectTab::Files {
            view.open_files(&services, window, cx);
        }
        if tab == ProjectTab::Requests {
            view.open_requests(&services, window, cx);
        }
        view.open_environment(&services, window, cx);
        view
    }

    /// The tools and variables of the project, in the tabs that show them.
    fn open_environment(&mut self, services: &Arc<Services>, window: &mut Window, cx: &mut Context<Self>) {
        use super::environment::{Part, ProjectEnvironment};
        let part = match self.tab {
            ProjectTab::Overview => Part::Versions,
            ProjectTab::Settings => Part::Variables,
            _ => return,
        };
        if !services.extensions.enabled(ids::ENVIRONMENTS) {
            return;
        }
        let (service, id) = (services.environments.clone(), self.id.clone());
        self.environment = Some(cx.new(|cx| ProjectEnvironment::new(service, id, part, window, cx)));
    }

    fn open_requests(&mut self, services: &Arc<Services>, window: &mut Window, cx: &mut Context<Self>) {
        use crate::views::requests::{OpenVariables, RequestsView};
        let (service, id) = (services.requests.clone(), self.id.clone());
        let requests = cx.new(|cx| RequestsView::new(service, id, window, cx));
        self.subscriptions.push(cx.subscribe_in(
            &requests,
            window,
            |this: &mut Self, _, _: &OpenVariables, window, cx| {
                this.go(ProjectTab::Settings, window, cx);
            },
        ));
        self.requests = Some(requests);
    }

    fn open_files(&mut self, services: &Arc<Services>, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.id.clone();
        let files = FilesView::kept(id, services, window, cx);
        self.subscriptions.push(cx.subscribe_in(
            &files,
            window,
            |this: &mut Self, _, event: &FilesEvent, window, cx| {
                let (path, history) = match event {
                    FilesEvent::Changes(path) => (path.clone(), false),
                    FilesEvent::History(path) => (path.clone(), true),
                };
                crate::views::git::ask_for(&this.id, path, history, cx);
                this.go(ProjectTab::Git, window, cx);
            },
        ));
        self.files = Some(files);
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        self.loading = true;
        let (actions, id, terminal) = (self.actions.clone(), self.id.clone(), self.terminal.clone());
        let task = cx.background_spawn(async move {
            let repo = actions.repository();
            let project = repo.get(&id)?;
            let activity = repo.list_activity(&id, ACTIVITY_SHOWN).unwrap_or_default();
            let tags = actions.tags().unwrap_or_default();
            let launchers = terminal
                .store()
                .commands(&id)
                .unwrap_or_default()
                .into_iter()
                .filter(|c| c.button)
                .map(|c| (c.id, c.name))
                .collect::<Vec<_>>();
            Ok::<_, AppError>((project, activity, tags, launchers))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match result {
                    Ok((project, activity, tags, launchers)) => {
                        this.loaded = Loaded::Ready(Rc::new(project));
                        this.activity = activity;
                        this.tags = tags;
                        this.launchers = launchers;
                    }
                    Err(e) => this.loaded = Loaded::Failed(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn go(&self, tab: ProjectTab, window: &mut Window, cx: &mut App) {
        let Ok(uuid) = uuid::Uuid::parse_str(&self.id) else {
            return;
        };
        if let Some(shell) = self.shell.upgrade() {
            shell.update(cx, |s, cx| s.navigate(Route::Project(uuid, tab), window, cx));
        }
    }

    /// Whether the tab shown scrolls by itself, in the whole height.
    fn fills(&self, project: &Project) -> bool {
        match self.tab {
            ProjectTab::Git => self.git.is_some(),
            ProjectTab::Terminals => self.terminals.is_some(),
            ProjectTab::Tasks => self.tasks.is_some(),
            ProjectTab::Notes => self.notes.is_some(),
            ProjectTab::Files => self.files.is_some() && present(project),
            ProjectTab::Dependencies => self.dependencies.is_some() && present(project),
            ProjectTab::Requests => self.requests.is_some(),
            ProjectTab::Overview | ProjectTab::Settings => false,
        }
    }

    /// Reads the manifests when their tab is first shown.
    fn ensure_dependencies(&mut self, project: &Project, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab == ProjectTab::Dependencies && self.dependencies.is_none() && present(project) {
            let root = std::path::PathBuf::from(&project.path);
            let service = self.actions.dependencies().clone();
            self.dependencies =
                Some(cx.new(|cx| super::dependencies::DependenciesView::new(root, service, window, cx)));
        }
    }

    /// Builds the form of the Settings tab from the project, once.
    fn ensure_form(&mut self, project: &Project, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.is_some() {
            return;
        }
        let field =
            |label: Msg, value: &str, rows: Option<usize>, window: &mut Window, cx: &mut Context<Self>| {
                let value = value.to_string();
                cx.new(|cx| {
                    let mut f = match rows {
                        Some(rows) => TextField::multiline(label, Text::data(""), rows, window, cx),
                        None => TextField::new(label, Text::data(""), window, cx),
                    };
                    f.set_text(&value, window, cx);
                    f
                })
            };
        let name = field(
            msg!("views-project-settings-name"),
            &project.display_name,
            None,
            window,
            cx,
        );
        let description = field(
            msg!("views-project-settings-description"),
            &project.description,
            Some(3),
            window,
            cx,
        );
        let color = field(
            msg!("views-project-settings-color"),
            &project.color,
            None,
            window,
            cx,
        );
        let editor_value = if project.editor.is_empty() {
            DEFAULT_EDITOR.to_string()
        } else {
            project.editor.clone()
        };
        let current = SharedString::from(editor_value.clone());
        let editor = cx.new(|cx| {
            Select::new(
                "project-editor",
                msg!("views-project-settings-editor"),
                vec![SelectOption::new(
                    DEFAULT_EDITOR,
                    msg!("views-project-settings-editorDefault"),
                )],
                Some(current),
                cx,
            )
        });
        for f in [&name, &description, &color] {
            self.subscriptions
                .push(cx.subscribe(f, |_: &mut Self, _, _: &Changed, cx| cx.notify()));
        }
        self.subscriptions.push(
            cx.subscribe(&editor, |this: &mut Self, _, e: &SelectChanged, cx| {
                if let Some(form) = &mut this.form {
                    form.editor_value = e.0.to_string();
                }
                cx.notify();
            }),
        );
        // The editors are detected in the background (a few folders read).
        let actions = self.actions.clone();
        let task = cx.background_spawn(async move { actions.editors().0 });
        let select = editor.clone();
        cx.spawn(async move |_, cx| {
            let list = task.await;
            select.update(cx, |s, cx| {
                let mut options = vec![SelectOption::new(
                    DEFAULT_EDITOR,
                    msg!("views-project-settings-editorDefault"),
                )];
                options.extend(
                    list.into_iter()
                        .map(|e| SelectOption::new(e.id, Text::data(e.name))),
                );
                s.set_options(options, cx);
            });
        })
        .detach();
        self.form = Some(Form {
            name,
            description,
            color,
            editor,
            editor_value,
            saving: false,
        });
    }

    fn draft(&self, cx: &App) -> Option<Metadata> {
        let form = self.form.as_ref()?;
        let Loaded::Ready(p) = &self.loaded else {
            return None;
        };
        let text = |f: &Entity<TextField>| f.read(cx).text(cx).trim().to_string();
        Some(Metadata {
            display_name: text(&form.name),
            description: text(&form.description),
            editor: if form.editor_value == DEFAULT_EDITOR {
                String::new()
            } else {
                form.editor_value.clone()
            },
            color: text(&form.color).to_lowercase(),
            icon: p.icon.clone(),
        })
    }

    fn saved(&self) -> Option<Metadata> {
        let Loaded::Ready(p) = &self.loaded else {
            return None;
        };
        Some(Metadata {
            display_name: p.display_name.clone(),
            description: p.description.clone(),
            editor: p.editor.clone(),
            color: p.color.clone(),
            icon: p.icon.clone(),
        })
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = self.draft(cx) else {
            return;
        };
        if let Some(form) = &mut self.form {
            form.saving = true;
        }
        let (actions, id) = (self.actions.clone(), self.id.clone());
        let task = cx.background_spawn(async move { actions.update(&id, &draft) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(form) = &mut this.form {
                    form.saving = false;
                }
                match result {
                    Ok(()) => {
                        Toasts::success(msg!("views-project-settings-saved"), ToastOptions::default(), cx);
                    }
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Puts the saved values back in the form.
    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(saved), Some(form)) = (self.saved(), self.form.as_mut()) else {
            return;
        };
        for (field, value) in [
            (&form.name, &saved.display_name),
            (&form.description, &saved.description),
            (&form.color, &saved.color),
        ] {
            field.update(cx, |f, cx| f.set_text(value, window, cx));
        }
        form.editor_value = if saved.editor.is_empty() {
            DEFAULT_EDITOR.to_string()
        } else {
            saved.editor
        };
        let value = SharedString::from(form.editor_value.clone());
        form.editor.update(cx, |s, cx| s.set_value(Some(value), cx));
        cx.notify();
    }
}

fn present(p: &Project) -> bool {
    !matches!(p.status, Status::Missing | Status::VolumeUnavailable)
}

fn card(title: &Msg, body: impl IntoElement, theme: &Theme, cx: &App) -> AnyElement {
    let name = t(title, cx);
    div()
        .id(gpui::ElementId::Name(format!("card-{}", title.key()).into()))
        .accessible(gpui::Role::Group, name.clone())
        .flex()
        .flex_col()
        .gap(px(8.0))
        .p(px(16.0))
        .rounded(px(radius::LG))
        .border_1()
        .border_color(theme.palette.border)
        .bg(theme.palette.bg_subtle)
        .child(
            div()
                .id("title")
                .accessible(gpui::Role::Heading, name.clone())
                .aria_level(2)
                .text_size(text_px(text::SM.size))
                .font_weight(FontWeight::SEMIBOLD)
                .child(name),
        )
        .child(body)
        .into_any_element()
}

fn faint(message: &Msg, theme: &Theme, cx: &App) -> AnyElement {
    let text = t(message, cx);
    div()
        .id(gpui::ElementId::Name(format!("faint-{text}").into()))
        .accessible(gpui::Role::Label, text.clone())
        .aria_value(text.clone())
        .text_size(text_px(text::XS.size))
        .text_color(theme.palette.text_faint)
        .child(text)
        .into_any_element()
}

impl ProjectView {
    #[allow(clippy::too_many_lines, reason = "the two lines of the header")]
    fn header(p: &Rc<Project>, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let present = present(p);
        let branch = p.git.as_ref().map(|g| g.branch.clone()).filter(|b| !b.is_empty());
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .px(px(16.0))
            .pt(px(12.0))
            .pb(px(4.0))
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap(px(8.0))
                    .map(|d| {
                        if p.language.is_empty() {
                            d.child(
                                Icon::new(IconName::FolderGit2)
                                    .size(IconSize::Md)
                                    .color(theme.palette.text_muted),
                            )
                        } else {
                            d.child(TechIcon::new(p.language.clone()).size(IconSize::Md).labelled())
                        }
                    })
                    .child(
                        div()
                            .id("project-title")
                            .accessible(gpui::Role::Heading, p.title().to_string())
                            .aria_level(1)
                            .truncate()
                            .text_size(text_px(text::LG.size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(p.title().to_string()),
                    )
                    .child(Self::favorite(p, theme, cx))
                    .when(p.status != Status::Active, |d| {
                        d.child(
                            Badge::new(Msg::dynamic(
                                nexora_i18n::msg_prefix!("projects-status-"),
                                p.status.as_str(),
                            ))
                            .tone(Tone::Warning),
                        )
                    })
                    .child(div().flex_1())
                    .when(present, |d| {
                        d.child(
                            Button::new("project-editor", msg!("projects-open-editor"))
                                .size(ButtonSize::Xs)
                                .variant(ButtonVariant::Primary)
                                .icon(IconName::FileCode2)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    actions::open_in(this, vec![this.id.clone()], OpenTarget::Editor, cx);
                                })),
                        )
                        .child(
                            IconButton::new(
                                "project-explorer",
                                IconName::FolderOpen,
                                msg!("projects-open-explorer"),
                            )
                            .size(ButtonSize::Xs)
                            .on_click(cx.listener(|this, _, _, cx| {
                                actions::open_in(this, vec![this.id.clone()], OpenTarget::Explorer, cx);
                            })),
                        )
                    })
                    .child(
                        IconButton::new(
                            "project-more",
                            IconName::MoreHorizontal,
                            msg!("projects-actions", name = p.title().to_string()),
                        )
                        // The menu opens where the tooltip would show: its name stays for screen readers.
                        .no_tooltip()
                        .size(ButtonSize::Xs)
                        .on_click(cx.listener(
                            |this, e: &gpui::ClickEvent, window, cx| {
                                let Loaded::Ready(p) = &this.loaded else {
                                    return;
                                };
                                let tags: Vec<(String, String)> = this
                                    .tags
                                    .iter()
                                    .map(|t| (t.tag.id.clone(), t.tag.name.clone()))
                                    .collect();
                                let mut entries = project_entries(
                                    std::slice::from_ref(p),
                                    &tags,
                                    &this.projects().repositories_folder(),
                                );
                                if this.shell.upgrade().is_some_and(|s| s.read(cx).is_apart()) {
                                    entries.retain(
                                        |e| !matches!(e, MenuEntry::Item(i) if i.id.as_ref() == "window"),
                                    );
                                }
                                let position = e.position();
                                this.menu.update(cx, |m, cx| {
                                    m.set_entries(entries, cx);
                                    m.open_at(position, window, cx);
                                });
                            },
                        )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_muted)
                    .child(
                        div()
                            .truncate()
                            .font(nexora_ui::fonts::mono())
                            .child(p.path.clone()),
                    )
                    .child({
                        let path = p.path.clone();
                        IconButton::new(
                            "project-copy-path",
                            IconName::Copy,
                            msg!("views-project-copyPath"),
                        )
                        .size(ButtonSize::Xs)
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(path.clone()));
                            Toasts::success(msg!("views-project-pathCopied"), ToastOptions::default(), cx);
                        })
                    })
                    .child({
                        let link = uuid::Uuid::parse_str(&p.id)
                            .ok()
                            .map(|id| crate::links::of(Route::Project(id, ProjectTab::Overview)));
                        IconButton::new(
                            "project-copy-link",
                            IconName::Link,
                            msg!("views-project-copyLink"),
                        )
                        .size(ButtonSize::Xs)
                        .on_click(move |_, _, cx| {
                            let Some(link) = link.clone() else {
                                return;
                            };
                            cx.write_to_clipboard(ClipboardItem::new_string(link));
                            Toasts::success(msg!("views-project-linkCopied"), ToastOptions::default(), cx);
                        })
                    })
                    .when_some(branch, |d, branch| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(Icon::new(IconName::GitBranch).size(IconSize::Xs))
                                .child(branch),
                        )
                    })
                    .when_some(p.remote.as_ref().filter(|r| r.is_github()), |d, r| {
                        d.child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .gap(px(4.0))
                                .child(Icon::new(IconName::GitPullRequest).size(IconSize::Xs))
                                .child(format!("{}/{}", r.owner, r.repo)),
                        )
                    }),
            )
    }

    fn favorite(p: &Rc<Project>, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let label = if p.favorite {
            msg!("projects-favorite-remove", name = p.title().to_string())
        } else {
            msg!("projects-favorite-add", name = p.title().to_string())
        };
        let target = p.clone();
        div()
            .text_color(if p.favorite {
                theme.palette.warning
            } else {
                theme.palette.text_faint
            })
            .child(
                IconButton::new("project-favorite", IconName::Star, label)
                    .size(ButtonSize::Xs)
                    .pressed(p.favorite)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        actions::set_favorites(this, std::slice::from_ref(&target), !target.favorite, cx);
                    })),
            )
    }

    /// The tabs.
    fn tabs(&self, cx: &mut Context<Self>) -> Tabs {
        let current = self.tab;
        let items = ProjectTab::ALL
            .into_iter()
            .filter(|tab| *tab == current || crate::extensions::has_tab(*tab, cx))
            .map(|tab| TabItem::new(tab.id(), tab.label()))
            .collect();
        let this = cx.entity().downgrade();
        Tabs::new(
            "project-tabs",
            msg!("views-project-sections"),
            items,
            current.id(),
        )
        .on_select(move |value, window, cx| {
            let Some(tab) = ProjectTab::from_id(value) else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if tab != this.tab {
                    this.go(tab, window, cx);
                }
            });
        })
    }

    #[allow(clippy::too_many_lines, reason = "the cards of the overview")]
    fn overview(&self, p: &Project, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let about = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .text_size(text_px(text::SM.size))
            .map(|d| {
                if p.description.is_empty() {
                    d.child(faint(&msg!("views-project-noDescription"), theme, cx))
                } else {
                    d.child(p.description.clone())
                }
            });
        let technologies = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .when(!p.language.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(text_px(text::SM.size))
                        .child(TechIcon::new(p.language.clone()).size(IconSize::Sm))
                        .child(t(
                            &msg!("views-project-language", language = tech_name(&p.language)),
                            cx,
                        )),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(4.0))
                    .children(
                        // The language is named just above.
                        p.technologies
                            .iter()
                            .filter(|tech| **tech != p.language)
                            .map(|tech| Badge::new(Text::data(tech_name(tech)))),
                    )
                    .when(p.technologies.is_empty(), |d| {
                        d.child(faint(&msg!("views-project-noTechnology"), theme, cx))
                    }),
            )
            .when(!p.workspace.modules.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_muted)
                        .id("project-modules")
                        .tooltip(nexora_widgets::tooltip::tooltip(
                            Text::data(p.workspace.modules.join(", ")),
                            None,
                        ))
                        .child(t(
                            &msg!(
                                "projects-workspace",
                                kind = tech_name(&p.workspace.kind),
                                count = p.workspace.modules.len()
                            ),
                            cx,
                        )),
                )
            });
        let git = match &p.git {
            Some(g) => div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(text_px(text::SM.size))
                        .child(
                            div()
                                .font(nexora_ui::fonts::mono())
                                .child(if g.branch.is_empty() {
                                    t(&msg!("projects-git-detached"), cx)
                                } else {
                                    g.branch.clone().into()
                                }),
                        )
                        .child(cells::git_cell(p, cx)),
                )
                .when(g.has_ahead_behind, |d| {
                    d.child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_muted)
                            .child(t(&msg!("views-project-ahead", count = g.ahead), cx))
                            .child(t(&msg!("views-project-behind", count = g.behind), cx)),
                    )
                })
                .into_any_element(),
            None => faint(&msg!("views-project-notGit"), theme, cx),
        };
        let github = match p.remote.as_ref().filter(|r| r.is_github()) {
            Some(r) => {
                let url = nexora_core::github_host::current().page(&format!("{}/{}", r.owner, r.repo));
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(text_px(text::SM.size))
                            .child(format!("{}/{}", r.owner, r.repo)),
                    )
                    .when(r.clones > 1, |d| {
                        d.child(faint(&msg!("projects-clones", count = r.clones), theme, cx))
                    })
                    .child(
                        Button::new("project-github", msg!("views-project-openOnGitHub"))
                            .size(ButtonSize::Xs)
                            .icon(IconName::ExternalLink)
                            .on_click(move |_, _, cx| crate::views::github::external::open(&url, cx)),
                    )
                    .into_any_element()
            }
            None => faint(&msg!("projects-notOnGitHub"), theme, cx),
        };
        let format = Format::of(cx);
        let now = nexora_widgets::data::now_millis();
        let activity = if self.activity.is_empty() {
            faint(&msg!("views-project-noActivity"), theme, cx)
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .text_size(text_px(text::SM.size))
                .children(self.activity.iter().map(|a| {
                    let param = |k: &str| a.params.get(k).cloned().unwrap_or_default();
                    let label = match a.kind.as_str() {
                        "opened" => msg!(
                            "views-project-activityKinds-opened",
                            target = param("target"),
                            editor = param("editor")
                        ),
                        "commit" => msg!("views-project-activityKinds-commit", subject = param("subject")),
                        _ => msg!("views-project-activityKinds-terminal"),
                    };
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().child(t(&label, cx)))
                        .child(
                            div()
                                .text_size(text_px(text::XS.size))
                                .text_color(theme.palette.text_faint)
                                .child(format.relative(a.occurred_at, now)),
                        )
                }))
                .into_any_element()
        };
        // What is read on the left, the facts in a narrow column.
        let column = || div().flex().flex_col().gap(px(12.0)).min_w_0();
        div()
            .flex()
            .items_start()
            .gap(px(12.0))
            .p(px(16.0))
            .child(
                column()
                    .flex_1()
                    .child(card(&msg!("views-project-about"), about, theme, cx))
                    .child(card(
                        &msg!("views-project-commands"),
                        self.launch_buttons(theme, cx),
                        theme,
                        cx,
                    ))
                    .child(card(&msg!("views-project-activity"), activity, theme, cx)),
            )
            .child(
                column()
                    .flex_none()
                    .w(px(320.0))
                    .child(card(&msg!("views-project-git"), git, theme, cx))
                    .when(self.extensions.enabled(ids::GITHUB), |d| {
                        d.child(card(&msg!("views-project-github"), github, theme, cx))
                    })
                    .child(card(&msg!("views-project-technologies"), technologies, theme, cx))
                    .when_some(self.environment.clone(), |d, env| {
                        d.child(card(&msg!("views-environments-expected"), env, theme, cx))
                    }),
            )
    }

    /// The saved commands with a launch button, and how to add them. A
    /// command runs in the Terminals tab of the project.
    fn launch_buttons(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let buttons = self.launchers.iter().enumerate().map(|(i, (command, name))| {
            let command = command.clone();
            Button::new(("project-launcher", i), Text::data(name.clone()))
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Secondary)
                .icon(IconName::Play)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let (shell, command) = (this.shell.clone(), command.clone());
                    let Ok(project) = uuid::Uuid::parse_str(&this.id) else {
                        return;
                    };
                    // After this update: the navigation may reuse this view.
                    window.defer(cx, move |window, cx| {
                        let _ = shell.update(cx, |s, cx| s.run_saved_command(project, command, window, cx));
                    });
                }))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .when(!self.launchers.is_empty(), |d| {
                d.child(div().flex().flex_wrap().gap(px(6.0)).children(buttons))
            })
            .child(faint(&msg!("views-project-commandsHint"), theme, cx))
            .into_any_element()
    }

    #[allow(clippy::too_many_lines, reason = "the sections of the Settings tab")]
    fn settings(&self, p: &Rc<Project>, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(form) = &self.form else {
            return div().into_any_element();
        };
        let dirty = self.draft(cx) != self.saved();
        let section = |title: Msg, cx: &App| {
            div()
                .text_size(text_px(text::SM.size))
                .font_weight(FontWeight::SEMIBOLD)
                .child(t(&title, cx))
        };
        let status_value = match p.status {
            Status::Archived => "archived",
            Status::Hidden => "hidden",
            _ => "active",
        };
        let target = p.clone();
        let tags = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .children(p.tags.iter().map(|tag| {
                let (id, project) = (tag.id.clone(), target.clone());
                let this = cx.entity().downgrade();
                Tag::new(
                    SharedString::from(format!("tag-{}", tag.id)),
                    Text::data(tag.name.clone()),
                )
                .color(nexora_ui::theme::Rgb::parse(&tag.color))
                .on_remove(move |_, _, cx| {
                    let (id, project) = (id.clone(), project.clone());
                    let _ = this.update(cx, |v, cx| {
                        actions::set_tag(v, std::slice::from_ref(&project), id, false, cx);
                    });
                })
            }))
            .child(
                div()
                    .child(
                        Button::new("project-add-tag", msg!("views-project-settings-addTag"))
                            .size(ButtonSize::Xs)
                            .variant(ButtonVariant::Ghost)
                            .icon(IconName::Plus)
                            .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                                let Loaded::Ready(p) = &this.loaded else {
                                    return;
                                };
                                let mut entries: Vec<MenuEntry> = this
                                    .tags
                                    .iter()
                                    .filter(|t| !p.tags.iter().any(|x| x.id == t.tag.id))
                                    .map(|t| {
                                        MenuEntry::Item(
                                            MenuItem::new(
                                                format!("tag:{}", t.tag.id),
                                                Text::data(t.tag.name.clone()),
                                            )
                                            .icon(IconName::Tag),
                                        )
                                    })
                                    .collect();
                                entries.push(MenuEntry::Item(
                                    MenuItem::new("new", msg!("projects-tags-new")).icon(IconName::Plus),
                                ));
                                let keyboard = e.is_keyboard();
                                this.tag_menu.update(cx, |m, cx| {
                                    m.set_entries(entries, cx);
                                    m.open_below(keyboard, window, cx);
                                });
                            })),
                    )
                    .child(self.tag_menu.clone()),
            );
        let this = cx.entity().downgrade();
        let status = if present(p) {
            SegmentedControl::new(
                "project-status",
                msg!("views-project-settings-status"),
                vec![
                    Choice::new("active", msg!("projects-status-active")),
                    Choice::new("archived", msg!("projects-status-archived")),
                    Choice::new("hidden", msg!("projects-status-hidden")),
                ],
                status_value,
            )
            .on_change(move |value, _, cx| {
                let status = match value.as_ref() {
                    "archived" => UserStatus::Archived,
                    "hidden" => UserStatus::Hidden,
                    _ => UserStatus::Active,
                };
                let _ = this.update(cx, |v, cx| {
                    if let Loaded::Ready(p) = &v.loaded {
                        let p = p.clone();
                        actions::set_status(v, std::slice::from_ref(&p), status, cx);
                    }
                });
            })
            .into_any_element()
        } else {
            Badge::new(Msg::dynamic(
                nexora_i18n::msg_prefix!("projects-status-"),
                p.status.as_str(),
            ))
            .tone(Tone::Warning)
            .into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .p(px(16.0))
            .max_w(px(640.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        nexora_widgets::field::Field::new(
                            msg!("views-project-settings-name"),
                            form.name.clone(),
                        )
                        .description(msg!(
                            "views-project-settings-nameDescription",
                            folder = p.name.clone()
                        )),
                    )
                    .child(nexora_widgets::field::Field::new(
                        msg!("views-project-settings-description"),
                        form.description.clone(),
                    ))
                    .child(
                        div()
                            .flex()
                            .gap(px(16.0))
                            .child(div().w(px(240.0)).child(nexora_widgets::field::Field::new(
                                msg!("views-project-settings-editor"),
                                form.editor.clone(),
                            )))
                            .child(div().w(px(144.0)).child(nexora_widgets::field::Field::new(
                                msg!("views-project-settings-color"),
                                form.color.clone(),
                            ))),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(
                                Button::new("project-save", msg!("views-project-settings-save"))
                                    .variant(ButtonVariant::Primary)
                                    .disabled(!dirty)
                                    .loading(form.saving)
                                    .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                            )
                            .child(
                                Button::new("project-reset", msg!("views-project-settings-reset"))
                                    .variant(ButtonVariant::Ghost)
                                    .disabled(!dirty)
                                    .on_click(cx.listener(|this, _, window, cx| this.reset(window, cx))),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(section(msg!("views-project-settings-tags"), cx))
                    .child(tags),
            )
            .when_some(self.environment.clone(), |d, env| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(section(msg!("views-environments-variables"), cx))
                        .child(env),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(section(msg!("views-project-settings-status"), cx))
                    .child(faint(
                        &msg!("views-project-settings-statusDescription"),
                        theme,
                        cx,
                    ))
                    .child(status),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(8.0))
                    .pt(px(16.0))
                    .border_t_1()
                    .border_color(theme.palette.border)
                    .child(section(msg!("views-project-settings-removeTitle"), cx))
                    .child(faint(&msg!("projects-remove-files"), theme, cx))
                    .child(
                        Button::new("project-remove", msg!("projects-remove-action", count = 1)).on_click(
                            cx.listener(|this, _, window, cx| {
                                if let Loaded::Ready(p) = &this.loaded {
                                    let p = p.clone();
                                    actions::ask_remove(this, std::slice::from_ref(&p), window, cx);
                                }
                            }),
                        ),
                    ),
            )
            .into_any_element()
    }

    /// The tab of an extension that is off.
    fn turned_off(&self, cx: &App) -> Option<AnyElement> {
        let extensions = &self.extensions;
        let extension = extensions.missing(Route::Project(uuid::Uuid::nil(), self.tab))?;
        Some(
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(crate::views::module::turned_off(&extension, extensions, cx))
                .into_any_element(),
        )
    }

    fn coming_soon(&self, cx: &App) -> impl IntoElement {
        let module = self.tab.id();
        let name = Msg::dynamic(nexora_i18n::msg_prefix!("views-project-tabs-"), module);
        let state = EmptyState::new(
            IconName::Construction,
            msg!("views-project-soonTitle", module = t(&name, cx).to_string()),
        );
        let state = match self.tab {
            ProjectTab::Git => state.description(msg!("views-project-soon-git")),
            _ => state,
        };
        div().flex().flex_1().items_center().justify_center().child(state)
    }
}

/// In place of a project that is no longer there.
fn not_found() -> AnyElement {
    let missing = EmptyState::new(IconName::FolderGit2, msg!("views-project-notFound"));
    div()
        .flex()
        .size_full()
        .items_center()
        .justify_center()
        .child(missing)
        .into_any_element()
}

impl Render for ProjectView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let project = match &self.loaded {
            Loaded::Loading => {
                return div()
                    .flex()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .child(Spinner::new())
                    .into_any_element();
            }
            Loaded::Failed(e) if e.code() == ErrorCode::NotFound => return not_found(),
            Loaded::Failed(e) => {
                return ErrorState::new("project-error", e)
                    .on_retry(cx.listener(|this, _, _, cx| this.load(cx)))
                    .into_any_element();
            }
            Loaded::Ready(p) => p.clone(),
        };
        self.ensure_dependencies(&project, window, cx);
        if self.tab == ProjectTab::Settings {
            self.ensure_form(&project, window, cx);
        }
        let body = match self.tab {
            ProjectTab::Overview => self.overview(&project, &theme, cx).into_any_element(),
            ProjectTab::Settings => self.settings(&project, &theme, cx).into_any_element(),
            ProjectTab::Git if present(&project) => match &self.git {
                Some(git) => git.clone().into_any_element(),
                None => self.coming_soon(cx).into_any_element(),
            },
            ProjectTab::Terminals if present(&project) => match &self.terminals {
                Some(area) => {
                    let dir = std::path::PathBuf::from(&project.path);
                    area.update(cx, |a, cx| a.set_project_dir(dir, cx));
                    area.clone().into_any_element()
                }
                None => self.coming_soon(cx).into_any_element(),
            },
            ProjectTab::Tasks => match &self.tasks {
                Some(tasks) => tasks.clone().into_any_element(),
                None => self
                    .turned_off(cx)
                    .unwrap_or_else(|| self.coming_soon(cx).into_any_element()),
            },
            ProjectTab::Files if present(&project) => match &self.files {
                Some(files) => files.clone().into_any_element(),
                None => self.coming_soon(cx).into_any_element(),
            },
            ProjectTab::Dependencies if present(&project) => match &self.dependencies {
                Some(view) => view.clone().into_any_element(),
                None => self.coming_soon(cx).into_any_element(),
            },
            ProjectTab::Requests => match &self.requests {
                Some(view) => view.clone().into_any_element(),
                None => self.coming_soon(cx).into_any_element(),
            },
            ProjectTab::Notes => match &self.notes {
                Some(notes) => notes.clone().into_any_element(),
                None => self
                    .turned_off(cx)
                    .unwrap_or_else(|| self.coming_soon(cx).into_any_element()),
            },
            _ => self.coming_soon(cx).into_any_element(),
        };
        let full = self.fills(&project);
        div()
            .id("project-view")
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(Self::header(&project, &theme, cx))
            .child(self.tabs(cx))
            .child(
                div()
                    .id("project-body")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(body)
                    .map(|d| {
                        if full {
                            d.into_any_element()
                        } else {
                            d.overflow_y_scroll().scrollbar().into_any_element()
                        }
                    }),
            )
            .child(self.menu.clone())
            .when_some(self.confirm.clone(), ParentElement::child)
            .when_some(self.naming.clone(), ParentElement::child)
            .into_any_element()
    }
}
