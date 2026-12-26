//! The git executor: detection, options, environment, error codes.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use nexora_core::{AppError, CancelToken, ErrorCode, pathguard};
use nexora_process::{Cmd, Encoding, Output, Runner, Stream};

use crate::guard::safe_options;
use crate::lock::{RepoLocks, index_locked};
use crate::version::{MIN_VERSION, Version, parse_version};

/// The [`Runner`] category of git commands: the composition root bounds
/// how many run at once ([`Runner::set_limit`]).
pub const PROCESS_CATEGORY: &str = "git";

/// Longest run of a local command.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// Longest run of a command that talks to a remote.
const NETWORK_TIMEOUT: Duration = Duration::from_mins(5);

/// Kind of a command: it selects the options, the environment and the
/// timeout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpKind {
    /// Never changes the repository: no optional lock is taken and
    /// credential helpers never prompt.
    Read,
    /// Changes the repository locally.
    Write,
    /// Talks to a remote: the Git Credential Manager may show its own
    /// window, never a terminal prompt.
    Network,
}

/// Receives the lines git prints on its standard error (progress of a
/// network command), credentials of URLs removed.
#[derive(Clone)]
pub struct Progress(Arc<dyn Fn(&str) + Send + Sync>);

impl Progress {
    /// A progress receiver.
    pub fn new(f: impl Fn(&str) + Send + Sync + 'static) -> Self {
        Self(Arc::new(f))
    }
}

impl std::fmt::Debug for Progress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Progress")
    }
}

/// One git invocation.
#[allow(clippy::struct_excessive_bools, reason = "independent options of a command")]
#[derive(Debug)]
pub(crate) struct Command {
    pub kind: OpKind,
    /// Repository folder, passed with `-C`.
    pub dir: Option<String>,
    /// Subcommand and its options, built by this crate.
    pub args: Vec<String>,
    /// User paths, always placed after `--` and read literally.
    pub paths: Option<Vec<String>>,
    /// Most bytes kept per output stream (0: the runner default).
    pub max_output: usize,
    /// Bytes written to the standard input (a message, a list of paths).
    pub stdin: Option<Vec<u8>>,
    /// Exit codes other than 0 that are not failures (`git diff
    /// --no-index` exits with 1 when the files differ).
    pub exit_ok: &'static [i32],
    /// Binary standard output.
    pub raw: bool,
    /// Receives the lines of the standard error as they come.
    pub progress: Option<Progress>,
    /// Every path is literal (`*`, `:(exclude)`…): set for the commands
    /// that receive user paths on the standard input.
    pub literal: bool,
    /// Git may open an editor (merge, rebase, continue): it keeps the
    /// message git prepared instead.
    pub editor: bool,
    /// Nobody asked for this command: no hook runs, and the programs named
    /// by the repository are turned off as for a read.
    pub background: bool,
}

impl Command {
    pub fn new(kind: OpKind, dir: Option<&str>, args: &[&str]) -> Self {
        Self {
            kind,
            dir: dir.map(str::to_string),
            args: args.iter().map(|a| (*a).to_string()).collect(),
            paths: None,
            max_output: 0,
            stdin: None,
            exit_ok: &[],
            raw: false,
            progress: None,
            literal: false,
            editor: false,
            background: false,
        }
    }

    /// Adds arguments built at run time (validated values).
    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    /// User paths, placed after `--`.
    pub fn paths<S: AsRef<str>>(mut self, paths: &[S]) -> Self {
        self.paths = Some(paths.iter().map(|p| p.as_ref().to_string()).collect());
        self
    }

    pub fn stdin(mut self, data: impl Into<Vec<u8>>) -> Self {
        self.stdin = Some(data.into());
        self
    }

    pub fn exit_ok(mut self, codes: &'static [i32]) -> Self {
        self.exit_ok = codes;
        self
    }

    pub fn max_output(mut self, bytes: usize) -> Self {
        self.max_output = bytes;
        self
    }

    /// Keeps the messages git prepares instead of opening an editor.
    pub fn editor(mut self) -> Self {
        self.editor = true;
        self
    }

    /// Started by the application itself (see [`Command::background`]).
    pub fn background(mut self) -> Self {
        self.background = true;
        self
    }

    pub fn raw(mut self) -> Self {
        self.raw = true;
        self
    }

    pub fn progress(mut self, progress: Option<&Progress>) -> Self {
        self.progress = progress.cloned();
        self
    }

    /// User paths given on the standard input, NUL-separated, read
    /// literally (no command line limit).
    pub fn pathspec_stdin(mut self, paths: &[String]) -> Self {
        self.args.push("--pathspec-from-file=-".into());
        self.args.push("--pathspec-file-nul".into());
        self.stdin = Some(paths.join("\0").into_bytes());
        self.literal = true;
        self
    }
}

/// The git installation used by the application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    /// Absolute path of the executable.
    pub path: PathBuf,
    /// Its version.
    pub version: Version,
}

#[derive(Debug)]
struct State {
    program: String,
    detected: Option<Info>,
}

/// Runs the git command line installed on the computer. It never uses a
/// shell: arguments are passed separately, user paths follow `--` and
/// reference names are validated first. Safe for concurrent use.
#[derive(Debug)]
pub struct Git {
    runner: Arc<Runner>,
    state: Mutex<State>,
    locks: RepoLocks,
    /// Moves a file to the recycle bin (replaced in tests).
    pub(crate) trash: fn(&Path) -> Result<(), AppError>,
    /// Variables set before those of [`environment`] (isolated configuration).
    #[cfg(test)]
    pub(crate) test_env: Vec<(&'static str, String)>,
}

impl Git {
    /// A `Git` that runs the `git` found in the `PATH`.
    #[must_use]
    pub fn new(runner: Arc<Runner>) -> Self {
        Self {
            runner,
            state: Mutex::new(State {
                program: "git".to_string(),
                detected: None,
            }),
            locks: RepoLocks::default(),
            trash: nexora_platform::shell::move_to_trash,
            #[cfg(test)]
            test_env: Vec::new(),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Selects the git to run: empty for the git found in the `PATH`, or an
    /// absolute path. The installation is detected again on next use.
    pub fn set_program(&self, path: &str) {
        self.state().program = if path.is_empty() { "git" } else { path }.to_string();
        self.reset();
    }

    /// Forgets the detected installation (after git was installed or
    /// updated, or the program path changed).
    pub fn reset(&self) {
        self.state().detected = None;
        self.runner.reset_cache();
    }

    /// Finds git and checks its version. The result is kept until
    /// [`Git::reset`].
    ///
    /// # Errors
    ///
    /// `GIT_NOT_INSTALLED` (parameter `minimum`), `GIT_VERSION_UNSUPPORTED`
    /// (parameters `version` and `minimum`), and the errors of the runner.
    pub fn detect(&self, cancel: &CancelToken) -> Result<Info, AppError> {
        let program = {
            let state = self.state();
            if let Some(info) = &state.detected {
                return Ok(info.clone());
            }
            state.program.clone()
        };
        let minimum = MIN_VERSION.to_string();
        let path = self.runner.look_path(&program).map_err(|e| {
            if e.code() == ErrorCode::ProcessNotFound {
                AppError::new(ErrorCode::GitNotInstalled)
                    .param("minimum", minimum.as_str())
                    .with_cause(e)
            } else {
                e
            }
        })?;
        let mut cmd = Cmd::new(path.to_string_lossy())
            .arg("--version")
            .timeout(READ_TIMEOUT)
            .category(PROCESS_CATEGORY)
            .cancel(cancel.clone());
        #[cfg(test)]
        for (k, v) in &self.test_env {
            cmd = cmd.env(*k, v.as_str());
        }
        for (k, v) in environment(OpKind::Read) {
            cmd = cmd.env(k, v);
        }
        let output = self.runner.run(cmd)?;
        let text = output.stdout_text();
        let version = parse_version(&text).ok_or_else(|| {
            AppError::new(ErrorCode::GitNotInstalled)
                .param("minimum", minimum.as_str())
                .with_cause(format!("unexpected version output {text:?}"))
        })?;
        if !version.at_least(MIN_VERSION) {
            return Err(AppError::new(ErrorCode::GitVersionUnsupported)
                .param("version", version.to_string())
                .param("minimum", minimum));
        }
        let info = Info { path, version };
        self.state().detected = Some(info.clone());
        Ok(info)
    }

    /// Runs `c` with an installation of git that was checked first.
    pub(crate) fn run(&self, c: &Command, cancel: &CancelToken) -> Result<Output, AppError> {
        let info = self.detect(cancel)?;
        let dir = c
            .dir
            .as_deref()
            .map(|d| pathguard::clean(d).map(|p| p.to_string_lossy().into_owned()))
            .transpose()?;
        // Options of git itself: before everything else.
        let guard = self.guard(c, cancel)?;
        let mut cmd = Cmd::new(info.path.to_string_lossy())
            .args(guard)
            .args(argv(c, dir.as_deref()))
            .timeout(timeout(c.kind))
            .category(PROCESS_CATEGORY)
            .cancel(cancel.clone());
        #[cfg(test)]
        for (k, v) in &self.test_env {
            cmd = cmd.env(*k, v.as_str());
        }
        for (k, v) in environment(c.kind) {
            cmd = cmd.env(k, v);
        }
        if c.literal || c.paths.is_some() {
            cmd = cmd.env("GIT_LITERAL_PATHSPECS", "1");
        }
        if c.editor {
            // Run by the shell of Git: keeps the message git prepared.
            cmd = cmd.env("GIT_EDITOR", "true").env("GIT_SEQUENCE_EDITOR", "true");
        }
        if c.max_output > 0 {
            cmd = cmd.max_output(c.max_output);
        }
        if let Some(data) = &c.stdin {
            cmd = cmd.stdin(data.clone());
        }
        if c.raw {
            cmd = cmd.encoding(Encoding::Raw);
        }
        if let Some(progress) = c.progress.clone() {
            cmd = cmd.on_line(move |stream, line| {
                if stream == Stream::Stderr {
                    (progress.0)(&redact(line));
                }
            });
        }
        match self.runner.run(cmd) {
            Ok(output) => Ok(output),
            Err(e) => match e.output {
                Some(output)
                    if e.error.code() == ErrorCode::ProcessFailed
                        && c.exit_ok.contains(&output.exit_code) =>
                {
                    Ok(output)
                }
                output => Err(classify(e.error, output.as_ref())),
            },
        }
    }

    /// Runs a command that changes the repository at `c.dir`, after the
    /// other writes of the same repository (reads never wait). A lock left
    /// by another program is reported as `GIT_LOCKED` before git is even
    /// started.
    /// Waits for the other writes of the repository at `dir`.
    pub(crate) fn lock_repository(
        &self,
        dir: &str,
        cancel: &CancelToken,
    ) -> Result<crate::lock::RepoGuard<'_>, AppError> {
        self.locks.lock(dir, cancel)
    }

    pub(crate) fn write(&self, c: &Command, cancel: &CancelToken) -> Result<Output, AppError> {
        let dir = c.dir.as_deref().unwrap_or_default();
        let _guard = self.locks.lock(dir, cancel)?;
        if !dir.is_empty() && index_locked(Path::new(dir)) {
            return Err(AppError::new(ErrorCode::GitLocked));
        }
        self.run(c, cancel)
    }
}

/// Options placed before the subcommand of every invocation.
fn global_args(kind: OpKind, dir: Option<&str>) -> Vec<String> {
    let mut args: Vec<String> = ["--no-pager", "-c", "core.quotepath=false", "-c", "color.ui=false"]
        .map(String::from)
        .to_vec();
    if kind == OpKind::Read {
        // `core.fsmonitor` may name a program of the repository.
        args.extend(["--no-optional-locks", "-c", "core.fsmonitor="].map(String::from));
    }
    if let Some(dir) = dir {
        args.push("-C".into());
        args.push(dir.into());
    }
    args
}

/// Variables added to the inherited environment.
pub(crate) fn environment(kind: OpKind) -> Vec<(&'static str, &'static str)> {
    let mut env = vec![
        ("GIT_TERMINAL_PROMPT", "0"),
        // No program may ask for credentials either: an inherited
        // GIT_ASKPASS (VS Code sets one in its terminals) or SSH_ASKPASS
        // would wait for an answer typed elsewhere. An empty value turns
        // them off, and also wins over core.askPass. Credentials come from
        // the credential helper (Git Credential Manager) only.
        ("GIT_ASKPASS", ""),
        ("SSH_ASKPASS", ""),
        ("SSH_ASKPASS_REQUIRE", "never"),
        // Messages are parsed: they must not be translated.
        ("LC_ALL", "C"),
    ];
    match kind {
        OpKind::Read => {
            env.push(("GIT_OPTIONAL_LOCKS", "0"));
            env.push(("GCM_INTERACTIVE", "never"));
        }
        OpKind::Network => env.push(("GCM_INTERACTIVE", "auto")),
        OpKind::Write => env.push(("GCM_INTERACTIVE", "never")),
    }
    env
}

pub(crate) fn timeout(kind: OpKind) -> Duration {
    if kind == OpKind::Network {
        NETWORK_TIMEOUT
    } else {
        READ_TIMEOUT
    }
}

/// The full argument list of `c`; `dir` must already be clean.
pub(crate) fn argv(c: &Command, dir: Option<&str>) -> Vec<String> {
    let mut args = global_args(c.kind, dir);
    if c.background {
        for off in [
            "core.fsmonitor=",
            "core.hooksPath=/dev/null",
            "gc.auto=0",
            "maintenance.auto=false",
        ] {
            args.extend(["-c", off].map(String::from));
        }
    }
    let (at, safe) = if c.kind == OpKind::Read {
        safe_options(&c.args)
    } else {
        (0, &[][..])
    };
    args.extend(c.args[..at].iter().cloned());
    args.extend(safe.iter().map(|a| (*a).to_string()));
    args.extend(c.args[at..].iter().cloned());
    if let Some(paths) = &c.paths {
        args.push("--".into());
        args.extend(paths.iter().cloned());
    }
    args
}

/// Git messages (`LC_ALL=C`, lower case) and their codes. Order matters:
/// authentication failures are followed by a generic "could not read from
/// remote repository".
const STDERR_RULES: &[(ErrorCode, &[&str])] = &[
    (ErrorCode::GitDubiousOwnership, &["detected dubious ownership"]),
    (
        ErrorCode::GitIdentityMissing,
        &[
            "please tell me who you are",
            "unable to auto-detect email address",
        ],
    ),
    (
        ErrorCode::GitDirty,
        &[
            "your local changes to the following files would be overwritten",
            "please commit your changes or stash them",
            "you have unstaged changes",
            "your index contains uncommitted changes",
        ],
    ),
    (
        ErrorCode::GitNothingToCommit,
        &[
            "nothing to commit",
            "no changes added to commit",
            "nothing added to commit",
        ],
    ),
    (
        ErrorCode::GitNoUpstream,
        &[
            "has no upstream branch",
            "no upstream configured",
            "there is no tracking information",
        ],
    ),
    (
        ErrorCode::GitDiverged,
        &[
            "not possible to fast-forward",
            "diverging branches",
            "need to specify how to reconcile",
        ],
    ),
    (ErrorCode::GitNotARepo, &["not a git repository"]),
    (
        ErrorCode::GitLocked,
        &[".lock': file exists", "another git process seems to be running"],
    ),
    (
        ErrorCode::GitConflict,
        &[
            "needs merge",
            "you need to resolve your current index first",
            "would be overwritten by merge",
            "merge conflict",
            "conflict (",
        ],
    ),
    (
        ErrorCode::GitAuthRequired,
        &[
            "authentication failed",
            "could not read username",
            "could not read password",
            "permission denied (publickey",
            "terminal prompts disabled",
            "invalid username or password",
        ],
    ),
    (
        ErrorCode::GitNonFastForward,
        &["non-fast-forward", "fetch first", "updates were rejected"],
    ),
    // Before the network: over SSH, git adds "could not read from remote
    // repository".
    (
        ErrorCode::GitRemoteNotFound,
        &[
            "repository not found",
            "project you were looking for could not be found",
            "does not appear to be a git repository",
        ],
    ),
    (
        ErrorCode::GitNetwork,
        &[
            "could not resolve host",
            "unable to access",
            "connection timed out",
            "connection refused",
            "could not read from remote repository",
            "failed to connect",
        ],
    ),
];

/// Turns a failed git command into a stable error code, from what it
/// printed. Timeouts, cancellations and oversized outputs keep their code.
pub(crate) fn classify(error: AppError, output: Option<&Output>) -> AppError {
    if error.code() != ErrorCode::ProcessFailed {
        return error;
    }
    let (stdout, stderr) = output.map_or_else(Default::default, |o| (o.stdout_text(), o.stderr_text()));
    // Most messages are on the standard error; "nothing to commit" is on
    // the standard output.
    let text = format!("{stderr}\n{stdout}").to_lowercase();
    let code = STDERR_RULES
        .iter()
        .find(|(_, patterns)| patterns.iter().any(|p| text.contains(p)))
        .map_or(ErrorCode::GitFailed, |(code, _)| *code);
    AppError::new(code)
        .param("output", printed(&stdout, &stderr))
        .with_cause(error)
}

/// Most bytes of git output kept in an error.
const MAX_OUTPUT_PARAM: usize = 4000;

/// What git printed (hooks included), credentials of URLs removed, for an
/// error shown to the user.
pub(crate) fn printed(stdout: &str, stderr: &str) -> String {
    let mut out = stderr.trim().to_string();
    let stdout = stdout.trim();
    if !stdout.is_empty() && !out.contains(stdout) {
        out = format!("{stdout}\n{out}").trim().to_string();
    }
    let out = redact(&out);
    if out.len() <= MAX_OUTPUT_PARAM {
        return out;
    }
    let mut start = out.len() - MAX_OUTPUT_PARAM;
    while !out.is_char_boundary(start) {
        start += 1;
    }
    format!("…{}", &out[start..])
}

fn is_scheme_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-')
}

/// Removes the credentials written in URLs (`https://user:token@host`
/// becomes `https://***@host`).
#[must_use]
pub fn redact(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let (mut copied, mut from) = (0, 0);
    while let Some(found) = s[from..].find("://") {
        let sep = from + found;
        let after = sep + 3;
        from = after;
        // A scheme: scheme characters, one of them a letter.
        let scheme = bytes[..sep]
            .iter()
            .rev()
            .take_while(|b| is_scheme_char(**b))
            .any(u8::is_ascii_alphabetic);
        if !scheme {
            continue;
        }
        let Some(end) = s[after..]
            .find(|c: char| c == '/' || c == '@' || c.is_whitespace())
            .map(|e| after + e)
        else {
            continue;
        };
        if end > after && bytes[end] == b'@' {
            out.push_str(&s[copied..after]);
            out.push_str("***@");
            copied = end + 1;
            from = end + 1;
        }
    }
    out.push_str(&s[copied..]);
    out
}
