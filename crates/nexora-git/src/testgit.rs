//! Test helpers: real repositories in temporary folders, with an isolated
//! configuration.

use std::path::Path;
use std::sync::Arc;

use nexora_core::CancelToken;
use nexora_process::{Cmd, Runner};

use crate::exec::Git;

/// Where the user's configuration is replaced by nothing.
const NULL_FILE: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };

/// Variables that make git ignore the user's configuration.
pub fn env() -> Vec<(&'static str, String)> {
    [
        ("GIT_CONFIG_GLOBAL", NULL_FILE),
        ("GIT_CONFIG_SYSTEM", NULL_FILE),
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_TERMINAL_PROMPT", "0"),
        ("GIT_AUTHOR_NAME", "Test"),
        ("GIT_AUTHOR_EMAIL", "test@example.com"),
        ("GIT_COMMITTER_NAME", "Test"),
        ("GIT_COMMITTER_EMAIL", "test@example.com"),
        ("LC_ALL", "C"),
    ]
    .map(|(k, v)| (k, v.to_string()))
    .to_vec()
}

/// Whether git is installed.
pub fn available() -> bool {
    Runner::new().look_path("git").is_ok()
}

/// A `Git` that runs the installed git with an isolated configuration, or
/// `None` (the test is then skipped) when git is not installed.
pub fn real_git() -> Option<Arc<Git>> {
    if !available() {
        return None;
    }
    let mut git = Git::new(Arc::new(Runner::new()));
    git.test_env = env();
    Some(Arc::new(git))
}

/// A repository in a temporary folder.
pub struct Repo {
    pub dir: String,
    _temp: Option<tempfile::TempDir>,
    ticks: std::cell::Cell<i64>,
}

impl Repo {
    /// An empty repository on branch `main`.
    pub fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let repo = Self {
            dir: temp.path().display().to_string(),
            _temp: Some(temp),
            ticks: std::cell::Cell::new(0),
        };
        repo.git(&["init", "-q", "--initial-branch=main"]);
        repo
    }

    /// A repository for an existing folder.
    pub fn at(dir: &str) -> Self {
        Self {
            dir: dir.to_string(),
            _temp: None,
            ticks: std::cell::Cell::new(0),
        }
    }

    /// Runs git in the repository and returns its trimmed output; panics
    /// when git fails.
    pub fn git(&self, args: &[&str]) -> String {
        let tick = self.ticks.get() + 1;
        self.ticks.set(tick);
        let date = format!("{} +0000", 1_700_000_000 + tick * 60);
        let mut cmd = Cmd::new("git")
            .arg("-C")
            .arg(&self.dir)
            .args(args.iter().copied())
            .env("GIT_AUTHOR_DATE", date.as_str())
            .env("GIT_COMMITTER_DATE", date.as_str());
        for (k, v) in env() {
            cmd = cmd.env(k, v);
        }
        match Runner::new().run(cmd) {
            Ok(out) => out.stdout_text().trim().to_string(),
            Err(e) => panic!(
                "git {args:?}: {e} {}",
                e.output
                    .as_ref()
                    .map_or_else(String::new, nexora_process::Output::stderr_text)
            ),
        }
    }

    /// Writes a file of the working tree.
    pub fn write(&self, path: &str, content: &str) -> &Self {
        let file = Path::new(&self.dir).join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
        self
    }

    /// Writes the files, stages everything and commits.
    pub fn commit(&self, message: &str, files: &[(&str, &str)]) -> &Self {
        for (path, content) in files {
            self.write(path, content);
        }
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", message]);
        self
    }

    /// The commit of `HEAD`.
    pub fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"])
    }
}

/// A token that is never cancelled.
pub fn never() -> CancelToken {
    CancelToken::new()
}
