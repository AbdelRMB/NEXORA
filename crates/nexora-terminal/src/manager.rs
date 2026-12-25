//! Starts the terminal sessions and keeps them until they are closed or the
//! application ends.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use nexora_core::{AppError, Bus, Clock, ErrorCode, EventName, Id, pathguard};
use nexora_process::pty::PtyCmd;

use crate::session::{Origin, Session, Start, TermSize};
use crate::shells::{CustomShell, Detector, Shell};

/// A session started. Payload: [`SessionEvent`].
pub const SESSION_STARTED: EventName = EventName::new("terminal.sessionStarted");
/// A shell ended. Payload: [`SessionEvent`] with its exit code.
pub const SESSION_EXITED: EventName = EventName::new("terminal.sessionExited");
/// A session was closed. Payload: [`SessionEvent`].
pub const SESSION_CLOSED: EventName = EventName::new("terminal.sessionClosed");

/// A command ended in a shell that tells of its commands.
pub const COMMAND_ENDED: EventName = EventName::new("terminal.commandEnded");

/// Payload of [`COMMAND_ENDED`]. What was typed after the name of the
/// program stays in the terminal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandEnded {
    /// The session.
    pub id: String,
    /// Its project, if any.
    pub project_id: String,
    /// The program.
    pub program: String,
    /// The exit code, when the shell gives one.
    pub exit: Option<i32>,
    /// How long it ran, in milliseconds.
    pub duration: i64,
}

/// Payload of the session events.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionEvent {
    /// The session.
    pub id: String,
    /// Its project, if any.
    pub project_id: String,
    /// The exit code ([`SESSION_EXITED`] only).
    pub exit_code: Option<i32>,
}

/// Most sessions open at once, whatever the settings say.
pub const MAX_SESSIONS: usize = 100;
/// Lines of history kept per megabyte of the `terminal.scrollbackMB`
/// setting.
pub const LINES_PER_MB: usize = 5000;

/// Limits of the sessions, from the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Most sessions open at once.
    pub sessions: usize,
    /// Megabytes of output kept per session.
    pub scrollback_mb: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            sessions: 50,
            scrollback_mb: 2,
        }
    }
}

/// A terminal to open.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// The shell; empty starts the default one.
    pub shell_id: String,
    /// The folder; `None` is the user's home.
    pub dir: Option<PathBuf>,
    /// Initial size.
    pub cols: u16,
    /// Initial size.
    pub rows: u16,
    /// Added after the arguments of the shell (profile).
    pub args: Vec<String>,
    /// Added to the environment (profile, never secrets).
    pub env: BTreeMap<String, String>,
    /// Name of the tab; empty uses the title of the shell.
    pub name: String,
    /// Where it comes from.
    pub origin: Origin,
    /// Typed once the shell started (a startup command the user approved).
    pub startup: String,
    /// Run by the shell instead of an interactive session when the shell
    /// can (PowerShell, Git Bash): the terminal ends with its exit code;
    /// typed otherwise. Only commands the user approved.
    pub command: String,
    /// Output of an earlier terminal, shown before the shell's own
    /// (restoration).
    pub restored: Vec<u8>,
}

/// A path clicked in a terminal, resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathTarget {
    /// The clean absolute path.
    pub path: PathBuf,
    /// It is a folder.
    pub is_dir: bool,
    /// The folder the terminal started in (to open the editor there).
    pub folder: PathBuf,
}

type Provider<T> = Box<dyn Fn() -> T + Send + Sync>;
type ProjectEnv = Box<dyn Fn(&str) -> Vec<(String, String)> + Send + Sync>;

/// The terminal sessions.
pub struct Manager {
    detector: Detector,
    bus: Bus,
    clock: Arc<dyn Clock>,
    custom: Provider<CustomShell>,
    default_shell: Provider<String>,
    limits: Provider<Limits>,
    home: Provider<Option<PathBuf>>,
    /// The variables of a project, given to its terminals and never kept.
    project_env: ProjectEnv,
    /// The scripts of the shell integration, when it is on.
    integration: Provider<Option<PathBuf>>,
    shells: Mutex<Option<Vec<Shell>>>,
    sessions: Arc<Mutex<Vec<Arc<Session>>>>,
}

impl std::fmt::Debug for Manager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Manager").finish_non_exhaustive()
    }
}

impl Manager {
    /// A manager; the settings are read through the providers each time.
    #[must_use]
    pub fn new(detector: Detector, bus: Bus, clock: Arc<dyn Clock>) -> Self {
        Self {
            detector,
            bus,
            clock,
            custom: Box::new(CustomShell::default),
            default_shell: Box::new(String::new),
            limits: Box::new(Limits::default),
            home: Box::new(|| std::env::var_os("USERPROFILE").map(PathBuf::from)),
            project_env: Box::new(|_| Vec::new()),
            integration: Box::new(|| None),
            shells: Mutex::new(None),
            sessions: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Where the custom shell comes from.
    #[must_use]
    pub fn with_custom(mut self, f: impl Fn() -> CustomShell + Send + Sync + 'static) -> Self {
        self.custom = Box::new(f);
        self
    }

    /// Where the chosen default shell comes from (empty: detected).
    #[must_use]
    pub fn with_default_shell(mut self, f: impl Fn() -> String + Send + Sync + 'static) -> Self {
        self.default_shell = Box::new(f);
        self
    }

    /// Where the limits come from.
    #[must_use]
    pub fn with_limits(mut self, f: impl Fn() -> Limits + Send + Sync + 'static) -> Self {
        self.limits = Box::new(f);
        self
    }

    /// Where the home folder comes from.
    #[must_use]
    pub fn with_home(mut self, f: impl Fn() -> Option<PathBuf> + Send + Sync + 'static) -> Self {
        self.home = Box::new(f);
        self
    }

    /// The folder of the scripts of the shell integration; `None`: off.
    #[must_use]
    pub fn with_integration(mut self, f: impl Fn() -> Option<PathBuf> + Send + Sync + 'static) -> Self {
        self.integration = Box::new(f);
        self
    }

    /// Where the variables of a project come from (its default profile):
    /// added to the environment of its terminals, before those of the
    /// terminal profile, and never kept with the session.
    #[must_use]
    pub fn with_project_env(
        mut self,
        f: impl Fn(&str) -> Vec<(String, String)> + Send + Sync + 'static,
    ) -> Self {
        self.project_env = Box::new(f);
        self
    }

    /// Detects the shells again and returns them; the shell chosen in the
    /// settings is the default one when it can be used.
    pub fn shells(&self) -> Vec<Shell> {
        let mut shells = self.detector.detect(&(self.custom)());
        let chosen = (self.default_shell)();
        if !chosen.is_empty() && shells.iter().any(|s| s.id == chosen && s.error.is_none()) {
            for s in &mut shells {
                s.default = s.id == chosen;
            }
        }
        *self.shells.lock().unwrap_or_else(PoisonError::into_inner) = Some(shells.clone());
        shells
    }

    fn shell(&self, id: &str) -> Result<Shell, AppError> {
        let known = self.shells.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let shells = known.unwrap_or_else(|| self.shells());
        let found = if id.is_empty() {
            shells.iter().find(|s| s.default).or_else(|| shells.first())
        } else {
            shells.iter().find(|s| s.id == id)
        };
        let shell = found.cloned().ok_or_else(|| {
            AppError::new(if shells.is_empty() {
                ErrorCode::UnsupportedPlatform
            } else {
                ErrorCode::NotFound
            })
            .param("shell", id)
        })?;
        if let Some(code) = shell.error {
            return Err(AppError::new(code).param("path", shell.path.display().to_string()));
        }
        Ok(shell)
    }

    /// Opens a terminal. Only detected shells (and the custom shell of the
    /// settings) can start; commands run only when the user approved them
    /// (checked by the caller).
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` (shell), `PATH_*`, `TERMINAL_LIMIT_REACHED`,
    /// `INVALID_ARGUMENT`, `PROCESS_*`, `UNSUPPORTED_PLATFORM`.
    pub fn open(&self, options: &Options) -> Result<Arc<Session>, AppError> {
        let shell = self.shell(&options.shell_id)?;
        let dir = match &options.dir {
            Some(d) => d.clone(),
            None => (self.home)().ok_or_else(|| AppError::new(ErrorCode::PathNotFound))?,
        };
        let dir = pathguard::clean(&dir.to_string_lossy())?;
        if !dir.is_dir() {
            return Err(AppError::new(ErrorCode::PathNotFound).param("path", dir.display().to_string()));
        }
        let limits = (self.limits)();
        let limit = limits.sessions.clamp(1, MAX_SESSIONS);
        if self.open_count() >= limit {
            return Err(AppError::new(ErrorCode::TerminalLimitReached).param("limit", limit.to_string()));
        }
        let mut args = shell.args.clone();
        let mut startup = options.startup.clone();
        let mut origin = options.origin.clone();
        if !options.command.is_empty() {
            if let Some(run) = shell.kind.run_args(&options.command) {
                args = run;
                origin.runs_command = true;
            } else {
                startup.clone_from(&options.command);
            }
        }
        // A profile with its own arguments is started as it asks.
        let start = (!origin.runs_command && options.args.is_empty())
            .then(&self.integration)
            .flatten()
            .and_then(|scripts| crate::integration::arguments(&shell, &scripts));
        let integrated = start.is_some();
        let told = start.map_or_default(|start| {
            args = start.args;
            start.env
        });
        args.extend(options.args.iter().cloned());
        let (cols, rows) = (options.cols, options.rows);
        let mut env = full_screen_env(|k| std::env::var_os(k).is_some());
        if !origin.project_id.is_empty() {
            env.extend((self.project_env)(&origin.project_id));
        }
        env.extend(options.env.clone());
        env.extend(told);
        let pty = PtyCmd {
            program: shell.path.clone(),
            args: args.into_iter().map(Into::into).collect(),
            dir: dir.clone(),
            env,
            cols,
            rows,
        }
        .start()?;
        let scrollback = limits.scrollback_mb.clamp(1, 16);
        let start = Start {
            id: Id::new().as_str().to_string(),
            shell,
            dir,
            created_at: nexora_core::clock::unix_millis(self.clock.now()),
            origin,
            name: options.name.clone(),
            size: TermSize { cols, rows },
            scrollback_lines: scrollback * LINES_PER_MB,
            history_bytes: scrollback << 20,
            restored: options.restored.clone(),
        };
        let bus = self.bus.clone();
        let session = Session::new(start, pty, move |s, code| {
            bus.publish(
                SESSION_EXITED,
                SessionEvent {
                    id: s.id.clone(),
                    project_id: s.origin.project_id.clone(),
                    exit_code: Some(code),
                },
            );
        });
        if integrated {
            session.set_tells();
        }
        self.follow_commands(&session);
        if !startup.trim().is_empty() {
            session.write(format!("{}\r", startup.trim_end()).as_bytes())?;
        }
        self.sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(session.clone());
        tracing::info!(session = %session.id, shell = %session.shell.id, "terminal started");
        self.bus.publish(SESSION_STARTED, Self::event(&session));
        Ok(session)
    }

    fn event(s: &Session) -> SessionEvent {
        SessionEvent {
            id: s.id.clone(),
            project_id: s.origin.project_id.clone(),
            exit_code: None,
        }
    }

    fn open_count(&self) -> usize {
        self.sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|s| s.exit_code().is_none())
            .count()
    }

    /// The sessions, oldest first.
    #[must_use]
    pub fn list(&self) -> Vec<Arc<Session>> {
        self.sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// A session.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`.
    pub fn get(&self, id: &str) -> Result<Arc<Session>, AppError> {
        self.sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|s| s.id == id)
            .cloned()
            .ok_or_else(|| AppError::new(ErrorCode::NotFound).param("session", id))
    }

    /// Closes a session: its shell and every program it started end. The
    /// view asks for a confirmation first when a program runs.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`.
    pub fn close(&self, id: &str) -> Result<(), AppError> {
        let session = {
            let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
            let index = sessions
                .iter()
                .position(|s| s.id == id)
                .ok_or_else(|| AppError::new(ErrorCode::NotFound).param("session", id))?;
            sessions.remove(index)
        };
        session.close();
        self.bus.publish(SESSION_CLOSED, Self::event(&session));
        Ok(())
    }

    /// Announces the commands that end in `session`.
    fn follow_commands(&self, session: &Session) {
        let bus = self.bus.clone();
        let (id, project_id) = (session.id.clone(), session.origin.project_id.clone());
        session.on_command(move |c| {
            let ended = CommandEnded {
                id: id.clone(),
                project_id: project_id.clone(),
                program: c.program(),
                exit: c.exit,
                duration: c.duration().unwrap_or(0),
            };
            bus.publish(COMMAND_ENDED, ended);
        });
    }

    /// Closes every session (the application ends).
    pub fn close_all(&self) {
        let sessions = std::mem::take(&mut *self.sessions.lock().unwrap_or_else(PoisonError::into_inner));
        for s in sessions {
            s.close();
        }
    }

    /// Resolves a path printed in a terminal: a relative path is taken
    /// from the folder of the shell (the one it started in, when it does
    /// not tell). Nothing is run: the
    /// path must exist, and is never given to a shell.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` (session), `INVALID_ARGUMENT`, `PATH_*`.
    pub fn resolve_path(&self, id: &str, path: &str) -> Result<PathTarget, AppError> {
        let session = self.get(id)?;
        if path.is_empty() || path.len() > 32767 {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "path"));
        }
        let raw = Path::new(path);
        let full = if raw.is_absolute() {
            raw.to_path_buf()
        } else {
            session.folder().join(raw)
        };
        let clean = pathguard::clean(&full.to_string_lossy())?;
        let meta = std::fs::metadata(&clean).map_err(|e| {
            AppError::new(ErrorCode::PathNotFound)
                .param("path", clean.display().to_string())
                .with_cause(e)
        })?;
        Ok(PathTarget {
            is_dir: meta.is_dir(),
            path: clean,
            folder: session.dir.clone(),
        })
    }
}

/// Claude Code drawn in full screen, its input fixed at the bottom and its
/// conversation scrolled by the wheel. Without this it goes back to its
/// classic display after a launch cut short, as when NEXORA restarts. What
/// the user set (`is_set`) is kept.
fn full_screen_env(is_set: impl Fn(&str) -> bool) -> BTreeMap<String, String> {
    const FULL_SCREEN: &str = "CLAUDE_CODE_NO_FLICKER";
    let chosen = is_set(FULL_SCREEN) || is_set("CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN");
    (!chosen)
        .then(|| (FULL_SCREEN.to_string(), "1".to_string()))
        .into_iter()
        .collect()
}

#[cfg(test)]
#[cfg(windows)]
mod tests {
    use std::time::Duration;

    use nexora_core::SystemClock;

    use super::*;
    use crate::shells::System;

    fn manager(limit: usize) -> Manager {
        let sys = System {
            getenv: Box::new(|k| std::env::var(k).unwrap_or_default()),
            look_path: Box::new(|_| None),
            wsl: Box::new(Vec::new),
        };
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        Manager::new(Detector::new(sys), Bus::new(clock.clone()), clock)
            .with_default_shell(|| "cmd".into())
            .with_limits(move || Limits {
                sessions: limit,
                scrollback_mb: 1,
            })
    }

    fn options(command: &str) -> Options {
        Options {
            dir: Some(std::env::temp_dir()),
            cols: 80,
            rows: 24,
            command: command.into(),
            ..Options::default()
        }
    }

    #[test]
    fn sessions_open_up_to_the_limit_and_close() {
        let m = manager(1);
        assert!(m.shells().iter().any(|s| s.id == "cmd" && s.default));
        let s = m.open(&options("")).unwrap();
        assert_eq!(s.shell.id, "cmd");
        let full = m.open(&options("")).unwrap_err();
        assert_eq!(full.code(), ErrorCode::TerminalLimitReached);
        assert_eq!(m.get(&s.id).unwrap().id, s.id);
        m.close(&s.id).unwrap();
        assert!(m.list().is_empty());
        assert_eq!(m.get(&s.id).unwrap_err().code(), ErrorCode::NotFound);
        assert_eq!(m.close("nope").unwrap_err().code(), ErrorCode::NotFound);
        let missing = m
            .open(&Options {
                dir: Some(std::env::temp_dir().join("nexora-no-such-folder")),
                ..options("")
            })
            .unwrap_err();
        assert_eq!(missing.code(), ErrorCode::PathNotFound);
        m.close_all();
    }

    #[test]
    fn claude_code_is_in_full_screen_unless_the_user_chose() {
        assert_eq!(full_screen_env(|_| false)["CLAUDE_CODE_NO_FLICKER"], "1");
        for set in ["CLAUDE_CODE_NO_FLICKER", "CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN"] {
            assert!(full_screen_env(|k| k == set).is_empty(), "{set}");
        }
    }

    #[test]
    fn a_typed_command_runs_and_clicked_paths_resolve() {
        let m = manager(5);
        let s = m.open(&options("exit 7")).unwrap();
        assert!(!s.origin.runs_command, "cmd gets the command typed");
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while s.exit_code().is_none() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(s.exit_code(), Some(7));
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "x").unwrap();
        let t = m.open(&Options {
            dir: Some(dir.path().to_path_buf()),
            ..options("")
        });
        let t = t.unwrap();
        let target = m.resolve_path(&t.id, "a.txt").unwrap();
        assert!(!target.is_dir && target.path.ends_with("a.txt"));
        assert_eq!(
            m.resolve_path(&t.id, "missing.txt").unwrap_err().code(),
            ErrorCode::PathNotFound
        );
        m.close_all();
    }

    /// Runs a failing then a succeeding command in `shell`, with its
    /// integration, and checks what the terminal learnt.
    fn told_by(shell: &str, fails: &str, folder_of: &str) {
        let scripts = tempfile::tempdir().unwrap();
        crate::integration::write_scripts(scripts.path()).unwrap();
        let folder = scripts.path().to_path_buf();
        let bus = Bus::default();
        let detector = Detector::new(System::real(Arc::new(nexora_process::Runner::new())));
        let m = Manager::new(detector, bus.clone(), Arc::new(SystemClock))
            .with_integration(move || Some(folder.clone()));
        if !m.shells().iter().any(|s| s.id == shell) {
            // Not installed on this computer.
            return;
        }
        let events = bus.subscribe(nexora_core::events::names(&[COMMAND_ENDED]), 16);
        let session = m
            .open(&Options {
                shell_id: shell.into(),
                dir: Some(scripts.path().to_path_buf()),
                cols: 100,
                rows: 30,
                startup: fails.into(),
                ..Options::default()
            })
            .unwrap();
        let screen = || -> String {
            let term = session.term().lock();
            term.renderable_content().display_iter.map(|c| c.c).collect()
        };
        let next = || {
            let event = events
                .recv_timeout(Duration::from_secs(40))
                .unwrap_or_else(|e| panic!("{e:?}: {} {:?}", screen(), session.commands()));
            event.payload::<CommandEnded>().unwrap().clone()
        };
        let failed = next();
        assert_eq!(failed.exit, Some(3), "{:?}", session.commands());
        session.write(b"cd /\r").unwrap();
        assert_eq!(next().exit, Some(0));
        session.write(b"echo done\r").unwrap();
        let ended = next();
        assert_eq!((ended.program.as_str(), ended.exit), ("echo", Some(0)));
        let texts: Vec<String> = session.commands().into_iter().map(|c| c.text).collect();
        assert_eq!(texts, [fails, "cd /", "echo done"], "{}", screen());
        let now = session.folder().to_string_lossy().replace('\\', "/");
        assert!(now.to_lowercase().starts_with(folder_of), "{now}");
        let asked = session.in_question();
        assert!(asked.contains("echo done\ndone"), "{asked}");
        assert!(!asked.contains("cd /"), "only the last command: {asked}");
        assert!(session.show_command(0));
        session.close();
    }

    #[test]
    fn powershell_tells_of_its_commands() {
        told_by("powershell", "cmd /c exit 3", "c:/");
        told_by("pwsh", "cmd /c exit 3", "c:/");
    }

    #[test]
    fn git_bash_tells_of_its_commands() {
        told_by("gitbash", "(exit 3)", "c:/");
    }
}
