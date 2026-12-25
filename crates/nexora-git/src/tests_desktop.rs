//! Tests of the GitHub Desktop-like actions.
#![allow(clippy::too_many_lines, reason = "scenarios told step by step")]

use std::path::Path;

use nexora_core::ErrorCode;

use crate::testgit::{Repo, never, real_git};
use crate::{LogOptions, MergeMode, Operation, OperationStep, RebaseForecast, Side, validate_clone_url};

macro_rules! git_or_skip {
    () => {
        match real_git() {
            Some(git) => git,
            None => return,
        }
    };
}

fn read(dir: &str, file: &str) -> String {
    std::fs::read_to_string(Path::new(dir).join(file)).unwrap_or_default()
}

#[test]
fn clone_urls_are_checked() {
    for ok in [
        "https://github.com/a/b.git",
        "git@github.com:a/b.git",
        "ssh://git@github.com/a/b",
    ] {
        assert!(validate_clone_url(ok).is_ok(), "{ok}");
    }
    for bad in [
        "",
        "-uhttps://x",
        "ext::sh -c touch",
        "file:///c/x",
        r"C:\repo",
        "/tmp/x",
        "http://x/y",
        "https://x/y z",
    ] {
        assert!(validate_clone_url(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn clone_init_and_remotes() {
    let git = git_or_skip!();
    let n = never();
    let src = Repo::new();
    src.commit("init", &[("a.txt", "a\n")]);
    let parent = tempfile::tempdir().unwrap();
    let parent_dir = parent.path().display().to_string();
    let dir = git
        .clone_checked(&src.dir, &parent_dir, "copy", None, &n)
        .unwrap();
    assert_eq!(dir.file_name().unwrap(), "copy");
    let dir = dir.display().to_string();
    assert_eq!(
        git.clone_checked(&src.dir, &parent_dir, "copy", None, &n)
            .unwrap_err()
            .code(),
        ErrorCode::Conflict
    );
    assert_eq!(
        git.clone_repository(&src.dir, &parent_dir, "other", None, &n)
            .unwrap_err()
            .code(),
        ErrorCode::InvalidArgument
    );
    git.rename_remote(&dir, "origin", "upstream", &n).unwrap();
    git.add_remote(&dir, "origin", "https://github.com/me/fork.git", &n)
        .unwrap();
    git.set_remote_url(&dir, "origin", "git@github.com:me/renamed.git", &n)
        .unwrap();
    let remotes = git.remotes(&dir, &n).unwrap();
    assert_eq!(remotes.len(), 2);
    let origin = remotes.iter().find(|r| r.name == "origin").unwrap();
    assert_eq!(origin.fetch_url, "git@github.com:me/renamed.git");
    let fresh = git
        .init(&parent_dir, "new", "main", &n)
        .unwrap()
        .display()
        .to_string();
    let s = git.status(&fresh, &n).unwrap();
    assert!(s.head.unborn);
    assert_eq!(s.head.branch, "main");
    assert_eq!(
        git.init(&parent_dir, "../escape", "main", &n).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        git.init(&parent_dir, "x", "-b", &n).unwrap_err().code(),
        ErrorCode::GitRefInvalid
    );
}

#[test]
fn undo_cherry_pick_revert_and_tags() {
    let git = git_or_skip!();
    let n = never();
    let parent = tempfile::tempdir().unwrap();
    let top = Repo::at(&parent.path().display().to_string());
    let remote = parent.path().join("remote.git").display().to_string();
    top.git(&["init", "-q", "--bare", "--initial-branch=main", &remote]);
    let r = Repo::new();
    r.commit("init", &[("a.txt", "a\n")]);
    let first = r.head();
    r.git(&["remote", "add", "origin", &remote]);
    r.git(&["push", "-q", "-u", "origin", "main"]);
    assert_eq!(
        git.undo_last_commit(&r.dir, &n).unwrap_err().code(),
        ErrorCode::GitCommitPushed
    );
    r.commit("second", &[("b.txt", "b\n")]);
    let second = r.head();
    git.undo_last_commit(&r.dir, &n).unwrap();
    let s = git.status(&r.dir, &n).unwrap();
    assert_eq!(s.head.commit, first);
    assert_eq!(s.counts().staged, 1);

    r.git(&["commit", "-q", "-m", "again"]);
    git.revert(&r.dir, &r.head(), &n).unwrap();
    assert!(!Path::new(&r.dir).join("b.txt").exists(), "revert kept the file");

    r.git(&["checkout", "-q", "-b", "topic", &first]);
    git.cherry_pick(&r.dir, &second, &n).unwrap();
    assert_eq!(read(&r.dir, "b.txt"), "b\n");
    assert_eq!(
        git.cherry_pick(&r.dir, "HEAD", &n).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );

    git.create_tag(&r.dir, "v1.0", &first, "First", &n).unwrap();
    git.create_tag(&r.dir, "light", &first, "", &n).unwrap();
    let listed = git.tags(&r.dir, &n).unwrap();
    let v1 = listed.iter().find(|t| t.name == "v1.0").unwrap();
    assert!(
        v1.annotated && v1.commit == first && v1.subject == "First",
        "{listed:?}"
    );
    let light = listed.iter().find(|t| t.name == "light").unwrap();
    assert!(!light.annotated && light.commit == first, "{listed:?}");
    let tags = r.git(&["tag", "-n1"]);
    assert!(
        tags.contains("v1.0") && tags.contains("First") && tags.contains("light"),
        "{tags}"
    );
    assert_eq!(
        git.create_tag(&r.dir, "-f", &first, "", &n).unwrap_err().code(),
        ErrorCode::GitRefInvalid
    );

    // The first commit of a branch: it becomes unborn again.
    let lone = Repo::new();
    lone.commit("only", &[("x.txt", "x\n")]);
    git.undo_last_commit(&lone.dir, &n).unwrap();
    let s = git.status(&lone.dir, &n).unwrap();
    assert!(s.head.unborn);
    assert_eq!(s.counts().staged, 1);
}

#[test]
fn merge_conflicts_rebase_and_compare() {
    let git = git_or_skip!();
    let n = never();
    let r = Repo::new();
    r.commit("init", &[("a.txt", "base\n"), ("c.txt", "c\n")]);
    r.git(&["checkout", "-q", "-b", "topic"]);
    r.commit("topic", &[("a.txt", "topic\n"), ("t.txt", "t\n")]);
    r.git(&["checkout", "-q", "main"]);
    r.commit("main", &[("a.txt", "main\n")]);

    let cmp = git.compare_branches(&r.dir, "main", "topic", &n).unwrap();
    assert_eq!(
        u32::try_from(cmp.base_commits.len()).unwrap(),
        cmp.behind,
        "{cmp:?}"
    );
    assert_eq!(
        usize::try_from(cmp.changed_files).unwrap(),
        cmp.files.len(),
        "{cmp:?}"
    );
    assert!(cmp.additions + cmp.deletions > 0, "{cmp:?}");
    // A branch only behind: nothing of its own, no file.
    r.git(&["branch", "behind", "main~1"]);
    let old = git.compare_branches(&r.dir, "main", "behind", &n).unwrap();
    assert_eq!(
        (old.ahead, old.changed_files, old.files.len()),
        (0, 0, 0),
        "{old:?}"
    );
    assert_eq!((cmp.ahead, cmp.behind), (1, 1));
    assert_eq!(cmp.commits.len(), 1);
    assert_eq!(cmp.files.len(), 2);
    assert_eq!(
        git.compare_branches(&r.dir, "-x", "topic", &n)
            .unwrap_err()
            .code(),
        ErrorCode::GitRefInvalid
    );

    assert_eq!(
        git.merge(&r.dir, "topic", MergeMode::Merge, &n)
            .unwrap_err()
            .code(),
        ErrorCode::GitConflict
    );
    assert_eq!(git.read_state(&r.dir, &n).unwrap().operation, Operation::Merge);
    git.resolve_conflict(&r.dir, "a.txt", Side::Theirs, &n).unwrap();
    assert_eq!(read(&r.dir, "a.txt"), "topic\n");
    git.continue_operation(&r.dir, OperationStep::Continue, &n)
        .unwrap();
    assert_eq!(git.read_state(&r.dir, &n).unwrap().operation, Operation::None);

    r.git(&["checkout", "-q", "topic"]);
    r.commit("topic 2", &[("c.txt", "topic\n")]);
    r.git(&["checkout", "-q", "main"]);
    r.commit("main 2", &[("c.txt", "main\n")]);
    r.git(&["checkout", "-q", "topic"]);
    assert!(
        git.rebase(&r.dir, "main", false, &n).is_err(),
        "rebase without conflict"
    );
    assert_eq!(git.read_state(&r.dir, &n).unwrap().operation, Operation::Rebase);
    git.continue_operation(&r.dir, OperationStep::Abort, &n).unwrap();
    assert_eq!(
        git.continue_operation(&r.dir, OperationStep::Abort, &n)
            .unwrap_err()
            .code(),
        ErrorCode::Conflict
    );

    r.git(&["checkout", "-q", "main"]);
    r.git(&["reset", "-q", "--hard"]);
    r.git(&["checkout", "-q", "-b", "feature"]);
    r.commit("f1", &[("f.txt", "1\n")]);
    r.git(&["checkout", "-q", "main"]);
    git.merge(&r.dir, "feature", MergeMode::Squash, &n).unwrap();
    assert_eq!(git.status(&r.dir, &n).unwrap().counts().staged, 1);
}

#[test]
fn ignore_adds_a_pattern_once() {
    let git = git_or_skip!();
    let n = never();
    let r = Repo::new();
    r.commit("init", &[("a.txt", "a\n")]);
    r.write("debug.log", "x");
    git.ignore(&r.dir, "*.log", &n).unwrap();
    git.ignore(&r.dir, " *.log ", &n).unwrap();
    assert_eq!(read(&r.dir, ".gitignore"), "*.log\n");
    r.write(".gitignore", "target");
    git.ignore(&r.dir, "*.tmp", &n).unwrap();
    assert_eq!(read(&r.dir, ".gitignore"), "target\n*.tmp\n");
    assert_eq!(
        git.ignore(&r.dir, "a\nb", &n).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
}

#[test]
fn reset_and_checkout_of_a_commit() {
    let git = git_or_skip!();
    let n = never();
    let parent = tempfile::tempdir().unwrap();
    let top = Repo::at(&parent.path().display().to_string());
    let remote = parent.path().join("remote.git").display().to_string();
    top.git(&["init", "-q", "--bare", "--initial-branch=main", &remote]);
    let r = Repo::new();
    r.commit("one", &[("a.txt", "1\n")]);
    let one = r.head();
    r.commit("two", &[("a.txt", "2\n")]);
    r.git(&["remote", "add", "origin", &remote]);
    r.git(&["push", "-q", "-u", "origin", "main"]);
    r.commit("three", &[("a.txt", "3\n")]);
    let three = r.head();
    assert_eq!(
        git.reset_plan(&r.dir, &one, &n).unwrap(),
        crate::ResetPlan {
            commits: 2,
            pushed: 1
        }
    );
    // A commit of another branch, or no commit at all, is refused.
    r.git(&["switch", "-q", "-c", "side", &one]);
    r.commit("side", &[("s.txt", "s\n")]);
    let side = r.head();
    r.git(&["switch", "-q", "main"]);
    for bad in [side.as_str(), "HEAD~1", "--hard"] {
        assert_eq!(
            git.reset_plan(&r.dir, bad, &n).unwrap_err().code(),
            ErrorCode::InvalidArgument,
            "{bad}"
        );
    }
    let p = git.reset_preview(&r.dir, &one, &n).unwrap();
    assert_eq!((p.plan.commits, p.commits.len()), (2, 2), "{p:?}");
    assert_eq!((p.files, p.local), (vec!["a.txt".to_string()], vec![]));
    // Soft: the changes are staged.
    git.reset_to(&r.dir, &one, crate::ResetMode::Soft, &n).unwrap();
    assert_eq!(r.head(), one);
    assert_eq!(git.status(&r.dir, &n).unwrap().counts().staged, 1);
    assert_eq!(read(&r.dir, "a.txt"), "3\n");
    r.git(&["reset", "-q", "--hard", &three]);
    // Mixed: the changes stay; hard: they are gone.
    git.reset_to(&r.dir, &one, crate::ResetMode::Mixed, &n).unwrap();
    assert_eq!(git.status(&r.dir, &n).unwrap().counts().staged, 0);
    assert_eq!(r.head(), one);
    assert_eq!(read(&r.dir, "a.txt"), "3\n");
    r.git(&["reset", "-q", "--hard", &three]);
    std::fs::write(Path::new(&r.dir).join("a.txt"), "dirty\n").unwrap();
    let p = git.reset_preview(&r.dir, &one, &n).unwrap();
    assert_eq!(p.local, vec!["a.txt"], "lost by a hard reset");
    git.reset_to(&r.dir, &one, crate::ResetMode::Hard, &n).unwrap();
    assert_eq!(read(&r.dir, "a.txt"), "1\n");
    // Checkout: HEAD detached on the commit.
    git.checkout_commit(&r.dir, &side, &n).unwrap();
    assert_eq!(r.head(), side);
    assert!(git.status(&r.dir, &n).unwrap().head.detached);
    assert!(git.checkout_commit(&r.dir, "main", &n).is_err());
}

#[test]
fn tags_are_pushed_and_deleted() {
    let git = git_or_skip!();
    let n = never();
    let parent = tempfile::tempdir().unwrap();
    let top = Repo::at(&parent.path().display().to_string());
    let remote = parent.path().join("remote.git").display().to_string();
    top.git(&["init", "-q", "--bare", "--initial-branch=main", &remote]);
    let r = Repo::new();
    r.commit("one", &[("a.txt", "1\n")]);
    r.git(&["remote", "add", "origin", &remote]);
    git.create_tag(&r.dir, "v1", &r.head(), "", &n).unwrap();
    git.push_tag(&r.dir, "origin", "v1", false, None, &n).unwrap();
    let on_remote = |name: &str| {
        !top.git(&["--git-dir", &remote, "tag", "-l", name])
            .trim()
            .is_empty()
    };
    assert!(on_remote("v1"));
    git.delete_tag(&r.dir, "v1", &n).unwrap();
    assert_eq!(r.git(&["tag", "-l", "v1"]).trim(), "");
    git.push_tag(&r.dir, "origin", "v1", true, None, &n).unwrap();
    assert!(!on_remote("v1"));
    for bad in ["-d", "a b", ""] {
        assert!(git.delete_tag(&r.dir, bad, &n).is_err(), "{bad:?}");
        assert!(
            git.push_tag(&r.dir, "origin", bad, false, None, &n).is_err(),
            "{bad:?}"
        );
    }
    assert!(
        git.push_tag(&r.dir, "--upload-pack=x", "v1", false, None, &n)
            .is_err()
    );
}

#[test]
fn history_is_rewritten_without_an_editor() {
    use crate::Rewrite;
    let git = git_or_skip!();
    let n = never();
    let r = Repo::new();
    let subjects = |r: &Repo| {
        r.git(&["log", "--format=%s", "--reverse"])
            .lines()
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    r.commit("one", &[("a.txt", "1\n")]);
    r.commit("two", &[("b.txt", "b\n")]);
    let two = r.head();
    let date = r.git(&["log", "-1", "--format=%an %ae %ad", &two]);
    r.commit("three", &[("c.txt", "c\n")]);
    let three = r.head();
    r.commit("four", &[("d.txt", "d\n")]);
    let four = r.head();

    git.rewrite(&r.dir, &Rewrite::MoveUp(two.clone()), &n).unwrap();
    assert_eq!(subjects(&r), ["one", "three", "two", "four"]);
    // The author and the date of a moved commit are kept.
    let moved = r
        .git(&["log", "-1", "--format=%H", "--grep=^two$"])
        .trim()
        .to_string();
    assert_eq!(r.git(&["log", "-1", "--format=%an %ae %ad", &moved]), date);
    for f in ["a.txt", "b.txt", "c.txt", "d.txt"] {
        assert!(Path::new(&r.dir).join(f).exists(), "{f}");
    }

    git.rewrite(&r.dir, &Rewrite::MoveDown(moved.clone()), &n)
        .unwrap();
    assert_eq!(subjects(&r), ["one", "two", "three", "four"]);

    let head = r.head();
    let three_now = r
        .git(&["log", "-1", "--format=%H", "--grep=^three$"])
        .trim()
        .to_string();
    assert_eq!(
        git.rewrite_plan(&r.dir, &Rewrite::Squash(three_now.clone()), &n)
            .unwrap(),
        crate::ResetPlan {
            commits: 3,
            pushed: 0
        }
    );
    git.rewrite(&r.dir, &Rewrite::Squash(three_now), &n).unwrap();
    assert_eq!(subjects(&r), ["one", "two", "four"]);
    assert!(
        r.git(&["log", "-1", "--format=%B", "HEAD~1"])
            .contains("two\n\nthree")
    );
    assert_ne!(r.head(), head);

    let last = r.head();
    git.rewrite(&r.dir, &Rewrite::Reword(last.clone(), "four, renamed".into()), &n)
        .unwrap();
    assert_eq!(subjects(&r).last().map(String::as_str), Some("four, renamed"));
    git.rewrite(&r.dir, &Rewrite::Drop(r.head()), &n).unwrap();
    assert!(!Path::new(&r.dir).join("d.txt").exists());
    assert_eq!(subjects(&r), ["one", "two"]);

    // Refused: the first commit, a commit of no branch, a bad message.
    let first = r.git(&["rev-list", "--max-parents=0", "HEAD"]).trim().to_string();
    let invalid = |change: Rewrite| git.rewrite(&r.dir, &change, &n).unwrap_err().code();
    assert_eq!(invalid(Rewrite::Drop(first.clone())), ErrorCode::InvalidArgument);
    assert_eq!(invalid(Rewrite::MoveUp(r.head())), ErrorCode::InvalidArgument);
    assert_eq!(invalid(Rewrite::Drop(three)), ErrorCode::InvalidArgument);
    assert_eq!(invalid(Rewrite::Drop(four)), ErrorCode::InvalidArgument);
    assert_eq!(
        invalid(Rewrite::Reword(r.head(), " ".into())),
        ErrorCode::InvalidArgument
    );
    assert_eq!(invalid(Rewrite::Drop("HEAD".into())), ErrorCode::InvalidArgument);

    // A conflict changes nothing.
    r.commit("a2", &[("a.txt", "2\n")]);
    let a2 = r.head();
    r.commit("a3", &[("a.txt", "3\n")]);
    let before = r.head();
    assert_eq!(invalid(Rewrite::MoveUp(a2.clone())), ErrorCode::GitConflict);
    assert_eq!(r.head(), before);
    assert_eq!(read(&r.dir, "a.txt"), "3\n");
    // A local change that the new history would overwrite stops it too.
    std::fs::write(Path::new(&r.dir).join("a.txt"), "mine\n").unwrap();
    assert!(git.rewrite(&r.dir, &Rewrite::Drop(before.clone()), &n).is_err());
    assert_eq!(r.head(), before);
    assert_eq!(read(&r.dir, "a.txt"), "mine\n");
    // A merge in the range is refused.
    r.git(&["checkout", "-q", "--", "a.txt"]);
    r.git(&["switch", "-q", "-c", "side", &a2]);
    r.commit("side", &[("s.txt", "s\n")]);
    r.git(&["switch", "-q", "main"]);
    r.git(&["merge", "-q", "--no-ff", "-m", "merge", "side"]);
    assert_eq!(invalid(Rewrite::Drop(before)), ErrorCode::InvalidArgument);
}

#[test]
fn a_reworded_commit_keeps_its_description() {
    use crate::Rewrite;
    let git = git_or_skip!();
    let n = never();
    let r = Repo::new();
    r.commit("one", &[("a.txt", "1\n")]);
    r.git(&[
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "old subject",
        "-m",
        "the description",
    ]);
    git.rewrite(&r.dir, &Rewrite::Reword(r.head(), "new subject".into()), &n)
        .unwrap();
    assert_eq!(
        r.git(&["log", "-1", "--format=%B"]).trim(),
        "new subject\n\nthe description"
    );
    assert!(
        git.rewrite(&r.dir, &Rewrite::Reword(r.head(), "two\nlines".into()), &n)
            .is_err()
    );
}

#[test]
fn a_pull_request_is_checked_out_from_its_repository() {
    use crate::PullCheckout;
    let git = git_or_skip!();
    let n = never();
    let parent = tempfile::tempdir().unwrap();
    let top = Repo::at(&parent.path().display().to_string());
    // The base repository, with a pull request branch, and a fork.
    let base = parent.path().join("base.git").display().to_string();
    let fork = parent.path().join("fork.git").display().to_string();
    let author = Repo::new();
    author.commit("one", &[("a.txt", "1\n")]);
    author.git(&["switch", "-q", "-c", "feature"]);
    author.commit("two", &[("b.txt", "2\n")]);
    for remote in [&base, &fork] {
        top.git(&["init", "-q", "--bare", "--initial-branch=main", remote]);
        author.git(&["push", "-q", remote, "main", "feature"]);
    }
    author.git(&["push", "-q", &fork, "feature:main"]);
    let r = Repo::new();
    r.git(&["remote", "add", "origin", &base]);
    r.git(&["fetch", "-q", "origin"]);
    r.git(&["switch", "-q", "-c", "main", "--track", "origin/main"]);
    // The fork is reached through its GitHub URL.
    r.git(&[
        "config",
        &format!("url.{fork}.insteadOf"),
        "https://github.com/eve/app.git",
    ]);
    let pull = |branch: &str, head: &str| PullCheckout {
        number: 7,
        branch: branch.into(),
        base: "acme/app".into(),
        head: head.into(),
    };

    let local = git
        .checkout_pull(&r.dir, &pull("feature", "acme/app"), None, &n)
        .unwrap();
    assert_eq!(local, "feature");
    assert_eq!(
        r.git(&["rev-parse", "--abbrev-ref", "@{upstream}"]).trim(),
        "origin/feature"
    );

    // The fork's "main" does not replace the local main.
    let local = git
        .checkout_pull(&r.dir, &pull("main", "eve/app"), None, &n)
        .unwrap();
    assert_eq!(local, "pr/7");
    assert_eq!(
        r.git(&["rev-parse", "--abbrev-ref", "@{upstream}"]).trim(),
        "eve/main"
    );
    assert_eq!(read(&r.dir, "b.txt"), "2\n");
    assert_eq!(
        r.git(&["rev-parse", "main"]),
        r.git(&["rev-parse", "origin/main"])
    );
    // Again: the local branch is checked out as it is.
    r.git(&["switch", "-q", "main"]);
    assert_eq!(
        git.checkout_pull(&r.dir, &pull("main", "eve/app"), None, &n)
            .unwrap(),
        "pr/7"
    );
    assert_eq!(r.git(&["remote"]).lines().filter(|l| *l == "eve").count(), 1);

    let bad = pull("--upload-pack=x", "acme/app");
    assert!(git.checkout_pull(&r.dir, &bad, None, &n).is_err());
}

#[test]
fn the_gitignore_is_read_written_and_removed() {
    let git = git_or_skip!();
    let n = never();
    let r = Repo::new();
    assert_eq!(git.read_gitignore(&r.dir).unwrap(), "");
    git.write_gitignore(&r.dir, "target/\n*.log", &n).unwrap();
    assert_eq!(read(&r.dir, ".gitignore"), "target/\n*.log\n");
    assert_eq!(git.read_gitignore(&r.dir).unwrap(), "target/\n*.log\n");
    assert!(git.write_gitignore(&r.dir, "a\0b", &n).is_err());
    git.write_gitignore(&r.dir, "  \n", &n).unwrap();
    assert!(!Path::new(&r.dir).join(".gitignore").exists());
    git.write_gitignore(&r.dir, "", &n).unwrap();
}

#[test]
fn an_existing_folder_becomes_a_repository_once() {
    let git = git_or_skip!();
    let n = never();
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.rs"), "fn main() {}\n").unwrap();
    let dir = folder.path().to_string_lossy().into_owned();
    assert_eq!(
        git.init_existing(&dir, "-x", &n).unwrap_err().code(),
        ErrorCode::GitRefInvalid
    );
    git.init_existing(&dir, "main", &n).unwrap();
    let s = git.status(&dir, &n).unwrap();
    assert_eq!((s.head.branch.as_str(), s.head.unborn), ("main", true));
    assert_eq!(s.entries.len(), 1, "the file stays, untracked");
    assert_eq!(
        git.init_existing(&dir, "main", &n).unwrap_err().code(),
        ErrorCode::Conflict
    );
}

/// A merge stopped by conflicts between `ours` and `theirs`.
fn conflicted(base: &[(&str, &str)], ours: impl Fn(&Repo), theirs: impl Fn(&Repo)) -> Repo {
    let r = Repo::new();
    r.git(&["config", "core.autocrlf", "false"]);
    r.git(&["config", "merge.conflictStyle", "merge"]);
    r.commit("base", base);
    r.git(&["checkout", "-q", "-b", "topic"]);
    theirs(&r);
    r.commit("theirs", &[]);
    r.git(&["checkout", "-q", "main"]);
    ours(&r);
    r.commit("ours", &[]);
    r
}

fn delete(r: &Repo, file: &str) {
    std::fs::remove_file(Path::new(&r.dir).join(file)).unwrap();
}

#[test]
fn the_blocks_of_a_conflict_are_read_with_their_base_and_resolved() {
    use crate::{ConflictContent, ConflictKind, ConflictPart};
    let git = git_or_skip!();
    let n = never();
    let r = conflicted(
        &[("a.txt", "1\n2\n3\n4\n5\n6\n7\n8\n9\n")],
        |r| {
            r.write("a.txt", "0\n1\n2 ours\n3\n4\n5\n6\n7\n9\n");
        },
        |r| {
            r.write("a.txt", "1\n2 theirs\n3\n4\n5\n6\n7\n8 theirs\n9\n");
        },
    );
    assert!(git.merge(&r.dir, "topic", MergeMode::Merge, &n).is_err());
    let c = git.conflict(&r.dir, "a.txt", &n).unwrap();
    assert_eq!(c.kind, ConflictKind::BothModified);
    let ConflictContent::Text { text, parts } = c.content else {
        panic!("a text")
    };
    let blocks: Vec<_> = parts
        .iter()
        .filter_map(|p| match p {
            ConflictPart::Block(b) => Some((b.ours.as_str(), b.base.as_deref(), b.theirs.as_str())),
            ConflictPart::Common(_) => None,
        })
        .collect();
    assert_eq!(
        blocks,
        [
            ("2 ours\n", Some("2\n"), "2 theirs\n"),
            ("", Some("8\n"), "8 theirs\n")
        ]
    );

    // Markers left, or a file changed meanwhile: nothing is written.
    let save = |before: &str, after: &str| git.save_resolution(&r.dir, "a.txt", before, after, &n);
    assert_eq!(save(&text, &text).unwrap_err().code(), ErrorCode::InvalidArgument);
    assert_eq!(save("other", "x\n").unwrap_err().code(), ErrorCode::Conflict);
    assert_eq!(read(&r.dir, "a.txt"), text);
    save(&text, "done\n").unwrap();
    assert_eq!(read(&r.dir, "a.txt"), "done\n");
    assert_eq!(git.status(&r.dir, &n).unwrap().counts().conflicts, 0);
    assert_eq!(
        git.conflict(&r.dir, "a.txt", &n).unwrap_err().code(),
        ErrorCode::NotFound
    );
    git.continue_operation(&r.dir, OperationStep::Continue, &n)
        .unwrap();
    assert!(git.status(&r.dir, &n).unwrap().is_clean());
}

#[test]
fn a_side_that_deleted_the_file_can_be_kept() {
    use crate::{ConflictContent, ConflictKind};
    let git = git_or_skip!();
    let n = never();
    for (side, exists) in [(Side::Ours, false), (Side::Theirs, true)] {
        let r = conflicted(
            &[("a.txt", "a\n"), ("b.txt", "b\n")],
            |r| {
                delete(r, "a.txt");
                r.write("b.txt", "b ours\n");
            },
            |r| {
                delete(r, "b.txt");
                r.write("a.txt", "a theirs\n");
            },
        );
        assert!(git.merge(&r.dir, "topic", MergeMode::Merge, &n).is_err());
        let c = git.conflict(&r.dir, "a.txt", &n).unwrap();
        assert_eq!(
            (c.kind, c.content),
            (ConflictKind::DeletedByUs, ConflictContent::Whole)
        );
        assert_eq!(
            git.conflict(&r.dir, "b.txt", &n).unwrap().kind,
            ConflictKind::DeletedByThem
        );
        git.resolve_conflict(&r.dir, "a.txt", side, &n).unwrap();
        git.resolve_conflict(&r.dir, "b.txt", side, &n).unwrap();
        assert_eq!(Path::new(&r.dir).join("a.txt").exists(), exists);
        assert_eq!(Path::new(&r.dir).join("b.txt").exists(), !exists);
        assert_eq!(git.status(&r.dir, &n).unwrap().counts().conflicts, 0);
    }
}

#[test]
fn a_merge_is_previewed_without_changing_anything() {
    let git = git_or_skip!();
    let n = never();
    let r = Repo::new();
    r.commit("init", &[("a.txt", "base\n"), ("b.txt", "b\n")]);
    r.git(&["checkout", "-q", "-b", "ahead"]);
    r.commit("ahead", &[("n.txt", "n\n")]);
    r.git(&["checkout", "-q", "-b", "clash", "main"]);
    r.commit("clash 1", &[("a.txt", "clash\n")]);
    r.commit("clash 2", &[("c.txt", "c\n")]);
    r.git(&["checkout", "-q", "main"]);
    r.commit("main", &[("a.txt", "main\n"), ("b.txt", "b2\n")]);
    let head = r.git(&["rev-parse", "HEAD"]);

    let p = git.merge_preview(&r.dir, "clash", &n).unwrap();
    assert_eq!(
        (p.incoming, p.commits.len(), p.fast_forward),
        (2, 2, false),
        "{p:?}"
    );
    assert_eq!(p.files, vec!["a.txt", "c.txt"]);
    if git.detect(&n).unwrap().version.at_least(crate::version::Version {
        major: 2,
        minor: 38,
        patch: 0,
    }) {
        assert_eq!(p.conflicts, Some(vec!["a.txt".to_string()]));
    }
    let clean = git.merge_preview(&r.dir, "ahead", &n).unwrap();
    assert_eq!((clean.incoming, clean.fast_forward), (1, false));
    assert!(clean.conflicts.as_ref().is_none_or(Vec::is_empty), "{clean:?}");
    // Nothing moved, nothing written in the work tree.
    assert_eq!(r.git(&["rev-parse", "HEAD"]), head);
    assert_eq!(git.status(&r.dir, &n).unwrap().entries.len(), 0);
    assert_eq!(
        git.merge_preview(&r.dir, "-x", &n).unwrap_err().code(),
        ErrorCode::GitRefInvalid
    );

    // Up to date, then a fast-forward kept as a merge commit.
    r.git(&["branch", "old", "main~1"]);
    let old = git.merge_preview(&r.dir, "old", &n).unwrap();
    assert_eq!((old.incoming, old.files.len()), (0, 0), "{old:?}");
    r.git(&["checkout", "-q", "-b", "next"]);
    r.commit("next", &[("x.txt", "x\n")]);
    r.git(&["checkout", "-q", "main"]);
    assert!(git.merge_preview(&r.dir, "next", &n).unwrap().fast_forward);
    git.merge(&r.dir, "next", MergeMode::NoFastForward, &n).unwrap();
    let parents = r.git(&["log", "-1", "--format=%P"]);
    assert_eq!(parents.split_whitespace().count(), 2, "{parents}");
}

#[test]
fn a_rebase_is_previewed_then_done() {
    let git = git_or_skip!();
    let n = never();
    let r = Repo::new();
    r.commit("init", &[("a.txt", "base\n"), ("b.txt", "b\n")]);
    r.git(&["checkout", "-q", "-b", "topic"]);
    r.commit("t1", &[("t.txt", "1\n")]);
    r.commit("t2", &[("a.txt", "topic\n")]);
    r.commit("t3", &[("t.txt", "3\n")]);
    r.git(&["branch", "easy", "topic~2"]);
    r.git(&["checkout", "-q", "main"]);
    r.commit("m1", &[("a.txt", "main\n")]);
    r.git(&["checkout", "-q", "topic"]);
    // t1 is on a remote, the others are not.
    r.git(&["update-ref", "refs/remotes/origin/topic", "topic~2"]);
    let head = r.head();
    let refs = r.git(&["for-each-ref"]);
    let foreseen = git
        .detect(&n)
        .unwrap()
        .version
        .at_least(crate::rewrite::REWRITE_VERSION);

    let p = git.rebase_preview(&r.dir, "main", &n).unwrap();
    assert_eq!(
        (p.replayed, p.pushed, p.merges, p.incoming),
        (3, 1, 0, 1),
        "{p:?}"
    );
    let subjects: Vec<&str> = p.commits.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, vec!["t3", "t2", "t1"]);
    assert_eq!(p.incoming_commits[0].subject, "m1");
    assert!(!p.local_changes);
    if foreseen {
        assert_eq!(
            p.forecast,
            RebaseForecast::Stops {
                hash: r.git(&["rev-parse", "topic~1"]),
                files: vec!["a.txt".to_string()],
            }
        );
    }
    // Nothing moved, nothing written in the work tree.
    assert_eq!((r.head(), r.git(&["for-each-ref"])), (head, refs));
    assert_eq!(git.status(&r.dir, &n).unwrap().entries.len(), 0);
    assert_eq!(
        git.rebase_preview(&r.dir, "--exec=x", &n).unwrap_err().code(),
        ErrorCode::GitRefInvalid
    );

    // The commit in conflict is skipped: the others are replayed.
    assert_eq!(
        git.rebase(&r.dir, "main", false, &n).unwrap_err().code(),
        ErrorCode::GitConflict
    );
    git.continue_operation(&r.dir, OperationStep::Skip, &n).unwrap();
    assert_eq!(git.read_state(&r.dir, &n).unwrap().operation, Operation::None);
    assert_eq!(r.git(&["log", "--format=%s"]), "t3\nt1\nm1\ninit");
    assert_eq!(read(&r.dir, "a.txt"), "main\n");
    // Already on top of main.
    assert_eq!(git.rebase_preview(&r.dir, "main", &n).unwrap().incoming, 0);

    // A clean replay, with a change left uncommitted.
    r.git(&["checkout", "-q", "easy"]);
    r.write("b.txt", "local\n");
    let p = git.rebase_preview(&r.dir, "main", &n).unwrap();
    assert!(p.local_changes);
    if foreseen {
        assert_eq!(p.forecast, RebaseForecast::Clean);
    }
    assert_eq!(
        git.rebase(&r.dir, "main", false, &n).unwrap_err().code(),
        ErrorCode::GitDirty
    );
    git.rebase(&r.dir, "main", true, &n).unwrap();
    assert_eq!(r.git(&["log", "--format=%s"]), "t1\nm1\ninit");
    assert_eq!(read(&r.dir, "b.txt"), "local\n");
    r.git(&["checkout", "-q", "--", "b.txt"]);

    // Only a rebase can skip.
    r.commit("e", &[("a.txt", "easy\n")]);
    r.git(&["checkout", "-q", "main"]);
    r.commit("m2", &[("a.txt", "main 2\n")]);
    assert!(git.merge(&r.dir, "easy", MergeMode::Merge, &n).is_err());
    assert_eq!(
        git.continue_operation(&r.dir, OperationStep::Skip, &n)
            .unwrap_err()
            .code(),
        ErrorCode::Conflict
    );
}

#[test]
fn a_rebase_leaves_out_merges_and_changes_already_there() {
    let git = git_or_skip!();
    let n = never();
    let r = Repo::new();
    r.commit("init", &[("a.txt", "a\n")]);
    r.git(&["checkout", "-q", "-b", "side"]);
    r.commit("side", &[("s.txt", "s\n")]);
    r.git(&["checkout", "-q", "-b", "topic", "main"]);
    r.commit("shared", &[("x.txt", "x\n")]);
    let shared = r.head();
    r.git(&["merge", "-q", "--no-ff", "--no-edit", "side"]);
    r.git(&["checkout", "-q", "main"]);
    r.commit("m1", &[("m.txt", "m\n")]);
    r.git(&["cherry-pick", &shared]);
    r.git(&["checkout", "-q", "topic"]);
    let p = git.rebase_preview(&r.dir, "main", &n).unwrap();
    assert_eq!((p.replayed, p.merges), (1, 1), "{p:?}");
    git.rebase(&r.dir, "main", false, &n).unwrap();
    assert_eq!(r.git(&["log", "--format=%s"]), "side\nshared\nm1\ninit");
    // Behind only: the branch just moves forward.
    r.git(&["checkout", "-q", "-b", "old", "main~1"]);
    let p = git.rebase_preview(&r.dir, "main", &n).unwrap();
    assert_eq!((p.replayed, p.incoming), (0, 1));
}

#[test]
fn the_history_of_the_graph_comes_children_first() {
    let git = git_or_skip!();
    let n = never();
    let r = Repo::new();
    r.commit("init", &[("a.txt", "a\n")]);
    r.git(&["checkout", "-q", "-b", "topic"]);
    r.commit("t1", &[("t.txt", "t\n")]);
    r.git(&["checkout", "-q", "main"]);
    r.commit("m1", &[("a.txt", "m\n")]);
    r.git(&["merge", "-q", "--no-ff", "--no-edit", "topic"]);
    r.write("a.txt", "stashed\n");
    r.git(&["stash", "-q"]);
    let options = LogOptions {
        all: true,
        graph: true,
        ..LogOptions::default()
    };
    let commits = git.log(&r.dir, &options, &n).unwrap();
    assert_eq!(commits.len(), 4, "the stash is left out: {commits:?}");
    for (i, c) in commits.iter().enumerate() {
        let later = |p: &String| commits[i + 1..].iter().any(|c| &c.hash == p);
        assert!(c.parents.iter().all(later), "{c:?}");
    }
    let rows = crate::graph(&commits, false);
    assert_eq!(rows.iter().map(crate::GraphRow::width).max(), Some(2));
    assert_eq!(rows[3].from_above.len(), 2);
    // By pages, the same list.
    let page = |skip| {
        let o = LogOptions {
            skip,
            max: 2,
            ..options.clone()
        };
        git.log(&r.dir, &o, &n).unwrap()
    };
    assert_eq!([page(0), page(2)].concat(), commits);
}

#[test]
fn files_are_listed_and_ignored_ones_recognised() {
    let git = git_or_skip!();
    let repo = Repo::new();
    repo.commit(
        "start",
        &[
            (".gitignore", "*.log\nbuild/\n"),
            ("src/é a.rs", "x"),
            ("kept.log.txt", "x"),
        ],
    );
    repo.write("new.txt", "x")
        .write("debug.log", "x")
        .write("build/out.bin", "x");
    assert_eq!(
        git.list_files(&repo.dir, &never()).unwrap(),
        [".gitignore", "kept.log.txt", "new.txt", "src/é a.rs"]
    );
    let ask = |paths: &[&str]| {
        let paths: Vec<String> = paths.iter().map(|p| (*p).to_string()).collect();
        let mut found: Vec<String> = git.ignored(&repo.dir, &paths, &never())?.into_iter().collect();
        found.sort();
        Ok::<_, nexora_core::AppError>(found)
    };
    assert_eq!(
        ask(&["build", "debug.log", "new.txt", "src"]).unwrap(),
        ["build", "debug.log"]
    );
    assert_eq!(ask(&["new.txt"]).unwrap().len(), 0);
    assert_eq!(ask(&[]).unwrap().len(), 0);
    assert_eq!(ask(&["../x"]).unwrap_err().code(), ErrorCode::PathInvalid);
}

#[test]
fn the_history_of_the_branches_chosen_or_of_the_main_line_only() {
    let git = git_or_skip!();
    let n = never();
    let r = Repo::new();
    r.commit("init", &[("a.txt", "a\n")]);
    for branch in ["one", "two"] {
        r.git(&["checkout", "-q", "-b", branch, "main"]);
        r.commit(branch, &[(branch, "x\n")]);
    }
    r.git(&["checkout", "-q", "main"]);
    r.git(&["merge", "-q", "--no-ff", "-m", "merge one", "one"]);
    let subjects = |options: LogOptions| {
        let page = git.log(&r.dir, &options, &n).unwrap();
        let mut subjects: Vec<String> = page.into_iter().map(|c| c.subject).collect();
        subjects.sort();
        subjects
    };
    let chosen = |names: &[&str]| LogOptions {
        references: names.iter().map(ToString::to_string).collect(),
        graph: true,
        ..LogOptions::default()
    };
    assert_eq!(subjects(chosen(&["one", "two"])), ["init", "one", "two"]);
    let main_line = LogOptions {
        first_parent: true,
        ..chosen(&["main"])
    };
    assert_eq!(subjects(main_line), ["init", "merge one"]);
    let refused = |options| git.log(&r.dir, &options, &n).unwrap_err().code();
    assert_eq!(refused(chosen(&["--output=x"])), ErrorCode::GitRefInvalid);
    let many = vec!["main"; crate::MAX_LOG_REFERENCES + 1];
    assert_eq!(refused(chosen(&many)), ErrorCode::InvalidArgument);
}
