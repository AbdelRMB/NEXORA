//! The scenarios, on the real application. They open windows:
//! `cargo xtask e2e` runs them, in English, in French and in the
//! pseudo-language; `cargo xtask test` leaves them out.
#![cfg(windows)]

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use nexora_e2e::computer::{Computer, Role};
use nexora_e2e::{App, Control, Key, World};
use nexora_github::fake::{DeviceAnswer, Failure};
use nexora_i18n::{Msg, msg};
use serde_json::json;

/// Opens the page `nav` of the sidebar.
fn page(app: &App, nav: &Msg) {
    app.page(nav);
}

/// Waits for something outside the window (a file, a commit).
fn wait_for(what: &str, test: impl Fn() -> bool) {
    let start = Instant::now();
    while !test() {
        assert!(start.elapsed() < Duration::from_secs(25), "never: {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Opens the view of the project `name`, once it is found.
fn open_project(app: &App, name: &str) {
    page(app, &msg!("shell-nav-projects"));
    app.open(&app.row(name));
    app.find(Control::LINK, &app.t(&msg!("views-project-tabs-overview")));
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_first_start_finds_the_projects_and_opens_one() {
    let world = World::new();
    world.repository("demo");
    world.repository("autre projet é");
    let app = world.start();
    page(&app, &msg!("shell-nav-projects"));
    app.row("demo");
    app.row("autre projet é");
    app.fill(&app.t(&msg!("projects-toolbar-search")), "autre");
    app.gone("demo");
    app.open(&app.row("autre projet é"));
    app.see(&app.t(&msg!("views-project-overview")));
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_file_is_staged_and_committed() {
    let world = World::new();
    let dir = world.repository("demo");
    std::fs::write(dir.join("new.txt"), "hello\n").unwrap();
    let app = world.start();
    // Opened before the search of the computer ends: the page must follow.
    page(&app, &msg!("shell-nav-github"));
    app.click(Control::BUTTON, &msg!("git-changes-stageFile", path = "new.txt"));
    wait_for("the file is staged", || {
        world.git(&dir, &["diff", "--cached", "--name-only"]) == "new.txt"
    });
    app.find(
        Control::BUTTON,
        &app.t(&msg!("git-changes-unstageFile", path = "new.txt")),
    );
    app.fill(&app.t(&msg!("git-commit-title")), "feat: new file");
    // The default branch asks first. The button waits for Git to confirm
    // what is staged.
    let asked = app.t(&msg!("git-commit-confirmTitle"));
    wait_for("the confirmation", || {
        let open = app.elements().iter().any(|e| e.name == asked);
        if !open {
            app.click(Control::BUTTON, &msg!("git-commit-button", branch = "main"));
        }
        open
    });
    app.click(Control::BUTTON, &msg!("git-commit-confirm"));
    wait_for("the commit", || {
        world.git(&dir, &["log", "-1", "--format=%s"]) == "feat: new file"
    });
    app.click(Control::TAB, &msg!("git-desktop-history"));
    app.see("feat: new file");
    assert_eq!(world.git(&dir, &["status", "--porcelain"]), "");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_saved_command_runs_in_a_terminal() {
    let world = World::new();
    let dir = world.repository("demo");
    let app = world.start();
    open_project(&app, "demo");
    app.click(Control::LINK, &msg!("views-project-tabs-terminals"));
    app.click(Control::RADIO, &msg!("terminal-project-commands"));
    app.click(Control::BUTTON, &msg!("terminal-commands-new"));
    app.fill(&app.t(&msg!("terminal-commands-name")), "Mark");
    app.fill(
        &app.t(&msg!("terminal-commands-command")),
        "git branch made-by-nexora",
    );
    app.click(Control::BUTTON, &msg!("terminal-commands-save"));
    app.click(Control::BUTTON, &msg!("terminal-commands-run", name = "Mark"));
    // Nothing runs without the approval of the user.
    app.see(&app.t(&msg!("terminal-consent-title", name = "Mark")));
    assert_eq!(world.git(&dir, &["branch", "--list", "made-by-nexora"]), "");
    app.click(Control::BUTTON, &msg!("terminal-consent-run"));
    wait_for("the command ran", || {
        !world
            .git(&dir, &["branch", "--list", "made-by-nexora"])
            .is_empty()
    });
    // What a terminal holds can be written in a file.
    app.menu_of(&app.find(Control::TAB, "Mark"));
    app.find(Control::MENU_ITEM, &app.t(&msg!("terminal-tabs-exportHtml")));
    app.shot("terminal-menu");
    app.press(Key::Escape);
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn an_account_connects_and_reads_github() {
    let world = World::new();
    world.github.with(|s| {
        let (commit, blob, made) = ("a".repeat(40), "b".repeat(40), "d".repeat(40));
        let repo = |path: &str| format!("/repos/octo/demo{path}");
        s.routes.extend([
            (
                repo("/branches"),
                json!([{"name": "main", "commit": {"sha": commit}}]),
            ),
            (repo("/tags"), json!([])),
            (
                repo(&format!("/git/trees/{commit}")),
                json!({"tree": [{"path": "remote.rs", "mode": "100644", "type": "blob", "sha": blob, "size": 12}]}),
            ),
            (repo(&format!("/git/blobs/{blob}")), json!("fn main() {}")),
            (
                repo("/commits"),
                json!([{"sha": commit, "commit": {"message": "First"}}]),
            ),
            (
                "/notifications".into(),
                json!([{
                    "id": "1", "unread": true, "reason": "mention", "updated_at": "2026-12-01T10:00:00Z",
                    "subject": {"title": "Zoom is broken", "type": "Issue",
                        "url": "https://api.github.com/repos/octo/demo/issues/7"},
                    "repository": {"full_name": "octo/demo"},
                }]),
            ),
            (repo(&format!("/git/commits/{commit}")), json!({"sha": commit, "tree": {"sha": blob}})),
            (
                repo(&format!("/git/trees/{made}")),
                json!({"tree": [{"path": "renamed.rs", "mode": "100644", "type": "blob", "sha": blob, "size": 12}]}),
            ),
        ]);
        for path in ["blobs", "trees", "commits"] {
            s.write_routes
                .insert(format!("POST {}", repo(&format!("/git/{path}"))), (201, json!({"sha": made})));
        }
        s.write_routes.insert(
            format!("PATCH {}", repo("/git/refs/heads/main")),
            (200, json!({"ref": "refs/heads/main"})),
        );
    });
    world.repository("demo");
    let app = world.start();
    page(&app, &msg!("shell-nav-github"));
    app.click(Control::TAB, &msg!("github-page-repositories"));
    app.row("octo/demo");
    app.click(Control::BUTTON, &msg!("github-settings-connect"));
    app.click(Control::BUTTON, &msg!("github-connect-start"));
    // The simulated GitHub approves at the first question.
    app.gone(&app.t(&msg!("github-settings-connect")));
    wait_for("the repository is asked for", || {
        world.github.count("/repos/octo/demo") > 0
    });
    // Its code is read on GitHub, without a clone.
    app.click(Control::TAB, &msg!("github-page-current"));
    app.click(Control::TAB, &msg!("git-desktop-code"));
    app.click_named(Control::TREE_ITEM, "remote.rs");
    // The tab of the code, below that of the repository.
    app.click_last(Control::TAB, &app.t(&msg!("github-code-history")));
    app.find(Control::BUTTON, &app.t(&msg!("github-code-browse")));
    // Renamed there, by a commit.
    app.click(Control::BUTTON, &msg!("github-edit-edit"));
    let path = app.t(&msg!("github-edit-path"));
    app.click_named(Control::EDIT, &path);
    for _ in 0.."remote.rs".len() {
        app.press(Key::Backspace);
    }
    app.type_text("renamed.rs");
    app.click(Control::BUTTON, &msg!("github-edit-propose"));
    app.click(Control::BUTTON, &msg!("github-edit-commit", branch = "main"));
    app.find(Control::TREE_ITEM, "renamed.rs");
    assert_eq!(world.github.count("/repos/octo/demo/git/refs/heads/main"), 1);
    // The inbox too.
    app.click(Control::TAB, &msg!("github-page-notifications"));
    app.find(Control::BUTTON, "Zoom is broken");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_task_goes_through_the_board() {
    let world = World::new();
    let app = world.start();
    page(&app, &msg!("shell-nav-tasks"));
    app.fill(&app.t(&msg!("tasks-new")), "Write the tests");
    app.press(Key::Enter);
    app.click(Control::RADIO, &msg!("tasks-mode-board"));
    app.click_named(Control::BUTTON, "Write the tests");
    app.click(Control::BUTTON, &msg!("tasks-finish"));
    app.find(Control::BUTTON, &app.t(&msg!("tasks-reopen")));
    app.close();
    // It is still there at the next start, on the page left open.
    let app = world.start();
    app.find(Control::BUTTON, "Write the tests");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_note_links_to_another() {
    let world = World::new();
    let app = world.start();
    page(&app, &msg!("shell-nav-notes"));
    let title = app.t(&msg!("notes-title"));
    for (name, text) in [("Target ", "The end"), ("Start ", "Go to [[Target ]]")] {
        app.click(Control::BUTTON, &msg!("notes-new"));
        app.fill(&title, name);
        app.click_named(Control::EDIT, &app.t(&msg!("notes-text")));
        app.type_text(text);
        app.see(name);
    }
    app.click(Control::RADIO, &msg!("notes-mode-preview"));
    app.see("Go to");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_palette_opens_a_page() {
    let world = World::new();
    let app = world.start();
    app.click(Control::BUTTON, &msg!("shell-palette-trigger"));
    app.see(&app.t(&msg!("commands-palette-label")));
    let snippets = app.t(&msg!("shell-nav-snippets"));
    app.type_text(&snippets);
    app.find(Control::LIST_ITEM, &snippets);
    app.press(Key::Enter);
    app.find(Control::BUTTON, &app.t(&msg!("snippets-new")));
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_workspace_is_created_and_kept() {
    let world = World::new();
    let app = world.start();
    app.click(Control::BUTTON, &msg!("shell-workspace-all"));
    app.click(Control::MENU_ITEM, &msg!("shell-workspace-new"));
    app.fill(&app.t(&msg!("shell-workspace-name")), "Client");
    app.click(Control::BUTTON, &msg!("shell-workspace-create"));
    app.find(Control::BUTTON, "Client");
    app.close();
    let app = world.start();
    app.find(Control::BUTTON, "Client");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_setting_is_kept_at_the_next_start() {
    let world = World::new();
    let app = world.start();
    page(&app, &msg!("shell-nav-settings"));
    app.click(Control::LINK, &msg!("settings-sections-appearance"));
    let size = |app: &App| {
        let name = app.t(&msg!("settings-keys-appearance-fontSize"));
        app.find(Control::EDIT, &name).value
    };
    assert_eq!(size(&app), "13");
    app.click_named(Control::EDIT, &app.t(&msg!("settings-keys-appearance-fontSize")));
    let increase = app.t(&msg!("ui-numberInput-increment"));
    let field = app.find(Control::EDIT, &app.t(&msg!("settings-keys-appearance-fontSize")));
    let button = app.until("its increase button", |list| {
        list.iter()
            .find(|e| e.name == increase && (e.bounds.top - field.bounds.top).abs() < 10)
            .cloned()
    });
    app.click_on(&button);
    app.until("14", |list| {
        list.iter()
            .any(|e| e.name == field.name && e.value == "14")
            .then_some(())
    });
    app.close();
    let app = world.start();
    assert_eq!(size(&app), "14");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn no_page_shows_a_raw_key_or_a_cut_text() {
    let world = World::new();
    world.repository("demo");
    let app = world.start();
    let mut problems = Vec::new();
    // It shows the name of the project alone: its label is longer.
    let switcher = app.t(&msg!("shell-project-switch", name = "demo"));
    let mut check = |name: &str| {
        std::thread::sleep(Duration::from_millis(500));
        let found = app.text_problems().into_iter().filter(|p| !p.contains(&switcher));
        problems.extend(found.map(|p| format!("{name}: {p}")));
    };
    page(&app, &msg!("shell-nav-projects"));
    app.row("demo");
    for (name, nav) in [
        ("dashboard", msg!("shell-nav-dashboard")),
        ("projects", msg!("shell-nav-projects")),
        ("github", msg!("shell-nav-github")),
        ("terminals", msg!("shell-nav-terminals")),
        ("tasks", msg!("shell-nav-tasks")),
        ("notes", msg!("shell-nav-notes")),
        ("snippets", msg!("shell-nav-snippets")),
        ("environments", msg!("shell-nav-environments")),
        ("settings", msg!("shell-nav-settings")),
    ] {
        page(&app, &nav);
        check(name);
    }
    for section in [
        msg!("settings-sections-appearance"),
        msg!("settings-sections-projects"),
        msg!("settings-sections-terminal"),
        msg!("settings-sections-git"),
        msg!("settings-sections-updates"),
        msg!("settings-sections-privacy"),
        msg!("settings-sections-advanced"),
    ] {
        app.click_last(Control::LINK, &app.t(&section));
        check(section.key());
    }
    page(&app, &msg!("shell-nav-github"));
    for tab in [
        msg!("github-page-repositories"),
        msg!("github-page-notifications"),
    ] {
        app.click(Control::TAB, &tab);
        check(tab.key());
    }
    open_project(&app, "demo");
    for tab in [
        msg!("views-project-tabs-git"),
        msg!("views-project-tabs-files"),
        msg!("views-project-tabs-terminals"),
        msg!("views-project-tabs-settings"),
    ] {
        app.click(Control::LINK, &tab);
        check(tab.key());
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_snippet_asks_for_its_variables() {
    let world = World::new();
    let app = world.start();
    page(&app, &msg!("shell-nav-snippets"));
    app.click_last(Control::BUTTON, &app.t(&msg!("snippets-new")));
    app.fill(&app.t(&msg!("snippets-title")), "Push a branch");
    app.fill(&app.t(&msg!("snippets-code")), "git push ${2:remote} ${1:branch}");
    app.click(Control::BUTTON, &msg!("snippets-save"));
    app.click(Control::BUTTON, &msg!("snippets-copy"));
    app.see(&app.t(&msg!("snippets-fillTitle", title = "Push a branch")));
    app.fill("branch", "main");
    app.shot("snippet-variables");
    assert_eq!(app.text_problems(), Vec::<String>::new());
    app.press(Key::Enter);
    app.see(&app.t(&msg!("snippets-copied", title = "Push a branch")));
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_notes_offer_files() {
    let world = World::new();
    let app = world.start();
    page(&app, &msg!("shell-nav-notes"));
    app.click_last(Control::BUTTON, &app.t(&msg!("notes-actions")));
    app.find(Control::MENU_ITEM, &app.t(&msg!("notes-importFiles")));
    app.shot("notes-menu");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_storage_is_shown_cleaned_and_reset_after_a_word() {
    let world = World::new();
    let app = world.start();
    page(&app, &msg!("shell-nav-settings"));
    page(&app, &msg!("settings-sections-privacy"));
    app.scroll(-20);
    app.find(Control::BUTTON, &app.t(&msg!("settings-privacy-clear")));
    app.shot("settings-privacy");
    page(&app, &msg!("settings-sections-advanced"));
    app.find(
        Control::BUTTON,
        &app.t(&msg!("settings-advanced-diagnosticExport")),
    );
    app.shot("settings-advanced");
    page(&app, &msg!("settings-sections-storage"));
    app.click(Control::BUTTON, &msg!("settings-backups-create"));
    app.click(Control::BUTTON, &msg!("settings-storage-compact"));
    app.find(Control::BUTTON, &app.t(&msg!("settings-backups-restore")));
    app.shot("settings-storage");
    assert_eq!(app.text_problems(), Vec::<String>::new());
    app.scroll(-20);
    app.click(Control::BUTTON, &msg!("settings-storage-reset"));
    app.find(
        Control::EDIT,
        &app.t(&msg!("ui-confirm-typeToConfirm", text = "NEXORA")),
    );
    app.shot("settings-reset");
    app.press(Key::Escape);
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_dashboard_and_the_pull_requests_follow_github() {
    let world = World::new();
    world.github.with(|s| {
        let pull = |number: u32, title: &str, repo: &str, draft: bool| {
            json!({
                "number": number, "title": title, "state": "open", "draft": draft, "comments": number % 4,
                "user": {"login": "ann"}, "labels": [{"name": "bug", "color": "d73a4a"}],
                "updated_at": "2026-12-20T10:00:00Z",
                "html_url": format!("https://github.com/{repo}/pull/{number}"),
                "repository_url": format!("https://api.github.com/repos/{repo}"),
            })
        };
        s.routes.insert(
            "/search/issues".into(),
            json!({"items": [
                pull(12, "Fix the zoom of the preview when the window is very narrow", "octo/demo", false),
                pull(7, "Draft of the new menu", "octo/elsewhere", true),
            ]}),
        );
    });
    world.repository("demo");
    let app = world.start();
    page(&app, &msg!("shell-nav-github"));
    app.click(Control::TAB, &msg!("github-page-pulls"));
    app.see(&app.t(&msg!("github-inbox-connect")));
    app.shot("pulls-disconnected");
    app.click(Control::TAB, &msg!("github-page-repositories"));
    app.click(Control::BUTTON, &msg!("github-settings-connect"));
    app.click(Control::BUTTON, &msg!("github-connect-start"));
    app.gone(&app.t(&msg!("github-settings-connect")));
    app.click(Control::TAB, &msg!("github-page-pulls"));
    app.find(Control::BUTTON, "Draft of the new menu");
    app.shot("pulls");
    page(&app, &msg!("shell-nav-dashboard"));
    app.click(Control::BUTTON, &msg!("views-dashboard-customize"));
    app.click(Control::BUTTON, &msg!("views-dashboard-add"));
    app.find(Control::BUTTON, &app.t(&msg!("views-dashboard-widgets-gitHub")));
    app.shot("dashboard-gallery");
    app.click(Control::BUTTON, &msg!("views-dashboard-presets"));
    app.find(Control::MENU_ITEM, &app.t(&msg!("views-dashboard-preset-review")));
    app.shot("dashboard-presets");
    app.click(Control::MENU_ITEM, &msg!("views-dashboard-preset-review"));
    app.click(Control::BUTTON, &msg!("views-dashboard-done"));
    app.find(Control::LINK, "Draft of the new menu");
    app.shot("dashboard-review");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_system_variables_are_shown_on_demand() {
    let world = World::new();
    let app = world.start();
    page(&app, &msg!("shell-nav-environments"));
    app.find(Control::BUTTON, &app.t(&msg!("views-environments-showPath")));
    app.scroll(-60);
    app.click(Control::BUTTON, &msg!("views-environments-showVars"));
    app.find(Control::BUTTON, &app.t(&msg!("views-environments-hideVars")));
    app.shot("environments");
    app.scroll(-60);
    app.find(Control::LIST_ITEM, "TEMP");
    app.shot("environments-variables");
    let bell = app.t(&msg!("shell-notifications-open", count = 0));
    app.click_named(Control::BUTTON, &bell);
    app.find(Control::BUTTON, &app.t(&msg!("notifications-center-export")));
    app.shot("notifications-export");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_project_shows_what_its_manifests_declare() {
    let world = World::new();
    let demo = world.repository("demo");
    let write = |path: &str, text: &str| {
        let file = demo.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    write(
        "package.json",
        r#"{"dependencies":{"react":"^19.1.0","shared":"workspace:*"},"devDependencies":{"vite":"7.2.0"}}"#,
    );
    write(
        "server/Cargo.toml",
        "[dependencies]\nserde = \"1\"\nlocal = { path = \"../local\" }\n",
    );
    write("broken/composer.json", "{ not json");
    world.github.with(|s| {
        let latest = |v: &str| json!({"versions": [{"versionKey": {"version": v}, "isDefault": true}]});
        for (path, answer) in [
            ("systems/NPM/packages/react", latest("19.3.1")),
            (
                "systems/NPM/packages/react/versions/19.1.0",
                json!({"advisoryKeys": []}),
            ),
            ("systems/NPM/packages/vite", latest("8.0.2")),
            (
                "systems/NPM/packages/vite/versions/7.2.0",
                json!({"advisoryKeys": [{"id": "GHSA-one"}]}),
            ),
            (
                "advisories/GHSA-one",
                json!({"title": "A page can be read by anyone", "cvss3Score": 7.5}),
            ),
            ("systems/CARGO/packages/serde", latest("1.0.0")),
            (
                "systems/CARGO/packages/serde/versions/1.0.0",
                json!({"advisoryKeys": []}),
            ),
        ] {
            s.elsewhere.insert(format!("/v3/{path}"), answer);
        }
    });
    let app = world.start();
    open_project(&app, "demo");
    app.click(Control::LINK, &msg!("views-project-tabs-dependencies"));
    app.find(Control::LIST_ITEM, "react ^19.1.0");
    app.shot("dependencies");

    // Nothing is asked before the user agrees.
    app.click(Control::BUTTON, &msg!("views-dependencies-check"));
    app.shot("dependencies-consent");
    app.click(Control::BUTTON, &msg!("ui-confirm-cancel"));
    app.click(Control::BUTTON, &msg!("views-dependencies-check"));
    app.click(Control::BUTTON, &msg!("views-dependencies-consentConfirm"));
    let summary = msg!("views-dependencies-summary", outdated = 2, vulnerable = 1);
    app.see(&app.t(&summary));
    app.find(Control::LINK, "GHSA-one A page can be read by anyone");
    app.shot("dependencies-checked");

    app.fill(&app.t(&msg!("views-dependencies-search")), "serde");
    app.gone("react ^19.1.0");
    app.find(Control::LIST_ITEM, "serde 1");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_project_moved_by_hand_is_linked_again() {
    let world = World::new();
    let demo = world.repository("demo");
    let app = world.start();
    page(&app, &msg!("shell-nav-projects"));
    app.row("demo");
    let moved = world.projects().join("clients").join("demo-2");
    std::fs::create_dir_all(moved.parent().unwrap()).unwrap();
    // Its first reading may still hold the folder.
    wait_for("the folder is moved", || std::fs::rename(&demo, &moved).is_ok());
    app.click(Control::BUTTON, &msg!("projects-refresh"));
    app.see(&app.t(&msg!("projects-moved-title", name = "demo")));
    app.shot("project-moved");
    app.click(Control::BUTTON, &msg!("projects-moved-yes"));
    app.gone(&app.t(&msg!("projects-moved-title", name = "demo")));
    app.row("demo-2");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_search_page_finds_everything_and_filters() {
    let world = World::new();
    let demo = world.repository("demo");
    for i in 0..8 {
        std::fs::write(demo.join(format!("report-{i}.txt")), "x").unwrap();
    }
    world.git(&demo, &["add", "."]);
    world.git(&demo, &["commit", "-q", "-m", "Add the report files"]);
    world.git(&demo, &["branch", "feature/report"]);
    let app = world.start();
    page(&app, &msg!("shell-nav-projects"));
    app.row("demo");
    page(&app, &msg!("shell-nav-search"));
    app.see(&app.t(&msg!("views-search-start")));
    app.fill(&app.t(&msg!("views-search-field")), "report");
    app.find(Control::BUTTON, "Add the report files");
    app.find(Control::BUTTON, "feature/report");
    app.find(Control::BUTTON, "report-0.txt");
    app.gone("report-7.txt");
    app.shot("search");
    app.click(Control::BUTTON, &msg!("views-search-all"));
    app.find(Control::BUTTON, "report-7.txt");
    app.gone("feature/report");
    app.shot("search-files");
    app.click_named(Control::BUTTON, "report-7.txt");
    app.see("report-7.txt");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_task_made_from_a_commit_is_linked_to_a_note() {
    let world = World::new();
    let demo = world.repository("demo");
    std::fs::write(demo.join("invoice.txt"), "x").unwrap();
    world.git(&demo, &["add", "."]);
    world.git(&demo, &["commit", "-q", "-m", "Add the invoice"]);
    let app = world.start();
    page(&app, &msg!("shell-nav-notes"));
    app.click(Control::BUTTON, &msg!("notes-new"));
    app.find(Control::EDIT, &app.t(&msg!("notes-title")));
    // The whole title is selected: it is replaced.
    app.type_text("Invoices");
    app.click_named(Control::EDIT, &app.t(&msg!("notes-text")));
    app.type_text("See [[project:demo]] ");
    open_project(&app, "demo");
    app.click(Control::LINK, &msg!("views-project-tabs-git"));
    app.click(Control::TAB, &msg!("git-view-history"));
    let hash = world.git(&demo, &["rev-parse", "HEAD"]);
    let hash = hash.trim().get(..7).unwrap().to_string();
    app.click(Control::BUTTON, &msg!("git-history-actions", hash = hash));
    app.click(Control::MENU_ITEM, &msg!("tasks-fromThis"));
    app.click(Control::BUTTON, &msg!("tasks-showTask"));
    app.find(Control::LINK, "Add the invoice");
    app.click(Control::BUTTON, &msg!("tasks-linkAdd"));
    app.find(Control::LIST_ITEM, "Invoices");
    app.shot("task-link-picker");
    app.type_text("invoi");
    app.press(Key::Enter);
    app.find(Control::LINK, "Invoices");
    app.shot("task-links");
    app.click_named(Control::LINK, "Invoices");
    app.find(Control::BUTTON, "Add the invoice");
    app.shot("note-tasks");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_workspaces_are_managed_in_the_settings() {
    let world = World::new();
    world.repository("demo");
    let app = world.start();
    page(&app, &msg!("shell-nav-projects"));
    app.row("demo");
    page(&app, &msg!("shell-nav-settings"));
    page(&app, &msg!("shell-workspace-title"));
    app.shot("workspaces-empty");
    app.click(Control::BUTTON, &msg!("shell-workspace-new"));
    app.fill(&app.t(&msg!("shell-workspace-name")), "Client A");
    app.click(Control::BUTTON, &msg!("shell-workspace-create"));
    let actions = msg!("settings-workspaces-actions", name = "Client A");
    app.find(Control::BUTTON, &app.t(&actions));
    app.shot("workspaces");
    app.click(Control::BUTTON, &actions);
    app.find(Control::MENU_ITEM, &app.t(&msg!("settings-workspaces-export")));
    app.shot("workspaces-menu");
    app.press(Key::Escape);
    // A web address on its dashboard, opened after a confirmation only.
    page(&app, &msg!("shell-nav-dashboard"));
    app.click(Control::BUTTON, &msg!("views-dashboard-shortcuts-add"));
    app.shot("shortcut-menu");
    app.click(Control::MENU_ITEM, &msg!("views-dashboard-shortcuts-url"));
    app.fill(
        &app.t(&msg!("views-dashboard-shortcuts-urlLabel")),
        "example.com/board",
    );
    app.shot("shortcut-url");
    app.click(Control::BUTTON, &msg!("views-dashboard-shortcuts-urlAdd"));
    app.click_named(Control::LINK, "example.com/board");
    app.find(Control::BUTTON, &app.t(&msg!("github-external-open")));
    app.shot("shortcut-confirm");
    app.click(Control::BUTTON, &msg!("ui-confirm-cancel"));
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_commits_of_github_and_of_this_computer_are_compared() {
    let world = World::new();
    let dir = world.repository("demo");
    let shared = world.git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
    for (name, title) in [("mine.txt", "Add my notes"), ("more.txt", "Complete them")] {
        std::fs::write(dir.join(name), "one\ntwo\n").unwrap();
        world.git(&dir, &["add", "."]);
        world.git(&dir, &["commit", "-q", "-m", title]);
    }
    let theirs = "c".repeat(40);
    let commit = |sha: &str, title: &str, date: &str| {
        json!({"sha": sha, "author": {"login": "zoe"}, "commit": {"message": title,
            "verification": {"verified": true}, "author": {"name": "Zoe Martin", "date": date}}})
    };
    let file = json!({"filename": "src/zoom.rs", "status": "modified", "additions": 2, "deletions": 1,
        "patch": "@@ -1,3 +1,4 @@\n fn zoom() {\n-    old();\n+    new();\n+    again();\n }"});
    let their = commit(
        &theirs,
        "Fix the zoom\n\nIt was lost on the second screen.",
        "2026-12-01T10:00:00Z",
    );
    let mut detail = their.clone();
    detail["stats"] = json!({"additions": 2, "deletions": 1});
    detail["files"] = json!([file]);
    let repo = |path: &str| format!("/repos/octo/demo{path}");
    world.github.with(|s| {
        s.routes.extend([
            (
                repo("/branches"),
                json!([{"name": "main", "commit": {"sha": theirs}}, {"name": "next", "commit": {"sha": theirs}}]),
            ),
            (repo("/tags"), json!([{"name": "v1", "commit": {"sha": shared}}])),
            (
                repo("/commits"),
                json!([their, commit(&shared, "First commit", "2026-11-01T10:00:00Z")]),
            ),
            (repo(&format!("/commits/{theirs}")), detail),
            (
                repo("/compare/main...next"),
                json!({"ahead_by": 1, "behind_by": 2, "files": [file], "commits": [their]}),
            ),
        ]);
    });
    let app = world.start();
    page(&app, &msg!("shell-nav-github"));
    app.click(Control::TAB, &msg!("github-page-repositories"));
    app.row("octo/demo");
    app.click(Control::BUTTON, &msg!("github-settings-connect"));
    app.click(Control::BUTTON, &msg!("github-connect-start"));
    app.gone(&app.t(&msg!("github-settings-connect")));
    app.click(Control::TAB, &msg!("github-page-current"));
    app.click(Control::TAB, &msg!("git-desktop-commits"));
    app.find(Control::LIST_ITEM, "Add my notes");
    app.shot("commits-list");
    app.click_named(Control::LIST_ITEM, "Fix the zoom");
    app.find(Control::BUTTON, &app.t(&msg!("github-commits-copy")));
    std::thread::sleep(Duration::from_millis(700));
    app.shot("commits-remote");
    app.click_named(Control::LIST_ITEM, "Complete them");
    std::thread::sleep(Duration::from_millis(700));
    app.shot("commits-local");
    app.click(Control::BUTTON, &msg!("github-commits-compare"));
    // From the default branch to another.
    app.click(Control::COMBO_BOX, &msg!("github-commits-head"));
    app.click_named(Control::LIST_ITEM, "next");
    wait_for("the comparison is asked for", || {
        world.github.count("/repos/octo/demo/compare/main...next") > 0
    });
    std::thread::sleep(Duration::from_millis(500));
    app.shot("commits-compare");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_issues_are_sorted_and_answered_by_a_branch() {
    let world = World::new();
    let dir = world.repository("demo");
    let repo = |path: &str| format!("/repos/octo/demo{path}");
    let labels = json!([
        {"name": "bug", "color": "d73a4a", "description": "Something is broken"},
        {"name": "help wanted", "color": "0e8a16", "description": "Anyone may take it"},
    ]);
    let issue = json!({"number": 7, "id": 70, "node_id": "I_7", "title": "Fix the zoom", "state": "open",
        "body": "It is lost on the second screen.", "user": {"login": "zoe"}, "labels": labels,
        "html_url": "https://github.com/octo/demo/issues/7",
        "created_at": "2026-12-01T10:00:00Z", "updated_at": "2026-12-01T10:00:00Z"});
    world.github.with(|s| {
        s.routes.extend([
            (repo("/labels"), labels.clone()),
            (
                repo("/milestones"),
                json!([
                    {"number": 1, "title": "First version", "state": "open", "due_on": "2026-01-31T08:00:00Z",
                        "open_issues": 2, "closed_issues": 6},
                    {"number": 2, "title": "Later", "state": "closed", "open_issues": 0, "closed_issues": 1},
                ]),
            ),
            (repo("/issues"), json!([issue])),
            (repo("/issues/7"), issue.clone()),
            (repo("/issues/7/comments"), json!([])),
            (repo("/issues/7/events"), json!([])),
        ]);
        s.write_routes
            .insert(format!("POST {}", repo("/labels")), (201, json!({"name": "ui"})));
    });
    let app = world.start();
    page(&app, &msg!("shell-nav-github"));
    app.click(Control::TAB, &msg!("github-page-repositories"));
    app.row("octo/demo");
    app.click(Control::BUTTON, &msg!("github-settings-connect"));
    app.click(Control::BUTTON, &msg!("github-connect-start"));
    app.gone(&app.t(&msg!("github-settings-connect")));
    app.click(Control::TAB, &msg!("github-page-current"));
    app.click(Control::TAB, &msg!("git-desktop-issues"));
    app.click(Control::BUTTON, &msg!("github-sorting-title"));
    app.find(
        Control::BUTTON,
        &app.t(&msg!("github-sorting-editOf", name = "help wanted")),
    );
    app.shot("sorting-labels");
    app.click(Control::BUTTON, &msg!("github-sorting-newLabel"));
    app.fill(&app.t(&msg!("github-sorting-name")), "ui");
    app.shot("sorting-label");
    app.click(Control::BUTTON, &msg!("github-pulls-editSave"));
    wait_for("the label is created", || {
        world
            .github
            .with(|s| s.writes.iter().any(|w| w.1.ends_with("/labels")))
    });
    app.click(Control::RADIO, &msg!("github-sorting-milestones"));
    app.find(
        Control::BUTTON,
        &app.t(&msg!("github-sorting-editOf", name = "First version")),
    );
    app.shot("sorting-milestones");
    app.click(
        Control::BUTTON,
        &msg!("github-sorting-editOf", name = "First version"),
    );
    std::thread::sleep(Duration::from_millis(400));
    app.shot("sorting-milestone");
    app.click(Control::BUTTON, &msg!("ui-confirm-cancel"));
    // That of the dialog: a notification has a button of the same name.
    let edit = app.t(&msg!("github-sorting-editOf", name = "Later"));
    let row = app.find(Control::BUTTON, &edit).bounds;
    let name = app.t(&msg!("ui-dialog-close"));
    let close = app.elements().into_iter().find(|e| {
        let below = e.bounds.top > row.bottom && e.bounds.left < row.right;
        e.control == Control::BUTTON && e.name == name && below
    });
    app.click_on(&close.expect("the dialog can be closed"));
    // A branch of its own.
    app.click_named(Control::LIST_ITEM, "Fix the zoom");
    app.click(Control::BUTTON, &msg!("github-issues-more"));
    app.click(Control::MENU_ITEM, &msg!("github-issues-branch"));
    std::thread::sleep(Duration::from_millis(400));
    app.shot("issue-branch");
    app.click(Control::BUTTON, &msg!("github-issues-branchCreate"));
    wait_for("the branch is checked out", || {
        world.git(&dir, &["branch", "--show-current"]) == "7-fix-the-zoom"
    });
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_pull_request_names_who_could_review_it() {
    let world = World::new();
    world.repository("demo");
    let repo = |path: &str| format!("/repos/octo/demo{path}");
    let head = "a".repeat(40);
    let owner = json!({"full_name": "octo/demo", "owner": {"login": "octo"}, "name": "demo"});
    let pull = json!({"number": 2, "node_id": "PR_2", "title": "Zoom again", "state": "open",
        "user": {"login": "octo"}, "body": "Closes #7", "mergeable": true, "mergeable_state": "behind",
        "commits": 1, "additions": 2, "deletions": 1,
        "head": {"ref": "7-zoom", "sha": head, "label": "octo:7-zoom", "repo": owner},
        "base": {"ref": "main", "sha": "b".repeat(40), "label": "octo:main", "repo": owner},
        "html_url": "https://github.com/octo/demo/pull/2",
        "created_at": "2026-12-01T10:00:00Z", "updated_at": "2026-12-01T10:00:00Z"});
    world.github.with(|s| {
        s.routes.extend([
            (repo("/pulls"), json!([pull])),
            (repo("/pulls/2"), pull.clone()),
            (
                repo("/pulls/2/files"),
                json!([{"filename": "src/zoom.rs", "status": "modified"}]),
            ),
            (repo("/pulls/2/commits"), json!([])),
            (
                repo("/collaborators"),
                json!([{"login": "bob", "id": 3}, {"login": "ada", "id": 4}]),
            ),
            (repo("/labels"), json!([])),
            (repo("/milestones"), json!([])),
        ]);
        s.graphql.push((
            "suggestedReviewers".into(),
            json!({"data": {"repository": {
                "pullRequest": {"suggestedReviewers": [{"reviewer": {"login": "zoe"}}]},
                "a": {"text": "* @ada\n"},
            }}}),
        ));
    });
    let app = world.start();
    page(&app, &msg!("shell-nav-github"));
    app.click(Control::TAB, &msg!("github-page-repositories"));
    app.row("octo/demo");
    app.click(Control::BUTTON, &msg!("github-settings-connect"));
    app.click(Control::BUTTON, &msg!("github-connect-start"));
    app.gone(&app.t(&msg!("github-settings-connect")));
    app.click(Control::TAB, &msg!("github-page-current"));
    app.click(Control::TAB, &msg!("git-desktop-pullRequests"));
    app.click_named(Control::LIST_ITEM, "Zoom again");
    app.find(Control::BUTTON, &app.t(&msg!("github-pulls-update")));
    app.shot("pull-owners");
    app.click(Control::BUTTON, &msg!("github-pulls-metaOpen"));
    app.find(Control::CHECK_BOX, "zoe");
    app.shot("pull-reviewers");
    // Tab reaches what the dialog holds.
    for _ in 0..3 {
        app.press(Key::Tab);
    }
    app.press(Key::Space);
    std::thread::sleep(Duration::from_millis(300));
    app.shot("pull-keyboard");
    app.click(Control::BUTTON, &msg!("ui-confirm-cancel"));
    // The message over the button goes away.
    std::thread::sleep(Duration::from_secs(5));
    app.click(Control::BUTTON, &msg!("github-pulls-update"));
    app.click(Control::CHECK_BOX, &msg!("github-pulls-updateRebase"));
    app.shot("pull-update");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn an_issue_is_reacted_to_and_people_are_mentioned() {
    let world = World::new();
    world.repository("demo");
    let repo = |path: &str| format!("/repos/octo/demo{path}");
    let issue = |number: u32, title: &str| {
        json!({"number": number, "id": number * 10, "node_id": format!("I_{number}"), "title": title,
            "state": "open", "body": "It is **lost** on the second screen.", "user": {"login": "zoe"},
            "html_url": format!("https://github.com/octo/demo/issues/{number}"),
            "created_at": "2026-12-01T10:00:00Z", "updated_at": "2026-12-01T10:00:00Z"})
    };
    let group = |content: &str, mine: bool, count: u32| json!({"content": content, "viewerHasReacted": mine, "reactors": {"totalCount": count}});
    world.github.with(|s| {
        s.routes.extend([
            (
                repo("/issues"),
                json!([issue(7, "Fix the zoom"), issue(8, "Blurry text")]),
            ),
            (repo("/issues/7"), issue(7, "Fix the zoom")),
            (
                repo("/issues/7/comments"),
                json!([{"id": 11, "user": {"login": "ada"}, "body": "Same here :+1:",
                    "created_at": "2026-12-02T10:00:00Z"}]),
            ),
            (repo("/issues/7/events"), json!([])),
            (repo("/pulls"), json!([])),
            (repo("/collaborators"), json!([{"login": "bob", "id": 3}])),
        ]);
        s.graphql.push((
            "issueOrPullRequest".into(),
            json!({"data": {"repository": {"target": {
                "id": "I_7",
                "reactionGroups": [group("THUMBS_UP", true, 4), group("HEART", false, 1)],
                "comments": {"pageInfo": {"hasNextPage": false}, "nodes": [
                    {"id": "C_11", "databaseId": 11, "reactionGroups": []}]},
                "timelineItems": {"nodes": [
                    {"createdAt": "2026-12-03T10:00:00Z", "willCloseTarget": true, "actor": {"login": "ada"},
                     "source": {"__typename": "PullRequest", "number": 9, "title": "Keep the zoom of each screen",
                        "url": "https://github.com/octo/demo/pull/9", "repository": {"nameWithOwner": "octo/demo"}}},
                    {"createdAt": "2026-12-04T10:00:00Z", "willCloseTarget": false, "actor": {"login": "bob"},
                     "source": {"__typename": "Issue", "number": 3, "title": "Screens to test",
                        "url": "https://github.com/octo/plan/issues/3", "repository": {"nameWithOwner": "octo/plan"}}},
                ]},
            }}}}),
        ));
        s.graphql.push(("addReaction".into(), json!({"data": {}})));
    });
    let app = world.start();
    page(&app, &msg!("shell-nav-github"));
    app.click(Control::TAB, &msg!("github-page-repositories"));
    app.row("octo/demo");
    app.click(Control::BUTTON, &msg!("github-settings-connect"));
    app.click(Control::BUTTON, &msg!("github-connect-start"));
    app.gone(&app.t(&msg!("github-settings-connect")));
    app.click(Control::TAB, &msg!("github-page-current"));
    app.click(Control::TAB, &msg!("git-desktop-issues"));
    app.click_named(Control::LIST_ITEM, "Fix the zoom");
    app.find(Control::LINK, "Screens to test octo/plan#3");
    app.shot("issue-reactions");
    app.click_last(Control::BUTTON, &app.t(&msg!("github-reaction-add")));
    app.find(Control::MENU_ITEM, &app.t(&msg!("github-reaction-rocket")));
    app.shot("issue-react");
    app.click(Control::MENU_ITEM, &msg!("github-reaction-rocket"));
    let rocket = app.t(&msg!("github-reaction-rocket"));
    app.find(
        Control::BUTTON,
        &app.t(&msg!("github-reaction-count", count = 1, name = rocket)),
    );
    let field = app.find(Control::EDIT, &app.t(&msg!("github-pulls-comment")));
    app.click_on(&field);
    app.type_text("Thanks @");
    app.find(Control::LIST_ITEM, "bob");
    app.shot("issue-mention");
    app.type_text("bo");
    app.press(Key::Enter);
    app.type_text("see #");
    app.find(Control::LIST_ITEM, "#8 Blurry text");
    app.shot("issue-mention-issue");
    app.close();
}

/// The repository `octo/demo`, which can be renamed `octo/demo-2`, and the
/// stars of the account.
fn administered(world: &World) {
    let repo = |name: &str| {
        json!({"id": 1, "name": name, "full_name": format!("octo/{name}"),
            "owner": {"login": "octo", "type": "User"}, "visibility": "private", "private": true,
            "default_branch": "main", "description": "A demo of the zoom", "homepage": "",
            "topics": ["rust", "windows"], "html_url": format!("https://github.com/octo/{name}"),
            "stargazers_count": 12, "forks_count": 2, "subscribers_count": 3,
            "has_issues": true, "has_wiki": false, "has_discussions": false, "has_projects": true,
            "allow_merge_commit": true, "allow_squash_merge": true, "allow_rebase_merge": false,
            "allow_auto_merge": false, "delete_branch_on_merge": true,
            "permissions": {"admin": true, "push": true, "pull": true}})
    };
    let star = |id: &str, name: &str, language: &str, about: &str, archived: bool| {
        json!({"id": id, "nameWithOwner": name, "description": about, "stargazerCount": 48210,
            "url": format!("https://github.com/{name}"), "isArchived": archived,
            "primaryLanguage": {"name": language}})
    };
    world.github.with(|s| {
        s.scopes = "repo, read:org, user:email, delete_repo".into();
        for name in ["demo", "demo-2"] {
            let path = |rest: &str| format!("/repos/octo/{name}{rest}");
            s.routes.extend([
                (
                    path("/branches"),
                    json!([{"name": "main", "commit": {"sha": "a".repeat(40)}}, {"name": "next", "commit": {"sha": "b".repeat(40)}}]),
                ),
                (path("/pulls"), json!([])),
                (path("/issues"), json!([])),
            ]);
            s.repos.retain(|r| r["name"] != name);
            s.repos.push(repo(name));
            for method in ["PATCH ", "DELETE "] {
                s.write_routes
                    .insert(format!("{method}{}", path("")), (200, json!({})));
            }
        }
        s.graphql.push((
            "viewerSubscription".into(),
            json!({"data": {"repository": {"id": "R_1", "viewerHasStarred": false, "viewerSubscription": "SUBSCRIBED"}}}),
        ));
        s.graphql.push((
            "starredRepositories".into(),
            json!({"data": {"viewer": {"starredRepositories": {"pageInfo": {"hasNextPage": false}, "nodes": [
                star("R_2", "rust-lang/rust", "Rust", "Empowering everyone to build reliable and efficient software.", false),
                star("R_3", "acme/old-tool", "C++", "A tool nobody keeps up to date any more, with a description so long that it has to be cut before the buttons of the line, whatever the width of the window", true),
            ]}}}}),
        ));
        s.graphql.push((
            "lists(first".into(),
            json!({"data": {"viewer": {"lists": {"nodes": [
                {"id": "L_1", "name": "Languages", "items": {"nodes": [{"id": "R_2"}]}},
                {"id": "L_2", "name": "Tools", "items": {"nodes": []}}]}}}}),
        ));
        for change in ["addStar", "removeStar", "updateUserListsForItem"] {
            s.graphql.push((change.into(), json!({"data": {}})));
        }
    });
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_repository_is_administered_and_stars_are_sorted() {
    let world = World::new();
    let dir = world.repository("demo");
    administered(&world);
    let app = world.start();
    page(&app, &msg!("shell-nav-github"));
    app.click(Control::TAB, &msg!("github-page-repositories"));
    app.row("octo/demo");
    app.click(Control::BUTTON, &msg!("github-settings-connect"));
    app.click(Control::BUTTON, &msg!("github-connect-start"));
    app.gone(&app.t(&msg!("github-settings-connect")));
    app.click(Control::TAB, &msg!("github-page-stars"));
    app.find(Control::LIST_ITEM, "acme/old-tool");
    app.shot("stars");
    app.click_last(Control::BUTTON, &app.t(&msg!("github-stars-lists")));
    app.find(Control::MENU_ITEM, "Tools");
    app.shot("stars-lists");
    app.click_named(Control::MENU_ITEM, "Tools");
    app.click_last(Control::BUTTON, &app.t(&msg!("github-star-remove")));
    app.gone("acme/old-tool");

    app.click(Control::TAB, &msg!("github-page-current"));
    app.click(Control::BUTTON, &msg!("github-menu-repository"));
    app.click(Control::MENU_ITEM, &msg!("github-menu-admin"));
    let name = app.t(&msg!("github-admin-name"));
    app.find(Control::EDIT, &name);
    app.find(Control::COMBO_BOX, &app.t(&msg!("github-admin-branch")));
    app.shot("repository-admin");
    app.click(Control::TAB, &msg!("github-admin-danger"));
    app.shot("repository-danger");
    app.click(Control::BUTTON, &msg!("github-admin-deleteAction"));
    app.see(&app.t(&msg!("github-admin-deleteTitle", name = "octo/demo")));
    app.shot("repository-delete");
    app.press(Key::Escape);
    app.gone(&app.t(&msg!("github-admin-deleteTitle", name = "octo/demo")));
    app.click(Control::TAB, &msg!("github-admin-general"));
    // Typed after the name.
    app.fill(&name, "-2");
    app.click(Control::BUTTON, &msg!("github-pulls-editSave"));
    app.see(&app.t(&msg!("github-admin-saveTitle", name = "octo/demo")));
    app.shot("repository-rename");
    app.click_last(Control::BUTTON, &app.t(&msg!("github-pulls-editSave")));
    app.see(&app.t(&msg!("github-admin-titleOf", name = "octo/demo-2")));
    app.press(Key::Escape);
    app.gone(&app.t(&msg!("github-admin-titleOf", name = "octo/demo-2")));
    app.click(Control::TAB, &msg!("git-desktop-code"));
    app.click(Control::BUTTON, &msg!("github-star-add"));
    app.find(Control::BUTTON, &app.t(&msg!("github-star-starred")));
    app.click(Control::BUTTON, &msg!("github-watch-all"));
    app.find(Control::MENU_ITEM, &app.t(&msg!("github-watch-ignored")));
    app.shot("repository-star");
    app.close();
    // The folder follows the new name.
    assert_eq!(
        world.git(&dir, &["remote", "get-url", "origin"]).trim(),
        "https://github.com/octo/demo-2.git"
    );
}

/// The repository `octo/demo`, of an organization here, administered by the
/// account, with who has access to it.
fn shared(world: &World) {
    let at = |rest: &str| format!("/repos/octo/demo{rest}");
    world.github.with(|s| {
        s.repos.retain(|r| r["name"] != "demo");
        s.repos
            .push(json!({"id": 1, "name": "demo", "full_name": "octo/demo",
            "owner": {"login": "octo", "type": "Organization"}, "visibility": "private", "private": true,
            "default_branch": "main", "allow_merge_commit": true, "has_issues": true,
            "html_url": "https://github.com/octo/demo",
            "permissions": {"admin": true, "push": true, "pull": true}}));
        s.routes.extend([
            (
                at("/branches"),
                json!([{"name": "main", "commit": {"sha": "a".repeat(40)}}]),
            ),
            (at("/pulls"), json!([])),
            (at("/issues"), json!([])),
            (
                at("/collaborators"),
                json!([{"login": "ada", "role_name": "admin"}, {"login": "bob", "role_name": "write"},
                    {"login": "carla-with-a-rather-long-account-name", "role_name": "security-review"}]),
            ),
            (
                at("/invitations"),
                json!([{"id": 5, "invitee": {"login": "zoe"}, "permissions": "read",
                    "created_at": "2026-12-01T10:00:00Z", "expired": true}]),
            ),
            (
                at("/teams"),
                json!([{"slug": "core", "name": "Core", "permission": "maintain"}]),
            ),
            (
                "/orgs/octo/teams".into(),
                json!([{"slug": "core", "name": "Core"}, {"slug": "docs", "name": "Documentation"}]),
            ),
        ]);
        for route in [
            "PUT /repos/octo/demo/collaborators/bob",
            "PUT /repos/octo/demo/collaborators/leo",
            "PUT /repos/octo/demo/rulesets/7",
        ] {
            s.write_routes.insert(route.into(), (200, json!({})));
        }
    });
}

/// Opens the administration of the current repository, once connected.
fn administration(app: &App) {
    page(app, &msg!("shell-nav-github"));
    app.click(Control::TAB, &msg!("github-page-repositories"));
    app.row("octo/demo");
    app.click(Control::BUTTON, &msg!("github-settings-connect"));
    app.click(Control::BUTTON, &msg!("github-connect-start"));
    app.gone(&app.t(&msg!("github-settings-connect")));
    app.click(Control::TAB, &msg!("github-page-current"));
    app.click(Control::BUTTON, &msg!("github-menu-repository"));
    app.click(Control::MENU_ITEM, &msg!("github-menu-admin"));
    app.find(Control::EDIT, &app.t(&msg!("github-admin-name")));
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn who_has_access_to_a_repository_is_managed() {
    let world = World::new();
    world.repository("demo");
    shared(&world);
    let app = world.start();
    administration(&app);
    app.click(Control::TAB, &msg!("github-admin-people"));
    let write = app.t(&msg!("github-role-write"));
    app.find(
        Control::BUTTON,
        &app.t(&msg!("github-people-remove", name = "bob")),
    );
    app.shot("people");
    // The role of the next invitation, then that of bob.
    app.click_last(Control::BUTTON, &write);
    app.find(Control::MENU_ITEM, &app.t(&msg!("github-role-triage")));
    app.shot("people-role");
    app.click(Control::MENU_ITEM, &msg!("github-role-triage"));
    wait_for("the role is sent", || {
        world
            .github
            .with(|s| s.writes.iter().any(|w| w.1.ends_with("/collaborators/bob")))
    });
    app.fill(&app.t(&msg!("github-people-login")), "leo");
    app.click(Control::BUTTON, &msg!("github-people-invite"));
    wait_for("the invitation is sent", || {
        world
            .github
            .with(|s| s.writes.iter().any(|w| w.1.ends_with("/collaborators/leo")))
    });
    app.click(Control::BUTTON, &msg!("github-people-remove", name = "bob"));
    app.see(&app.t(&msg!("github-people-removeTitle", name = "bob")));
    app.shot("people-remove");
    app.press(Key::Escape);
    app.gone(&app.t(&msg!("github-people-removeTitle", name = "bob")));
    app.press(Key::Escape);
    app.gone(&app.t(&msg!("github-admin-titleOf", name = "octo/demo")));
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_branches_of_a_repository_are_protected() {
    let world = World::new();
    world.repository("demo");
    shared(&world);
    let at = |rest: &str| format!("/repos/octo/demo{rest}");
    world.github.with(|s| {
        s.routes.extend([
            (at("/rulesets"), json!([{"id": 7}, {"id": 8}])),
            (
                at("/rulesets/7"),
                json!({"id": 7, "name": "Main branch", "target": "branch", "source_type": "Repository",
                    "enforcement": "active",
                    "conditions": {"ref_name": {"include": ["refs/heads/main", "refs/heads/release/*"], "exclude": []}},
                    "rules": [{"type": "deletion"}, {"type": "non_fast_forward"}, {"type": "file_path_restriction"},
                        {"type": "pull_request", "parameters": {"required_approving_review_count": 2}},
                        {"type": "required_status_checks", "parameters": {
                            "required_status_checks": [{"context": "build"}, {"context": "test (windows)"}]}}]}),
            ),
            (
                at("/rulesets/8"),
                json!({"id": 8, "name": "Rules of the company", "target": "branch", "source_type": "Organization",
                    "enforcement": "disabled", "rules": [{"type": "required_signatures"}]}),
            ),
            (
                at("/branches/main/protection"),
                json!({"required_linear_history": {"enabled": true}}),
            ),
        ]);
    });
    let app = world.start();
    administration(&app);
    app.click(Control::TAB, &msg!("github-admin-protection"));
    let edit = app.t(&msg!("github-protection-edit", name = "Main branch"));
    app.find(Control::BUTTON, &edit);
    app.shot("protection");
    app.click_named(Control::BUTTON, &edit);
    app.find(Control::EDIT, &app.t(&msg!("github-protection-names")));
    app.shot("protection-form");
    app.scroll(-20);
    app.shot("protection-form-end");
    app.click(Control::BUTTON, &msg!("github-protection-save"));
    wait_for("the ruleset is sent", || {
        world.github.with(|s| {
            s.writes.iter().any(|w| {
                w.1.ends_with("/rulesets/7") && w.2["rules"].as_array().is_some_and(|r| r.len() == 5)
            })
        })
    });
    app.find(Control::BUTTON, &edit);
    app.click(Control::BUTTON, &msg!("github-protection-new"));
    app.shot("protection-new");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn what_a_repository_is_connected_to_is_managed() {
    let world = World::new();
    world.repository("demo");
    shared(&world);
    let at = |rest: &str| format!("/repos/octo/demo{rest}");
    world.github.with(|s| {
        s.routes.extend([
            (
                at("/hooks"),
                json!([
                    {"id": 3, "active": true, "events": ["push", "pull_request"], "last_response": {"code": 200},
                        "config": {"url": "https://ci.example.com/github"}},
                    {"id": 4, "active": true, "events": ["*"], "last_response": {"code": 502},
                        "config": {"url": "https://a-service-with-a-long-name.example.com/hooks/github/octo/demo/0123456789", "secret": "********"}},
                ]),
            ),
            (
                at("/keys"),
                json!([{"id": 5, "title": "Production server", "read_only": true, "created_at": "2026-12-01T10:00:00Z"},
                    {"id": 6, "title": "Release bot", "read_only": false, "created_at": "2026-11-01T10:00:00Z"}]),
            ),
            (
                at("/pages"),
                json!({"html_url": "https://octo.github.io/demo/", "status": "built", "https_enforced": true,
                    "build_type": "legacy", "source": {"branch": "main", "path": "/docs"}}),
            ),
        ]);
        s.write_routes
            .insert(format!("POST {}", at("/hooks")), (201, json!({})));
    });
    let app = world.start();
    administration(&app);
    app.click(Control::TAB, &msg!("github-admin-integrations"));
    app.find(Control::BUTTON, &app.t(&msg!("github-pages-edit")));
    app.shot("integrations");
    app.click(Control::BUTTON, &msg!("github-hook-add"));
    let url = app.t(&msg!("github-hook-url"));
    app.fill(&url, "https://ci.example.com/hook");
    // A masked field never gives its text back: nothing to wait for.
    app.click_named(Control::EDIT, &app.t(&msg!("github-hook-secret")));
    app.type_text("typed-secret");
    app.shot("webhook");
    app.click_last(Control::BUTTON, &app.t(&msg!("github-hook-add")));
    wait_for("the webhook is sent", || {
        world
            .github
            .with(|s| s.writes.iter().any(|w| w.2["config"]["secret"] == "typed-secret"))
    });
    app.click(Control::BUTTON, &msg!("github-key-add"));
    app.fill(&app.t(&msg!("github-key-key")), "not a key");
    app.shot("deploy-key");
    app.click_last(Control::BUTTON, &app.t(&msg!("ui-confirm-cancel")));
    app.click(Control::BUTTON, &msg!("github-pages-edit"));
    app.find(Control::EDIT, &app.t(&msg!("github-pages-domain")));
    app.shot("pages");
    app.close();
}

/// What the workflows of octo/demo are given and leave behind.
fn with_workflows(world: &World) {
    let at = |rest: &str| format!("/repos/octo/demo{rest}");
    world.github.with(|s| {
        s.routes.extend([
            (
                at("/actions/secrets"),
                json!({"secrets": [{"name": "DEPLOY_TOKEN", "updated_at": "2026-12-01T10:00:00Z"},
                    {"name": "SIGNING_KEY", "updated_at": "2026-10-01T10:00:00Z"}]}),
            ),
            (
                at("/actions/secrets/public-key"),
                json!({"key_id": "k1", "key": "CQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQk="}),
            ),
            (
                at("/actions/variables"),
                json!({"variables": [{"name": "API_URL", "value": "https://api.example.com/with/a/rather/long/path/that/has/to/be/cut/before/the/buttons"}]}),
            ),
            (
                at("/environments"),
                json!({"environments": [
                    {"name": "production", "deployment_branch_policy": {"protected_branches": true, "custom_branch_policies": false},
                        "protection_rules": [{"type": "wait_timer", "wait_timer": 30},
                            {"type": "required_reviewers", "reviewers": [{"type": "User", "reviewer": {"login": "ada", "id": 1}}]}]},
                    {"name": "staging", "protection_rules": []}]}),
            ),
            (
                at("/actions/caches"),
                json!({"actions_caches": [{"id": 9, "key": "cargo-windows-0123456789abcdef", "ref": "refs/heads/main",
                    "size_in_bytes": 734_003_200_u64, "last_accessed_at": "2026-12-20T10:00:00Z"}]}),
            ),
            (
                at("/actions/runs"),
                json!({"workflow_runs": [{"id": 7, "name": "CI", "display_title": "Build the installer", "run_number": 12,
                    "status": "completed", "conclusion": "success", "head_branch": "main", "head_sha": "a".repeat(40),
                    "event": "push", "created_at": "2026-12-20T10:00:00Z", "updated_at": "2026-12-20T10:05:00Z"}]}),
            ),
            (
                at("/actions/runs/7"),
                json!({"id": 7, "name": "CI", "display_title": "Build the installer", "run_number": 12,
                    "status": "completed", "conclusion": "success", "head_branch": "main", "head_sha": "a".repeat(40),
                    "event": "push", "created_at": "2026-12-20T10:00:00Z", "updated_at": "2026-12-20T10:05:00Z"}),
            ),
            (
                at("/actions/runs/7/jobs"),
                json!({"jobs": [{"id": 70, "name": "build", "status": "completed", "conclusion": "success",
                    "started_at": "2026-12-20T10:00:00Z", "completed_at": "2026-12-20T10:05:00Z", "steps": []}]}),
            ),
            (
                at("/actions/runs/7/artifacts"),
                json!({"artifacts": [
                    {"id": 5, "name": "installer-windows-x64", "size_in_bytes": 48_000_000, "expired": false, "expires_at": "2099-01-01T00:00:00Z"},
                    {"id": 6, "name": "coverage", "size_in_bytes": 120_000, "expired": true, "expires_at": "2026-01-01T00:00:00Z"}]}),
            ),
        ]);
        for route in ["PUT /repos/octo/demo/actions/secrets/NEW_TOKEN", "DELETE /repos/octo/demo/actions/artifacts/5"] {
            s.write_routes.insert(route.into(), (201, json!({})));
        }
    });
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn what_workflows_are_given_and_leave_is_managed() {
    let world = World::new();
    world.repository("demo");
    shared(&world);
    with_workflows(&world);
    let app = world.start();
    administration(&app);
    app.click_last(Control::TAB, &app.t(&msg!("github-admin-workflows")));
    app.find(Control::BUTTON, &app.t(&msg!("github-workflows-addSecret")));
    app.shot("workflows");
    app.click(Control::BUTTON, &msg!("github-workflows-addSecret"));
    app.fill(&app.t(&msg!("github-workflows-name")), "NEW_TOKEN");
    app.click_named(Control::EDIT, &app.t(&msg!("github-workflows-value")));
    app.type_text("typed-secret");
    app.shot("workflow-secret");
    app.click(Control::BUTTON, &msg!("github-pulls-editSave"));
    wait_for("the secret is sent, sealed", || {
        world.github.with(|s| {
            s.writes
                .iter()
                .any(|w| w.2["key_id"] == "k1" && w.2["encrypted_value"] != "typed-secret")
        })
    });
    app.find(Control::BUTTON, &app.t(&msg!("github-workflows-addSecret")));
    app.scroll(-20);
    app.shot("workflows-end");
    app.click(
        Control::BUTTON,
        &msg!("github-workflows-edit", name = "production"),
    );
    app.find(Control::EDIT, &app.t(&msg!("github-workflows-approvers")));
    app.shot("workflow-environment");
    app.press(Key::Escape);
    app.click(Control::TAB, &msg!("git-desktop-actions"));
    app.click_named(Control::LIST_ITEM, "CI #12");
    app.find(
        Control::BUTTON,
        &app.t(&msg!("github-artifact-download", name = "installer-windows-x64")),
    );
    app.shot("artifacts");
    app.click(
        Control::BUTTON,
        &msg!("github-artifact-delete", name = "installer-windows-x64"),
    );
    app.shot("artifact-delete");
    app.click(Control::BUTTON, &msg!("github-integration-deleteAction"));
    wait_for("the artifact is deleted", || {
        world
            .github
            .with(|s| s.writes.iter().any(|w| w.1.ends_with("/artifacts/5")))
    });
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_workflow_is_written_and_checked() {
    let world = World::new();
    let folder = world.repository("demo");
    shared(&world);
    with_workflows(&world);
    let file = folder.join(".github/workflows/broken.yml");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let text = "name: Broken\non: pushes\njobs:\n  build:\n    steps:\n      - name: Nothing to do here\n";
    std::fs::write(&file, text).unwrap();
    let app = world.start();
    administration(&app);
    app.press(Key::Escape);
    app.click(Control::TAB, &msg!("git-desktop-actions"));
    app.click(Control::BUTTON, &msg!("github-actions-files"));
    app.shot("workflow-files");
    app.click_named(Control::MENU_ITEM, "broken.yml");
    app.click(Control::BUTTON, &msg!("files-workflow-next"));
    app.shot("workflow-mistakes");
    page(&app, &msg!("shell-nav-github"));
    app.click(Control::TAB, &msg!("git-desktop-actions"));
    app.click(Control::BUTTON, &msg!("github-actions-files"));
    app.click(Control::MENU_ITEM, &msg!("github-actions-newFile"));
    app.fill(&app.t(&msg!("github-workflows-name")), "Release build");
    app.shot("workflow-new");
    app.click(Control::BUTTON, &msg!("github-actions-newFileCreate"));
    app.see("release-build.yml");
    app.shot("workflow-created");
    let written = std::fs::read_to_string(folder.join(".github/workflows/release-build.yml")).unwrap();
    assert!(written.starts_with("name: Release build\n"));
    app.close();
}

/// Connects the account from the GitHub page.
fn connected(app: &App) {
    page(app, &msg!("shell-nav-github"));
    app.click(Control::TAB, &msg!("github-page-repositories"));
    app.click(Control::BUTTON, &msg!("github-settings-connect"));
    app.click(Control::BUTTON, &msg!("github-connect-start"));
    app.gone(&app.t(&msg!("github-settings-connect")));
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn gists_become_snippets() {
    let world = World::new();
    let gist = |id: &str, name: &str, text: serde_json::Value| {
        json!({"id": id, "description": "From a gist", "public": true, "owner": {"login": "octo"},
            "updated_at": "2026-12-20T10:00:00Z",
            "files": {name: {"filename": name, "language": "Rust", "size": 12, "content": text}}})
    };
    world.github.with(|s| {
        let listed = json!([
            gist("ab12", "retry.rs", json!(null)),
            gist("cd34", "empty.rs", json!(null))
        ]);
        s.routes.insert("/gists".into(), listed);
        s.routes.insert(
            "/gists/ab12".into(),
            gist("ab12", "retry.rs", json!("fn retry() {}")),
        );
        s.routes
            .insert("/gists/cd34".into(), gist("cd34", "empty.rs", json!("")));
    });
    let app = world.start();
    page(&app, &msg!("shell-nav-snippets"));
    // Without an account, the entry does nothing.
    app.click_last(Control::BUTTON, &app.t(&msg!("snippets-actions")));
    app.click(Control::MENU_ITEM, &msg!("snippets-importGists"));
    app.press(Key::Escape);
    connected(&app);
    page(&app, &msg!("shell-nav-snippets"));
    app.click_last(Control::BUTTON, &app.t(&msg!("snippets-actions")));
    app.shot("snippets-menu");
    app.click(Control::MENU_ITEM, &msg!("snippets-importGists"));
    app.find(Control::BUTTON, &app.t(&msg!("snippets-importRun")));
    app.shot("snippets-gists");
    app.click(Control::BUTTON, &msg!("snippets-importRun"));
    app.see("retry.rs");
    app.shot("snippets-from-gists");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn gists_are_read_and_written() {
    let world = World::new();
    world.repository("demo");
    let gist = |full: bool| {
        let file = |name: &str, language: &str, text: &str| {
            let content = if full { json!(text) } else { json!(null) };
            json!({"filename": name, "language": language, "size": text.len(), "content": content})
        };
        json!({"id": "ab12", "description": "Retry a request with a delay that grows", "public": true,
            "html_url": "https://gist.github.com/octo/ab12", "git_pull_url": "https://gist.github.com/ab12.git",
            "owner": {"login": "octo"}, "updated_at": "2026-12-20T10:00:00Z",
            "files": {"retry.rs": file("retry.rs", "Rust", "fn retry(times: u32) -> bool {\n    // Wait a little longer each time.\n    times < 5\n}\n"),
                "README.md": file("README.md", "Markdown", "# Retry\n\nCall `retry` in a loop.\n")}})
    };
    world.github.with(|s| {
        s.scopes = "repo, read:org, user:email, gist".into();
        let other = json!({"id": "cd34", "description": "", "public": false, "owner": {"login": "octo"},
            "updated_at": "2026-11-20T10:00:00Z", "files": {"todo.txt": {"filename": "todo.txt", "size": 12}}});
        s.routes.insert("/gists".into(), json!([gist(false), other]));
        s.routes.insert("/gists/starred".into(), json!([]));
        s.routes.insert("/gists/ab12".into(), gist(true));
        s.write_routes.insert("POST /gists".into(), (201, gist(true)));
        s.write_routes
            .insert("PUT /gists/ab12/star".into(), (204, serde_json::Value::Null));
    });
    let app = world.start();
    connected(&app);
    app.click(Control::TAB, &msg!("github-page-gists"));
    app.click_named(Control::LIST_ITEM, "Retry a request with a delay that grows");
    app.find(Control::BUTTON, &app.t(&msg!("github-gists-editAction")));
    app.shot("gist");
    app.click(Control::BUTTON, &msg!("github-gists-star"));
    app.find(Control::BUTTON, &app.t(&msg!("github-star-remove")));
    app.click(Control::BUTTON, &msg!("github-gists-keep"));
    app.click(Control::BUTTON, &msg!("github-gists-new"));
    app.fill(&app.t(&msg!("github-gists-description")), "A note");
    app.fill(&app.t(&msg!("github-gists-file")), "note.md");
    app.click_named(Control::EDIT, &app.t(&msg!("github-gists-content")));
    app.type_text("# Title");
    app.shot("gist-new");
    app.click(Control::BUTTON, &msg!("ui-confirm-cancel"));
    app.shot("gist-leave");
    app.press(Key::Escape);
    app.click(Control::BUTTON, &msg!("github-pulls-editSave"));
    wait_for("the gist is sent", || {
        world.github.with(|s| {
            s.writes
                .iter()
                .any(|w| w.2["files"]["note.md"]["content"] == "# Title")
        })
    });
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_account_is_managed() {
    let world = World::new();
    world.repository("demo");
    world.github.with(|s| {
        s.scopes = "repo, read:org, user, admin:public_key, admin:gpg_key".into();
        s.routes.insert("/user/emails".into(), json!([
            {"email": "octo@example.com", "primary": true, "verified": true},
            {"email": "work@example.com", "primary": false, "verified": false}]));
        s.routes.insert("/user/keys".into(), json!([
            {"id": 4, "title": "Laptop", "created_at": "2026-10-20T10:00:00Z"}]));
        s.routes.insert("/user/gpg_keys".into(), json!([
            {"id": 5, "name": "Commits", "key_id": "3AA5C34371567BD2",
             "emails": [{"email": "octo@example.com"}], "expires_at": "2026-01-01T00:00:00Z"}]));
        s.graphql.push(("viewer { status".into(),
            json!({"data": {"viewer": {"status": {"message": "On a train", "emoji": null, "indicatesLimitedAvailability": true}}}})));
        s.write_routes.insert("PATCH /user".into(), (200, json!({})));
        s.write_routes.insert("POST /user/keys".into(), (201, json!({})));
        s.write_routes.insert("DELETE /user/keys/4".into(), (204, serde_json::Value::Null));
    });
    let app = world.start();
    connected(&app);
    app.click(Control::TAB, &msg!("github-page-account"));
    app.find(Control::BUTTON, &app.t(&msg!("github-account-editProfile")));
    app.shot("account");
    app.click(Control::BUTTON, &msg!("github-account-editProfile"));
    app.fill(&app.t(&msg!("github-account-company")), "Octo Corp");
    app.shot("account-profile");
    app.click(Control::BUTTON, &msg!("github-pulls-editSave"));
    wait_for("the profile is sent", || {
        world.github.with(|s| {
            s.writes
                .iter()
                .any(|w| w.1 == "/user" && w.2["company"] == "Octo Corp")
        })
    });
    app.click(Control::BUTTON, &msg!("github-account-addSsh"));
    app.fill(&app.t(&msg!("github-key-title")), "Desktop");
    app.fill(&app.t(&msg!("github-key-key")), "ssh-ed25519 AAAA");
    app.shot("account-key");
    app.click(Control::BUTTON, &msg!("ui-confirm-cancel"));
    app.click(Control::BUTTON, &msg!("github-key-delete", name = "Laptop"));
    app.shot("account-delete");
    app.click(Control::BUTTON, &msg!("github-integration-deleteAction"));
    wait_for("the key is deleted", || {
        world
            .github
            .with(|s| s.writes.iter().any(|w| w.0 == "DELETE" && w.1 == "/user/keys/4"))
    });
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn github_is_explored() {
    let world = World::new();
    world.repository("demo");
    world.github.with(|s| {
        s.scopes = "repo, read:org, admin:org".into();
        let tool = json!({"id": 90, "name": "tool", "full_name": "ana/tool", "description": "Small tools for the terminal",
            "stargazers_count": 1240, "forks_count": 37, "owner": {"login": "ana"}, "topics": ["cli", "rust"],
            "license": {"spdx_id": "MIT", "name": "MIT"}, "default_branch": "main",
            "html_url": "https://github.com/ana/tool", "clone_url": "https://github.com/ana/tool.git"});
        s.routes.insert("/search/repositories".into(), json!({"total_count": 3120, "items": [tool.clone(),
            {"id": 91, "name": "demo", "full_name": "octo/demo", "owner": {"login": "octo"}, "stargazers_count": 3}]}));
        s.routes.insert("/search/issues".into(), json!({"total_count": 1, "items": [
            {"number": 7, "title": "The colors are lost", "state": "open", "user": {"login": "bea"},
             "repository_url": "https://api.github.com/repos/ana/tool"}]}));
        s.repos.push(tool);
        s.repos.push(json!({"id": 92, "name": "site", "full_name": "acme/site", "private": true,
            "description": "The site of the team", "owner": {"login": "acme"}}));
        s.routes.insert("/repos/ana/tool/readme".into(), json!({"path": "README.md", "content": "IyBUb29sCgpTbWFsbCB0b29scyBmb3IgdGhlICoqdGVybWluYWwqKi4K"}));
        s.routes.insert("/repos/ana/tool/issues/7".into(), json!({"number": 7, "title": "The colors are lost",
            "state": "open", "user": {"login": "bea"}, "body": "Since the **last** version.", "created_at": "2026-12-01T10:00:00Z"}));
        s.routes.insert("/repos/ana/tool/issues/7/comments".into(), json!([
            {"id": 1, "user": {"login": "ana"}, "body": "Thank you, I am looking at it.", "created_at": "2026-12-02T10:00:00Z"}]));
        s.routes.insert("/user/memberships/orgs".into(), json!([
            {"state": "active", "role": "admin", "organization": {"login": "acme", "description": "Tools for everyone"}},
            {"state": "pending", "role": "member", "organization": {"login": "club"}}]));
        s.routes.insert("/users/acme".into(), json!({"id": 50, "login": "acme", "name": "Acme", "type": "Organization",
            "bio": null, "location": "Lyon", "followers": 12, "public_repos": 2, "html_url": "https://github.com/acme"}));
        s.routes.insert("/users/ana".into(), json!({"id": 9, "login": "ana", "type": "User"}));
        s.routes.insert("/orgs/acme/members".into(), json!([{"login": "ana"}]));
        s.routes.insert("/orgs/acme/teams".into(), json!([{"slug": "core", "name": "Core"}]));
        s.routes.insert("/orgs/acme/invitations".into(), json!([{"id": 3, "login": "bea", "role": "direct_member"}]));
        s.write_routes.insert("POST /orgs/acme/invitations".into(), (201, json!({})));
    });
    let app = world.start();
    connected(&app);
    app.click(Control::TAB, &msg!("github-page-explore"));
    app.click_named(Control::LIST_ITEM, "acme");
    app.find(Control::BUTTON, &app.t(&msg!("github-org-invite")));
    app.shot("explore-org");
    app.fill(&app.t(&msg!("github-org-invitee")), "ana");
    app.click(Control::BUTTON, &msg!("github-org-invite"));
    wait_for("the invitation is sent", || {
        world
            .github
            .with(|s| s.writes.iter().any(|w| w.2["invitee_id"] == 9))
    });
    app.fill(&app.t(&msg!("github-explore-search")), "tool");
    app.press(Key::Enter);
    app.click_named(Control::LIST_ITEM, "ana/tool");
    app.find(Control::BUTTON, &app.t(&msg!("github-explore-fork")));
    app.shot("explore-repository");
    app.click(Control::RADIO, &msg!("github-explore-issues"));
    app.click_named(Control::LIST_ITEM, "The colors are lost");
    app.find(Control::BUTTON, "ana/tool");
    app.shot("explore-issue");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_security_and_the_statistics_are_shown() {
    let world = World::new();
    world.repository("demo");
    administered(&world);
    world.github.with(|s| {
        s.scopes = "repo, read:org, read:packages, delete:packages".into();
        let base = "/repos/octo/demo";
        s.routes.insert(format!("{base}/dependabot/alerts"), json!([
            {"number": 1, "created_at": "2026-12-10T10:00:00Z", "html_url": "https://github.com/octo/demo/security/dependabot/1",
             "dependency": {"package": {"name": "smallbuf"}, "manifest_path": "Cargo.lock"},
             "security_advisory": {"summary": "Overflow when the buffer grows", "severity": "high",
                "description": "A **large** input writes past the end of the buffer."},
             "security_vulnerability": {"first_patched_version": {"identifier": "1.4.2"}}}]));
        s.routes.insert(format!("{base}/secret-scanning/alerts"), json!([]));
        s.write_routes.insert(format!("PATCH {base}/dependabot/alerts/1"), (200, json!({})));
        let weeks: Vec<u64> = (0..52).map(|w| (w * 7) % 23).collect();
        s.routes.insert(format!("{base}/stats/participation"), json!({"all": weeks}));
        s.routes.insert(format!("{base}/contributors"), json!([
            {"login": "octo", "contributions": 412}, {"login": "ana", "contributions": 57}]));
        let days: Vec<_> = (1..15).map(|d| json!({"timestamp": format!("2026-12-{d:02}T00:00:00Z"), "count": d * 3 % 11})).collect();
        s.routes.insert(format!("{base}/traffic/views"), json!({"count": 1280, "uniques": 97, "views": days}));
        s.routes.insert("/users/octo/packages".into(), json!([{"name": "demo", "version_count": 2,
            "visibility": "public", "updated_at": "2026-12-20T10:00:00Z", "repository": {"full_name": "octo/demo"}}]));
        s.routes.insert("/users/octo/packages/container/demo/versions".into(), json!([
            {"id": 8, "name": "sha256:0123456789abcdef", "created_at": "2026-12-20T10:00:00Z",
             "metadata": {"container": {"tags": ["1.2.0", "latest"]}}}]));
        s.write_routes.insert("DELETE /users/octo/packages/container/demo/versions/8".into(), (204, serde_json::Value::Null));
    });
    let app = world.start();
    administration(&app);
    app.press(Key::Escape);
    app.click(Control::BUTTON, &msg!("github-menu-repository"));
    app.click(Control::MENU_ITEM, &msg!("github-menu-insights"));
    let title = "Overflow when the buffer grows";
    let open = app.t(&msg!("github-security-open", name = title));
    app.find(Control::BUTTON, &open);
    app.shot("insights-security");
    app.click_named(Control::BUTTON, &open);
    app.click(Control::COMBO_BOX, &msg!("github-security-reason"));
    app.click(Control::LIST_ITEM, &msg!("github-security-reason-started"));
    app.shot("insights-alert");
    app.click(Control::BUTTON, &msg!("github-security-close"));
    wait_for("the alert is closed", || {
        world
            .github
            .with(|s| s.writes.iter().any(|w| w.2["dismissed_reason"] == "fix_started"))
    });
    app.click(Control::TAB, &msg!("github-insights-stats"));
    std::thread::sleep(Duration::from_secs(1));
    app.shot("insights-stats");
    app.click(Control::TAB, &msg!("github-insights-packages"));
    app.click_named(
        Control::BUTTON,
        &app.t(&msg!("github-package-open", name = "demo")),
    );
    app.find(
        Control::BUTTON,
        &app.t(&msg!("github-package-delete", name = "1.2.0")),
    );
    app.shot("insights-package");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_wiki_is_read_and_written() {
    let world = World::new();
    world.repository("demo");
    administered(&world);
    let wiki = world.wiki(&[
        ("Home.md", "# Welcome\n\nStart with [[the first steps|First Steps]], then [the settings](Settings).\n\n- [[Not written yet]]\n"),
        ("First-Steps.md", "Install it, then run `demo`.\n\n```sh\ndemo --port 8080\n```\n"),
        ("_Sidebar.md", "[[Home]]\n"),
    ]);
    let app = world.start();
    administration(&app);
    app.press(Key::Escape);
    app.click(Control::TAB, &msg!("git-desktop-wiki"));
    app.click_named(Control::LIST_ITEM, "First Steps");
    app.click_named(Control::LIST_ITEM, "Home");
    app.find(Control::BUTTON, &app.t(&msg!("github-wiki-edit")));
    app.shot("wiki");
    app.click(Control::BUTTON, &msg!("github-wiki-edit"));
    app.fill(&app.t(&msg!("github-wiki-text")), "# Welcome back");
    app.shot("wiki-edit");
    // What is written is not lost by a click.
    app.click_named(Control::LIST_ITEM, "First Steps");
    app.shot("wiki-give-up");
    app.click_last(Control::BUTTON, &app.t(&msg!("ui-confirm-cancel")));
    app.click(Control::BUTTON, &msg!("github-wiki-save"));
    let pages = || world.git(&wiki, &["show", "HEAD:Home.md"]);
    wait_for("the page is sent", || pages().contains("# Welcome back"));

    app.click(Control::BUTTON, &msg!("github-wiki-new"));
    app.fill(&app.t(&msg!("github-wiki-title")), "Questions");
    app.fill(&app.t(&msg!("github-wiki-text")), "None yet.");
    app.click(Control::BUTTON, &msg!("github-wiki-create"));
    app.find(Control::LIST_ITEM, "Questions");
    app.click(Control::BUTTON, &msg!("github-wiki-delete"));
    app.shot("wiki-delete");
    app.click_last(Control::BUTTON, &app.t(&msg!("github-wiki-delete")));
    app.gone("Questions");
    let files = world.git(&wiki, &["ls-tree", "--name-only", "HEAD"]);
    assert!(!files.contains("Questions"), "{files}");
}

#[test]
#[ignore = "drives the real application: cargo xtask e2e"]
fn discussions_are_read_and_written() {
    let world = World::new();
    world.repository("demo");
    administered(&world);
    world.github.with(|s| {
        let questions = json!({"id": "C1", "name": "Questions", "isAnswerable": true});
        let ideas = json!({"id": "C2", "name": "Idées", "isAnswerable": false});
        s.graphql.push(("hasDiscussionsEnabled".into(), json!({"data": {"repository": {
            "id": "R1", "hasDiscussionsEnabled": true,
            "discussionCategories": {"nodes": [questions, ideas]},
            "discussions": {"nodes": [
                {"number": 12, "title": "How do I change the port?", "author": {"login": "ana"},
                 "category": questions, "isAnswered": true, "updatedAt": "2026-12-20T10:00:00Z",
                 "comments": {"totalCount": 2}},
                {"number": 9, "title": "A dark theme for the documentation", "author": {"login": "octo"},
                 "category": ideas, "updatedAt": "2026-12-12T10:00:00Z", "comments": {"totalCount": 0}}]}}}})));
        s.graphql.push(("discussion(number".into(), json!({"data": {"repository": {"discussion": {
            "id": "D12", "number": 12, "title": "How do I change the port?", "url": "https://github.com/octo/demo/discussions/12",
            "body": "It always listens on `8080`.", "createdAt": "2026-12-19T10:00:00Z", "isAnswered": true,
            "author": {"login": "ana"}, "category": questions,
            "comments": {"totalCount": 2, "nodes": [
                {"id": "M1", "body": "Set `PORT` before starting it.", "createdAt": "2026-12-19T12:00:00Z",
                 "isAnswer": true, "viewerCanUnmarkAsAnswer": true, "author": {"login": "octo"},
                 "replies": {"nodes": [{"id": "M2", "body": "It works, **thank you**.",
                    "createdAt": "2026-12-20T10:00:00Z", "author": {"login": "ana"}}]}},
                {"id": "M3", "body": "It is also in the documentation.", "createdAt": "2026-12-20T09:00:00Z",
                 "viewerCanMarkAsAnswer": true, "author": {"login": "bob"}, "replies": {"nodes": []}}]}}}}})));
        s.graphql.push(("addDiscussionComment".into(), json!({"data": {}})));
        s.graphql.push(("createDiscussion".into(), json!({"data": {"createDiscussion": {"discussion": {"number": 12}}}})));
    });
    let app = world.start();
    administration(&app);
    app.press(Key::Escape);
    app.click(Control::TAB, &msg!("git-desktop-discussions"));
    app.click_named(Control::LIST_ITEM, "How do I change the port?");
    app.find(Control::BUTTON, &app.t(&msg!("github-discussions-unmark")));
    app.shot("discussion");
    app.click(Control::BUTTON, &msg!("github-discussions-reply"));
    app.fill(&app.t(&msg!("github-discussions-comment")), "Glad it works");
    app.click(Control::BUTTON, &msg!("github-discussions-send"));
    wait_for("the answer is sent", || {
        world.github.with(|s| {
            s.writes
                .iter()
                .any(|w| w.2["variables"]["input"]["replyToId"] == "M1")
        })
    });
    app.click(Control::BUTTON, &msg!("github-discussions-new"));
    app.fill(&app.t(&msg!("github-discussions-title")), "Another port");
    app.fill(&app.t(&msg!("github-discussions-body")), "Can it have two?");
    app.shot("discussion-new");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_board_is_shown_and_its_cards_moved() {
    let world = World::new();
    world.repository("demo");
    administered(&world);
    world.github.with(|s| {
        s.scopes = "repo, read:org, project".into();
        s.graphql.push(("viewer { projectsV2".into(), json!({"data": {"viewer": {"projectsV2": {"nodes": [
            {"id": "B1", "number": 1, "title": "Roadmap", "closed": false, "owner": {"login": "octo"}}]}}}})));
        s.graphql.push(("node(id".into(), json!({"data": {"node": {"id": "B1", "title": "Roadmap", "url": "https://github.com/users/octo/projects/1",
            "viewerCanUpdate": true,
            "fields": {"nodes": [
                {"id": "T", "name": "Title", "dataType": "TITLE"},
                {"id": "S", "name": "Status", "dataType": "SINGLE_SELECT", "options": [
                    {"id": "todo", "name": "Todo", "color": "GREEN"},
                    {"id": "doing", "name": "In progress", "color": "YELLOW"},
                    {"id": "done", "name": "Done", "color": "PURPLE"}]},
                {"id": "E", "name": "Estimate", "dataType": "NUMBER"},
                {"id": "D", "name": "Target", "dataType": "DATE"}]},
            "items": {"pageInfo": {"hasNextPage": false}, "nodes": [
                {"id": "I1", "content": {"__typename": "Issue", "number": 7, "title": "The window forgets its size",
                    "state": "OPEN", "url": "https://github.com/octo/demo/issues/7", "repository": {"nameWithOwner": "octo/demo"}},
                 "fieldValues": {"nodes": [{}, {"optionId": "todo", "field": {"id": "S"}},
                    {"number": 3.0, "field": {"id": "E"}}, {"date": "2027-01-15", "field": {"id": "D"}}]}},
                {"id": "I2", "content": {"__typename": "PullRequest", "number": 9, "title": "Faster start",
                    "state": "MERGED", "url": "https://github.com/octo/demo/pull/9", "repository": {"nameWithOwner": "octo/demo"}},
                 "fieldValues": {"nodes": [{"optionId": "done", "field": {"id": "S"}}]}},
                {"id": "I3", "content": {"__typename": "DraftIssue", "title": "Write the guide"},
                 "fieldValues": {"nodes": []}},
                {"id": "I4", "isArchived": true, "content": {"__typename": "DraftIssue", "title": "Old"}}]}}}})));
        s.graphql.push(("updateProjectV2ItemFieldValue".into(), json!({"data": {}})));
        s.graphql.push(("addProjectV2DraftIssue".into(), json!({"data": {}})));
    });
    let app = world.start();
    connected(&app);
    app.click(Control::TAB, &msg!("github-page-projects"));
    app.click_named(Control::BUTTON, "The window forgets its size");
    app.find(Control::BUTTON, &app.t(&msg!("github-boards-read")));
    app.shot("board");
    app.click_named(Control::COMBO_BOX, "Status");
    app.click_named(Control::LIST_ITEM, "In progress");
    wait_for("the card is moved", || {
        world.github.with(|s| {
            s.writes
                .iter()
                .any(|w| w.2["variables"]["input"]["value"]["singleSelectOptionId"] == "doing")
        })
    });
    app.click(Control::RADIO, &msg!("github-boards-asList"));
    app.fill(&app.t(&msg!("github-boards-add")), "Try the beta");
    app.shot("board-list");
    app.click(Control::BUTTON, &msg!("github-boards-addAction"));
    wait_for("the draft is added", || {
        world.github.with(|s| {
            s.writes
                .iter()
                .any(|w| w.2["variables"]["input"]["title"] == "Try the beta")
        })
    });
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn two_accounts_share_the_repositories() {
    let world = World::new();
    world.repository("demo");
    world.github.with(|s| {
        s.others.insert(
            "work-token".into(),
            json!({"id": 7, "login": "octo-work", "name": "Octo at work"}),
        );
    });
    let app = world.start();
    page(&app, &msg!("shell-nav-github"));
    app.click(Control::TAB, &msg!("github-page-repositories"));
    app.row("octo/demo");
    connected(&app);
    world.github.with(|s| {
        s.device = [DeviceAnswer::ApproveAs("work-token")].into();
    });
    page(&app, &msg!("shell-nav-settings"));
    app.click_last(Control::LINK, &app.t(&msg!("settings-sections-github")));
    app.click(Control::BUTTON, &msg!("github-accounts-add"));
    app.shot("accounts-connect");
    app.click(Control::BUTTON, &msg!("github-connect-start"));
    let owner = msg!("github-accounts-of", owner = "octo");
    app.scroll_to(Control::COMBO_BOX, &owner);
    // Not under the status bar.
    app.scroll(-250);
    app.shot("accounts");
    // The repositories of octo are read by the account of work.
    app.click(Control::COMBO_BOX, &owner);
    app.shot("accounts-list");
    world.github.with(|s| s.asked.clear());
    app.click_named(Control::LIST_ITEM, "@octo-work");
    wait_for("the repository is read with the other account", || {
        world
            .github
            .with(|s| s.asked.iter().any(|(login, _)| login == "octo-work"))
    });
    // Except this one.
    page(&app, &msg!("shell-nav-github"));
    app.click(Control::TAB, &msg!("github-page-current"));
    app.click(Control::BUTTON, &msg!("github-menu-repository"));
    app.click(Control::MENU_ITEM, &msg!("github-menu-repositorySettings"));
    let choice = app.t(&msg!("github-accounts-repository"));
    app.find(Control::COMBO_BOX, &choice);
    app.shot("accounts-repository");
    app.click_named(Control::COMBO_BOX, &choice);
    world.github.with(|s| s.asked.clear());
    app.click_named(Control::LIST_ITEM, "@octo");
    app.click(Control::BUTTON, &msg!("github-repoSettings-save"));
    wait_for("the repository is read with the first account", || {
        world.github.with(|s| {
            s.asked
                .iter()
                .any(|(login, path)| login == "octo" && path == "/graphql")
        })
    });
    // The first account leaves.
    page(&app, &msg!("shell-nav-settings"));
    app.click_last(Control::LINK, &app.t(&msg!("settings-sections-github")));
    app.click(Control::BUTTON, &msg!("github-settings-logout"));
    app.shot("accounts-leave");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_lines_of_a_file_lead_to_their_commit() {
    let world = World::new();
    let dir = world.repository("demo");
    std::fs::write(
        dir.join("main.rs"),
        "fn main() {\n    println!(\"hello\");\n}\n\nfn other() {}\n",
    )
    .unwrap();
    world.git(&dir, &["add", "."]);
    world.git(&dir, &["commit", "-q", "-m", "feat: say hello"]);
    std::fs::write(
        dir.join("main.rs"),
        "fn main() {\n    println!(\"hello, world\");\n}\n\nfn other() {}\n",
    )
    .unwrap();
    world.git(&dir, &["commit", "-q", "-a", "-m", "fix: greet the world"]);
    std::fs::write(
        dir.join("main.rs"),
        "fn main() {\n    println!(\"hello, world\");\n}\n\nfn other() {}\n\n// To do.\n",
    )
    .unwrap();
    let app = world.start();
    page(&app, &msg!("shell-nav-projects"));
    open_project(&app, "demo");
    app.click(Control::LINK, &msg!("views-project-tabs-files"));
    app.click_named(Control::TREE_ITEM, "main.rs");
    app.click(Control::BUTTON, &msg!("files-blame-title"));
    app.find(Control::BUTTON, "fix: greet the world");
    app.shot("blame");
    app.click_named(Control::BUTTON, "fix: greet the world");
    // In the Git tab, the commit alone.
    app.find(Control::EDIT, &app.t(&msg!("git-history-search")));
    app.shot("blame-commit");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_wsl_distribution_can_be_searched() {
    let world = World::new();
    let app = world.start();
    page(&app, &msg!("shell-nav-settings"));
    app.click_last(Control::LINK, &app.t(&msg!("settings-sections-projects")));
    app.find(
        Control::BUTTON,
        &app.t(&msg!("discovery-volumes-wsl", name = "Ubuntu")),
    );
    app.shot("settings-volumes");
    assert_eq!(app.text_problems(), Vec::<String>::new());
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_symbols_of_a_file_are_listed_and_reached() {
    let world = World::new();
    let dir = world.repository("demo");
    let mut code = String::from(
        "//! A demo.\n\nconst MAX: usize = 3;\n\nstruct Point {\n    x: i32,\n}\n\nimpl Point {\n    fn new() -> Self {\n        Self { x: 0 }\n    }\n\n    fn far(&self) -> bool {\n        self.x > 10\n    }\n}\n",
    );
    for i in 0..60 {
        let _ = write!(code, "\nfn step_{i}() {{\n    todo!();\n}}\n");
    }
    std::fs::write(dir.join("main.rs"), code).unwrap();
    let app = world.start();
    page(&app, &msg!("shell-nav-projects"));
    open_project(&app, "demo");
    app.click(Control::LINK, &msg!("views-project-tabs-files"));
    app.click_named(Control::TREE_ITEM, "main.rs");
    app.click(Control::BUTTON, &msg!("files-outline-toggle"));
    app.click_named(Control::BUTTON, "far");
    app.shot("outline");
    app.click(Control::BUTTON, &msg!("shell-palette-trigger"));
    app.fill(&app.t(&msg!("commands-palette-label")), "#");
    app.find(Control::LIST_ITEM, "step_3");
    app.shot("outline-palette");
    app.click_named(Control::LIST_ITEM, "step_5");
    std::thread::sleep(Duration::from_millis(500));
    app.shot("outline-place");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_look_of_the_editor_is_shared() {
    let world = World::new();
    let app = world.start();
    page(&app, &msg!("shell-nav-settings"));
    page(&app, &msg!("settings-sections-general"));
    app.scroll(-7);
    app.shot("editor-settings");
    let size = app.find(Control::EDIT, &app.t(&msg!("settings-keys-editor-fontSize")));
    app.open(&size);
    app.type_text("19");
    app.press(Key::Enter);
    app.shot("editor-settings-size");
    page(&app, &msg!("shell-nav-notes"));
    app.click(Control::BUTTON, &msg!("notes-new"));
    app.fill(&app.t(&msg!("notes-text")), "A **larger** text");
    app.shot("editor-note");
    page(&app, &msg!("shell-nav-snippets"));
    app.click_last(Control::BUTTON, &app.t(&msg!("snippets-new")));
    app.shot("editor-snippet-empty");
    app.fill(&app.t(&msg!("snippets-code")), "fn main() {}");
    app.shot("editor-snippet");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn two_files_are_shown_at_once() {
    let world = World::new();
    let dir = world.repository("demo");
    std::fs::write(dir.join("one.rs"), "fn one() {}\n").unwrap();
    std::fs::write(dir.join("two.rs"), "fn two() {}\n").unwrap();
    let app = world.start();
    page(&app, &msg!("shell-nav-projects"));
    open_project(&app, "demo");
    app.click(Control::LINK, &msg!("views-project-tabs-files"));
    for name in ["one.rs", "two.rs"] {
        app.open(&app.find(Control::TREE_ITEM, name));
        app.find(Control::TAB, name);
    }
    app.click(Control::BUTTON, &msg!("files-split-right"));
    app.find(Control::BUTTON, &app.t(&msg!("files-split-below")));
    app.shot("split-right");
    // The text of the editor reaches the screen readers.
    app.see("fn two() {}");
    app.click(Control::BUTTON, &msg!("files-split-below"));
    app.click_named(Control::TREE_ITEM, "README.md");
    app.shot("split-down");
    // The tabs are written once nothing changes for a second.
    std::thread::sleep(Duration::from_millis(1500));
    app.close();
    // The panes come back.
    let app = world.start();
    page(&app, &msg!("shell-nav-projects"));
    open_project(&app, "demo");
    app.click(Control::LINK, &msg!("views-project-tabs-files"));
    app.find(Control::BUTTON, &app.t(&msg!("files-split-beside")));
    for name in ["one.rs", "README.md", "two.rs"] {
        app.find(Control::TAB, name);
    }
    app.shot("split-again");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_terminal_marks_its_commands() {
    let world = World::new();
    world.repository("demo");
    let app = world.start();
    page(&app, &msg!("shell-nav-settings"));
    page(&app, &msg!("settings-sections-terminal"));
    app.scroll(-30);
    app.click(Control::BUTTON, &msg!("settings-terminal-integration"));
    app.shot("terminal-integration-setting");
    open_project(&app, "demo");
    app.click(Control::LINK, &msg!("views-project-tabs-terminals"));
    app.click(Control::BUTTON, &msg!("terminal-new-label"));
    app.find(Control::BUTTON, &app.t(&msg!("terminal-history-label")));
    std::thread::sleep(Duration::from_secs(4));
    for (name, line) in [
        ("Status", "git status"),
        ("Fail", "cmd /c exit 3"),
        ("Folder", "mkdir sub; cd sub"),
        ("Log", "git log --oneline"),
    ] {
        app.click(Control::RADIO, &msg!("terminal-project-commands"));
        app.click(Control::BUTTON, &msg!("terminal-commands-new"));
        app.fill(&app.t(&msg!("terminal-commands-name")), name);
        app.fill(&app.t(&msg!("terminal-commands-command")), line);
        app.click(Control::BUTTON, &msg!("terminal-commands-save"));
        app.click(Control::BUTTON, &msg!("terminal-commands-run", name = name));
        app.click(Control::RADIO, &msg!("terminal-consent-activeTerminal"));
        app.click(Control::BUTTON, &msg!("terminal-consent-run"));
        std::thread::sleep(Duration::from_millis(1500));
    }
    app.click(Control::RADIO, &msg!("terminal-project-terminals"));
    app.shot("terminal-marks");
    app.click(Control::BUTTON, &msg!("terminal-history-label"));
    app.shot("terminal-integration");
    app.press(Key::Escape);
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_shortcut_is_changed() {
    let world = World::new();
    let app = world.start();
    page(&app, &msg!("shell-nav-settings"));
    page(&app, &msg!("settings-sections-shortcuts"));
    app.shot("shortcuts");
    let edit = |title: Msg| {
        let name = app.t(&title);
        app.fill(&app.t(&msg!("settings-shortcuts-search")), &name);
        app.click(Control::BUTTON, &msg!("settings-shortcuts-edit", name = name));
        app.press(Key::F9);
    };
    edit(msg!("commands-shortcuts-help"));
    app.shot("shortcuts-typing");
    app.press(Key::Enter);
    app.press(Key::F9);
    app.see(&app.t(&msg!("shell-shortcutsHelp-title")));
    app.press(Key::Escape);
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_project_is_removed_with_its_tasks() {
    let world = World::new();
    let dir = world.repository("demo");
    let app = world.start();
    page(&app, &msg!("shell-nav-projects"));
    app.row("demo");
    page(&app, &msg!("shell-nav-tasks"));
    app.fill(&app.t(&msg!("tasks-new")), "Old work @demo");
    app.press(Key::Enter);
    app.row("Old work");
    open_project(&app, "demo");
    app.click(Control::BUTTON, &msg!("projects-actions", name = "demo"));
    app.click(Control::MENU_ITEM, &msg!("projects-remove-action", count = 1));
    app.click(Control::CHECK_BOX, &msg!("projects-remove-content", count = 1));
    app.shot("projects-remove");
    app.click(Control::BUTTON, &msg!("projects-remove-confirm"));
    page(&app, &msg!("shell-nav-tasks"));
    app.gone("Old work");
    app.click(Control::BUTTON, &msg!("tasks-trash"));
    app.see("Old work");
    app.shot("projects-remove-trash");
    assert!(dir.is_dir());
    // What NEXORA itself announces has its line.
    page(&app, &msg!("shell-nav-settings"));
    app.click_last(Control::LINK, &app.t(&msg!("settings-sections-notifications")));
    app.find(Control::CHECK_BOX, &app.t(&msg!("settings-notifications-toast")));
    app.shot("settings-notifications");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_project_and_a_terminal_have_their_own_window() {
    let world = World::new();
    world.repository("demo");
    let mut app = world.start();
    open_project(&app, "demo");
    app.click(Control::BUTTON, &msg!("projects-actions", name = "demo"));
    app.shot("window-project-menu");
    app.click(Control::MENU_ITEM, &msg!("projects-window-action"));
    app.switch_window();
    app.find(Control::TAB, &app.t(&msg!("views-project-tabs-overview")));
    app.shot("window-project");
    app.click(Control::TAB, &msg!("views-project-tabs-files"));
    app.shot("window-project-files");
    app.click(Control::TAB, &msg!("views-project-tabs-terminals"));
    app.click(Control::BUTTON, &msg!("terminal-new-label"));
    app.find(Control::BUTTON, &app.t(&msg!("terminal-tabs-splitRight")));
    app.shot("window-project-terminals");
    app.close_window();
    // The terminal goes on in the main window, then in its own.
    app.shot("window-main");
    page(&app, &msg!("shell-nav-terminals"));
    let tab = app.until("the tab of the terminal", |list| {
        list.iter().find(|e| e.control == Control::TAB).cloned()
    });
    app.menu_of(&tab);
    app.shot("window-terminal-menu");
    app.click(Control::MENU_ITEM, &msg!("terminal-tabs-newWindow"));
    app.shot("window-terminal-gone");
    app.switch_window();
    let tab = app.until("the tab of the terminal", |list| {
        list.iter().find(|e| e.control == Control::TAB).cloned()
    });
    app.shot("window-terminal");
    app.menu_of(&tab);
    app.shot("window-terminal-back");
    app.press(Key::Escape);
    app.close_window();
    app.until("the terminal back in the main window", |list| {
        list.iter().any(|e| e.control == Control::TAB).then_some(())
    });
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_settings_of_a_section_are_reset() {
    let world = World::new();
    let app = world.start();
    page(&app, &msg!("shell-nav-settings"));
    page(&app, &msg!("settings-sections-appearance"));
    app.click(Control::RADIO, &msg!("settings-appearance-themeLight"));
    app.shot("settings-section-changed");
    app.click(Control::BUTTON, &msg!("settings-reset-section"));
    app.shot("settings-section-reset");
    app.click(Control::BUTTON, &msg!("settings-reset-confirm"));
    app.see(&app.t(&msg!("settings-reset-done")));
    page(&app, &msg!("settings-sections-advanced"));
    app.scroll(-20);
    app.find(Control::BUTTON, &app.t(&msg!("settings-transfer-import")));
    app.shot("settings-transfer");
    assert_eq!(app.text_problems(), Vec::<String>::new());
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_line_tells_who_changed_it() {
    use std::fmt::Write as _;
    let world = World::new();
    let dir = world.repository("demo");
    let mut code =
        String::from("fn main() {\n    let same = 1 != 2 && 3 >= 2;\n    run(|x| x -> same);\n}\n");
    for i in 0..120 {
        let _ = write!(code, "\n/// Step {i}.\nfn step_{i}() -> u32 {{\n    {i}\n}}\n");
    }
    std::fs::write(dir.join("main.rs"), code).unwrap();
    world.git(&dir, &["add", "."]);
    world.git(&dir, &["commit", "-q", "-m", "Write the steps"]);
    let app = world.start();
    page(&app, &msg!("shell-nav-settings"));
    page(&app, &msg!("settings-sections-general"));
    app.scroll(-14);
    app.click(Control::BUTTON, &msg!("settings-keys-editor-minimap"));
    app.shot("editor-options");
    page(&app, &msg!("shell-nav-projects"));
    open_project(&app, "demo");
    app.click(Control::LINK, &msg!("views-project-tabs-files"));
    app.open(&app.find(Control::TREE_ITEM, "main.rs"));
    app.find(Control::TAB, "main.rs");
    std::thread::sleep(Duration::from_millis(1500));
    app.shot("line-author");
    app.close();
}

#[test]
#[ignore = "opens a window, needs rust-analyzer: cargo xtask e2e"]
fn a_language_server_checks_the_code() {
    let installed = std::process::Command::new("rust-analyzer")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !installed {
        return;
    }
    let world = World::new();
    let dir = world.repository("demo");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src").join("main.rs"),
        "struct Point {\n    x: i32,\n}\n\n/// Adds one.\nfn next(p: &Point) -> i32 {\n    p.x + 1\n}\n\nfn main() {\n    let p = Point { x: 1 };\n    let n: String = next(&p);\n    println!(\"{}\", n);\n    let total = p.x;\n    println!(\"{total}\");\n}\n",
    )
    .unwrap();
    let app = world.start();
    page(&app, &msg!("shell-nav-settings"));
    page(&app, &msg!("settings-sections-general"));
    app.scroll(-16);
    app.click(Control::BUTTON, &msg!("settings-keys-editor-inlayHints"));
    app.shot("server-settings");
    page(&app, &msg!("shell-nav-projects"));
    open_project(&app, "demo");
    app.click(Control::LINK, &msg!("views-project-tabs-files"));
    app.open(&app.find(Control::TREE_ITEM, "src"));
    app.open(&app.find(Control::TREE_ITEM, "main.rs"));
    app.find(Control::BUTTON, &app.t(&msg!("files-help-yes")));
    app.shot("server-ask");
    app.click(Control::BUTTON, &msg!("files-help-yes"));
    let count = msg!("files-problems-count", errors = 1, warnings = 0);
    // The server reads the standard library, then compiles.
    app.see_within(&app.t(&count), Duration::from_secs(120));
    app.click(Control::BUTTON, &count);
    std::thread::sleep(Duration::from_millis(500));
    app.shot("server-problems");

    // To the definition of the name of the problem, then another name.
    let row = app.find(Control::LIST_ITEM, "mismatched types src/main.rs:12");
    app.click_on(&row);
    std::thread::sleep(Duration::from_secs(1));
    app.press(Key::F12);
    std::thread::sleep(Duration::from_secs(2));
    app.press(Key::F2);
    app.fill(&app.t(&msg!("files-name")), "_one");
    app.shot("server-rename");
    app.click(Control::BUTTON, &msg!("files-code-renamePreview"));
    app.see(&app.t(&msg!("files-code-renameAsk", old = "next", name = "next_one")));
    app.shot("server-preview");
    app.click(Control::BUTTON, &msg!("files-renameConfirm"));
    app.see("= next_one(&p)");

    // Words offered, and what a call expects.
    for _ in 0..5 {
        app.press(Key::Down);
    }
    app.press(Key::End);
    app.press(Key::Enter);
    app.type_text("p.");
    std::thread::sleep(Duration::from_secs(2));
    app.shot("server-words");
    app.press(Key::Enter);
    app.see("    p.x");
    app.press(Key::End);
    app.type_text(";");
    app.press(Key::Enter);
    app.type_text("next_o");
    std::thread::sleep(Duration::from_secs(2));
    app.shot("server-functions");
    app.press(Key::Enter);
    std::thread::sleep(Duration::from_secs(2));
    app.shot("server-call");
    app.press(Key::Escape);
    let text = app.find(Control::EDIT, &app.t(&msg!("files-content")));
    // On the name of the function, line 6.
    app.hover(&text, 110, 108);
    std::thread::sleep(Duration::from_secs(2));
    app.shot("server-about");
    app.menu_of(&text);
    app.shot("server-menu");
    app.press(Key::Escape);
    app.click(Control::BUTTON, &msg!("files-save"));
    app.gone(&app.t(&msg!("files-unsaved")));

    // The symbols of the project in the palette.
    app.click(Control::BUTTON, &msg!("shell-palette-trigger"));
    app.type_text("#Poi");
    std::thread::sleep(Duration::from_secs(2));
    app.shot("server-names");
    app.press(Key::Escape);

    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_statistics_tell_what_was_done() {
    let world = World::new();
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .unwrap();
    for (name, file, every) in [("demo", "main.rs", 2_i64), ("api", "main.go", 5)] {
        let dir = world.repository(name);
        std::fs::write(dir.join(file), "fn main() {}\n").unwrap();
        for i in 0..60_i64 {
            let day = i * every + i % 3;
            for n in 0..=(i % 4) {
                let date = format!("--date={} +0000", now - day * 86_400 - n * 60);
                world.git(&dir, &["commit", "-q", "--allow-empty", "-m", "step", &date]);
            }
        }
    }
    let app = world.start();
    page(&app, &msg!("shell-nav-statistics"));
    std::thread::sleep(Duration::from_secs(4));
    app.shot("stats-month");
    app.click(Control::RADIO, &msg!("views-stats-year"));
    std::thread::sleep(Duration::from_secs(1));
    app.shot("stats-year");
    app.scroll(-10);
    app.shot("stats-more");
    app.scroll(-40);
    app.shot("stats-end");
    app.click(Control::BUTTON, &msg!("views-stats-resources"));
    std::thread::sleep(Duration::from_secs(2));
    app.shot("stats-resources");
    app.press(Key::Escape);
    page(&app, &msg!("shell-nav-settings"));
    page(&app, &msg!("settings-sections-privacy"));
    app.click(Control::BUTTON, &msg!("settings-keys-statistics-time"));
    app.shot("stats-privacy");
    app.click(Control::BUTTON, &msg!("settings-keys-statistics-time"));
    app.shot("stats-off");
    app.click(Control::BUTTON, &msg!("settings-privacy-statsConfirm"));
    page(&app, &msg!("shell-nav-dashboard"));
    app.click(Control::BUTTON, &msg!("views-dashboard-customize"));
    app.click(Control::BUTTON, &msg!("views-dashboard-add"));
    for widget in [
        msg!("views-dashboard-widgets-commits"),
        msg!("views-dashboard-widgets-languages"),
        msg!("views-dashboard-widgets-activeProjects"),
    ] {
        app.click(Control::BUTTON, &widget);
    }
    app.click(Control::BUTTON, &msg!("views-dashboard-done"));
    app.scroll(-40);
    app.shot("stats-widgets");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_module_is_turned_off_and_on() {
    let world = World::new();
    world.repository("demo");
    let app = world.start();
    page(&app, &msg!("shell-nav-extensions"));
    app.shot("extensions");
    let tasks = app.t(&msg!("shell-nav-tasks"));
    app.click_named(Control::LIST_ITEM, &tasks);
    app.shot("extensions-details");
    app.click(Control::BUTTON, &msg!("views-extensions-remove"));
    app.shot("extensions-ask");
    app.click_last(Control::BUTTON, &app.t(&msg!("views-extensions-remove")));
    // It is not installed any more, and can be again.
    let install = msg!("views-extensions-installName", name = tasks.clone());
    app.find(Control::BUTTON, &app.t(&install));
    app.shot("extensions-off");
    open_project(&app, "demo");
    app.shot("extensions-project");
    page(&app, &msg!("shell-nav-extensions"));
    app.click(Control::BUTTON, &install);
    app.find(Control::LINK, &tasks);
    app.shot("extensions-on");
    page(&app, &msg!("shell-nav-settings"));
    app.shot("extensions-link");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_link_opens_a_page() {
    let world = World::new();
    world.repository("demo");
    let app = world.start_with(&["--open", "nexora://tasks"]);
    app.see(&app.t(&msg!("tasks-search")));
    // Another link, while NEXORA runs.
    world.start_again(&app, &["--open", "nexora://settings/storage"]);
    app.find(Control::BUTTON, &app.t(&msg!("settings-storage-compact")));
    // Neither a page nor an order: nothing moves.
    world.start_again(&app, &["--open", "nexora://notes/../x", "--uninstall-cleanup"]);
    app.find(Control::BUTTON, &app.t(&msg!("settings-storage-compact")));
    open_project(&app, "demo");
    app.find(Control::BUTTON, &app.t(&msg!("views-project-copyLink")));
    app.shot("project-link");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_branch_is_opened_in_its_own_folder() {
    let world = World::new();
    let library = world.repository("library");
    let dir = world.repository("demo");
    let library = library.display().to_string();
    world.git(
        &dir,
        &["submodule", "--quiet", "add", "--", &library, "vendor/library"],
    );
    world.git(&dir, &["commit", "-q", "-m", "with a library"]);
    world.git(&dir, &["submodule", "--quiet", "deinit", "--force", "--all"]);
    let app = world.start();
    open_project(&app, "demo");
    app.click(Control::LINK, &msg!("views-project-tabs-git"));
    app.click(Control::TAB, &msg!("git-view-worktrees"));

    app.see(&app.t(&msg!("git-submodules-missing")));
    app.click(Control::BUTTON, &msg!("git-submodules-download"));
    wait_for("the submodule is downloaded", || {
        dir.join("vendor/library/README.md").is_file()
    });
    app.gone(&app.t(&msg!("git-submodules-missing")));

    app.click(Control::BUTTON, &msg!("git-worktrees-new"));
    app.fill(&app.t(&msg!("git-worktrees-branch")), "main");
    app.fill(&app.t(&msg!("git-worktrees-branch")), "fix/login");
    app.shot("worktree-new");
    app.click(Control::BUTTON, &msg!("git-worktrees-add"));
    app.see("fix/login");
    let made = world.projects().join("demo-fix-login");
    // The branch shows as soon as Git names it, before its files are there.
    wait_for("the files of the branch", || made.join("README.md").is_file());
    app.shot("worktrees");

    // Removing asks first.
    let remove = app.t(&msg!("git-worktrees-remove", name = "demo-fix-login"));
    app.click_named(Control::BUTTON, &remove);
    app.shot("worktree-remove");
    app.click(Control::BUTTON, &msg!("ui-confirm-cancel"));
    assert!(made.is_dir());

    // It is a project like another.
    app.click(Control::BUTTON, &msg!("git-worktrees-open"));
    // The page left also shows its name.
    app.gone(&remove);
    app.see(&app.t(&msg!("shell-project-switch", name = "demo-fix-login")));
    app.click(Control::TAB, &msg!("git-view-worktrees"));
    app.see(&app.t(&msg!("git-worktrees-main")));
    app.shot("worktree-project");
    app.close();
}

#[test]
#[ignore = "drives the real application: cargo xtask e2e"]
fn the_local_servers_are_listed_and_stopped() {
    let world = World::new();
    let dir = world.repository("demo");
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .unwrap()
        .port();
    // A server of the project: its command line names a file of it.
    let script = dir.join("server.ps1");
    std::fs::write(
        &script,
        "param($port)\n$l = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, $port)\n$l.Start()\nStart-Sleep 120\n",
    )
    .unwrap();
    let mut server = std::process::Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .arg(port.to_string())
        .spawn()
        .unwrap();
    let app = world.start();
    open_project(&app, "demo");
    page(&app, &msg!("shell-nav-statistics"));
    let row = format!("{port} powershell demo");
    app.see(&row);
    let every = msg!("views-servers-every");
    app.scroll_to(Control::CHECK_BOX, &every);
    app.shot("servers");
    // Programs of Windows listen too: the list grows, then is short again.
    let system = |list: &[nexora_e2e::Element]| {
        list.iter()
            .any(|e| e.control == Control::LIST_ITEM && e.name.ends_with(" svchost"))
    };
    app.click_on(&app.scroll_to(Control::CHECK_BOX, &every));
    app.until("the programs of Windows", |l| system(l).then_some(()));
    app.scroll_to(Control::CHECK_BOX, &every);
    app.shot("servers-every");
    app.click_on(&app.scroll_to(Control::CHECK_BOX, &every));
    app.until("the servers only", |l| (!system(l)).then_some(()));
    app.scroll_to(Control::CHECK_BOX, &every);
    let stop = app.t(&msg!("views-servers-stop"));
    app.click_beside(&row, &stop);
    app.shot("servers-stop");
    app.click_last(Control::BUTTON, &stop);
    app.gone(&row);
    assert!(!server.wait().unwrap().success());
}

#[test]
#[ignore = "drives the real application: cargo xtask e2e"]
fn the_graph_shows_the_branches_chosen() {
    let world = World::new();
    let dir = world.repository("demo");
    let git = |args: &[&str]| world.git(&dir, args);
    let commit = |file: &str, subject: &str| {
        World::write(&dir, file, subject);
        git(&["add", "."]);
        git(&["commit", "-q", "-m", subject]);
    };
    for (branch, merged) in [
        ("login", true),
        ("search", true),
        ("theme", false),
        ("old", false),
    ] {
        git(&["switch", "-q", "-c", branch, "main"]);
        commit(&format!("{branch}.txt"), &format!("Start {branch}"));
        commit(&format!("{branch}.txt"), &format!("Finish {branch}"));
        git(&["switch", "-q", "main"]);
        commit("main.txt", &format!("Before {branch}"));
        if merged {
            git(&["merge", "-q", "--no-ff", "-m", &format!("Merge {branch}"), branch]);
        }
    }
    let app = world.start();
    open_project(&app, "demo");
    app.click(Control::LINK, &msg!("views-project-tabs-git"));
    app.click(Control::TAB, &msg!("git-view-history"));
    app.click(Control::RADIO, &msg!("git-history-allBranches"));
    app.click_named(Control::LIST_ITEM, "Finish theme");
    std::thread::sleep(Duration::from_secs(1));
    app.shot("graph-kin");
    app.click(Control::RADIO, &msg!("git-history-chosenBranches"));
    app.click_named(Control::CHECK_BOX, "theme");
    app.shot("graph-choose");
    app.click(Control::BUTTON, &msg!("git-graph-show", count = 2));
    app.see("Finish theme");
    app.gone("Finish old");
    app.click(Control::CHECK_BOX, &msg!("git-history-firstParent"));
    app.gone("Finish login");
    app.see("Merge login");
    app.shot("graph-main-line");
}

#[test]
#[ignore = "drives the real application: cargo xtask e2e"]
fn the_assistant_shows_what_it_sends_first() {
    let world = World::new();
    let dir = world.repository("demo");
    World::write(&dir, "main.txt", "hello\nworld\n");
    World::write(&dir, ".env", "PASSWORD=hunter2\n");
    world.git(&dir, &["add", "-f", "."]);
    world.git(&dir, &["commit", "-q", "-m", "Say hello"]);
    let answer = "The commit adds a **greeting**.\n\n- `main.txt` says hello.\n- Nothing else changes.";
    world.github.with(|s| {
        s.elsewhere.insert(
            "/v1beta/models/gemini-3.5-flash-lite:generateContent".into(),
            json!({"candidates": [{"content": {"parts": [{"text": answer}]}}]}),
        );
    });
    let app = world.start();
    open_project(&app, "demo");
    app.click(Control::LINK, &msg!("views-project-tabs-git"));
    app.click(Control::TAB, &msg!("git-view-history"));
    app.click_named(Control::LIST_ITEM, "Say hello");
    // Without a key, nothing is read.
    app.click(Control::BUTTON, &msg!("git-history-explain"));
    app.see(&app.t(&msg!("common-errors-AI_KEY_MISSING")));
    app.shot("assistant-no-key");
    app.press(Key::Escape);
    page(&app, &msg!("shell-nav-settings"));
    page(&app, &msg!("settings-sections-git"));
    // Masked: what is typed cannot be read back.
    app.click(Control::EDIT, &msg!("settings-gemini-key"));
    app.type_text("a-key");
    app.click(Control::BUTTON, &msg!("settings-gemini-save"));
    app.see(&app.t(&msg!("settings-gemini-works")));
    app.shot("assistant-settings");
    open_project(&app, "demo");
    app.click(Control::LINK, &msg!("views-project-tabs-git"));
    app.click(Control::TAB, &msg!("git-view-history"));
    app.click_named(Control::LIST_ITEM, "Say hello");
    app.click(Control::BUTTON, &msg!("git-history-explain"));
    app.find(Control::BUTTON, &app.t(&msg!("views-explain-send")));
    app.shot("assistant-consent");
    app.click(Control::BUTTON, &msg!("views-explain-send"));
    app.find(Control::BUTTON, &app.t(&msg!("views-explain-copy")));
    app.shot("assistant-answer");
    app.press(Key::Escape);

    // The last command of a terminal, with what it wrote.
    page(&app, &msg!("shell-nav-settings"));
    page(&app, &msg!("settings-sections-terminal"));
    app.scroll(-30);
    app.click(Control::BUTTON, &msg!("settings-terminal-integration"));
    open_project(&app, "demo");
    app.click(Control::LINK, &msg!("views-project-tabs-terminals"));
    app.click(Control::BUTTON, &msg!("terminal-new-label"));
    app.find(Control::BUTTON, &app.t(&msg!("terminal-history-label")));
    std::thread::sleep(Duration::from_secs(4));
    app.click(Control::RADIO, &msg!("terminal-project-commands"));
    app.click(Control::BUTTON, &msg!("terminal-commands-new"));
    app.fill(&app.t(&msg!("terminal-commands-name")), "Wrong");
    app.fill(&app.t(&msg!("terminal-commands-command")), "git checkout nowhere");
    app.click(Control::BUTTON, &msg!("terminal-commands-save"));
    app.click(Control::BUTTON, &msg!("terminal-commands-run", name = "Wrong"));
    app.click(Control::RADIO, &msg!("terminal-consent-activeTerminal"));
    app.click(Control::BUTTON, &msg!("terminal-consent-run"));
    std::thread::sleep(Duration::from_secs(2));
    app.click(Control::RADIO, &msg!("terminal-project-terminals"));
    app.click(Control::BUTTON, &msg!("terminal-explain"));
    app.find(Control::BUTTON, &app.t(&msg!("views-explain-send")));
    app.shot("assistant-terminal");
}

#[test]
#[ignore = "drives the real application: cargo xtask e2e"]
fn another_github_server_is_asked_twice() {
    let world = World::new();
    let app = world.start();
    page(&app, &msg!("shell-nav-settings"));
    app.click_last(Control::LINK, &app.t(&msg!("settings-sections-github")));
    app.scroll(-30);
    app.fill(&app.t(&msg!("github-server-host")), "git.example.com");
    app.find(Control::EDIT, &app.t(&msg!("github-server-client")));
    app.scroll(-30);
    app.shot("github-server");
    app.fill(&app.t(&msg!("github-server-client")), "Iv1.0123456789abcdef");
    app.click(Control::BUTTON, &msg!("github-server-change"));
    app.find(Control::BUTTON, &app.t(&msg!("github-server-confirm")));
    app.shot("github-server-confirm");
    app.press(Key::Escape);
    app.fill(&app.t(&msg!("github-server-host")), ":80");
    app.shot("github-server-wrong");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_request_is_imported_and_sent() {
    let world = World::new();
    let demo = world.repository("demo");
    let server = world.github.url().to_string();
    std::fs::write(
        demo.join("openapi.yaml"),
        format!(
            "openapi: 3.0.0\nservers: [{{ url: '{server}' }}]\npaths:\n  /pets/1:\n    get: {{ tags: [Pets], summary: Read a pet }}\n    \
             delete: {{ tags: [Pets], summary: Remove a pet }}\n"
        ),
    )
    .unwrap();
    world.github.with(|s| {
        s.elsewhere.insert(
            "/pets/1".into(),
            json!({"id": 1, "name": "Rex", "tags": ["good", "dog"]}),
        );
    });
    let app = world.start();
    open_project(&app, "demo");
    app.click(Control::LINK, &msg!("views-project-tabs-requests"));
    app.see(&app.t(&msg!("requests-empty")));
    app.shot("requests-empty");
    app.click(Control::BUTTON, &msg!("requests-import"));
    app.shot("requests-import");
    app.click_named(Control::MENU_ITEM, "openapi.yaml");
    app.click_named(Control::BUTTON, "GET Read a pet");
    app.click(Control::BUTTON, &msg!("requests-send"));
    app.see("200 OK");
    app.shot("requests-answer");

    // A secret in clear is refused, and said so.
    app.click(Control::EDIT, &msg!("requests-headers"));
    app.type_text("Authorization: Bearer abc");
    app.see(&app.t(&msg!("common-errors-REQUEST_SECRET", header = "Authorization")));
    app.shot("requests-secret");
    app.close();
}

#[test]
#[ignore = "drives the real application: cargo xtask e2e"]
fn the_containers_of_docker_are_managed() {
    let world = World::new();
    world.repository("demo");
    let app = world.start();
    open_project(&app, "demo");
    // Off until it is asked for.
    page(&app, &msg!("shell-nav-extensions"));
    app.click(
        Control::BUTTON,
        &msg!(
            "views-extensions-installName",
            name = app.t(&msg!("shell-nav-docker"))
        ),
    );
    app.shot("docker-off");
    page(&app, &msg!("shell-nav-docker"));
    let state = |name: &str, state: Msg| format!("{name} {}", app.t(&state));
    app.see(&state("shop-web-1", msg!("docker-state-running")));
    app.see(&state("old-cache", msg!("docker-state-stopped")));
    app.see(&app.t(&msg!("docker-project", name = "demo")));
    app.shot("docker");
    let web = state("shop-web-1", msg!("docker-state-running"));
    app.click_beside(&web, &app.t(&msg!("docker-logs")));
    std::thread::sleep(Duration::from_secs(1));
    app.shot("docker-logs");
    app.click(Control::BUTTON, &msg!("docker-logsClose"));
    app.click_beside(&web, &app.t(&msg!("docker-stop")));
    app.see(&state("shop-web-1", msg!("docker-state-stopped")));
    app.click(Control::BUTTON, &msg!("docker-startAll"));
    app.see(&state("shop-db-1", msg!("docker-state-running")));
    let cache = state("old-cache", msg!("docker-state-stopped"));
    let remove = app.t(&msg!("docker-remove"));
    app.click_beside(&cache, &remove);
    app.shot("docker-remove");
    app.click_last(Control::BUTTON, &remove);
    app.gone(&cache);
    app.click(Control::TAB, &msg!("docker-images"));
    app.see("nginx:1.29");
    app.shot("docker-images");
    app.click_beside("nginx:1.29", &remove);
    app.click_last(Control::BUTTON, &remove);
    let refused = "image is being used by stopped container c3d4c3d4";
    app.see(&app.t(&msg!("common-errors-DOCKER_REFUSED", message = refused)));
    app.shot("docker-refused");
}

#[test]
#[ignore = "drives the real application: cargo xtask e2e"]
fn a_database_is_added_and_read() {
    let world = World::new();
    let file = world.projects().join("shop.db");
    world.database(&file);
    let app = world.start();
    page(&app, &msg!("shell-nav-extensions"));
    let name = app.t(&msg!("shell-nav-databases"));
    app.click(
        Control::BUTTON,
        &msg!("views-extensions-installName", name = name),
    );
    page(&app, &msg!("shell-nav-databases"));
    app.shot("databases-empty");
    app.click(Control::BUTTON, &msg!("databases-new"));
    app.fill(&app.t(&msg!("databases-name")), "Shop");
    app.shot("databases-form");
    app.click(Control::COMBO_BOX, &msg!("databases-kind"));
    app.click_named(Control::LIST_ITEM, "PostgreSQL");
    app.click(Control::BUTTON, &msg!("databases-save"));
    app.see(&app.t(&msg!("databases-password")));
    app.shot("databases-server");
    app.click(Control::COMBO_BOX, &msg!("databases-kind"));
    app.click_named(Control::LIST_ITEM, "SQLite");
    app.click(Control::BUTTON, &msg!("databases-save"));
    app.see(&app.t(&msg!("databases-wrongFile")));
    app.shot("databases-wrong");
    app.fill(&app.t(&msg!("databases-file")), &file.to_string_lossy());
    app.click(Control::BUTTON, &msg!("databases-test"));
    std::thread::sleep(Duration::from_secs(1));
    app.shot("databases-works");
    app.click(Control::BUTTON, &msg!("databases-save"));
    app.see("customers");
    app.fill(&app.t(&msg!("databases-query")), "DELETE FROM customers");
    app.click(Control::BUTTON, &msg!("databases-run"));
    app.see(&app.t(&msg!("common-errors-DATABASE_READ_ONLY")));
    app.shot("databases-read-only");
    app.click_named(Control::BUTTON, "customers");
    app.see("1, Ada Lovelace, London, NULL");
    app.click_beside("customers", &app.t(&msg!("databases-showColumns")));
    app.shot("databases-rows");
}

#[test]
#[ignore = "drives the real application: cargo xtask e2e"]
fn an_extension_is_installed_used_and_removed() {
    let world = World::new();
    world.repository("demo");
    world.extension();
    let app = world.start();
    page(&app, &msg!("shell-nav-extensions"));
    app.shot("extension-none");
    app.click(Control::BUTTON, &msg!("views-extensions-install"));
    app.see(&app.t(&msg!("views-extensions-installTitle", name = "Hello NEXORA")));
    app.shot("extension-consent");
    app.click(Control::BUTTON, &msg!("views-extensions-installConfirm"));
    app.see(&app.t(&msg!("views-extensions-installed")));
    app.shot("extension-card");
    let french = nexora_e2e::language().tag() == "fr";
    let hello = if french { "Bonjour" } else { "Hello" };
    app.click_named(Control::BUTTON, hello);
    app.see(if french { "Vos projets" } else { "Your projects" });
    app.fill(if french { "Votre nom" } else { "Your name" }, "Ada");
    app.shot("extension-page");
    app.click_named(Control::BUTTON, if french { "Dire bonjour" } else { "Say hello" });
    app.see(if french {
        "Saluts jusqu’ici : 1"
    } else {
        "Greetings so far: 1"
    });
    app.shot("extension-answer");
    app.click(Control::BUTTON, &msg!("views-extensions-back"));
    app.click(Control::BUTTON, &msg!("views-extensions-remove"));
    app.shot("extension-remove");
    app.click_last(Control::BUTTON, &app.t(&msg!("views-extensions-remove")));
    app.gone(hello);
}

#[test]
#[ignore = "drives the application: cargo xtask e2e"]
fn the_pods_of_kubernetes_are_looked_at() {
    let world = World::new();
    let app = world.start();
    page(&app, &msg!("shell-nav-extensions"));
    app.click(
        Control::BUTTON,
        &msg!(
            "views-extensions-installName",
            name = app.t(&msg!("shell-nav-kubernetes"))
        ),
    );
    page(&app, &msg!("shell-nav-kubernetes"));
    app.see(&app.t(&msg!("kubernetes-chooseHint")));
    app.shot("kubernetes-choose");
    app.click(Control::COMBO_BOX, &msg!("kubernetes-context"));
    app.click_named(
        Control::LIST_ITEM,
        &app.t(&msg!("kubernetes-current", name = "staging".to_string())),
    );
    let pod = |name: &str, health: Msg| format!("{name} {}", app.t(&health));
    let api = pod("shop api-5c6b7", msg!("kubernetes-health-failing"));
    app.see(&api);
    app.see(&pod("shop web-7d9f8", msg!("kubernetes-health-running")));
    app.see(&pod("shop import-xk2", msg!("kubernetes-health-starting")));
    app.see(&pod("jobs cleanup-28", msg!("kubernetes-health-done")));
    app.shot("kubernetes");
    app.click_beside(&api, &app.t(&msg!("kubernetes-logsBefore")));
    app.see(&app.t(&msg!("kubernetes-logsBeforeOf", name = "api-5c6b7".to_string())));
    app.shot("kubernetes-logs");
    app.click(Control::BUTTON, &msg!("kubernetes-logsClose"));
    app.fill(&app.t(&msg!("kubernetes-search")), "jobs");
    app.gone(&api);
    app.click(Control::COMBO_BOX, &msg!("kubernetes-context"));
    app.click_named(Control::LIST_ITEM, "production");
    app.see(&app.t(&msg!("common-errors-KUBERNETES_UNAVAILABLE")));
    app.shot("kubernetes-away");
}

#[test]
#[ignore = "drives the application: cargo xtask e2e"]
fn the_merge_requests_of_gitlab_are_read() {
    let world = World::new();
    world.elsewhere("shop", "https://gitlab.com/group/app.git");
    let app = world.start();
    page(&app, &msg!("shell-nav-projects"));
    app.click(Control::BUTTON, &msg!("projects-add-action"));
    app.row("chosen");
    page(&app, &msg!("shell-nav-extensions"));
    app.click(
        Control::BUTTON,
        &msg!(
            "views-extensions-installName",
            name = app.t(&msg!("shell-nav-forges"))
        ),
    );
    page(&app, &msg!("shell-nav-forges"));
    let line = |text: &str, state: Msg| format!("{text} {}", app.t(&state));
    let cart = line("!12 Load the cart twice as fast", msg!("forges-stage-open"));
    app.see(&cart);
    app.see(&line("!11 Try another theme", msg!("forges-stage-draft")));
    app.click(Control::CHECK_BOX, &msg!("forges-all"));
    app.see(&line("!9 Fix the total", msg!("forges-stage-merged")));
    app.click_named(Control::LIST_ITEM, &cart);
    app.see("Load the cart twice as fast");
    app.shot("forges");
    app.click(Control::TAB, &msg!("forges-issues"));
    app.see(&line(
        "#4 The total is wrong with two currencies",
        msg!("forges-stage-open"),
    ));
    app.shot("forges-issues");
    app.click(Control::TAB, &msg!("forges-pipelines"));
    app.see(&line("#902 theme", msg!("forges-run-failed")));
    app.shot("forges-pipelines");
    // An account, approved in the browser.
    app.click(Control::BUTTON, &msg!("forges-accounts"));
    app.fill(&app.t(&msg!("forges-app")), "unknown");
    app.click(Control::BUTTON, &msg!("forges-connect"));
    app.see(&app.t(&msg!("common-errors-FORGE_APP_REFUSED")));
    app.shot("forges-refused");
    app.click(Control::EDIT, &msg!("forges-app"));
    app.press(Key::End);
    for _ in "unknown".chars() {
        app.press(Key::Backspace);
    }
    app.fill(&app.t(&msg!("forges-app")), nexora_e2e::forge::APP);
    app.click(Control::BUTTON, &msg!("forges-connect"));
    app.see("K3XW-9PLM");
    app.shot("forges-code");
    app.see("gitlab.com ann");
    app.shot("forges-account");
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn two_computers_and_a_team_share_a_folder() {
    let world = World::new();
    let folder = world.shared();
    let laptop = Computer::first(Role::Mine, &folder);
    laptop.note("Packing list", "- charger\n- badge");
    laptop.sync();
    let app = world.start();
    let settings = || {
        page(&app, &msg!("shell-nav-settings"));
        app.click(Control::LINK, &msg!("sync-title"));
    };
    settings();
    app.see(&app.t(&msg!("sync-mineAdd")));
    app.shot("sync-empty");
    app.click(Control::BUTTON, &msg!("sync-mineAdd"));
    app.click(Control::BUTTON, &msg!("sync-choose"));
    app.see("chosen");
    // Without the key of the folder.
    app.click(Control::BUTTON, &msg!("sync-go"));
    app.see(&app.t(&msg!("sync-needsKey")));
    app.shot("sync-key");
    app.click(Control::EDIT, &msg!("sync-key"));
    app.type_text(&laptop.key());
    app.click(Control::BUTTON, &msg!("sync-go"));
    app.see("LAPTOP");
    app.shot("sync-mine");
    page(&app, &msg!("shell-nav-notes"));
    app.see("Packing list");
    // Changed here, read there.
    app.menu_of(&app.find(Control::LIST_ITEM, "Packing list"));
    app.click(Control::MENU_ITEM, &msg!("notes-delete"));
    app.gone("- charger");
    settings();
    app.click(Control::BUTTON, &msg!("sync-now"));
    std::thread::sleep(Duration::from_secs(1));
    laptop.sync();
    assert_eq!(laptop.titles(), ["Packing list"]);
    // Leaving keeps the notes.
    app.click(Control::BUTTON, &msg!("sync-leave"));
    app.see(&app.t(&msg!("sync-leaveTitle")));
    app.shot("sync-leave");
    app.click_last(Control::BUTTON, &app.t(&msg!("sync-leave")));
    app.see(&app.t(&msg!("sync-mineAdd")));

    let team = tempfile::tempdir().unwrap();
    let colleague = Computer::first(Role::Team, team.path());
    colleague.sync();
    app.click(Control::BUTTON, &msg!("sync-teamAdd"));
    app.fill(&app.t(&msg!("sync-teamName")), "Support");
    app.fill(&app.t(&msg!("sync-folder")), &team.path().display().to_string());
    app.click(Control::EDIT, &msg!("sync-key"));
    app.type_text(&colleague.key());
    app.click(Control::BUTTON, &msg!("sync-go"));
    app.see("Support");
    page(&app, &msg!("shell-nav-notes"));
    app.click(Control::BUTTON, &msg!("notes-new"));
    app.type_text("Opening hours");
    app.see("Opening hours");
    std::thread::sleep(Duration::from_secs(2));
    app.menu_of(&app.find(Control::LIST_ITEM, "Opening hours"));
    app.see(&app.t(&msg!("sync-share", name = "Support".to_string())));
    app.shot("sync-share");
    app.click(
        Control::MENU_ITEM,
        &msg!("sync-share", name = "Support".to_string()),
    );
    app.see(&app.t(&msg!("sync-shared")));
    colleague.sync();
    assert_eq!(colleague.titles(), ["Opening hours"]);
    settings();
    app.see("Support");
    app.shot("sync-team");
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn what_another_program_does_to_a_repository_shows_at_once() {
    let world = World::new();
    let dir = world.repository("demo");
    let remote = world.shared().join("demo.git");
    world.git(&dir, &["init", "-q", "--bare", &remote.display().to_string()]);
    world.git(
        &dir,
        &["config", "remote.origin.pushurl", &remote.display().to_string()],
    );
    world.git(&dir, &["push", "-q", "-u", "origin", "main"]);
    let app = world.start();
    open_project(&app, "demo");
    app.click(Control::LINK, &msg!("views-project-tabs-git"));
    // Nothing is clicked from here on: the view follows by itself.
    let stage = |path: &str| app.t(&msg!("git-changes-stageFile", path = path.to_string()));
    let unstage = |path: &str| app.t(&msg!("git-changes-unstageFile", path = path.to_string()));
    std::fs::write(dir.join("outside.txt"), "one\n").unwrap();
    app.find(Control::BUTTON, &stage("outside.txt"));
    world.git(&dir, &["add", "outside.txt"]);
    app.find(Control::BUTTON, &unstage("outside.txt"));
    app.shot("git-follows-stage");
    world.git(&dir, &["commit", "-q", "-m", "Made in another terminal"]);
    app.gone(&unstage("outside.txt"));
    app.click(Control::TAB, &msg!("git-view-history"));
    app.see("Made in another terminal");
    world.git(&dir, &["commit", "-q", "--allow-empty", "-m", "And a second one"]);
    app.see("And a second one");
    world.git(&dir, &["push", "-q"]);
    world.git(&dir, &["switch", "-q", "-c", "elsewhere"]);
    app.see("elsewhere");
    app.shot("git-follows-history");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_window_goes_into_a_project_and_its_terminals_go_on() {
    let world = World::new();
    world.repository("demo");
    world.repository("other");
    let app = world.start();
    app.shot("global-sidebar");
    open_project(&app, "other");
    open_project(&app, "demo");
    app.shot("project-sidebar");
    app.click(Control::LINK, &msg!("views-project-tabs-files"));
    app.shot("project-editor");
    app.click(Control::LINK, &msg!("views-project-tabs-git"));
    app.shot("project-git");
    app.click(Control::LINK, &msg!("views-project-tabs-terminals"));
    app.click(Control::BUTTON, &msg!("terminal-new-label"));
    app.find(Control::BUTTON, &app.t(&msg!("terminal-tabs-splitRight")));
    std::thread::sleep(Duration::from_secs(2));
    app.shot("project-terminals");
    // Another project, from the top bar: the terminal of the first goes on.
    app.click(Control::BUTTON, &msg!("shell-project-switch", name = "demo"));
    app.shot("project-switcher");
    app.click_named(Control::MENU_ITEM, "other");
    app.find(
        Control::BUTTON,
        &app.t(&msg!("shell-project-switch", name = "other")),
    );
    page(&app, &msg!("shell-nav-terminals"));
    app.find(Control::BUTTON, &app.t(&msg!("terminal-tabs-splitRight")));
    app.shot("global-terminals");
    // Closing asks first, and may be given up.
    app.ask_close();
    app.see(&app.t(&msg!("terminal-close-appTitle")));
    app.shot("quit-with-a-terminal");
    app.press(Key::Escape);
    app.gone(&app.t(&msg!("terminal-close-appTitle")));
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn an_extension_of_the_catalogue_is_installed() {
    let mut world = World::new();
    let demo = world.repository("demo");
    World::write(&demo, "main.rs", "fn main() {} // TODO: say hello\n");
    world.git(&demo, &["add", "."]);
    world.git(&demo, &["commit", "-q", "-m", "Start"]);
    World::write(
        &demo,
        "main.rs",
        "fn main() {} // TODO: say hello\n// FIXME: end\n",
    );
    world.catalogue();
    let french = nexora_e2e::language().tag() == "fr";
    let (finder, work) = if french {
        ("Chercheur de TODO", "Travail en attente")
    } else {
        ("To-do finder", "Unfinished work")
    };
    let app = world.start();
    page(&app, &msg!("shell-nav-extensions"));
    app.find(Control::LIST_ITEM, finder);
    app.shot("catalogue");
    app.fill(&app.t(&msg!("views-extensions-search")), "todo");
    app.gone(work);
    app.click_named(Control::LIST_ITEM, finder);
    // Given on the site, read with the catalogue.
    let average = if french { "4,5" } else { "4.5" };
    app.shot("catalogue-detail");
    app.see(&app.t(&msg!("views-extensions-rating", average = average, count = 12)));
    let install = |name: &str| {
        app.click(
            Control::BUTTON,
            &msg!("views-extensions-installName", name = name.to_string()),
        );
        app.see(&app.t(&msg!("views-extensions-installTitle", name = name.to_string())));
        app.shot("catalogue-consent");
        app.click(Control::BUTTON, &msg!("views-extensions-installConfirm"));
        app.find(Control::BUTTON, &app.t(&msg!("views-extensions-offConfirm")));
    };
    install(finder);
    app.shot("catalogue-installed");
    app.click_named(
        Control::BUTTON,
        if french { "Trouver les TODO" } else { "Find to-dos" },
    );
    app.click_named(Control::BUTTON, "demo");
    app.see("say hello");
    app.see("main.rs:2");
    app.shot("catalogue-todos");
    app.click(Control::BUTTON, &msg!("views-extensions-back"));
    app.click(Control::BUTTON, &msg!("ui-searchInput-clear"));
    app.click_named(Control::LIST_ITEM, work);
    install(work);
    app.click_named(
        Control::BUTTON,
        if french {
            "Voir ce qui reste"
        } else {
            "See what is left"
        },
    );
    app.see("main");
    app.shot("catalogue-pending");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn the_copy_of_the_store_leaves_the_updates_to_it() {
    let mut world = World::new();
    world.store = true;
    let app = world.start();
    page(&app, &msg!("shell-nav-settings"));
    page(&app, &msg!("settings-sections-updates"));
    app.see(&app.t(&msg!("settings-updates-off-store")));
    app.gone(&app.t(&msg!("settings-updates-check")));
    app.shot("updates-store");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn what_was_read_shows_at_once_when_the_page_comes_back() {
    let world = World::new();
    world.repository("demo");
    let repo = |path: &str| format!("/repos/octo/demo{path}");
    let commit = "a".repeat(40);
    let issue = json!({"number": 7, "id": 70, "node_id": "I_7", "title": "Fix the zoom", "state": "open",
        "body": "It is lost on the second screen.", "user": {"login": "zoe"}, "labels": [],
        "html_url": "https://github.com/octo/demo/issues/7",
        "created_at": "2026-12-01T10:00:00Z", "updated_at": "2026-12-01T10:00:00Z"});
    world.github.with(|s| {
        s.routes.extend([
            (repo("/issues"), json!([issue])),
            (
                repo("/branches"),
                json!([{"name": "main", "commit": {"sha": commit}}]),
            ),
            (repo("/tags"), json!([])),
            (
                repo(&format!("/git/trees/{commit}")),
                json!({"tree": [{"path": "remote.rs", "mode": "100644", "type": "blob",
                    "sha": "b".repeat(40), "size": 12}]}),
            ),
        ]);
    });
    let app = world.start();
    connected(&app);
    let issues = || {
        app.click(Control::TAB, &msg!("github-page-current"));
        app.click(Control::TAB, &msg!("git-desktop-issues"));
    };
    issues();
    app.see("Fix the zoom");
    app.click(Control::TAB, &msg!("git-desktop-code"));
    app.find(Control::TREE_ITEM, "remote.rs");

    // GitHub does not answer any more: nothing of what was read is lost,
    // and nothing is awaited.
    world.github.fail("/", Failure::Status(503), None);
    page(&app, &msg!("shell-nav-projects"));
    app.shot("instant-projects");
    page(&app, &msg!("shell-nav-github"));
    let soon = Duration::from_secs(2);
    issues();
    app.see_within("Fix the zoom", soon);
    app.shot("instant-issues");
    app.click(Control::TAB, &msg!("git-desktop-code"));
    app.see_within("remote.rs", soon);
    app.shot("instant-code");
    app.close();
}

#[test]
#[ignore = "opens a window: cargo xtask e2e"]
fn a_folder_outside_the_projects_is_edited() {
    let world = World::new();
    let dir = world.shared().join("loose");
    World::write(&dir, ".gitignore", "secret.txt\nbuilt/\n");
    World::write(&dir, "main.rs", "fn main() {}\n");
    World::write(&dir, "secret.txt", "ignored\n");
    World::write(&dir, "built/out.txt", "ignored\n");
    world.git(&dir, &["init", "-q", "-b", "main"]);
    let file = dir.join("main.rs").display().to_string();
    let app = world.start_with(&["--file", &file]);
    // What Git ignores is listed too, in dark grey.
    for name in ["main.rs", "secret.txt", "built"] {
        app.find(Control::TREE_ITEM, name);
    }
    app.shot("editor-page");
    // The same for a program that asks while the window is open.
    let other = dir.join("secret.txt").display().to_string();
    world.start_again(&app, &["--file", &other]);
    app.find(Control::TAB, "secret.txt");
    app.shot("editor-page-ignored");
    app.close();
}
