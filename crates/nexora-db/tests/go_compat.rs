//! A database written by the Go version (`fixtures/go-v11.db`: its driver,
//! its goose migrations and its sqlc queries) is opened, read and changed by
//! the Rust version without loss; only the migrations added after the Go
//! version (new tables) are applied.

#![allow(clippy::unwrap_used, reason = "test helpers fail the test")]

use std::path::Path;
use std::time::{Duration, SystemTime};

use nexora_db::queries::{app_meta, discovery, git, github, projects, settings, terminal};
use nexora_db::{Db, DbResultExt, migrate};

fn copy_of_fixture() -> (tempfile::TempDir, Db) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("nexora.db");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go-v11.db"),
        &file,
    )
    .unwrap();
    let db = Db::open(&file).unwrap();
    (dir, db)
}

#[test]
fn the_go_database_only_gets_the_migrations_of_the_rust_version() {
    let (dir, db) = copy_of_fixture();
    let now = SystemTime::UNIX_EPOCH + Duration::from_hours(500_000);
    let result = migrate::migrate(&db, &dir.path().join("backups"), now).unwrap();
    // 11 is the last migration of the Go version; the ones after it are
    // new tables only, applied after a backup.
    assert_eq!((result.from, result.to), (11, 12));
    assert!(result.backup.is_some(), "a backup before changing the database");
}

#[test]
fn the_go_data_reads_and_changes() {
    let (_dir, db) = copy_of_fixture();
    db.read(|c| {
        assert_eq!(app_meta::get_meta(c, "fixture").db()?, "go-v11");
        let stored = settings::list_settings(c).db()?;
        let keys: Vec<&str> = stored.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(keys, ["core.theme", "terminal.fontSize"]);
        assert_eq!(stored[0].value_json, "\"dark\"");

        let project = projects::list_projects(c, &list_all()).db()?;
        assert_eq!(project.len(), 1);
        let p = &project[0];
        assert_eq!(
            (p.name.as_str(), p.path.as_str(), p.is_favorite, p.is_git),
            ("Sample — été", r"C:\dev\sample", 1, 1)
        );
        assert_eq!(p.head_branch.as_deref(), Some("main"));
        assert_eq!(
            (p.provider.as_str(), p.owner.as_str(), p.repo_name.as_str()),
            ("github", "example", "sample")
        );
        assert_eq!(p.technologies_json, r#"["rust"]"#);
        assert!(p.tags_json.contains(r#""name":"work""#) && p.tags_json.contains("#3366FF"));
        assert_eq!(p.modules_json, r#"["crates/app"]"#);
        assert_eq!(p.total, 1);

        let volumes = discovery::list_volumes(c).db()?;
        assert_eq!(
            (volumes[0].serial.as_str(), volumes[0].is_ssd),
            ("1234-ABCD", Some(1))
        );
        assert_eq!(github::get_github_account(c).db()?.login, "example");
        let profiles = terminal::list_terminal_profiles(c, Some("prj-1")).db()?;
        assert_eq!(
            (profiles[0].name.as_str(), profiles[0].env_json.as_str()),
            ("Web", r#"{"PORT":"3000"}"#)
        );
        let sessions = terminal::list_terminal_sessions(c).db()?;
        assert_eq!(sessions[0].content, b"PS> echo ok\r\nok\r\n");
        assert_eq!(git::list_status_repositories(c).db()?.len(), 1);
        Ok(())
    })
    .unwrap();

    db.write(|tx| {
        app_meta::set_meta(
            tx,
            &app_meta::SetMetaParams {
                key: "fixture".into(),
                value: "rust".into(),
            },
        )
        .db()?;
        let changed = projects::set_project_favorite(
            tx,
            &projects::SetProjectFavoriteParams {
                is_favorite: 0,
                updated_at: 2,
                id: "prj-1".into(),
            },
        )
        .db()?;
        assert_eq!(changed, 1);
        Ok(())
    })
    .unwrap();
    db.read(|c| {
        assert_eq!(app_meta::get_meta(c, "fixture").db()?, "rust");
        assert_eq!(projects::list_projects(c, &list_all()).db()?[0].is_favorite, 0);
        Ok(())
    })
    .unwrap();
    nexora_db::backups::integrity_check(&db).unwrap();
}

/// Every filter of `ListProjects` set to "any".
fn list_all() -> projects::ListProjectsParams {
    use rusqlite::types::Value;
    let text = |s: &str| Value::Text(s.into());
    projects::ListProjectsParams {
        id: text(""),
        statuses: text("[]"),
        text: text(""),
        favorites_only: Value::Integer(0),
        volume_id: text(""),
        tags: text("[]"),
        languages: text("[]"),
        technologies: text("[]"),
        github: Value::Integer(-1),
        github_or_manual: Value::Integer(0),
        git_states: text("[]"),
        page_offset: 0,
        page_limit: 100,
    }
}

#[test]
fn a_go_session_saved_without_its_screen_reads() {
    let (_dir, db) = copy_of_fixture();
    // The Go version writes NULL when `terminal.restoreContent` is off or no
    // screen was saved yet.
    db.write(|tx| {
        tx.execute("UPDATE terminal_sessions SET content = NULL", [])
            .db()?;
        Ok(())
    })
    .unwrap();
    db.read(|c| {
        let sessions = terminal::list_terminal_sessions(c).db()?;
        assert!(!sessions.is_empty() && sessions.iter().all(|s| s.content.is_empty()));
        Ok(())
    })
    .unwrap();
}
