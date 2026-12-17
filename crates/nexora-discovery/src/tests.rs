//! Tests of the discovery service on a migrated database and real folders.

use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use nexora_core::{AppError, Bus, ErrorCode, SystemClock};
use nexora_db::Db;
use nexora_db::queries::discovery as q;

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
