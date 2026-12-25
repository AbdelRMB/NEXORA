//! Settings › Workspaces: every workspace, in order, with its actions; a
//! new one, or one from a file.

use std::sync::Arc;

use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Subscription, WeakEntity, Window, div, prelude::FluentBuilder,
};
use nexora_core::{AppError, ErrorCode};
use nexora_i18n::{Msg, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{t, text as tr};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::button::{ButtonSize, IconButton};
use nexora_widgets::feedback::Badge;
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonVariant, IconName};
use nexora_workspaces::Workspace;

use super::settings::section;
use crate::shell::Shell;
use crate::shell_workspaces::{Naming, title};
use crate::startup::Services;
use crate::sync::Shared;
use crate::views::share;

/// A workspace and how many projects it has.
type Row = (Workspace, usize);

/// The section.
pub struct WorkspacesSettings {
    services: Arc<Services>,
    shell: WeakEntity<Shell>,
    rows: Vec<Row>,
    active: String,
    menu: Entity<Menu>,
    /// The workspace the menu acts on.
    target: String,
    importing: bool,
    _chosen: Subscription,
}

impl std::fmt::Debug for WorkspacesSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WorkspacesSettings")
            .field("rows", &self.rows.len())
            .finish_non_exhaustive()
    }
}

fn read(services: &Services) -> Result<(Vec<Row>, String), AppError> {
    let projects = services.projects.catalogue()?;
    let rows = services
        .workspaces
        .list()?
        .into_iter()
        .map(|w| {
            let count = w.members(&projects).len();
            (w, count)
        })
        .collect();
    Ok((rows, services.workspaces.active_id()))
}

/// Why a file is not imported.
fn import_error(error: &AppError) -> Msg {
    if error.code() != ErrorCode::InvalidArgument {
        return Msg::error(error);
    }
    match error.params().get("field").map(String::as_str) {
        Some("version") => msg!("settings-workspaces-importVersion"),
        Some("size") => msg!("settings-workspaces-importSize"),
        _ => msg!("settings-workspaces-importFormat"),
    }
}

/// A name Windows accepts for the file of a workspace.
fn file_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    format!("{}.nexora-workspace.json", clean.trim_matches([' ', '.']))
}

impl WorkspacesSettings {
    /// The section; the workspaces are read again when they change.
    pub fn new(
        services: Arc<Services>,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        observe_events(
            cx,
            &[
                crate::workspaces::WORKSPACES_CHANGED,
                crate::workspaces::WORKSPACE_SWITCHED,
                crate::projects::CATALOGUE_CHANGED,
            ],
            |this: &mut Self, _, cx| this.load(cx),
        );
        let menu = cx.new(|cx| Menu::new(msg!("shell-workspace-title"), Vec::new(), cx));
        let chosen = cx.subscribe_in(&menu, window, Self::on_menu);
        let mut this = Self {
            services,
            shell,
            rows: Vec::new(),
            active: String::new(),
            menu,
            target: String::new(),
            importing: false,
            _chosen: chosen,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let services = self.services.clone();
        let task = cx.background_spawn(async move { read(&services) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok((rows, active)) => (this.rows, this.active) = (rows, active),
                    Err(e) => tracing::warn!(error = %e, "cannot read the workspaces"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_menu(
        &mut self,
        id: &str,
        at: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.rows.iter().position(|(w, _)| w.id == id) else {
            return;
        };
        self.target = id.to_string();
        let item = |id: &'static str, label: Msg, icon| MenuItem::new(id, label).icon(icon);
        let mut entries = vec![
            // "All projects" stays first.
            item("up", msg!("settings-workspaces-up"), IconName::ArrowUp)
                .disabled(index <= 1)
                .into(),
            item("down", msg!("settings-workspaces-down"), IconName::ArrowDown)
                .disabled(index + 1 >= self.rows.len())
                .into(),
            MenuEntry::Separator,
            item("rename", msg!("shell-workspace-rename"), IconName::Pencil).into(),
            item(
                "rules",
                msg!("shell-workspace-rules"),
                IconName::SlidersHorizontal,
            )
            .into(),
            item("duplicate", msg!("shell-workspace-duplicate"), IconName::Copy).into(),
            item("export", msg!("settings-workspaces-export"), IconName::Download).into(),
            MenuEntry::Separator,
            item("delete", msg!("shell-workspace-delete"), IconName::Trash2)
                .danger()
                .into(),
        ];
        entries.splice(
            entries.len() - 2..entries.len() - 2,
            share::entries(&self.services.sync, Shared::Workspace, id),
        );
        self.menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(at, window, cx);
        });
    }

    fn on_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = self.target.clone();
        let action = chosen.0.to_string();
        if share::chosen(&self.services.sync, Shared::Workspace, &id, &action, cx) {
            return;
        }
        match action.as_str() {
            "up" => self.shift(&id, false, cx),
            "down" => self.shift(&id, true, cx),
            "export" => self.export(&id, cx),
            _ => {
                let _ = self.shell.update(cx, |s, cx| match action.as_str() {
                    "rename" => s.ask_workspace_name(Naming::Rename(id), window, cx),
                    "duplicate" => s.ask_workspace_name(Naming::Duplicate(id), window, cx),
                    "rules" => s.ask_workspace_rules(id, window, cx),
                    "delete" => s.ask_delete_workspace(id, window, cx),
                    _ => {}
                });
            }
        }
    }

    /// Runs a change in the background; the events tell the views.
    fn run(work: impl FnOnce() -> Result<(), AppError> + Send + 'static, cx: &mut Context<Self>) {
        super::tasks::run(work, cx);
    }

    fn shift(&self, id: &str, down: bool, cx: &mut Context<Self>) {
        let mut ids: Vec<String> = self.rows.iter().skip(1).map(|(w, _)| w.id.clone()).collect();
        let Some(from) = ids.iter().position(|w| w == id) else {
            return;
        };
        let to = if down { from + 1 } else { from.wrapping_sub(1) };
        if to < ids.len() {
            ids.swap(from, to);
            let workspaces = self.services.workspaces.clone();
            Self::run(move || workspaces.reorder(&ids), cx);
        }
    }

    fn export(&self, id: &str, cx: &mut Context<Self>) {
        let Some((workspace, _)) = self.rows.iter().find(|(w, _)| w.id == id) else {
            return;
        };
        let folder = std::path::PathBuf::from(crate::discovery::home_dir());
        let chosen = cx.prompt_for_new_path(&folder, Some(&file_name(&workspace.name)));
        let (services, id) = (self.services.clone(), id.to_string());
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(path))) = chosen.await else {
                return;
            };
            let result = cx
                .background_spawn(async move {
                    let store = services.terminal.store();
                    services.workspaces.export(&id, store, &path)
                })
                .await;
            cx.update(|cx| match result {
                Ok(()) => Toasts::success(msg!("settings-workspaces-exported"), ToastOptions::default(), cx),
                Err(e) => Toasts::error(Msg::error(&e), ToastOptions::default(), cx),
            });
        })
        .detach();
    }

    fn choose_import(cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t(&msg!("settings-workspaces-importChoose"), cx)),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            if let Some(path) = paths.into_iter().next() {
                let _ = this.update(cx, |this, cx| this.import(path, cx));
            }
        })
        .detach();
    }

    /// Adds the workspace of a file.
    pub(crate) fn import(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        self.importing = true;
        cx.notify();
        let services = self.services.clone();
        let task = cx.background_spawn(async move {
            let store = services.terminal.store();
            services.workspaces.import(&path, store)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.importing = false;
                cx.notify();
                match result {
                    Ok(done) if done.missing.is_empty() => Toasts::success(
                        msg!("settings-workspaces-imported", name = done.name),
                        ToastOptions::default(),
                        cx,
                    ),
                    Ok(done) => Toasts::info(
                        msg!(
                            "settings-workspaces-importedPartly",
                            name = done.name,
                            count = i64::try_from(done.missing.len()).unwrap_or(i64::MAX),
                            projects = done
                                .missing
                                .iter()
                                .take(5)
                                .cloned()
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        ToastOptions {
                            persistent: Some(true),
                            ..ToastOptions::default()
                        },
                        cx,
                    ),
                    Err(e) => Toasts::error(import_error(&e), ToastOptions::default(), cx),
                }
            });
        })
        .detach();
    }

    fn row(&self, index: usize, (w, count): &Row, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let active = w.id == self.active;
        let name = tr(&title(w), cx);
        let (switch, menu) = (w.id.clone(), w.id.clone());
        div()
            .id(SharedString::from(format!("workspace-row-{index}")))
            .accessible(Role::ListItem, name.clone())
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(40.0))
            .px(px(12.0))
            .when(index > 0, |d| d.border_t_1().border_color(theme.palette.border))
            .child(
                Icon::new(IconName::Layers)
                    .size(IconSize::Sm)
                    .color(theme.palette.text_muted),
            )
            .child(div().min_w_0().truncate().child(name.clone()))
            .child(
                div()
                    .flex_1()
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_faint)
                    .child(t(
                        &msg!(
                            "settings-workspaces-projects",
                            count = i64::try_from(*count).unwrap_or(i64::MAX)
                        ),
                        cx,
                    )),
            )
            .child(if active {
                Badge::new(msg!("settings-workspaces-active")).into_any_element()
            } else {
                Button::new(
                    SharedString::from(format!("workspace-use-{index}")),
                    msg!("settings-workspaces-use"),
                )
                .size(ButtonSize::Xs)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let _ = this
                        .shell
                        .update(cx, |s, cx| s.switch_workspace(&switch, window, cx));
                }))
                .into_any_element()
            })
            .child(if w.is_all() {
                // As wide as the button of the others.
                div().w(px(24.0)).into_any_element()
            } else {
                IconButton::new(
                    SharedString::from(format!("workspace-menu-{index}")),
                    IconName::MoreHorizontal,
                    msg!("settings-workspaces-actions", name = name.to_string()),
                )
                .size(ButtonSize::Xs)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(move |this, e: &gpui::ClickEvent, window, cx| {
                    this.open_menu(&menu, e.position(), window, cx);
                }))
                .into_any_element()
            })
            .into_any_element()
    }
}

impl Render for WorkspacesSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let rows = self.rows.clone();
        let body = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .id("workspaces")
                    .accessible(Role::List, t(&msg!("shell-workspace-title"), cx))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(theme.palette.border)
                    .children(rows.iter().enumerate().map(|(i, r)| self.row(i, r, &theme, cx))),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(
                        Button::new("workspace-new", msg!("shell-workspace-new"))
                            .icon(IconName::Plus)
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|this, _, window, cx| {
                                let _ = this
                                    .shell
                                    .update(cx, |s, cx| s.ask_workspace_name(Naming::Create, window, cx));
                            })),
                    )
                    .child(
                        Button::new("workspace-import", msg!("settings-workspaces-import"))
                            .icon(IconName::Upload)
                            .size(ButtonSize::Sm)
                            .loading(self.importing)
                            .on_click(cx.listener(|_, _, _, cx| Self::choose_import(cx))),
                    ),
            );
        div()
            .child(section(
                &msg!("shell-workspace-title"),
                Some(&msg!("settings-workspaces-description")),
                body,
                cx,
            ))
            .child(self.menu.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::file_name;

    #[test]
    fn the_file_of_a_workspace_has_a_name_windows_accepts() {
        assert_eq!(file_name("Client: A/B "), "Client- A-B.nexora-workspace.json");
    }
}
