//! The windows of NEXORA: the main one, and those that show a project or
//! some terminals apart. A project is shown by one window: asking for it
//! elsewhere brings that window to the front. Closing the main window
//! closes the others.

use std::sync::Arc;

use gpui::{App, Global, WindowHandle};
use nexora_i18n::msg;
use uuid::Uuid;

use crate::nav::{Page, Route};
use crate::shell::{Shell, ShellFiles};
use crate::startup::Services;
use crate::views::terminal::workspace::workspace;

/// What a window shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    /// Everything: the main window.
    Main,
    /// A project.
    Project(Uuid),
    /// The terminal tabs moved there.
    Terminals(u64),
}

#[derive(Default)]
struct Windows(Vec<(Scene, WindowHandle<Shell>)>);

impl Global for Windows {}

/// The window that shows `scene`, while it is open.
pub(crate) fn handle_of(scene: Scene, cx: &App) -> Option<WindowHandle<Shell>> {
    let windows = cx.try_global::<Windows>()?;
    let (_, handle) = windows.0.iter().find(|(s, _)| *s == scene)?;
    cx.windows()
        .iter()
        .any(|w| w.window_id() == handle.window_id())
        .then_some(*handle)
}

/// Where `route` is shown.
pub(crate) fn scene_of(route: Route, cx: &App) -> Scene {
    match route {
        Route::Project(id, _) if handle_of(Scene::Project(id), cx).is_some() => Scene::Project(id),
        _ => Scene::Main,
    }
}

/// `scene` is shown by `handle`.
pub(crate) fn register(scene: Scene, handle: WindowHandle<Shell>, cx: &mut App) {
    let windows = &mut cx.default_global::<Windows>().0;
    windows.retain(|(s, _)| *s != scene);
    windows.push((scene, handle));
}

/// The window of `scene` closed: what it showed goes back to the main one.
pub(crate) fn closed(scene: Scene, services: &Arc<Services>, cx: &mut App) {
    let windows = &mut cx.default_global::<Windows>().0;
    windows.retain(|(s, _)| *s != scene);
    match scene {
        Scene::Main => {
            let others = std::mem::take(windows);
            cx.defer(move |cx| {
                for (_, handle) in others {
                    let _ = handle.update(cx, |_, window, _| window.remove_window());
                }
            });
        }
        Scene::Project(id) => crate::views::files::FilesView::release(&id.to_string(), cx),
        Scene::Terminals(id) => workspace(services, cx).update(cx, |w, cx| w.bring_back(id, cx)),
    }
}

/// Runs `act` in the window `handle`, brought to the front, once the view
/// asking is done.
pub(crate) fn act(
    handle: WindowHandle<Shell>,
    cx: &mut App,
    act: impl FnOnce(&mut Shell, &mut gpui::Window, &mut gpui::Context<Shell>) + 'static,
) {
    cx.defer(move |cx| {
        let _ = handle.update(cx, |shell, window, cx| {
            if crate::startup::takes_focus() {
                window.activate_window();
            }
            act(shell, window, cx);
        });
    });
}

/// Brings the main window to the front, on a page or on files if some are
/// asked.
pub fn activate_main(route: Option<Route>, files: Vec<std::path::PathBuf>, cx: &mut App) {
    if let Some(main) = handle_of(Scene::Main, cx) {
        act(main, cx, move |shell, window, cx| {
            if let Some(route) = route {
                shell.navigate(route, window, cx);
            }
            if !files.is_empty() {
                shell.open_paths(files, window, cx);
            }
        });
    }
}

/// Shows a terminal in the window `id` it is in.
pub(crate) fn show_session(id: u64, session: String, cx: &mut App) {
    if let Some(handle) = handle_of(Scene::Terminals(id), cx) {
        act(handle, cx, move |shell, window, cx| {
            shell.show_terminal(&session, window, cx);
        });
    }
}

/// Shows a project in its own window.
pub(crate) fn open_project(services: Arc<Services>, id: Uuid, cx: &mut App) {
    cx.defer(move |cx| {
        if let Some(handle) = handle_of(Scene::Project(id), cx) {
            act(handle, cx, |_, _, _| {});
            return;
        }
        let Ok(project) = services.projects.repository().get(&id.to_string()) else {
            return;
        };
        // The main window lets it go first.
        if let Some(main) = handle_of(Scene::Main, cx) {
            let _ = main.update(cx, |shell, window, cx| {
                if matches!(shell.route(), Route::Project(shown, _) if shown == id) {
                    shell.navigate(Route::of(Page::Projects), window, cx);
                }
            });
        }
        crate::views::files::FilesView::release(&id.to_string(), cx);
        let title = msg!("shell-window-title", name = project.title().to_string());
        open(services, Scene::Project(id), &title, cx);
    });
}

/// Moves a tab of terminals to its own window.
pub(crate) fn open_terminals(services: Arc<Services>, tab: String, cx: &mut App) {
    cx.defer(move |cx| {
        let moved = workspace(&services, cx).update(cx, |w, cx| w.move_out(&tab, cx));
        let Some((id, name)) = moved else { return };
        let title = msg!("shell-window-title", name = name);
        open(services, Scene::Terminals(id), &title, cx);
    });
}

fn open(services: Arc<Services>, scene: Scene, title: &nexora_i18n::Msg, cx: &mut App) {
    let title = nexora_ui::i18n::t(title, cx);
    let files = ShellFiles {
        window: services.paths.window_state_file(),
        layout: services.paths.layout_file(),
    };
    let kept = services.clone();
    let focus = crate::startup::takes_focus();
    let opening = nexora_ui::window::open_secondary(title, focus, cx, move |window, cx| {
        gpui::AppContext::new(cx, |cx| Shell::apart(services, files, scene, window, cx))
    });
    cx.spawn(async move |cx| {
        if opening.await.is_none() {
            cx.update(|cx| closed(scene, &kept, cx));
        }
    })
    .detach();
}
