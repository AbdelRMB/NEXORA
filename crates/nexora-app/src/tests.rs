//! Interface tests of the shell, without a visible window: elements are
//! found by role and accessible name, driven by clicks and keys.

use std::sync::Arc;

use gpui::{Entity, Role, TestAppContext, VisualTestContext};
use nexora_core::SystemClock;
use nexora_i18n::Lang;
use nexora_settings::{MemoryStore, Registry, definitions};
use nexora_ui::testing::{self, Tree};
use nexora_ui::theme::Theme;

use crate::layout::Layout;
use crate::nav::{Page, Route};
use crate::shell::Shell;

struct Fixture<'a> {
    shell: Entity<Shell>,
    cx: &'a mut VisualTestContext,
    layout_file: std::path::PathBuf,
    _dir: tempfile::TempDir,
}

fn open(cx: &mut TestAppContext) -> Fixture<'_> {
    let dir = tempfile::tempdir().unwrap();
    let layout_file = dir.path().join("layout.json");
    let settings = Arc::new(
        Registry::new(
            definitions::all(),
            Box::new(MemoryStore::default()),
            None,
            Arc::new(SystemClock),
        )
        .unwrap(),
    );
    cx.update(|cx| {
        cx.set_global(Theme::default());
        nexora_ui::i18n::set_language(Lang::En, cx);
    });
    let file = layout_file.clone();
    let (shell, cx) =
        cx.add_window_view(move |window, cx| Shell::new(settings.clone(), file.clone(), window, cx));
    cx.run_until_parked();
    Fixture {
        shell,
        cx,
        layout_file,
        _dir: dir,
    }
}

#[gpui::test]
fn the_sidebar_opens_a_page_and_the_route_is_saved(cx: &mut TestAppContext) {
    let f = open(cx);
    assert!(testing::click(f.cx, Role::Link, "Tasks"));
    f.cx.run_until_parked();
    assert_eq!(f.shell.read_with(f.cx, |s, _| s.route()), Route::of(Page::Tasks));
    assert_eq!(Layout::load(&f.layout_file).route(), Route::of(Page::Tasks));
}

#[gpui::test]
fn the_palette_finds_and_runs_a_command(cx: &mut TestAppContext) {
    let f = open(cx);
    testing::keys(f.cx, "ctrl-k");
    assert!(
        Tree::capture(f.cx)
            .find(Role::Dialog, "Command palette")
            .is_some()
    );
    f.cx.simulate_input("notes");
    let options = Tree::capture(f.cx).names(Role::ListBoxOption);
    assert_eq!(options.first().map(String::as_str), Some("Notes"));
    testing::keys(f.cx, "enter");
    f.cx.run_until_parked();
    assert_eq!(f.shell.read_with(f.cx, |s, _| s.route()), Route::of(Page::Notes));
    assert!(
        Tree::capture(f.cx)
            .find(Role::Dialog, "Command palette")
            .is_none()
    );
}

#[gpui::test]
fn shortcuts_toggle_the_panels_and_go_back(cx: &mut TestAppContext) {
    let f = open(cx);
    assert!(Tree::capture(f.cx).find(Role::Region, "Terminals").is_none());
    testing::keys(f.cx, "ctrl-j");
    assert!(Tree::capture(f.cx).find(Role::Region, "Terminals").is_some());
    // Clicks rather than Ctrl+digit: digits depend on the keyboard layout
    // of the machine running the tests.
    assert!(testing::click(f.cx, Role::Link, "Tasks"));
    assert!(testing::click(f.cx, Role::Link, "Notes"));
    testing::keys(f.cx, "alt-left");
    assert_eq!(f.shell.read_with(f.cx, |s, _| s.route()), Route::of(Page::Tasks));
    f.cx.run_until_parked();
    assert!(!Layout::load(&f.layout_file).bottom.collapsed);
}

#[gpui::test]
fn the_sidebar_can_be_customised_but_settings_stay(cx: &mut TestAppContext) {
    let f = open(cx);
    f.shell.update_in(f.cx, |s, window, cx| {
        s.run(crate::commands::Action::CustomizeSidebar, window, cx);
    });
    let tree = Tree::capture(f.cx);
    assert!(tree.find(Role::Dialog, "Customize sidebar").is_some());
    assert!(testing::click(f.cx, Role::Switch, "Tasks"));
    let links = Tree::capture(f.cx).names(Role::Link);
    assert!(!links.contains(&"Tasks".to_string()), "{links:?}");
    assert!(links.contains(&"Settings".to_string()));
    assert!(testing::click(f.cx, Role::Button, "Reset"));
    assert!(
        Tree::capture(f.cx)
            .names(Role::Link)
            .contains(&"Tasks".to_string())
    );
    assert!(testing::click(f.cx, Role::Button, "Done"));
    assert!(
        Tree::capture(f.cx)
            .find(Role::Dialog, "Customize sidebar")
            .is_none()
    );
}

#[gpui::test]
fn the_dashboard_opens_the_palette(cx: &mut TestAppContext) {
    let f = open(cx);
    assert_eq!(f.shell.read_with(f.cx, |s, _| s.route()), Route::of(Page::Dashboard));
    assert!(testing::click(f.cx, Role::Button, "Open command palette"));
    assert!(Tree::capture(f.cx).find(Role::Dialog, "Command palette").is_some());
    testing::keys(f.cx, "escape");
    assert!(Tree::capture(f.cx).find(Role::Dialog, "Command palette").is_none());
}
