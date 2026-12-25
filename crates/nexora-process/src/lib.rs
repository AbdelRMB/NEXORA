//! Safe execution of external programs.
//!
//! There is no shell: the program is resolved to an absolute path and its
//! arguments are passed separately. Callers put `--` before any path coming
//! from the user and validate Git references. On Windows the program gets no
//! console window and starts suspended inside a Job Object: cancellation,
//! timeout and the end of the command kill its whole process tree.

mod output;
pub mod pty;
mod session;

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use nexora_core::pathguard;
use nexora_core::{AppError, CancelToken, ErrorCode};

pub use output::{Encoding, Output, Stream};
pub use session::{Reader, Session};

/// Longest time a command may run when none is given.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);
/// Most bytes kept per output stream when no limit is given.
pub const DEFAULT_MAX_OUTPUT: usize = 16 << 20;

/// Environment variables kept by [`Cmd::clean_env`].
const MINIMAL_ENV: &[&str] = &[
    "PATH",
    "PATHEXT",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "TEMP",
    "TMP",
    "TMPDIR",
    "HOME",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "LANG",
    "LC_ALL",
    "USER",
    "USERNAME",
    "LOGNAME",
    "SHELL",
];

type LineHandler = Box<dyn FnMut(Stream, &str) + Send>;

/// A program to run.
pub struct Cmd {
    program: String,
    args: Vec<OsString>,
    dir: Option<String>,
    env: Vec<(String, String)>,
    clean_env: bool,
    stdin: Option<Vec<u8>>,
    timeout: Option<Duration>,
    max_output: usize,
    encoding: Encoding,
    on_line: Option<LineHandler>,
    category: Option<String>,
    cancel: Option<CancelToken>,
}

impl std::fmt::Debug for Cmd {
    /// The program and the number of arguments only: arguments may contain
    /// user data.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cmd")
            .field("program", &self.program)
            .field("args", &self.args.len())
            .finish_non_exhaustive()
    }
}

impl Cmd {
    /// `program`: a bare name searched in `PATH` (never in the current
    /// folder) or an absolute path.
    #[must_use]
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            dir: None,
            env: Vec::new(),
            clean_env: false,
            stdin: None,
            timeout: Some(DEFAULT_TIMEOUT),
            max_output: DEFAULT_MAX_OUTPUT,
            encoding: Encoding::Utf8,
            on_line: None,
            category: None,
            cancel: None,
        }
    }

    /// Adds an argument, passed as is (no shell parsing).
    #[must_use]
    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    /// Adds arguments, passed as they are.
    #[must_use]
    pub fn args<I: IntoIterator<Item = S>, S: Into<OsString>>(mut self, args: I) -> Self {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    /// Working folder, checked by `pathguard`.
    #[must_use]
    pub fn dir(mut self, dir: impl Into<String>) -> Self {
        self.dir = Some(dir.into());
        self
    }

    /// Adds a variable to the environment.
    #[must_use]
    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    /// Starts from a minimal environment (`PATH`, system and user folders)
    /// instead of the inherited one.
    #[must_use]
    pub fn clean_env(mut self) -> Self {
        self.clean_env = true;
        self
    }

    /// Bytes written to the standard input, which is then closed.
    #[must_use]
    pub fn stdin(mut self, data: impl Into<Vec<u8>>) -> Self {
        self.stdin = Some(data.into());
        self
    }

    /// Longest run time ([`DEFAULT_TIMEOUT`] when not set).
    #[must_use]
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// No time limit (cancellation still works).
    #[must_use]
    pub fn no_timeout(mut self) -> Self {
        self.timeout = None;
        self
    }

    /// Most bytes kept per stream; beyond, the command is stopped.
    #[must_use]
    pub fn max_output(mut self, bytes: usize) -> Self {
        self.max_output = bytes;
        self
    }

    /// Character encoding of the output.
    #[must_use]
    pub fn encoding(mut self, encoding: Encoding) -> Self {
        self.encoding = encoding;
        self
    }

    /// Receives each output line as soon as it is read (UTF-8 output only),
    /// one call at a time. The output is still kept in the [`Output`].
    #[must_use]
    pub fn on_line(mut self, handler: impl FnMut(Stream, &str) + Send + 'static) -> Self {
        self.on_line = Some(Box::new(handler));
        self
    }

    /// Limits how many commands of the same kind run at once
    /// ([`Runner::set_limit`]).
    #[must_use]
    pub fn category(mut self, category: impl Into<String>) -> Self {
        self.category = Some(category.into());
        self
    }

    /// Stops the command (and its process tree) when `token` is cancelled.
    #[must_use]
    pub fn cancel(mut self, token: CancelToken) -> Self {
        self.cancel = Some(token);
        self
    }
}

/// A failed command: the error, and the output when the program ran.
#[derive(Debug)]
pub struct RunError {
    /// What went wrong.
    pub error: AppError,
    /// What the program wrote before failing, when it ran.
    pub output: Option<Output>,
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.error.fmt(f)
    }
}

impl std::error::Error for RunError {}

impl From<AppError> for RunError {
    fn from(error: AppError) -> Self {
        Self { error, output: None }
    }
}

impl From<RunError> for AppError {
    fn from(e: RunError) -> Self {
        e.error
    }
}

/// A counting semaphore that gives up when the command is cancelled.
#[derive(Debug)]
struct Limit {
    running: Mutex<usize>,
    max: usize,
    freed: Condvar,
}

struct Permit(Arc<Limit>);

impl Drop for Permit {
    fn drop(&mut self) {
        *self.0.running.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        self.0.freed.notify_one();
    }
}

impl Limit {
    fn acquire(self: &Arc<Self>, cancel: Option<&CancelToken>) -> Result<Permit, AppError> {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        while *running >= self.max {
            if cancel.is_some_and(CancelToken::is_cancelled) {
                return Err(AppError::new(ErrorCode::Cancelled));
            }
            running = self
                .freed
                .wait_timeout(running, Duration::from_millis(50))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        *running += 1;
        Ok(Permit(self.clone()))
    }
}

/// Runs external programs safely. Safe for concurrent use.
#[derive(Debug, Default)]
pub struct Runner {
    paths: Mutex<HashMap<String, PathBuf>>,
    limits: Mutex<HashMap<String, Arc<Limit>>>,
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// Extensions of programs that run without a shell. Batch files (`.bat`,
/// `.cmd`) are refused: Windows runs them through `cmd.exe`, which would
/// interpret their arguments.
fn runnable(path: &Path) -> bool {
    !cfg!(windows)
        || path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("com"))
}

/// Searches `name` in the folders of `path_var`, skipping relative folders:
/// the current folder is never searched.
fn look_path_in(name: &str, path_var: &str) -> Option<PathBuf> {
    let candidates: Vec<String> = if cfg!(windows) && Path::new(name).extension().is_none() {
        vec![format!("{name}.exe"), format!("{name}.com")]
    } else {
        vec![name.to_string()]
    };
    std::env::split_paths(path_var)
        .filter(|dir| dir.is_absolute())
        .flat_map(|dir| candidates.iter().map(move |c| dir.join(c)))
        .find(|p| p.is_file() && runnable(p))
}

impl Runner {
    /// A runner without limits.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Allows at most `max` commands of `category` at once.
    pub fn set_limit(&self, category: &str, max: usize) {
        let limit = Arc::new(Limit {
            running: Mutex::new(0),
            max: max.max(1),
            freed: Condvar::new(),
        });
        self.limits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(category.to_string(), limit);
    }

    /// Forgets the resolved program paths (after a setting points to another
    /// executable).
    pub fn reset_cache(&self) {
        self.paths.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }

    /// Resolves `program` to an absolute path, cached.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (empty, or a relative path with folders),
    /// `PROCESS_NOT_FOUND`, and the errors of `pathguard::clean`.
    pub fn look_path(&self, program: &str) -> Result<PathBuf, AppError> {
        let invalid = || AppError::new(ErrorCode::InvalidArgument).param("field", "program");
        if program.is_empty() {
            return Err(invalid());
        }
        if let Some(cached) = self
            .paths
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(program)
        {
            return Ok(cached.clone());
        }
        let resolved = if Path::new(program).is_absolute() {
            let cleaned = pathguard::clean(program)?;
            if !cleaned.is_file() || !runnable(&cleaned) {
                return Err(AppError::new(ErrorCode::ProcessNotFound).param("program", file_name(&cleaned)));
            }
            cleaned
        } else {
            if program.contains(['/', '\\']) {
                return Err(invalid());
            }
            let path_var = std::env::var("PATH").unwrap_or_default();
            look_path_in(program, &path_var)
                .ok_or_else(|| AppError::new(ErrorCode::ProcessNotFound).param("program", program))?
        };
        self.paths
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(program.to_string(), resolved.clone());
        Ok(resolved)
    }

    /// Runs the command and waits for it. A non-zero exit code gives a
    /// `PROCESS_FAILED` error that carries the output.
    ///
    /// # Errors
    ///
    /// The errors of [`Runner::look_path`] and `pathguard::clean`,
    /// `PROCESS_FAILED` (parameter `exitCode` for a non-zero exit),
    /// `PROCESS_TIMEOUT`, `PROCESS_OUTPUT_TOO_LARGE`, `CANCELLED`.
    pub fn run(&self, mut cmd: Cmd) -> Result<Output, RunError> {
        let path = self.look_path(&cmd.program)?;
        let program = file_name(&path);
        let dir = cmd.dir.as_deref().map(pathguard::clean).transpose()?;
        let limit = cmd.category.as_ref().and_then(|c| {
            self.limits
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(c)
                .cloned()
        });
        let _permit = limit.map(|l| l.acquire(cmd.cancel.as_ref())).transpose()?;

        let mut command = build_command(&cmd, &path, dir.as_deref());

        let failed = |e: std::io::Error| {
            AppError::new(ErrorCode::ProcessFailed)
                .param("program", program.as_str())
                .with_cause(e)
        };
        let started = Instant::now();
        let mut child = command.spawn().map_err(failed)?;
        let tree = match confine(&child) {
            Ok(tree) => tree,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(AppError::new(ErrorCode::ProcessFailed)
                    .param("program", program.as_str())
                    .with_cause(e)
                    .into());
            }
        };

        if let (Some(data), Some(mut stdin)) = (cmd.stdin.take(), child.stdin.take()) {
            std::thread::spawn(move || {
                let _ = stdin.write_all(&data);
            });
        }
        let overflow = Arc::new(AtomicBool::new(false));
        let lines = cmd
            .on_line
            .take()
            .filter(|_| cmd.encoding == Encoding::Utf8)
            .map(|h| Arc::new(Mutex::new(h)));
        let readers = [
            (
                child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
                Stream::Stdout,
            ),
            (
                child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
                Stream::Stderr,
            ),
        ]
        .map(|(pipe, stream)| {
            let overflow = overflow.clone();
            let lines = lines.clone();
            let max = cmd.max_output;
            std::thread::spawn(move || output::capture(pipe, stream, max, &overflow, lines.as_ref()))
        });

        let (done_tx, done_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = done_tx.send(child.wait());
        });
        let deadline = cmd.timeout.map(|t| started + t);
        let (status, mut stopped) = supervise(&done_rx, &tree, &overflow, cmd.cancel.as_ref(), deadline);
        // Closing the job kills any process left (a grandchild that would
        // keep the output pipes open).
        drop(tree);
        let [stdout, stderr] = readers.map(|r| r.join().unwrap_or_default());
        let output = Output {
            exit_code: status.and_then(|s| s.code()).unwrap_or(-1),
            stdout,
            stderr,
            encoding: cmd.encoding,
            duration: started.elapsed(),
        };
        if overflow.load(Ordering::Acquire) {
            stopped = Some(ErrorCode::ProcessOutputTooLarge);
        }
        let error = match stopped {
            Some(ErrorCode::Cancelled) => Some(AppError::new(ErrorCode::Cancelled)),
            Some(code) => Some(AppError::new(code).param("program", program.as_str())),
            None if output.exit_code != 0 => Some(
                AppError::new(ErrorCode::ProcessFailed)
                    .param("program", program.as_str())
                    .param("exitCode", output.exit_code.to_string()),
            ),
            None => None,
        };
        match error {
            Some(error) => Err(RunError {
                error,
                output: Some(output),
            }),
            None => Ok(output),
        }
    }

    /// Starts a program that keeps running on its own (an editor, the file
    /// explorer): not waited for, not in a Job Object (closing NEXORA does
    /// not close it), without console. `program` must be the absolute path
    /// of an executable (`.exe` on Windows).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `PROCESS_NOT_FOUND`, `PROCESS_FAILED`, and the
    /// errors of `pathguard::clean` for `dir`.
    pub fn launch(&self, program: &Path, args: &[OsString], dir: Option<&str>) -> Result<(), AppError> {
        let invalid = || AppError::new(ErrorCode::InvalidArgument).param("field", "program");
        if !program.is_absolute() {
            return Err(invalid());
        }
        if cfg!(windows) && !program.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
            return Err(invalid());
        }
        if !program.is_file() {
            return Err(AppError::new(ErrorCode::ProcessNotFound).param("program", file_name(program)));
        }
        let mut command = Command::new(program);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(dir) = dir {
            command.current_dir(pathguard::clean(dir)?);
        }
        // ELECTRON_RUN_AS_NODE makes VS Code run as a plain Node.js.
        command.env_remove("ELECTRON_RUN_AS_NODE");
        detach(&mut command);
        command.spawn().map(drop).map_err(|e| {
            AppError::new(ErrorCode::ProcessFailed)
                .param("program", file_name(program))
                .with_cause(e)
        })
    }
}

impl Runner {
    /// Starts an installer (`.exe`) with switches only (`/S`, `/UPDATE`),
    /// through the shell so that Windows asks for elevation when the
    /// installer needs it. Not waited for, not attached to NEXORA.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (a relative path, not an `.exe`, an argument that
    /// is not a plain switch), `PROCESS_NOT_FOUND`, `CANCELLED` (elevation
    /// refused), `PROCESS_FAILED`.
    pub fn launch_installer(&self, program: &Path, switches: &[&str]) -> Result<(), AppError> {
        let invalid = |field: &str| AppError::new(ErrorCode::InvalidArgument).param("field", field);
        if !program.is_absolute() || !program.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
            return Err(invalid("program"));
        }
        if !switches.iter().all(|s| is_switch(s)) {
            return Err(invalid("args"));
        }
        if !program.is_file() {
            return Err(AppError::new(ErrorCode::ProcessNotFound).param("program", file_name(program)));
        }
        nexora_platform::shell::shell_start(program, &switches.join(" "))
    }
}

/// A plain installer switch: `/` then letters, digits, `=` or `_`, nothing
/// the shell could split or interpret.
fn is_switch(arg: &str) -> bool {
    arg.strip_prefix('/').is_some_and(|rest| {
        !rest.is_empty()
            && rest
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '=' || c == '_')
    })
}

/// The command of `cmd`: separate arguments, piped output, environment.
fn build_command(cmd: &Cmd, path: &Path, dir: Option<&Path>) -> Command {
    let mut command = Command::new(path);
    command
        .args(&cmd.args)
        .stdin(if cmd.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    if cmd.clean_env {
        command.env_clear();
        for name in MINIMAL_ENV {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
    }
    command.envs(cmd.env.iter().map(|(k, v)| (k, v)));
    hide_and_suspend(&mut command);
    command
}

/// Waits for the end of the process; stops its tree on overflow,
/// cancellation or timeout, and reports why.
fn supervise(
    done: &std::sync::mpsc::Receiver<std::io::Result<std::process::ExitStatus>>,
    tree: &Tree,
    overflow: &AtomicBool,
    cancel: Option<&CancelToken>,
    deadline: Option<Instant>,
) -> (Option<std::process::ExitStatus>, Option<ErrorCode>) {
    let mut stopped: Option<ErrorCode> = None;
    let status = loop {
        match done.recv_timeout(Duration::from_millis(20)) {
            Ok(status) => break status.ok(),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break None,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        }
        if stopped.is_some() {
            continue;
        }
        stopped = if overflow.load(Ordering::Acquire) {
            Some(ErrorCode::ProcessOutputTooLarge)
        } else if cancel.is_some_and(CancelToken::is_cancelled) {
            Some(ErrorCode::Cancelled)
        } else if deadline.is_some_and(|d| Instant::now() >= d) {
            Some(ErrorCode::ProcessTimeout)
        } else {
            None
        };
        if stopped.is_some() {
            kill_tree(tree);
        }
    };
    (status, stopped)
}

#[cfg(windows)]
type Tree = nexora_platform::procs::Job;
#[cfg(not(windows))]
type Tree = ();

#[cfg(windows)]
fn hide_and_suspend(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_SUSPENDED: u32 = 0x4;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
}

#[cfg(not(windows))]
fn hide_and_suspend(_: &mut Command) {}

#[cfg(windows)]
fn confine(child: &std::process::Child) -> Result<Tree, AppError> {
    let job = nexora_platform::procs::Job::kill_on_close()?;
    job.assign_and_resume(child)?;
    Ok(job)
}

#[cfg(not(windows))]
fn confine(_: &std::process::Child) -> Result<Tree, AppError> {
    Ok(())
}

#[cfg(windows)]
fn kill_tree(tree: &Tree) {
    tree.terminate();
}

#[cfg(not(windows))]
fn kill_tree(_: &Tree) {}

#[cfg(windows)]
fn detach(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x8;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
    command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
}

#[cfg(not(windows))]
fn detach(_: &mut Command) {}

#[cfg(test)]
mod tests;
