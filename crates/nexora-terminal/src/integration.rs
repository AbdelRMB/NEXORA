//! How the integration of a shell is turned on: its script, given with the
//! arguments that start it. Nothing is written in the user's profile.

use std::path::Path;

use nexora_core::{AppError, ErrorCode};

use crate::shells::{Shell, ShellKind};

const POWERSHELL: &str = include_str!("integration/nexora.ps1");
const BASH: &str = include_str!("integration/nexora.bash");
const ZSH: &str = include_str!("integration/nexora.zsh");

/// Tells the script of bash that it takes the place of a login shell.
const LOGIN: &str = "NEXORA_SHELL_LOGIN";

/// The script of PowerShell on one line: given as an argument, it does not
/// depend on the execution policy, which a file would.
fn powershell() -> String {
    POWERSHELL
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Writes the scripts read from a file in `folder`, for the shells started
/// with them or by the user (`source`).
///
/// # Errors
///
/// `INTERNAL` when the folder cannot be written.
pub fn write_scripts(folder: &Path) -> Result<(), AppError> {
    let write = || {
        std::fs::create_dir_all(folder)?;
        for (name, text) in [("nexora.bash", BASH), ("nexora.zsh", ZSH)] {
            let file = folder.join(name);
            // Read by a shell that wants plain line feeds.
            let text = text.replace("\r\n", "\n");
            if std::fs::read_to_string(&file).is_ok_and(|now| now == text) {
                continue;
            }
            std::fs::write(file, text)?;
        }
        Ok::<(), std::io::Error>(())
    };
    write().map_err(|e| AppError::new(ErrorCode::Internal).with_cause(e))
}

/// What starts a shell with its integration.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Start {
    /// Instead of the arguments of the shell.
    pub args: Vec<String>,
    /// Added to its environment.
    pub env: Vec<(String, String)>,
}

/// What starts `shell` with its integration;
/// `None` for a shell that has none, or whose arguments were changed.
#[must_use]
pub fn arguments(shell: &Shell, scripts: &Path) -> Option<Start> {
    match shell.kind {
        ShellKind::Pwsh | ShellKind::PowerShell => Some(Start {
            args: vec![
                "-NoLogo".into(),
                "-NoExit".into(),
                "-Command".into(),
                powershell(),
            ],
            env: Vec::new(),
        }),
        ShellKind::GitBash => {
            let script = scripts.join("nexora.bash");
            script.is_file().then(|| Start {
                args: vec![
                    "--init-file".into(),
                    script.to_string_lossy().replace('\\', "/"),
                    "-i".into(),
                ],
                env: vec![(LOGIN.into(), "1".into())],
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_of_powershell_fits_on_a_line() {
        let line = powershell();
        assert!(!line.contains('\n') && !line.contains('#') && !line.contains('"'));
        assert!(line.len() < 4096, "{}", line.len());
    }

    #[test]
    fn the_scripts_are_written_once() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("shell");
        write_scripts(&folder).unwrap();
        let file = folder.join("nexora.bash");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("133;C") && !text.contains('\r'));
        write_scripts(&folder).unwrap();
        assert!(folder.join("nexora.zsh").is_file());
    }
}
