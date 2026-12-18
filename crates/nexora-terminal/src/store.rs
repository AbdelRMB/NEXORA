//! The profiles, the saved commands, the history of the commands run by
//! the application and the terminals to restore, in the database (same
//! tables and rules as the Go version).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Clock, ErrorCode, Id, pathguard};
use nexora_db::queries::terminal as q;
use nexora_db::{Db, DbResultExt};
use regex::Regex;
use sha2::{Digest, Sha256};

use crate::shells::split_args;

/// The SHA-256 of a command, kept when the user approves it: any change of
/// the text needs a new approval.
#[must_use]
pub fn fingerprint(command: &str) -> String {
    use std::fmt::Write;
    Sha256::digest(command.as_bytes())
        .iter()
        .fold(String::with_capacity(64), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

/// The kinds of profiles.
pub const PROFILE_KINDS: [&str; 6] = ["general", "frontend", "backend", "tests", "git", "custom"];
/// Where a profile opens.
pub const DIR_MODES: [&str; 4] = ["project", "relative", "custom", "home"];

/// Longest name.
pub const MAX_NAME: usize = 80;
/// Longest command.
pub const MAX_COMMAND: usize = 4096;
const MAX_ARGS: usize = 1024;
const MAX_ENV_VARS: usize = 50;
const MAX_ENV_VALUE: usize = 4096;
/// History entries kept.
pub const HISTORY_KEPT: i64 = 1000;
/// Largest saved layout (tabs and splits).
pub const MAX_LAYOUT: usize = 64 << 10;
/// Largest saved screen of one terminal.
pub const MAX_CONTENT: usize = 512 << 10;
/// Most terminals restored.
pub const MAX_SAVED_SESSIONS: usize = 50;

static ENV_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*$").unwrap_or_else(|_| unreachable!()));

/// How to open a terminal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    /// Identifier; empty for a new one.
    pub id: String,
    /// Its project; empty: global.
    pub project_id: String,
    /// Name.
    pub name: String,
    /// One of [`PROFILE_KINDS`].
    pub kind: String,
    /// The shell; empty: the default one.
    pub shell_id: String,
    /// Added to the arguments of the shell.
    pub args: String,
    /// One of [`DIR_MODES`].
    pub dir_mode: String,
    /// The subfolder (`relative`) or folder (`custom`).
    pub dir_value: String,
    /// Variables added to the environment (never secrets).
    pub env: BTreeMap<String, String>,
    /// Typed once the shell starts, only when approved.
    pub startup: String,
    /// The startup command was approved as it is.
    pub approved: bool,
    /// Icon.
    pub icon: String,
    /// Colour.
    pub color: String,
    /// Order.
    pub position: i64,
}

/// A saved command.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Command {
    /// Identifier; empty for a new one.
    pub id: String,
    /// Its project; empty: global.
    pub project_id: String,
    /// Name.
    pub name: String,
    /// The command line.
    pub command: String,
    /// Subfolder of the project where it runs.
    pub dir: String,
    /// Its profile; empty: none.
    pub profile_id: String,
    /// Favourite.
    pub favorite: bool,
    /// Shown as a launch button.
    pub button: bool,
    /// The text was approved ("don't ask again").
    pub approved: bool,
    /// Times run.
    pub run_count: i64,
    /// Last run (Unix milliseconds), 0: never.
    pub last_run_at: i64,
    /// Order.
    pub position: i64,
}

/// A command run by the application.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HistoryEntry {
    /// Identifier.
    pub id: String,
    /// The saved command; empty for a suggestion.
    pub command_id: String,
    /// Its project; empty: none.
    pub project_id: String,
    /// Name.
    pub name: String,
    /// The command line.
    pub command: String,
    /// The terminal it ran in.
    pub session_id: String,
    /// When (Unix milliseconds).
    pub ran_at: i64,
    /// `None`: unknown (typed in an interactive shell).
    pub exit_code: Option<i64>,
}

/// A terminal to restore.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedSession {
    /// Identifier of the old session.
    pub id: String,
    /// Its name.
    pub title: String,
    /// Its shell.
    pub shell_id: String,
    /// Its profile.
    pub profile_id: String,
    /// Its project.
    pub project_id: String,
    /// Its folder.
    pub dir: String,
    /// The shell had ended.
    pub exited: bool,
    /// The saved screen, shown as restored (optional).
    pub content: String,
}

fn invalid(field: &str) -> AppError {
    AppError::new(ErrorCode::InvalidArgument).param("field", field)
}

fn valid_text(s: &str, limit: usize, newlines: bool) -> bool {
    s.len() <= limit && !s.contains('\0') && (newlines || !s.contains(['\r', '\n']))
}

fn opt(s: &str) -> Option<String> {
    (!s.is_empty()).then(|| s.to_string())
}

/// Refuses a folder that is not inside the project.
///
/// # Errors
///
/// `INVALID_ARGUMENT` on `dir`.
pub fn check_relative_dir(dir: &str) -> Result<(), AppError> {
    if dir.is_empty() {
        return Ok(());
    }
    let absolute = dir.contains(':') || dir.starts_with(['\\', '/']) || Path::new(dir).is_absolute();
    let escapes = Path::new(dir)
        .components()
        .any(|c| !matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir));
    if absolute || escapes || dir.len() > 1024 {
        return Err(invalid("dir"));
    }
    Ok(())
}

impl Profile {
    fn validate(&mut self) -> Result<(), AppError> {
        self.name = self.name.trim().to_string();
        if self.name.is_empty() || !valid_text(&self.name, MAX_NAME, false) {
            return Err(invalid("name"));
        }
        if !PROFILE_KINDS.contains(&self.kind.as_str()) {
            return Err(invalid("kind"));
        }
        if !valid_text(&self.shell_id, 128, false) {
            return Err(invalid("shell"));
        }
        if !valid_text(&self.args, MAX_ARGS, false) || split_args(&self.args).is_err() {
            return Err(invalid("args"));
        }
        if !DIR_MODES.contains(&self.dir_mode.as_str()) {
            return Err(invalid("dirMode"));
        }
        if !valid_text(&self.startup, MAX_COMMAND, false) {
            return Err(invalid("startup"));
        }
        if !valid_text(&self.icon, 64, false) || !valid_text(&self.color, 16, false) {
            return Err(invalid("style"));
        }
        if self.env.len() > MAX_ENV_VARS
            || self
                .env
                .iter()
                .any(|(k, v)| !ENV_NAME.is_match(k) || !valid_text(v, MAX_ENV_VALUE, false))
        {
            return Err(invalid("env"));
        }
        match self.dir_mode.as_str() {
            "relative" => {
                if self.dir_value.is_empty() {
                    return Err(invalid("dir"));
                }
                check_relative_dir(&self.dir_value)?;
            }
            "custom" => {
                let clean = pathguard::clean(&self.dir_value).map_err(|_| invalid("dir"))?;
                if !clean.is_absolute() {
                    return Err(invalid("dir"));
                }
                self.dir_value = clean.display().to_string();
            }
            _ => self.dir_value.clear(),
        }
        Ok(())
    }

    fn from_row(r: nexora_db::queries::models::TerminalProfile) -> Self {
        let env = serde_json::from_str(&r.env_json).unwrap_or_default();
        Self {
            approved: !r.startup_command.is_empty() && r.startup_hash == fingerprint(&r.startup_command),
            id: r.id,
            project_id: r.project_id.unwrap_or_default(),
            name: r.name,
            kind: r.kind,
            shell_id: r.shell_id,
            args: r.args,
            dir_mode: r.dir_mode,
            dir_value: r.dir_value,
            env,
            startup: r.startup_command,
            icon: r.icon,
            color: r.color,
            position: r.position,
        }
    }

    /// The extra arguments of the shell.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` on `args` (an unclosed quote).
    pub fn split_args(&self) -> Result<Vec<String>, AppError> {
        split_args(&self.args).map_err(|_| invalid("args"))
    }

    /// The folder it opens in; `project` is the folder of the terminal's
    /// project (`None` without one). `None` opens the home folder.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` on `dir` (a subfolder without a project), the
    /// errors of `pathguard`.
    pub fn resolve_dir(&self, project: Option<&Path>) -> Result<Option<PathBuf>, AppError> {
        match self.dir_mode.as_str() {
            "project" => Ok(project.map(Path::to_path_buf)),
            "relative" => {
                let root = project.ok_or_else(|| invalid("dir"))?;
                let text = root.display().to_string();
                let guard = pathguard::Guard::new(&[text])?;
                guard.join(root, &self.dir_value).map(Some)
            }
            "custom" => Ok(Some(PathBuf::from(&self.dir_value))),
            _ => Ok(None),
        }
    }
}

impl Command {
    fn validate(&mut self) -> Result<(), AppError> {
        self.name = self.name.trim().to_string();
        if self.name.is_empty() || !valid_text(&self.name, MAX_NAME, false) {
            return Err(invalid("name"));
        }
        if self.command.trim().is_empty() || !valid_text(&self.command, MAX_COMMAND, false) {
            return Err(invalid("command"));
        }
        check_relative_dir(&self.dir)
    }

    fn from_row(r: nexora_db::queries::models::SavedCommand) -> Self {
        Self {
            approved: r.approved_hash == fingerprint(&r.command),
            id: r.id,
            project_id: r.project_id.unwrap_or_default(),
            name: r.name,
            command: r.command,
            dir: r.dir,
            profile_id: r.profile_id.unwrap_or_default(),
            favorite: r.favorite == 1,
            button: r.button == 1,
            run_count: r.run_count,
            last_run_at: r.last_run_at.unwrap_or_default(),
            position: r.position,
        }
    }
}

/// Validates a command typed or found in a project before it runs.
///
/// # Errors
///
/// `INVALID_ARGUMENT` on `command`.
pub fn check_command(command: &str) -> Result<(), AppError> {
    if command.trim().is_empty() || !valid_text(command, MAX_COMMAND, false) {
        return Err(invalid("command"));
    }
    Ok(())
}

/// The profiles, saved commands, history and terminals to restore.
#[derive(Clone, Debug)]
pub struct Store {
    db: Arc<Db>,
    clock: Arc<dyn Clock>,
}

impl Store {
    /// A store on `db`.
    #[must_use]
    pub fn new(db: Arc<Db>, clock: Arc<dyn Clock>) -> Self {
        Self { db, clock }
    }

    fn now(&self) -> i64 {
        unix_millis(self.clock.now())
    }

    /// The global profiles and those of a project (empty: global only).
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn profiles(&self, project_id: &str) -> Result<Vec<Profile>, AppError> {
        let project = opt(project_id);
        self.db.read(|c| {
            Ok(q::list_terminal_profiles(c, project.as_deref())
                .db()?
                .into_iter()
                .map(Profile::from_row)
                .collect())
        })
    }

    /// One profile.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn profile(&self, id: &str) -> Result<Profile, AppError> {
        self.db.read(|c| match q::get_terminal_profile(c, id) {
            Ok(r) => Ok(Profile::from_row(r)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Err(AppError::new(ErrorCode::NotFound)),
            Err(e) => Err(nexora_db::err(e)),
        })
    }

    /// Creates (empty id) or updates a profile; a changed startup command
    /// loses its approval.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, database errors.
    pub fn save_profile(&self, mut p: Profile) -> Result<Profile, AppError> {
        p.validate()?;
        let env = serde_json::to_string(&p.env).map_err(|e| AppError::internal(e.to_string()))?;
        let now = self.now();
        let mut hash = String::new();
        if p.id.is_empty() {
            p.id = Id::new().as_str().to_string();
            let project = opt(&p.project_id);
            p.position = self
                .db
                .read(|c| q::next_terminal_profile_position(c, project.as_deref()).db())?;
        } else {
            let old = self.profile(&p.id)?;
            if old.project_id != p.project_id {
                return Err(invalid("projectId"));
            }
            if old.approved && old.startup == p.startup {
                hash = fingerprint(&p.startup);
            }
            p.position = old.position;
        }
        let params = q::UpsertTerminalProfileParams {
            id: p.id.clone(),
            project_id: opt(&p.project_id),
            name: p.name.clone(),
            kind: p.kind.clone(),
            shell_id: p.shell_id.clone(),
            args: p.args.clone(),
            dir_mode: p.dir_mode.clone(),
            dir_value: p.dir_value.clone(),
            env_json: env,
            startup_command: p.startup.clone(),
            startup_hash: hash,
            icon: p.icon.clone(),
            color: p.color.clone(),
            position: p.position,
            created_at: now,
            updated_at: now,
        };
        self.db.write(|tx| q::upsert_terminal_profile(tx, &params).db())?;
        self.profile(&p.id)
    }

    /// Copies a profile under `name`; the copy keeps no approval.
    ///
    /// # Errors
    ///
    /// The errors of [`Self::save_profile`].
    pub fn duplicate_profile(&self, id: &str, name: &str) -> Result<Profile, AppError> {
        let mut p = self.profile(id)?;
        p.id.clear();
        p.name = name.chars().take(MAX_NAME).collect();
        self.save_profile(p)
    }

    /// Removes a profile.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn delete_profile(&self, id: &str) -> Result<(), AppError> {
        self.db.write(|tx| q::delete_terminal_profile(tx, id).db())
    }

    /// Saves the order of profiles.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (more than 500), database errors.
    pub fn reorder_profiles(&self, ids: &[String]) -> Result<(), AppError> {
        if ids.len() > 500 {
            return Err(invalid("ids"));
        }
        self.db.write(|tx| {
            for (i, id) in ids.iter().enumerate() {
                let params = q::SetTerminalProfilePositionParams {
                    position: i64::try_from(i).unwrap_or(i64::MAX),
                    id: id.clone(),
                };
                q::set_terminal_profile_position(tx, &params).db()?;
            }
            Ok(())
        })
    }

    /// Records that the user approved the startup command of a profile as
    /// it is now.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT` (no startup command), database
    /// errors.
    pub fn approve_startup(&self, id: &str) -> Result<(), AppError> {
        let p = self.profile(id)?;
        if p.startup.is_empty() {
            return Err(invalid("startup"));
        }
        let params = q::SetTerminalProfileStartupHashParams {
            startup_hash: fingerprint(&p.startup),
            id: id.to_string(),
        };
        self.db
            .write(|tx| q::set_terminal_profile_startup_hash(tx, &params).db())
    }

    /// The global saved commands and those of a project.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn commands(&self, project_id: &str) -> Result<Vec<Command>, AppError> {
        let project = opt(project_id);
        self.db.read(|c| {
            Ok(q::list_saved_commands(c, project.as_deref())
                .db()?
                .into_iter()
                .map(Command::from_row)
                .collect())
        })
    }

    /// One saved command.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn command(&self, id: &str) -> Result<Command, AppError> {
        self.db.read(|c| match q::get_saved_command(c, id) {
            Ok(r) => Ok(Command::from_row(r)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Err(AppError::new(ErrorCode::NotFound)),
            Err(e) => Err(nexora_db::err(e)),
        })
    }

    /// Creates (empty id) or updates a saved command; a changed text loses
    /// its approval.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, database errors.
    pub fn save_command(&self, mut c: Command) -> Result<Command, AppError> {
        c.validate()?;
        let mut hash = String::new();
        if c.id.is_empty() {
            c.id = Id::new().as_str().to_string();
            let project = opt(&c.project_id);
            c.position = self
                .db
                .read(|conn| q::next_saved_command_position(conn, project.as_deref()).db())?;
        } else {
            let old = self.command(&c.id)?;
            if old.project_id != c.project_id {
                return Err(invalid("projectId"));
            }
            if old.approved && old.command == c.command {
                hash = fingerprint(&c.command);
            }
            c.position = old.position;
        }
        let params = q::UpsertSavedCommandParams {
            id: c.id.clone(),
            project_id: opt(&c.project_id),
            name: c.name.clone(),
            command: c.command.clone(),
            dir: c.dir.clone(),
            profile_id: opt(&c.profile_id),
            favorite: i64::from(c.favorite),
            button: i64::from(c.button),
            approved_hash: hash,
            position: c.position,
            created_at: self.now(),
        };
        self.db.write(|tx| q::upsert_saved_command(tx, &params).db())?;
        self.command(&c.id)
    }

    /// Removes a saved command.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn delete_command(&self, id: &str) -> Result<(), AppError> {
        self.db.write(|tx| q::delete_saved_command(tx, id).db())
    }

    /// Records that the user approved a command as it is now ("run and
    /// don't ask again").
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn approve_command(&self, id: &str) -> Result<(), AppError> {
        let c = self.command(id)?;
        let params = q::SetSavedCommandApprovalParams {
            approved_hash: fingerprint(&c.command),
            id: id.to_string(),
        };
        self.db
            .write(|tx| q::set_saved_command_approval(tx, &params).db())
    }

    /// Adds a run to the history (and counts it on the saved command);
    /// keeps the last [`HISTORY_KEPT`].
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn record_run(&self, e: &HistoryEntry) -> Result<(), AppError> {
        let now = self.now();
        self.db.write(|tx| {
            if !e.command_id.is_empty() {
                let params = q::MarkSavedCommandRunParams {
                    last_run_at: Some(now),
                    id: e.command_id.clone(),
                };
                q::mark_saved_command_run(tx, &params).db()?;
            }
            let params = q::InsertCommandHistoryParams {
                id: Id::new().as_str().to_string(),
                command_id: opt(&e.command_id),
                project_id: opt(&e.project_id),
                name: e.name.clone(),
                command: e.command.clone(),
                session_id: e.session_id.clone(),
                ran_at: now,
            };
            q::insert_command_history(tx, &params).db()?;
            q::purge_command_history(tx, HISTORY_KEPT).db()
        })
    }

    /// Sets the exit code of the runs of a session.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn record_exit(&self, session_id: &str, code: i32) -> Result<(), AppError> {
        let params = q::SetCommandHistoryExitParams {
            exit_code: Some(i64::from(code)),
            session_id: session_id.to_string(),
        };
        self.db.write(|tx| q::set_command_history_exit(tx, &params).db())
    }

    /// The latest runs, of a project or of every project (empty).
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn history(&self, project_id: &str, limit: i64) -> Result<Vec<HistoryEntry>, AppError> {
        let limit = if limit <= 0 || limit > HISTORY_KEPT {
            100
        } else {
            limit
        };
        let params = q::ListCommandHistoryParams {
            project_id: opt(project_id),
            max_rows: limit,
        };
        self.db.read(|c| {
            Ok(q::list_command_history(c, &params)
                .db()?
                .into_iter()
                .map(|r| HistoryEntry {
                    id: r.id,
                    command_id: r.command_id.unwrap_or_default(),
                    project_id: r.project_id.unwrap_or_default(),
                    name: r.name,
                    command: r.command,
                    session_id: r.session_id,
                    ran_at: r.ran_at,
                    exit_code: r.exit_code,
                })
                .collect())
        })
    }

    /// Replaces the terminals to restore and their tabs and splits.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (layout too large or not JSON, too many
    /// sessions, a bad field), database errors.
    pub fn save_layout(&self, layout: &str, sessions: &[SavedSession]) -> Result<(), AppError> {
        if layout.len() > MAX_LAYOUT || serde_json::from_str::<serde_json::Value>(layout).is_err() {
            return Err(invalid("layout"));
        }
        if sessions.len() > MAX_SAVED_SESSIONS {
            return Err(invalid("sessions"));
        }
        let mut rows = Vec::with_capacity(sessions.len());
        for (i, x) in sessions.iter().enumerate() {
            Id::parse(&x.id).map_err(|_| invalid("id"))?;
            if !valid_text(&x.title, MAX_NAME, false)
                || !valid_text(&x.shell_id, 128, false)
                || x.content.len() > MAX_CONTENT
            {
                return Err(invalid("session"));
            }
            let dir = if x.dir.is_empty() {
                String::new()
            } else {
                pathguard::clean(&x.dir)?.display().to_string()
            };
            rows.push(q::InsertTerminalSessionParams {
                id: x.id.clone(),
                position: i64::try_from(i).unwrap_or(i64::MAX),
                title: x.title.clone(),
                shell_id: x.shell_id.clone(),
                profile_id: opt(&x.profile_id),
                project_id: opt(&x.project_id),
                dir,
                status: if x.exited { "exited" } else { "running" }.to_string(),
                content: x.content.as_bytes().to_vec(),
                updated_at: 0,
            });
        }
        let now = self.now();
        self.db.write(|tx| {
            q::clear_terminal_sessions(tx).db()?;
            for mut row in rows {
                row.updated_at = now;
                q::insert_terminal_session(tx, &row).db()?;
            }
            let params = q::SetTerminalLayoutParams {
                data: layout.to_string(),
                updated_at: now,
            };
            q::set_terminal_layout(tx, &params).db()
        })
    }

    /// The saved tabs and splits and their terminals; an empty layout when
    /// none was saved.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn layout(&self) -> Result<(String, Vec<SavedSession>), AppError> {
        self.db.read(|c| {
            let layout = match q::get_terminal_layout(c) {
                Ok(l) => l,
                Err(rusqlite::Error::QueryReturnedNoRows) => return Ok((String::new(), Vec::new())),
                Err(e) => return Err(nexora_db::err(e)),
            };
            let sessions = q::list_terminal_sessions(c)
                .db()?
                .into_iter()
                .map(|r| SavedSession {
                    id: r.id,
                    title: r.title,
                    shell_id: r.shell_id,
                    profile_id: r.profile_id.unwrap_or_default(),
                    project_id: r.project_id.unwrap_or_default(),
                    dir: r.dir,
                    exited: r.status == "exited",
                    content: String::from_utf8_lossy(&r.content).into_owned(),
                })
                .collect();
            Ok((layout, sessions))
        })
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
