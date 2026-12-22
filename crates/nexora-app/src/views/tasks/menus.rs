//! The menus of the tasks: ready-made and saved views, filters, actions of
//! a task, and the choices of a cell.

use gpui::{AppContext, Context, Entity, Pixels, Point, Window};
use nexora_i18n::{Msg, Text, msg};
use nexora_tasks::{Change, Due, Filter, Priority, Status};
use nexora_widgets::IconName;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};

use super::state::MAX_VIEW_NAME;
use super::{Pick, TasksView, look};
use crate::tasks::today;
use crate::views::projects::name_dialog::{NameDialog, NameSpec, Named};

fn item(id: impl Into<gpui::SharedString>, label: impl Into<Text>, checked: bool) -> MenuEntry {
    let item = MenuItem::new(id, label);
    MenuEntry::Item(if checked { item.icon(IconName::Check) } else { item })
}

fn toggle<T: PartialEq>(list: &mut Vec<T>, value: T) {
    if let Some(at) = list.iter().position(|v| *v == value) {
        list.remove(at);
    } else {
        list.push(value);
    }
}

fn due_label(due: Due) -> Msg {
    Msg::dynamic(nexora_i18n::msg_prefix!("tasks-due-"), due.as_str())
}

/// The days offered by the menu of a last day, counted from today.
const DAYS: [(&str, i64); 4] = [("today", 0), ("tomorrow", 1), ("inThreeDays", 3), ("nextWeek", 7)];

impl TasksView {
    pub(super) fn open_views_menu(&mut self, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let alone = self.state.filter.count() <= 1;
        let mut entries: Vec<MenuEntry> = [Due::Any, Due::Today, Due::Week, Due::Late]
            .into_iter()
            .map(|due| {
                let checked = self.state.filter.due == due
                    && alone
                    && (due != Due::Any || self.state.filter.count() == 0);
                item(format!("due:{}", due.as_str()), due_label(due), checked)
            })
            .collect();
        let views = &self.state.views;
        if !views.is_empty() {
            entries.push(MenuEntry::Separator);
            entries.extend(views.iter().map(|v| {
                MenuItem::new(format!("view:{}", v.id), Text::data(v.name.clone()))
                    .icon(IconName::Layers)
                    .into()
            }));
            entries.push(MenuEntry::Label(msg!("tasks-deleteView").into()));
            entries.extend(views.iter().map(|v| {
                MenuItem::new(format!("delete:{}", v.id), Text::data(v.name.clone()))
                    .icon(IconName::Trash2)
                    .into()
            }));
        }
        entries.push(MenuEntry::Separator);
        entries.push(
            MenuItem::new("save", msg!("tasks-saveView"))
                .icon(IconName::Plus)
                .into(),
        );
        self.views_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_below(keyboard, window, cx);
        });
    }

    pub(super) fn on_views_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = chosen.0.as_ref();
        if let Some(due) = id.strip_prefix("due:").and_then(Due::parse) {
            self.state.set_filter(Filter {
                due,
                ..Filter::default()
            });
        } else if let Some(view) = id.strip_prefix("view:") {
            self.state.apply_view(view);
            self.sync_controls(cx);
        } else if let Some(view) = id.strip_prefix("delete:") {
            self.state.views.retain(|v| v.id != view);
        } else {
            self.ask_view_name(window, cx);
            return;
        }
        self.changed(cx);
    }

    fn ask_view_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let spec = NameSpec {
            title: msg!("tasks-saveView"),
            description: Some(msg!("tasks-saveViewDescription")),
            label: msg!("tasks-viewName"),
            confirm: msg!("tasks-save"),
            max: MAX_VIEW_NAME,
            note: None,
            option: None,
            check: None,
        };
        let dialog = cx.new(|cx| NameDialog::new(spec, window, cx));
        let done = cx.subscribe(&dialog, |this: &mut Self, _, named: &Named, cx| {
            this.naming = None;
            if let Some(name) = &named.0 {
                let id = format!("view-{}", nexora_widgets::data::now_millis());
                this.state.save_view(name, id);
                this.changed(cx);
            }
            cx.notify();
        });
        self.naming = Some((dialog, done));
        cx.notify();
    }

    pub(super) fn open_filters_menu(&mut self, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let f = &self.state.filter;
        let mut entries = vec![MenuEntry::Label(msg!("tasks-columns-status").into())];
        entries.extend(Status::ALL.into_iter().map(|s| {
            item(
                format!("status:{}", s.as_str()),
                look::status_label(s),
                f.statuses.contains(&s),
            )
        }));
        entries.push(MenuEntry::Label(msg!("tasks-columns-priority").into()));
        entries.extend(Priority::ALL.into_iter().map(|p| {
            item(
                format!("priority:{}", p.as_str()),
                look::priority_label(p),
                f.priorities.contains(&p),
            )
        }));
        entries.push(MenuEntry::Label(msg!("tasks-columns-due").into()));
        entries.extend(
            Due::ALL
                .into_iter()
                .filter(|d| *d != Due::Any)
                .map(|d| item(format!("due:{}", d.as_str()), due_label(d), f.due == d)),
        );
        if !self.catalogue.tags.is_empty() {
            entries.push(MenuEntry::Label(msg!("tasks-columns-tags").into()));
            entries.extend(self.catalogue.tags.iter().map(|t| {
                item(
                    format!("tag:{}", t.tag.id),
                    Text::data(t.tag.name.clone()),
                    f.tags.contains(&t.tag.id),
                )
            }));
        }
        if self.project.is_none() {
            entries.push(MenuEntry::Label(msg!("tasks-columns-project").into()));
            let none = f.projects.iter().any(String::is_empty);
            entries.push(item("project:", msg!("tasks-noProject"), none));
            // Only the projects that have tasks.
            entries.extend(
                self.projects
                    .iter()
                    .filter(|(id, _)| {
                        self.catalogue
                            .tasks
                            .iter()
                            .any(|t| t.project_id.as_ref() == Some(id))
                    })
                    .map(|(id, title)| {
                        item(
                            format!("project:{id}"),
                            Text::data(title.clone()),
                            f.projects.contains(id),
                        )
                    }),
            );
        }
        self.filters_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_below(keyboard, window, cx);
        });
    }

    pub(super) fn on_filters_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((kind, value)) = chosen.0.split_once(':') else {
            return;
        };
        let f = &mut self.state.filter;
        match kind {
            "status" => {
                if let Some(status) = Status::parse(value) {
                    toggle(&mut f.statuses, status);
                }
            }
            "priority" => {
                if let Some(priority) = Priority::parse(value) {
                    toggle(&mut f.priorities, priority);
                }
            }
            "due" => {
                let due = Due::parse(value).unwrap_or_default();
                f.due = if f.due == due { Due::Any } else { due };
            }
            "tag" => toggle(&mut f.tags, value.to_string()),
            _ => toggle(&mut f.projects, value.to_string()),
        }
        self.changed(cx);
    }

    /// The actions of `targets`.
    pub(super) fn open_row_menu(
        &mut self,
        targets: Vec<String>,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if targets.is_empty() {
            return;
        }
        let done = targets
            .iter()
            .all(|id| self.task(id).is_some_and(|t| t.is_done()));
        let mut entries: Vec<MenuEntry> = Vec::new();
        if targets.len() == 1 {
            entries.push(
                MenuItem::new("open", msg!("tasks-open"))
                    .icon(IconName::PanelRight)
                    .shortcut("Enter")
                    .into(),
            );
        }
        let (id, label, icon) = if done {
            ("reopen", msg!("tasks-reopen"), IconName::Circle)
        } else {
            ("finish", msg!("tasks-finish"), IconName::CircleCheck)
        };
        entries.extend([
            MenuItem::new(id, label).icon(icon).shortcut("Ctrl+Enter").into(),
            MenuEntry::Separator,
            MenuItem::new("status", msg!("tasks-changeStatus"))
                .icon(IconName::CircleDot)
                .into(),
            MenuItem::new("priority", msg!("tasks-changePriority"))
                .icon(IconName::Flag)
                .into(),
            MenuItem::new("due", msg!("tasks-changeDue"))
                .icon(IconName::Calendar)
                .into(),
            MenuEntry::Separator,
            MenuItem::new("delete", msg!("tasks-delete"))
                .icon(IconName::Trash2)
                .shortcut("Delete")
                .danger()
                .into(),
        ]);
        self.targets = targets;
        self.menu_at = position;
        self.row_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(position, window, cx);
        });
    }

    pub(super) fn on_row_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let targets = self.targets.clone();
        let at = self.menu_at;
        match chosen.0.as_ref() {
            "open" => {
                if let Some(id) = targets.first() {
                    self.open(id, window, cx);
                }
            }
            "finish" => self.set_status(targets, Status::Done, cx),
            "reopen" => self.set_status(targets, Status::Todo, cx),
            "status" => self.open_pick(Pick::Status, targets, at, window, cx),
            "priority" => self.open_pick(Pick::Priority, targets, at, window, cx),
            "due" => self.open_pick(Pick::Due, targets, at, window, cx),
            "delete" => self.delete(targets, cx),
            _ => {}
        }
    }

    /// The choices of a cell, applied to `targets`.
    pub(crate) fn open_pick(
        &mut self,
        pick: Pick,
        targets: Vec<String>,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let one = match targets.as_slice() {
            [id] => self.task(id),
            _ => None,
        };
        let entries: Vec<MenuEntry> = match pick {
            Pick::Status => Status::ALL
                .into_iter()
                .map(|s| {
                    let checked = one.as_ref().is_some_and(|t| t.status == s);
                    item(s.as_str(), look::status_label(s), checked)
                })
                .collect(),
            Pick::Priority => Priority::ALL
                .into_iter()
                .rev()
                .map(|p| {
                    let checked = one.as_ref().is_some_and(|t| t.priority == p);
                    item(p.as_str(), look::priority_label(p), checked)
                })
                .collect(),
            Pick::Limit(_) => Vec::new(),
            Pick::Due => {
                let due = one.as_ref().and_then(|t| t.due);
                let mut days: Vec<MenuEntry> = DAYS
                    .into_iter()
                    .map(|(code, after)| {
                        item(
                            code,
                            Msg::dynamic(nexora_i18n::msg_prefix!("tasks-pick-"), code),
                            due == Some(today().plus(after)),
                        )
                    })
                    .collect();
                if one.is_some() {
                    days.push(item("other", msg!("tasks-pick-other"), false));
                }
                days.push(MenuEntry::Separator);
                days.push(item("none", msg!("tasks-pick-none"), false));
                days
            }
        };
        self.pick = pick;
        self.targets = targets;
        self.pick_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(position, window, cx);
        });
    }

    pub(super) fn on_pick_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let code = chosen.0.as_ref();
        if let Pick::Limit(status) = self.pick {
            self.state.set_limit(status, code.parse().unwrap_or_default());
            self.changed(cx);
            return;
        }
        let targets = self.targets.clone();
        let change = match self.pick {
            Pick::Status => Status::parse(code).map(Change::Status),
            Pick::Priority => Priority::parse(code).map(Change::Priority),
            Pick::Due if code == "other" => {
                // The calendar is in the panel of the task.
                if let Some(id) = targets.first() {
                    self.open(id, window, cx);
                }
                None
            }
            Pick::Limit(_) => None,
            Pick::Due => {
                let day = DAYS.into_iter().find(|(c, _)| *c == code);
                Some(Change::Due(day.map(|(_, after)| today().plus(after))))
            }
        };
        if let Some(change) = change {
            self.update_tasks(targets, change, cx);
        }
    }

    pub(super) fn ask_empty_trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.trash.as_ref().map_or(0, Vec::len);
        let mut spec = Confirmation::new(msg!("tasks-emptyTrashTitle"), msg!("tasks-emptyTrash"));
        spec.description = Some(msg!("tasks-emptyTrashDescription", count = count).into());
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let done = cx.subscribe(&dialog, |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
            this.dialog = None;
            if *outcome == ConfirmOutcome::Confirmed {
                let tasks = this.tasks.clone();
                super::run(move || tasks.empty_trash().map(drop), cx);
            }
            cx.notify();
        });
        self.dialog = Some((dialog, done));
        cx.notify();
    }
}
