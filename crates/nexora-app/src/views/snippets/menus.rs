//! The menus and dialogs of the snippets: a snippet, a category, the
//! filters, the order, the import and the export.

use gpui::{AppContext, Context, Entity, Pixels, Point, Window};
use nexora_core::{AppError, ErrorCode};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::i18n::t;
use nexora_widgets::IconName;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::toast::{ToastOptions, Toasts};

use super::import::{ImportDialog, Imported};
use super::state::Sort;
use super::{Next, Pick, SnippetsView, copy, failed, language_name, run};
use crate::sync::Shared;
use crate::views::projects::name_dialog::{NameDialog, NameSpec, Named};
use crate::views::share;
use nexora_snippets::{Library, Plan};

/// Longest name of a category, in characters.
const MAX_CATEGORY: usize = nexora_snippets::repository::MAX_CATEGORY;

fn item(id: &str, label: impl Into<Text>, icon: IconName) -> MenuItem {
    MenuItem::new(id.to_string(), label).icon(icon)
}

/// Changes categories in the background; a name already used is told so.
fn run_category(
    work: impl FnOnce() -> Result<(), AppError> + Send + 'static,
    cx: &mut Context<SnippetsView>,
) {
    let task = cx.background_spawn(async move { work() });
    cx.spawn(async move |_, cx| {
        if let Err(e) = task.await {
            cx.update(|cx| {
                if e.code() == ErrorCode::Conflict {
                    Toasts::error(msg!("snippets-categoryTaken"), ToastOptions::default(), cx);
                } else {
                    failed(&e, cx);
                }
            });
        }
    })
    .detach();
}

/// What is wrong with a file that cannot be imported.
fn import_error(error: &AppError) -> Msg {
    let params = error.params();
    if error.code() != ErrorCode::InvalidArgument {
        return Msg::error(error);
    }
    match (params.get("field").map(String::as_str), params.get("index")) {
        (Some("version"), _) => msg!("snippets-importVersion"),
        (Some("size"), _) => msg!("snippets-importSize"),
        (_, Some(index)) => msg!("snippets-importEntry", index = index.clone()),
        _ => msg!("snippets-importFormat"),
    }
}

impl SnippetsView {
    fn open_menu(
        menu: &Entity<Menu>,
        entries: Vec<MenuEntry>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(at, window, cx);
        });
    }

    pub(super) fn open_snippet_menu(
        &mut self,
        id: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(snippet) = self.of(&id) else {
            return;
        };
        let favorite = if snippet.favorite {
            msg!("snippets-unfavorite")
        } else {
            msg!("snippets-favorite")
        };
        let mut entries = vec![
            item("copy", msg!("snippets-copy"), IconName::Copy).into(),
            item("edit", msg!("snippets-edit"), IconName::Pencil).into(),
            item("duplicate", msg!("snippets-duplicate"), IconName::Plus).into(),
            MenuEntry::Separator,
            item("favorite", favorite, IconName::Star).into(),
            item("file", msg!("snippets-file"), IconName::Folder)
                .disabled(self.catalogue.categories.is_empty())
                .into(),
            MenuEntry::Separator,
            item("delete", msg!("snippets-delete"), IconName::Trash2)
                .danger()
                .into(),
        ];
        entries.splice(6..6, share::entries(&self.sync, Shared::Snippet, &id));
        self.target = id;
        self.menu_at = at;
        Self::open_menu(&self.snippet_menu, entries, at, window, cx);
    }

    pub(super) fn on_snippet_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = self.target.clone();
        let Some(snippet) = self.of(&id).cloned() else {
            return;
        };
        if share::chosen(&self.sync, Shared::Snippet, &id, &chosen.0, cx) {
            return;
        }
        match chosen.0.as_ref() {
            "copy" => copy(&self.snippets, &snippet, window, cx),
            "edit" => {
                let draft = self.draft_of(&id);
                self.go_next(Next::Edit(Some(id), draft), window, cx);
            }
            "duplicate" => {
                let mut draft = self.draft_of(&id);
                draft.title = t(&msg!("snippets-copyTitle", title = snippet.title), cx).to_string();
                self.go_next(Next::Edit(None, draft), window, cx);
            }
            "favorite" => self.set_favorite(&id, !snippet.favorite, cx),
            "file" => {
                let mut entries: Vec<MenuEntry> =
                    vec![item("", msg!("snippets-noCategory"), IconName::Inbox).into()];
                entries.extend(
                    self.catalogue
                        .categories
                        .iter()
                        .map(|c| item(&c.id, Text::data(c.name.clone()), IconName::Folder).into()),
                );
                self.pick = Pick::File;
                Self::open_menu(&self.pick_menu, entries, self.menu_at, window, cx);
            }
            _ => self.ask_delete(&id, window, cx),
        }
    }

    pub(super) fn open_category_menu(
        &mut self,
        id: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let all = &self.catalogue.categories;
        let place = all.iter().position(|c| c.id == id);
        let entries = vec![
            item("rename", msg!("snippets-rename"), IconName::Pencil).into(),
            item("up", msg!("snippets-moveUp"), IconName::ArrowUp)
                .disabled(place == Some(0))
                .into(),
            item("down", msg!("snippets-moveDown"), IconName::ArrowDown)
                .disabled(place.is_some_and(|i| i + 1 == all.len()))
                .into(),
            MenuEntry::Separator,
            item("delete", msg!("snippets-deleteCategory"), IconName::Trash2)
                .danger()
                .into(),
        ];
        self.target = id;
        Self::open_menu(&self.category_menu, entries, at, window, cx);
    }

    pub(super) fn on_category_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (id, snippets) = (self.target.clone(), self.snippets.clone());
        match chosen.0.as_ref() {
            "rename" => self.ask_category_name(id, window, cx),
            "up" => run(move || snippets.move_category(&id, true), cx),
            "down" => run(move || snippets.move_category(&id, false), cx),
            _ => self.ask_delete_category(id, window, cx),
        }
    }

    /// Only what the snippets have is offered.
    pub(super) fn open_filter(
        &mut self,
        pick: Pick,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let all = &self.catalogue.snippets;
        let (any, icon, current, choices): (Msg, IconName, _, Vec<(String, Text)>) = match pick {
            Pick::Language => (
                msg!("snippets-anyLanguage"),
                IconName::Code,
                &self.filters.language,
                nexora_snippets::LANGUAGES
                    .iter()
                    .filter(|(code, _)| all.iter().any(|s| s.language == *code))
                    .map(|(code, _)| ((*code).to_string(), language_name(code)))
                    .collect(),
            ),
            Pick::Project => (
                msg!("snippets-anyProject"),
                IconName::FolderGit2,
                &self.filters.project,
                self.catalogue
                    .projects
                    .iter()
                    .filter(|(id, _)| all.iter().any(|s| s.project_id.as_ref() == Some(id)))
                    .map(|(id, title)| (id.clone(), Text::data(title.clone())))
                    .collect(),
            ),
            Pick::Tag | Pick::File => (
                msg!("snippets-anyTag"),
                IconName::Tag,
                &self.filters.tag,
                self.catalogue
                    .tags
                    .iter()
                    .filter(|t| all.iter().any(|s| s.tags.iter().any(|g| g.id == t.tag.id)))
                    .map(|t| (t.tag.id.clone(), Text::data(t.tag.name.clone())))
                    .collect(),
            ),
        };
        let mark = |on: bool| if on { IconName::Check } else { icon };
        let mut entries: Vec<MenuEntry> = vec![item("", any, mark(current.is_none())).into()];
        entries.extend(
            choices
                .into_iter()
                .map(|(id, name)| item(&id, name, mark(current.as_ref() == Some(&id))).into()),
        );
        self.pick = pick;
        Self::open_menu(&self.pick_menu, entries, at, window, cx);
    }

    pub(super) fn on_pick_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = (!chosen.0.is_empty()).then(|| chosen.0.to_string());
        match self.pick {
            Pick::Language => self.filters.language = id,
            Pick::Tag => self.filters.tag = id,
            Pick::Project => self.filters.project = id,
            Pick::File => {
                let (snippets, target) = (self.snippets.clone(), self.target.clone());
                run(move || snippets.file(&target, id.as_deref()), cx);
                return;
            }
        }
        self.refresh(cx);
    }

    /// The names of the filters on.
    pub(super) fn filter_names(&self, _: &Context<Self>) -> Vec<Text> {
        let f = &self.filters;
        let tag = f.tag.as_ref().and_then(|id| {
            let found = self.catalogue.tags.iter().find(|t| t.tag.id == *id)?;
            Some(Text::data(found.tag.name.clone()))
        });
        let project = f.project.as_ref().and_then(|id| {
            let found = self.catalogue.projects.iter().find(|(p, _)| p == id)?;
            Some(Text::data(found.1.clone()))
        });
        f.language
            .as_ref()
            .map(|l| language_name(l))
            .into_iter()
            .chain(tag)
            .chain(project)
            .collect()
    }

    pub(super) fn open_page_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.state.sort;
        let mut entries: Vec<MenuEntry> = Sort::ALL
            .into_iter()
            .map(|sort| {
                let label = Msg::dynamic(nexora_i18n::msg_prefix!("snippets-sort-"), sort.as_str());
                let entry = MenuItem::new(sort.as_str(), label);
                if sort == current {
                    entry.icon(IconName::Check).into()
                } else {
                    entry.into()
                }
            })
            .collect();
        entries.push(MenuEntry::Separator);
        entries.push(item("import", msg!("snippets-import"), IconName::FolderOpen).into());
        entries.push(
            item("gists", msg!("snippets-importGists"), IconName::Download)
                .disabled(self.reading_gists || !self.github.connected())
                .into(),
        );
        entries.push(
            item("export", msg!("snippets-export"), IconName::Upload)
                .disabled(self.catalogue.snippets.is_empty())
                .into(),
        );
        Self::open_menu(&self.page_menu, entries, at, window, cx);
    }

    pub(super) fn on_page_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match chosen.0.as_ref() {
            "import" => Self::choose_import(cx),
            "gists" => self.read_gists(cx),
            "export" => self.export(cx),
            sort => {
                if let Some(sort) = Sort::parse(sort) {
                    self.state.sort = sort;
                    self.save_state();
                    self.refresh(cx);
                }
            }
        }
    }

    fn export(&self, cx: &mut Context<Self>) {
        let folder = std::path::PathBuf::from(crate::discovery::home_dir());
        let chosen = cx.prompt_for_new_path(&folder, Some("snippets.json"));
        let snippets = self.snippets.clone();
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(path))) = chosen.await else {
                return;
            };
            let result = cx.background_spawn(async move { snippets.export(&path) }).await;
            cx.update(|cx| match result {
                Ok(()) => {
                    Toasts::success(msg!("snippets-exported"), ToastOptions::default(), cx);
                }
                Err(e) => failed(&e, cx),
            });
        })
        .detach();
    }

    fn choose_import(cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t(&msg!("snippets-importChoose"), cx)),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            if let Some(path) = paths.into_iter().next() {
                let _ = this.update(cx, |this, cx| this.read_import(path, cx));
            }
        })
        .detach();
    }

    /// Reads a file, then shows what it would bring.
    pub(super) fn read_import(&self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        let name = path
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        let snippets = self.snippets.clone();
        let task = cx.background_spawn(async move { snippets.read_file(&path) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok((library, _)) if library.is_empty() => {
                    Toasts::info(msg!("snippets-importEmpty"), ToastOptions::default(), cx);
                }
                Ok((library, plan)) => this.ask_import(Text::data(name), library, plan, cx),
                Err(e) => {
                    Toasts::error(import_error(&e), ToastOptions::default(), cx);
                }
            });
        })
        .detach();
    }

    /// Shows what `library` would bring.
    fn ask_import(&self, from: Text, library: Library, plan: Plan, cx: &mut Context<Self>) {
        self.later(
            move |this, window, cx| {
                let snippets = this.snippets.clone();
                let dialog = cx.new(|cx| ImportDialog::new(snippets, from, library, plan, window, cx));
                let done = cx.subscribe(&dialog, |this: &mut Self, _, _: &Imported, cx| {
                    this.importing = None;
                    cx.notify();
                });
                this.importing = Some((dialog, done));
                cx.notify();
            },
            cx,
        );
    }

    /// Reads the gists of the account, then shows what they would bring.
    fn read_gists(&mut self, cx: &mut Context<Self>) {
        self.reading_gists = true;
        Toasts::info(msg!("snippets-gistsReading"), ToastOptions::default(), cx);
        let (github, snippets) = (self.github.clone(), self.snippets.clone());
        let task = cx.background_spawn(async move {
            github
                .gists_as_snippets()
                .and_then(|drafts| snippets.propose(drafts))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.reading_gists = false;
                match result {
                    Ok((library, plan, left_out)) => {
                        if left_out > 0 {
                            let some = msg!("snippets-gistsLeftOut", count = left_out);
                            Toasts::info(some, ToastOptions::default(), cx);
                        }
                        if library.is_empty() {
                            Toasts::info(msg!("snippets-gistsEmpty"), ToastOptions::default(), cx);
                        } else {
                            this.ask_import(msg!("snippets-gistsFrom").into(), library, plan, cx);
                        }
                    }
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
            });
        })
        .detach();
    }

    fn confirm(
        &mut self,
        spec: Confirmation,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let mut then = Some(then);
        let done = cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, window, cx| {
                this.dialog = None;
                if *outcome == ConfirmOutcome::Confirmed
                    && let Some(then) = then.take()
                {
                    then(this, window, cx);
                }
                cx.notify();
            },
        );
        self.dialog = Some((dialog, done));
        cx.notify();
    }

    pub(super) fn ask_give_up(&mut self, next: Next, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(msg!("snippets-giveUpTitle"), msg!("snippets-giveUp"));
        spec.description = Some(msg!("snippets-giveUpDescription").into());
        self.confirm(
            spec,
            move |this, window, cx| {
                if let Some((form, _)) = &this.form {
                    form.update(cx, |f, _| f.give_up());
                }
                this.go_next(next, window, cx);
            },
            window,
            cx,
        );
    }

    pub(super) fn ask_delete(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(snippet) = self.of(id) else {
            return;
        };
        let mut spec = Confirmation::new(
            msg!("snippets-deleteTitle", title = snippet.title.clone()),
            msg!("snippets-delete"),
        );
        spec.description = Some(msg!("snippets-deleteDescription").into());
        let id = id.to_string();
        self.confirm(
            spec,
            move |this, _, cx| {
                // Its form goes with it.
                let edited =
                    |f: &Entity<super::SnippetForm>, cx: &Context<Self>| f.read(cx).id() == Some(&id);
                let form = this.form.as_ref().map(|(f, _)| f.clone());
                if let Some(form) = form.filter(|f| edited(f, cx)) {
                    form.update(cx, |f, _| f.give_up());
                    this.form = None;
                }
                let snippets = this.snippets.clone();
                run(move || snippets.delete(&id), cx);
            },
            window,
            cx,
        );
    }

    fn category_spec(title: Msg, confirm: Msg) -> NameSpec {
        NameSpec {
            title,
            description: None,
            label: msg!("snippets-categoryName"),
            confirm,
            max: MAX_CATEGORY,
            note: None,
            option: None,
            check: None,
        }
    }

    pub(super) fn ask_category(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let spec = Self::category_spec(msg!("snippets-newCategory"), msg!("snippets-create"));
        let dialog = cx.new(|cx| NameDialog::new(spec, window, cx));
        let done = cx.subscribe(&dialog, |this: &mut Self, _, named: &Named, cx| {
            this.naming = None;
            if let Some(name) = named.0.clone() {
                let snippets = this.snippets.clone();
                run_category(move || snippets.create_category(&name).map(drop), cx);
            }
            cx.notify();
        });
        self.naming = Some((dialog, done));
        cx.notify();
    }

    fn ask_category_name(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(category) = self.catalogue.categories.iter().find(|c| c.id == id) else {
            return;
        };
        let name = category.name.clone();
        let spec = Self::category_spec(msg!("snippets-renameCategory"), msg!("snippets-renameConfirm"));
        let dialog = cx.new(|cx| NameDialog::new(spec, window, cx));
        dialog.update(cx, |d, cx| d.set_value(&name, window, cx));
        let done = cx.subscribe(&dialog, move |this: &mut Self, _, named: &Named, cx| {
            this.naming = None;
            if let Some(name) = named.0.clone() {
                let (snippets, id) = (this.snippets.clone(), id.clone());
                run_category(move || snippets.rename_category(&id, &name), cx);
            }
            cx.notify();
        });
        self.naming = Some((dialog, done));
        cx.notify();
    }

    fn ask_delete_category(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(category) = self.catalogue.categories.iter().find(|c| c.id == id) else {
            return;
        };
        let count = self
            .catalogue
            .snippets
            .iter()
            .filter(|s| s.category_id.as_ref() == Some(&id))
            .count();
        let mut spec = Confirmation::new(
            msg!("snippets-deleteCategoryTitle", name = category.name.clone()),
            msg!("snippets-deleteCategory"),
        );
        if count > 0 {
            spec.description = Some(msg!("snippets-deleteCategoryDescription", count = count).into());
        }
        self.confirm(
            spec,
            move |this, _, cx| {
                let snippets = this.snippets.clone();
                run(move || snippets.delete_category(&id), cx);
            },
            window,
            cx,
        );
    }
}
