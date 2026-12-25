//! Security campaigns over the services as the application starts them:
//! paths that try to leave a project, secrets that try to reach a file, and
//! the disk scan, which only reads.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nexora_core::AppError;
use nexora_platform::paths::AppPaths;
use nexora_process::{Cmd, Runner};

use crate::startup::Services;

struct Fixture {
    services: Services,
    project: String,
    /// Holds `data`, `code/app` (the project) and `outside`.
    root: tempfile::TempDir,
}

impl Fixture {
    fn app(&self) -> PathBuf {
        self.root.path().join("code").join("app")
    }
}

fn open() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let app = root.path().join("code").join("app");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(app.join("src").join("main.rs"), "fn main() {}\n").unwrap();
    std::fs::create_dir_all(root.path().join("outside")).unwrap();
    std::fs::write(root.path().join("outside").join("private.txt"), "private\n").unwrap();
    if Runner::new().look_path("git").is_ok() {
        let cmd = Cmd::new("git")
            .args(["init", "-q", "-b", "main"])
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .dir(app.display().to_string());
        Runner::new().run(cmd).unwrap();
    }
    let data = root.path().join("data").display().to_string();
    let paths = AppPaths::resolve(|key| (key == "NEXORA_DATA_DIR").then(|| data.clone())).unwrap();
    let services = crate::startup::start(paths).unwrap();
    let project = services
        .discovery
        .service()
        .add_project(&app.display().to_string())
        .unwrap();
    Fixture {
        services,
        project,
        root,
    }
}

/// Every file of a folder, with its content and its date.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, (Vec<u8>, std::time::SystemTime)> {
    let mut files = BTreeMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            let content = if meta.is_dir() {
                folders.push(path.clone());
                Vec::new()
            } else {
                std::fs::read(&path).unwrap_or_default()
            };
            files.insert(path, (content, meta.modified().unwrap()));
        }
    }
    files
}

/// Paths that try to leave the folder of the project.
fn hostile(root: &Path) -> Vec<String> {
    let outside = root.join("outside").join("private.txt").display().to_string();
    let mut paths: Vec<String> = [
        "../../outside/private.txt",
        r"..\..\outside\private.txt",
        "src/../../../outside/private.txt",
        "link/private.txt",
        "src/main.rs\0.txt",
    ]
    .map(String::from)
    .to_vec();
    if cfg!(windows) {
        paths.extend(
            [
                r"\\localhost\c$\Windows\win.ini",
                r"\\.\PhysicalDrive0",
                r"\\?\C:\Windows\win.ini",
                "C:win.ini",
                "src/main.rs:hidden",
                "src/NUL",
                "COM1.txt",
            ]
            .map(String::from),
        );
    }
    paths.push(outside);
    paths
}

#[test]
fn no_path_leaves_the_project() {
    let f = open();
    #[cfg(windows)]
    nexora_platform::junction::create(&f.root.path().join("outside"), &f.app().join("link")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(f.root.path().join("outside"), f.app().join("link")).unwrap();
    let outside = snapshot(&f.root.path().join("outside"));
    let (files, git, id) = (&f.services.files, &f.services.git, f.project.as_str());
    let utf8 = nexora_files::Encoding::Utf8;
    for path in hostile(f.root.path()) {
        let p = path.as_str();
        let one = [path.clone()];
        let tried: Vec<(&str, Result<(), AppError>)> = vec![
            ("folder", files.folder(id, p).map(drop)),
            ("open", files.open(id, p).map(drop)),
            ("save", files.save(id, p, "changed", utf8, None).map(drop)),
            ("full_path", files.full_path(id, p).map(drop)),
            ("open_in_editor", files.open_in_editor(id, p, 1)),
            ("reveal", files.reveal(id, p)),
            ("open_default", files.open_default(id, p, true)),
            ("create in", files.create(id, p, "new.txt", false).map(drop)),
            ("create", files.create(id, "", p, false).map(drop)),
            ("move from", files.move_into(id, p, "src").map(drop)),
            ("move to", files.move_into(id, "src/main.rs", p).map(drop)),
            ("copy from", files.copy_into(id, p, "src").map(drop)),
            ("copy to", files.copy_into(id, "src/main.rs", p).map(drop)),
            ("rename", files.rename(id, p, "new.txt").map(drop)),
            ("rename to", files.rename(id, "src/main.rs", p).map(drop)),
            ("duplicate", files.duplicate(id, p).map(drop)),
            ("trash", files.trash(id, p)),
            ("resolved", files.mark_resolved(id, p)),
            ("git path", git.file_path(id, p).map(drop)),
            ("git editor", git.open_in_editor(id, p)),
            ("git reveal", git.reveal_file(id, p)),
            ("stage", git.stage(id, &one)),
            ("unstage", git.unstage(id, &one)),
            ("discard", git.discard(id, &[], &one, true)),
            ("conflict", git.conflict(id, p).map(drop)),
            ("dotenv", f.services.environments.read_dotenv(id, p).map(drop)),
        ];
        for (name, result) in tried {
            // Git follows a junction as an ordinary folder, and only reads
            // what is behind.
            if matches!(name, "stage" | "unstage") && p.starts_with("link/") {
                continue;
            }
            assert!(result.is_err(), "{name} accepted {p:?}");
        }
        // A preview says what it cannot read rather than failing.
        if let Ok(preview) = files.preview(id, p) {
            assert!(
                !format!("{preview:?}").contains("private\\n"),
                "preview read {p:?}"
            );
        }
        assert!(files.committed(id, p).is_none(), "{p:?}");
    }
    assert_eq!(snapshot(&f.root.path().join("outside")), outside);
    assert!(f.app().join("src").join("main.rs").exists());
    // The same methods accept an ordinary path.
    files.open(id, "src/main.rs").unwrap();
    files.create(id, "", "ok.txt", false).unwrap();
}

/// What must never be found in a file: made here, so that no scanner takes
/// this source for a leak.
fn secrets() -> Vec<String> {
    vec![
        format!("ghp_{}", "S3cr3tT0ken".repeat(4).split_at(36).0),
        "correct-horse-battery".to_string(),
        "url-password-9f2".to_string(),
        format!("AIza{}", "k3y".repeat(12).split_at(35).0),
    ]
}

#[test]
fn no_secret_reaches_a_file_or_an_event() {
    let f = open();
    let secrets = secrets();
    let (token, variable, password, key) = (&secrets[0], &secrets[1], &secrets[2], &secrets[3]);
    let events = f.services.bus.subscribe(None, 4096);
    let (subscriber, _guard) =
        crate::logging::subscriber(&f.services.paths.logs, true, |_: &str| None).unwrap();
    let exports = f.root.path().join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    tracing::subscriber::with_default(subscriber, || {
        let s = &f.services;
        let id = f.project.as_str();
        // The vault keeps the variables of a profile and the keys.
        let profile = s.environments.add_profile(id, "local").unwrap();
        s.environments
            .set_var(&profile, "API_PASSWORD", variable, true)
            .unwrap();
        assert!(!format!("{:?}", s.environments.reveal(&profile, "API_PASSWORD")).contains(variable));
        s.assistant.set_key(key).unwrap();
        // An address with a password: refused or kept without it.
        let url = format!("https://someone:{password}@example.invalid/owner/app.git");
        let git = f.app().join(".git");
        if git.exists() {
            let config = std::fs::read_to_string(git.join("config")).unwrap();
            std::fs::write(
                git.join("config"),
                format!("{config}[remote \"origin\"]\n\turl = {url}\n"),
            )
            .unwrap();
            let _ = s.git.details(id);
            let _ = s.git.fetch(id, "");
        }
        let _ = s
            .github
            .clone_repository(&url, &f.root.path().join("code").display().to_string(), "clone");
        // Errors of libraries may quote anything.
        tracing::error!(header = %format!("Authorization: Bearer {token}"), "request failed: {token} {url}");
        // Everything that leaves the application.
        s.storage
            .write_diagnostic(&exports.join("diagnostic.txt"))
            .unwrap();
        std::fs::write(
            exports.join("settings.json"),
            nexora_settings::exchange::export(&s.settings),
        )
        .unwrap();
        nexora_db::backups::Backups::new(
            s.db.clone(),
            s.paths.backups.clone(),
            std::sync::Arc::new(nexora_core::SystemClock),
        )
        .create(nexora_db::backups::BackupKind::Manual)
        .unwrap();
    });
    let mut said = String::new();
    while let Ok(event) = events.recv_timeout(Duration::from_millis(200)) {
        let _ = writeln!(said, "{event:?}");
    }
    // The repository itself is the user's: only what NEXORA writes counts.
    let mut files = snapshot(&f.root.path().join("data"));
    files.extend(snapshot(&exports));
    assert!(files.len() > 5, "{:?}", files.keys());
    for secret in &secrets {
        assert!(!said.contains(secret.as_str()), "an event tells {secret}");
        for (file, (content, _)) in &files {
            let found = content.windows(secret.len()).any(|w| w == secret.as_bytes());
            assert!(!found, "{} holds {secret}", file.display());
        }
    }
}

#[test]
fn the_scan_only_reads() {
    let f = open();
    let code = f.root.path().join("code");
    for dir in ["web/node_modules/pkg", "api/.git", "docs/deep/deeper"] {
        std::fs::create_dir_all(code.join(dir)).unwrap();
    }
    std::fs::write(code.join("web/package.json"), "{\"name\":\"web\"}").unwrap();
    std::fs::write(code.join("api/.git/HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(code.join("api/.git/config"), "[core]\n\tbare = false\n").unwrap();
    let before = snapshot(&code);
    let discovery = &f.services.discovery;
    discovery.scan_folder(&code.display().to_string()).unwrap();
    let start = std::time::Instant::now();
    while discovery.is_running() && start.elapsed() < Duration::from_mins(1) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let runs = discovery.service().runs(1).unwrap();
    assert_eq!(runs[0].status, "completed");
    assert!(runs[0].repos_found >= 1, "{runs:?}");
    assert_eq!(snapshot(&code), before);
}
