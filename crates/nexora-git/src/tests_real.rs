//! Tests with the installed git and a migrated database. Skipped when git
//! is not installed.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use nexora_core::events::names;
use nexora_core::{Bus, CancelToken, ErrorCode, SystemClock, pathguard};
use nexora_db::Db;
use nexora_db::queries::projects::{InsertProjectParams, insert_project};

use crate::exec::{Command, OpKind};
use crate::testgit::{Repo, never, real_git};
use crate::{EntryKind, Git, MIN_VERSION, Priority, Queue, STATUS_CHANGED, StatusChanged, Statuses};

macro_rules! git_or_skip {
    () => {
        match real_git() {
            Some(git) => git,
            None => return,
        }
    };
}

#[test]
fn the_status_of_real_repositories_is_read() {
    let git = git_or_skip!();
    let info = git.detect(&never()).unwrap();
    assert!(
        info.version.at_least(MIN_VERSION) && info.path.is_absolute(),
        "{info:?}"
    );

    let r = Repo::new();
    let empty = git.status(&r.dir, &never()).unwrap();
    assert!(
        empty.head.unborn && empty.head.branch == "main" && empty.is_clean(),
        "{empty:?}"
    );
    assert_eq!(git.last_commit(&r.dir, &never()).unwrap(), None);

    r.commit("init", &[("a b.txt", "a"), ("old.txt", "old\nfile\n")]);
    r.write("a b.txt", "b")
        .write("new.txt", "n")
        .write("dossier/été 日本.txt", "u");
    r.git(&["mv", "old.txt", "renamed.txt"]);
    let s = git.status(&r.dir, &never()).unwrap();
    let c = s.counts();
    assert!(!s.head.unborn && s.head.commit == r.head(), "{s:?}");
    assert_eq!((c.unstaged, c.untracked, c.staged), (1, 2, 1), "{s:?}");
    assert!(
        s.entries
            .iter()
            .any(|e| e.kind == EntryKind::Renamed && e.path == "renamed.txt" && e.orig_path == "old.txt")
    );
    assert!(s.entries.iter().any(|e| e.path == "dossier/été 日本.txt"));
    let last = git.last_commit(&r.dir, &never()).unwrap().unwrap();
    assert_eq!(
        (last.hash.as_str(), last.subject.as_str()),
        (r.head().as_str(), "init")
    );
    assert_eq!(last.author_name, "Test");

    r.git(&["checkout", "-q", "--detach"]);
    let detached = git.status(&r.dir, &never()).unwrap();
    assert!(detached.head.detached && detached.head.branch.is_empty());

    let plain = tempfile::tempdir().unwrap();
    let err = git
        .status(&plain.path().display().to_string(), &never())
        .unwrap_err();
    assert_eq!(err.code(), ErrorCode::GitNotARepo);
}

#[test]
fn ahead_behind_and_conflicts_are_counted() {
    let git = git_or_skip!();
    let remote = Repo::new();
    remote.commit("init", &[("a.txt", "a")]);
    let parent = tempfile::tempdir().unwrap();
    let clone = parent.path().join("clone").display().to_string();
    Repo::at(&parent.path().display().to_string()).git(&["clone", "-q", &remote.dir, &clone]);
    let r = Repo::at(&clone);
    remote.commit("remote change", &[("b.txt", "b")]);
    r.commit("local 1", &[]);
    r.commit("local 2", &[]);
    r.git(&["fetch", "-q", "origin"]);
    let s = git.status(&r.dir, &never()).unwrap();
    assert_eq!(s.upstream, "origin/main");
    let ab = s.ahead_behind.unwrap();
    assert_eq!((ab.ahead, ab.behind), (2, 1));

    // A conflict on c.txt.
    r.commit("base", &[("c.txt", "base\n")]);
    r.git(&["branch", "other"]);
    r.commit("ours", &[("c.txt", "ours\n")]);
    r.git(&["checkout", "-q", "other"]);
    r.commit("theirs", &[("c.txt", "theirs\n")]);
    r.git(&["checkout", "-q", "main"]);
    let merge = git.run(
        &Command::new(OpKind::Read, Some(&r.dir), &["merge", "other"]),
        &never(),
    );
    assert_eq!(merge.unwrap_err().code(), ErrorCode::GitConflict);
    assert_eq!(git.status(&r.dir, &never()).unwrap().counts().conflicts, 1);
}

#[test]
fn a_write_is_refused_while_another_program_holds_the_index() {
    let git = git_or_skip!();
    let r = Repo::new();
    r.commit("init", &[("a.txt", "a")]);
    let lock = std::path::Path::new(&r.dir).join(".git").join("index.lock");
    std::fs::write(&lock, "").unwrap();
    let add = Command::new(OpKind::Write, Some(&r.dir), &["add", "-A"]);
    assert_eq!(
        git.write(&add, &never()).unwrap_err().code(),
        ErrorCode::GitLocked
    );
    std::fs::remove_file(&lock).unwrap();
    git.write(&add, &never()).unwrap();
}

/// Risk R-02: a git command never waits for credentials typed in a
/// terminal. Against a server that asks for them, a network command fails
/// at once with `GIT_AUTH_REQUIRED`, even when an askpass program is set.
#[test]
fn a_network_command_never_waits_for_credentials() {
    let Some(git) = real_git() else { return };
    let mut git = Arc::try_unwrap(git).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let askpass = dir.path().join("askpass.sh");
    std::fs::write(&askpass, "#!/bin/sh\nsleep 30\necho secret\n").unwrap();
    // An inherited askpass program (VS Code sets one in its terminals)
    // must not be run.
    let askpass = askpass.display().to_string();
    git.test_env.push(("GIT_ASKPASS", askpass.clone()));
    git.test_env.push(("SSH_ASKPASS", askpass));

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0; 4096];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(
                b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"test\"\r\n\
                  Content-Length: 0\r\nConnection: close\r\n\r\n",
            );
        }
    });

    let start = Instant::now();
    let url = format!("http://127.0.0.1:{port}/owner/private.git");
    let err = git
        .run(
            &Command::new(OpKind::Network, None, &["ls-remote", &url]),
            &never(),
        )
        .unwrap_err();
    assert_eq!(err.code(), ErrorCode::GitAuthRequired, "{err:?}");
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "git waited {:?}",
        start.elapsed()
    );
}

#[test]
fn another_program_can_be_selected() {
    let git = git_or_skip!();
    git.detect(&never()).unwrap();
    let missing = tempfile::tempdir().unwrap();
    git.set_program(&missing.path().join("missing-git.exe").display().to_string());
    assert_eq!(
        git.detect(&never()).unwrap_err().code(),
        ErrorCode::GitNotInstalled
    );
    git.set_program("");
    git.detect(&never()).unwrap();
}

struct Fixture {
    db: Arc<Db>,
    bus: Bus,
    _dir: tempfile::TempDir,
}

fn open_db() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::open(&dir.path().join("nexora.db")).unwrap());
    nexora_db::migrate::migrate(&db, &dir.path().join("backups"), SystemTime::now()).unwrap();
    Fixture {
        db,
        bus: Bus::new(Arc::new(SystemClock)),
        _dir: dir,
    }
}

impl Fixture {
    fn insert(&self, id: &str, path: &str, favorite: bool) {
        let params = InsertProjectParams {
            id: id.into(),
            name: id.into(),
            path: path.into(),
            path_key: pathguard::key(std::path::Path::new(path)),
            source: "manual".into(),
            is_git: 1,
            created_at: 1,
            updated_at: 1,
        };
        self.db
            .write(|tx| {
                insert_project(tx, &params).map_err(nexora_db::err)?;
                tx.execute(
                    "INSERT INTO git_repositories (id, project_id, kind, git_dir) VALUES (?, ?, 'repository', ?)",
                    [format!("r-{id}"), id.to_string(), format!("{path}/.git")],
                )
                .map_err(nexora_db::err)?;
                tx.execute(
                    "UPDATE projects SET is_favorite = ? WHERE id = ?",
                    (i64::from(favorite), id),
                )
                .map_err(nexora_db::err)
            })
            .unwrap();
    }

    fn statuses(&self, git: Arc<Git>) -> Statuses {
        Statuses::new(git, self.db.clone(), self.bus.clone(), Arc::new(SystemClock))
    }

    /// Branch, ahead, unborn, staged, unstaged, untracked, checked, error.
    #[allow(clippy::type_complexity, reason = "one row of a test")]
    fn saved(
        &self,
        id: &str,
    ) -> (
        Option<String>,
        Option<i64>,
        i64,
        i64,
        i64,
        i64,
        Option<i64>,
        Option<String>,
    ) {
        self.db
            .read(|c| {
                c.query_row(
                    "SELECT head_branch, ahead, is_unborn, staged_count, unstaged_count, untracked_count, \
                     status_checked_at, status_error FROM git_repositories WHERE project_id = ?",
                    [id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                            r.get(7)?,
                        ))
                    },
                )
                .map_err(nexora_db::err)
            })
            .unwrap()
    }

    fn last_commit(&self, id: &str) -> (Option<i64>, Option<String>) {
        self.db
            .read(|c| {
                c.query_row(
                    "SELECT last_commit_at, last_commit_subject FROM git_repositories WHERE project_id = ?",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(nexora_db::err)
            })
            .unwrap()
    }
}

#[test]
fn every_status_is_saved_with_its_error() {
    let git = git_or_skip!();
    let f = open_db();
    let events = f.bus.subscribe(names(&[STATUS_CHANGED]), 16);
    let r = Repo::new();
    r.write("a.txt", "a").git(&["add", "."]);
    r.write("b.txt", "b");
    let plain = tempfile::tempdir().unwrap();
    let plain_dir = plain.path().display().to_string();
    f.insert("p1", &r.dir, false);
    f.insert("p2", &plain_dir, false);

    let s = f.statuses(git);
    let last = std::sync::Mutex::new((0, 0));
    s.refresh_all(2, &never(), &|done, total| *last.lock().unwrap() = (done, total))
        .unwrap();
    assert_eq!(*last.lock().unwrap(), (2, 2));

    let (branch, ahead, unborn, staged, _, untracked, checked, error) = f.saved("p1");
    assert_eq!(branch.as_deref(), Some("main"));
    assert_eq!((ahead, unborn, staged, untracked), (None, 1, 1, 1));
    assert!(checked.is_some() && error.is_none());
    let failed = f.saved("p2");
    assert_eq!(failed.7.as_deref(), Some("GIT_NOT_A_REPO"));
    assert!(failed.6.is_some());

    let event = events.recv_timeout(Duration::from_secs(2)).unwrap();
    let mut ids = event.payload::<StatusChanged>().unwrap().project_ids.clone();
    ids.sort();
    assert_eq!(ids, ["p1", "p2"]);

    // A successful read clears the saved error and reads the last commit.
    let p2 = Repo::at(&plain_dir);
    p2.git(&["init", "-q", "--initial-branch=main"]);
    p2.commit("first", &[("x.txt", "x")]);
    s.read("p2", &never()).unwrap();
    let after = f.saved("p2");
    assert!(after.7.is_none() && after.0.as_deref() == Some("main"));
    let (at, subject) = f.last_commit("p2");
    assert!(at.is_some_and(|ms| ms % 1000 == 0 && ms > 1_700_000_000_000));
    assert_eq!(subject.as_deref(), Some("first"));
    assert_eq!(
        s.read("unknown", &never()).unwrap_err().code(),
        ErrorCode::NotFound
    );

    let cancelled = CancelToken::new();
    cancelled.cancel();
    assert_eq!(
        s.refresh_all(2, &cancelled, &|_, _| {}).unwrap_err().code(),
        ErrorCode::Cancelled
    );
}

#[test]
fn the_queue_reads_the_most_urgent_first() {
    let f = open_db();
    let git = Arc::new(Git::new(Arc::new(nexora_process::Runner::new())));
    let q = Queue::new(Arc::new(f.statuses(git)), 1);
    q.request(Priority::Rest, &["rest1", "rest2"]);
    q.request(Priority::Favorite, &["fav"]);
    q.request(Priority::Visible, &["rest2"]); // raised
    q.request(Priority::Rest, &["fav"]); // never lowered
    q.request(Priority::Active, &["active"]);
    let order: Vec<String> = std::iter::from_fn(|| q.next().map(|(id, _)| id)).collect();
    assert_eq!(order, ["active", "rest2", "fav", "rest1"]);
    // A repository asked for while it is read is read again afterwards.
    q.request(Priority::Visible, &["active"]);
    assert_eq!(q.pending(), 0);
}

#[test]
fn the_queue_reads_in_the_background_and_announces() {
    let git = git_or_skip!();
    let f = open_db();
    let events = f.bus.subscribe(names(&[STATUS_CHANGED]), 16);
    let r = Repo::new();
    r.commit("init", &[("a.txt", "a")]);
    f.insert("p1", &r.dir, true);
    let q = Arc::new(Queue::new(Arc::new(f.statuses(git)), 2));
    let cancel = CancelToken::new();
    let worker = {
        let (q, cancel) = (q.clone(), cancel.clone());
        std::thread::spawn(move || q.run(&cancel))
    };
    q.request_all().unwrap();
    let event = events.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(event.payload::<StatusChanged>().unwrap().project_ids, ["p1"]);
    assert_eq!(f.saved("p1").0.as_deref(), Some("main"));
    cancel.cancel();
    worker.join().unwrap();
}

#[test]
fn the_commits_of_the_user_are_counted_by_day() {
    let git = git_or_skip!();
    let r = Repo::new();
    assert_eq!(git.branch_tips(&r.dir, &never()).unwrap(), "");
    for (day, email) in [
        ("2026-03-01", "test@example.com"),
        ("2026-03-01", "other@example.com"),
        ("2026-03-02", "test@example.com"),
    ] {
        r.git(&[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "x",
            &format!("--date={day}T12:00:00"),
            &format!("--author=A <{email}>"),
        ]);
    }
    let main = git.branch_tips(&r.dir, &never()).unwrap();
    // A commit only on another branch counts, and moves the tips.
    r.git(&["switch", "-q", "-c", "other"]);
    r.git(&[
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "y",
        "--date=2026-03-02T13:00:00",
    ]);
    assert_ne!(git.branch_tips(&r.dir, &never()).unwrap(), main);
    let mine = ["test@example.com".to_string()];
    let days = git.activity(&r.dir, 3650, (&mine, &[]), &never()).unwrap();
    let first = nexora_core::clock::days_from_civil(2026, 3, 1);
    assert_eq!(days.into_iter().collect::<Vec<_>>(), [(first, 1), (first + 1, 2)]);
}
