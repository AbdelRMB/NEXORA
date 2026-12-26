//! The editor of the sidebar: any file or folder of the computer, without
//! making a project of it.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, div, px,
};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::i18n::t;
use nexora_widgets::feedback::EmptyState;
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use super::files::FilesView;
use crate::folders::OpenFolder;
use crate::nav::Page;
use crate::startup::Services;

/// The start of the entries of the menu that show a folder.
const SHOW: &str = "show:";

/// The page *Editor*.
pub struct EditorPage {
    services: Arc<Services>,
    /// The folder shown and its files.
    shown: Option<(OpenFolder, Entity<FilesView>)>,
    menu: Entity<Menu>,
    _menu: Subscription,
}

impl std::fmt::Debug for EditorPage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EditorPage").finish_non_exhaustive()
    }
}

/// Asks for files or a folder, then opens them.
fn choose(folder: bool, window: &mut Window, cx: &mut Context<EditorPage>) {
    if let Some(path) = crate::startup::e2e_pick() {
        crate::shell::open_paths(vec![path], window, cx);
        return;
    }
    let prompt = if folder {
        msg!("files-page-openFolder")
    } else {
        msg!("files-page-openFile")
    };
    let chosen = cx.prompt_for_paths(gpui::PathPromptOptions {
        files: !folder,
        directories: folder,
        multiple: !folder,
        prompt: Some(t(&prompt, cx)),
    });
    cx.spawn_in(window, async move |_, cx| {
        if let Ok(Ok(Some(paths))) = chosen.await {
            let _ = cx.update(|window, cx| crate::shell::open_paths(paths, window, cx));
        }
    })
    .detach();
}

impl EditorPage {
    /// The page, on the last folder used.
    pub fn new(services: Arc<Services>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let menu = cx.new(|cx| Menu::new(msg!("files-page-folders"), Vec::new(), cx));
        let subscription = cx.subscribe_in(&menu, window, Self::on_menu);
        let mut page = Self {
            services,
            shown: None,
            menu,
            _menu: subscription,
        };
        page.show_last(window, cx);
        page
    }

    /// The files of the folder shown.
    #[must_use]
    pub fn files_view(&self) -> Option<Entity<FilesView>> {
        self.shown.as_ref().map(|(_, files)| files.clone())
    }

    fn show_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shown = None;
        if let Some(last) = self.services.files.folders().list().first() {
            self.show(&last.id.clone(), None, window, cx);
        }
        cx.notify();
    }

    /// Shows an open folder, and one of its files.
    pub(crate) fn show(&mut self, id: &str, file: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        if self.shown.as_ref().is_none_or(|(f, _)| f.id != id) {
            let known = self.services.files.folders().list();
            let Some(folder) = known.into_iter().find(|f| f.id == id) else {
                return;
            };
            let files = FilesView::kept(folder.id.clone(), &self.services, window, cx);
            self.shown = Some((folder, files));
        }
        if let (Some(file), Some((_, files))) = (file, &self.shown) {
            files.update(cx, |f, cx| f.open_file(file, None, window, cx));
        }
        cx.notify();
    }

    fn open_menu(&mut self, at: gpui::Point<gpui::Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let known = self.services.files.folders().list();
        let shown = self.shown.as_ref().map(|(f, _)| f.id.clone());
        let mut entries: Vec<MenuEntry> = known
            .iter()
            .map(|folder| {
                let name = folder.name();
                // Two folders of the same name: where each one is.
                let twice = known.iter().filter(|f| f.name() == name).count() > 1;
                let label = if twice { folder.path.clone() } else { name };
                let icon = if shown.as_ref() == Some(&folder.id) {
                    IconName::FolderOpen
                } else {
                    IconName::Folder
                };
                MenuItem::new(format!("{SHOW}{}", folder.id), Text::data(label))
                    .icon(icon)
                    .into()
            })
            .collect();
        entries.push(MenuEntry::Separator);
        entries.push(
            MenuItem::new("close", msg!("files-page-close"))
                .icon(IconName::X)
                .into(),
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
        if let Some(id) = chosen.0.strip_prefix(SHOW) {
            let folders = self.services.files.folders();
            if let Some(path) = folders.path(id)
                && let Err(e) = folders.open(&PathBuf::from(path))
            {
                tracing::warn!(error = %e, "the folders open are not kept");
            }
            self.show(id, None, window, cx);
        } else {
            self.close(window, cx);
        }
    }

    /// Closes the folder shown; not while something is not saved in it.
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((folder, files)) = &self.shown else {
            return;
        };
        if files.read(cx).unsaved(cx) > 0 {
            Toasts::info(msg!("files-page-unsaved"), ToastOptions::default(), cx);
            return;
        }
        if let Err(e) = self.services.files.folders().close(&folder.id) {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
            return;
        }
        FilesView::forget(&folder.id, &self.services.paths.data, cx);
        self.show_last(window, cx);
    }

    fn open_buttons(primary: bool, cx: &mut Context<Self>) -> [Button; 2] {
        let file = if primary {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Secondary
        };
        [
            Button::new("editor-open-file", msg!("files-page-openFile"))
                .size(ButtonSize::Sm)
                .variant(file)
                .icon(IconName::File)
                .on_click(cx.listener(|_, _, window, cx| choose(false, window, cx))),
            Button::new("editor-open-folder", msg!("files-page-openFolder"))
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Secondary)
                .icon(IconName::FolderOpen)
                .on_click(cx.listener(|_, _, window, cx| choose(true, window, cx))),
        ]
    }
}

impl Render for EditorPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = ViewHeader::new(Page::Editor.icon(), Page::Editor.label());
        let (header, content) = if let Some((folder, files)) = &self.shown {
            let (folder, files) = (folder.clone(), files.clone());
            let [file, other] = Self::open_buttons(false, cx);
            let header = header
                .description(Text::data(folder.path.clone()))
                .action(
                    Button::new("editor-folders", Text::data(folder.name()))
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .icon(IconName::ChevronDown)
                        .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                            this.open_menu(e.position(), window, cx);
                        })),
                )
                .action(file)
                .action(other);
            (header, files.into_any_element())
        } else {
            let buttons = div().flex().gap(px(8.0)).children(Self::open_buttons(true, cx));
            let empty = EmptyState::new(Page::Editor.icon(), msg!("files-page-empty"))
                .description(msg!("files-page-emptyHint"))
                .action(buttons);
            (header, empty.into_any_element())
        };
        div()
            .id("editor-page")
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            // Files and folders dropped from the Explorer, where no tree
            // takes them.
            .on_drop(cx.listener(|_, paths: &gpui::ExternalPaths, window, cx| {
                crate::shell::open_paths(nexora_ui::dnd::dropped_paths(paths), window, cx);
            }))
            .child(header)
            .child(div().flex_1().min_h_0().child(content))
            .child(self.menu.clone())
    }
}
