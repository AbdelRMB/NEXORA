use super::*;
use crate::migrate::{MIGRATIONS, migrate, parse};
use crate::queries::{app_meta, settings};
use std::path::Path;
use std::time::SystemTime;

pub(crate) fn now() -> SystemTime {
    nexora_core::clock::parse_utc_stamp("20260301-120000").unwrap()
}

/// A migrated database in a folder whose name needs escaping.
pub(crate) fn migrated() -> (tempfile::TempDir, Db) {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("dir with space#1");
    std::fs::create_dir_all(&folder).unwrap();
    let db = Db::open(&folder.join("nexora.db")).unwrap();
    migrate(&db, &dir.path().join("backups"), now()).unwrap();
    (dir, db)
}

fn latest() -> i64 {
    migrate::migrations().unwrap().last().unwrap().version
}

#[test]
fn pragmas_are_applied_and_readers_cannot_write() {
    let (_dir, db) = migrated();
    db.with_writer(|c| {
        let mode: String = c.query_row("PRAGMA journal_mode", [], |r| r.get(0)).db()?;
        assert_eq!(mode, "wal");
        Ok(())
    })
    .unwrap();
    db.read(|c| {
        let fk: i64 = c.query_row("PRAGMA foreign_keys", [], |r| r.get(0)).db()?;
        let sync: i64 = c.query_row("PRAGMA synchronous", [], |r| r.get(0)).db()?;
        assert_eq!((fk, sync), (1, 1), "foreign keys on, synchronous NORMAL");
        assert!(
            c.execute("DELETE FROM app_meta", []).is_err(),
            "a read connection wrote"
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_fresh_database_is_migrated_once() {
    let (dir, db) = migrated();
    let again = migrate(&db, &dir.path().join("backups"), now()).unwrap();
    assert_eq!((again.from, again.to, again.backup), (latest(), latest(), None));
    // The version table holds version 0 then every migration.
    let versions: Vec<i64> = db
        .read(|c| {
            let mut stmt = c
                .prepare(&format!(
                    "SELECT version_id FROM {} ORDER BY id",
                    migrate::VERSION_TABLE
                ))
                .db()?;
            stmt.query_map([], |r| r.get(0)).and_then(Iterator::collect).db()
        })
        .unwrap();
    assert_eq!(versions, (0..=latest()).collect::<Vec<_>>());
    assert_eq!(
        db.read(|c| app_meta::get_meta(c, "missing").db())
            .unwrap_err()
            .code(),
        ErrorCode::NotFound
    );
    for value in ["first", "second"] {
        db.write(|tx| {
            app_meta::set_meta(
                tx,
                &app_meta::SetMetaParams {
                    key: "k".into(),
                    value: value.into(),
                },
            )
            .db()
        })
        .unwrap();
    }
    assert_eq!(db.read(|c| app_meta::get_meta(c, "k").db()).unwrap(), "second");
}

#[test]
fn every_previous_version_upgrades_with_a_backup() {
    for from in 1..latest() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("nexora.db")).unwrap();
        // Bring the database to `from`.
        db.with_writer(|c| {
            migrate::current_version(c)?;
            for m in migrate::migrations()?.iter().filter(|m| m.version <= from) {
                c.execute_batch(&m.up).db()?;
                c.execute(
                    &format!(
                        "INSERT INTO {} (version_id, is_applied) VALUES (?, 1)",
                        migrate::VERSION_TABLE
                    ),
                    [m.version],
                )
                .db()?;
            }
            Ok(())
        })
        .unwrap();
        let result = migrate(&db, &dir.path().join("backups"), now()).unwrap();
        assert_eq!((result.from, result.to), (from, latest()));
        let backup = result.backup.unwrap();
        assert_eq!(
            backup.file_name().unwrap().to_string_lossy(),
            format!("nexora-v{from}-20260301-120000.db")
        );
        assert!(backup.is_file());
    }
}

#[test]
fn a_newer_database_is_never_modified() {
    let (dir, db) = migrated();
    db.with_writer(|c| {
        c.execute(
            &format!(
                "INSERT INTO {} (version_id, is_applied) VALUES (999, 1)",
                migrate::VERSION_TABLE
            ),
            [],
        )
        .db()
    })
    .unwrap();
    let before = std::fs::read_dir(dir.path().join("backups")).map_or(0, Iterator::count);
    let e = migrate(&db, &dir.path().join("backups"), now()).unwrap_err();
    assert_eq!(e.code(), ErrorCode::DbNewerThanApp);
    assert_eq!(e.params()["version"], "999");
    assert_eq!(e.params()["supported"], latest().to_string());
    assert_eq!(
        std::fs::read_dir(dir.path().join("backups")).map_or(0, Iterator::count),
        before
    );
}

#[test]
fn writes_roll_back_on_error_and_panic() {
    let (_dir, db) = migrated();
    let upsert = |tx: &Transaction<'_>, key: &str| {
        settings::upsert_setting(
            tx,
            &settings::UpsertSettingParams {
                key: key.into(),
                value_json: "1".into(),
                updated_at: 1,
            },
        )
        .db()
    };
    let e = db
        .write(|tx| {
            upsert(tx, "a")?;
            Err::<(), _>(AppError::new(ErrorCode::GitLocked))
        })
        .unwrap_err();
    assert_eq!(e.code(), ErrorCode::GitLocked);
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = db.write(|tx| {
            upsert(tx, "b")?;
            panic!("boom");
            #[allow(unreachable_code)]
            Ok(())
        });
    }));
    assert!(panicked.is_err());
    assert_eq!(db.read(|c| settings::list_settings(c).db()).unwrap(), Vec::new());
    // The writer still works after the panic.
    db.write(|tx| upsert(tx, "c")).unwrap();
    // Foreign keys are enforced.
    let e = db
        .write(|tx| {
            tx.execute(
                "INSERT INTO project_tags (project_id, tag_id) VALUES ('x', 'y')",
                [],
            )
            .db()
        })
        .unwrap_err();
    assert_eq!(e.code(), ErrorCode::Conflict);
}

#[test]
fn readers_are_pooled_and_given_back() {
    let (_dir, db) = migrated();
    let db = std::sync::Arc::new(db);
    let threads: Vec<_> = (0..16)
        .map(|_| {
            let db = db.clone();
            std::thread::spawn(move || {
                db.read(|c| {
                    c.query_row("SELECT COUNT(*) FROM projects", [], |r| r.get::<_, i64>(0))
                        .db()
                })
            })
        })
        .collect();
    for t in threads {
        assert_eq!(t.join().unwrap().unwrap(), 0);
    }
    let readers = db.lock_readers();
    assert!(readers.open <= readers.max && readers.idle.len() == readers.open);
}

#[test]
fn errors_are_converted() {
    let dir = tempfile::tempdir().unwrap();
    let garbage = dir.path().join("garbage.db");
    std::fs::write(&garbage, vec![7u8; 8192]).unwrap();
    assert_eq!(Db::open(&garbage).unwrap_err().code(), ErrorCode::DbCorrupted);
    let missing = dir.path().join("no").join("such").join("x.db");
    assert_eq!(Db::open(&missing).unwrap_err().code(), ErrorCode::DbUnavailable);
}

#[test]
fn every_query_prepares_on_a_migrated_database() {
    let (_dir, db) = migrated();
    let all = queries::all();
    assert_eq!(all.len(), 266);
    db.with_writer(|c| {
        for (name, sql) in &all {
            if let Err(e) = c.prepare(sql) {
                panic!("{name}: {e}");
            }
        }
        Ok(())
    })
    .unwrap();
}

#[test]
fn migration_files_are_parsed() {
    let m = parse(
        "00042_x.sql",
        "-- +migrate Up\nCREATE TABLE a (x);\n-- +migrate StatementBegin\nCREATE TRIGGER t AFTER INSERT ON a BEGIN SELECT 1; END;\n-- +migrate StatementEnd\n-- +migrate Down\nDROP TABLE a;\n",
    )
    .unwrap();
    assert_eq!(m.version, 42);
    assert!(m.up.contains("CREATE TRIGGER") && !m.up.contains("DROP"));
    assert!(!m.no_transaction);
    assert!(
        parse(
            "00001_x.sql",
            "-- +migrate NO TRANSACTION\n-- +migrate Up\nSELECT 1;\n"
        )
        .unwrap()
        .no_transaction
    );
    for (file, text) in [
        ("x.sql", "-- +migrate Up\n"),
        ("00001x.sql", "-- +migrate Up\n"),
        ("00001_x.sql", "SELECT 1;"),
        ("00001_x.sql", "-- +migrate Sideways\n"),
    ] {
        assert_eq!(
            parse(file, text).unwrap_err().code(),
            ErrorCode::DbMigrationFailed,
            "{file}"
        );
    }
}

/// Every file of `migrations/` is embedded.
#[test]
fn every_migration_file_is_embedded() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    let entries = std::fs::read_dir(dir).unwrap();
    let mut files: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    assert_eq!(
        files,
        MIGRATIONS
            .iter()
            .map(|(f, _)| (*f).to_string())
            .collect::<Vec<_>>()
    );
}

#[test]
fn fts5_and_json_are_available() {
    let (_dir, db) = migrated();
    db.with_writer(|c| {
        c.execute_batch(
            "CREATE VIRTUAL TABLE temp.f USING fts5(body); INSERT INTO temp.f VALUES ('hello world');",
        )
        .db()?;
        let n: i64 = c
            .query_row("SELECT COUNT(*) FROM temp.f WHERE f MATCH 'hello'", [], |r| {
                r.get(0)
            })
            .db()?;
        let j: i64 = c
            .query_row("SELECT json_array_length('[1,2,3]')", [], |r| r.get(0))
            .db()?;
        assert_eq!((n, j), (1, 3));
        Ok(())
    })
    .unwrap();
}

#[test]
fn the_ci_of_a_branch_is_replaced_and_forgotten() {
    use crate::queries::github as q;
    let (_dir, db) = migrated();
    let ci = |state: &str| q::GithubCi {
        repo_key: "github.com/octo/demo".into(),
        branch: "main".into(),
        state: state.into(),
    };
    db.write(|tx| {
        q::set_github_ci(tx, &ci("running"), 1).db()?;
        q::set_github_ci(tx, &ci("success"), 2).db()
    })
    .unwrap();
    assert_eq!(db.read(|c| q::list_github_ci(c).db()).unwrap(), [ci("success")]);
    assert!(db.write(|tx| q::set_github_ci(tx, &ci("weird"), 3).db()).is_err());
    db.write(|tx| q::delete_github_ci(tx, "github.com/octo/demo", "main").db())
        .unwrap();
    assert_eq!(db.read(|c| q::list_github_ci(c).db()).unwrap(), []);
}

/// Set to the folder of the database in the program killed below.
const VICTIM: &str = "NEXORA_TEST_VICTIM";

/// Not a test: run by `a_program_killed_while_writing_loses_nothing`.
#[test]
#[ignore = "started, then killed, by another test"]
fn victim() {
    let Ok(dir) = std::env::var(VICTIM) else { return };
    let db = Db::open(&std::path::Path::new(&dir).join("nexora.db")).unwrap();
    for n in 0..u64::MAX {
        db.write(|tx| {
            for key in ["left", "right"] {
                let row = app_meta::SetMetaParams {
                    key: key.into(),
                    value: n.to_string(),
                };
                app_meta::set_meta(tx, &row).db()?;
            }
            Ok(())
        })
        .unwrap();
    }
}

#[test]
fn a_program_killed_while_writing_loses_nothing() {
    let (dir, db) = migrated();
    drop(db);
    let mut last = 0;
    for _ in 0..4 {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::victim", "--ignored"])
            .env(VICTIM, dir.path().join("dir with space#1"))
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(700));
        child.kill().unwrap();
        child.wait().unwrap();
        let db = Db::open(&dir.path().join("dir with space#1").join("nexora.db")).unwrap();
        backups::integrity_check(&db).unwrap();
        let read = |key: &str| {
            db.read(|c| app_meta::get_meta(c, key).db())
                .unwrap()
                .parse::<u64>()
                .unwrap()
        };
        assert_eq!(read("left"), read("right"), "half a transaction");
        last = last.max(read("left"));
    }
    assert!(last > 0);
}

#[test]
fn a_database_locked_by_another_program_is_said_busy() {
    let (dir, db) = migrated();
    let file = dir.path().join("dir with space#1").join("nexora.db");
    let other = Connection::open(file).unwrap();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    let write = || {
        let row = app_meta::SetMetaParams {
            key: "k".into(),
            value: "v".into(),
        };
        db.write(|tx| app_meta::set_meta(tx, &row).db())
    };
    let refused = write().unwrap_err();
    assert_eq!(refused.code(), ErrorCode::DbBusy);
    assert!(refused.code().is_retryable());
    // Reading goes on, and writing starts again with the lock released.
    db.read(|c| c.query_row("SELECT 1", [], |r| r.get::<_, i64>(0)).db())
        .unwrap();
    other.execute_batch("ROLLBACK").unwrap();
    write().unwrap();
}
