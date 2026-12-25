//! Tests of the operations, with the installed git, and of the patch,
#![allow(
    clippy::many_single_char_names,
    clippy::too_many_lines,
    reason = "scenarios told step by step"
)]
//! branch, stash and remote parsers.

use std::path::Path;
use std::sync::{Arc, Mutex};

use nexora_core::{AppError, ErrorCode};
use proptest::prelude::*;

use crate::testgit::{Repo, never, real_git};
use crate::{
    DiffOptions, DiffSide, FileStatus, Git, Identity, LineAction, LineAt, LogOptions, Operation, Progress,
    PullStrategy, PushOptions, StashOptions, WarningReason, backup, likely_secret, parse_branches,
    parse_patch, parse_remotes, parse_stashes, without_secret_files,
};

macro_rules! git_or_skip {
    () => {
        match real_git() {
            Some(git) => git,
            None => return,
        }
    };
}

fn code<T: std::fmt::Debug>(r: Result<T, AppError>) -> ErrorCode {
    r.unwrap_err().code()
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_string()).collect()
}

#[test]
fn patches_are_parsed_like_the_go_version() {
    let patch = "diff --git a/dir/a b.txt b/dir/a b.txt\n\
        index 1..2 100644\n--- a/dir/a b.txt\n+++ b/dir/a b.txt\n\
        @@ -1,3 +1,3 @@ func main\n one\n-two\n+deux\n three\n\\ No newline at end of file\n\
        diff --git a/old.go b/new.go\nsimilarity index 90%\nrename from old.go\nrename to new.go\n\
        diff --git \"a/t\\303\\251st\\tx\" \"b/t\\303\\251st\\tx\"\nnew file mode 100755\n--- /dev/null\n\
        +++ \"b/t\\303\\251st\\tx\"\n@@ -0,0 +1 @@\n+--- not a header\n\
        diff --git a/img.png b/img.png\nindex 1..2 100644\nBinary files a/img.png and b/img.png differ\n\
        diff --git a/run.sh b/run.sh\nold mode 100644\nnew mode 100755\n";
    let files = parse_patch(patch);
    assert_eq!(files.len(), 5);
    let a = &files[0];
    assert_eq!((a.path.as_str(), a.additions, a.deletions), ("dir/a b.txt", 1, 1));
    let l = &a.hunks[0].lines;
    assert_eq!(l.len(), 4);
    assert_eq!(
        (l[0].old, l[0].new, l[1].old, l[2].new, l[3].old, l[3].new),
        (1, 1, 2, 2, 3, 3)
    );
    assert!(l[3].no_newline);
    let r = &files[1];
    assert_eq!(
        (r.status, r.old_path.as_str(), r.path.as_str(), r.similarity),
        (FileStatus::Renamed, "old.go", "new.go", 90)
    );
    let n = &files[2];
    assert_eq!(
        (n.status, n.path.as_str(), n.new_mode.as_str()),
        (FileStatus::Added, "tést\tx", "100755")
    );
    assert_eq!(n.hunks[0].lines[0].text, "--- not a header");
    assert!(files[3].binary && files[3].path == "img.png");
    let m = &files[4];
    assert_eq!(
        (m.old_mode.as_str(), m.new_mode.as_str(), m.path.as_str()),
        ("100644", "100755", "run.sh")
    );
}

proptest! {
    #[test]
    fn any_patch_is_parsed_safely(s in "(diff --git |@@ -|[-+ \\\\]|\"|\\\\[0-7]{1,3}|[a-z /]|\n){0,80}") {
        let _ = parse_patch(&s);
    }

    #[test]
    fn any_text_is_parsed_safely_as_branches_stashes_and_remotes(s in "\\PC{0,200}") {
        let _ = parse_branches(&s);
        let _ = parse_stashes(&s);
        let _ = parse_remotes(&s);
        let _ = parse_patch(&s);
    }
}

#[test]
fn branches_stashes_and_remotes_are_parsed() {
    let branches = parse_branches(
        "refs/heads/main\u{1f}a\u{1f}origin/main\u{1f}ahead 2, behind 1\u{1f}1700000000\u{1f}Ann\u{1f}*\u{1f}subject\n\
         refs/remotes/origin/HEAD\u{1f}a\u{1f}\u{1f}\u{1f}1\u{1f}\u{1f} \u{1f}s\n\
         refs/heads/old\u{1f}b\u{1f}origin/old\u{1f}gone\u{1f}1\u{1f}Ann\u{1f} \u{1f}s\n",
    );
    assert_eq!(branches.len(), 2);
    let ab = branches[0].ahead_behind.unwrap();
    assert_eq!((ab.ahead, ab.behind), (2, 1));
    assert!(branches[0].current && branches[1].upstream_gone && branches[1].ahead_behind.is_none());

    let remotes = parse_remotes(
        "origin\thttps://me:tok@github.com/a/b (fetch)\norigin\thttps://me:tok@github.com/a/b (push)\n\
         up\tgit@x:y (fetch)\nup\tgit@x:z (push)\n",
    );
    assert_eq!(remotes.len(), 2);
    assert_eq!(remotes[0].fetch_url, "https://***@github.com/a/b");
    assert_eq!(remotes[0].push_url, "");
    assert_eq!(remotes[1].push_url, "git@x:z");

    let stashes =
        parse_stashes("stash@{0}\u{1f}abc\u{1f}1700\u{1f}On main: wip\0\nstash@{x}\u{1f}a\u{1f}1\u{1f}m\0");
    assert_eq!(stashes.len(), 1);
    assert_eq!((stashes[0].index, stashes[0].date), (0, 1700));
}

#[test]
fn secret_file_names_are_recognised() {
    for p in [
        ".env",
        "conf/.env.local",
        "id_rsa",
        "a/b.PEM",
        "k.p12",
        "x/.npmrc",
    ] {
        assert!(likely_secret(p), "{p}");
    }
    for p in [".env.example", "main.rs", "env.txt", "keys.md", ".env.sample"] {
        assert!(!likely_secret(p), "{p}");
    }
}

#[test]
fn stage_commit_and_history() {
    let git = git_or_skip!();
    let r = Repo::new();
    let n = never();
    // An empty repository: no history, unstage without HEAD.
    assert_eq!(git.log(&r.dir, &LogOptions::default(), &n).unwrap().len(), 0);
    r.write("a.txt", "one\n")
        .write("b.txt", "b\n")
        .write("[ab].txt", "glob\n");
    git.stage(&r.dir, &strings(&["[ab].txt"]), &n).unwrap();
    // The pathspec is literal: only the file named "[ab].txt" is staged.
    let c = git.status(&r.dir, &n).unwrap().counts();
    assert_eq!((c.staged, c.untracked), (1, 2));
    git.unstage(&r.dir, &strings(&["[ab].txt"]), &n).unwrap();
    assert_eq!(git.status(&r.dir, &n).unwrap().counts().staged, 0);
    assert_eq!(code(git.stage(&r.dir, &[], &n)), ErrorCode::InvalidArgument);
    assert_eq!(
        code(git.stage(&r.dir, &strings(&["../x"]), &n)),
        ErrorCode::PathInvalid
    );
    git.stage_all(&r.dir, &n).unwrap();

    assert_eq!(
        code(git.commit(&r.dir, "  ", false, &n)),
        ErrorCode::InvalidArgument
    );
    let first = git
        .commit(&r.dir, "--first\n\nbody with $(whoami)", false, &n)
        .unwrap();
    assert_eq!(
        code(git.commit(&r.dir, "again", false, &n)),
        ErrorCode::GitNothingToCommit
    );

    r.write("a.txt", "one\ntwo\n");
    git.stage(&r.dir, &strings(&["a.txt"]), &n).unwrap();
    git.unstage(&r.dir, &strings(&["a.txt"]), &n).unwrap();
    let d = git
        .file_diff(
            &r.dir,
            &DiffOptions {
                path: "a.txt".into(),
                ..DiffOptions::default()
            },
            &n,
        )
        .unwrap();
    assert_eq!((d.file.additions, d.file.hunks.len()), (1, 1));
    assert_eq!(d.file.hunks[0].lines[1].text, "two");
    git.stage_all(&r.dir, &n).unwrap();
    let staged = git
        .file_diff(
            &r.dir,
            &DiffOptions {
                path: "a.txt".into(),
                side: DiffSide::Staged,
                ..DiffOptions::default()
            },
            &n,
        )
        .unwrap();
    assert_eq!(staged.file.additions, 1);
    let second = git.commit(&r.dir, "second", false, &n).unwrap();
    let amended = git.commit(&r.dir, "second, amended", true, &n).unwrap();
    assert_ne!(amended, second);

    r.write("new file.txt", "x\ny\n");
    let u = git
        .file_diff(
            &r.dir,
            &DiffOptions {
                path: "new file.txt".into(),
                side: DiffSide::Untracked,
                ..DiffOptions::default()
            },
            &n,
        )
        .unwrap();
    assert_eq!((u.file.status, u.file.additions), (FileStatus::Added, 2));
    let outside = DiffOptions {
        path: "../outside".into(),
        ..DiffOptions::default()
    };
    assert_eq!(code(git.file_diff(&r.dir, &outside, &n)), ErrorCode::PathInvalid);

    let log = git.log(&r.dir, &LogOptions::default(), &n).unwrap();
    assert_eq!(log.len(), 2);
    assert_eq!(log[0].subject, "second, amended");
    assert_eq!(
        (log[1].hash.as_str(), log[0].parents[0].as_str()),
        (first.as_str(), first.as_str())
    );
    let search = |s: &str| {
        git.log(
            &r.dir,
            &LogOptions {
                search: s.into(),
                ..LogOptions::default()
            },
            &n,
        )
        .unwrap()
    };
    let found = search("FIRST");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].hash, first);
    assert_eq!(search(&first[..8])[0].hash, first);
    let page = git
        .log(
            &r.dir,
            &LogOptions {
                skip: 1,
                max: 1,
                ..LogOptions::default()
            },
            &n,
        )
        .unwrap();
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].hash, first);
    let by_file = git
        .log(
            &r.dir,
            &LogOptions {
                path: "b.txt".into(),
                ..LogOptions::default()
            },
            &n,
        )
        .unwrap();
    assert_eq!(by_file.len(), 1);

    let (files, truncated) = git.commit_diff(&r.dir, &amended, &n).unwrap();
    assert!(!truncated);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "a.txt");
    assert_eq!(
        code(git.commit_diff(&r.dir, "--all", &n)),
        ErrorCode::InvalidArgument
    );
    assert_eq!(git.last_commit(&r.dir, &n).unwrap().unwrap().hash, amended);
    let bad = LogOptions {
        reference: "--output=x".into(),
        ..LogOptions::default()
    };
    assert_eq!(code(git.log(&r.dir, &bad, &n)), ErrorCode::GitRefInvalid);
    assert_eq!(git.show(&r.dir, "main", &n).unwrap().hash, amended);
}

fn trash_by_removing(path: &Path) -> Result<(), AppError> {
    std::fs::remove_file(path).map_err(AppError::internal)
}

fn no_trash(_: &Path) -> Result<(), AppError> {
    Err(AppError::new(ErrorCode::UnsupportedPlatform))
}

#[test]
fn discard_keeps_copies_and_never_removes_the_repository() {
    let Some(git) = real_git() else { return };
    let mut git = Arc::try_unwrap(git).unwrap();
    let n = never();
    let r = Repo::new();
    r.commit("init", &[("a.txt", "a\n")]);
    r.write("a.txt", "changed\n").write("junk.txt", "junk");
    let (before, after) = git.file_versions(&r.dir, "a.txt", false, &n).unwrap();
    assert_eq!(
        (before.as_deref(), after.as_deref()),
        (Some(&b"a\n"[..]), Some(&b"changed\n"[..]))
    );

    let copies = tempfile::tempdir().unwrap();
    let target = copies.path().join("20261217-120000.000");
    assert_eq!(
        backup(&r.dir, &strings(&["a.txt", "gone.txt"]), &target).unwrap(),
        1
    );
    assert_eq!(
        std::fs::read_to_string(target.join("a.txt")).unwrap(),
        "changed\n"
    );

    git.trash = trash_by_removing;
    git.discard(&r.dir, &strings(&["a.txt"]), &strings(&["junk.txt"]), false, &n)
        .unwrap();
    assert!(git.status(&r.dir, &n).unwrap().is_clean());

    git.trash = no_trash;
    r.write("junk.txt", "junk");
    assert_eq!(
        code(git.discard(&r.dir, &[], &strings(&["junk.txt"]), false, &n)),
        ErrorCode::TrashFailed
    );
    git.discard(&r.dir, &[], &strings(&["junk.txt"]), true, &n)
        .unwrap();
    for root in [".", "junk.txt/..", "./", "a.txt/../.."] {
        assert!(
            git.discard(&r.dir, &[], &strings(&[root]), true, &n).is_err(),
            "{root}"
        );
    }
    assert!(
        Path::new(&r.dir).join("a.txt").exists(),
        "the repository was touched"
    );
}

#[test]
fn branches_and_stashes() {
    let git = git_or_skip!();
    let n = never();
    let r = Repo::new();
    r.commit("init", &[("a.txt", "a\n")]);
    git.create_branch(&r.dir, "feature", "", true, &n).unwrap();
    let head = git.head_of(&r.dir, "refs/heads/feature", &n).unwrap();
    assert_eq!(head.len(), 40);
    assert_eq!(git.head_of(&r.dir, "refs/remotes/origin/none", &n).unwrap(), "");
    assert_eq!(code(git.head_of(&r.dir, "HEAD", &n)), ErrorCode::GitRefInvalid);
    assert_eq!(code(git.head_of(&r.dir, "refs/-x", &n)), ErrorCode::GitRefInvalid);
    assert_eq!(
        code(git.create_branch(&r.dir, "feature", "", false, &n)),
        ErrorCode::GitBranchExists
    );
    assert_eq!(
        code(git.create_branch(&r.dir, "-D", "", false, &n)),
        ErrorCode::GitRefInvalid
    );
    assert_eq!(
        code(git.create_branch(&r.dir, "x", "--upload-pack=evil", false, &n)),
        ErrorCode::GitRefInvalid
    );
    r.commit("work", &[("b.txt", "b\n")]);
    git.switch(&r.dir, "main", &n).unwrap();
    let err = git.delete_branch(&r.dir, "feature", false, &n).unwrap_err();
    assert_eq!(err.code(), ErrorCode::GitBranchNotMerged);
    assert_eq!(err.params()["commits"], "1");
    git.rename_branch(&r.dir, "feature", "topic", &n).unwrap();
    let branches = git.branches(&r.dir, &n).unwrap();
    assert_eq!(branches.len(), 2);
    assert!(branches.iter().any(|b| b.name == "main" && b.current));
    git.delete_branch(&r.dir, "topic", true, &n).unwrap();

    r.write("a.txt", "dirty\n").write("new.txt", "n");
    git.stash_push(
        &r.dir,
        &StashOptions {
            message: "wip".into(),
            untracked: true,
            ..StashOptions::default()
        },
        &n,
    )
    .unwrap();
    assert!(git.status(&r.dir, &n).unwrap().is_clean());
    assert_eq!(
        code(git.stash_push(&r.dir, &StashOptions::default(), &n)),
        ErrorCode::GitNothingToCommit
    );
    let bad = StashOptions {
        message: "a\nb".into(),
        ..StashOptions::default()
    };
    assert_eq!(code(git.stash_push(&r.dir, &bad, &n)), ErrorCode::InvalidArgument);
    let list = git.stashes(&r.dir, &n).unwrap();
    assert_eq!(list.len(), 1);
    assert!(list[0].index == 0 && list[0].message.contains("wip"));
    assert_eq!(git.stash_diff(&r.dir, 0, &n).unwrap().len(), 1);
    assert_eq!(code(git.stash_drop(&r.dir, 500, &n)), ErrorCode::InvalidArgument);
    git.stash_apply(&r.dir, 0, true, &n).unwrap();
    assert_eq!(git.stashes(&r.dir, &n).unwrap().len(), 0);
    assert!(!git.status(&r.dir, &n).unwrap().is_clean());
}

#[test]
fn fetch_pull_push_and_identity() {
    let git = git_or_skip!();
    let n = never();
    let parent = tempfile::tempdir().unwrap();
    let top = Repo::at(&parent.path().display().to_string());
    let remote_dir = parent.path().join("remote.git").display().to_string();
    top.git(&["init", "-q", "--bare", "--initial-branch=main", &remote_dir]);
    let a_dir = parent.path().join("a").display().to_string();
    let b_dir = parent.path().join("b").display().to_string();
    top.git(&["clone", "-q", &remote_dir, &a_dir]);
    let a = Repo::at(&a_dir);
    a.git(&["checkout", "-q", "-b", "main"]);
    a.commit("init", &[("a.txt", "a\n")]);
    git.push(
        &a.dir,
        &PushOptions {
            set_upstream: true,
            ..PushOptions::default()
        },
        None,
        &n,
    )
    .unwrap();
    top.git(&["clone", "-q", &remote_dir, &b_dir]);
    let b = Repo::at(&b_dir);

    a.commit("from a", &[("a.txt", "a2\n")]);
    git.push(&a.dir, &PushOptions::default(), None, &n).unwrap();
    let lines = Arc::new(Mutex::new(Vec::new()));
    let sink = lines.clone();
    let progress = Progress::new(move |l| sink.lock().unwrap().push(l.to_string()));
    git.fetch(&b.dir, "", Some(&progress), &n).unwrap();
    assert_eq!(git.status(&b.dir, &n).unwrap().ahead_behind.unwrap().behind, 1);
    let state = git.read_state(&b.dir, &n).unwrap();
    assert!(state.fetched_at.is_some() && state.operation == Operation::None);

    b.write("a.txt", "local\n");
    assert_eq!(
        code(git.pull(&b.dir, PullStrategy::FastForward, false, None, &n)),
        ErrorCode::GitDirty
    );
    b.git(&["checkout", "--", "a.txt"]);
    git.pull(&b.dir, PullStrategy::FastForward, false, None, &n)
        .unwrap();

    // Diverged branches: fast-forward refused, push rejected.
    a.commit("a again", &[("x.txt", "x")]);
    git.push(&a.dir, &PushOptions::default(), None, &n).unwrap();
    b.commit("b", &[("y.txt", "y")]);
    assert_eq!(
        code(git.push(&b.dir, &PushOptions::default(), None, &n)),
        ErrorCode::GitNonFastForward
    );
    assert_eq!(
        code(git.pull(&b.dir, PullStrategy::FastForward, false, None, &n)),
        ErrorCode::GitDiverged
    );
    git.pull(&b.dir, PullStrategy::Rebase, false, None, &n).unwrap();
    git.push(&b.dir, &PushOptions::default(), None, &n).unwrap();

    // A new branch has no upstream until it is published.
    git.create_branch(&b.dir, "topic", "", true, &n).unwrap();
    assert_eq!(
        code(git.push(&b.dir, &PushOptions::default(), None, &n)),
        ErrorCode::GitNoUpstream
    );
    let evil = PushOptions {
        set_upstream: true,
        remote: "--exec=x".into(),
        ..PushOptions::default()
    };
    assert_eq!(code(git.push(&b.dir, &evil, None, &n)), ErrorCode::GitRefInvalid);
    let publish = PushOptions {
        set_upstream: true,
        ..PushOptions::default()
    };
    git.push(&b.dir, &publish, None, &n).unwrap();
    git.fetch(&a.dir, "origin", None, &n).unwrap();
    assert_eq!(git.switch_remote(&a.dir, "origin/topic", &n).unwrap(), "topic");
    git.delete_remote_branch(&b.dir, "origin/topic", &n).unwrap();

    let remotes = git.remotes(&a.dir, &n).unwrap();
    assert_eq!(remotes.len(), 1);
    assert_eq!(remotes[0].name, "origin");
    let id = Identity {
        name: "Dev".into(),
        email: "dev@example.com".into(),
    };
    git.set_identity(&a.dir, &id, false, &n).unwrap();
    assert_eq!(git.read_identity(&a.dir, &n).unwrap().name, "Dev");
    let bad = Identity {
        name: "x\ny".into(),
        email: "a@b".into(),
    };
    assert_eq!(
        code(git.set_identity(&a.dir, &bad, false, &n)),
        ErrorCode::InvalidArgument
    );
    let size = git.read_size(&a.dir, &n).unwrap();
    assert_eq!(size.tracked_files, 3);
    assert!(!size.is_large());
}

#[test]
fn staged_secrets_and_large_files_are_reported() {
    let git = git_or_skip!();
    let n = never();
    let r = Repo::new();
    r.write(".env", "TOKEN=x").write("ok.txt", "ok");
    let big = "x".repeat(usize::try_from(crate::LARGE_STAGED_FILE).unwrap());
    r.write("big.bin", &big);
    git.stage_all(&r.dir, &n).unwrap();
    let mut warnings = git.commit_warnings(&r.dir, &n).unwrap();
    warnings.sort_by(|a, b| a.path.cmp(&b.path));
    assert_eq!(warnings.len(), 2);
    assert_eq!(warnings[0].path, ".env");
    assert_eq!(warnings[0].reason, WarningReason::Secret);
    assert!(matches!(warnings[1].reason, WarningReason::Large(_)));
}

#[test]
fn reads_never_wait_for_writes() {
    let git = git_or_skip!();
    let r = Repo::new();
    r.commit("init", &[("a.txt", "a")]);
    let busy: &Git = &git;
    std::thread::scope(|s| {
        s.spawn(|| busy.stage_all(&r.dir, &never()).unwrap());
        busy.status(&r.dir, &never()).unwrap();
    });
}

#[test]
fn the_staged_patch_leaves_out_likely_secrets() {
    let git = git_or_skip!();
    let r = Repo::new();
    let n = never();
    r.commit("init", &[("a.txt", "one\n")]);
    r.write("a.txt", "two\n")
        .write(".env", "TOKEN=x\n")
        .write("b.txt", "b\n");
    git.stage(&r.dir, &strings(&["a.txt", ".env", "b.txt"]), &n)
        .unwrap();
    let patch = git.staged_patch(&r.dir, &n).unwrap();
    assert!(patch.contains("+two"));
    assert!(patch.contains("b/b.txt"));
    assert!(!patch.contains("TOKEN"));
    assert!(!patch.contains(".env"));
}

#[test]
fn secret_sections_are_cut_from_a_patch() {
    let patch = "diff --git a/x.rs b/x.rs\n+code\ndiff --git a/conf/id_rsa b/conf/id_rsa\n+KEY\ndiff --git a/.env.example b/.env.example\n+A=\n";
    assert_eq!(
        without_secret_files(patch),
        "diff --git a/x.rs b/x.rs\n+code\ndiff --git a/.env.example b/.env.example\n+A=\n"
    );
}

/// Applies `action` to the lines of `path` whose text is in `texts`.
fn lines(
    git: &Git,
    repo: &Repo,
    path: &str,
    side: DiffSide,
    texts: &[&str],
    action: LineAction,
) -> Result<(), AppError> {
    let o = DiffOptions {
        path: path.into(),
        side,
        ..DiffOptions::default()
    };
    let file = git.file_diff(&repo.dir, &o, &never()).unwrap().file;
    let picked: std::collections::HashSet<LineAt> = file
        .hunks
        .iter()
        .enumerate()
        .flat_map(|(h, hunk)| hunk.lines.iter().enumerate().map(move |(i, l)| ((h, i), l)))
        .filter(|(_, l)| l.kind != crate::LineKind::Context && texts.contains(&l.text.as_str()))
        .map(|(at, _)| at)
        .collect();
    git.apply_lines(&repo.dir, &o, &file, &picked, action, &never())
}

#[test]
fn some_lines_are_staged_unstaged_and_discarded() {
    let git = git_or_skip!();
    for (autocrlf, eol) in [("false", "\n"), ("false", "\r\n"), ("true", "\r\n")] {
        let repo = Repo::new();
        repo.git(&["config", "core.autocrlf", autocrlf]);
        let file = Path::new(&repo.dir).join("été à.txt");
        let write = |lines: &[&str]| std::fs::write(&file, lines.join(eol)).unwrap();
        // What the index holds: normalized with autocrlf.
        let stored = if autocrlf == "true" { "\n" } else { eol };
        let index = || {
            let out = repo.git(&["show", ":été à.txt"]);
            out.split(stored.trim_end_matches('\n')).collect::<String>()
        };
        write(&["1", "2", "3", "4", "5", "6", "7", "8", "9", ""]);
        repo.git(&["add", "-A"]);
        repo.git(&["commit", "-qm", "first"]);
        write(&["1", "two", "3", "new", "4", "5", "6", "7", "8", "nine", ""]);

        lines(
            &git,
            &repo,
            "été à.txt",
            DiffSide::Unstaged,
            &["new", "9", "nine"],
            LineAction::Stage,
        )
        .unwrap();
        assert_eq!(index(), "1\n2\n3\nnew\n4\n5\n6\n7\n8\nnine", "{autocrlf} {eol:?}");
        lines(
            &git,
            &repo,
            "été à.txt",
            DiffSide::Staged,
            &["new"],
            LineAction::Unstage,
        )
        .unwrap();
        assert_eq!(index(), "1\n2\n3\n4\n5\n6\n7\n8\nnine");
        lines(
            &git,
            &repo,
            "été à.txt",
            DiffSide::Unstaged,
            &["two", "2"],
            LineAction::Discard,
        )
        .unwrap();
        let disk = std::fs::read_to_string(&file).unwrap();
        assert_eq!(
            disk,
            ["1", "2", "3", "new", "4", "5", "6", "7", "8", "nine", ""].join(eol)
        );
    }
}

#[test]
fn new_and_deleted_files_are_taken_in_part() {
    let git = git_or_skip!();
    let repo = Repo::new();
    let path = |name: &str| Path::new(&repo.dir).join(name);
    std::fs::write(path("gone.txt"), "a\nb\n").unwrap();
    std::fs::write(path("end.txt"), "a").unwrap();
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-qm", "first"]);

    std::fs::write(path("new file.txt"), "x\ny\nz\n").unwrap();
    lines(
        &git,
        &repo,
        "new file.txt",
        DiffSide::Untracked,
        &["x", "z"],
        LineAction::Stage,
    )
    .unwrap();
    assert_eq!(repo.git(&["show", ":new file.txt"]), "x\nz");
    lines(
        &git,
        &repo,
        "new file.txt",
        DiffSide::Staged,
        &["z"],
        LineAction::Unstage,
    )
    .unwrap();
    assert_eq!(repo.git(&["show", ":new file.txt"]), "x");

    std::fs::remove_file(path("gone.txt")).unwrap();
    lines(
        &git,
        &repo,
        "gone.txt",
        DiffSide::Unstaged,
        &["b"],
        LineAction::Stage,
    )
    .unwrap();
    assert_eq!(repo.git(&["show", ":gone.txt"]), "a");
    lines(
        &git,
        &repo,
        "gone.txt",
        DiffSide::Unstaged,
        &["a"],
        LineAction::Discard,
    )
    .unwrap();
    assert_eq!(std::fs::read_to_string(path("gone.txt")).unwrap(), "a\n");

    // "b" alone would be joined to the last line, which has no line break.
    std::fs::write(path("end.txt"), "a\nb").unwrap();
    let refused = lines(
        &git,
        &repo,
        "end.txt",
        DiffSide::Unstaged,
        &["b"],
        LineAction::Stage,
    );
    assert_eq!(code(refused), ErrorCode::InvalidArgument);
    assert_eq!(repo.git(&["show", ":end.txt"]), "a");

    // The file changed since its diff was shown: nothing is applied.
    let o = DiffOptions {
        path: "end.txt".into(),
        ..DiffOptions::default()
    };
    let shown = git.file_diff(&repo.dir, &o, &never()).unwrap().file;
    std::fs::write(path("end.txt"), "other").unwrap();
    let all = (0..4).map(|i| (0, i)).collect();
    let stale = git.apply_lines(&repo.dir, &o, &shown, &all, LineAction::Discard, &never());
    assert_eq!(code(stale), ErrorCode::InvalidArgument);
    assert_eq!(std::fs::read_to_string(path("end.txt")).unwrap(), "other");
}

#[test]
fn the_lines_of_a_file_name_their_commit() {
    let git = git_or_skip!();
    let n = never();
    let dir = tempfile::tempdir().unwrap();
    let r = Repo::at(&dir.path().display().to_string());
    r.git(&["init", "-q", "--initial-branch=main"]);
    r.commit("first", &[("a.txt", "one\ntwo\n")]);
    r.commit("second", &[("a.txt", "one\n2\n")]);
    std::fs::write(dir.path().join("a.txt"), "one\n2\nthree\n").unwrap();
    let ranges = git.blame(&r.dir, "a.txt", &n).unwrap();
    let subjects: Vec<&str> = ranges.iter().map(|b| b.subject.as_str()).collect();
    assert_eq!(subjects, ["first", "second", ""]);
    assert!(ranges[2].hash.is_empty() && ranges[0].hash.len() >= 40);
    assert_eq!(code(git.blame(&r.dir, "../a.txt", &n)), ErrorCode::PathInvalid);
    assert!(git.blame(&r.dir, "gone.txt", &n).is_err());
}
