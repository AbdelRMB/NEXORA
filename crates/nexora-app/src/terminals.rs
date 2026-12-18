//! The terminal actions of the application: open a profile, run a saved or
//! detected command (only with the approval of the user), record the runs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nexora_core::{AppError, ErrorCode, pathguard};
use nexora_projects::{ActivityKind, Repository};
use nexora_terminal::store::{self, Command, HistoryEntry, Profile, SavedSession, Store};
use nexora_terminal::suggest::{self, Suggestion};
use nexora_terminal::{Manager, Options, Origin};

/// What to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Runnable {
    /// A saved command, by identifier.
    Saved(String),
    /// A command found in the project files (approved at each run).
    Detected(Suggestion),
}

/// A run the user asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunRequest {
    /// What to run.
    pub what: Runnable,
    /// The project shown; empty: none.
    pub project_id: String,
    /// The user approved it now (consent dialog).
    pub approve: bool,
    /// "Run and don't ask again" (saved commands only).
    pub remember: bool,
}

/// A command ready to run: in a new terminal with `options`, or typed in
/// the active one.
#[derive(Clone, Debug)]
pub struct Prepared {
    /// The command (with its identifier when saved).
    pub command: Command,
    /// A new terminal that runs it.
    pub options: Options,
}

/// The terminal actions.
#[derive(Clone, Debug)]
pub struct TerminalService {
    store: Arc<Store>,
    manager: Arc<Manager>,
    projects: Arc<Repository>,
}

impl TerminalService {
    /// The service.
    #[must_use]
    pub fn new(store: Arc<Store>, manager: Arc<Manager>, projects: Arc<Repository>) -> Self {
        Self {
            store,
            manager,
            projects,
        }
    }

    /// The profiles, commands, history and layout.
    #[must_use]
    pub fn store(&self) -> &Arc<Store> {
        &self.store
    }

    /// The folder of a project; `None` without one.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (bad identifier), `NOT_FOUND`.
    pub fn project_dir(&self, project_id: &str) -> Result<Option<PathBuf>, AppError> {
        if project_id.is_empty() {
            return Ok(None);
        }
        nexora_core::Id::parse(project_id)?;
        Ok(Some(PathBuf::from(self.projects.get(project_id)?.path)))
    }

    /// Records that a terminal was opened in a project.
    pub fn record_opened(&self, project_id: &str, shell: &str) {
        if project_id.is_empty() {
            return;
        }
        let params = BTreeMap::from([("shell".to_string(), shell.to_string())]);
        if let Err(e) = self
            .projects
            .record_activity(project_id, ActivityKind::Terminal, &params)
        {
            tracing::debug!(error = %e, "terminal activity not recorded");
        }
    }

    /// The options of a terminal opened with a profile in a project; the
    /// startup command is typed only when approved as it is.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT` (profile of another project, bad
    /// folder or arguments), the errors of `pathguard`.
    pub fn profile_options(&self, profile_id: &str, project_id: &str) -> Result<Options, AppError> {
        let profile = self.store.profile(profile_id)?;
        let dir = self.project_dir(project_id)?;
        let mut options = Options {
            origin: Origin {
                project_id: project_id.to_string(),
                ..Origin::default()
            },
            ..Options::default()
        };
        apply_profile(&profile, project_id, dir.as_deref(), &mut options)?;
        if profile.approved {
            options.startup = profile.startup;
        }
        Ok(options)
    }

    /// Checks the approval of a run and gives the terminal that runs it.
    /// A saved command runs when approved now or earlier for the same
    /// text; a detected command only when approved now.
    ///
    /// # Errors
    ///
    /// `TERMINAL_CONSENT_REQUIRED`, `NOT_FOUND`, `INVALID_ARGUMENT`.
    pub fn prepare(&self, req: &RunRequest) -> Result<Prepared, AppError> {
        let command = match &req.what {
            Runnable::Saved(id) => {
                let c = self.store.command(id)?;
                if !c.project_id.is_empty() && c.project_id != req.project_id {
                    return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "projectId"));
                }
                if !c.approved && !req.approve {
                    return Err(AppError::new(ErrorCode::TerminalConsentRequired));
                }
                if req.approve && req.remember {
                    self.store.approve_command(&c.id)?;
                }
                c
            }
            Runnable::Detected(s) => {
                if !req.approve {
                    return Err(AppError::new(ErrorCode::TerminalConsentRequired));
                }
                store::check_command(&s.command)?;
                store::check_relative_dir(&s.dir)?;
                Command {
                    name: s.name.clone(),
                    command: s.command.clone(),
                    dir: s.dir.clone(),
                    ..Command::default()
                }
            }
        };
        let options = self.command_options(&command, &req.project_id)?;
        Ok(Prepared { command, options })
    }

    /// The new terminal of a command: its profile, the project folder (or
    /// its subfolder), named after it, running it.
    fn command_options(&self, c: &Command, project_id: &str) -> Result<Options, AppError> {
        let project = self.project_dir(project_id)?;
        let mut options = Options {
            dir: project.clone(),
            name: c.name.clone(),
            command: c.command.clone(),
            origin: Origin {
                project_id: project_id.to_string(),
                command_id: c.id.clone(),
                ..Origin::default()
            },
            ..Options::default()
        };
        if !c.profile_id.is_empty() {
            let profile = self.store.profile(&c.profile_id)?;
            apply_profile(&profile, project_id, project.as_deref(), &mut options)?;
            options.name.clone_from(&c.name);
            options.args.clear();
        }
        if !c.dir.is_empty() {
            let root =
                project.ok_or_else(|| AppError::new(ErrorCode::InvalidArgument).param("field", "dir"))?;
            let guard = pathguard::Guard::new(&[root.display().to_string()])?;
            options.dir = Some(guard.join(&root, &c.dir)?);
        }
        Ok(options)
    }

    /// The terminal that replaces a saved one: same shell, profile, folder
    /// and name, its project folder as a fallback (second value). No
    /// command runs again, except an approved startup command when
    /// `run_startup` allows it.
    #[must_use]
    pub fn restore_options(&self, saved: &SavedSession, run_startup: bool) -> (Options, Option<PathBuf>) {
        let (project_id, project) = match self.project_dir(&saved.project_id) {
            Ok(dir) => (saved.project_id.clone(), dir),
            // The project was removed.
            Err(_) => (String::new(), None),
        };
        let mut options = Options {
            shell_id: saved.shell_id.clone(),
            dir: project.clone(),
            name: saved.title.clone(),
            origin: Origin {
                project_id: project_id.clone(),
                ..Origin::default()
            },
            ..Options::default()
        };
        let profile = (!saved.profile_id.is_empty())
            .then(|| self.store.profile(&saved.profile_id).ok())
            .flatten();
        match profile {
            Some(p) if apply_profile(&p, &project_id, project.as_deref(), &mut options).is_ok() => {
                if run_startup && p.approved {
                    options.startup = p.startup;
                }
                options.name.clone_from(&saved.title);
            }
            _ => {
                // No profile (or removed): the saved folder.
                options.origin.profile_id.clear();
                if !saved.dir.is_empty() {
                    options.dir = Some(PathBuf::from(&saved.dir));
                }
            }
        }
        (options, project)
    }

    /// Records a run in the history.
    pub fn record_run(&self, command: &Command, project_id: &str, session_id: &str) {
        let entry = HistoryEntry {
            command_id: command.id.clone(),
            project_id: project_id.to_string(),
            name: command.name.clone(),
            command: command.command.clone(),
            session_id: session_id.to_string(),
            ..HistoryEntry::default()
        };
        if let Err(e) = self.store.record_run(&entry) {
            tracing::debug!(error = %e, "run not recorded");
        }
    }

    /// Records the exit codes of the sessions until the bus closes.
    pub fn follow(&self, bus: &nexora_core::events::Bus) {
        let events = bus.subscribe(
            nexora_core::events::names(&[nexora_terminal::manager::SESSION_EXITED]),
            64,
        );
        let this = self.clone();
        let started = std::thread::Builder::new()
            .name("terminal-exits".into())
            .spawn(move || {
                while let Some(event) = events.recv() {
                    if let Some(e) = event.payload::<nexora_terminal::manager::SessionEvent>()
                        && let Some(code) = e.exit_code
                    {
                        this.record_exit(&e.id, code);
                    }
                }
            });
        if let Err(e) = started {
            tracing::warn!(error = %e, "cannot follow the terminal exits");
        }
    }

    /// Records the exit code of the runs of a session.
    pub fn record_exit(&self, session_id: &str, code: i32) {
        if let Err(e) = self.store.record_exit(session_id, code) {
            tracing::debug!(error = %e, "exit not recorded");
        }
    }

    /// The commands found in the files of a project.
    ///
    /// # Errors
    ///
    /// The errors of [`Self::project_dir`].
    pub fn suggested_commands(&self, project_id: &str) -> Result<Vec<Suggestion>, AppError> {
        Ok(self
            .project_dir(project_id)?
            .map_or_default(|dir| suggest::suggest_commands(&dir)))
    }

    /// The profiles proposed for a project, without those it already has
    /// (same name).
    ///
    /// # Errors
    ///
    /// The errors of [`Self::project_dir`] and of the store.
    pub fn suggested_profiles(&self, project_id: &str) -> Result<Vec<Profile>, AppError> {
        let Some(dir) = self.project_dir(project_id)? else {
            return Ok(Vec::new());
        };
        let existing = self.store.profiles(project_id)?;
        Ok(suggest::suggest_profiles(&dir)
            .into_iter()
            .filter(|p| !existing.iter().any(|e| e.name.eq_ignore_ascii_case(&p.name)))
            .map(|p| Profile {
                project_id: project_id.to_string(),
                ..p
            })
            .collect())
    }

    /// The detected shells, for the profile form.
    #[must_use]
    pub fn shells(&self) -> Vec<nexora_terminal::Shell> {
        self.manager.shells()
    }
}

/// Fills `options` from a profile of the project (or a global one).
fn apply_profile(
    p: &Profile,
    project_id: &str,
    project: Option<&Path>,
    options: &mut Options,
) -> Result<(), AppError> {
    if !p.project_id.is_empty() && p.project_id != project_id {
        return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "profileId"));
    }
    options.dir = p.resolve_dir(project)?;
    options.args = p.split_args()?;
    options.env = p.env.clone();
    options.origin.profile_id.clone_from(&p.id);
    if !p.shell_id.is_empty() && options.shell_id.is_empty() {
        options.shell_id.clone_from(&p.shell_id);
    }
    if options.name.is_empty() {
        options.name.clone_from(&p.name);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use nexora_core::ErrorCode;
    use nexora_platform::paths::AppPaths;

    use super::*;

    fn service() -> (TerminalService, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        let paths = AppPaths::resolve(|key| (key == "NEXORA_DATA_DIR").then(|| root.clone())).unwrap();
        (crate::startup::start(paths).unwrap().terminal, dir)
    }

    fn saved(s: &TerminalService, text: &str) -> Command {
        s.store()
            .save_command(Command {
                name: "Build".into(),
                command: text.into(),
                ..Command::default()
            })
            .unwrap()
    }

    #[test]
    fn saved_commands_run_only_once_approved() {
        let (s, _d) = service();
        let c = saved(&s, "cargo build");
        let req = |approve, remember| RunRequest {
            what: Runnable::Saved(c.id.clone()),
            project_id: String::new(),
            approve,
            remember,
        };
        assert_eq!(
            s.prepare(&req(false, false)).unwrap_err().code(),
            ErrorCode::TerminalConsentRequired
        );
        let run = s.prepare(&req(true, false)).unwrap();
        assert_eq!(run.options.command, "cargo build");
        assert_eq!(run.options.name, "Build");
        assert_eq!(run.options.origin.command_id, c.id);
        assert!(!s.store().command(&c.id).unwrap().approved, "approved once only");
        s.prepare(&req(true, true)).unwrap();
        s.prepare(&req(false, false)).unwrap();
    }

    #[test]
    fn detected_commands_are_approved_at_each_run() {
        let (s, _d) = service();
        let detected = |command: &str, dir: &str| RunRequest {
            what: Runnable::Detected(Suggestion {
                name: "x".into(),
                command: command.into(),
                dir: dir.into(),
                source: "Makefile".into(),
            }),
            project_id: String::new(),
            approve: true,
            remember: true,
        };
        s.prepare(&detected("make all", "")).unwrap();
        let mut not_now = detected("make all", "");
        not_now.approve = false;
        assert_eq!(
            s.prepare(&not_now).unwrap_err().code(),
            ErrorCode::TerminalConsentRequired
        );
        for (command, dir) in [("a\nb", ""), ("make", "..\\up")] {
            assert_eq!(
                s.prepare(&detected(command, dir)).unwrap_err().code(),
                ErrorCode::InvalidArgument
            );
        }
    }

    #[test]
    fn exits_are_recorded_from_the_bus() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        let paths = AppPaths::resolve(|key| (key == "NEXORA_DATA_DIR").then(|| root.clone())).unwrap();
        let services = crate::startup::start(paths).unwrap();
        let s = &services.terminal;
        let c = saved(s, "cargo test");
        s.record_run(&c, "", "session-1");
        services.bus.publish(
            nexora_terminal::manager::SESSION_EXITED,
            nexora_terminal::manager::SessionEvent {
                id: "session-1".into(),
                project_id: String::new(),
                exit_code: Some(3),
            },
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if s.store().history("", 10).unwrap()[0].exit_code == Some(3) {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "exit not recorded");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn a_profile_types_its_startup_command_only_once_approved() {
        let (s, _d) = service();
        let p = s
            .store()
            .save_profile(Profile {
                name: "Dev".into(),
                kind: "frontend".into(),
                dir_mode: "home".into(),
                args: "-NoProfile".into(),
                startup: "pnpm dev".into(),
                ..Profile::default()
            })
            .unwrap();
        let o = s.profile_options(&p.id, "").unwrap();
        assert_eq!((o.startup.as_str(), o.name.as_str()), ("", "Dev"));
        assert_eq!(o.args, ["-NoProfile"]);
        assert_eq!(o.origin.profile_id, p.id);
        s.store().approve_startup(&p.id).unwrap();
        assert_eq!(s.profile_options(&p.id, "").unwrap().startup, "pnpm dev");
    }
}
