//! Programs in a pseudo terminal (`ConPTY`): the command is checked here, then
//! started by `nexora-platform`.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::PathBuf;

use nexora_core::{AppError, ErrorCode, pathguard};
pub use nexora_platform::pty::MAX_SIZE;
#[cfg(windows)]
pub use nexora_platform::pty::Pty;
use nexora_platform::pty::PtySpec;

/// A program to start in a pseudo terminal.
#[derive(Clone, Debug, Default)]
pub struct PtyCmd {
    /// Absolute path of the executable, never looked up in the `PATH`: the
    /// caller resolves it.
    pub program: PathBuf,
    /// Arguments, without the program name, passed separately.
    pub args: Vec<OsString>,
    /// Absolute working directory.
    pub dir: PathBuf,
    /// Added to the inherited environment; replaces the variables of the
    /// same name (without regard to case on Windows).
    pub env: BTreeMap<String, String>,
    /// Initial columns.
    pub cols: u16,
    /// Initial rows.
    pub rows: u16,
}

/// Whether a size is accepted.
#[must_use]
pub fn valid_size(cols: u16, rows: u16) -> bool {
    cols > 0 && rows > 0 && cols <= MAX_SIZE && rows <= MAX_SIZE
}

/// The inherited environment with `extra` applied.
#[must_use]
pub fn merge_env(
    inherited: impl IntoIterator<Item = (OsString, OsString)>,
    extra: &BTreeMap<String, String>,
) -> Vec<(OsString, OsString)> {
    let same = |a: &OsString, b: &str| {
        if cfg!(windows) {
            a.to_string_lossy().eq_ignore_ascii_case(b)
        } else {
            a.to_string_lossy() == b
        }
    };
    let mut out: Vec<(OsString, OsString)> = inherited
        .into_iter()
        .filter(|(k, _)| !extra.keys().any(|e| same(k, e)))
        .collect();
    out.extend(extra.iter().map(|(k, v)| (k.into(), v.into())));
    out
}

impl PtyCmd {
    fn spec(&self) -> Result<PtySpec, AppError> {
        let invalid = |field: &str| AppError::new(ErrorCode::InvalidArgument).param("field", field);
        if !self.program.is_absolute() {
            return Err(invalid("program"));
        }
        if !valid_size(self.cols, self.rows) {
            return Err(invalid("size"));
        }
        // symlink_metadata: app execution aliases (Microsoft Store) are
        // reparse points that cannot be followed but start.
        match std::fs::symlink_metadata(&self.program) {
            Ok(m) if !m.is_dir() => {}
            other => {
                let name = self
                    .program
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                let error = AppError::new(ErrorCode::ProcessNotFound).param("program", name);
                return Err(match other {
                    Err(e) => error.with_cause(e),
                    Ok(_) => error,
                });
            }
        }
        let dir = pathguard::clean(&self.dir.to_string_lossy())?;
        if !dir.is_dir() {
            return Err(AppError::new(ErrorCode::PathNotFound).param("path", dir.display().to_string()));
        }
        Ok(PtySpec {
            program: self.program.clone(),
            args: self.args.clone(),
            dir,
            env: merge_env(std::env::vars_os(), &self.env),
            cols: self.cols,
            rows: self.rows,
        })
    }

    /// Starts the program; it and its descendants live in a Job Object.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `PROCESS_NOT_FOUND`, `PATH_*`, `PROCESS_FAILED`,
    /// `UNSUPPORTED_PLATFORM` (no `ConPTY`: before Windows 10 1809).
    #[cfg(windows)]
    pub fn start(&self) -> Result<Pty, AppError> {
        let spec = self.spec()?;
        if !nexora_platform::system::OsInfo::current().supports_conpty() {
            return Err(AppError::new(ErrorCode::UnsupportedPlatform));
        }
        Pty::spawn(&spec)
    }

    /// Pseudo terminals are only supported on Windows.
    ///
    /// # Errors
    ///
    /// `UNSUPPORTED_PLATFORM`.
    #[cfg(not(windows))]
    pub fn start(&self) -> Result<(), AppError> {
        self.spec()?;
        Err(AppError::new(ErrorCode::UnsupportedPlatform))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::ffi::OsString;

    use super::{PtyCmd, merge_env, valid_size};

    #[test]
    fn sizes_and_paths_are_checked() {
        assert!(valid_size(80, 24));
        assert!(!valid_size(0, 24));
        assert!(!valid_size(80, 1001));
        let cmd = PtyCmd {
            program: "cmd.exe".into(),
            cols: 80,
            rows: 24,
            ..PtyCmd::default()
        };
        assert!(cmd.spec().is_err(), "relative program");
    }

    #[test]
    fn extra_variables_replace_the_inherited_ones() {
        let inherited = [
            (OsString::from("Path"), OsString::from("a")),
            (OsString::from("HOME"), OsString::from("h")),
        ];
        let extra = BTreeMap::from([("PATH".to_string(), "b".to_string())]);
        let env = merge_env(inherited, &extra);
        let path: Vec<_> = env
            .iter()
            .filter(|(k, _)| k.to_string_lossy().eq_ignore_ascii_case("path"))
            .collect();
        assert_eq!(path.len(), if cfg!(windows) { 1 } else { 2 });
        assert!(env.contains(&("PATH".into(), "b".into())));
    }

    #[cfg(windows)]
    #[test]
    fn a_program_runs_in_a_pseudo_terminal() {
        use std::io::Read;
        let system = std::env::var("SystemRoot").unwrap();
        let cmd = PtyCmd {
            program: format!(r"{system}\System32\cmd.exe").into(),
            args: vec!["/c".into(), "echo".into(), "nexora-pty".into()],
            dir: std::env::temp_dir(),
            env: BTreeMap::from([("NEXORA_TEST".to_string(), "1".to_string())]),
            cols: 80,
            rows: 24,
        };
        let pty = std::sync::Arc::new(cmd.start().unwrap());
        assert!(pty.pid() > 0);
        let mut output = pty.take_output().unwrap();
        let waiter = {
            let pty = pty.clone();
            std::thread::spawn(move || pty.wait())
        };
        let mut text = Vec::new();
        let _ = output.read_to_end(&mut text);
        assert_eq!(waiter.join().unwrap(), 0);
        assert!(String::from_utf8_lossy(&text).contains("nexora-pty"));
    }
}
