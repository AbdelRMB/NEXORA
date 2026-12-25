//! The menus of the Projects view (status views and saved views, filters,
//! actions of projects).

use std::collections::BTreeSet;
use std::path::Path;
use std::rc::Rc;

use gpui::{Context, Entity, Pixels, Point, Window};
use nexora_i18n::{Msg, Text, msg};
use nexora_projects::{Project, Status};
use nexora_widgets::IconName;
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::tech_icon::tech_name;

use super::ProjectsView;
use super::actions;
use super::catalog::{GitFilter, GitHubFilter, StatusView};
use super::name_dialog::NameSpec;
use super::state::MAX_VIEW_NAME;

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

/// Whether the project at `path` is not in the folder of the repositories.
pub(crate) fn outside(folder: &Path, path: &str) -> bool {
    !nexora_core::pathguard::within(folder, Path::new(path))
}

/// "Move to the repositories folder" (`move`).
pub(crate) fn move_entry() -> MenuEntry {
    MenuEntry::Item(MenuItem::new("move", msg!("projects-move-action")).icon(IconName::FolderGit2))
}

/// "Open in a new window" (`window`).
fn window_entry() -> MenuEntry {
    MenuEntry::Item(MenuItem::new("window", msg!("projects-window-action")).icon(IconName::ExternalLink))
}

/// The menu of `projects`: only the actions that apply to all of them.
/// `folder` is the folder of the repositories.
#[must_use]
pub fn project_entries(projects: &[Rc<Project>], tags: &[(String, String)], folder: &Path) -> Vec<MenuEntry> {
    if projects.is_empty() {
        return Vec::new();
    }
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
        if single {
            entries.push(MenuEntry::Item(
                MenuItem::new("terminal", msg!("projects-terminal-action"))
                    .icon(IconName::SquareTerminal)
                    .shortcut("Mod+`"),
            ));
            entries.push(window_entry());
        }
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
    entries.push(MenuEntry::Item(
        MenuItem::new("new-tag", msg!("projects-tags-new")).icon(IconName::Plus),
    ));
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
    if present && projects.iter().any(|p| outside(folder, &p.path)) {
        entries.push(move_entry());
    }
    if single && present {
        entries.push(MenuEntry::Item(
            MenuItem::new("exclude", msg!("projects-exclude-action")).icon(IconName::FolderSearch),
        ));
    }
    entries.push(MenuEntry::Item(
        MenuItem::new("remove", msg!("projects-remove-action", count = projects.len())).icon(IconName::Minus),
    ));
    if single && present {
        let delete = MenuItem::new("delete", msg!("projects-delete-action"));
        entries.push(MenuEntry::Item(delete.icon(IconName::Trash2).danger()));
    }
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
            let spec = NameSpec {
                title: msg!("projects-views-saveTitle"),
                description: Some(msg!("projects-views-saveDescription")),
                label: msg!("projects-views-name"),
                confirm: msg!("projects-views-saveConfirm"),
                max: MAX_VIEW_NAME,
                note: None,
                option: None,
                check: None,
            };
            actions::ask_name(self, spec, window, cx, |this, name, cx| {
                let id = format!("view-{}", nexora_widgets::data::now_millis());
                if this.state.save_view(&name, id).is_some() {
                    this.changed(cx);
                }
            });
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
        let technologies: BTreeSet<&str> = self
            .catalogue
            .iter()
            .flat_map(|p| p.technologies.iter().map(String::as_str))
            .filter(|t| !t.is_empty())
            .collect();
        if !technologies.is_empty() {
            entries.push(MenuEntry::Label(msg!("projects-filters-technologies").into()));
            entries.extend(technologies.into_iter().map(|t| {
                item(
                    format!("technology:{t}"),
                    Text::data(tech_name(t)),
                    c.technologies.iter().any(|x| x == t),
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
                Some(("technology", v)) => toggle(&mut c.technologies, v.to_string()),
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
        let mut entries = project_entries(&targets, &tags, &self.actions.repositories_folder());
        // The workspaces the projects are added to by hand.
        let workspaces: Vec<_> = self
            .services
            .workspaces
            .list()
            .unwrap_or_default()
            .into_iter()
            .filter(|w| !w.is_all())
            .collect();
        if !workspaces.is_empty() {
            entries.push(MenuEntry::Separator);
            entries.push(MenuEntry::Label(msg!("projects-workspaces-menu").into()));
            for w in workspaces {
                let inside = targets.iter().all(|p| w.projects.contains(&p.id));
                entries.push(MenuEntry::Item(
                    MenuItem::new(format!("ws:{}", w.id), Text::data(w.name.clone())).icon(if inside {
                        IconName::Check
                    } else {
                        IconName::Layers
                    }),
                ));
            }
        }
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
        if let Some(workspace) = chosen.0.strip_prefix("ws:") {
            let service = self.services.workspaces.clone();
            let ids: Vec<String> = targets.iter().map(|p| p.id.clone()).collect();
            let inside = service
                .list()
                .unwrap_or_default()
                .into_iter()
                .find(|w| w.id == workspace)
                .is_some_and(|w| ids.iter().all(|id| w.projects.contains(id)));
            if let Err(e) = service.set_projects(workspace, &ids, !inside) {
                nexora_widgets::toast::Toasts::error(
                    Msg::error(&e),
                    nexora_widgets::toast::ToastOptions::default(),
                    cx,
                );
            }
            return;
        }
        actions::choose(self, chosen.0.as_ref(), &targets, window, cx);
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
        let folder = Path::new("C:\\repos");
        let one = ids(&project_entries(&[project(Status::Active, false)], &[], folder));
        assert_eq!(
            one,
            [
                "editor", "explorer", "terminal", "window", "favorite", "new-tag", "archive", "hide", "move",
                "exclude", "remove", "delete"
            ]
        );
        let missing = ids(&project_entries(&[project(Status::Missing, false)], &[], folder));
        assert_eq!(missing, ["locate", "favorite", "new-tag", "remove"]);
        let many = ids(&project_entries(
            &[project(Status::Archived, true), project(Status::Active, true)],
            &[("t1".into(), "work".into())],
            folder,
        ));
        assert_eq!(
            many,
            [
                "editor", "explorer", "favorite", "tag:t1", "new-tag", "restore", "hide", "move", "remove"
            ]
        );
        assert!(project_entries(&[], &[], folder).is_empty());
        let mut inside = project(Status::Active, false);
        Rc::get_mut(&mut inside).unwrap().path = folder.join("app").display().to_string();
        let entries = ids(&project_entries(&[inside], &[], folder));
        assert!(!entries.contains(&"move".to_string()), "already there");
    }
}
