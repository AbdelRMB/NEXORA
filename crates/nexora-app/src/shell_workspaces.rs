//! The workspace selector of the top bar: the list, quick creation, copy,
//! removal, and the switch that keeps the layout of the workspace left and
//! restores the one of the workspace chosen. Running terminals keep running
//! in the background; nothing is run on a switch.

use gpui::{AppContext, Context, Entity, Window};
use nexora_i18n::{Msg, Text, msg};
use nexora_widgets::IconName;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::menu::{MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_workspaces::{ALL, MAX_NAME, Workspace};

use crate::layout::Layout;
use crate::shell::Shell;
use crate::views::projects::name_dialog::{NameDialog, NameSpec, Named};

/// A terminal closed when leaving a workspace, reopened on its folder.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct KeptTerminal {
    dir: std::path::PathBuf,
    shell: String,
    name: String,
    project: String,
}

/// What the name dialog of the selector is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Naming {
    Create,
    Duplicate(String),
    Rename(String),
}

/// The name shown for a workspace.
pub(crate) fn title(w: &Workspace) -> Text {
    if w.is_all() {
        msg!("shell-workspace-all").into()
    } else {
        Text::data(w.name.clone())
    }
}

impl Shell {
    /// The name of the active workspace, for the top bar.
    pub(crate) fn workspace_title(&self) -> Text {
        title(&self.services().workspaces.active())
    }

    /// Fills the selector and opens it.
    pub(crate) fn open_workspaces(&mut self, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.services().workspaces.active_id();
        let list = self
            .services()
            .workspaces
            .list()
            .unwrap_or_else(|_| vec![Workspace::all()]);
        let mut entries: Vec<MenuEntry> = vec![MenuEntry::Label(msg!("shell-workspace-title").into())];
        for w in &list {
            let mut item = MenuItem::new(format!("ws:{}", w.id), title(w));
            item = if w.id == active {
                item.icon(IconName::Check)
            } else {
                item.icon(IconName::Layers)
            };
            entries.push(MenuEntry::Item(item));
        }
        entries.push(MenuEntry::Separator);
        entries.push(MenuEntry::Item(
            MenuItem::new("new", msg!("shell-workspace-new")).icon(IconName::Plus),
        ));
        if active != ALL {
            entries.push(MenuEntry::Item(
                MenuItem::new("rename", msg!("shell-workspace-rename")).icon(IconName::Pencil),
            ));
            entries.push(MenuEntry::Item(
                MenuItem::new("rules", msg!("shell-workspace-rules")).icon(IconName::SlidersHorizontal),
            ));
            entries.push(MenuEntry::Item(
                MenuItem::new("duplicate", msg!("shell-workspace-duplicate")).icon(IconName::Copy),
            ));
            entries.push(MenuEntry::Item(
                MenuItem::new("delete", msg!("shell-workspace-delete")).icon(IconName::Trash2),
            ));
        }
        self.workspace_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_below(keyboard, window, cx);
        });
    }

    pub(crate) fn on_workspace_menu(
        &mut self,
        _: &Entity<nexora_widgets::menu::Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active = self.services().workspaces.active_id();
        match chosen.0.as_ref() {
            "new" => self.ask_workspace_name(Naming::Create, window, cx),
            "rename" => self.ask_workspace_name(Naming::Rename(active), window, cx),
            "duplicate" => self.ask_workspace_name(Naming::Duplicate(active), window, cx),
            "delete" => self.ask_delete_workspace(active, window, cx),
            "rules" => self.ask_workspace_rules(active, window, cx),
            other => {
                if let Some(id) = other.strip_prefix("ws:") {
                    self.switch_workspace(id, window, cx);
                }
            }
        }
    }

    pub(crate) fn ask_workspace_name(&mut self, naming: Naming, window: &mut Window, cx: &mut Context<Self>) {
        let (title, confirm) = match naming {
            Naming::Create => (msg!("shell-workspace-newTitle"), msg!("shell-workspace-create")),
            Naming::Rename(_) => (msg!("shell-workspace-renameTitle"), msg!("shell-workspace-save")),
            Naming::Duplicate(_) => (
                msg!("shell-workspace-duplicateTitle"),
                msg!("shell-workspace-create"),
            ),
        };
        let spec = NameSpec {
            title,
            description: Some(msg!("shell-workspace-newDescription")),
            label: msg!("shell-workspace-name"),
            confirm,
            max: MAX_NAME,
            note: None,
            option: None,
            check: None,
        };
        // Renaming starts from the name.
        let name = match &naming {
            Naming::Rename(id) => self.services().workspaces.get(id).ok().map(|w| w.name),
            _ => None,
        };
        let dialog = cx.new(|cx| {
            let mut dialog = NameDialog::new(spec, window, cx);
            if let Some(name) = name {
                dialog.set_value(&name, window, cx);
            }
            dialog
        });
        let done = cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, _, named: &Named, window, cx| {
                this.workspace_naming = None;
                if let Some(name) = named.0.clone() {
                    this.named_workspace(&naming, &name, window, cx);
                }
                cx.notify();
            },
        );
        self.workspace_naming = Some((dialog, done));
        cx.notify();
    }

    fn named_workspace(&mut self, naming: &Naming, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let service = self.services().workspaces.clone();
        let result = match naming {
            Naming::Create => service.create(name),
            Naming::Duplicate(id) => service.duplicate(id, name),
            Naming::Rename(id) => service.get(id).and_then(|w| {
                service.update(id, name, &w.icon, &w.color)?;
                Ok(id.clone())
            }),
        };
        match result {
            Ok(id) if !matches!(naming, Naming::Rename(_)) => self.switch_workspace(&id, window, cx),
            Ok(_) => cx.notify(),
            Err(e) => {
                Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
            }
        }
    }

    pub(crate) fn ask_workspace_rules(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        use crate::views::workspace_rules::{RulesChosen, RulesDialog};
        let service = self.services().workspaces.clone();
        let rules = service.get(&id).map_or_default(|w| w.rules);
        let tags = self.services().projects.tags().unwrap_or_default();
        let dialog = cx.new(|cx| RulesDialog::new(&rules, tags, window, cx));
        let done = cx.subscribe(&dialog, move |this: &mut Self, _, chosen: &RulesChosen, cx| {
            this.workspace_rules = None;
            if let Some(rules) = &chosen.0
                && let Err(e) = service.set_rules(&id, rules)
            {
                Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
            }
            cx.notify();
        });
        self.workspace_rules = Some((dialog, done));
        cx.notify();
    }

    /// One palette command per workspace, to find and switch to it.
    pub(crate) fn workspace_commands(&self, cx: &gpui::App) -> Vec<crate::commands::Command> {
        let active = self.services().workspaces.active_id();
        self.services()
            .workspaces
            .list()
            .unwrap_or_default()
            .into_iter()
            .filter(|w| w.id != active)
            .filter_map(|w| {
                let name = nexora_ui::i18n::text(&title(&w), cx).to_string();
                if w.is_all() {
                    Some(crate::commands::Command::switch_workspace(None, &name))
                } else {
                    uuid::Uuid::parse_str(&w.id)
                        .ok()
                        .map(|id| crate::commands::Command::switch_workspace(Some(id), &name))
                }
            })
            .collect()
    }

    pub(crate) fn ask_delete_workspace(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(
            msg!("shell-workspace-deleteTitle"),
            msg!("shell-workspace-delete"),
        );
        spec.description = Some(msg!("shell-workspace-deleteDescription").into());
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let done = cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, window, cx| {
                this.workspace_confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    // Without the active one, "All projects" becomes active:
                    // its layout comes back.
                    let active = this.services().workspaces.active_id() == id;
                    let target = this.services().workspaces.layout_of(ALL);
                    match this.services().workspaces.delete(&id) {
                        Ok(()) if !active => {}
                        Ok(()) => this.apply_workspace_layout(&target, window, cx),
                        Err(e) => {
                            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                        }
                    }
                }
                cx.notify();
            },
        );
        self.workspace_confirm = Some((dialog, done));
        cx.notify();
    }

    /// Keeps the layout of the active workspace, makes `id` active and
    /// restores its layout (the current one when it has none yet).
    pub(crate) fn switch_workspace(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let service = self.services().workspaces.clone();
        let current = service.active_id();
        if current == id {
            return;
        }
        if let Ok(json) = serde_json::to_string(self.layout())
            && let Err(e) = service.keep_layout(&current, &json)
        {
            tracing::warn!(error = %e, "workspace layout not kept");
        }
        if let Err(e) = service.activate(id) {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
            return;
        }
        let target = service.layout_of(id);
        self.apply_workspace_layout(&target, window, cx);
        self.switch_terminals(&current, id, window, cx);
        cx.notify();
    }

    /// With the setting "close", closes the terminals of the projects the
    /// new workspace does not hold and keeps them to reopen them on the way
    /// back; then reopens those kept for the new workspace. Nothing is run:
    /// a terminal reopens on its folder only.
    fn switch_terminals(&mut self, left: &str, entered: &str, window: &mut Window, cx: &mut Context<Self>) {
        use crate::views::terminal::workspace::{Place, Surface, workspace};
        let services = self.services().clone();
        let terminals = workspace(&services, cx);
        let close = services
            .settings
            .string(nexora_settings::definitions::WORKSPACE_TERMINALS)
            == "close";
        if close && let Ok(Some(visible)) = services.workspaces.visible() {
            let leaving: Vec<_> = services
                .terminals
                .list()
                .into_iter()
                .filter(|s| s.exit_code().is_none())
                .filter(|s| !s.origin.project_id.is_empty() && !visible.contains(&s.origin.project_id))
                .collect();
            let kept: Vec<KeptTerminal> = leaving
                .iter()
                .map(|s| KeptTerminal {
                    dir: s.dir.clone(),
                    shell: s.shell.id.clone(),
                    name: s.name(),
                    project: s.origin.project_id.clone(),
                })
                .collect();
            if !kept.is_empty() {
                let json = serde_json::to_string(&kept).unwrap_or_default();
                if let Err(e) = services.workspaces.keep_terminals(left, &json) {
                    tracing::warn!(error = %e, "workspace terminals not kept");
                }
                terminals.update(cx, |w, cx| {
                    for s in &leaving {
                        w.close(&s.id, window, cx);
                    }
                });
            }
        }
        let back: Vec<KeptTerminal> =
            serde_json::from_str(&services.workspaces.take_terminals(entered)).unwrap_or_default();
        terminals.update(cx, |w, cx| {
            for t in back {
                let options = nexora_terminal::Options {
                    shell_id: t.shell,
                    dir: Some(t.dir),
                    name: t.name,
                    origin: nexora_terminal::Origin {
                        project_id: t.project,
                        ..Default::default()
                    },
                    ..nexora_terminal::Options::default()
                };
                w.open(Surface::Bottom, options, Place::Tab, window, cx);
            }
        });
    }

    fn apply_workspace_layout(&mut self, json: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(layout) = serde_json::from_str::<Layout>(json).ok().map(Layout::normalized) else {
            return;
        };
        let route = layout.route();
        let (sidebar, bottom, right) = (layout.sidebar, layout.bottom, layout.right);
        self.edit_layout(|l| *l = layout, cx);
        for (state, saved) in [
            (self.panels.sidebar.clone(), sidebar),
            (self.panels.bottom.clone(), bottom),
            (self.panels.right.clone(), right),
        ] {
            state.update(cx, |s, cx| {
                s.resize(saved.size, cx);
                s.set_collapsed(saved.collapsed, cx);
            });
        }
        self.navigate(route, window, cx);
    }
}
