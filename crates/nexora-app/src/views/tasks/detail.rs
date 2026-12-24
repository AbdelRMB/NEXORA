//! The panel of a task: everything about it, changed in place. Texts are
//! saved when their field loses the focus, and when the panel closes.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_i18n::{Msg, Text, msg};
use nexora_projects::TagInfo;
use nexora_tasks::{Change, Day, Event, EventKind, Link, LinkKind, NewTask, Priority, Status, Task};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Submitted;
use nexora_ui::theme::{Rgb, Theme, radius, text};
use nexora_widgets::data::{RelativeTime, now_millis};
use nexora_widgets::date::{DateChanged, DatePicker};
use nexora_widgets::feedback::Tag;
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::markdown::Markdown;
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use super::link_picker::{self, LinkPicked, LinkPicker};
use super::look;
use crate::startup::Services;
use crate::tasks::{Catalogue, Tasks, today};
use crate::views::projects::name_dialog::{NameDialog, NameSpec, Named};

/// Longest tag name typed here.
const MAX_TAG_NAME: usize = 40;
/// Events shown before the whole history is asked for.
const EVENTS_SHOWN: usize = 5;

/// What the panel asks the view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DetailEvent {
    /// Close it.
    Close,
    /// Show another task (a subtask, or the task of a subtask).
    Open(String),
    /// Delete the task.
    Delete(String),
}

/// The panel.
pub(crate) struct TaskDetail {
    services: Arc<Services>,
    tasks: Tasks,
    task: Rc<Task>,
    subtasks: Vec<Task>,
    parent: Option<(String, String)>,
    projects: Rc<Vec<(String, String)>>,
    all_tags: Vec<TagInfo>,
    title: Entity<TextField>,
    description: Entity<TextField>,
    preview: Entity<Markdown>,
    editing: bool,
    status: Entity<Select>,
    priority: Entity<Select>,
    project: Entity<Select>,
    start: Entity<DatePicker>,
    due: Entity<DatePicker>,
    repeat: Entity<Select>,
    until: Entity<DatePicker>,
    new_subtask: Entity<TextField>,
    tag_menu: Entity<Menu>,
    naming: Option<(Entity<NameDialog>, Subscription)>,
    links: Vec<Link>,
    /// The notes that name the task in their text.
    mentions: Vec<nexora_notes::Backlink>,
    linking: Option<(Entity<LinkPicker>, Subscription)>,
    events: Vec<Event>,
    all_events: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for TaskDetail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TaskDetail")
            .field("task", &self.task.id)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<DetailEvent> for TaskDetail {}

fn project_options(projects: &[(String, String)]) -> Vec<SelectOption> {
    let none = SelectOption::new("", msg!("tasks-noProject"));
    std::iter::once(none)
        .chain(
            projects
                .iter()
                .map(|(id, title)| SelectOption::new(id.clone(), Text::data(title.clone()))),
        )
        .collect()
}

fn repeat_options(task: &Task) -> Vec<SelectOption> {
    let mut options: Vec<SelectOption> = look::REPEATS
        .into_iter()
        .map(|code| SelectOption::new(code, look::repeat_label(code)))
        .collect();
    if look::repeat_code(task.recurrence.as_ref()) == "custom" {
        options.push(SelectOption::new("custom", look::repeat_label("custom")));
    }
    options
}

fn preview_of(text: &str, cx: &mut Context<TaskDetail>) -> Entity<Markdown> {
    cx.new(|cx| Markdown::new(text, cx).on_link(|url, _, cx| crate::views::github::external::open(url, cx)))
}

impl TaskDetail {
    /// The panel of `task`.
    #[allow(clippy::too_many_lines, reason = "builds every field of the panel")]
    pub(crate) fn new(
        services: Arc<Services>,
        task: Rc<Task>,
        catalogue: &Catalogue,
        projects: Rc<Vec<(String, String)>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let tasks = services.tasks.clone();
        let title = cx.new(|cx| TextField::growing(msg!("tasks-title"), Text::data(""), 6, window, cx));
        title.update(cx, |f, cx| f.load_text(&task.title, window, cx));
        let description = cx.new(|cx| {
            TextField::multiline(
                msg!("tasks-description"),
                msg!("tasks-descriptionHint"),
                5,
                window,
                cx,
            )
        });
        description.update(cx, |f, cx| f.load_text(&task.description, window, cx));
        let select = |id: &'static str, name: Msg, options, value: &str, cx: &mut Context<Self>| {
            let value = SharedString::from(value.to_string());
            cx.new(|cx| Select::new(id, name, options, Some(value), cx))
        };
        let status = select(
            "task-status",
            msg!("tasks-columns-status"),
            look::status_options(),
            task.status.as_str(),
            cx,
        );
        let priority = select(
            "task-priority",
            msg!("tasks-columns-priority"),
            look::priority_options(),
            task.priority.as_str(),
            cx,
        );
        let project = cx.new(|cx| {
            Select::new(
                "task-project",
                msg!("tasks-columns-project"),
                project_options(&projects),
                Some(task.project_id.clone().unwrap_or_default().into()),
                cx,
            )
            .searchable()
        });
        let repeat = select(
            "task-repeat",
            msg!("tasks-repeat"),
            repeat_options(&task),
            look::repeat_code(task.recurrence.as_ref()),
            cx,
        );
        let date = |id: &'static str, name: Msg, day: Option<Day>, cx: &mut Context<Self>| {
            cx.new(|cx| DatePicker::new(id, name, day.map(|d| d.0), cx))
        };
        let start = date("task-start", msg!("tasks-start"), task.start, cx);
        let due = date("task-due", msg!("tasks-columns-due"), task.due, cx);
        let until = date(
            "task-until",
            msg!("tasks-repeatUntil"),
            task.recurrence.and_then(|r| r.until),
            cx,
        );
        let new_subtask =
            cx.new(|cx| TextField::new(msg!("tasks-newSubtask"), msg!("tasks-newSubtask"), window, cx));
        let tag_menu = cx.new(|cx| Menu::new(msg!("tasks-addTag"), Vec::new(), cx));
        let day = |d: &DateChanged| d.0.map(Day);
        let subscriptions = vec![
            cx.subscribe(&status, |this: &mut Self, _, e: &SelectChanged, cx| {
                if let Some(status) = Status::parse(&e.0) {
                    this.change(Change::Status(status), cx);
                }
            }),
            cx.subscribe(&priority, |this: &mut Self, _, e: &SelectChanged, cx| {
                if let Some(priority) = Priority::parse(&e.0) {
                    this.change(Change::Priority(priority), cx);
                }
            }),
            cx.subscribe(&project, |this: &mut Self, _, e: &SelectChanged, cx| {
                let project = (!e.0.is_empty()).then(|| e.0.to_string());
                this.change(Change::Project(project), cx);
            }),
            cx.subscribe(&repeat, |this: &mut Self, _, e: &SelectChanged, cx| {
                if e.0 != "custom" {
                    let until = this.until.read(cx).value().map(Day);
                    this.change(Change::Recurrence(look::repeat_rule(&e.0, until)), cx);
                }
            }),
            cx.subscribe(&start, move |this: &mut Self, _, e: &DateChanged, cx| {
                this.change(Change::Start(day(e)), cx);
            }),
            cx.subscribe(&due, move |this: &mut Self, _, e: &DateChanged, cx| {
                this.change(Change::Due(day(e)), cx);
            }),
            cx.subscribe(&until, move |this: &mut Self, _, e: &DateChanged, cx| {
                if let Some(mut rule) = this.task.recurrence {
                    rule.until = day(e);
                    this.change(Change::Recurrence(Some(rule)), cx);
                }
            }),
            cx.subscribe(&title, |this: &mut Self, _, _: &Submitted, cx| {
                this.save_texts(cx);
            }),
            cx.subscribe(&description, |this: &mut Self, _, _: &Submitted, cx| {
                this.stop_editing(cx);
            }),
            cx.subscribe_in(
                &new_subtask,
                window,
                |this: &mut Self, _, _: &Submitted, window, cx| this.add_subtask(window, cx),
            ),
            cx.subscribe_in(&tag_menu, window, Self::on_tag_menu),
            cx.on_blur(&title.focus_handle(cx), window, |this, _, cx| this.save_texts(cx)),
            cx.on_blur(&description.focus_handle(cx), window, |this, _, cx| {
                this.stop_editing(cx);
            }),
            // Closed while typing: nothing is lost.
            cx.on_release(|this, cx| {
                let changes = this.typed(cx);
                if !changes.is_empty()
                    && let Err(e) = this.tasks.update(std::slice::from_ref(&this.task.id), &changes)
                {
                    tracing::warn!(error = %e, "last changes of the task not saved");
                }
            }),
        ];
        let preview = preview_of(&task.description, cx);
        let mut this = Self {
            services,
            tasks,
            editing: task.description.is_empty(),
            task,
            subtasks: Vec::new(),
            parent: None,
            projects,
            all_tags: Vec::new(),
            title,
            description,
            preview,
            status,
            priority,
            project,
            start,
            due,
            repeat,
            until,
            new_subtask,
            tag_menu,
            naming: None,
            links: Vec::new(),
            mentions: Vec::new(),
            linking: None,
            events: Vec::new(),
            all_events: false,
            _subscriptions: subscriptions,
        };
        this.relate(catalogue);
        this.read_around(cx);
        this
    }

    /// The task shown.
    pub(crate) fn id(&self) -> &str {
        &self.task.id
    }

    fn relate(&mut self, catalogue: &Catalogue) {
        self.subtasks = catalogue
            .tasks
            .iter()
            .filter(|t| t.parent_id.as_deref() == Some(&self.task.id))
            .cloned()
            .collect();
        self.parent = self.task.parent_id.as_ref().and_then(|id| {
            let parent = catalogue.tasks.iter().find(|t| t.id == *id)?;
            Some((parent.id.clone(), parent.title.clone()))
        });
        self.all_tags.clone_from(&catalogue.tags);
    }

    /// Shows the task as it is now; a text being typed is left alone.
    pub(crate) fn sync(
        &mut self,
        task: Rc<Task>,
        catalogue: &Catalogue,
        projects: Rc<Vec<(String, String)>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let old = std::mem::replace(&mut self.task, task);
        let task = self.task.clone();
        self.relate(catalogue);
        if old.title != task.title && self.title.read(cx).text(cx).trim() != task.title {
            self.title
                .update(cx, |f, cx| f.load_text(&task.title, window, cx));
        }
        if old.description != task.description {
            self.preview = preview_of(&task.description, cx);
            if self.description.read(cx).text(cx) != task.description {
                self.description
                    .update(cx, |f, cx| f.load_text(&task.description, window, cx));
            }
        }
        if projects != self.projects {
            let options = project_options(&projects);
            self.project.update(cx, |s, cx| s.set_options(options, cx));
            self.projects = projects;
        }
        let set = |select: &Entity<Select>, value: &str, cx: &mut Context<Self>| {
            let value = SharedString::from(value.to_string());
            select.update(cx, |s, cx| s.set_value(Some(value), cx));
        };
        set(&self.status, task.status.as_str(), cx);
        set(&self.priority, task.priority.as_str(), cx);
        set(&self.project, task.project_id.as_deref().unwrap_or_default(), cx);
        self.repeat
            .update(cx, |s, cx| s.set_options(repeat_options(&task), cx));
        set(&self.repeat, look::repeat_code(task.recurrence.as_ref()), cx);
        let until = task.recurrence.and_then(|r| r.until);
        for (picker, day) in [
            (&self.start, task.start),
            (&self.due, task.due),
            (&self.until, until),
        ] {
            picker.update(cx, |p, cx| p.set_value(day.map(|d| d.0), cx));
        }
        self.read_around(cx);
        cx.notify();
    }

    /// Reads the history, the links and the notes that name the task.
    fn read_around(&self, cx: &mut Context<Self>) {
        let (tasks, notes) = (self.tasks.clone(), self.services.notes.clone());
        let (id, title) = (self.task.id.clone(), self.task.title.clone());
        let task = cx.background_spawn(async move {
            Ok::<_, AppError>((tasks.events(&id)?, tasks.links(&id)?, notes.naming_task(&title)?))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok((events, links, mut mentions)) => {
                        mentions.retain(|m| links.iter().all(|l| l.reference != m.id));
                        this.events = events;
                        this.links = links;
                        this.mentions = mentions;
                    }
                    Err(e) => tracing::warn!(error = %e, "history and links of the task not read"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs a change in the background; the view is told by the event.
    fn run(work: impl FnOnce() -> Result<(), AppError> + Send + 'static, cx: &mut Context<Self>) {
        super::run(work, cx);
    }

    fn change(&mut self, change: Change, cx: &mut Context<Self>) {
        let (tasks, id) = (self.tasks.clone(), self.task.id.clone());
        Self::run(move || tasks.update(&[id], &[change]), cx);
    }

    /// The texts typed and not saved. An empty title is not one.
    fn typed(&self, cx: &App) -> Vec<Change> {
        let mut changes = Vec::new();
        let title = self.title.read(cx).text(cx).trim();
        if !title.is_empty() && title != self.task.title {
            changes.push(Change::Title(title.to_string()));
        }
        let description = self.description.read(cx).text(cx);
        if description != self.task.description {
            changes.push(Change::Description(description.to_string()));
        }
        changes
    }

    fn save_texts(&mut self, cx: &mut Context<Self>) {
        let changes = self.typed(cx);
        if !changes.is_empty() {
            let (tasks, id) = (self.tasks.clone(), self.task.id.clone());
            Self::run(move || tasks.update(&[id], &changes), cx);
        }
    }

    fn stop_editing(&mut self, cx: &mut Context<Self>) {
        self.save_texts(cx);
        let text = self.description.read(cx).text(cx).to_string();
        self.preview = preview_of(&text, cx);
        self.editing = text.trim().is_empty();
        cx.notify();
    }

    fn add_subtask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.new_subtask.read(cx).text(cx).trim().to_string();
        if title.is_empty() {
            return;
        }
        self.new_subtask.update(cx, |f, cx| f.set_text("", window, cx));
        let new = NewTask {
            title,
            parent_id: Some(self.task.id.clone()),
            ..NewTask::default()
        };
        let tasks = self.tasks.clone();
        Self::run(move || tasks.create(&new).map(drop), cx);
    }

    fn set_tags(&mut self, tags: Vec<String>, cx: &mut Context<Self>) {
        self.change(Change::Tags(tags), cx);
    }

    fn tag_ids(&self) -> Vec<String> {
        self.task.tags.iter().map(|t| t.id.clone()).collect()
    }

    fn open_tag_menu(&mut self, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let given = self.tag_ids();
        let mut entries: Vec<MenuEntry> = self
            .all_tags
            .iter()
            .filter(|t| !given.contains(&t.tag.id))
            .map(|t| {
                MenuItem::new(t.tag.id.clone(), Text::data(t.tag.name.clone()))
                    .icon(IconName::Tag)
                    .into()
            })
            .collect();
        if !entries.is_empty() {
            entries.push(MenuEntry::Separator);
        }
        entries.push(
            MenuItem::new("new", msg!("tasks-newTag"))
                .icon(IconName::Plus)
                .into(),
        );
        self.tag_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_below(keyboard, window, cx);
        });
    }

    fn on_tag_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if chosen.0 != "new" {
            let mut tags = self.tag_ids();
            tags.push(chosen.0.to_string());
            self.set_tags(tags, cx);
            return;
        }
        let spec = NameSpec {
            title: msg!("tasks-newTag"),
            description: None,
            label: msg!("tasks-tagName"),
            confirm: msg!("tasks-add"),
            max: MAX_TAG_NAME,
            note: None,
            option: None,
            check: None,
        };
        let dialog = cx.new(|cx| NameDialog::new(spec, window, cx));
        let done = cx.subscribe(&dialog, |this: &mut Self, _, named: &Named, cx| {
            this.naming = None;
            if let Some(name) = named.0.clone() {
                let (tasks, id, mut tags) = (this.tasks.clone(), this.task.id.clone(), this.tag_ids());
                Self::run(
                    move || {
                        let tag = tasks.create_tag(&name)?;
                        if !tags.contains(&tag) {
                            tags.push(tag);
                        }
                        tasks.update(&[id], &[Change::Tags(tags)])
                    },
                    cx,
                );
            }
            cx.notify();
        });
        self.naming = Some((dialog, done));
        cx.notify();
    }

    fn head(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let done = self.task.is_done();
        let toggle = if done { Status::Todo } else { Status::Done };
        let parent = self.parent.clone().map(|(id, title)| {
            Button::new("task-parent", Text::data(title))
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .icon(IconName::ArrowLeft)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(DetailEvent::Open(id.clone()))))
        });
        let id = self.task.id.clone();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .px(px(12.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(
                Button::new(
                    "task-done",
                    if done {
                        msg!("tasks-reopen")
                    } else {
                        msg!("tasks-finish")
                    },
                )
                .size(ButtonSize::Sm)
                .icon(if done {
                    IconName::RotateCcw
                } else {
                    IconName::CircleCheck
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.save_texts(cx);
                    this.change(Change::Status(toggle), cx);
                })),
            )
            .child(div().flex_1().min_w_0().overflow_hidden().children(parent))
            .child(
                IconButton::new("task-delete", IconName::Trash2, msg!("tasks-delete"))
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(DetailEvent::Delete(id.clone())))),
            )
            .child(
                IconButton::new("task-close", IconName::X, msg!("tasks-closeDetail"))
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(DetailEvent::Close))),
            )
    }

    fn fields(&self) -> impl IntoElement + use<> {
        let two = |a: AnyElement, b: AnyElement| {
            div()
                .flex()
                .gap(px(12.0))
                .child(div().flex_1().min_w_0().child(a))
                .child(div().flex_1().min_w_0().child(b))
        };
        let subtask = self.task.parent_id.is_some();
        let repeats = self.task.recurrence.is_some();
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(two(
                Field::new(msg!("tasks-columns-status"), self.status.clone()).into_any_element(),
                Field::new(msg!("tasks-columns-priority"), self.priority.clone()).into_any_element(),
            ))
            .child(two(
                Field::new(msg!("tasks-start"), self.start.clone()).into_any_element(),
                Field::new(msg!("tasks-columns-due"), self.due.clone()).into_any_element(),
            ))
            // A subtask follows its task: same project, no recurrence.
            .when(!subtask, |d| {
                d.child(two(
                    Field::new(msg!("tasks-repeat"), self.repeat.clone()).into_any_element(),
                    if repeats {
                        Field::new(msg!("tasks-repeatUntil"), self.until.clone()).into_any_element()
                    } else {
                        div().into_any_element()
                    },
                ))
                .child(Field::new(msg!("tasks-columns-project"), self.project.clone()))
            })
    }

    fn tags(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let chips: Vec<_> = self
            .task
            .tags
            .iter()
            .map(|tag| {
                let id = tag.id.clone();
                Tag::new(
                    SharedString::from(format!("task-tag-{id}")),
                    Text::data(tag.name.clone()),
                )
                .color(Rgb::parse(&tag.color))
                .on_remove(cx.listener(move |this, _, _, cx| {
                    let mut tags = this.tag_ids();
                    tags.retain(|t| *t != id);
                    this.set_tags(tags, cx);
                }))
            })
            .collect();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .children(chips)
            .child(
                div()
                    .child(
                        Button::new("task-add-tag", msg!("tasks-addTag"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .icon(IconName::Plus)
                            .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                                this.open_tag_menu(e.is_keyboard(), window, cx);
                            })),
                    )
                    .child(self.tag_menu.clone()),
            )
    }

    fn description(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let body = if self.editing {
            self.description.clone().into_any_element()
        } else {
            div()
                .id("task-description")
                .p(px(8.0))
                .rounded(px(radius::MD))
                .border_1()
                .border_color(theme.palette.border)
                .text_size(text_px(text::SM.size))
                .overflow_hidden()
                .child(self.preview.clone())
                .into_any_element()
        };
        let edit = (!self.editing).then(|| {
            Button::new("task-edit-description", msg!("tasks-edit"))
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .icon(IconName::Pencil)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.editing = true;
                    window.focus(&this.description.focus_handle(cx), cx);
                    cx.notify();
                }))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(heading(&msg!("tasks-description"), None, theme, cx).children(edit))
            .child(body)
    }

    fn subtasks(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows: Vec<_> = self
            .subtasks
            .iter()
            .map(|sub| {
                let (id, open) = (sub.id.clone(), sub.id.clone());
                let done = sub.is_done();
                let next = if done { Status::Todo } else { Status::Done };
                let (icon, color) = look::status(sub.status, theme);
                let label = if done {
                    msg!("tasks-reopenNamed", title = sub.title.clone())
                } else {
                    msg!("tasks-finishNamed", title = sub.title.clone())
                };
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div().child(
                            IconButton::new(SharedString::from(format!("sub-done-{id}")), icon, label)
                                .color(color)
                                .size(ButtonSize::Xs)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let (tasks, id) = (this.tasks.clone(), id.clone());
                                    Self::run(move || tasks.update(&[id], &[Change::Status(next)]), cx);
                                })),
                        ),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("sub-{open}")))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .cursor_pointer()
                            .text_size(text_px(text::SM.size))
                            .text_color(if done {
                                theme.palette.text_faint
                            } else {
                                theme.palette.text
                            })
                            .when(done, Styled::line_through)
                            .hover(|s| s.text_color(theme.accent_text()))
                            .on_click(
                                cx.listener(move |_, _, _, cx| cx.emit(DetailEvent::Open(open.clone()))),
                            )
                            .child(sub.title.clone()),
                    )
            })
            .collect();
        let (done, all) = self.task.subtasks;
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(heading(
                &msg!("tasks-subtasks"),
                (all > 0).then(|| format!("{done}/{all}")),
                theme,
                cx,
            ))
            .children(rows)
            .child(div().pt(px(2.0)).child(self.new_subtask.clone()))
    }

    fn open_link_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (services, project) = (self.services.clone(), self.task.project_id.clone());
        let linked = self.links.iter().map(|l| l.reference.clone()).collect();
        let dialog = cx.new(|cx| LinkPicker::new(services, project, linked, window, cx));
        let picked = cx.subscribe(&dialog, |this: &mut Self, _, e: &LinkPicked, cx| {
            this.linking = None;
            if let Some(link) = e.0.clone() {
                let (tasks, id) = (this.tasks.clone(), this.task.id.clone());
                Self::run(move || tasks.link(&id, &link), cx);
            }
            cx.notify();
        });
        self.linking = Some((dialog, picked));
        cx.notify();
    }

    fn link_row(link: &Link, removable: bool, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let id = format!("{}-{}", link.kind.as_str(), link.reference);
        let detail = match link.kind {
            LinkKind::Note => String::new(),
            LinkKind::Commit => link.reference.chars().take(7).collect(),
            LinkKind::Issue | LinkKind::Pull => {
                nexora_tasks::links::number_of(&link.reference).map_or_else(String::new, |n| format!("#{n}"))
            }
        };
        let (open, remove) = (link.clone(), (link.kind, link.reference.clone()));
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .min_h(px(24.0))
            .child(
                Icon::new(link_picker::icon(link.kind))
                    .size(IconSize::Sm)
                    .color(theme.palette.text_muted),
            )
            .child(
                div()
                    .id(SharedString::from(format!("task-link-{id}")))
                    .accessible(Role::Link, link.title.clone())
                    .tab_index(0)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .cursor_pointer()
                    .text_size(text_px(text::SM.size))
                    .hover(|s| s.text_color(theme.accent_text()))
                    .focus_visible(|s| s.text_color(theme.accent_text()))
                    .on_click(move |_, window, cx| crate::shell::open_link(&open, window, cx))
                    .child(link.title.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_faint)
                    .child(detail),
            )
            .when(removable, |d| {
                d.child(
                    IconButton::new(
                        SharedString::from(format!("task-unlink-{id}")),
                        IconName::X,
                        msg!("tasks-linkRemove", title = link.title.clone()),
                    )
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let (tasks, id) = (this.tasks.clone(), this.task.id.clone());
                        let (kind, reference) = remove.clone();
                        Self::run(move || tasks.unlink(&id, kind, &reference), cx);
                    })),
                )
            })
            .into_any_element()
    }

    fn links(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut rows: Vec<AnyElement> = self
            .links
            .iter()
            .map(|l| Self::link_row(l, true, theme, cx))
            .collect();
        // Removed in the note itself.
        rows.extend(self.mentions.iter().map(|m| {
            let link = Link {
                kind: LinkKind::Note,
                reference: m.id.clone(),
                title: m.title.clone(),
                project_id: None,
            };
            Self::link_row(&link, false, theme, cx)
        }));
        let add = Button::new("task-link-add", msg!("tasks-linkAdd"))
            .size(ButtonSize::Sm)
            .variant(ButtonVariant::Ghost)
            .icon(IconName::Plus)
            .on_click(cx.listener(|this, _, window, cx| this.open_link_picker(window, cx)));
        div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(heading(&msg!("tasks-links"), None, theme, cx).child(add))
            .children(rows)
    }

    fn event_line(&self, event: &Event, cx: &App) -> String {
        let project = |id: &str| {
            if id.is_empty() {
                return t(&msg!("tasks-noProject"), cx).to_string();
            }
            let found = self.projects.iter().find(|(p, _)| p == id);
            found.map_or_else(
                || t(&msg!("tasks-unknownProject"), cx).to_string(),
                |(_, title)| title.clone(),
            )
        };
        let status =
            |code: &str| Status::parse(code).map_or_default(|s| t(&look::status_label(s), cx).to_string());
        let priority = |code: &str| {
            Priority::parse(code).map_or_default(|p| t(&look::priority_label(p), cx).to_string())
        };
        let day = |iso: &str| {
            Day::parse_iso(iso).map_or_else(
                || t(&msg!("ui-date-none"), cx).to_string(),
                |d| look::day_label(d, today(), cx),
            )
        };
        let message = match event.kind {
            EventKind::Created => msg!("tasks-event-created"),
            EventKind::Status => msg!("tasks-event-status", new = status(&event.new)),
            EventKind::Priority => msg!("tasks-event-priority", new = priority(&event.new)),
            EventKind::Due => msg!("tasks-event-due", new = day(&event.new)),
            EventKind::Title => msg!("tasks-event-title", old = event.old.clone()),
            EventKind::Project => msg!("tasks-event-project", new = project(&event.new)),
        };
        t(&message, cx).to_string()
    }

    fn history(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let shown = if self.all_events {
            self.events.len()
        } else {
            EVENTS_SHOWN
        };
        let now = now_millis();
        let lines: Vec<_> = self
            .events
            .iter()
            .take(shown)
            .enumerate()
            .map(|(i, event)| {
                div()
                    .flex()
                    .gap(px(8.0))
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_muted)
                    .child(div().flex_1().min_w_0().child(self.event_line(event, cx)))
                    .child(
                        div()
                            .flex_none()
                            .text_color(theme.palette.text_faint)
                            .child(RelativeTime::new(("task-event", i), event.at).now(now)),
                    )
            })
            .collect();
        let more = (self.events.len() > shown).then(|| {
            Button::new("task-history-all", msg!("tasks-historyAll"))
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.all_events = true;
                    cx.notify();
                }))
        });
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(4.0))
            .child(heading(&msg!("tasks-history"), None, theme, cx))
            .child(div().w_full().flex().flex_col().gap(px(4.0)).children(lines))
            .children(more)
    }
}

/// The title of a part of the panel.
fn heading(label: &Msg, count: Option<String>, theme: &Theme, cx: &App) -> gpui::Div {
    div().flex().w_full().items_center().gap(px(6.0)).child(
        div()
            .flex()
            .flex_1()
            .gap(px(6.0))
            .text_size(text_px(text::SM.size))
            .font_weight(FontWeight::MEDIUM)
            .child(t(label, cx))
            .when_some(count, |d, count| {
                d.child(div().text_color(theme.palette.text_faint).child(count))
            }),
    )
}

/// Tells that something went wrong.
pub(crate) fn failed(error: &AppError, cx: &mut App) {
    Toasts::error(Msg::error(error), ToastOptions::default(), cx);
}

impl Render for TaskDetail {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let subtask = self.task.parent_id.is_some();
        let repeated = self.task.recurrence.is_some().then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_faint)
                .child(Icon::new(IconName::RotateCw).size(IconSize::Sm))
                .child(t(&msg!("tasks-repeatHelp"), cx))
        });
        div()
            .id("task-detail")
            .flex()
            .flex_col()
            .size_full()
            .child(self.head(&theme, cx))
            .child(
                div()
                    .id("task-detail-body")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(px(16.0))
                    .p(px(12.0))
                    .overflow_y_scroll()
                    .child(self.title.clone())
                    .child(self.fields())
                    .children(repeated)
                    .child(self.tags(cx))
                    .child(self.description(&theme, cx))
                    .when(!subtask, |d| d.child(self.subtasks(&theme, cx)))
                    .child(self.links(&theme, cx))
                    .child(self.history(&theme, cx))
                    .scrollbar(),
            )
            .children(self.naming.as_ref().map(|(dialog, _)| dialog.clone()))
            .children(self.linking.as_ref().map(|(dialog, _)| dialog.clone()))
    }
}
