//! Tests of the executor, the version and reference checks, the locks and
//! the queue.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use nexora_core::{AppError, CancelToken, ErrorCode};
use nexora_process::{Encoding, Output, Runner};
use proptest::prelude::*;

use crate::exec::{Command, OpKind, argv, classify, environment, timeout};
use crate::lock::RepoLocks;
use crate::{Git, MIN_VERSION, Version, parse_version, redact, validate_ref};

#[test]
fn reference_names_follow_check_ref_format() {
    let long = "a".repeat(1025);
    for name in [
        "main",
        "feat/login",
        "release-1.2",
        "v1.0.0",
        "user/é",
        "a.b",
        "HEAD",
    ] {
        assert!(validate_ref(name).is_ok(), "{name:?} refused");
    }
    for name in [
        "",
        "@",
        "-f",
        "--force",
        "/main",
        "main/",
        "a..b",
        "a//b",
        "a@{1}",
        "a b",
        "a~1",
        "a^",
        "a:b",
        "a?",
        "a*",
        "a[",
        r"a\b",
        "a.",
        ".hidden",
        "feat/.x",
        "x.lock",
        "feat/x.lock/y",
        "a\0b",
        "a\tb",
        "a\x7fb",
        &long,
    ] {
        let err = validate_ref(name).unwrap_err();
        assert_eq!(err.code(), ErrorCode::GitRefInvalid, "{name:?} accepted");
        assert_eq!(err.params()["ref"], name);
    }
}

proptest! {
    #[test]
    fn an_accepted_reference_is_never_an_option(name in "\\PC{0,40}|-.*|.* .*") {
        if validate_ref(&name).is_ok() {
            prop_assert!(!name.starts_with('-'));
            prop_assert!(!name.contains([' ', '\0', '\n']));
        }
    }

    #[test]
    fn redacted_text_never_keeps_the_password(
        scheme in "[a-z][a-z0-9+.-]{0,6}",
        user in "[A-Za-z0-9._~-]{1,12}",
        password in "[A-Za-z0-9._~-]{6,20}",
        before in "\\PC{0,20}",
        after in "[a-z./]{0,20}",
    ) {
        let text = format!("{before} {scheme}://{user}:{password}@host.example/{after}");
        let out = redact(&text);
        prop_assert!(!out.contains(&format!(":{password}@")), "{out}");
        prop_assert!(out.contains(&format!("{scheme}://***@host.example/")), "{out}");
    }
}

#[test]
fn versions_are_read_like_the_go_version() {
    let v = |major, minor, patch| Version { major, minor, patch };
    assert_eq!(parse_version("git version 2.52.0.windows.1\n"), Some(v(2, 52, 0)));
    assert_eq!(
        parse_version("git version 2.39.5 (Apple Git-154)"),
        Some(v(2, 39, 5))
    );
    assert_eq!(parse_version("git version 2.30"), Some(v(2, 30, 0)));
    assert_eq!(parse_version("git version 2.45.rc1"), Some(v(2, 45, 0)));
    assert_eq!(parse_version("git version x.1"), None);
    assert_eq!(parse_version("git version 2"), None);
    assert_eq!(parse_version("hello"), None);
    assert!(!v(2, 29, 9).at_least(MIN_VERSION));
    assert!(v(2, 30, 0).at_least(MIN_VERSION));
    assert!(v(3, 0, 0).at_least(MIN_VERSION));
    assert_eq!(MIN_VERSION.to_string(), "2.30.0");
}

#[test]
fn arguments_put_user_paths_after_the_separator() {
    let mut read = Command::new(OpKind::Read, None, &["status"]);
    read.paths = Some(vec!["-weird name".into()]);
    assert_eq!(
        argv(&read, Some(r"C:\repo")),
        [
            "--no-pager",
            "-c",
            "core.quotepath=false",
            "-c",
            "color.ui=false",
            "--no-optional-locks",
            "-c",
            "core.fsmonitor=",
            "-C",
            r"C:\repo",
            "status",
            "--",
            "-weird name"
        ]
    );
    let write = argv(&Command::new(OpKind::Write, None, &["add"]), None);
    assert!(
        !write
            .iter()
            .any(|a| a == "--no-optional-locks" || a == "-C" || a == "--")
    );
}

#[test]
fn no_command_may_ask_for_credentials() {
    let get = |kind, key| {
        environment(kind)
            .into_iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v)
    };
    for kind in [OpKind::Read, OpKind::Write, OpKind::Network] {
        assert_eq!(get(kind, "GIT_TERMINAL_PROMPT"), Some("0"));
        assert_eq!(get(kind, "GIT_ASKPASS"), Some(""));
        assert_eq!(get(kind, "SSH_ASKPASS"), Some(""));
        assert_eq!(get(kind, "SSH_ASKPASS_REQUIRE"), Some("never"));
        assert_eq!(get(kind, "LC_ALL"), Some("C"));
    }
    assert_eq!(get(OpKind::Read, "GIT_OPTIONAL_LOCKS"), Some("0"));
    assert_eq!(get(OpKind::Read, "GCM_INTERACTIVE"), Some("never"));
    assert_eq!(get(OpKind::Write, "GCM_INTERACTIVE"), Some("never"));
    assert_eq!(get(OpKind::Network, "GCM_INTERACTIVE"), Some("auto"));
    assert_eq!(get(OpKind::Network, "GIT_OPTIONAL_LOCKS"), None);
    assert!(timeout(OpKind::Network) > timeout(OpKind::Read));
}

fn printed(stdout: &str, stderr: &str) -> Output {
    Output {
        exit_code: 128,
        stdout: stdout.as_bytes().to_vec(),
        stderr: stderr.as_bytes().to_vec(),
        encoding: Encoding::Utf8,
        duration: Duration::ZERO,
    }
}

fn failed() -> AppError {
    AppError::new(ErrorCode::ProcessFailed).param("program", "git")
}

#[test]
fn git_messages_become_stable_codes() {
    for (stderr, want) in [
        (
            "fatal: not a git repository (or any of the parent directories): .git",
            ErrorCode::GitNotARepo,
        ),
        (
            "fatal: detected dubious ownership in repository at 'D:/x'",
            ErrorCode::GitDubiousOwnership,
        ),
        (
            "fatal: Unable to create 'C:/r/.git/index.lock': File exists.",
            ErrorCode::GitLocked,
        ),
        (
            "error: you need to resolve your current index first",
            ErrorCode::GitConflict,
        ),
        (
            "git@github.com: Permission denied (publickey).\nfatal: Could not read from remote repository.",
            ErrorCode::GitAuthRequired,
        ),
        (
            "fatal: could not read Username for 'https://github.com': terminal prompts disabled",
            ErrorCode::GitAuthRequired,
        ),
        (
            " ! [rejected]        main -> main (fetch first)",
            ErrorCode::GitNonFastForward,
        ),
        (
            "fatal: unable to access 'https://github.com/x/': Could not resolve host: github.com",
            ErrorCode::GitNetwork,
        ),
        (
            "remote: Repository not found.\nfatal: repository 'https://github.com/x/y.git/' not found",
            ErrorCode::GitRemoteNotFound,
        ),
        (
            "ERROR: Repository not found.\nfatal: Could not read from remote repository.",
            ErrorCode::GitRemoteNotFound,
        ),
        (
            "error: Your local changes to the following files would be overwritten by checkout:",
            ErrorCode::GitDirty,
        ),
        (
            "Author identity unknown\n\n*** Please tell me who you are.",
            ErrorCode::GitIdentityMissing,
        ),
        (
            "fatal: The current branch topic has no upstream branch.",
            ErrorCode::GitNoUpstream,
        ),
        (
            "fatal: Not possible to fast-forward, aborting.",
            ErrorCode::GitDiverged,
        ),
        ("fatal: something else", ErrorCode::GitFailed),
    ] {
        let err = classify(failed(), Some(&printed("", stderr)));
        assert_eq!(err.code(), want, "{stderr}");
        assert_eq!(err.params()["output"], stderr.trim());
    }
    let nothing = classify(
        failed(),
        Some(&printed(
            "On branch main\nnothing to commit, working tree clean",
            "",
        )),
    );
    assert_eq!(nothing.code(), ErrorCode::GitNothingToCommit);

    let secret = classify(
        failed(),
        Some(&printed(
            "",
            "fatal: unable to access 'https://me:s3cret-value@github.com/x/': 403",
        )),
    );
    let out = &secret.params()["output"];
    assert!(
        !out.contains("s3cret-value") && out.contains("https://***@github.com"),
        "{out}"
    );
    assert!(!secret.to_string().contains("s3cret-value"));

    let timeout = AppError::new(ErrorCode::ProcessTimeout);
    let kept = classify(timeout, Some(&printed("", "not a git repository")));
    assert_eq!(kept.code(), ErrorCode::ProcessTimeout);
}

#[test]
fn long_outputs_keep_their_end() {
    let long = format!("{}é{}", "x".repeat(5000), "fin");
    let err = classify(failed(), Some(&printed("", &long)));
    let out = &err.params()["output"];
    assert!(out.starts_with('…') && out.ends_with("fin"));
    assert!(out.len() <= 4000 + '…'.len_utf8());
}

#[test]
fn redaction_keeps_urls_without_credentials() {
    for (text, want) in [
        ("https://github.com/o/r", "https://github.com/o/r"),
        ("https://user@github.com/o/r", "https://***@github.com/o/r"),
        (
            "a https://u:p@h/x and ssh://git:pw@h2/y",
            "a https://***@h/x and ssh://***@h2/y",
        ),
        ("git@github.com:o/r.git", "git@github.com:o/r.git"),
        ("123://u:p@h", "123://u:p@h"),
        ("://u:p@h", "://u:p@h"),
        ("https://u:p h@x", "https://u:p h@x"),
        ("é https://é:ü@h", "é https://***@h"),
    ] {
        assert_eq!(redact(text), want, "{text}");
    }
}

#[test]
fn writes_of_a_repository_wait_for_each_other() {
    let locks = Arc::new(RepoLocks::default());
    let never = CancelToken::new();
    let running = Arc::new(AtomicUsize::new(0));
    let most = Arc::new(AtomicUsize::new(0));
    std::thread::scope(|s| {
        for i in 0..4 {
            let (locks, never, running, most) = (&locks, &never, running.clone(), most.clone());
            s.spawn(move || {
                // The same folder, written differently.
                let dir = if i % 2 == 0 { r"C:\Repo\X" } else { r"c:/repo/x" };
                let _guard = locks.lock(dir, never).unwrap();
                let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                most.fetch_max(now, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(20));
                running.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    let expected = if cfg!(windows) { 1 } else { 2 };
    assert_eq!(most.load(Ordering::SeqCst), expected);

    // Another repository is not blocked; a cancelled wait gives up.
    let guard = locks.lock(r"C:\a", &never).unwrap();
    drop(locks.lock(r"C:\b", &never).unwrap());
    let cancelled = CancelToken::new();
    cancelled.cancel();
    assert_eq!(
        locks.lock(r"C:\a", &cancelled).unwrap_err().code(),
        ErrorCode::Cancelled
    );
    drop(guard);
    drop(locks.lock(r"C:\a", &never).unwrap());
}

#[test]
fn a_missing_program_is_reported_as_git_not_installed() {
    let git = Git::new(Arc::new(Runner::new()));
    let missing = std::env::temp_dir().join("nexora-missing-git.exe");
    git.set_program(&missing.display().to_string());
    let err = git.detect(&CancelToken::new()).unwrap_err();
    assert_eq!(err.code(), ErrorCode::GitNotInstalled);
    assert_eq!(err.params()["minimum"], "2.30.0");
}
