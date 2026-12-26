//! Interface tests of the shell, without a visible window: elements are
//! found by role and accessible name, driven by clicks and keys.

use std::sync::Arc;

use gpui::{AppContext as _, Entity, Role, TestAppContext, VisualTestContext};
use nexora_i18n::Lang;
use nexora_platform::paths::AppPaths;
use nexora_ui::testing::{self, Tree};
use nexora_ui::theme::Theme;

use crate::layout::Layout;
use crate::nav::{Page, ProjectTab, Route, SettingsSection};
use crate::shell::{Shell, ShellFiles};

struct Fixture<'a> {
    shell: Entity<Shell>,
    services: Arc<crate::startup::Services>,
    cx: &'a mut VisualTestContext,
    layout_file: std::path::PathBuf,
    _dir: tempfile::TempDir,
}

/// The shell with the events of the services, as in the application.
fn open_live(cx: &mut TestAppContext) -> Fixture<'_> {
    open_with(cx, true)
}

fn open(cx: &mut TestAppContext) -> Fixture<'_> {
    open_with(cx, false)
}

fn open_with(cx: &mut TestAppContext, live: bool) -> Fixture<'_> {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_string_lossy().into_owned();
    let paths = AppPaths::resolve(|key| (key == "NEXORA_DATA_DIR").then(|| root.clone())).unwrap();
    let files = ShellFiles {
        window: paths.window_state_file(),
        layout: paths.layout_file(),
    };
    let layout_file = files.layout.clone();
    let services = Arc::new(crate::startup::start(paths).unwrap());
    cx.update(|cx| {
        if live {
            nexora_ui::state::BusBridge::install(&services.bus, cx);
        }
        cx.set_global(Theme::default());
        nexora_ui::i18n::set_language(Lang::En, cx);
    });
    let (shell, cx) = cx.add_window_view({
        let services = services.clone();
        move |window, cx| Shell::new(services.clone(), files.clone(), window, cx)
    });
    cx.run_until_parked();
    Fixture {
        shell,
        services,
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
    f.cx.executor()
        .advance_clock(std::time::Duration::from_millis(100));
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
fn the_palette_filters_by_prefix_and_remembers_choices(cx: &mut TestAppContext) {
    let f = open(cx);
    testing::keys(f.cx, "ctrl-k");
    f.cx.simulate_input("f:main");
    f.cx.executor()
        .advance_clock(std::time::Duration::from_millis(100));
    assert_eq!(Tree::capture(f.cx).names(Role::ListBoxOption).len(), 0);
    assert!(testing::click(f.cx, Role::Button, "Commands"));
    let options = Tree::capture(f.cx).names(Role::ListBoxOption);
    assert_ne!(options.len(), 0);
    testing::keys(f.cx, "escape");
    testing::keys(f.cx, "ctrl-k");
    f.cx.simulate_input(">terminals");
    testing::keys(f.cx, "enter");
    assert_eq!(
        f.shell.read_with(f.cx, |s, _| s.route()),
        Route::of(Page::Terminals)
    );
    // The choice comes first among the recent ones at the next opening.
    testing::keys(f.cx, "ctrl-k");
    f.cx.run_until_parked();
    let options = Tree::capture(f.cx).names(Role::ListBoxOption);
    assert_eq!(options.first().map(String::as_str), Some("Terminals"));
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
fn the_dashboard_widgets_are_removed_and_restored(cx: &mut TestAppContext) {
    let f = open(cx);
    // Two widgets, so that both fit in the test window.
    let file = crate::views::dashboard::layout::file(&f.services.paths.data);
    std::fs::write(
        &file,
        r#"{"widgets":[{"kind":"build","span":6,"rows":1},{"kind":"favorites","span":6,"rows":1}]}"#,
    )
    .unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::of(Page::Projects), window, cx);
        s.navigate(Route::of(Page::Dashboard), window, cx);
    });
    // The sidebar has a group of its own.
    let widgets = |cx: &mut VisualTestContext| {
        let mut names = Tree::capture(cx).names(Role::Group);
        names.retain(|n| n != "Coming soon");
        names
    };
    assert_eq!(widgets(f.cx), ["This build", "Favorites"]);
    assert!(testing::click(f.cx, Role::Button, "Customize"));
    assert!(testing::click(f.cx, Role::Button, "Remove the widget"));
    assert_eq!(widgets(f.cx), ["This build"]);
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(!saved.contains("favorites"));
    // From the gallery, then from the layouts.
    assert!(testing::click(f.cx, Role::Button, "Add a widget"));
    assert!(testing::click(f.cx, Role::Button, "GitHub activity"));
    assert_eq!(widgets(f.cx), ["This build", "GitHub activity", "Widgets"]);
    assert!(testing::click(f.cx, Role::Button, "Close the gallery"));
    assert!(testing::click(f.cx, Role::Button, "Layouts"));
    assert!(testing::click(f.cx, Role::MenuItem, "Project management"));
    assert!(widgets(f.cx).contains(&"Pinned notes".to_string()));
    assert!(testing::click(f.cx, Role::Button, "Undo"));
    assert_eq!(widgets(f.cx), ["This build", "GitHub activity"]);
    assert!(testing::click(f.cx, Role::Button, "Layouts"));
    assert!(testing::click(f.cx, Role::MenuItem, "Default layout"));
    assert!(widgets(f.cx).contains(&"Recent projects".to_string()));
    assert!(testing::click(f.cx, Role::Button, "Done"));
    assert!(Tree::capture(f.cx).find(Role::Button, "Customize").is_some());
}

#[gpui::test]
fn the_dashboard_opens_the_palette(cx: &mut TestAppContext) {
    let f = open(cx);
    assert_eq!(
        f.shell.read_with(f.cx, |s, _| s.route()),
        Route::of(Page::Dashboard)
    );
    assert!(testing::click(f.cx, Role::Button, "Open command palette"));
    assert!(
        Tree::capture(f.cx)
            .find(Role::Dialog, "Command palette")
            .is_some()
    );
    testing::keys(f.cx, "escape");
    assert!(
        Tree::capture(f.cx)
            .find(Role::Dialog, "Command palette")
            .is_none()
    );
}

fn setting(f: &mut Fixture<'_>, key: &str) -> String {
    f.shell.read_with(f.cx, |s, _| s.services().settings.string(key))
}

#[gpui::test]
fn the_appearance_settings_change_the_theme_and_accent(cx: &mut TestAppContext) {
    let mut f = open(cx);
    assert!(testing::click(f.cx, Role::Link, "Settings"));
    assert!(testing::click(f.cx, Role::Link, "Appearance"));
    assert_eq!(
        f.shell.read_with(f.cx, |s, _| s.route()),
        Route::Settings(SettingsSection::Appearance)
    );
    assert!(testing::click(f.cx, Role::RadioButton, "Light"));
    assert_eq!(setting(&mut f, nexora_settings::definitions::THEME), "light");
    assert!(testing::click(f.cx, Role::RadioButton, "Teal"));
    assert_eq!(setting(&mut f, nexora_settings::definitions::ACCENT), "#0f766e");
}

#[gpui::test]
fn the_settings_are_searched_and_drawn_from_the_registry(cx: &mut TestAppContext) {
    let f = open(cx);
    assert!(testing::click(f.cx, Role::Link, "Settings"));
    assert!(testing::click(f.cx, Role::TextInput, "Search the settings"));
    f.cx.simulate_input("pull strategy");
    f.cx.run_until_parked();
    let tree = Tree::capture(f.cx);
    assert_eq!(
        tree.names(Role::Button)
            .iter()
            .filter(|n| *n == "Open the section")
            .count(),
        1
    );
    assert!(testing::click(f.cx, Role::Button, "Open the section"));
    f.cx.run_until_parked();
    assert_eq!(
        f.shell.read_with(f.cx, |s, _| s.route()),
        Route::Settings(SettingsSection::Git)
    );
    assert!(testing::click(f.cx, Role::Switch, "Fetch automatically"));
    assert!(f.shell.read_with(f.cx, |s, _| {
        s.services()
            .settings
            .bool(nexora_settings::definitions::GIT_AUTO_FETCH)
    }));
    assert!(testing::click(f.cx, Role::Button, "Reset to default"));
    assert!(!f.shell.read_with(f.cx, |s, _| {
        s.services()
            .settings
            .bool(nexora_settings::definitions::GIT_AUTO_FETCH)
    }));
}

#[gpui::test]
fn a_backup_is_made_from_the_storage_settings(cx: &mut TestAppContext) {
    let f = open(cx);
    // The list of the backups ends the page.
    f.cx.simulate_resize(gpui::size(gpui::px(1500.0), gpui::px(2000.0)));
    assert!(testing::click(f.cx, Role::Link, "Settings"));
    f.cx.run_until_parked();
    assert!(testing::click(f.cx, Role::Link, "Storage"));
    f.cx.run_until_parked();
    assert_eq!(Tree::capture(f.cx).names(Role::ListItem), Vec::<String>::new());
    assert!(testing::click(f.cx, Role::Button, "Back up now"));
    f.cx.run_until_parked();
    assert_eq!(
        Tree::capture(f.cx)
            .names(Role::Button)
            .iter()
            .filter(|n| *n == "Restore")
            .count(),
        1
    );
}

#[gpui::test]
fn the_status_bar_shows_and_cancels_the_running_jobs(cx: &mut TestAppContext) {
    let f = open(cx);
    let jobs = f.shell.read_with(f.cx, |s, _| s.services().jobs.clone());
    let indicator = f.shell.read_with(f.cx, |s, _| s.jobs.clone());
    assert!(
        Tree::capture(f.cx)
            .find(Role::Button, "1 background task")
            .is_none()
    );
    jobs.submit(nexora_jobs::Spec::new("discovery.scan", "all", 0, |job| {
        while !job.is_cancelled() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        Ok(())
    }))
    .unwrap();
    indicator.update(f.cx, crate::jobs::JobsIndicator::refresh);
    assert!(testing::click(f.cx, Role::Button, "1 background task"));
    assert!(
        Tree::capture(f.cx)
            .find(Role::Dialog, "Background tasks")
            .is_some()
    );
    assert!(testing::click(f.cx, Role::Button, "Cancel"));
    for _ in 0..400 {
        if jobs.list().is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    indicator.update(f.cx, crate::jobs::JobsIndicator::refresh);
    f.cx.run_until_parked();
    assert!(
        Tree::capture(f.cx)
            .find(Role::Button, "1 background task")
            .is_none()
    );
}

/// Runs git in a test repository.
fn git(dir: &std::path::Path, args: &[&str]) {
    let cmd = nexora_process::Cmd::new("git")
        .args(args.iter().copied())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .dir(dir.display().to_string());
    nexora_process::Runner::new().run(cmd).unwrap();
}

#[gpui::test]
fn the_git_tab_shows_the_changes_and_stages_them(cx: &mut TestAppContext) {
    if nexora_process::Runner::new().look_path("git").is_err() {
        return;
    }
    let f = open(cx);
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    git(repo.path(), &["config", "core.autocrlf", "false"]);
    std::fs::write(repo.path().join("a.txt"), "one\n").unwrap();
    let id = f
        .services
        .discovery
        .service()
        .add_project(&repo.path().display().to_string())
        .unwrap();
    let uuid = uuid::Uuid::parse_str(&id).unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Project(uuid, ProjectTab::Git), window, cx);
    });
    f.cx.run_until_parked();
    f.cx.executor().advance_clock(std::time::Duration::from_secs(1));
    f.cx.run_until_parked();
    let tree = Tree::capture(f.cx);
    assert!(
        tree.find(Role::Button, "Commit to main").is_some(),
        "{:?}",
        tree.names(Role::Button)
    );
    assert!(testing::click(f.cx, Role::Button, "Stage every change"));
    f.cx.run_until_parked();
    f.cx.executor().advance_clock(std::time::Duration::from_secs(1));
    f.cx.run_until_parked();
    let status = f.services.git.status(&id).unwrap();
    assert_eq!(status.counts().staged, 1);
}

#[gpui::test]
fn a_block_of_the_editor_margin_is_staged_alone(cx: &mut TestAppContext) {
    if nexora_process::Runner::new().look_path("git").is_err() {
        return;
    }
    let f = open(cx);
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    git(dir, &["config", "core.autocrlf", "false"]);
    let lines: Vec<String> = (1..=20).map(|i| format!("line {i}")).collect();
    std::fs::write(dir.join("a.txt"), lines.join("\n") + "\n").unwrap();
    git(dir, &["add", "a.txt"]);
    git(dir, &["commit", "-q", "-m", "first"]);
    // Two blocks far apart: line 2 changed, line 18 removed.
    let mut changed = lines.clone();
    changed[1] = "line two".into();
    changed.remove(17);
    std::fs::write(dir.join("a.txt"), changed.join("\n") + "\n").unwrap();
    let id = f
        .services
        .discovery
        .service()
        .add_project(&dir.display().to_string())
        .unwrap();
    let files = &f.services.files;
    assert_eq!(
        files.stage_lines(&id, "a.txt", 5..6).unwrap_err().code(),
        nexora_core::ErrorCode::InvalidArgument
    );
    files.stage_lines(&id, "a.txt", 1..2).unwrap();
    let staged = std::process::Command::new("git")
        .args(["diff", "--cached", "-U0"])
        .current_dir(dir)
        .output()
        .unwrap();
    let staged = String::from_utf8_lossy(&staged.stdout);
    assert!(
        staged.contains("+line two") && !staged.contains("-line 18"),
        "{staged}"
    );
    // The removed line: an empty range where it was.
    files.stage_lines(&id, "a.txt", 17..17).unwrap();
    let unstaged = std::process::Command::new("git")
        .args(["diff"])
        .current_dir(dir)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&unstaged.stdout), "");
}

#[gpui::test]
fn one_line_of_a_file_is_staged_from_its_diff(cx: &mut TestAppContext) {
    if nexora_process::Runner::new().look_path("git").is_err() {
        return;
    }
    let f = open(cx);
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    git(dir, &["config", "core.autocrlf", "false"]);
    std::fs::write(dir.join("a.txt"), "one\n").unwrap();
    git(dir, &["add", "a.txt"]);
    git(dir, &["commit", "-q", "-m", "first"]);
    std::fs::write(dir.join("a.txt"), "one\ntwo\nthree\n").unwrap();
    let id = f
        .services
        .discovery
        .service()
        .add_project(&dir.display().to_string())
        .unwrap();
    let uuid = uuid::Uuid::parse_str(&id).unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Project(uuid, ProjectTab::Git), window, cx);
    });
    let settle = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
    };
    settle(f.cx);
    assert!(testing::click(f.cx, Role::ListItem, "a.txt"));
    settle(f.cx);
    assert!(testing::click(f.cx, Role::CheckBox, "Added line 3"));
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Button, "Stage the lines"));
    settle(f.cx);
    let staged = nexora_git::DiffOptions {
        path: "a.txt".into(),
        side: nexora_git::DiffSide::Staged,
        ..Default::default()
    };
    let lines = |o| {
        let file = f.services.git.diff(&id, o).unwrap().file;
        let added = file.hunks.into_iter().flat_map(|h| h.lines);
        added
            .filter(|l| l.kind == nexora_git::LineKind::Added)
            .map(|l| l.text)
            .collect::<Vec<_>>()
    };
    assert_eq!(lines(&staged), ["three"]);
    // The rest goes with the button of the block.
    assert!(testing::click(f.cx, Role::Button, "Stage this block"));
    settle(f.cx);
    assert_eq!(lines(&staged), ["two", "three"]);
}

#[gpui::test]
fn the_repositories_table_lists_the_repositories(cx: &mut TestAppContext) {
    if nexora_process::Runner::new().look_path("git").is_err() {
        return;
    }
    let f = open(cx);
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    f.services
        .discovery
        .service()
        .add_project(&repo.path().display().to_string())
        .unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Repositories, window, cx);
    });
    f.cx.run_until_parked();
    let tree = Tree::capture(f.cx);
    assert!(
        tree.find(Role::Button, "Fetch").is_some(),
        "{:?}",
        tree.names(Role::Button)
    );
    assert!(tree.find(Role::Button, "Modified").is_some());
    assert_eq!(f.shell.read_with(f.cx, |s, _| s.route()), Route::Repositories);
}

#[gpui::test]
fn the_rows_of_the_changes_do_not_overlap(cx: &mut TestAppContext) {
    if nexora_process::Runner::new().look_path("git").is_err() {
        return;
    }
    let f = open(cx);
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    std::fs::write(repo.path().join("a.txt"), "a\n").unwrap();
    std::fs::write(repo.path().join("b.txt"), "b\n").unwrap();
    let id = f
        .services
        .discovery
        .service()
        .add_project(&repo.path().display().to_string())
        .unwrap();
    let uuid = uuid::Uuid::parse_str(&id).unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Project(uuid, ProjectTab::Git), window, cx);
    });
    f.cx.run_until_parked();
    f.cx.executor().advance_clock(std::time::Duration::from_secs(1));
    // Two frames: the list measures its rows again on the second one.
    Tree::capture(f.cx);
    Tree::capture(f.cx);
    let a = testing::bounds(f.cx, Role::Button, "Stage a.txt").expect("a.txt shown");
    let b = testing::bounds(f.cx, Role::Button, "Stage b.txt").expect("b.txt shown");
    assert!(
        (a.origin.y - b.origin.y).abs() >= a.size.height,
        "rows overlap: {a:?} {b:?}"
    );
}

#[gpui::test]
fn the_github_settings_open_the_connection_dialog(cx: &mut TestAppContext) {
    let f = open(cx);
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Settings(SettingsSection::GitHub), window, cx);
    });
    f.cx.run_until_parked();
    assert!(
        testing::click(f.cx, Role::Button, "Connect to GitHub"),
        "{:?}",
        Tree::capture(f.cx).names(Role::Button)
    );
    f.cx.run_until_parked();
    let tree = Tree::capture(f.cx);
    // Only the browser connects; without the identifier of the OAuth App
    // in the build, the dialog says so. A token is never asked.
    if crate::github::CLIENT_ID.is_empty() {
        assert!(
            tree.find(Role::Alert, "This version of NEXORA cannot connect to GitHub.")
                .is_some()
        );
    } else {
        assert!(
            tree.find(Role::Button, "Get a code").is_some(),
            "{:?}",
            tree.names(Role::Button)
        );
    }
    assert!(tree.find(Role::TextInput, "Personal access token").is_none());
    assert!(
        tree.find(Role::Link, "GitHub API: 0 / 0 requests left").is_none(),
        "no account"
    );
}

#[gpui::test]
fn the_current_repository_shows_its_details_or_offers_to_publish(cx: &mut TestAppContext) {
    if nexora_process::Runner::new().look_path("git").is_err() {
        return;
    }
    let f = open(cx);
    let linked = tempfile::tempdir().unwrap();
    git(linked.path(), &["init", "-q", "-b", "main"]);
    git(
        linked.path(),
        &["remote", "add", "origin", "https://github.com/octo/demo.git"],
    );
    let local = tempfile::tempdir().unwrap();
    git(local.path(), &["init", "-q", "-b", "main"]);
    let service = f.services.discovery.service();
    let linked_id = service.add_project(&linked.path().display().to_string()).unwrap();
    let local_id = service.add_project(&local.path().display().to_string()).unwrap();
    let show = |cx: &mut VisualTestContext, id: &str| {
        // The section opens on the repository shown last.
        std::fs::write(f.services.paths.data.join("github-repository"), id).unwrap();
        for page in [Page::Dashboard, Page::GitHub] {
            f.shell.update_in(cx, |s, window, cx| {
                s.navigate(Route::Page(page), window, cx);
            });
            cx.run_until_parked();
        }
        cx.executor().advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
    };
    show(f.cx, &linked_id);
    assert!(testing::click(f.cx, Role::Button, "Repository"));
    f.cx.run_until_parked();
    assert!(testing::click(f.cx, Role::MenuItem, "Repository details"));
    f.cx.run_until_parked();
    let tree = Tree::capture(f.cx);
    assert!(
        tree.find(Role::Button, "Show on GitHub").is_some(),
        "{:?}",
        tree.names(Role::Button)
    );
    assert!(
        tree.find(Role::Button, "Connect to GitHub").is_some(),
        "no account yet"
    );
    // A repository that is only on this computer is listed, to publish it.
    show(f.cx, &local_id);
    assert!(testing::click(f.cx, Role::Button, "Publish repository"));
    f.cx.run_until_parked();
    let tree = Tree::capture(f.cx);
    assert!(
        tree.find(Role::Button, "Connect to GitHub").is_some(),
        "{:?}",
        tree.names(Role::Button)
    );
    assert!(testing::click(f.cx, Role::Button, "Back to the changes"));
    f.cx.run_until_parked();
    assert!(
        Tree::capture(f.cx).find(Role::Tab, "History").is_some()
            || testing::bounds(f.cx, Role::Button, "Commit to main").is_some()
    );
}

#[gpui::test]
fn the_github_page_lists_the_repositories_linked_to_github(cx: &mut TestAppContext) {
    if nexora_process::Runner::new().look_path("git").is_err() {
        return;
    }
    let f = open(cx);
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    git(
        repo.path(),
        &["remote", "add", "origin", "https://github.com/octo/demo.git"],
    );
    f.services
        .discovery
        .service()
        .add_project(&repo.path().display().to_string())
        .unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Page(Page::GitHub), window, cx);
    });
    f.cx.run_until_parked();
    assert!(testing::click(f.cx, Role::Tab, "Repositories"));
    f.cx.run_until_parked();
    let tree = Tree::capture(f.cx);
    assert!(
        tree.find(Role::Button, "Connect to GitHub").is_some(),
        "{:?}",
        tree.names(Role::Button)
    );
    assert!(
        tree.names(Role::Row).iter().any(|n| n.contains("octo/demo")),
        "{:?}",
        tree.names(Role::Row)
    );
    // Rows are tall enough for their two lines, and the page fits the window.
    let row = tree
        .names(Role::Row)
        .into_iter()
        .find(|n| n.contains("octo/demo"))
        .unwrap();
    let bounds = testing::bounds(f.cx, Role::Row, &row).unwrap();
    assert!(f32::from(bounds.size.height) >= 40.0, "{bounds:?}");
    let width = f.cx.update(|window, _| window.viewport_size().width);
    let button = testing::bounds(f.cx, Role::Button, "New repository").unwrap();
    assert!(button.right() <= width, "{button:?} {width:?}");
}

#[gpui::test]
fn the_github_page_opens_the_clone_and_create_dialogs(cx: &mut TestAppContext) {
    let f = open(cx);
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Page(Page::GitHub), window, cx);
    });
    f.cx.run_until_parked();
    assert!(testing::click(f.cx, Role::Button, "Clone"));
    f.cx.run_until_parked();
    let tree = Tree::capture(f.cx);
    // Without an account, only a URL can be given.
    assert!(
        tree.find(Role::TextInput, "Repository URL").is_some(),
        "{:?}",
        tree.names(Role::TextInput)
    );
    assert!(tree.find(Role::Button, "Choose…").is_some());
    testing::press(f.cx, "escape");
    f.cx.run_until_parked();
    assert!(testing::click(f.cx, Role::Button, "New repository"));
    f.cx.run_until_parked();
    let tree = Tree::capture(f.cx);
    assert!(
        tree.find(Role::TextInput, "Name").is_some(),
        "{:?}",
        tree.names(Role::TextInput)
    );
    assert!(
        tree.find(Role::TextInput, "Repository URL").is_none(),
        "the clone dialog was closed"
    );
}

#[gpui::test]
fn a_branch_is_merged_from_its_menu_and_the_commit_can_be_undone(cx: &mut TestAppContext) {
    if nexora_process::Runner::new().look_path("git").is_err() {
        return;
    }
    let f = open(cx);
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    git(dir, &["config", "core.autocrlf", "false"]);
    std::fs::write(dir.join("a.txt"), "one\n").unwrap();
    git(dir, &["add", "a.txt"]);
    git(dir, &["commit", "-q", "-m", "first"]);
    git(dir, &["switch", "-q", "-c", "feature"]);
    std::fs::write(dir.join("b.txt"), "two\n").unwrap();
    git(dir, &["add", "b.txt"]);
    git(dir, &["commit", "-q", "-m", "second"]);
    git(dir, &["switch", "-q", "main"]);
    let id = f
        .services
        .discovery
        .service()
        .add_project(&dir.display().to_string())
        .unwrap();
    let uuid = uuid::Uuid::parse_str(&id).unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Project(uuid, ProjectTab::Git), window, cx);
    });
    let settle = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
    };
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Tab, "Branches"));
    settle(f.cx);
    assert!(
        testing::click(f.cx, Role::Button, "Actions of feature"),
        "{:?}",
        Tree::capture(f.cx).names(Role::Button)
    );
    f.cx.run_until_parked();
    assert!(
        testing::click(f.cx, Role::MenuItem, "Merge feature into main"),
        "{:?}",
        Tree::capture(f.cx).names(Role::MenuItem)
    );
    // The dialog shows the preview first: the commit coming in.
    settle(f.cx);
    let tree = Tree::capture(f.cx);
    assert!(
        tree.names(Role::Button)
            .iter()
            .any(|n| n == "Merge feature into main"),
        "{:?}",
        tree.names(Role::Button)
    );
    assert!(testing::click(f.cx, Role::Button, "Merge feature into main"));
    settle(f.cx);
    assert!(dir.join("b.txt").exists(), "feature merged");
    // The merged commit is not pushed: it can be undone.
    assert!(testing::click(f.cx, Role::Tab, "Changes (0)") || testing::click(f.cx, Role::Tab, "Changes"));
    settle(f.cx);
    let tree = Tree::capture(f.cx);
    assert!(
        tree.find(Role::Button, "Undo").is_some(),
        "{:?}",
        tree.names(Role::Button)
    );
}

#[gpui::test]
fn a_branch_is_rebased_and_the_commit_in_conflict_skipped(cx: &mut TestAppContext) {
    if nexora_process::Runner::new().look_path("git").is_err() {
        return;
    }
    let f = open(cx);
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    git(dir, &["config", "core.autocrlf", "false"]);
    let commit = |file: &str, text: &str, message: &str| {
        std::fs::write(dir.join(file), text).unwrap();
        git(dir, &["add", file]);
        git(dir, &["commit", "-q", "-m", message]);
    };
    commit("a.txt", "one\n", "first");
    git(dir, &["switch", "-q", "-c", "topic"]);
    commit("a.txt", "topic\n", "clash");
    commit("b.txt", "two\n", "kept");
    git(dir, &["switch", "-q", "main"]);
    commit("a.txt", "main\n", "ahead");
    git(dir, &["switch", "-q", "topic"]);
    let id = f
        .services
        .discovery
        .service()
        .add_project(&dir.display().to_string())
        .unwrap();
    let uuid = uuid::Uuid::parse_str(&id).unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Project(uuid, ProjectTab::Git), window, cx);
    });
    let settle = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
    };
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Tab, "Branches"));
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Button, "Actions of main"));
    f.cx.run_until_parked();
    assert!(
        testing::click(f.cx, Role::MenuItem, "Rebase topic on main"),
        "{:?}",
        Tree::capture(f.cx).names(Role::MenuItem)
    );
    settle(f.cx);
    assert!(
        testing::click(f.cx, Role::Button, "Rebase onto main"),
        "{:?}",
        Tree::capture(f.cx).names(Role::Button)
    );
    settle(f.cx);
    assert!(dir.join(".git/rebase-merge").exists(), "stopped on the conflict");
    // No event reaches the view here: it is opened again. The banner
    // offers to skip the commit.
    let reopen = |cx: &mut VisualTestContext| {
        for route in [Route::of(Page::Tasks), Route::Project(uuid, ProjectTab::Git)] {
            f.shell
                .update_in(cx, |s, window, cx| s.navigate(route, window, cx));
            settle(cx);
        }
    };
    reopen(f.cx);
    assert!(
        testing::click(f.cx, Role::Button, "Skip this commit"),
        "{:?}",
        Tree::capture(f.cx).names(Role::Button)
    );
    settle(f.cx);
    // The confirmation opens on Cancel: its action comes next.
    testing::keys(f.cx, "tab");
    testing::press(f.cx, "enter");
    settle(f.cx);
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "main\n");
    assert!(dir.join("b.txt").exists(), "the next commit is replayed");
    assert!(!dir.join(".git/rebase-merge").exists(), "the rebase is finished");
    reopen(f.cx);
    assert!(testing::bounds(f.cx, Role::Button, "Skip this commit").is_none());
}

#[gpui::test]
fn a_soft_reset_keeps_the_changes_staged(cx: &mut TestAppContext) {
    if nexora_process::Runner::new().look_path("git").is_err() {
        return;
    }
    let f = open(cx);
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    for (file, message) in [("a.txt", "first"), ("b.txt", "second")] {
        std::fs::write(dir.join(file), "x\n").unwrap();
        git(dir, &["add", file]);
        git(dir, &["commit", "-q", "-m", message]);
    }
    let id = f
        .services
        .discovery
        .service()
        .add_project(&dir.display().to_string())
        .unwrap();
    let uuid = uuid::Uuid::parse_str(&id).unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Project(uuid, ProjectTab::Git), window, cx);
    });
    let settle = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
    };
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Tab, "History"));
    settle(f.cx);
    // The oldest commit is the last of the list.
    let first = Tree::capture(f.cx)
        .names(Role::Button)
        .into_iter()
        .rfind(|n| n.starts_with("Actions of "))
        .unwrap();
    assert!(testing::click(f.cx, Role::Button, &first));
    f.cx.run_until_parked();
    assert!(testing::click(f.cx, Role::MenuItem, "Reset to this commit…"));
    settle(f.cx);
    // By keyboard: from Cancel back to the modes, to the soft one, then
    // to the confirmation.
    testing::keys(f.cx, "shift-tab");
    testing::keys(f.cx, "left");
    testing::keys(f.cx, "tab");
    testing::keys(f.cx, "tab");
    testing::press(f.cx, "enter");
    settle(f.cx);
    let service = &f.services.git;
    let details = service.details(&id).unwrap();
    assert_eq!(details.status.counts().staged, 1, "b.txt is staged");
    assert!(dir.join("b.txt").exists());
}

#[gpui::test]
fn a_history_search_typed_quickly_shows_its_result(cx: &mut TestAppContext) {
    if nexora_process::Runner::new().look_path("git").is_err() {
        return;
    }
    let f = open(cx);
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    for message in ["first", "second", "third"] {
        git(dir, &["commit", "-q", "--allow-empty", "-m", message]);
    }
    let id = f
        .services
        .discovery
        .service()
        .add_project(&dir.display().to_string())
        .unwrap();
    let uuid = uuid::Uuid::parse_str(&id).unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Project(uuid, ProjectTab::Git), window, cx);
    });
    let settle = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
    };
    let commits = |cx: &mut VisualTestContext| {
        Tree::capture(cx)
            .names(Role::Button)
            .into_iter()
            .filter(|n| n.starts_with("Actions of "))
            .count()
    };
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Tab, "History"));
    settle(f.cx);
    assert_eq!(commits(f.cx), 3);
    let search = Tree::capture(f.cx)
        .names(Role::TextInput)
        .into_iter()
        .find(|n| n.starts_with("Search messages"))
        .unwrap();
    assert!(testing::click(f.cx, Role::TextInput, &search));
    // The second letter comes while the first search is still running.
    f.cx.simulate_input("second");
    settle(f.cx);
    assert_eq!(commits(f.cx), 1);
}

#[gpui::test]
fn the_current_repository_offers_the_next_step_of_its_branch(cx: &mut TestAppContext) {
    if nexora_process::Runner::new().look_path("git").is_err() {
        return;
    }
    let f = open(cx);
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    std::fs::write(dir.join("a.txt"), "one\n").unwrap();
    git(dir, &["add", "a.txt"]);
    git(dir, &["commit", "-q", "-m", "first"]);
    git(
        dir,
        &["remote", "add", "origin", "https://github.com/octo/demo.git"],
    );
    f.services
        .discovery
        .service()
        .add_project(&dir.display().to_string())
        .unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Page(Page::GitHub), window, cx);
    });
    f.cx.run_until_parked();
    assert!(testing::click(f.cx, Role::Tab, "Current repository"));
    f.cx.run_until_parked();
    f.cx.executor().advance_clock(std::time::Duration::from_secs(1));
    f.cx.run_until_parked();
    let tree = Tree::capture(f.cx);
    // No upstream yet: the branch is to publish.
    assert!(
        tree.find(Role::Button, "Publish branch").is_some(),
        "{:?}",
        tree.names(Role::Button)
    );
    assert!(tree.find(Role::Button, "main").is_some());
    assert!(tree.find(Role::Button, "Commit to main").is_some());
}

/// Waits for the screen of `session` to contain `text`, running the
/// interface meanwhile (the shell runs on threads of its own).
fn wait_for_screen(cx: &mut VisualTestContext, session: &nexora_terminal::Session, text: &str) -> bool {
    // A cold shell can take long to start on a busy computer.
    for _ in 0..1200 {
        cx.run_until_parked();
        let screen = {
            let term = session.term().lock();
            let mut out = String::new();
            for cell in term.renderable_content().display_iter {
                out.push(cell.c);
            }
            out
        };
        if screen.contains(text) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    false
}

#[cfg(windows)]
#[gpui::test]
fn the_bottom_panel_runs_a_terminal_that_gets_the_keys(cx: &mut TestAppContext) {
    let f = open(cx);
    testing::keys(f.cx, "ctrl-j");
    f.cx.run_until_parked();
    let session = f
        .services
        .terminals
        .list()
        .first()
        .cloned()
        .expect("a terminal starts");
    let terminal = Tree::capture(f.cx).names(Role::Terminal);
    assert!(
        terminal.iter().any(|n| n.starts_with("Terminal ")),
        "{terminal:?}"
    );
    // Typed keys, Tab included, reach the shell; the window keeps its own
    // shortcuts.
    testing::keys(f.cx, "e c h o space n x t tab");
    testing::keys(f.cx, "backspace 4 2 enter");
    // Tab stays in the terminal (no completion here), Backspace removes the t.
    let ok = wait_for_screen(f.cx, &session, "nx42");
    let screen: String = session
        .term()
        .lock()
        .renderable_content()
        .display_iter
        .map(|c| c.c)
        .collect();
    assert!(
        ok,
        "the shell did not echo: {} {:?}",
        session.shell.id,
        screen.trim()
    );
    testing::keys(f.cx, "ctrl-f");
    assert!(
        Tree::capture(f.cx)
            .find(Role::Button, "Close the search")
            .is_some()
    );
    testing::keys(f.cx, "escape");
    assert!(testing::click(f.cx, Role::Button, "Close the search"));
    assert!(
        Tree::capture(f.cx)
            .find(Role::Button, "Close the search")
            .is_none()
    );
    testing::keys(f.cx, "ctrl-j");
    assert!(Tree::capture(f.cx).find(Role::Region, "Terminals").is_none());
    f.services.terminals.close_all();
}

#[cfg(windows)]
#[gpui::test]
fn the_wheel_scrolls_the_history_or_goes_to_the_program(cx: &mut TestAppContext) {
    use nexora_terminal::alacritty_terminal::grid::Scroll;
    use nexora_terminal::alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
    let f = open(cx);
    testing::keys(f.cx, "ctrl-j");
    f.cx.run_until_parked();
    let session = f.services.terminals.list()[0].clone();
    // Its prompt first: what the test writes then stays.
    assert!(wait_for_screen(f.cx, &session, ">"));
    let show = |text: &str| {
        Processor::<StdSyncHandler>::new().advance(&mut *session.term().lock(), text.as_bytes());
    };
    show(&"line\r\n".repeat(200));
    let name = Tree::capture(f.cx).names(Role::Terminal)[0].clone();
    let at = testing::bounds(f.cx, Role::Terminal, &name).unwrap().center();
    let mut wheel = || {
        f.cx.simulate_event(gpui::ScrollEvent {
            position: at,
            delta: gpui::ScrollDelta::Lines(gpui::point(0.0, 1.0)),
            ..Default::default()
        });
        // The view glides there, frame after frame.
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            f.cx.update(|window, _| window.refresh());
            f.cx.run_until_parked();
        }
        session.term().lock().grid().display_offset()
    };
    assert_eq!(wheel(), 3, "a notch goes three lines back");
    // A program that asked for the mouse scrolls by itself.
    session.term().lock().scroll_display(Scroll::Bottom);
    show("\x1b[?1000h\x1b[?1006h");
    assert_eq!(wheel(), 0);
    show("\x1b[?1000l\x1b[?1006l");
    assert_eq!(wheel(), 3);
    f.services.terminals.close_all();
}

/// The terminals of the window.
fn terminals(cx: &mut VisualTestContext) -> Entity<crate::views::terminal::TerminalWorkspace> {
    cx.update(|_, cx| {
        cx.global::<crate::views::terminal::workspace::Terminals>()
            .0
            .clone()
    })
}

/// Waits for every shell to show its prompt and run nothing: closing one
/// that still starts asks for a confirmation.
#[cfg(windows)]
fn wait_for_shells(f: &mut Fixture<'_>) {
    for session in f.services.terminals.list() {
        assert!(wait_for_screen(f.cx, &session, ">"), "no prompt");
        let mut tries = 0;
        while let Some(program) = session.activity() {
            tries += 1;
            assert!(tries < 1200, "the shell still runs {program}");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
}

#[cfg(windows)]
#[gpui::test]
fn terminals_split_zoom_close_and_change_tabs(cx: &mut TestAppContext) {
    use crate::views::terminal::Surface;
    let mut f = open(cx);
    testing::keys(f.cx, "ctrl-j");
    assert_eq!(f.services.terminals.list().len(), 1);
    assert!(testing::click(f.cx, Role::Button, "Split right"));
    assert_eq!(f.services.terminals.list().len(), 2);
    assert_eq!(Tree::capture(f.cx).names(Role::Terminal).len(), 2);
    let ws = terminals(f.cx);
    let (first, second) = f.cx.update(|_, cx| {
        let tab = ws.read(cx).active_tab(Surface::Bottom).unwrap().clone();
        let leaves: Vec<String> = tab.root.leaves().into_iter().map(String::from).collect();
        assert_eq!(tab.active, leaves[1], "the new pane has the focus");
        (leaves[0].clone(), leaves[1].clone())
    });
    // All are listed; the cross of one closes it alone.
    assert!(testing::click(f.cx, Role::Button, "Split right"));
    let third =
        f.cx.update(|_, cx| ws.read(cx).active_tab(Surface::Bottom).unwrap().active.clone());
    for (id, name) in [(&first, "First"), (&second, "Second"), (&third, "Third")] {
        f.services.terminals.get(id).unwrap().rename(name);
    }
    wait_for_shells(&mut f);
    f.cx.update(|_, cx| ws.update(cx, |_, cx| cx.notify()));
    f.cx.run_until_parked();
    let listed = Tree::capture(f.cx).names(Role::ListItem);
    assert_eq!(listed, ["First", "Second", "Third"]);
    assert!(testing::click(f.cx, Role::Button, "Close the pane Third"));
    let listed = Tree::capture(f.cx).names(Role::ListItem);
    assert_eq!(listed, ["First", "Second"]);
    assert_eq!(f.services.terminals.list().len(), 2);
    // A click on a name reaches its pane.
    assert!(testing::click(f.cx, Role::ListItem, "First"));
    let active =
        f.cx.update(|_, cx| ws.read(cx).active_tab(Surface::Bottom).unwrap().active.clone());
    assert_eq!(active, first);
    f.cx.update(|window, cx| ws.update(cx, |w, cx| w.focus(&second, window, cx)));
    // Maximised, then restored.
    testing::keys(f.cx, "ctrl-shift-enter");
    assert_eq!(Tree::capture(f.cx).names(Role::Terminal).len(), 1);
    testing::keys(f.cx, "ctrl-shift-enter");
    assert_eq!(Tree::capture(f.cx).names(Role::Terminal).len(), 2);
    // Alt+Left reaches the pane on the left.
    testing::keys(f.cx, "alt-left");
    let active =
        f.cx.update(|_, cx| ws.read(cx).active_tab(Surface::Bottom).unwrap().active.clone());
    assert_eq!(active, first);
    // Closing it leaves the other pane alone in the tab.
    // (Ctrl+Shift+W is a physical key: run its command, whatever the layout.)
    f.shell.update_in(f.cx, |s, window, cx| {
        s.run(
            crate::commands::Action::Terminal(crate::commands::TerminalCommand::Close),
            window,
            cx,
        );
    });
    f.cx.run_until_parked();
    let ids: Vec<String> = f.services.terminals.list().iter().map(|s| s.id.clone()).collect();
    assert_eq!(ids, std::slice::from_ref(&second));
    assert!(
        Tree::capture(f.cx).names(Role::ListItem).is_empty(),
        "one pane: no list"
    );
    // A new tab, then back to the first one.
    testing::keys(f.cx, "ctrl-shift-t");
    let (tabs, front) = f.cx.update(|_, cx| {
        let w = ws.read(cx);
        (
            w.all_tabs().len(),
            w.active_tab(Surface::Bottom).unwrap().active.clone(),
        )
    });
    assert_eq!(tabs, 2);
    assert_ne!(front, second);
    testing::keys(f.cx, "ctrl-tab");
    let front =
        f.cx.update(|_, cx| ws.read(cx).active_tab(Surface::Bottom).unwrap().active.clone());
    assert_eq!(front, second);
    // The Terminals view shows them; the bottom panel offers to take them back.
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Page(Page::Terminals), window, cx);
    });
    f.cx.run_until_parked();
    let tree = Tree::capture(f.cx);
    assert!(tree.find(Role::Button, "Show them here").is_some());
    assert_eq!(tree.names(Role::Terminal).len(), 1);
    assert!(testing::click(f.cx, Role::Button, "Show them here"));
    assert!(Tree::capture(f.cx).find(Role::Button, "Show them here").is_some());
    f.services.terminals.close_all();
}

#[gpui::test]
fn a_new_pull_request_is_summed_up_before_it_is_sent(cx: &mut TestAppContext) {
    use crate::github::{PullDraft, PushFirst};
    use crate::views::github::new_pull::NewPullDialog;
    let f = open(cx);
    let github = f.services.github.clone();
    let from = PullDraft {
        repository: "octo/demo".into(),
        remote: "origin".into(),
        head: "feat/zoom".into(),
        base: "main".into(),
        bases: vec!["main".into(), "dev".into()],
        title: "feat: zoom".into(),
        body: String::new(),
        push: PushFirst::Commits(2),
    };
    let (_dialog, cx) =
        f.cx.add_window_view(move |window, cx| NewPullDialog::new(github, "p".into(), from, window, cx));
    cx.run_until_parked();
    let tree = Tree::capture(cx);
    assert!(tree.find(Role::Dialog, "New pull request").is_some());
    assert!(
        tree.find(Role::Button, "Push and create pull request").is_none(),
        "the form alone sends nothing"
    );
    assert!(testing::click(cx, Role::Button, "Continue"));
    cx.run_until_parked();
    let tree = Tree::capture(cx);
    assert!(tree.find(Role::Dialog, "Open this pull request?").is_some());
    assert!(tree.find(Role::Button, "Push and create pull request").is_some());
    assert!(testing::click(cx, Role::Button, "Back"));
    cx.run_until_parked();
    assert!(Tree::capture(cx).find(Role::Dialog, "New pull request").is_some());
}

#[gpui::test]
fn the_gemini_key_is_saved_tested_and_removed(cx: &mut TestAppContext) {
    let f = open(cx);
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Settings(SettingsSection::Git), window, cx);
    });
    f.cx.run_until_parked();
    let tree = Tree::capture(f.cx);
    assert!(
        tree.find(Role::Button, "Test the connection").is_none(),
        "no key yet"
    );
    assert!(testing::click(f.cx, Role::TextInput, "Gemini API key"));
    f.cx.simulate_input("some-key");
    f.cx.run_until_parked();
    assert!(testing::click(f.cx, Role::Button, "Save and test"));
    f.cx.run_until_parked();
    assert!(f.services.assistant.has_key().unwrap());
    // Tests never reach Google: the saved key is tested, and says so.
    let refused = "Gemini could not be reached or gave no answer. Try again later.";
    let tree = Tree::capture(f.cx);
    assert!(
        tree.find(Role::Alert, refused).is_some(),
        "{:?}",
        tree.names(Role::Alert)
    );
    assert!(testing::click(f.cx, Role::Button, "Test the connection"));
    f.cx.run_until_parked();
    assert!(Tree::capture(f.cx).find(Role::Alert, refused).is_some());
    assert!(testing::click(f.cx, Role::Button, "Remove the key"));
    f.cx.run_until_parked();
    assert!(f.services.assistant.has_key().unwrap(), "confirmed first");
    testing::press(f.cx, "tab");
    testing::press(f.cx, "enter");
    f.cx.run_until_parked();
    assert!(!f.services.assistant.has_key().unwrap());
    assert!(
        Tree::capture(f.cx)
            .find(Role::Button, "Test the connection")
            .is_none()
    );
}

#[gpui::test]
fn a_task_is_typed_opened_finished_and_restored(cx: &mut TestAppContext) {
    use nexora_tasks::{Priority, Status};
    let f = open(cx);
    // From anywhere: the quick entry.
    testing::keys(f.cx, "ctrl-shift-n");
    assert!(Tree::capture(f.cx).find(Role::Dialog, "New task").is_some());
    f.cx.simulate_input("Write the guide !high #docs tomorrow");
    testing::keys(f.cx, "enter");
    f.cx.run_until_parked();
    assert!(Tree::capture(f.cx).find(Role::Dialog, "New task").is_none());
    let read = || f.services.tasks.catalogue().unwrap().tasks;
    let task = read().remove(0);
    assert_eq!(
        (task.title.as_str(), task.priority),
        ("Write the guide", Priority::High)
    );
    assert_eq!(task.due, Some(crate::tasks::today().plus(1)));
    assert_eq!(task.tags[0].name, "docs");
    // The list changes it in place.
    assert!(testing::click(f.cx, Role::Link, "Tasks"));
    f.cx.run_until_parked();
    assert!(testing::click(f.cx, Role::Button, "Priority: High"));
    assert!(testing::click(f.cx, Role::MenuItem, "Low"));
    f.cx.run_until_parked();
    assert_eq!(read()[0].priority, Priority::Low);
    assert!(testing::click(
        f.cx,
        Role::Button,
        "Mark “Write the guide” as done"
    ));
    f.cx.run_until_parked();
    assert_eq!(read()[0].status, Status::Done);
    // Finished: hidden until asked for, then deleted and taken back.
    assert!(testing::click(f.cx, Role::Button, "Show done"));
    f.cx.run_until_parked();
    f.services.tasks.delete(&[task.id]).unwrap();
    assert!(testing::click(f.cx, Role::Button, "Trash"));
    f.cx.run_until_parked();
    assert!(testing::click(f.cx, Role::Button, "Restore"));
    f.cx.run_until_parked();
    assert_eq!(read().len(), 1);
}

/// Drags what is at the centre of `from` to the centre of `to`.
fn drag(cx: &mut VisualTestContext, from: gpui::Bounds<gpui::Pixels>, to: gpui::Bounds<gpui::Pixels>) {
    use gpui::{Modifiers, MouseButton, point, px};
    let (from, to) = (from.center(), to.center());
    let none = Modifiers::default();
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(from + point(px(20.0), px(6.0)), Some(MouseButton::Left), none);
    cx.simulate_mouse_move(to, Some(MouseButton::Left), none);
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    cx.run_until_parked();
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
}

#[gpui::test]
fn tasks_are_dragged_on_the_board_and_the_calendar(cx: &mut TestAppContext) {
    use nexora_tasks::{NewTask, Status};
    let f = open(cx);
    // The view follows the events of the changes.
    let bus = f.services.bus.clone();
    f.cx.update(|_, cx| nexora_ui::state::BusBridge::install(&bus, cx));
    f.cx.simulate_resize(gpui::size(gpui::px(1500.0), gpui::px(900.0)));
    let tasks = f.services.tasks.clone();
    for title in ["First", "Second"] {
        let new = NewTask {
            title: title.into(),
            status: Status::Todo,
            ..NewTask::default()
        };
        tasks.create(&new).unwrap();
    }
    let read = |title: &str| {
        let all = tasks.catalogue().unwrap().tasks;
        all.into_iter().find(|t| t.title == title).unwrap()
    };
    assert!(testing::click(f.cx, Role::Link, "Tasks"));
    f.cx.run_until_parked();
    assert!(testing::click(f.cx, Role::RadioButton, "Board"));
    f.cx.run_until_parked();
    let at = |cx: &mut VisualTestContext, role, name: &str| {
        testing::bounds(cx, role, name).unwrap_or_else(|| panic!("{name} not shown"))
    };
    // Before another card of the same column, then to another column.
    let first = at(f.cx, Role::Button, "First");
    let second = at(f.cx, Role::Button, "Second");
    let (from, to) = if first.top() < second.top() {
        (second, first)
    } else {
        (first, second)
    };
    let before = read("First").sort_key < read("Second").sort_key;
    drag(f.cx, from, to);
    assert_eq!(read("First").sort_key < read("Second").sort_key, !before);
    let card = at(f.cx, Role::Button, "First");
    let column = at(f.cx, Role::Group, "In progress");
    drag(f.cx, card, column);
    assert_eq!(read("First").status, Status::InProgress);
    // From the side of the calendar to today, and back.
    assert!(testing::click(f.cx, Role::RadioButton, "Calendar"));
    f.cx.run_until_parked();
    let today = crate::tasks::today();
    let name = nexora_i18n::format::day(today.0, Lang::En);
    let (chip, day) = (at(f.cx, Role::Button, "First"), at(f.cx, Role::Group, &name));
    drag(f.cx, chip, day);
    assert_eq!(read("First").due, Some(today));
    let (chip, side) = (
        at(f.cx, Role::Button, "First"),
        at(f.cx, Role::Group, "No due date"),
    );
    drag(f.cx, chip, side);
    assert_eq!(read("First").due, None);
}

#[gpui::test]
fn a_note_is_written_linked_and_put_away(cx: &mut TestAppContext) {
    let f = open(cx);
    let bus = f.services.bus.clone();
    f.cx.update(|_, cx| nexora_ui::state::BusBridge::install(&bus, cx));
    f.cx.simulate_resize(gpui::size(gpui::px(1500.0), gpui::px(900.0)));
    let settle = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(1200));
        cx.run_until_parked();
    };
    let notes = f.services.notes.clone();
    let titles = || -> Vec<String> {
        let all = notes.catalogue().unwrap().notes;
        all.into_iter().map(|n| n.title).collect()
    };
    assert!(testing::click(f.cx, Role::Link, "Notes"));
    settle(f.cx);
    // The title of a new note is selected: it is typed over.
    assert!(testing::click(f.cx, Role::Button, "New note"));
    settle(f.cx);
    f.cx.simulate_input("Plan");
    f.cx.simulate_keystrokes("enter");
    f.cx.simulate_input("See [[Budget]]");
    settle(f.cx);
    assert_eq!(titles(), ["Plan"]);
    let plan = notes.catalogue().unwrap().notes.remove(0);
    assert_eq!(plan.body, "See [[Budget]]");
    // Ctrl+B is bold in the text, not the sidebar.
    f.cx.simulate_keystrokes("ctrl-b");
    f.cx.simulate_input("x");
    settle(f.cx);
    assert_eq!(notes.get(&plan.id).unwrap().body, "See [[Budget]]**x**");
    // Changed elsewhere: the open note follows, then a conflict asks.
    let version = notes.get(&plan.id).unwrap().version;
    notes.save(&plan.id, "Plan", "Other [[Budget]]", version).unwrap();
    settle(f.cx);
    f.cx.simulate_keystrokes("ctrl-end");
    f.cx.simulate_input("!");
    settle(f.cx);
    assert_eq!(notes.get(&plan.id).unwrap().body, "Other [[Budget]]!");
    // The missing note is created from its link, and links back.
    assert!(testing::click(f.cx, Role::Button, "Budget"));
    settle(f.cx);
    assert_eq!(titles().len(), 2);
    let budget = notes.catalogue().unwrap().notes;
    let budget = budget.into_iter().find(|n| n.title == "Budget").unwrap();
    assert_eq!(notes.links(&budget.id, "Budget").unwrap().back[0].id, plan.id);
    assert!(testing::click(f.cx, Role::Button, "Plan"), "linked from");
    settle(f.cx);
    // Closed while typing: written.
    f.cx.simulate_keystrokes("ctrl-end");
    f.cx.simulate_input("?");
    assert!(testing::click(f.cx, Role::Link, "Dashboard"));
    f.cx.run_until_parked();
    assert_eq!(notes.get(&plan.id).unwrap().body, "Other [[Budget]]!?");
    // An earlier text is compared, then comes back.
    notes.save_over(&plan.id, "Plan", "Lost").unwrap();
    assert!(testing::click(f.cx, Role::Link, "Notes"));
    settle(f.cx);
    assert!(testing::click(f.cx, Role::ListBoxOption, "Plan"));
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Button, "Actions"));
    f.cx.run_until_parked();
    assert!(testing::click(f.cx, Role::MenuItem, "History"));
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Button, "Restore this version"));
    settle(f.cx);
    assert_eq!(notes.get(&plan.id).unwrap().body, "Other [[Budget]]!?");
    // The note of the day is the same one all day.
    for _ in 0..2 {
        f.shell.update_in(f.cx, |s, window, cx| {
            s.run(crate::commands::Action::TodayNote, window, cx);
        });
        settle(f.cx);
    }
    let today = crate::tasks::today().iso();
    assert_eq!(titles().iter().filter(|t| **t == today).count(), 1);
}

#[gpui::test]
fn a_snippet_is_written_found_and_copied(cx: &mut TestAppContext) {
    let f = open(cx);
    let bus = f.services.bus.clone();
    f.cx.update(|_, cx| nexora_ui::state::BusBridge::install(&bus, cx));
    f.cx.simulate_resize(gpui::size(gpui::px(1500.0), gpui::px(900.0)));
    let settle = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(1200));
        cx.run_until_parked();
    };
    let snippets = f.services.snippets.clone();
    let copied =
        |cx: &mut VisualTestContext| cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    assert!(testing::click(f.cx, Role::Link, "Snippets"));
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Button, "New snippet"));
    settle(f.cx);
    // Without a code, nothing is saved.
    f.cx.simulate_input("Undo the last commit");
    f.cx.simulate_keystrokes("enter");
    settle(f.cx);
    assert_eq!(snippets.list().unwrap(), []);
    // Left, then found again as it was typed.
    assert!(testing::click(f.cx, Role::Link, "Notes"));
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Link, "Snippets"));
    settle(f.cx);
    f.cx.simulate_input("git reset --soft HEAD~1");
    f.cx.simulate_keystrokes("ctrl-enter");
    settle(f.cx);
    let all = snippets.list().unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(
        (all[0].title.as_str(), all[0].language.as_str()),
        ("Undo the last commit", "bash")
    );
    // Copied from the page, then from the palette.
    assert!(testing::click(f.cx, Role::Button, "Copy"));
    settle(f.cx);
    assert_eq!(copied(f.cx).as_deref(), Some("git reset --soft HEAD~1"));
    assert_eq!(snippets.list().unwrap()[0].uses, 1);
    f.cx.update(|_, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string("x".into())));
    f.cx.simulate_keystrokes("ctrl-k");
    settle(f.cx);
    f.cx.simulate_input("s:reset soft");
    settle(f.cx);
    f.cx.simulate_keystrokes("enter");
    settle(f.cx);
    assert_eq!(copied(f.cx).as_deref(), Some("git reset --soft HEAD~1"));
    assert_eq!(snippets.list().unwrap()[0].uses, 2);
    // What is typed is not lost by a click elsewhere without a question.
    assert!(testing::click(f.cx, Role::Button, "Edit"));
    settle(f.cx);
    f.cx.simulate_input("# ");
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Button, "New snippet"));
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Button, "Discard"));
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Button, "Cancel"));
    settle(f.cx);
    assert_eq!(snippets.list().unwrap()[0].code, "git reset --soft HEAD~1");
    // Written in a file, then read again: everything is already there.
    let file = f.services.paths.data.join("export.json");
    snippets.export(&file).unwrap();
    let (library, plan) = snippets.read_file(&file).unwrap();
    assert_eq!((library.len(), plan.new, plan.duplicates), (1, 0, 1));
    std::fs::write(&file, [0xff, 0xfe]).unwrap();
    assert!(snippets.read_file(&file).is_err());
    // Deleted from the list, once confirmed.
    f.cx.simulate_keystrokes("delete");
    settle(f.cx);
    assert_eq!(snippets.list().unwrap().len(), 1);
    assert!(testing::click(f.cx, Role::Button, "Delete"));
    settle(f.cx);
    assert_eq!(snippets.list().unwrap(), []);
}

#[gpui::test]
fn a_merge_conflict_is_resolved_in_the_editor(cx: &mut TestAppContext) {
    if nexora_process::Runner::new().look_path("git").is_err() {
        return;
    }
    let f = open(cx);
    let bus = f.services.bus.clone();
    f.cx.update(|_, cx| nexora_ui::state::BusBridge::install(&bus, cx));
    f.cx.simulate_resize(gpui::size(gpui::px(1500.0), gpui::px(900.0)));
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.name", "Test"],
        &["config", "user.email", "test@example.com"],
        &["config", "core.autocrlf", "false"],
    ] {
        git(dir, args);
    }
    std::fs::write(dir.join("a.txt"), "top\ncolour\nend\n").unwrap();
    git(dir, &["add", "a.txt"]);
    git(dir, &["commit", "-q", "-m", "first"]);
    git(dir, &["checkout", "-q", "-b", "feature"]);
    std::fs::write(dir.join("a.txt"), "top\ncolor\nend\n").unwrap();
    git(dir, &["commit", "-q", "-am", "feature"]);
    git(dir, &["checkout", "-q", "main"]);
    std::fs::write(dir.join("a.txt"), "top\nhue\nend\n").unwrap();
    git(dir, &["commit", "-q", "-am", "main"]);
    // The merge stops on the conflict: git says so with an error.
    let merge = std::process::Command::new("git")
        .args(["merge", "feature"])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(!merge.status.success());
    let id = f
        .services
        .discovery
        .service()
        .add_project(&dir.display().to_string())
        .unwrap();
    let uuid = uuid::Uuid::parse_str(&id).unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Project(uuid, ProjectTab::Files), window, cx);
    });
    let settle = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_secs(2));
        cx.run_until_parked();
    };
    settle(f.cx);
    assert!(testing::click(f.cx, Role::TreeItem, "a.txt"));
    settle(f.cx);
    let buttons = Tree::capture(f.cx).names(Role::Button);
    assert!(buttons.contains(&"Keep theirs".to_string()), "{buttons:?}");
    assert!(testing::click(f.cx, Role::Button, "Keep theirs"));
    settle(f.cx);
    assert!(testing::click(
        f.cx,
        Role::MultilineTextInput,
        "Content of the file"
    ));
    f.cx.simulate_keystrokes("ctrl-s");
    settle(f.cx);
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt")).unwrap(),
        "top\ncolor\nend\n"
    );
    assert!(testing::click(f.cx, Role::Button, "Mark as resolved"));
    settle(f.cx);
    let status = f.services.git.status(&id).unwrap();
    assert_eq!(status.counts().conflicts, 0);
    assert_eq!(status.counts().staged, 1);
}

#[gpui::test]
fn the_files_left_open_come_back_with_their_changes(cx: &mut TestAppContext) {
    let f = open(cx);
    let bus = f.services.bus.clone();
    f.cx.update(|_, cx| nexora_ui::state::BusBridge::install(&bus, cx));
    f.cx.simulate_resize(gpui::size(gpui::px(1500.0), gpui::px(900.0)));
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    std::fs::write(dir.join("a.txt"), "on disk\n").unwrap();
    std::fs::write(dir.join("b.txt"), "b\n").unwrap();
    let id = f
        .services
        .discovery
        .service()
        .add_project(&dir.display().to_string())
        .unwrap();
    // What NEXORA kept when it ended: two tabs, changes in one.
    let kept = f.services.paths.data.join("files-sessions").join(&id);
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(
        kept.join("session.json"),
        r#"{"tabs":[{"path":"a.txt","pinned":true,"line":1,"column":1},{"path":"b.txt","pinned":false,"line":1,"column":1}],"active":0}"#,
    )
    .unwrap();
    std::fs::write(
        kept.join("unsaved-1.json"),
        r#"{"path":"a.txt","text":"typed\n"}"#,
    )
    .unwrap();
    let uuid = uuid::Uuid::parse_str(&id).unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Project(uuid, ProjectTab::Files), window, cx);
    });
    let settle = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_secs(2));
        cx.run_until_parked();
    };
    settle(f.cx);
    let tabs = Tree::capture(f.cx).names(Role::Tab);
    assert!(
        tabs.contains(&"a.txt".to_string()) && tabs.contains(&"b.txt".to_string()),
        "{tabs:?}"
    );
    // The changes are back, not saved: the file is as it was.
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "on disk\n");
    assert_eq!(f.cx.update(|_, cx| nexora_widgets::editor::unsaved(cx)), 1);
    assert!(testing::click(f.cx, Role::Tab, "a.txt"));
    f.cx.simulate_keystrokes("ctrl-shift-s");
    settle(f.cx);
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "typed\n");
    // Saved: no copy is left.
    let copies = std::fs::read_dir(&kept)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("unsaved-"))
        .count();
    assert_eq!(copies, 0);
    // Saved by itself once typing pauses, when the settings ask.
    f.services
        .settings
        .set(&[(
            nexora_settings::definitions::EDITOR_AUTO_SAVE,
            serde_json::json!("delay"),
        )])
        .unwrap();
    assert!(testing::click(
        f.cx,
        Role::MultilineTextInput,
        "Content of the file"
    ));
    f.cx.simulate_input("!");
    f.cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "typed\n");
    settle(f.cx);
    assert!(
        std::fs::read_to_string(dir.join("a.txt")).unwrap().contains('!'),
        "not saved"
    );
    assert_eq!(f.cx.update(|_, cx| nexora_widgets::editor::unsaved(cx)), 0);
}

#[gpui::test]
fn any_file_or_folder_opens_in_the_editor_of_the_sidebar(cx: &mut TestAppContext) {
    let f = open(cx);
    f.cx.simulate_resize(gpui::size(gpui::px(1500.0), gpui::px(900.0)));
    let settle = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
    };
    let rows = |cx: &mut VisualTestContext| Tree::capture(cx).names(Role::TreeItem);
    let tabs = |cx: &mut VisualTestContext| Tree::capture(cx).names(Role::Tab);
    let (loose, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::write(loose.path().join("a.txt"), "one\n").unwrap();
    std::fs::write(loose.path().join("b.txt"), "two\n").unwrap();
    std::fs::write(project.path().join("main.rs"), "fn main() {}\n").unwrap();
    let discovery = f.services.discovery.service();
    let id = discovery
        .add_project(&project.path().display().to_string())
        .unwrap();
    assert!(testing::click(f.cx, Role::Link, "Editor"));
    settle(f.cx);
    assert_eq!(f.shell.read_with(f.cx, |s, _| s.route()), Route::of(Page::Editor));
    assert!(
        Tree::capture(f.cx)
            .names(Role::Heading)
            .contains(&"No file open".to_string())
    );
    // Two files, as the Explorer gives them: the folder is not a project.
    let files = vec![loose.path().join("a.txt"), loose.path().join("b.txt")];
    f.shell
        .update_in(f.cx, |s, window, cx| s.open_paths(files, window, cx));
    settle(f.cx);
    assert_eq!(rows(f.cx), ["a.txt", "b.txt"]);
    let open = tabs(f.cx);
    assert!(
        ["a.txt", "b.txt"]
            .iter()
            .all(|n| open.contains(&(*n).to_string())),
        "{open:?}"
    );
    // What only a project has is not offered.
    let buttons = Tree::capture(f.cx).names(Role::Button);
    assert!(!buttons.contains(&"Add to favorites".to_string()), "{buttons:?}");
    // Typed and saved.
    assert!(testing::click(
        f.cx,
        Role::MultilineTextInput,
        "Content of the file"
    ));
    f.cx.simulate_keystrokes("ctrl-home");
    f.cx.simulate_input("x");
    settle(f.cx);
    f.cx.simulate_keystrokes("ctrl-s");
    settle(f.cx);
    assert_eq!(
        std::fs::read_to_string(loose.path().join("b.txt")).unwrap(),
        "xtwo\n"
    );
    // A file of a project goes to the project.
    let file = vec![project.path().join("main.rs")];
    f.shell
        .update_in(f.cx, |s, window, cx| s.open_paths(file, window, cx));
    settle(f.cx);
    let uuid = uuid::Uuid::parse_str(&id).unwrap();
    assert_eq!(
        f.shell.read_with(f.cx, |s, _| s.route()),
        Route::Project(uuid, ProjectTab::Files)
    );
    assert_eq!(f.services.files.folders().list().len(), 1);
    // Something gone is only said.
    assert!(f.services.files.place(&loose.path().join("gone")).is_err());
}

#[gpui::test]
#[allow(clippy::too_many_lines)]
fn the_files_of_a_project_are_browsed_and_read(cx: &mut TestAppContext) {
    if nexora_process::Runner::new().look_path("git").is_err() {
        return;
    }
    let f = open(cx);
    let bus = f.services.bus.clone();
    f.cx.update(|_, cx| nexora_ui::state::BusBridge::install(&bus, cx));
    f.cx.simulate_resize(gpui::size(gpui::px(1500.0), gpui::px(900.0)));
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, &["init", "-q", "-b", "main"]);
    std::fs::create_dir_all(dir.join("src/ui")).unwrap();
    std::fs::write(dir.join(".gitignore"), "*.log\n").unwrap();
    std::fs::write(dir.join("debug.log"), "x").unwrap();
    std::fs::write(dir.join("src/ui/button.rs"), "fn draw() {}\n").unwrap();
    std::fs::write(dir.join("setup.bat"), "exit 1\n").unwrap();
    let id = f
        .services
        .discovery
        .service()
        .add_project(&dir.display().to_string())
        .unwrap();
    let uuid = uuid::Uuid::parse_str(&id).unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Project(uuid, ProjectTab::Overview), window, cx);
    });
    let settle = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
    };
    let rows = |cx: &mut VisualTestContext| Tree::capture(cx).names(Role::TreeItem);
    let copied =
        |cx: &mut VisualTestContext| cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Link, "Editor"));
    settle(f.cx);
    // What git ignores is shown too, in dark grey.
    assert_eq!(rows(f.cx), ["src", ".gitignore", "debug.log", "setup.bat"]);
    for folder in ["src", "ui"] {
        assert!(testing::click(f.cx, Role::TreeItem, folder));
        settle(f.cx);
    }
    assert!(testing::click(f.cx, Role::TreeItem, "button.rs"));
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Button, "Copy the content"));
    assert_eq!(copied(f.cx).as_deref(), Some("fn draw() {}\n"));
    // Changed on the disk: read again, the folders stay open.
    std::fs::write(dir.join("src/ui/button.rs"), "fn draw() { again() }\n").unwrap();
    std::fs::write(dir.join("src/ui/menu.rs"), "").unwrap();
    bus.publish(
        crate::files::FILES_CHANGED,
        crate::files::FilesChanged {
            project_id: id.clone(),
            folders: Some(vec!["src/ui".into()]),
        },
    );
    settle(f.cx);
    assert!(rows(f.cx).contains(&"menu.rs".to_string()), "{:?}", rows(f.cx));
    assert!(testing::click(f.cx, Role::Button, "Copy the content"));
    assert_eq!(copied(f.cx).as_deref(), Some("fn draw() { again() }\n"));
    // Favourite, first in the tree.
    assert!(testing::click(f.cx, Role::Button, "Add to favorites"));
    settle(f.cx);
    assert_eq!(f.services.files.favorites(&id).unwrap(), ["src/ui/button.rs"]);
    assert_eq!(rows(f.cx)[..2], ["Favorites", "button.rs"]);
    // Typed in the editor, written by Ctrl+S.
    assert!(testing::click(
        f.cx,
        Role::MultilineTextInput,
        "Content of the file"
    ));
    f.cx.simulate_keystrokes("ctrl-home");
    f.cx.simulate_input("// x\n");
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Button, "Save"));
    settle(f.cx);
    assert_eq!(
        std::fs::read_to_string(dir.join("src/ui/button.rs")).unwrap(),
        "// x\nfn draw() { again() }\n"
    );
    assert!(!testing::click(f.cx, Role::Button, "Save"));
    // Ctrl+P, a part of the name, Enter.
    f.cx.simulate_keystrokes("ctrl-p");
    settle(f.cx);
    f.cx.simulate_input("mnu");
    settle(f.cx);
    assert_eq!(rows(f.cx), ["menu.rs"]);
    f.cx.simulate_keystrokes("escape");
    settle(f.cx);
    // The changes of the file, in the Git tab, and back where it was.
    assert!(testing::click(f.cx, Role::Button, "Show changes"));
    settle(f.cx);
    assert!(testing::click(f.cx, Role::CheckBox, "Added line 1"));
    assert!(testing::click(f.cx, Role::Link, "Editor"));
    settle(f.cx);
    assert!(rows(f.cx).contains(&"menu.rs".to_string()), "{:?}", rows(f.cx));
    // Gone from the disk: nothing left to copy.
    std::fs::remove_file(dir.join("src/ui/button.rs")).unwrap();
    bus.publish(
        crate::files::FILES_CHANGED,
        crate::files::FilesChanged {
            project_id: id.clone(),
            folders: None,
        },
    );
    settle(f.cx);
    assert!(!testing::click(f.cx, Role::Button, "Copy the content"));
    // A script is not run without a confirmation, nor a file outside read.
    let refused = f
        .services
        .files
        .open_default(&id, "setup.bat", false)
        .unwrap_err();
    assert_eq!(refused.params()["field"], "program");
    assert!(f.services.files.preview(&id, "../x").is_err());

    // Changes of a language server, in the encoding of the file.
    std::fs::write(dir.join("wide.txt"), "é😀a\r\nb\r\n").unwrap();
    let edits = [
        ("wide.txt".to_string(), vec![((0, 3)..(0, 4), "c".to_string())]),
        ("../x".to_string(), vec![((0, 0)..(0, 0), "c".to_string())]),
    ];
    let done = f.services.files.apply(&id, &edits).unwrap();
    assert_eq!((done.files, done.failed.len()), (1, 1));
    assert_eq!(
        std::fs::read_to_string(dir.join("wide.txt")).unwrap(),
        "é😀c\r\nb\r\n"
    );
    // A new file, named in the dialog, beside what is selected.
    assert!(testing::click(f.cx, Role::Button, "New file"));
    settle(f.cx);
    f.cx.simulate_input("notes.md");
    f.cx.simulate_keystrokes("enter");
    settle(f.cx);
    assert!(rows(f.cx).contains(&"notes.md".to_string()), "{:?}", rows(f.cx));
    // Tabs: a file chosen replaces the preview tab, a new one stays.
    let tabs = |cx: &mut VisualTestContext| Tree::capture(cx).names(Role::Tab);
    assert!(tabs(f.cx).contains(&"notes.md".to_string()), "{:?}", tabs(f.cx));
    assert!(testing::click(f.cx, Role::TreeItem, "setup.bat"));
    settle(f.cx);
    assert!(tabs(f.cx).contains(&"setup.bat".to_string()), "{:?}", tabs(f.cx));
    assert!(testing::click(f.cx, Role::TreeItem, ".gitignore"));
    settle(f.cx);
    let open = tabs(f.cx);
    assert!(
        open.contains(&".gitignore".to_string()) && !open.contains(&"setup.bat".to_string()),
        "{open:?}"
    );
    assert!(open.contains(&"notes.md".to_string()), "{open:?}");
    // Ctrl+W closes the tab on screen.
    f.cx.simulate_keystrokes("ctrl-w");
    settle(f.cx);
    assert!(
        !tabs(f.cx).contains(&".gitignore".to_string()),
        "{:?}",
        tabs(f.cx)
    );
    // Typed in two files, both written by Ctrl+Shift+S.
    for name in ["notes.md", "setup.bat"] {
        assert!(testing::click(f.cx, Role::TreeItem, name));
        settle(f.cx);
        assert!(testing::click(
            f.cx,
            Role::MultilineTextInput,
            "Content of the file"
        ));
        f.cx.simulate_input("x");
        settle(f.cx);
    }
    f.cx.simulate_keystrokes("ctrl-shift-s");
    settle(f.cx);
    let notes = ["notes.md", "src/notes.md", "src/ui/notes.md"]
        .map(|p| dir.join(p))
        .into_iter()
        .find(|p| p.is_file())
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(&notes).unwrap(),
        "x",
        "{}",
        notes.display()
    );
    let bat = std::fs::read_to_string(dir.join("setup.bat")).unwrap();
    assert_eq!(bat, "exit 1\nx");
    // A text searched in the content, then opened at its line.
    std::fs::write(dir.join("src/ui/menu.rs"), "// menu\nfn draw() {}\n").unwrap();
    assert!(testing::click(
        f.cx,
        Role::Button,
        "Search in contents (Ctrl+Shift+F)"
    ));
    f.cx.simulate_input("draw");
    settle(f.cx);
    settle(f.cx);
    let found = Tree::capture(f.cx).names(Role::ListItem);
    assert!(
        found.contains(&"src/ui/menu.rs:2 fn draw() {}".to_string()),
        "{found:?}"
    );
    assert!(testing::click(
        f.cx,
        Role::ListItem,
        "src/ui/menu.rs:2 fn draw() {}"
    ));
    settle(f.cx);
    assert!(tabs(f.cx).contains(&"menu.rs".to_string()), "{:?}", tabs(f.cx));
    // Replaced in the whole project, after a confirmation.
    assert!(testing::click(f.cx, Role::Button, "Replace (Ctrl+Shift+H)"));
    f.cx.simulate_input("paint");
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Button, "Replace all"));
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Button, "Replace"));
    settle(f.cx);
    assert_eq!(
        std::fs::read_to_string(dir.join("src/ui/menu.rs")).unwrap(),
        "// menu\nfn paint() {}\n"
    );
    assert!(testing::click(
        f.cx,
        Role::Button,
        "Search in contents (Ctrl+Shift+F)"
    ));
    settle(f.cx);
    // The file shown runs from the Files tab, once allowed.
    assert!(testing::click(f.cx, Role::Tab, "setup.bat"));
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Button, "Run"));
    settle(f.cx);
    assert!(
        testing::click(f.cx, Role::MenuItem, "Run setup.bat"),
        "{:?}",
        Tree::capture(f.cx).names(Role::MenuItem)
    );
    settle(f.cx);
    let dialogs = Tree::capture(f.cx).names(Role::Dialog);
    assert!(!dialogs.is_empty(), "the run is asked first");
    f.cx.simulate_keystrokes("escape");
    settle(f.cx);
    // A folder renamed: the favourites inside follow it.
    let files = &f.services.files;
    files.set_favorite(&id, "src/ui/menu.rs", true).unwrap();
    assert_eq!(files.rename(&id, "src/ui", "view").unwrap(), "src/view");
    assert_eq!(
        files.favorites(&id).unwrap(),
        ["src/view/button.rs", "src/view/menu.rs"]
    );
    assert_eq!(
        files.duplicate(&id, "src/view/menu.rs").unwrap(),
        "src/view/menu (2).rs"
    );
    assert_eq!(
        files.create(&id, "src", "view", true).unwrap_err().code(),
        nexora_core::ErrorCode::PathExists
    );
}

/// The tree of the files works as the one of VS Code: the empty space, the
/// menus, the keys, the clipboard.
#[gpui::test]
#[allow(clippy::too_many_lines)]
fn the_tree_of_the_files_creates_moves_and_pastes(cx: &mut TestAppContext) {
    let f = open(cx);
    let bus = f.services.bus.clone();
    f.cx.update(|_, cx| nexora_ui::state::BusBridge::install(&bus, cx));
    f.cx.simulate_resize(gpui::size(gpui::px(1500.0), gpui::px(900.0)));
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let id = f
        .services
        .discovery
        .service()
        .add_project(&dir.display().to_string())
        .unwrap();
    let uuid = uuid::Uuid::parse_str(&id).unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Project(uuid, ProjectTab::Files), window, cx);
    });
    let settle = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
    };
    let mouse = |cx: &mut VisualTestContext, at, button, clicks| {
        for click_count in 1..=clicks {
            cx.simulate_event(gpui::MouseDownEvent {
                position: at,
                button,
                click_count,
                ..Default::default()
            });
            cx.simulate_event(gpui::MouseUpEvent {
                position: at,
                button,
                click_count,
                ..Default::default()
            });
        }
    };
    let menu = |cx: &mut VisualTestContext| Tree::capture(cx).names(Role::MenuItem);
    settle(f.cx);
    // An empty project: a double click in the empty space names a file.
    let blank = gpui::point(
        testing::bounds(f.cx, Role::Button, "New file")
            .unwrap()
            .center()
            .x,
        gpui::px(600.0),
    );
    mouse(f.cx, blank, gpui::MouseButton::Left, 2);
    settle(f.cx);
    f.cx.simulate_input("src/ui/button.ts");
    f.cx.simulate_keystrokes("enter");
    settle(f.cx);
    assert!(dir.join("src/ui/button.ts").is_file());
    let rows = Tree::capture(f.cx).names(Role::TreeItem);
    assert_eq!(rows, ["src", "ui", "button.ts"], "its folders are open");
    // The same below the rows of a tree; one click only creates nothing.
    mouse(f.cx, blank, gpui::MouseButton::Left, 1);
    settle(f.cx);
    assert_eq!(Tree::capture(f.cx).names(Role::Dialog), [""; 0]);
    mouse(f.cx, blank, gpui::MouseButton::Left, 2);
    settle(f.cx);
    f.cx.simulate_input("index.html");
    f.cx.simulate_keystrokes("enter");
    settle(f.cx);
    assert!(dir.join("index.html").is_file(), "at the root of the project");
    // A right click there gives the actions of the project.
    mouse(f.cx, blank, gpui::MouseButton::Right, 1);
    settle(f.cx);
    let shown = menu(f.cx);
    for name in ["New file", "New folder", "Paste", "Open in a terminal", "Refresh"] {
        assert!(shown.contains(&name.to_string()), "{name}: {shown:?}");
    }
    assert!(!shown.contains(&"Rename".to_string()));
    assert!(testing::click(f.cx, Role::MenuItem, "New folder"));
    settle(f.cx);
    f.cx.simulate_input("docs");
    f.cx.simulate_keystrokes("enter");
    settle(f.cx);
    assert!(dir.join("docs").is_dir());
    // And on a file, its own.
    let row = |cx: &mut VisualTestContext, name| testing::bounds(cx, Role::TreeItem, name).unwrap().center();
    let at = row(f.cx, "index.html");
    mouse(f.cx, at, gpui::MouseButton::Right, 1);
    settle(f.cx);
    let shown = menu(f.cx);
    for name in [
        "New file",
        "Cut",
        "Copy",
        "Rename",
        "Duplicate",
        "Move to the Recycle Bin",
    ] {
        assert!(shown.contains(&name.to_string()), "{name}: {shown:?}");
    }
    // Cut, then pasted in the folder with the keys.
    assert!(testing::click(f.cx, Role::MenuItem, "Cut"));
    settle(f.cx);
    assert!(testing::click(f.cx, Role::TreeItem, "docs"));
    f.cx.simulate_keystrokes("ctrl-v");
    settle(f.cx);
    assert!(dir.join("docs/index.html").is_file() && !dir.join("index.html").exists());
    // Copied beside itself, then renamed with F2.
    f.cx.simulate_keystrokes("ctrl-c ctrl-v");
    settle(f.cx);
    assert!(dir.join("docs/index (2).html").is_file());
    f.cx.simulate_keystrokes("f2");
    settle(f.cx);
    f.cx.simulate_keystrokes("ctrl-a");
    f.cx.simulate_input("about.html");
    f.cx.simulate_keystrokes("enter");
    settle(f.cx);
    assert!(dir.join("docs/about.html").is_file());
    // Delete asks first.
    let at = row(f.cx, "about.html");
    mouse(f.cx, at, gpui::MouseButton::Left, 1);
    f.cx.simulate_keystrokes("delete");
    settle(f.cx);
    assert!(testing::click(f.cx, Role::Button, "Cancel"));
    settle(f.cx);
    assert!(dir.join("docs/about.html").is_file());
    // Dragged onto a folder: moved once confirmed.
    let (from, to) = (row(f.cx, "about.html"), row(f.cx, "ui"));
    f.cx.simulate_mouse_down(from, gpui::MouseButton::Left, gpui::Modifiers::default());
    f.cx.simulate_mouse_move(to, gpui::MouseButton::Left, gpui::Modifiers::default());
    f.cx.simulate_mouse_move(to, gpui::MouseButton::Left, gpui::Modifiers::default());
    f.cx.simulate_mouse_up(to, gpui::MouseButton::Left, gpui::Modifiers::default());
    settle(f.cx);
    assert!(dir.join("docs/about.html").is_file(), "asked first");
    assert!(testing::click(f.cx, Role::Button, "Move"));
    settle(f.cx);
    assert!(dir.join("src/ui/about.html").is_file());
}

/// Every tool of the catalog as found: node 18.19.0, the others missing.
fn seed_tools(f: &Fixture<'_>) {
    use nexora_environments::{Detected, Install, State, TOOLS};
    let now = nexora_widgets::data::now_millis();
    let tools: Vec<Detected> = TOOLS
        .iter()
        .map(|t| {
            let node = t.id == "node";
            Detected {
                id: t.id.to_string(),
                state: if node { State::Installed } else { State::Missing },
                version: node.then(|| "18.19.0".to_string()),
                installs: if node {
                    vec![
                        Install {
                            path: "C:/node/node.exe".into(),
                            store_alias: false,
                        },
                        Install {
                            path: "C:/old/node.exe".into(),
                            store_alias: false,
                        },
                    ]
                } else {
                    Vec::new()
                },
                error: None,
                checked_at: now,
            }
        })
        .collect();
    f.services.environments.keep(&tools).unwrap();
}

#[gpui::test]
fn the_environments_page_lists_the_tools_found(cx: &mut TestAppContext) {
    let f = open(cx);
    // The buttons are below the tools and the version managers.
    f.cx.simulate_resize(gpui::size(gpui::px(1500.0), gpui::px(2000.0)));
    seed_tools(&f);
    assert!(testing::click(f.cx, Role::Link, "Environments"));
    f.cx.run_until_parked();
    let tree = Tree::capture(f.cx);
    let rows = tree.names(Role::ListItem);
    assert!(rows.iter().any(|r| r == "Node.js Version 18.19.0"), "{rows:?}");
    assert!(rows.iter().any(|r| r == "Go Not installed"), "{rows:?}");
    assert!(tree.find(Role::Button, "Install").is_some());
    // The installations of a tool, the active one first.
    assert!(testing::click(f.cx, Role::ListItem, "Node.js Version 18.19.0"));
    f.cx.run_until_parked();
    let rows = Tree::capture(f.cx).names(Role::ListItem);
    assert!(rows.iter().any(|r| r == "C:/node/node.exe Active"), "{rows:?}");
    assert!(rows.iter().any(|r| r == "C:/old/node.exe"), "{rows:?}");
    assert!(testing::click(f.cx, Role::Button, "Show the PATH folders"));
    f.cx.run_until_parked();
    assert!(
        Tree::capture(f.cx)
            .find(Role::Button, "Hide the PATH folders")
            .is_some()
    );
    // The PATH of the computer may be longer than any window.
    assert!(testing::click(f.cx, Role::Button, "Hide the PATH folders"));
    assert!(testing::click(f.cx, Role::Button, "Show the system variables"));
    let tree = Tree::capture(f.cx);
    assert!(tree.find(Role::Button, "Hide the system variables").is_some());
}

#[gpui::test]
fn a_project_shows_its_expected_versions_and_keeps_its_variables(cx: &mut TestAppContext) {
    let f = open(cx);
    seed_tools(&f);
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".nvmrc"), "20\n").unwrap();
    std::fs::write(dir.path().join(".env"), "PORT=3000\nAPI_TOKEN=abc\n").unwrap();
    let id = f
        .services
        .discovery
        .service()
        .add_project(&dir.path().display().to_string())
        .unwrap();
    let uuid = uuid::Uuid::parse_str(&id).unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Project(uuid, ProjectTab::Overview), window, cx);
    });
    f.cx.run_until_parked();
    let tree = Tree::capture(f.cx);
    let alerts = tree.names(Role::Alert);
    assert!(
        alerts
            .iter()
            .any(|a| a == "This project expects Node.js 20, 18.19.0 is installed."),
        "{alerts:?}"
    );
    // Settings: the .env file is imported, its token as a secret.
    f.cx.simulate_resize(gpui::size(gpui::px(1500.0), gpui::px(2400.0)));
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Project(uuid, ProjectTab::Settings), window, cx);
    });
    f.cx.run_until_parked();
    assert!(testing::click(f.cx, Role::Button, "Import .env"));
    f.cx.run_until_parked();
    let tree = Tree::capture(f.cx);
    let rows = tree.names(Role::ListItem);
    assert!(rows.iter().any(|r| r == "PORT=3000"), "{rows:?}");
    assert!(rows.iter().any(|r| r.starts_with("API_TOKEN ")), "{rows:?}");
    let vars = f.services.environments.for_project(&id);
    assert!(
        vars.contains(&("API_TOKEN".to_string(), "abc".to_string())),
        "{vars:?}"
    );
    let profile = f.services.environments.profiles(&id).unwrap()[0].id.clone();
    let listed = f.services.environments.vars(&profile).unwrap();
    assert!(
        listed
            .iter()
            .any(|v| v.key == "API_TOKEN" && v.secret && v.value.is_empty())
    );
}

fn shows_row(cx: &mut VisualTestContext, wanted: &str) -> bool {
    Tree::capture(cx)
        .names(Role::Row)
        .iter()
        .any(|n| n.contains(wanted))
}

#[gpui::test]
fn a_workspace_filters_the_projects_and_keeps_its_layout(cx: &mut TestAppContext) {
    let f = open(cx);
    let bus = f.services.bus.clone();
    f.cx.update(|_, cx| nexora_ui::state::BusBridge::install(&bus, cx));
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let discovery = f.services.discovery.service().clone();
    let first = discovery.add_project(&one.path().display().to_string()).unwrap();
    discovery.add_project(&two.path().display().to_string()).unwrap();
    let name = |dir: &tempfile::TempDir| dir.path().file_name().unwrap().to_string_lossy().into_owned();
    let (one_name, two_name) = (name(&one), name(&two));
    let workspaces = f.services.workspaces.clone();
    let work = workspaces.create("Work").unwrap();
    workspaces
        .set_projects(&work, std::slice::from_ref(&first), true)
        .unwrap();
    assert!(testing::click(f.cx, Role::Link, "Projects"));
    f.cx.run_until_parked();
    assert!(shows_row(f.cx, &one_name) && shows_row(f.cx, &two_name));
    // In "Work", only its project, until "Show all".
    f.shell
        .update_in(f.cx, |s, window, cx| s.switch_workspace(&work, window, cx));
    f.cx.executor()
        .advance_clock(std::time::Duration::from_millis(50));
    f.cx.run_until_parked();
    assert!(
        Tree::capture(f.cx).find(Role::Button, "Work").is_some(),
        "the top bar names it"
    );
    assert!(shows_row(f.cx, &one_name) && !shows_row(f.cx, &two_name));
    assert!(testing::click(f.cx, Role::Button, "Show all"));
    f.cx.run_until_parked();
    assert!(shows_row(f.cx, &two_name));
    // Its layout: Tasks, and a sidebar without Notes.
    assert!(testing::click(f.cx, Role::Link, "Tasks"));
    f.shell.update(f.cx, |s, cx| {
        s.edit_layout(|l| l.set_hidden(Page::Notes, true), cx);
    });
    f.cx.run_until_parked();
    // Back to "All projects": its own layout comes back.
    f.shell.update_in(f.cx, |s, window, cx| {
        s.switch_workspace(nexora_workspaces::ALL, window, cx);
    });
    f.cx.run_until_parked();
    assert_eq!(
        f.shell.read_with(f.cx, |s, _| s.route()),
        Route::of(Page::Projects)
    );
    assert!(!f.shell.read_with(f.cx, |s, _| s.layout().is_hidden(Page::Notes)));
    f.shell
        .update_in(f.cx, |s, window, cx| s.switch_workspace(&work, window, cx));
    f.cx.run_until_parked();
    assert_eq!(f.shell.read_with(f.cx, |s, _| s.route()), Route::of(Page::Tasks));
    assert!(f.shell.read_with(f.cx, |s, _| s.layout().is_hidden(Page::Notes)));
    // Removing it keeps the project.
    workspaces.delete(&work).unwrap();
    assert_eq!(workspaces.active_id(), nexora_workspaces::ALL);
    assert!(
        f.services
            .projects
            .catalogue()
            .unwrap()
            .iter()
            .any(|p| p.id == first)
    );
}

#[gpui::test]
fn a_workspace_is_found_in_the_palette_and_its_rules_add_projects(cx: &mut TestAppContext) {
    let f = open(cx);
    let bus = f.services.bus.clone();
    f.cx.update(|_, cx| nexora_ui::state::BusBridge::install(&bus, cx));
    let dir = tempfile::tempdir().unwrap();
    let id = f
        .services
        .discovery
        .service()
        .add_project(&dir.path().display().to_string())
        .unwrap();
    let workspaces = f.services.workspaces.clone();
    let work = workspaces.create("Client").unwrap();
    let rules = nexora_workspaces::Rules {
        folders: vec![dir.path().display().to_string()],
        ..nexora_workspaces::Rules::default()
    };
    workspaces.set_rules(&work, &rules).unwrap();
    testing::keys(f.cx, "ctrl-k");
    f.cx.simulate_input("workspace: client");
    f.cx.executor()
        .advance_clock(std::time::Duration::from_millis(100));
    f.cx.run_until_parked();
    let options = Tree::capture(f.cx).names(Role::ListBoxOption);
    assert_eq!(
        options.first().map(String::as_str),
        Some("Workspace: Client"),
        "{options:?}"
    );
    testing::keys(f.cx, "enter");
    f.cx.run_until_parked();
    assert_eq!(workspaces.active_id(), work);
    assert_eq!(workspaces.visible().unwrap(), Some(std::iter::once(id).collect()));
}

#[gpui::test]
fn the_palette_finds_tasks_and_notes_in_the_full_text_index(cx: &mut TestAppContext) {
    let f = open(cx);
    f.services
        .tasks
        .create(&nexora_tasks::NewTask {
            title: "Corriger l'export".into(),
            description: "Le fichier CSV perd les accents".into(),
            status: nexora_tasks::Status::Todo,
            ..nexora_tasks::NewTask::default()
        })
        .unwrap();
    f.services
        .notes
        .create(&nexora_notes::NewNote {
            title: "Réunion export".into(),
            body: "Décisions".into(),
            project_id: None,
            folder_id: None,
        })
        .unwrap();
    testing::keys(f.cx, "ctrl-k");
    f.cx.simulate_input("t: csv");
    f.cx.executor()
        .advance_clock(std::time::Duration::from_millis(100));
    f.cx.run_until_parked();
    let options = Tree::capture(f.cx).names(Role::ListBoxOption);
    assert_eq!(options, ["Corriger l'export"]);
    for _ in 0..6 {
        f.cx.simulate_keystrokes("backspace");
    }
    f.cx.simulate_input("reunion");
    f.cx.executor()
        .advance_clock(std::time::Duration::from_millis(100));
    f.cx.run_until_parked();
    let options = Tree::capture(f.cx).names(Role::ListBoxOption);
    assert!(options.iter().any(|o| o == "Réunion export"), "{options:?}");
    assert!(testing::click(f.cx, Role::ListBoxOption, "Réunion export"));
    f.cx.executor()
        .advance_clock(std::time::Duration::from_millis(500));
    f.cx.run_until_parked();
    assert!(Tree::capture(f.cx).find(Role::Link, "Notes").is_some());
}

/// Keeps a failed push of a project that does not exist, and a workflow
/// that passed.
fn seed_notifications(f: &Fixture<'_>) {
    use crate::notifications::{Batcher, Category, Draft, Severity, Target, store};
    let mut batcher = Batcher::default();
    let draft = |key: &str, category, severity, message| Draft {
        key: key.into(),
        category,
        severity,
        message,
        many: None,
        description: None,
        target: Some(Target::Projects),
        persistent: false,
        source: crate::notifications::NOTIFIED,
    };
    let now = nexora_widgets::data::now_millis();
    let made = [
        draft(
            "a",
            Category::Git,
            Severity::Error,
            nexora_i18n::msg!("notifications-git-failed", operation = "push", project = "shop"),
        ),
        draft(
            "b",
            Category::GitHub,
            Severity::Success,
            nexora_i18n::msg!(
                "notifications-github-runPassed",
                workflow = "CI",
                project = "shop"
            ),
        ),
    ];
    for (i, draft) in made.into_iter().enumerate() {
        let at = now + i64::try_from(i).unwrap();
        for n in batcher.push(draft, at) {
            store(&f.services.db, &n).unwrap();
        }
    }
}

#[gpui::test]
fn the_notification_centre_filters_reads_and_opens(cx: &mut TestAppContext) {
    let f = open(cx);
    seed_notifications(&f);
    f.shell.update_in(f.cx, |s, window, cx| {
        s.run(crate::commands::Action::Notifications, window, cx);
    });
    f.cx.run_until_parked();
    let tree = Tree::capture(f.cx);
    assert!(tree.find(Role::Dialog, "Notifications").is_some());
    assert!(tree.find(Role::Link, "CI passed in shop").is_some());
    assert!(tree.find(Role::Link, "push failed in shop").is_some());
    assert!(tree.find(Role::Button, "Notifications, 2 unread").is_some());

    // "GitHub" is also a link of the sidebar: the filter is a button.
    assert!(testing::click(f.cx, Role::Button, "GitHub"));
    f.cx.run_until_parked();
    let tree = Tree::capture(f.cx);
    assert!(tree.find(Role::Link, "push failed in shop").is_none());
    assert!(testing::click(f.cx, Role::Button, "All"));
    f.cx.run_until_parked();

    // Opening one reads it, closes the panel and goes there.
    assert!(testing::click(f.cx, Role::Link, "push failed in shop"));
    f.cx.run_until_parked();
    assert_eq!(
        f.shell.read_with(f.cx, |s, _| s.route()),
        Route::of(Page::Projects)
    );
    assert!(Tree::capture(f.cx).find(Role::Dialog, "Notifications").is_none());
    assert_eq!(f.services.notifications.unread().unwrap(), 1);
}

#[gpui::test]
fn the_channels_of_a_category_are_chosen_in_the_settings(cx: &mut TestAppContext) {
    let mut f = open(cx);
    f.cx.simulate_resize(gpui::size(gpui::px(1500.0), gpui::px(1400.0)));
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Settings(SettingsSection::Notifications), window, cx);
    });
    // Each line has the same boxes: the click finds those of the last one.
    assert!(testing::click(f.cx, Role::CheckBox, "Sound"));
    assert!(testing::click(f.cx, Role::CheckBox, "In the window"));
    assert_eq!(
        setting(&mut f, nexora_settings::definitions::NOTIFY_EXTENSIONS),
        "center,system,sound"
    );
    assert!(testing::click(f.cx, Role::Switch, "Do not disturb"));
    assert!(
        f.services
            .settings
            .bool(nexora_settings::definitions::DO_NOT_DISTURB)
    );
}

#[gpui::test]
fn the_dashboard_shows_tasks_notes_and_notifications(cx: &mut TestAppContext) {
    let f = open(cx);
    seed_notifications(&f);
    let task = nexora_tasks::NewTask {
        title: "Ship it".into(),
        due: Some(crate::tasks::today()),
        ..Default::default()
    };
    f.services.tasks.create(&task).unwrap();
    f.services
        .tasks
        .create(&nexora_tasks::NewTask {
            title: "Some day".into(),
            ..Default::default()
        })
        .unwrap();
    let note = f
        .services
        .notes
        .create(&nexora_notes::NewNote {
            title: "Keep me".into(),
            ..Default::default()
        })
        .unwrap();
    f.services
        .notes
        .update(&[note], &[nexora_notes::Change::Pinned(true)])
        .unwrap();
    std::fs::write(
        crate::views::dashboard::layout::file(&f.services.paths.data),
        r#"{"widgets":[{"kind":"tasks","span":4,"rows":2},{"kind":"pinnedNotes","span":4,"rows":2},
            {"kind":"notifications","span":4,"rows":2}]}"#,
    )
    .unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::of(Page::Projects), window, cx);
        s.navigate(Route::of(Page::Dashboard), window, cx);
    });
    f.cx.run_until_parked();
    let links = Tree::capture(f.cx).names(Role::Link);
    for wanted in ["Ship it", "Keep me", "CI passed in shop"] {
        assert!(links.iter().any(|l| l == wanted), "{wanted}: {links:?}");
    }
    assert!(!links.iter().any(|l| l == "Some day"));
}

#[gpui::test]
fn the_palette_finds_settings_and_proposes_the_last_searches(cx: &mut TestAppContext) {
    let f = open(cx);
    let wait = |cx: &mut VisualTestContext| {
        cx.executor().advance_clock(std::time::Duration::from_millis(100));
        cx.run_until_parked();
    };
    testing::keys(f.cx, "ctrl-k");
    f.cx.simulate_input("@do not disturb");
    wait(f.cx);
    assert!(testing::click(f.cx, Role::ListBoxOption, "Do not disturb"));
    assert_eq!(
        f.shell.read_with(f.cx, |s, _| s.route()),
        Route::Settings(SettingsSection::Notifications)
    );
    // The search is proposed again, and typed when chosen.
    testing::keys(f.cx, "ctrl-k");
    assert!(testing::click(f.cx, Role::ListBoxOption, "@do not disturb"));
    let options = Tree::capture(f.cx).names(Role::ListBoxOption);
    assert_eq!(options.first().map(String::as_str), Some("Do not disturb"));
    testing::keys(f.cx, "escape");
    // Not once the history is off.
    f.services
        .settings
        .set(&[(nexora_settings::definitions::SEARCH_HISTORY, false.into())])
        .unwrap();
    testing::keys(f.cx, "ctrl-k");
    let options = Tree::capture(f.cx).names(Role::ListBoxOption);
    assert!(!options.iter().any(|o| o == "@do not disturb"));
    testing::keys(f.cx, "escape");
    // Ctrl+Shift+P goes straight to the commands.
    testing::keys(f.cx, "ctrl-shift-p");
    f.cx.simulate_input("terminals");
    wait(f.cx);
    testing::keys(f.cx, "enter");
    assert_eq!(
        f.shell.read_with(f.cx, |s, _| s.route()),
        Route::of(Page::Terminals)
    );
}

#[gpui::test]
fn the_search_page_keeps_its_words_and_opens_a_note(cx: &mut TestAppContext) {
    let f = open(cx);
    // The search waits for the end of the typing, then reads in the
    // background, one kind after the other.
    let wait = |cx: &mut VisualTestContext| {
        for _ in 0..3 {
            cx.executor().advance_clock(std::time::Duration::from_millis(300));
            cx.run_until_parked();
        }
    };
    f.services
        .notes
        .create(&nexora_notes::NewNote {
            title: "Invoice layout".into(),
            body: "Columns of the export".into(),
            ..Default::default()
        })
        .unwrap();
    testing::keys(f.cx, "ctrl-shift-f");
    assert_eq!(f.shell.read_with(f.cx, |s, _| s.route()), Route::of(Page::Search));
    // The field has the focus.
    f.cx.simulate_input("columns");
    f.cx.executor()
        .advance_clock(std::time::Duration::from_millis(300));
    wait(f.cx);
    assert!(testing::click(f.cx, Role::Button, "Invoice layout"));
    assert_eq!(f.shell.read_with(f.cx, |s, _| s.route()), Route::of(Page::Notes));
    // Back: the same search.
    testing::keys(f.cx, "alt-left");
    wait(f.cx);
    assert_eq!(f.shell.read_with(f.cx, |s, _| s.route()), Route::of(Page::Search));
    let names = Tree::capture(f.cx).names(Role::Button);
    assert!(names.contains(&"Invoice layout".to_string()), "{names:?}");
}

#[gpui::test]
fn a_task_is_linked_to_a_note_that_names_it_back(cx: &mut TestAppContext) {
    let f = open(cx);
    let bus = f.services.bus.clone();
    f.cx.update(|_, cx| nexora_ui::state::BusBridge::install(&bus, cx));
    f.cx.simulate_resize(gpui::size(gpui::px(1500.0), gpui::px(1000.0)));
    let task = nexora_tasks::NewTask {
        title: "Pay the invoice".into(),
        ..Default::default()
    };
    let task = f.services.tasks.create(&task).unwrap();
    for (title, body) in [("Invoices", ""), ("Diary", "Done: [[task:pay the INVOICE]]")] {
        let note = nexora_notes::NewNote {
            title: title.into(),
            body: body.into(),
            ..Default::default()
        };
        f.services.notes.create(&note).unwrap();
    }
    let show = |f: &mut Fixture<'_>| {
        let id = uuid::Uuid::parse_str(&task).unwrap();
        f.shell.update_in(f.cx, |s, window, cx| {
            s.run(crate::commands::Action::ShowTask(id), window, cx);
        });
        f.cx.run_until_parked();
    };
    let mut f = f;
    show(&mut f);
    // The note that names the task is there, and only linked there.
    assert!(
        Tree::capture(f.cx)
            .names(Role::Link)
            .contains(&"Diary".to_string())
    );
    assert!(testing::click(f.cx, Role::Button, "Link…"));
    f.cx.run_until_parked();
    f.cx.simulate_input("invoi");
    f.cx.executor()
        .advance_clock(std::time::Duration::from_millis(200));
    f.cx.run_until_parked();
    testing::keys(f.cx, "enter");
    // The event of the change reaches the views.
    f.cx.executor()
        .advance_clock(std::time::Duration::from_millis(50));
    f.cx.run_until_parked();
    let links = f.services.tasks.links(&task).unwrap();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].title, "Invoices");

    // From the note to the task, and back.
    assert!(testing::click(f.cx, Role::Link, "Invoices"));
    f.cx.run_until_parked();
    assert_eq!(f.shell.read_with(f.cx, |s, _| s.route()), Route::of(Page::Notes));
    assert!(testing::click(f.cx, Role::Button, "Pay the invoice"));
    f.cx.run_until_parked();
    assert_eq!(f.shell.read_with(f.cx, |s, _| s.route()), Route::of(Page::Tasks));
    assert!(testing::click(f.cx, Role::Button, "Remove the link to Invoices"));
    f.cx.run_until_parked();
    assert_eq!(f.services.tasks.links(&task).unwrap(), []);
}

#[gpui::test]
fn the_shortcuts_work_once_what_had_the_focus_is_gone(cx: &mut TestAppContext) {
    let f = open(cx);
    // Its field has the focus, and leaves with the page.
    testing::keys(f.cx, "ctrl-shift-f");
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::of(Page::Environments), window, cx);
    });
    f.cx.run_until_parked();
    f.cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    f.cx.run_until_parked();
    testing::keys(f.cx, "alt-left");
    assert_eq!(f.shell.read_with(f.cx, |s, _| s.route()), Route::of(Page::Search));
}

#[gpui::test]
fn the_palette_finds_files_commits_and_branches(cx: &mut TestAppContext) {
    if nexora_process::Runner::new().look_path("git").is_err() {
        return;
    }
    let f = open(cx);
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    std::fs::create_dir(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/export.rs"), "one\n").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "Write the CSV"]);
    git(dir, &["branch", "feature/invoices"]);
    let id = f
        .services
        .discovery
        .service()
        .add_project(&dir.display().to_string())
        .unwrap();
    let project = uuid::Uuid::parse_str(&id).unwrap();
    let look = |cx: &mut VisualTestContext, text: &str, wanted: &str| {
        cx.run_until_parked();
        testing::keys(cx, "ctrl-k");
        cx.simulate_input(text);
        // The debounce of the keys, then the wait before the slow sources.
        for _ in 0..2 {
            cx.executor().advance_clock(std::time::Duration::from_millis(200));
            cx.run_until_parked();
        }
        let options = Tree::capture(cx).names(Role::ListBoxOption);
        assert!(options.iter().any(|o| o == wanted), "{text}: {options:?}");
        assert!(testing::click(cx, Role::ListBoxOption, wanted));
        cx.run_until_parked();
    };
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Project(project, ProjectTab::Overview), window, cx);
    });
    let route = |f: &mut Fixture<'_>| f.shell.read_with(f.cx, |s, _| s.route());
    let mut f = f;
    look(f.cx, "f:export", "export.rs");
    assert_eq!(route(&mut f), Route::Project(project, ProjectTab::Files));
    look(f.cx, "c:csv", "Write the CSV");
    assert_eq!(route(&mut f), Route::Project(project, ProjectTab::Git));
    look(f.cx, "b:invoices", "feature/invoices");
    assert_eq!(route(&mut f), Route::Project(project, ProjectTab::Git));
    let tree = Tree::capture(f.cx);
    // Only the branch found is listed.
    assert!(tree.find(Role::Button, "Actions of feature/invoices").is_some());
    assert!(tree.find(Role::Button, "Actions of main").is_none());
    // Without a prefix, they come under the other results.
    look(f.cx, "export", "export.rs");
    assert_eq!(route(&mut f), Route::Project(project, ProjectTab::Files));
}

#[gpui::test]
fn the_variables_of_a_snippet_are_asked_before_the_copy(cx: &mut TestAppContext) {
    let f = open(cx);
    f.cx.simulate_resize(gpui::size(gpui::px(1500.0), gpui::px(900.0)));
    let copied =
        |cx: &mut VisualTestContext| cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    let id = f
        .services
        .snippets
        .put(
            None,
            &nexora_snippets::Draft {
                title: "Push".into(),
                code: "git push ${2:remote} ${1:branch}".into(),
                ..nexora_snippets::Draft::default()
            },
        )
        .unwrap();
    f.cx.simulate_keystrokes("ctrl-k");
    f.cx.run_until_parked();
    f.cx.simulate_input("s:push");
    f.cx.run_until_parked();
    f.cx.simulate_keystrokes("enter");
    f.cx.run_until_parked();
    // The first variable has the focus; the second is left empty.
    f.cx.simulate_input("main");
    f.cx.run_until_parked();
    assert_eq!(copied(f.cx), None);
    f.cx.simulate_keystrokes("enter");
    f.cx.run_until_parked();
    assert_eq!(copied(f.cx).as_deref(), Some("git push remote main"));
    let all = f.services.snippets.list().unwrap();
    assert_eq!((all[0].id.as_str(), all[0].uses), (id.as_str(), 1));
}

#[gpui::test]
fn a_snippet_is_made_from_the_selection(cx: &mut TestAppContext) {
    let f = open(cx);
    f.cx.simulate_resize(gpui::size(gpui::px(1500.0), gpui::px(900.0)));
    // Nothing selected: nothing opens.
    f.cx.simulate_keystrokes("ctrl-alt-s");
    f.cx.run_until_parked();
    assert_eq!(
        f.shell.read_with(f.cx, |s, _| s.route()),
        Route::of(Page::Dashboard)
    );
    f.cx.update(|_, cx| {
        nexora_ui::selection::used(
            |_| {
                Some(nexora_ui::selection::Selected {
                    text: "SELECT 1;".into(),
                    language: "sql".into(),
                })
            },
            cx,
        );
    });
    f.cx.simulate_keystrokes("ctrl-alt-s");
    f.cx.run_until_parked();
    assert_eq!(
        f.shell.read_with(f.cx, |s, _| s.route()),
        Route::of(Page::Snippets)
    );
    f.cx.executor()
        .advance_clock(std::time::Duration::from_millis(1200));
    f.cx.run_until_parked();
    f.cx.simulate_input("One");
    f.cx.simulate_keystrokes("enter");
    f.cx.executor()
        .advance_clock(std::time::Duration::from_millis(1200));
    f.cx.run_until_parked();
    let all = f.services.snippets.list().unwrap();
    assert_eq!(
        (
            all[0].title.as_str(),
            all[0].code.as_str(),
            all[0].language.as_str()
        ),
        ("One", "SELECT 1;", "sql")
    );
}

#[gpui::test]
fn a_workspace_goes_to_a_file_and_comes_back(cx: &mut TestAppContext) {
    use crate::views::dashboard::layout::{Kind, Layout as Widgets, Shortcut};
    use nexora_terminal::store::Profile;
    let f = open(cx);
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let discovery = f.services.discovery.service().clone();
    let first = discovery.add_project(&one.path().display().to_string()).unwrap();
    let second = discovery.add_project(&two.path().display().to_string()).unwrap();
    let workspaces = f.services.workspaces.clone();
    let store = f.services.terminal.store();
    let work = workspaces.create("Work").unwrap();
    workspaces
        .set_projects(&work, &[first.clone(), second.clone()], true)
        .unwrap();
    let tag = f.services.projects.create_tag("client", &[]).unwrap();
    let rules = nexora_workspaces::Rules {
        tags: vec![tag.id.clone()],
        ..nexora_workspaces::Rules::default()
    };
    workspaces.set_rules(&work, &rules).unwrap();
    let mut widgets = Widgets::default();
    widgets.remove(Kind::Discovery);
    let url = Shortcut::Url("https://example.com/board".into());
    for shortcut in [
        Shortcut::Project(first.clone()),
        url.clone(),
        Shortcut::Command("local".into()),
    ] {
        widgets.add_shortcut(shortcut);
    }
    widgets.save(&workspaces.dashboard_file(&work)).unwrap();
    let mut profile = Profile {
        project_id: first.clone(),
        name: "Server".into(),
        kind: "custom".into(),
        dir_mode: "project".into(),
        startup: "npm start".into(),
        ..Profile::default()
    };
    profile.env.insert("TOKEN".into(), "hidden-value".into());
    let profile = store.save_profile(profile).unwrap();
    store.approve_startup(&profile.id).unwrap();

    // The copy has the dashboard; removing it removes the file.
    let copy = workspaces.duplicate(&work, "Copy").unwrap();
    let copied = workspaces.dashboard_file(&copy);
    assert_eq!(Widgets::load(&copied).shortcuts().len(), 3);
    workspaces.delete(&copy).unwrap();
    assert!(!copied.exists());

    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("work.json");
    workspaces.export(&work, store, &file).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("hidden-value") && !text.contains("TOKEN"));
    // As if on another computer: no such tag, profile nor second project.
    store.delete_profile(&profile.id).unwrap();
    f.services.projects.delete_tag(&tag.id).unwrap();
    let gone = two.path().file_name().unwrap().to_string_lossy().into_owned();
    std::fs::write(&file, text.replace(&gone, "elsewhere")).unwrap();

    let done = workspaces.import(&file, store).unwrap();
    assert_eq!((done.name.as_str(), done.missing.len()), ("Work", 1));
    let back = workspaces.get(&done.id).unwrap();
    assert_eq!(back.projects, std::slice::from_ref(&first));
    let tags = f.services.projects.tags().unwrap();
    assert_eq!(tags.len(), 1);
    assert_eq!(back.rules.tags, [tags[0].tag.id.clone()]);
    let widgets = Widgets::load(&workspaces.dashboard_file(&done.id));
    assert_eq!(widgets.shortcuts(), [Shortcut::Project(first.clone()), url]);
    assert!(!widgets.contains(Kind::Discovery));
    let profiles = store.profiles(&first).unwrap();
    let server = profiles.iter().find(|p| p.name == "Server").unwrap();
    assert_eq!((server.startup.as_str(), server.approved), ("npm start", false));
    // Read again, the profile is not added twice.
    workspaces.import(&file, store).unwrap();
    assert_eq!(store.profiles(&first).unwrap().len(), profiles.len());

    // A file that is not one leaves nothing.
    let before = workspaces.list().unwrap().len();
    std::fs::write(&file, "{}").unwrap();
    assert!(workspaces.import(&file, store).is_err());
    assert_eq!(workspaces.list().unwrap().len(), before);
}

#[gpui::test]
fn the_workspaces_are_managed_in_the_settings(cx: &mut TestAppContext) {
    use crate::nav::SettingsSection;
    let f = open(cx);
    let bus = f.services.bus.clone();
    f.cx.update(|_, cx| nexora_ui::state::BusBridge::install(&bus, cx));
    let workspaces = f.services.workspaces.clone();
    let alpha = workspaces.create("Alpha").unwrap();
    let beta = workspaces.create("Beta").unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Settings(SettingsSection::Workspaces), window, cx);
    });
    f.cx.run_until_parked();
    let settle = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_millis(50));
        cx.run_until_parked();
    };
    let order = || {
        let list = workspaces.list().unwrap();
        list.into_iter().map(|w| w.name).collect::<Vec<_>>()
    };
    assert!(testing::click(f.cx, Role::Button, "Actions for Beta"));
    f.cx.run_until_parked();
    assert!(testing::click(f.cx, Role::MenuItem, "Move up"));
    settle(f.cx);
    assert_eq!(order(), ["", "Beta", "Alpha"]);
    // Renaming one that is not active starts from its own name.
    assert!(testing::click(f.cx, Role::Button, "Actions for Beta"));
    f.cx.run_until_parked();
    assert!(testing::click(f.cx, Role::MenuItem, "Rename…"));
    f.cx.run_until_parked();
    f.cx.simulate_input("Gamma");
    assert!(testing::click(f.cx, Role::Button, "Save"));
    settle(f.cx);
    assert_eq!(order().len(), 3);
    assert_ne!(workspaces.get(&beta).unwrap().name, "Beta");
    // The last button of that name is the one of the last workspace.
    assert!(testing::click(f.cx, Role::Button, "Switch to it"));
    settle(f.cx);
    assert_eq!(workspaces.active_id(), alpha);
}

/// The windows open, but the main one of `f`.
fn others(f: &mut Fixture<'_>) -> Vec<gpui::WindowHandle<Shell>> {
    f.cx.run_until_parked();
    f.cx.update(|window, cx| {
        let main = window.window_handle().window_id();
        cx.windows()
            .into_iter()
            .filter(|w| w.window_id() != main)
            .filter_map(|w| w.downcast())
            .collect()
    })
}

#[gpui::test]
fn a_project_has_one_window_of_its_own(cx: &mut TestAppContext) {
    let mut f = open(cx);
    let dir = tempfile::tempdir().unwrap();
    let id = f
        .services
        .discovery
        .service()
        .add_project(&dir.path().display().to_string())
        .unwrap();
    let id = uuid::Uuid::parse_str(&id).unwrap();
    let project = |tab| Route::Project(id, tab);
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(project(ProjectTab::Files), window, cx);
    });
    for _ in 0..2 {
        let services = f.services.clone();
        f.cx.update(|_, cx| crate::windows::open_project(services, id, cx));
        assert_eq!(others(&mut f).len(), 1, "asked again, the same window comes");
    }
    let apart = others(&mut f)[0];
    // The main window lets it go, and sends its links there.
    f.shell
        .update_in(f.cx, |s, _, _| assert_eq!(s.route(), Route::of(Page::Projects)));
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(project(ProjectTab::Git), window, cx);
    });
    f.cx.run_until_parked();
    let route =
        |cx: &mut VisualTestContext| cx.update(|_, cx| apart.read_with(cx, |s, _| s.route()).unwrap());
    assert_eq!(route(f.cx), project(ProjectTab::Git));
    f.shell
        .update_in(f.cx, |s, _, _| assert_eq!(s.route(), Route::of(Page::Projects)));
    // Going back in the history does not take the project from its window.
    f.shell.update_in(f.cx, |s, window, cx| {
        s.run(crate::commands::Action::Back, window, cx);
    });
    f.cx.run_until_parked();
    f.shell
        .update_in(f.cx, |s, _, _| assert_eq!(s.route(), Route::of(Page::Projects)));
    // Another page asked there opens in the main window.
    f.cx.update(|_, cx| {
        apart
            .update(cx, |s, window, cx| s.navigate(Route::of(Page::Tasks), window, cx))
            .unwrap();
    });
    f.cx.run_until_parked();
    assert!(matches!(route(f.cx), Route::Project(shown, _) if shown == id));
    f.shell
        .update_in(f.cx, |s, _, _| assert_eq!(s.route(), Route::of(Page::Tasks)));
    // Closed, the project is shown by the main window again.
    f.cx.update(|_, cx| apart.update(cx, |_, window, _| window.remove_window()).unwrap());
    assert_eq!(others(&mut f).len(), 0);
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(project(ProjectTab::Git), window, cx);
        assert_eq!(s.route(), project(ProjectTab::Git));
    });
}

#[cfg(windows)]
#[gpui::test]
fn a_terminal_tab_moves_to_its_own_window_and_back(cx: &mut TestAppContext) {
    use crate::views::terminal::Surface;
    let mut f = open(cx);
    testing::keys(f.cx, "ctrl-j");
    let ws = terminals(f.cx);
    let tab =
        f.cx.update(|_, cx| ws.read(cx).active_tab(Surface::Bottom).unwrap().id.clone());
    let move_out = |f: &mut Fixture<'_>| {
        let (services, tab) = (f.services.clone(), tab.clone());
        f.cx.update(|_, cx| crate::windows::open_terminals(services, tab, cx));
        others(f)[0]
    };
    let shown = |cx: &mut VisualTestContext| cx.update(|_, cx| ws.read(cx).tabs(Surface::Bottom).len());
    let apart = move_out(&mut f);
    assert_eq!(shown(f.cx), 0);
    f.cx.update(|_, cx| apart.update(cx, |_, window, _| window.remove_window()).unwrap());
    assert_eq!(others(&mut f).len(), 0);
    assert_eq!(shown(f.cx), 1, "it runs on in the main window");
    assert_eq!(f.services.terminals.list().len(), 1);
    // The window of a terminal that is closed closes.
    let apart = move_out(&mut f);
    let session = f.services.terminals.list()[0].id.clone();
    f.cx.update(|_, cx| {
        apart
            .update(cx, |_, window, cx| {
                ws.update(cx, |w, cx| w.close(&session, window, cx));
            })
            .unwrap();
    });
    assert_eq!(others(&mut f).len(), 0);
    assert!(f.services.terminals.list().is_empty());
}

#[gpui::test]
fn settings_are_imported_after_a_look_and_reset(cx: &mut TestAppContext) {
    use nexora_settings::definitions::{FONT_SIZE, REDUCE_MOTION, THEME};
    let f = open(cx);
    let settings = f.services.settings.clone();
    let shell = f.shell.downgrade();
    let transfer = f.cx.update(|_, cx| {
        gpui::AppContext::new(cx, |_| {
            crate::views::settings_transfer::SettingsTransfer::new(settings.clone(), shell)
        })
    });
    let text = r#"{"format":"nexora-settings","version":1,"settings":
        {"appearance.theme":"light","appearance.fontSize":15,"git.path":"x"}}"#;
    transfer.update_in(f.cx, |s, window, cx| {
        s.show(text, window, cx);
        s.pick_for_test(FONT_SIZE, false, cx);
        s.answer_for_test(true, window, cx);
    });
    f.cx.run_until_parked();
    assert_eq!(settings.string(THEME), "light");
    assert_eq!(settings.int(FONT_SIZE), 13, "unchecked");
    // A section is reset alone.
    settings.set(&[(REDUCE_MOTION, serde_json::json!(true))]).unwrap();
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Settings(SettingsSection::Terminal), window, cx);
    });
    f.cx.run_until_parked();
    assert!(!testing::click(f.cx, Role::Button, "Reset this section"));
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Settings(SettingsSection::Appearance), window, cx);
    });
    f.cx.run_until_parked();
    assert!(testing::click(f.cx, Role::Button, "Reset this section"));
    f.cx.run_until_parked();
    assert!(testing::click(f.cx, Role::Button, "Reset"));
    f.cx.run_until_parked();
    assert_eq!(settings.string(THEME), "system");
    assert!(!settings.bool(REDUCE_MOTION));
}

#[gpui::test]
fn the_statistics_are_counted_and_forgotten(cx: &mut TestAppContext) {
    use crate::stats::Topic;
    use nexora_monitoring::Period;
    if nexora_process::Runner::new().look_path("git").is_err() {
        return;
    }
    let f = open(cx);
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    git(dir, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.com"),
        ("commit.gpgsign", "false"),
    ] {
        git(dir, &["config", key, value]);
    }
    git(dir, &["commit", "-q", "--allow-empty", "-m", "first"]);
    git(
        dir,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "of somebody else",
            "--author=Other <other@example.com>",
        ],
    );
    let id = f
        .services
        .discovery
        .service()
        .add_project(&dir.display().to_string())
        .unwrap();
    let stats = &f.services.stats;
    let commits = || {
        let report = stats.report(Period::Week).unwrap();
        report.commits.map(|c| c.days.values().sum::<u64>())
    };
    stats.count_commits(true).unwrap();
    assert_eq!(commits(), Some(1), "only those of the user");
    // The branch moved: counted again, not added.
    git(dir, &["commit", "-q", "--allow-empty", "-m", "second"]);
    stats.count_commits(false).unwrap();
    assert_eq!(commits(), Some(1), "counted lately");
    stats.count_commits(true).unwrap();
    assert_eq!(commits(), Some(2));

    stats.terminal_opened();
    stats.terminal_opened();
    let opened = || {
        let report = stats.report(Period::Week).unwrap();
        report.terminals.map(|t| t.days.values().sum::<u64>())
    };
    assert_eq!(opened(), Some(2));

    // Nothing is measured until the user asks for it.
    assert!(!stats.touched(&id));
    stats.keep_time(&id).unwrap();
    let settings = &f.services.settings;
    settings.set(&[(Topic::Time.key(), true.into())]).unwrap();
    assert!(stats.touched(&id));
    assert!(!stats.touched(&id), "not at each key");
    stats.keep_time(&id).unwrap();
    stats.keep_time(&id).unwrap();
    let store = nexora_monitoring::Store::new(f.services.db.clone());
    let sessions = || {
        f.services
            .db
            .read(|c| {
                Ok(
                    c.query_row("SELECT COUNT(*) FROM usage_sessions", [], |r| r.get::<_, i64>(0))
                        .unwrap(),
                )
            })
            .unwrap()
    };
    assert_eq!(sessions(), 1, "one session, made longer");

    // Turned off: what was counted goes.
    settings
        .set(&[
            (Topic::Time.key(), false.into()),
            (Topic::Commits.key(), false.into()),
            (Topic::Terminals.key(), false.into()),
        ])
        .unwrap();
    assert_eq!((commits(), opened()), (None, None));
    let gone =
        || sessions() == 0 && store.commits(0).unwrap().is_empty() && store.terminals(0).unwrap().is_empty();
    for _ in 0..100 {
        if gone() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(gone());
    stats.terminal_opened();
    stats.count_commits(true).unwrap();
    assert!(gone(), "nothing more is written");
}

#[gpui::test]
fn the_statistics_page_is_shown(cx: &mut TestAppContext) {
    let f = open(cx);
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Page(Page::Statistics), window, cx);
    });
    for _ in 0..4 {
        f.cx.run_until_parked();
        f.cx.executor().advance_clock(std::time::Duration::from_secs(1));
    }
    let tree = Tree::capture(f.cx);
    assert!(
        tree.find(Role::Button, "Export as CSV").is_some(),
        "{:?}",
        tree.names(Role::Button)
    );
}

#[gpui::test]
fn a_module_turned_off_leaves_the_interface(cx: &mut TestAppContext) {
    const NOTES: &str = "com.nexora.notes";
    let f = open_live(cx);
    let link = |cx: &mut VisualTestContext| Tree::capture(cx).find(Role::Link, "Notes").is_some();
    let command = |s: &Entity<Shell>, cx: &mut VisualTestContext| {
        s.update(cx, |s, _| s.commands().iter().any(|c| c.id == "notes.new"))
    };
    assert!(link(f.cx) && command(&f.shell, f.cx));
    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Page(Page::Notes), window, cx);
    });
    f.services.extensions.set(NOTES, false).unwrap();
    f.cx.run_until_parked();
    f.cx.executor().advance_clock(std::time::Duration::from_secs(1));
    f.cx.run_until_parked();
    assert!(!link(f.cx) && !command(&f.shell, f.cx));
    assert!(!f.services.extensions.searches(crate::search::Source::Note));
    // The page says so, and gives the module back.
    assert!(testing::click(f.cx, Role::Button, "Install"));
    f.cx.run_until_parked();
    f.cx.executor().advance_clock(std::time::Duration::from_secs(1));
    f.cx.run_until_parked();
    assert!(f.services.extensions.enabled(NOTES));
    assert!(link(f.cx) && command(&f.shell, f.cx));

    f.shell.update_in(f.cx, |s, window, cx| {
        s.navigate(Route::Page(Page::Extensions), window, cx);
    });
    f.cx.run_until_parked();
    // Uninstalling asks first.
    assert!(testing::click(f.cx, Role::ListItem, "Snippets"));
    f.cx.run_until_parked();
    assert!(testing::click(f.cx, Role::Button, "Uninstall"));
    f.cx.run_until_parked();
    assert!(f.services.extensions.enabled("com.nexora.snippets"));
    assert!(testing::click(f.cx, Role::Button, "Uninstall"));
    f.cx.run_until_parked();
    assert!(!f.services.extensions.enabled("com.nexora.snippets"));
}

#[gpui::test]
fn the_files_of_the_last_projects_only_stay_in_memory(cx: &mut TestAppContext) {
    use crate::views::files::FilesView;
    let f = open(cx);
    let dir = tempfile::tempdir().unwrap();
    let ids: Vec<String> = (0..12)
        .map(|n| {
            let path = dir.path().join(format!("project-{n}"));
            std::fs::create_dir_all(&path).unwrap();
            let service = f.services.discovery.service();
            service.add_project(&path.display().to_string()).unwrap()
        })
        .collect();
    let services = f.services.clone();
    f.cx.update(|window, cx| {
        for id in &ids {
            FilesView::kept(id.clone(), &services, window, cx);
        }
        assert_eq!(FilesView::kept_projects(cx), ids[4..]);
        // Seen again: it becomes the last one.
        FilesView::kept(ids[5].clone(), &services, window, cx);
        FilesView::kept(ids[0].clone(), &services, window, cx);
        let kept = FilesView::kept_projects(cx);
        assert_eq!(kept.len(), 8);
        assert!(kept.contains(&ids[5]) && !kept.contains(&ids[4]), "{kept:?}");
    });
}

/// The highest place of the entities: a new one takes the first free one,
/// so it only grows with those that live.
fn entities(cx: &mut VisualTestContext) -> u64 {
    let places: Vec<Entity<u8>> = (0..64).map(|_| cx.new(|_| 0)).collect();
    let place = |e: &Entity<u8>| e.entity_id().as_u64() & u64::from(u32::MAX);
    places.iter().map(place).max().unwrap_or_default()
}

#[gpui::test]
fn a_page_left_keeps_nothing(cx: &mut TestAppContext) {
    let f = open(cx);
    let dir = tempfile::tempdir().unwrap();
    let service = f.services.discovery.service();
    let id = service.add_project(&dir.path().display().to_string()).unwrap();
    let id = uuid::Uuid::parse_str(&id).unwrap();
    let tabs = ProjectTab::ALL
        .into_iter()
        .filter(|t| *t != ProjectTab::Terminals);
    let routes: Vec<Route> = Page::ALL
        .into_iter()
        .map(Route::of)
        .chain(SettingsSection::ALL.into_iter().map(Route::Settings))
        .chain(tabs.map(|t| Route::Project(id, t)))
        .collect();
    let mut tour = |laps: usize| {
        for route in std::iter::repeat_n(&routes, laps).flatten() {
            f.shell
                .update_in(f.cx, |s, window, cx| s.navigate(*route, window, cx));
            f.cx.run_until_parked();
        }
        entities(f.cx)
    };
    let before = tour(1);
    // One entity left by one page would make four more.
    let after = tour(4);
    assert!(after <= before + 3, "{before} entities, then {after}");
}

#[gpui::test]
fn the_tasks_and_notes_of_a_removed_project_stay_unless_asked(cx: &mut TestAppContext) {
    let f = open(cx);
    let s = f.services.clone();
    let folder = tempfile::tempdir().unwrap();
    let add = |name: &str| {
        let path = folder.path().join(name);
        std::fs::create_dir(&path).unwrap();
        let id = s.projects.add_folder(&path.to_string_lossy()).unwrap();
        s.tasks
            .create(&nexora_tasks::NewTask {
                title: format!("task {name}"),
                project_id: Some(id.clone()),
                ..Default::default()
            })
            .unwrap();
        s.notes
            .create(&nexora_notes::NewNote {
                title: format!("note {name}"),
                body: String::new(),
                project_id: Some(id.clone()),
                folder_id: None,
            })
            .unwrap();
        id
    };
    let (kept, thrown) = (add("a"), add("b"));
    s.projects.remove(&[kept], true, false).unwrap();
    s.projects.remove(&[thrown], true, true).unwrap();
    let tasks = s.tasks.catalogue().unwrap().tasks;
    let notes = s.notes.catalogue().unwrap().notes;
    assert_eq!(tasks.len(), 1);
    assert_eq!((tasks[0].title.as_str(), &tasks[0].project_id), ("task a", &None));
    assert_eq!(notes.len(), 1);
    assert_eq!((notes[0].title.as_str(), &notes[0].project_id), ("note a", &None));
    assert_eq!(s.tasks.trash().unwrap()[0].title, "task b");
    assert_eq!(s.notes.trash().unwrap()[0].title, "note b");
    // The folders are still there.
    assert!(folder.path().join("b").is_dir());
}
