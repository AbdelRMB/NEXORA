//! Tests of the Git service on a real repository, when git is installed.

use std::time::{Duration, UNIX_EPOCH};

use nexora_core::events;
use nexora_platform::paths::AppPaths;
use nexora_process::{Cmd, Runner};

use super::*;
use crate::startup::Services;

#[test]
fn small_helpers() {
    assert!(is_image("img/Logo.PNG"));
    assert!(!is_image("logo.svg"));
    assert!(!is_image("Makefile"));
    assert_eq!(subject_of("  feat: x\n\nbody"), "feat: x");
    assert_eq!(subject_of(&"é".repeat(150)).len(), 200);
    assert_eq!(
        backup_folder(UNIX_EPOCH + Duration::from_millis(1_781_690_400_042)),
        format!("{}-042", utc_stamp(UNIX_EPOCH + Duration::from_hours(494_914)))
    );
    assert_eq!(check_ids(&[]).unwrap_err().code(), ErrorCode::InvalidArgument);
    assert!(check_ids(&["not-an-id".to_string()]).is_err());
    assert!(check_ids(&[Id::new().to_string()]).is_ok());
    let e = copy(&AppError::new(ErrorCode::GitAuthRequired).param("output", "denied"));
    assert_eq!(e.code(), ErrorCode::GitAuthRequired);
    assert_eq!(e.params().get("output").map(String::as_str), Some("denied"));
}

struct Fixture {
    services: Services,
    repo: tempfile::TempDir,
    _data: tempfile::TempDir,
}

/// Runs git in the test repository, with its own identity.
fn git(dir: &std::path::Path, args: &[&str]) {
    let cmd = Cmd::new("git")
        .args(args.iter().copied())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("LC_ALL", "C")
        .dir(dir.display().to_string());
    Runner::new().run(cmd).unwrap();
}

/// The services on a fresh database, with one repository; `None` when git
/// is not installed.
fn open() -> Option<(Fixture, String)> {
    if Runner::new().look_path("git").is_err() {
        return None;
    }
    let data = tempfile::tempdir().unwrap();
    let root = data.path().to_string_lossy().into_owned();
    let paths = AppPaths::resolve(|key| (key == "NEXORA_DATA_DIR").then(|| root.clone())).unwrap();
    let services = crate::startup::start(paths).unwrap();
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    // Local settings win over the global ones of the computer.
    git(repo.path(), &["config", "commit.gpgsign", "false"]);
    git(repo.path(), &["config", "core.hooksPath", "no-hooks"]);
    git(repo.path(), &["config", "core.autocrlf", "false"]);
    let id = services
        .discovery
        .service()
        .add_project(&repo.path().display().to_string())
        .unwrap();
    Some((
        Fixture {
            services,
            repo,
            _data: data,
        },
        id,
    ))
}

#[test]
fn a_change_is_staged_committed_and_announced() {
    let Some((f, id)) = open() else {
        return;
    };
    let service = &f.services.git;
    let events = f
        .services
        .bus
        .subscribe(events::names(&[COMMIT_CREATED, OPERATION_COMPLETED]), 16);
    let identity = Identity {
        name: "Test".into(),
        email: "test@example.com".into(),
    };
    service.set_identity(&id, &identity, false).unwrap();
    std::fs::write(f.repo.path().join("a.txt"), "one\n").unwrap();
    let details = service.details(&id).unwrap();
    assert!(details.status.head.unborn);
    assert_eq!(details.status.entries.len(), 1);
    assert!(details.protected, "main is protected by default");
    assert_eq!(details.identity, identity);
    assert!(details.last_commit.is_none());

    service.stage(&id, &["a.txt".to_string()]).unwrap();
    let hash = service.commit(&id, "feat: first\n\nbody", false).unwrap();
    assert!(nexora_git::is_hash(&hash));
    let mut created = None;
    while let Ok(e) = events.recv_timeout(Duration::from_secs(1)) {
        if let Some(c) = e.payload::<CommitCreated>() {
            created = Some(c.clone());
            break;
        }
    }
    assert_eq!(
        created,
        Some(CommitCreated {
            project_id: id.clone(),
            hash: hash.clone(),
            subject: "feat: first".into(),
        })
    );
    let activity = f.services.projects.repository().list_activity(&id, 10).unwrap();
    assert!(activity.iter().any(|a| a.kind == "commit"
        && a.params.get("subject").map(String::as_str) == Some("feat: first")));
    let detail = service.commit_detail(&id, &hash).unwrap();
    assert_eq!(detail.files.len(), 1);
    assert_eq!(service.log(&id, &LogOptions::default()).unwrap().len(), 1);
    assert!(service.status(&id).unwrap().is_clean());
}

#[test]
fn a_discard_keeps_a_copy_and_failures_are_announced() {
    let Some((f, id)) = open() else {
        return;
    };
    let service = &f.services.git;
    let identity = Identity {
        name: "Test".into(),
        email: "test@example.com".into(),
    };
    service.set_identity(&id, &identity, false).unwrap();
    std::fs::write(f.repo.path().join("a.txt"), "one\n").unwrap();
    service.stage_all(&id).unwrap();
    service.commit(&id, "first", false).unwrap();
    std::fs::write(f.repo.path().join("a.txt"), "changed\n").unwrap();

    service.discard(&id, &["a.txt".to_string()], &[], false).unwrap();
    assert_eq!(
        std::fs::read_to_string(f.repo.path().join("a.txt")).unwrap(),
        "one\n"
    );
    let kept = f.services.paths.data.join("discarded");
    let folder = std::fs::read_dir(&kept).unwrap().next().unwrap().unwrap().path();
    assert_eq!(
        std::fs::read_to_string(folder.join("a.txt")).unwrap(),
        "changed\n"
    );

    let events = f.services.bus.subscribe(events::names(&[OPERATION_COMPLETED]), 4);
    let err = service.switch(&id, "nowhere", false, false).unwrap_err();
    assert!(err.code().as_str().starts_with("GIT_"), "{err:?}");
    let done = events.recv_timeout(Duration::from_secs(1)).unwrap();
    let done = done.payload::<OperationCompleted>().unwrap();
    assert_eq!(done.operation, "switch");
    assert_eq!(done.error, Some(err.code()));

    service.create_branch(&id, "feature", "", false).unwrap();
    std::fs::write(f.repo.path().join("a.txt"), "left\n").unwrap();
    service.switch(&id, "feature", false, true).unwrap();
    let stashes = service.stashes(&id).unwrap();
    assert_eq!(stashes.len(), 1);
    assert!(
        stashes[0]
            .message
            .ends_with(&format!("{LEFT_CHANGES_PREFIX}main"))
    );
    assert_eq!(service.status(&id).unwrap().head.branch, "feature");
}

#[test]
fn requests_are_checked() {
    let Some((f, id)) = open() else {
        return;
    };
    let service = &f.services.git;
    assert!(service.request_statuses(&[]).is_ok());
    assert!(service.request_statuses(std::slice::from_ref(&id)).is_ok());
    assert!(service.request_statuses(&["x".to_string()]).is_err());
    assert_eq!(
        service.fetch_many(&[]).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        service.images(&id, "notes.txt", false).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        service.details("bad").unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    assert!(service.info().version.is_some());
    let job = service.refresh().unwrap();
    assert_eq!(service.refresh().unwrap(), job);
}

#[test]
fn discarding_everything_covers_staged_changes() {
    let Some((f, id)) = open() else {
        return;
    };
    let service = &f.services.git;
    let identity = Identity {
        name: "Test".into(),
        email: "test@example.com".into(),
    };
    service.set_identity(&id, &identity, false).unwrap();
    let path = |name: &str| f.repo.path().join(name);
    for name in ["a.txt", "b.txt", "c.txt"] {
        std::fs::write(path(name), "one\n").unwrap();
    }
    service.stage_all(&id).unwrap();
    service.commit(&id, "first", false).unwrap();
    std::fs::write(path("a.txt"), "staged\n").unwrap();
    std::fs::remove_file(path("b.txt")).unwrap();
    service.stage_all(&id).unwrap();
    std::fs::write(path("c.txt"), "not staged\n").unwrap();

    service.discard_all(&id).unwrap();
    assert!(service.status(&id).unwrap().is_clean());
    let kept = f.services.paths.data.join("discarded");
    let folder = std::fs::read_dir(&kept).unwrap().next().unwrap().unwrap().path();
    assert_eq!(std::fs::read_to_string(folder.join("a.txt")).unwrap(), "staged\n");
}

#[test]
fn a_project_without_git_becomes_a_repository() {
    if Runner::new().look_path("git").is_err() {
        return;
    }
    let data = tempfile::tempdir().unwrap();
    let root = data.path().to_string_lossy().into_owned();
    let paths = AppPaths::resolve(|key| (key == "NEXORA_DATA_DIR").then(|| root.clone())).unwrap();
    let services = crate::startup::start(paths).unwrap();
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
    let id = services
        .discovery
        .service()
        .add_project(&folder.path().display().to_string())
        .unwrap();
    let git = &services.git;
    let before = git.details(&id).unwrap_err().code();
    assert!(
        matches!(before, ErrorCode::GitNotARepo | ErrorCode::NotFound),
        "{before:?}"
    );
    let proposal = git.init_proposal(&id).unwrap();
    assert!(
        proposal.technologies.contains(&"rust".to_string()),
        "{proposal:?}"
    );
    assert!(!proposal.has_gitignore);
    assert!(proposal.gitignore.contains("/target/"));

    git.init_repository(&id, "main", &proposal.gitignore).unwrap();
    let written = std::fs::read_to_string(folder.path().join(".gitignore")).unwrap();
    assert!(written.contains("/target/"));
    let details = git.details(&id).unwrap();
    assert_eq!(
        (details.status.head.branch.as_str(), details.status.head.unborn),
        ("main", true)
    );
    assert_eq!(
        git.init_repository(&id, "main", "").unwrap_err().code(),
        ErrorCode::Conflict
    );
}

#[test]
fn conflicts_are_detected_once_and_resolved() {
    use nexora_git::{CONFLICT_DETECTED, ConflictContent, ConflictDetected, Side};
    let Some((f, id)) = open() else {
        return;
    };
    let dir = f.repo.path();
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    let commit = |text: &str| {
        for file in ["a.txt", "b.txt"] {
            std::fs::write(dir.join(file), text).unwrap();
        }
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-q", "-m", "x"]);
    };
    commit("1\n");
    git(dir, &["checkout", "-q", "-b", "topic"]);
    commit("theirs\n");
    git(dir, &["checkout", "-q", "main"]);
    commit("ours\n");
    let service = &f.services.git;
    let events = f.services.bus.subscribe(events::names(&[CONFLICT_DETECTED]), 16);
    assert!(service.merge(&id, "topic", nexora_git::MergeMode::Merge).is_err());
    let event = events.recv_timeout(Duration::from_secs(5)).unwrap();
    let detected = event.payload::<ConflictDetected>().unwrap();
    assert_eq!((&detected.project_id, detected.files), (&id, 2));

    let ConflictContent::Text { text, .. } = service.conflict(&id, "a.txt").unwrap().content else {
        panic!("a text")
    };
    service.save_resolution(&id, "a.txt", &text, "both\n").unwrap();
    service.resolve_conflict(&id, "b.txt", Side::Theirs).unwrap();
    assert_eq!(service.status(&id).unwrap().counts().conflicts, 0);
    assert!(events.try_recv().is_none(), "announced once");
}

/// A repository watched by NEXORA, with a linked worktree, moves to the
/// folder of the settings; `target` receives it.
fn move_to(target: &std::path::Path) {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("data").display().to_string();
    let getenv = |key: &str| (key == "NEXORA_DATA_DIR").then(|| root.clone());
    let services = crate::startup::start(AppPaths::resolve(getenv).unwrap()).unwrap();
    let old = data.path().join("code").join("app");
    std::fs::create_dir_all(&old).unwrap();
    git(&old, &["init", "-q", "-b", "main"]);
    git(&old, &["config", "user.name", "Test"]);
    git(&old, &["config", "user.email", "test@example.com"]);
    std::fs::write(old.join("a.txt"), "a").unwrap();
    git(&old, &["add", "."]);
    git(&old, &["commit", "-q", "-m", "first"]);
    // Older than its copy, by more than any clock counts.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    git(&old, &["worktree", "add", "-q", "../tree", "-b", "other"]);
    let id = services
        .discovery
        .service()
        .add_project(&old.display().to_string())
        .unwrap();
    let folder = target.join("Nexora").join("Github");
    services
        .settings
        .set(&[(
            nexora_settings::definitions::GITHUB_FOLDER,
            serde_json::json!(folder.display().to_string()),
        )])
        .unwrap();
    // The watch holds folders of the repository open.
    services
        .projects
        .set_favorites(std::slice::from_ref(&id), true)
        .unwrap();
    services.discovery.start_background(&services.scheduler, true);
    services.discovery.sync_watch();
    assert!(services.discovery.watched() > 0, "the repository is watched");

    let progress = crate::discovery::MoveProgress::default();
    let report = services
        .projects
        .move_to_folder(std::slice::from_ref(&id), &progress)
        .unwrap();
    assert!(report.error.is_none(), "{:?}", report.error);
    assert_eq!(report.moved, 1);
    let new = folder.join("app");
    assert!(new.join(".git").join("HEAD").is_file());
    // Its index still matches the files: `diff-files` compares their times
    // and does not read them.
    git(&new, &["diff-files", "--quiet"]);
    assert_eq!(
        services.projects.repository().get(&id).unwrap().path,
        new.display().to_string()
    );
    assert_eq!(services.git.status(&id).unwrap().head.branch, "main");
    // The worktree still knows its repository.
    git(&data.path().join("code").join("tree"), &["status", "--porcelain"]);
    git(&new, &["fsck", "--strict"]);
    services.discovery.sync_watch();
    assert!(services.discovery.watched() > 0, "watched again in its new place");
    let step = progress.step();
    assert_eq!((step.name.as_str(), step.index, step.count), ("app", 1, 1));
    assert_eq!(step.done, step.total);
    if report.left == 0 {
        assert!(!old.exists());
    }
}

#[test]
fn a_watched_repository_moves_to_the_repositories_folder() {
    if Runner::new().look_path("git").is_err() {
        return;
    }
    let target = tempfile::tempdir().unwrap();
    move_to(target.path());
}

/// Needs a folder on another drive: `NEXORA_TEST_OTHER_DRIVE`. It sends
/// the original to the Recycle Bin.
#[test]
#[ignore = "needs a second drive"]
fn a_repository_moves_to_another_drive() {
    let drive = std::env::var("NEXORA_TEST_OTHER_DRIVE").unwrap();
    let target = tempfile::tempdir_in(drive).unwrap();
    move_to(target.path());
}
