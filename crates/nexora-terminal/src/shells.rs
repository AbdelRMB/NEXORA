//! The shells a terminal can run: PowerShell 7, Windows PowerShell, CMD,
//! Git Bash, the WSL distributions and the custom shell of the settings.

use std::path::{Path, PathBuf};
use std::time::Duration;

use nexora_core::{AppError, ErrorCode};
use nexora_process::{Cmd, Encoding, Runner};

/// A family of shells. The interface names them; the backend only gives
/// the kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShellKind {
    /// PowerShell 7 and later.
    Pwsh,
    /// Windows PowerShell 5.1.
    PowerShell,
    /// The command prompt.
    Cmd,
    /// Git for Windows.
    GitBash,
    /// A WSL distribution.
    Wsl,
    /// The shell of the settings.
    Custom,
}

impl ShellKind {
    /// Stable identifier.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Pwsh => "pwsh",
            Self::PowerShell => "powershell",
            Self::Cmd => "cmd",
            Self::GitBash => "gitbash",
            Self::Wsl => "wsl",
            Self::Custom => "custom",
        }
    }

    /// How the shell runs a command given as an argument, so that the exit
    /// code of the terminal is the one of the command; `None` for shells
    /// that get the command typed instead.
    #[must_use]
    pub fn run_args(self, command: &str) -> Option<Vec<String>> {
        match self {
            Self::Pwsh | Self::PowerShell => Some(vec!["-NoLogo".into(), "-Command".into(), command.into()]),
            Self::GitBash => Some(vec!["--login".into(), "-c".into(), command.into()]),
            _ => None,
        }
    }
}

/// A shell that a terminal can run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shell {
    /// Stable between detections: the kind, `wsl:<distribution>` for WSL.
    pub id: String,
    /// Its family.
    pub kind: ShellKind,
    /// Absolute path of the executable.
    pub path: PathBuf,
    /// Arguments.
    pub args: Vec<String>,
    /// WSL only.
    pub distro: String,
    /// Started when no shell is chosen.
    pub default: bool,
    /// Why the custom shell cannot be used; it is then never started.
    pub error: Option<ErrorCode>,
}

impl Shell {
    fn new(kind: ShellKind, path: PathBuf, args: &[&str]) -> Self {
        Self {
            id: kind.id().to_string(),
            kind,
            path,
            args: args.iter().map(|a| (*a).to_string()).collect(),
            distro: String::new(),
            default: false,
            error: None,
        }
    }
}

/// The shell set by the user in the settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomShell {
    /// Absolute path of an `.exe` or `.com`.
    pub path: String,
    /// Command line arguments, split like Windows programs do.
    pub args: String,
}

/// Whether `c` separates arguments: a space or a tab only, as for the C
/// runtime (other whitespace belongs to the argument).
const fn is_separator(c: char) -> bool {
    matches!(c, ' ' | '\t')
}

/// Splits a command line the way the C runtime of Windows does
/// (`CommandLineToArgvW` for arguments after the first).
///
/// # Errors
///
/// `INVALID_ARGUMENT` when a quote is not closed.
pub fn split_args(line: &str) -> Result<Vec<String>, AppError> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    loop {
        while chars.next_if(|&c| is_separator(c)).is_some() {}
        if chars.peek().is_none() {
            return Ok(out);
        }
        let mut arg = String::new();
        let mut quoted = false;
        while let Some(&c) = chars.peek() {
            if is_separator(c) && !quoted {
                break;
            }
            chars.next();
            match c {
                '\\' => {
                    let mut count = 1;
                    while chars.next_if_eq(&'\\').is_some() {
                        count += 1;
                    }
                    if chars.peek() == Some(&'"') {
                        arg.extend(std::iter::repeat_n('\\', count / 2));
                        if count % 2 == 1 {
                            chars.next();
                            arg.push('"');
                        }
                    } else {
                        arg.extend(std::iter::repeat_n('\\', count));
                    }
                }
                '"' => {
                    if quoted && chars.peek() == Some(&'"') {
                        chars.next();
                        arg.push('"');
                    } else {
                        quoted = !quoted;
                    }
                }
                _ => arg.push(c),
            }
        }
        if quoted {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "args"));
        }
        out.push(arg);
    }
}

/// The WSL distributions of the output of `wsl.exe -l -q`, one per line,
/// without Docker Desktop's internal ones.
#[must_use]
pub fn parse_wsl_list(output: &str) -> Vec<String> {
    let valid = |name: &str| {
        let mut chars = name.chars();
        name.len() <= 64
            && chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
            && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    };
    let mut out: Vec<String> = Vec::new();
    for line in output.lines() {
        let name = line.trim().trim_start_matches('\u{feff}').trim();
        if valid(name) && !name.starts_with("docker-desktop") && !out.iter().any(|d| d == name) {
            out.push(name.to_string());
        }
    }
    out
}

fn is_file(path: &Path) -> bool {
    // symlink_metadata: app execution aliases (Microsoft Store) are reparse
    // points that cannot be followed.
    path.is_absolute() && std::fs::symlink_metadata(path).is_ok_and(|m| !m.is_dir())
}

/// Finds a program in the `PATH`.
pub type LookPath = Box<dyn Fn(&str) -> Option<PathBuf> + Send + Sync>;

/// What detection reads, replaced in tests.
pub struct System {
    /// An environment variable (empty when unset).
    pub getenv: Box<dyn Fn(&str) -> String + Send + Sync>,
    /// A program of the `PATH`.
    pub look_path: LookPath,
    /// The WSL distributions.
    pub wsl: Box<dyn Fn() -> Vec<String> + Send + Sync>,
}

impl std::fmt::Debug for System {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("System").finish_non_exhaustive()
    }
}

/// `wsl.exe -l -q` may start the WSL service.
const WSL_TIMEOUT: Duration = Duration::from_secs(5);

impl System {
    /// This computer.
    #[must_use]
    pub fn real(runner: std::sync::Arc<Runner>) -> Self {
        let wsl_runner = runner.clone();
        Self {
            getenv: Box::new(|k| std::env::var(k).unwrap_or_default()),
            look_path: Box::new(move |p| runner.look_path(p).ok()),
            wsl: Box::new(move || {
                let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
                let wsl = Path::new(&root).join("System32").join("wsl.exe");
                if !is_file(&wsl) {
                    return Vec::new();
                }
                wsl_runner
                    .run(
                        Cmd::new(wsl.display().to_string())
                            .args(["-l", "-q"])
                            .encoding(Encoding::Utf16Le)
                            .timeout(WSL_TIMEOUT),
                    )
                    .map_or_else(|_| Vec::new(), |o| parse_wsl_list(&o.stdout_text()))
            }),
        }
    }
}

/// Finds the shells installed on the computer.
#[derive(Debug)]
pub struct Detector {
    sys: System,
}

impl Detector {
    /// A detector reading `sys`.
    #[must_use]
    pub fn new(sys: System) -> Self {
        Self { sys }
    }

    fn env_path(&self, name: &str) -> PathBuf {
        PathBuf::from((self.sys.getenv)(name))
    }

    fn system32(&self, name: &str) -> PathBuf {
        let root = (self.sys.getenv)("SystemRoot");
        let root = if root.is_empty() {
            r"C:\Windows".into()
        } else {
            root
        };
        Path::new(&root).join("System32").join(name)
    }

    /// The shells, the default one first among PowerShell 7, Windows
    /// PowerShell and CMD. Outside Windows, none.
    #[must_use]
    pub fn detect(&self, custom: &CustomShell) -> Vec<Shell> {
        if !cfg!(windows) {
            return Vec::new();
        }
        let mut shells: Vec<Shell> = [
            self.pwsh(),
            self.windows_powershell(),
            self.cmd(),
            self.git_bash(),
        ]
        .into_iter()
        .flatten()
        .collect();
        for distro in (self.sys.wsl)() {
            let mut s = Shell::new(ShellKind::Wsl, self.system32("wsl.exe"), &["-d", &distro]);
            s.id = format!("wsl:{distro}");
            s.distro = distro;
            shells.push(s);
        }
        if !custom.path.is_empty() {
            shells.push(Self::custom(custom));
        }
        if let Some(first) = shells
            .iter_mut()
            .find(|s| matches!(s.kind, ShellKind::Pwsh | ShellKind::PowerShell | ShellKind::Cmd))
        {
            first.default = true;
        }
        shells
    }

    fn pwsh(&self) -> Option<Shell> {
        let mut candidates = vec![self.env_path("ProgramFiles").join(r"PowerShell\7\pwsh.exe")];
        candidates.extend((self.sys.look_path)("pwsh.exe"));
        candidates.push(
            self.env_path("LOCALAPPDATA")
                .join(r"Microsoft\WindowsApps\pwsh.exe"),
        );
        candidates
            .into_iter()
            .find(|p| is_file(p))
            .map(|p| Shell::new(ShellKind::Pwsh, p, &["-NoLogo"]))
    }

    fn windows_powershell(&self) -> Option<Shell> {
        let path = self.system32(r"WindowsPowerShell\v1.0\powershell.exe");
        is_file(&path).then(|| Shell::new(ShellKind::PowerShell, path, &["-NoLogo"]))
    }

    fn cmd(&self) -> Option<Shell> {
        let spec = self.env_path("ComSpec");
        let path = if is_file(&spec) {
            spec
        } else {
            self.system32("cmd.exe")
        };
        is_file(&path).then(|| Shell::new(ShellKind::Cmd, path, &[]))
    }

    fn git_bash(&self) -> Option<Shell> {
        let mut candidates = Vec::new();
        // git.exe of the PATH is <install>\cmd\git.exe or <install>\bin\git.exe.
        if let Some(root) =
            (self.sys.look_path)("git.exe").and_then(|g| g.parent()?.parent().map(Path::to_path_buf))
        {
            candidates.push(root.join(r"bin\bash.exe"));
        }
        candidates.push(self.env_path("ProgramFiles").join(r"Git\bin\bash.exe"));
        candidates.push(self.env_path("LOCALAPPDATA").join(r"Programs\Git\bin\bash.exe"));
        candidates
            .into_iter()
            .find(|p| is_file(p))
            .map(|p| Shell::new(ShellKind::GitBash, p, &["--login", "-i"]))
    }

    fn custom(c: &CustomShell) -> Shell {
        let path = PathBuf::from(&c.path);
        let mut s = Shell::new(ShellKind::Custom, path.clone(), &[]);
        let executable = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("com"));
        match split_args(&c.args) {
            Err(_) => s.error = Some(ErrorCode::InvalidArgument),
            Ok(_) if !path.is_absolute() || !executable => s.error = Some(ErrorCode::PathInvalid),
            Ok(_) if !is_file(&path) => s.error = Some(ErrorCode::PathNotFound),
            Ok(args) => s.args = args,
        }
        s
    }
}

#[cfg(test)]
mod tests {
    proptest::proptest! {
        /// An argument quoted for the C runtime is split back unchanged.
        #[test]
        fn fuzz_quoted_arguments_split_back(args in proptest::collection::vec("[^\\x00]{0,24}", 1..5)) {
            let line = args
                .iter()
                .map(|a| nexora_platform::pty::quote_arg(a))
                .collect::<Vec<_>>()
                .join(" ");
            proptest::prop_assert_eq!(split_args(&line).ok(), Some(args));
        }

        #[test]
        fn fuzz_any_command_line_is_split_or_refused(line in proptest::prelude::any::<String>()) {
            let _ = split_args(&line);
        }
    }

    use std::path::PathBuf;

    use super::*;

    #[test]
    fn arguments_are_split_like_windows() {
        assert_eq!(split_args("").unwrap(), Vec::<String>::new());
        assert_eq!(split_args(r#"-a "b c"  d"#).unwrap(), ["-a", "b c", "d"]);
        assert_eq!(split_args(r#"say \"hi\""#).unwrap(), ["say", r#""hi""#]);
        assert_eq!(split_args(r#""C:\dir\\" x"#).unwrap(), [r"C:\dir\", "x"]);
        assert_eq!(split_args(r"a\\b").unwrap(), [r"a\\b"]);
        assert!(split_args(r#""open"#).is_err());
    }

    #[test]
    fn wsl_distributions_are_read_and_filtered() {
        let out = "\u{feff}Ubuntu\r\ndocker-desktop\r\nDebian\r\n\r\nUbuntu\r\nbad name\r\n";
        assert_eq!(parse_wsl_list(out), ["Ubuntu", "Debian"]);
    }

    #[test]
    fn commands_run_as_arguments_of_some_shells() {
        assert_eq!(
            ShellKind::Pwsh.run_args("npm test").unwrap(),
            ["-NoLogo", "-Command", "npm test"]
        );
        assert!(ShellKind::Cmd.run_args("dir").is_none());
    }

    #[cfg(windows)]
    #[test]
    fn the_shells_of_this_computer_are_found() {
        let root = std::env::var("SystemRoot").unwrap();
        let sys = System {
            getenv: Box::new(|k| std::env::var(k).unwrap_or_default()),
            look_path: Box::new(|_| None),
            wsl: Box::new(|| vec!["Ubuntu".into()]),
        };
        let custom = CustomShell {
            path: format!(r"{root}\System32\cmd.exe"),
            args: "/k echo".into(),
        };
        let shells = Detector::new(sys).detect(&custom);
        let cmd = shells.iter().find(|s| s.kind == ShellKind::Cmd).unwrap();
        assert!(cmd.path.is_absolute());
        assert_eq!(shells.iter().filter(|s| s.default).count(), 1);
        let wsl = shells.iter().find(|s| s.id == "wsl:Ubuntu").unwrap();
        assert_eq!(wsl.args, ["-d", "Ubuntu"]);
        let custom = shells.iter().find(|s| s.kind == ShellKind::Custom).unwrap();
        assert_eq!(
            (custom.error, custom.args.clone()),
            (None, vec!["/k".into(), "echo".into()])
        );
        let bad = Detector::custom(&CustomShell {
            path: "tool.exe".into(),
            args: String::new(),
        });
        assert_eq!(bad.error, Some(ErrorCode::PathInvalid));
        let missing = Detector::custom(&CustomShell {
            path: PathBuf::from(&root).join("nope.exe").display().to_string(),
            args: String::new(),
        });
        assert_eq!(missing.error, Some(ErrorCode::PathNotFound));
    }
}
