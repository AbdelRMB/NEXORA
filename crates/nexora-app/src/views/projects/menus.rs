//! The menus of the Projects view (status views and saved views, filters,
//! actions of projects) and the dialog that names a saved view.

use std::collections::BTreeSet;
use std::rc::Rc;

use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, ParentElement, Pixels,
    Point, Render, Styled, Subscription, Window, div, px,
};
use nexora_i18n::{Msg, Text, msg};
use nexora_projects::{Project, Status};
use nexora_ui::text_input::{Changed, Submitted};
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::input::TextField;
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::tech_icon::tech_name;
use nexora_widgets::{Button, ButtonVariant, IconName};

use super::ProjectsView;
use super::catalog::{GitFilter, GitHubFilter, StatusView};
use super::state::MAX_VIEW_NAME;
use crate::projects::{OpenTarget, UserStatus};

fn item(id: impl Into<gpui::SharedString>, label: impl Into<Text>, checked: bool) -> MenuEntry {
    let item = MenuItem::new(id, label);
    MenuEntry::Item(if checked { item.icon(IconName::Check) } else { item })
}

/// Toggles `value` in `list`.
fn toggle<T: PartialEq>(list: &mut Vec<T>, value: T) {
    if let Some(at) = list.iter().position(|v| *v == value) {
        list.remove(at);
    } else {
        list.push(value);
    }
}

/// The menu of `projects`: only the actions that apply to all of them.
#[must_use]
pub fn project_entries(projects: &[Rc<Project>], tags: &[(String, String)]) -> Vec<MenuEntry> {
    let Some(first) = projects.first() else {
        return Vec::new();
    };
    let single = projects.len() == 1;
    let present = projects
        .iter()
        .all(|p| !matches!(p.status, Status::Missing | Status::VolumeUnavailable));
    let all_favorite = projects.iter().all(|p| p.favorite);
    let mut entries = Vec::new();
    if single && !present {
        entries.push(MenuEntry::Item(
            MenuItem::new("locate", msg!("projects-locate-action")).icon(IconName::FolderSearch),
        ));
    }
    if present {
        let editor = MenuItem::new("editor", msg!("projects-open-editor")).icon(IconName::FileCode2);
        entries.push(MenuEntry::Item(if single {
            editor.shortcut("Mod+Enter")
        } else {
            editor
        }));
        entries.push(MenuEntry::Item(
            MenuItem::new("explorer", msg!("projects-open-explorer")).icon(IconName::FolderOpen),
        ));
        entries.push(MenuEntry::Separator);
    }
    let favorite = MenuItem::new(
        "favorite",
        if all_favorite {
            msg!("projects-favoriteAction-remove")
        } else {
            msg!("projects-favoriteAction-add")
        },
    )
    .icon(IconName::Star);
    entries.push(MenuEntry::Item(if single {
        favorite.shortcut("F")
    } else {
        favorite
    }));
    if !tags.is_empty() {
        entries.push(MenuEntry::Label(msg!("projects-tags-menu").into()));
        for (id, name) in tags {
            let tagged = projects.iter().all(|p| p.tags.iter().any(|t| t.id == *id));
            let entry = MenuItem::new(format!("tag:{id}"), Text::data(name.clone())).icon(if tagged {
                IconName::Check
            } else {
                IconName::Tag
            });
            entries.push(MenuEntry::Item(entry));
        }
    }
    let statuses: BTreeSet<&str> = projects.iter().map(|p| p.status.as_str()).collect();
    let (archived, hidden) = (statuses.contains("archived"), statuses.contains("hidden"));
    entries.push(MenuEntry::Separator);
    if archived || hidden {
        entries.push(MenuEntry::Item(
            MenuItem::new("restore", msg!("projects-statusAction-active")).icon(if archived {
                IconName::ArchiveRestore
            } else {
                IconName::Eye
            }),
        ));
    }
    if present && !archived {
        entries.push(MenuEntry::Item(
            MenuItem::new("archive", msg!("projects-statusAction-archived")).icon(IconName::Archive),
        ));
    }
    if present && !hidden {
        entries.push(MenuEntry::Item(
            MenuItem::new("hide", msg!("projects-statusAction-hidden")).icon(IconName::EyeOff),
        ));
    }
    entries.push(MenuEntry::Separator);
    if single && present {
        entries.push(MenuEntry::Item(
            MenuItem::new("exclude", msg!("projects-exclude-action")).icon(IconName::FolderSearch),
        ));
    }
    entries.push(MenuEntry::Item(
        MenuItem::new("remove", msg!("projects-remove-action", count = projects.len())).icon(IconName::Minus),
    ));
    if single && present {
        entries.push(MenuEntry::Item(
            MenuItem::new("delete", msg!("projects-delete-action"))
                .icon(IconName::Trash2)
                .danger(),
        ));
    }
    let _ = first;
    entries
}

impl ProjectsView {
    pub(super) fn open_views_menu(&mut self, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.state.criteria.view;
        let mut entries: Vec<MenuEntry> = StatusView::ALL
            .into_iter()
            .map(|v| {
                item(
                    format!("status:{}", v.as_str()),
                    Msg::dynamic(nexora_i18n::msg_prefix!("projects-views-"), v.as_str()),
                    v == current,
                )
            })
            .collect();
        if !self.state.views.is_empty() {
            entries.push(MenuEntry::Separator);
            entries.extend(self.state.views.iter().map(|v| {
                MenuEntry::Item(
                    MenuItem::new(format!("view:{}", v.id), Text::data(v.name.clone()))
                        .icon(IconName::Layers),
                )
            }));
            entries.push(MenuEntry::Label(msg!("projects-views-delete").into()));
            entries.extend(self.state.views.iter().map(|v| {
                MenuEntry::Item(
                    MenuItem::new(format!("delete:{}", v.id), Text::data(v.name.clone()))
                        .icon(IconName::Trash2),
                )
            }));
        }
        entries.push(MenuEntry::Separator);
        entries.push(MenuEntry::Item(
            MenuItem::new("save", msg!("projects-views-save")).icon(IconName::Plus),
        ));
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
        if let Some(view) = id.strip_prefix("status:") {
            if let Some(v) = StatusView::ALL.into_iter().find(|v| v.as_str() == view) {
                self.set_criteria(|c| c.view = v, cx);
            }
        } else if let Some(view) = id.strip_prefix("view:") {
            if self.state.apply_view(view) {
                self.sync_controls(cx);
                self.changed(cx);
            }
        } else if let Some(view) = id.strip_prefix("delete:") {
            self.state.delete_view(view);
            self.changed(cx);
        } else if id == "save" {
            let dialog = cx.new(|cx| SaveViewDialog::new(window, cx));
            self.subscriptions
                .push(cx.subscribe(&dialog, |this, _, e: &ViewNamed, cx| {
                    this.naming = None;
                    if let Some(name) = &e.0 {
                        let id = format!("view-{}", nexora_widgets::data::now_millis());
                        if this.state.save_view(name, id).is_some() {
                            this.changed(cx);
                        }
                    }
                    cx.notify();
                }));
            self.naming = Some(dialog);
            cx.notify();
        }
    }

    pub(super) fn open_filters_menu(&mut self, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let c = &self.state.criteria;
        let mut entries = vec![
            item("favorites", msg!("projects-filters-favorites"), c.favorites),
            item("recent", msg!("projects-filters-recent"), c.recent),
            MenuEntry::Label(msg!("projects-filters-github").into()),
            item(
                "github:yes",
                msg!("projects-filters-github_yes"),
                c.github == GitHubFilter::Yes,
            ),
            item(
                "github:no",
                msg!("projects-filters-github_no"),
                c.github == GitHubFilter::No,
            ),
            MenuEntry::Label(msg!("projects-filters-git").into()),
        ];
        entries.extend(GitFilter::ALL.into_iter().map(|g| {
            item(
                format!("git:{}", g.as_str()),
                Msg::dynamic(nexora_i18n::msg_prefix!("projects-gitFilter-"), g.as_str()),
                c.git.contains(&g),
            )
        }));
        if !self.tags.is_empty() {
            entries.push(MenuEntry::Label(msg!("projects-filters-tags").into()));
            entries.extend(self.tags.iter().map(|t| {
                item(
                    format!("tag:{}", t.tag.id),
                    Text::data(t.tag.name.clone()),
                    c.tags.contains(&t.tag.id),
                )
            }));
        }
        let languages: BTreeSet<&str> = self
            .catalogue
            .iter()
            .map(|p| p.language.as_str())
            .filter(|l| !l.is_empty())
            .collect();
        if !languages.is_empty() {
            entries.push(MenuEntry::Label(msg!("projects-filters-languages").into()));
            entries.extend(languages.into_iter().map(|l| {
                item(
                    format!("language:{l}"),
                    Text::data(tech_name(l)),
                    c.languages.iter().any(|x| x == l),
                )
            }));
        }
        let volumes: BTreeSet<&str> = self
            .catalogue
            .iter()
            .map(|p| p.volume_id.as_str())
            .filter(|v| !v.is_empty())
            .collect();
        if volumes.len() > 1 {
            entries.push(MenuEntry::Label(msg!("projects-filters-volumes").into()));
            entries.extend(volumes.into_iter().map(|v| {
                item(
                    format!("volume:{v}"),
                    Text::data(v.to_string()),
                    c.volumes.iter().any(|x| x == v),
                )
            }));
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
        let id = chosen.0.to_string();
        self.set_criteria(
            move |c| match id.split_once(':') {
                None if id == "favorites" => c.favorites = !c.favorites,
                None if id == "recent" => c.recent = !c.recent,
                Some(("github", v)) => {
                    let wanted = if v == "yes" {
                        GitHubFilter::Yes
                    } else {
                        GitHubFilter::No
                    };
                    c.github = if c.github == wanted {
                        GitHubFilter::Any
                    } else {
                        wanted
                    };
                }
                Some(("git", v)) => {
                    if let Some(g) = GitFilter::ALL.into_iter().find(|g| g.as_str() == v) {
                        toggle(&mut c.git, g);
                    }
                }
                Some(("tag", v)) => toggle(&mut c.tags, v.to_string()),
                Some(("language", v)) => toggle(&mut c.languages, v.to_string()),
                Some(("volume", v)) => toggle(&mut c.volumes, v.to_string()),
                _ => {}
            },
            cx,
        );
    }

    /// Opens the menu of `targets` at `position`.
    pub(crate) fn open_row_menu(
        &mut self,
        targets: Vec<Rc<Project>>,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if targets.is_empty() {
            return;
        }
        let tags: Vec<(String, String)> = self
            .tags
            .iter()
            .map(|t| (t.tag.id.clone(), t.tag.name.clone()))
            .collect();
        let entries = project_entries(&targets, &tags);
        self.menu_targets = targets;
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
        let targets = std::mem::take(&mut self.menu_targets);
        let Some(first) = targets.first().cloned() else {
            return;
        };
        let ids: Vec<String> = targets.iter().map(|p| p.id.clone()).collect();
        match chosen.0.as_ref() {
            "locate" => Self::locate(&first, cx),
            "editor" => self.open_in(ids, OpenTarget::Editor, cx),
            "explorer" => self.open_in(ids, OpenTarget::Explorer, cx),
            "favorite" => {
                let all = targets.iter().all(|p| p.favorite);
                self.set_favorites(&targets, !all, cx);
            }
            "restore" => self.set_status(&targets, UserStatus::Active, cx),
            "archive" => self.set_status(&targets, UserStatus::Archived, cx),
            "hide" => self.set_status(&targets, UserStatus::Hidden, cx),
            "exclude" => {
                let id = first.id.clone();
                self.run(move |a| a.exclude(&id), Some(msg!("projects-exclude-done")), cx);
            }
            "remove" => self.ask_remove(&targets, window, cx),
            "delete" => self.ask_delete(&first, window, cx),
            other => {
                if let Some(tag) = other.strip_prefix("tag:") {
                    let add = !targets.iter().all(|p| p.tags.iter().any(|t| t.id == tag));
                    let tag = tag.to_string();
                    self.run(move |a| a.set_tag(&ids, &tag, add), None, cx);
                }
            }
        }
    }
}

/// The name given to a view; `None` when cancelled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewNamed(pub Option<String>);

/// Asks the name of a saved view.
pub struct SaveViewDialog {
    field: Entity<TextField>,
    name: String,
    cancel: FocusHandle,
    save: FocusHandle,
    answered: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for SaveViewDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SaveViewDialog").finish_non_exhaustive()
    }
}

impl EventEmitter<ViewNamed> for SaveViewDialog {}

impl SaveViewDialog {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| TextField::new(msg!("projects-views-name"), Text::data(""), window, cx));
        let subscriptions = vec![
            cx.subscribe(&field, |this: &mut Self, _, e: &Changed, cx| {
                this.name = e.0.chars().take(MAX_VIEW_NAME).collect();
                cx.notify();
            }),
            cx.subscribe_in(&field, window, |this: &mut Self, _, _: &Submitted, window, cx| {
                this.answer(true, window, cx);
            }),
        ];
        let (cancel, save) = (cx.focus_handle(), cx.focus_handle());
        let first = field.focus_handle(cx);
        dialog::open(vec![first.clone(), cancel.clone(), save.clone()], window, cx);
        window.focus(&first, cx);
        Self {
            field,
            name: String::new(),
            cancel,
            save,
            answered: false,
            _subscriptions: subscriptions,
        }
    }

    fn answer(&mut self, save: bool, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.trim().to_string();
        if self.answered || (save && name.is_empty()) {
            return;
        }
        self.answered = true;
        dialog::close(window, cx);
        cx.emit(ViewNamed(save.then_some(name)));
    }
}

impl Render for SaveViewDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = self.name.trim().is_empty();
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("view-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(|this, _, window, cx| this.answer(false, window, cx))),
            )
            .child(
                Button::new("view-save", msg!("projects-views-saveConfirm"))
                    .variant(ButtonVariant::Primary)
                    .disabled(empty)
                    .track_focus(&self.save)
                    .on_click(cx.listener(|this, _, window, cx| this.answer(true, window, cx))),
            );
        let this = cx.entity().downgrade();
        Dialog::new(msg!("projects-views-saveTitle"))
            .description(msg!("projects-views-saveDescription"))
            .size(DialogSize::Sm)
            .body(nexora_widgets::field::Field::new(
                msg!("projects-views-name"),
                self.field.clone(),
            ))
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.answer(false, window, cx));
            })
    }
}

#[cfg(test)]
mod tests {
    use nexora_projects::{Source, Workspace};

    use super::*;

    fn project(status: Status, favorite: bool) -> Rc<Project> {
        Rc::new(Project {
            id: "p".into(),
            name: "p".into(),
            display_name: String::new(),
            path: String::new(),
            description: String::new(),
            primary_language: String::new(),
            language: String::new(),
            technologies: Vec::new(),
            tags: Vec::new(),
            source: Source::Discovered,
            status,
            favorite,
            is_git: true,
            volume_id: String::new(),
            created_at: 0,
            last_opened_at: 0,
            last_modified_at: 0,
            submodules: 0,
            notes: String::new(),
            editor: String::new(),
            color: String::new(),
            icon: String::new(),
            parent_id: String::new(),
            workspace: Workspace::default(),
            git: None,
            remote: None,
        })
    }

    fn ids(entries: &[MenuEntry]) -> Vec<String> {
        entries
            .iter()
            .filter_map(|e| match e {
                MenuEntry::Item(i) => Some(i.id.to_string()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_menu_offers_what_applies_to_every_project() {
        let one = ids(&project_entries(&[project(Status::Active, false)], &[]));
        assert_eq!(
            one,
            [
                "editor", "explorer", "favorite", "archive", "hide", "exclude", "remove", "delete"
            ]
        );
        let missing = ids(&project_entries(&[project(Status::Missing, false)], &[]));
        assert_eq!(missing, ["locate", "favorite", "remove"]);
        let many = ids(&project_entries(
            &[project(Status::Archived, true), project(Status::Active, true)],
            &[("t1".into(), "work".into())],
        ));
        assert_eq!(
            many,
            [
                "editor", "explorer", "favorite", "tag:t1", "restore", "hide", "remove"
            ]
        );
        assert!(project_entries(&[], &[]).is_empty());
    }
}
