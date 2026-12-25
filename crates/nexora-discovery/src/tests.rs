//! Tests of the discovery service on a migrated database and real folders.

use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use nexora_core::{AppError, Bus, ErrorCode, SystemClock};
use nexora_db::Db;
use nexora_db::queries::discovery as q;
use nexora_platform::system::{Volume, VolumeKind};

use crate::events::{COMPLETED, Completed};
use crate::exclusions::{RuleKind, RuleSource};
use crate::{Config, Mode, Options, Rule, Service};

struct Fixture {
    service: Service,
    db: Arc<Db>,
    bus: Bus,
    dir: tempfile::TempDir,
}

fn open() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::open(&dir.path().join("nexora.db")).unwrap());
    nexora_db::migrate::migrate(&db, &dir.path().join("backups"), SystemTime::now()).unwrap();
    let bus = Bus::default();
    let mut cfg = Config::new(
        db.clone(),
        bus.clone(),
        Arc::new(SystemClock),
        String::new(),
        Vec::new(),
    );
    cfg.volumes = Box::new(|| Ok(Vec::new()));
    cfg.is_ssd = Box::new(|_| None);
    // Removes the test folder instead of using the real Recycle Bin.
    cfg.trash = Box::new(|p| std::fs::remove_dir_all(p).map_err(AppError::internal));
    cfg.home = dir.path().join("home").display().to_string();
    cfg.app_dirs = vec![dir.path().join("appdata").display().to_string()];
    cfg.dev_roots = None;
    std::fs::create_dir_all(dir.path().join("code")).unwrap();
    Fixture {
        service: Service::new(cfg),
        db,
        bus,
        dir,
    }
}

fn write(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

impl Fixture {
    fn code(&self) -> std::path::PathBuf {
        self.dir.path().join("code")
    }

    fn repo(&self, name: &str, url: &str) {
        let root = self.code();
        write(&root, &format!("{name}/.git/HEAD"), "ref: refs/heads/main\n");
        std::fs::create_dir_all(root.join(name).join(".git/objects")).unwrap();
        write(
            &root,
            &format!("{name}/.git/config"),
            &format!("[remote \"origin\"]\n\turl = {url}\n"),
        );
    }

    fn options(&self) -> Options {
        Options {
            mode: Mode::Targeted,
            detect_non_git: true,
            targets: vec![self.code().display().to_string()],
            ..Options::default()
        }
    }

    fn scan(&self) -> Completed {
        self.service.run(&self.options(), &|| Ok(()), None).unwrap()
    }

    /// (name, status) of the discovered projects, sorted.
    fn projects(&self) -> Vec<(String, String)> {
        let mut rows: Vec<_> = self
            .db
            .read(|conn| Ok(q::list_discovered_projects(conn, 100).unwrap()))
            .unwrap()
            .into_iter()
            .map(|r| (r.name, r.status))
            .collect();
        rows.sort();
        rows
    }
}

#[test]
fn a_scan_adds_the_projects_and_a_rescan_marks_the_missing_ones() {
    let f = open();
    let events = f.bus.subscribe(Some(Box::new(|n| n == COMPLETED)), 0);
    f.repo("app", "git@github.com:owner/app.git");
    f.repo("lib", "https://gitlab.com/g/lib.git");
    write(&f.code(), "tool/Cargo.toml", "[package]");
    let done = f.scan();
    assert_eq!(done.new, 3);
    assert_eq!(done.totals.github, 1);
    assert!(!done.cancelled);
    assert!(events.recv_timeout(std::time::Duration::from_secs(1)).is_ok());
    assert_eq!(
        f.projects(),
        [
            ("app".to_string(), "active".to_string()),
            ("lib".to_string(), "active".to_string()),
            ("tool".to_string(), "active".to_string())
        ]
    );
    let repo_key: Option<String> =
        f.db.read(|conn| {
            Ok(conn
                .query_row(
                    "SELECT repo_key FROM git_remotes WHERE is_primary = 1 AND provider = 'github'",
                    [],
                    |r| r.get(0),
                )
                .unwrap())
        })
        .unwrap();
    assert_eq!(repo_key.as_deref(), Some("github.com/owner/app"));

    std::fs::remove_dir_all(f.code().join("lib")).unwrap();
    let again = f.scan();
    assert_eq!(again.new, 0);
    assert_eq!(again.missing, 1);
    assert!(f.projects().contains(&("lib".to_string(), "missing".to_string())));
    let runs = f.service.runs(10).unwrap();
    assert_eq!(runs.len(), 2);
    assert!(runs.iter().all(|r| r.status == "completed"));
}

#[test]
fn an_ignored_project_is_not_imported_again() {
    let f = open();
    f.repo("app", "https://github.com/o/app");
    f.scan();
    let id: String =
        f.db.read(|conn| {
            Ok(conn
                .query_row("SELECT id FROM projects", [], |r| r.get(0))
                .unwrap())
        })
        .unwrap();
    f.service.ignore_project(&id).unwrap();
    assert_eq!(f.scan().new, 0);
    assert_eq!(f.projects().len(), 0);
}

#[test]
fn a_cancelled_scan_is_recorded_as_such() {
    let f = open();
    f.repo("app", "https://github.com/o/app");
    let done = f
        .service
        .run(&f.options(), &|| Err(AppError::new(ErrorCode::Cancelled)), None)
        .unwrap();
    assert!(done.cancelled);
    assert_eq!(done.missing, 0);
    assert_eq!(f.service.runs(1).unwrap()[0].status, "cancelled");
    assert!(!f.service.is_running());
}

#[test]
fn excluded_folders_are_skipped_and_explained() {
    let f = open();
    f.repo("app", "https://github.com/o/app");
    f.repo("secret", "https://github.com/o/secret");
    let secret = f.code().join("secret").display().to_string();
    let id = f
        .service
        .add_exclusion(Rule::new(RuleKind::Path, secret.clone(), RuleSource::User))
        .unwrap();
    assert_eq!(f.scan().new, 1);
    let rule = f.service.test_exclusion(&secret).unwrap().unwrap();
    assert_eq!(rule.id, id);
    assert!(
        f.service
            .exclusions()
            .unwrap()
            .iter()
            .any(|e| e.rule.id == id && e.enabled)
    );
    f.service.remove_exclusion(&id).unwrap();
    assert_eq!(
        f.service.remove_exclusion(&id).unwrap_err().code(),
        ErrorCode::NotFound
    );
    assert_eq!(f.scan().new, 1);
}

#[test]
fn built_in_exclusions_can_be_switched_off() {
    let f = open();
    write(&f.code(), "web/node_modules/dep/go.mod", "module dep");
    write(&f.code(), "web/package.json", "{}");
    let modules = f.code().join("web/node_modules").display().to_string();
    assert_eq!(
        f.service.test_exclusion(&modules).unwrap().unwrap().pattern,
        "node_modules"
    );
    f.service
        .set_default_exclusion(RuleKind::Name, "node_modules", false)
        .unwrap();
    let rule = f.service.test_exclusion(&modules).unwrap();
    assert!(rule.is_none_or(|r| r.pattern != "node_modules"));
    let off = f.service.exclusions().unwrap();
    assert!(off.iter().any(|e| e.rule.pattern == "node_modules" && !e.enabled));
    f.service
        .set_default_exclusion(RuleKind::Name, "node_modules", true)
        .unwrap();
    assert_eq!(
        f.service.test_exclusion(&modules).unwrap().unwrap().pattern,
        "node_modules"
    );
    let unknown = f.service.set_default_exclusion(RuleKind::Name, "nothing", false);
    assert_eq!(unknown.unwrap_err().code(), ErrorCode::NotFound);
}

#[test]
fn selected_folders_are_scanned_in_their_mode() {
    let f = open();
    f.repo("app", "https://github.com/o/app");
    let options = Options {
        mode: Mode::SelectedRoots,
        ..Options::default()
    };
    let none = f.service.run(&options, &|| Ok(()), None);
    assert_eq!(none.unwrap_err().code(), ErrorCode::DiscoveryNoRoots);
    assert_eq!(
        f.service
            .add_root(&f.dir.path().join("absent").display().to_string())
            .unwrap_err()
            .code(),
        ErrorCode::PathNotFound
    );
    f.service.add_root(&f.code().display().to_string()).unwrap();
    assert_eq!(f.service.roots().unwrap().len(), 1);
    assert_eq!(f.service.run(&options, &|| Ok(()), None).unwrap().new, 1);
    let id = f.service.roots().unwrap()[0].id.clone();
    f.service.remove_root(&id).unwrap();
    assert_eq!(
        f.service.remove_root(&id).unwrap_err().code(),
        ErrorCode::NotFound
    );
}

fn project_id(f: &Fixture, name: &str) -> String {
    f.db.read(|conn| {
        Ok(conn
            .query_row("SELECT id FROM projects WHERE name = ?", [name], |r| r.get(0))
            .unwrap())
    })
    .unwrap()
}

fn status(f: &Fixture, id: &str) -> String {
    f.db.read(|conn| {
        Ok(conn
            .query_row("SELECT status FROM projects WHERE id = ?", [id], |r| r.get(0))
            .unwrap())
    })
    .unwrap()
}

#[test]
fn a_folder_is_added_by_hand_and_hidden_paths_are_restored() {
    let f = open();
    f.repo("app", "https://github.com/o/app");
    let app = f.code().join("app").display().to_string();
    let id = f.service.add_project(&app).unwrap();
    assert_eq!(f.service.add_project(&app).unwrap(), id);
    let source: String =
        f.db.read(|conn| {
            Ok(conn
                .query_row("SELECT source FROM projects", [], |r| r.get(0))
                .unwrap())
        })
        .unwrap();
    assert_eq!(source, "manual");
    let root = if cfg!(windows) { "C:\\" } else { "/" };
    assert_eq!(
        f.service.add_project(root).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    let absent = f.code().join("absent").display().to_string();
    assert_eq!(
        f.service.add_project(&absent).unwrap_err().code(),
        ErrorCode::PathNotFound
    );

    f.service.ignore_project(&id).unwrap();
    let ignored = f.service.ignored_paths().unwrap();
    assert_eq!(ignored.len(), 1);
    let restored = f.service.restore_ignored(&ignored[0].key).unwrap();
    assert!(restored.is_some());
    assert_eq!(f.service.ignored_paths().unwrap().len(), 0);
    assert_eq!(f.projects().len(), 1);
}

#[test]
fn verification_marks_missing_and_restored_projects_and_relocation_follows_a_move() {
    let f = open();
    f.repo("app", "https://github.com/o/app");
    f.scan();
    let id = project_id(&f, "app");
    let moved = f.code().join("moved");
    std::fs::rename(f.code().join("app"), &moved).unwrap();
    let verified = f.service.verify().unwrap();
    assert_eq!(verified.checked, 1);
    assert_eq!(verified.missing, std::slice::from_ref(&id));
    assert_eq!(status(&f, &id), "missing");

    f.service.relocate(&id, &moved.display().to_string()).unwrap();
    assert_eq!(status(&f, &id), "active");
    f.repo("other", "https://github.com/o/other");
    f.scan();
    let other = f.code().join("other").display().to_string();
    assert_eq!(
        f.service.relocate(&id, &other).unwrap_err().code(),
        ErrorCode::Conflict
    );

    std::fs::rename(&moved, f.code().join("app")).unwrap();
    f.service
        .relocate(&id, &f.code().join("app").display().to_string())
        .unwrap();
    let again = f.service.verify().unwrap();
    assert_eq!(again.missing.len() + again.restored.len(), 0);
}

#[test]
fn a_project_moved_by_hand_keeps_what_is_attached_to_it() {
    let f = open();
    let log = "0000 1111 A <a@example.com> 1700000000 +0000\tcommit (initial): first\n";
    f.repo("app", "https://github.com/o/app");
    f.repo("local", "");
    write(&f.code(), "local/.git/logs/HEAD", log);
    f.scan();
    let (app, local) = (project_id(&f, "app"), project_id(&f, "local"));
    let sql = |text: &str| {
        f.db.write(|tx| {
            tx.execute_batch(text).unwrap();
            Ok(())
        })
        .unwrap();
    };
    let count = |text: &str| -> i64 {
        f.db.read(|c| Ok(c.query_row(text, [], |r| r.get(0)).unwrap()))
            .unwrap()
    };
    sql(&format!(
        "INSERT INTO file_favorites VALUES ('{app}', 'a.txt', 1);
         INSERT INTO project_env_profiles VALUES ('p-000001', '{app}', 'dev', 1, 1);"
    ));
    assert_eq!(f.service.found_moves().unwrap(), []);

    // One is found by its remote and branch, the other by its reflog.
    std::fs::create_dir_all(f.code().join("sub")).unwrap();
    std::fs::rename(f.code().join("app"), f.code().join("sub/renamed")).unwrap();
    std::fs::rename(f.code().join("local"), f.code().join("sub/local")).unwrap();
    f.scan();
    let moves = f.service.found_moves().unwrap();
    assert_eq!(moves.len(), 2, "{moves:?}");
    let of = |id: &str| moves.iter().find(|m| m.missing == id).unwrap().clone();
    assert!(of(&local).new_path.ends_with("local"));

    let renamed = of(&app);
    sql(&format!(
        "INSERT INTO file_favorites VALUES ('{0}', 'a.txt', 1), ('{0}', 'b.txt', 1);
         INSERT INTO project_env_profiles VALUES ('p-000002', '{0}', 'dev', 1, 1);",
        renamed.found
    ));
    f.service.accept_move(&app, &renamed.found).unwrap();
    assert_eq!(status(&f, &app), "active");
    assert_eq!(project_id(&f, "renamed"), app);
    assert_eq!(count("SELECT count(*) FROM file_favorites"), 2);
    assert_eq!(count("SELECT count(*) FROM project_env_profiles"), 2);
    assert_eq!(count("SELECT sum(is_default) FROM project_env_profiles"), 1);
    assert_eq!(
        f.service.accept_move(&app, &renamed.found).unwrap_err().code(),
        ErrorCode::NotFound
    );

    // Refused: never proposed again, both projects stay.
    let other = of(&local);
    f.service.refuse_move(&local, &other.found).unwrap();
    assert_eq!(f.service.found_moves().unwrap(), []);
    assert_eq!(status(&f, &local), "missing");
    assert_eq!(status(&f, &other.found), "active");
}

#[test]
fn a_second_clone_already_known_is_not_a_move() {
    let f = open();
    f.repo("app", "https://github.com/o/app");
    f.repo("copy", "https://github.com/o/app");
    f.scan();
    std::thread::sleep(std::time::Duration::from_millis(5));
    f.scan();
    std::fs::remove_dir_all(f.code().join("app")).unwrap();
    f.scan();
    assert_eq!(status(&f, &project_id(&f, "app")), "missing");
    assert_eq!(f.service.found_moves().unwrap(), []);
}

#[test]
fn only_a_repository_outside_protected_folders_is_deleted() {
    let f = open();
    f.repo("app", "https://github.com/o/app");
    write(&f.code(), "tool/Cargo.toml", "[package]");
    f.scan();
    let tool = project_id(&f, "tool");
    let err = f.service.delete_from_disk(&tool).unwrap_err();
    assert_eq!(err.code(), ErrorCode::ProjectDeleteRefused);
    assert!(f.code().join("tool").exists());

    let app = project_id(&f, "app");
    f.service.delete_from_disk(&app).unwrap();
    assert!(!f.code().join("app").exists());
    assert_eq!(f.projects().len(), 1);

    // The profile and NEXORA's folders, and their parents, are refused.
    let home = f.dir.path().join("home");
    std::fs::create_dir_all(home.join(".git")).unwrap();
    let id = f.service.add_project(&home.display().to_string()).unwrap();
    assert_eq!(
        f.service.delete_from_disk(&id).unwrap_err().code(),
        ErrorCode::ProjectDeleteRefused
    );
    let data = f.dir.path().join("appdata").join("data");
    std::fs::create_dir_all(&data).unwrap();
    let id = f.service.add_project(&data.display().to_string()).unwrap();
    assert_eq!(
        f.service.delete_from_disk(&id).unwrap_err().code(),
        ErrorCode::ProjectDeleteRefused
    );
    assert!(data.exists());
}

#[test]
fn languages_are_detected_once_then_refreshed_later() {
    let f = open();
    f.repo("app", "https://github.com/o/app");
    write(&f.code(), "app/main.go", "package main");
    write(&f.code(), "app/go.mod", "module app");
    f.scan();
    assert_eq!(f.service.detect_languages(10, &|| true).unwrap(), 1);
    let language: Option<String> =
        f.db.read(|conn| {
            Ok(conn
                .query_row("SELECT detected_language FROM projects", [], |r| r.get(0))
                .unwrap())
        })
        .unwrap();
    assert_eq!(language.as_deref(), Some("go"));
    assert_eq!(f.service.detect_languages(10, &|| true).unwrap(), 0);
}

#[test]
fn remotes_reported_by_git_are_saved_when_they_change() {
    let f = open();
    f.repo("app", "git@github.com:owner/app.git");
    f.scan();
    let id = project_id(&f, "app");
    let events = f
        .bus
        .subscribe(Some(Box::new(|n| n == crate::events::REMOTES_CHANGED)), 0);
    let remote = |name: &str, url: &str| nexora_git::GitRemote {
        name: name.into(),
        fetch_url: url.into(),
        push_url: String::new(),
    };
    let same = [remote("origin", "git@github.com:owner/app.git")];
    assert!(!f.service.sync_remotes(&id, &same).unwrap());
    let changed = [
        remote("upstream", "https://me:secret@github.com/up/app.git"),
        remote("origin", "https://github.com/owner/renamed.git"),
    ];
    assert!(f.service.sync_remotes(&id, &changed).unwrap());
    assert!(events.recv_timeout(std::time::Duration::from_secs(1)).is_ok());
    let rows: Vec<(String, String, i64)> =
        f.db.read(|conn| {
            let mut stmt = conn
                .prepare("SELECT name, fetch_url, is_primary FROM git_remotes ORDER BY name")
                .unwrap();
            Ok(stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect())
        })
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[0],
        ("origin".into(), "https://github.com/owner/renamed.git".into(), 1)
    );
    assert!(!rows[1].1.contains("secret"), "{rows:?}");
    assert!(!f.service.sync_remotes(&id, &changed).unwrap());
    assert!(!f.service.sync_remotes("unknown", &changed).unwrap());
}

#[test]
fn a_project_moves_with_the_projects_it_holds() {
    let f = open();
    f.repo("app", "https://github.com/o/app");
    f.scan();
    let app = project_id(&f, "app");
    write(&f.code(), "app/tools/cli/Cargo.toml", "[package]");
    let cli = f
        .service
        .add_project(&f.code().join("app/tools/cli").display().to_string())
        .unwrap();
    let parent = f.dir.path().join("repos").join("github");
    let go = |id: &str| f.service.move_project(id, &parent, &|| Ok(()), &|_, _| ());
    let moved = go(&app).unwrap();
    assert!(!moved.original_left);
    assert!(!f.code().join("app").exists());
    let folder = f.service.project_folder(&app).unwrap();
    assert_eq!(folder, moved.path);
    assert!(folder.join(".git").join("HEAD").is_file());
    assert_eq!(
        f.service.project_folder(&cli).unwrap(),
        folder.join("tools").join("cli")
    );
    assert_eq!(status(&f, &app), "active");
    assert_eq!(go(&app).unwrap().path, folder, "already there: nothing to do");

    // Its place is taken.
    f.repo("app", "https://github.com/o/app2");
    let other = f
        .service
        .add_project(&f.code().join("app").display().to_string())
        .unwrap();
    assert_eq!(go(&other).unwrap_err().code(), ErrorCode::Conflict);
    assert!(f.code().join("app").exists());
}

#[test]
fn a_linked_or_protected_folder_does_not_move() {
    let f = open();
    let parent = f.dir.path().join("repos");
    let refused = |path: &Path| {
        let id = f.service.add_project(&path.display().to_string()).unwrap();
        let e = f
            .service
            .move_project(&id, &parent, &|| Ok(()), &|_, _| ())
            .unwrap_err();
        assert_eq!(e.code(), ErrorCode::ProjectMoveRefused);
        assert!(path.exists());
        e.params().get("reason").cloned().unwrap()
    };
    write(
        &f.code(),
        "tree/.git",
        "gitdir: C:/elsewhere/.git/worktrees/tree\n",
    );
    assert_eq!(refused(&f.code().join("tree")), "linked");
    let home = f.dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    assert_eq!(refused(&home), "protectedFolder");
    write(f.dir.path(), "outer/Cargo.toml", "[package]");
    let id = f
        .service
        .add_project(&f.dir.path().join("outer").display().to_string())
        .unwrap();
    let inside = f.dir.path().join("outer").join("repos");
    let e = f
        .service
        .move_project(&id, &inside, &|| Ok(()), &|_, _| ())
        .unwrap_err();
    assert_eq!(e.params().get("reason").map(String::as_str), Some("targetInside"));
}

#[test]
fn the_worktrees_of_a_moved_repository_follow() {
    let f = open();
    f.repo("app", "https://github.com/o/app");
    let slashes = |p: &Path| p.display().to_string().replace('\\', "/");
    let (old, tree) = (f.code().join("app"), f.code().join("tree"));
    write(
        &old,
        ".git/worktrees/tree/gitdir",
        &format!("{}\n", slashes(&tree.join(".git"))),
    );
    write(
        &tree,
        ".git",
        &format!("gitdir: {}\n", slashes(&old.join(".git/worktrees/tree"))),
    );
    let id = f.service.add_project(&old.display().to_string()).unwrap();
    let parent = f.dir.path().join("repos");
    let moved = f
        .service
        .move_project(&id, &parent, &|| Ok(()), &|_, _| ())
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(tree.join(".git")).unwrap(),
        format!("gitdir: {}\n", slashes(&moved.path.join(".git/worktrees/tree")))
    );
}

#[cfg(windows)]
#[test]
fn a_folder_in_use_stays_where_it_is() {
    use std::os::windows::fs::OpenOptionsExt;
    let f = open();
    f.repo("app", "https://github.com/o/app");
    let file = f.code().join("app").join("open.txt");
    std::fs::write(&file, "x").unwrap();
    let id = f
        .service
        .add_project(&f.code().join("app").display().to_string())
        .unwrap();
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&file)
        .unwrap();
    let parent = f.dir.path().join("repos");
    let go = || f.service.move_project(&id, &parent, &|| Ok(()), &|_, _| ());
    assert_eq!(go().unwrap_err().code(), ErrorCode::ProjectInUse);
    assert!(file.exists());
    drop(held);
    assert!(go().is_ok());
}

#[test]
fn a_quick_scan_finds_a_clone_made_in_a_folder_left_out() {
    let mut f = open();
    let root = f.dir.path().to_path_buf();
    f.service.cfg.cache = Some(root.join("cache"));
    f.service.cfg.volumes = Box::new(move || {
        Ok(vec![Volume {
            root: root.clone(),
            serial: 1,
            kind: VolumeKind::Fixed,
            file_system: "NTFS".into(),
            ready: true,
            label: String::new(),
            total: 0,
            free: 0,
        }])
    });
    for leaf in ["a/empty", "b/files", "c"] {
        write(&f.code(), &format!("{leaf}/notes.txt"), "text");
    }
    // The folders settle before the scan that keeps them.
    std::thread::sleep(std::time::Duration::from_millis(2_100));
    let quick = Options {
        reuse_leaves: true,
        ..f.options()
    };
    let scan = || f.service.run(&quick, &|| Ok(()), None).unwrap().totals;
    let first = scan();
    assert_eq!(first.visited, 6);
    assert_eq!(scan().visited, 6, "folders left out are counted");
    f.repo("a/empty", "git@github.com:owner/app.git");
    f.repo("c/new", "git@github.com:owner/new.git");
    assert_eq!(scan().github, 2);
}

#[test]
fn the_wsl_distributions_are_listed_and_left_out() {
    let mut f = open();
    f.service.cfg.wsl = Box::new(|| vec!["Ubuntu".into()]);
    let volumes = f.service.volumes().unwrap();
    assert_eq!(volumes.len(), 1);
    assert!(volumes[0].present && !volumes[0].included);
    f.service.set_volume_included(&volumes[0].id, true).unwrap();
    assert!(f.service.volumes().unwrap()[0].included);
}
