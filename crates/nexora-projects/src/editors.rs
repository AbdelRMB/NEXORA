//! The code editors installed on the computer, and the command line that
//! opens a project, or a file at a position, in each of them.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use nexora_core::{AppError, ErrorCode};

use crate::glob::glob;

/// The family of an editor: it decides the command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// VS Code and its forks (Cursor).
    VsCode,
    /// `JetBrains` IDEs.
    JetBrains,
    /// Visual Studio.
    VisualStudio,
    /// Sublime Text.
    Sublime,
    /// A command line of the user.
    Custom,
}

impl Kind {
    /// The stable text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Kind::VsCode => "vscode",
            Kind::JetBrains => "jetbrains",
            Kind::VisualStudio => "visualstudio",
            Kind::Sublime => "sublime",
            Kind::Custom => "custom",
        }
    }
}

/// An installed editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Editor {
    /// Stable: `vscode`, `cursor`, `jetbrains:goland`…
    pub id: String,
    /// Product name, not translated.
    pub name: String,
    /// Family.
    pub kind: Kind,
    /// Absolute path of the executable.
    pub path: PathBuf,
    /// The custom command line ([`Kind::Custom`]) with `{path}`, `{file}`,
    /// `{line}` and `{column}`.
    pub args: Vec<String>,
}

/// What to open: a folder, or a file (in its project folder) at a position.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Target {
    /// Project folder; always set.
    pub folder: String,
    /// File to show; empty: the folder only.
    pub file: String,
    /// 0: none.
    pub line: u32,
    /// 0: none.
    pub column: u32,
}

/// Longest custom command line, in characters.
pub const MAX_CUSTOM_COMMAND: usize = 1024;

/// Lists the paths under a folder that match a pattern.
pub type GlobFn = dyn Fn(&Path, &str) -> Vec<PathBuf> + Send + Sync;

/// What detection reads; replaced by tests.
pub struct System {
    /// An environment variable, empty when unset.
    pub getenv: Box<dyn Fn(&str) -> String + Send + Sync>,
    /// Whether a regular file exists at the path.
    pub is_file: Box<dyn Fn(&Path) -> bool + Send + Sync>,
    /// The paths under a folder matching a pattern written with `/`.
    pub glob: Box<GlobFn>,
}

impl std::fmt::Debug for System {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("System").finish_non_exhaustive()
    }
}

impl Default for System {
    /// The real computer.
    fn default() -> Self {
        Self {
            getenv: Box::new(|key| std::env::var(key).unwrap_or_default()),
            is_file: Box::new(|path| std::fs::metadata(path).is_ok_and(|m| m.is_file())),
            glob: Box::new(glob),
        }
    }
}

/// The executable of each `JetBrains` IDE, its id and name.
const JETBRAINS_IDES: &[(&str, &str, &str)] = &[
    ("idea64.exe", "jetbrains:idea", "IntelliJ IDEA"),
    ("goland64.exe", "jetbrains:goland", "GoLand"),
    ("webstorm64.exe", "jetbrains:webstorm", "WebStorm"),
    ("pycharm64.exe", "jetbrains:pycharm", "PyCharm"),
    ("rider64.exe", "jetbrains:rider", "Rider"),
    ("clion64.exe", "jetbrains:clion", "CLion"),
    ("phpstorm64.exe", "jetbrains:phpstorm", "PhpStorm"),
    ("rustrover64.exe", "jetbrains:rustrover", "RustRover"),
    ("rubymine64.exe", "jetbrains:rubymine", "RubyMine"),
    ("datagrip64.exe", "jetbrains:datagrip", "DataGrip"),
];

fn editor(id: &str, name: &str, kind: Kind, path: PathBuf) -> Editor {
    Editor {
        id: id.to_string(),
        name: name.to_string(),
        kind,
        path,
        args: Vec::new(),
    }
}

/// The editors installed on Windows, in the order they are offered.
/// `custom`, when not empty, adds the custom command line.
#[must_use]
pub fn detect(sys: &System, custom: &str) -> Vec<Editor> {
    let mut out: Vec<Editor> = Vec::new();
    let mut add = |e: Editor| {
        if !out.iter().any(|o| o.id == e.id) && e.path.is_absolute() && (sys.is_file)(&e.path) {
            out.push(e);
        }
    };
    let local = PathBuf::from((sys.getenv)("LOCALAPPDATA"));
    let programs = PathBuf::from((sys.getenv)("ProgramFiles"));
    let programs_x86 = PathBuf::from((sys.getenv)("ProgramFiles(x86)"));
    if !local.as_os_str().is_empty() || !programs.as_os_str().is_empty() {
        for dir in [
            local.join("Programs").join("Microsoft VS Code"),
            programs.join("Microsoft VS Code"),
        ] {
            add(editor(
                "vscode",
                "Visual Studio Code",
                Kind::VsCode,
                dir.join("Code.exe"),
            ));
        }
        add(editor(
            "cursor",
            "Cursor",
            Kind::VsCode,
            local.join("Programs").join("cursor").join("Cursor.exe"),
        ));
        // `JetBrains`: standalone installs, or the Toolbox's.
        let mut candidates: Vec<PathBuf> = [
            (programs.as_path(), "JetBrains/*/bin/*64.exe"),
            (local.as_path(), "Programs/*/bin/*64.exe"),
            (local.as_path(), "JetBrains/Toolbox/apps/*/*/*/bin/*64.exe"),
        ]
        .iter()
        .filter(|(root, _)| !root.as_os_str().is_empty())
        .flat_map(|(root, pattern)| (sys.glob)(root, pattern))
        .collect();
        candidates.sort();
        // Newest version folders first.
        candidates.reverse();
        let mut ides: Vec<Editor> = Vec::new();
        for path in candidates {
            let base = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().to_lowercase());
            for (exe, id, name) in JETBRAINS_IDES {
                if base == *exe && !ides.iter().any(|e| e.id == *id) && (sys.is_file)(&path) {
                    ides.push(editor(id, name, Kind::JetBrains, path.clone()));
                }
            }
        }
        ides.sort_by(|a, b| a.name.cmp(&b.name));
        for e in ides {
            add(e);
        }
        for root in [&programs, &programs_x86]
            .into_iter()
            .filter(|r| !r.as_os_str().is_empty())
        {
            let mut found = (sys.glob)(root, "Microsoft Visual Studio/*/*/Common7/IDE/devenv.exe");
            found.sort();
            found.reverse();
            for path in found {
                add(editor("visualstudio", "Visual Studio", Kind::VisualStudio, path));
            }
        }
        add(editor(
            "sublime",
            "Sublime Text",
            Kind::Sublime,
            programs.join("Sublime Text").join("sublime_text.exe"),
        ));
    }
    if !custom.is_empty()
        && let Ok(e) = parse_custom(custom)
        && (sys.is_file)(&e.path)
    {
        out.push(e);
    }
    out
}

/// Reads a custom command line: an absolute executable (`.exe`) followed by
/// arguments, with the placeholders `{path}` (the project folder), `{file}`,
/// `{line}` and `{column}`. Without placeholder, the folder is added at the
/// end.
///
/// # Errors
///
/// `INVALID_ARGUMENT` (`field`: `command`), `PATH_INVALID` for a program
/// that is not absolute.
pub fn parse_custom(command: &str) -> Result<Editor, AppError> {
    let invalid = || AppError::new(ErrorCode::InvalidArgument).param("field", "command");
    let command = command.trim();
    if command.is_empty() || command.chars().count() > MAX_CUSTOM_COMMAND || command.contains('\0') {
        return Err(invalid());
    }
    let mut args = split_args(command);
    if args.is_empty() {
        return Err(invalid());
    }
    let program = PathBuf::from(args.remove(0));
    if !is_absolute(&program) {
        return Err(AppError::new(ErrorCode::PathInvalid).param("path", program.display().to_string()));
    }
    // Batch files run through cmd.exe, which would interpret arguments.
    if !program.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        return Err(invalid());
    }
    if !args.iter().any(|a| a.contains("{path}") || a.contains("{file}")) {
        args.push("{path}".to_string());
    }
    Ok(Editor {
        id: "custom".to_string(),
        name: program
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        kind: Kind::Custom,
        path: program,
        args,
    })
}

/// An absolute Windows path (`C:\…`, `\\server\share`), or an absolute
/// path of this system.
fn is_absolute(path: &Path) -> bool {
    let text = path.to_string_lossy();
    let bytes = text.as_bytes();
    path.is_absolute()
        || text.starts_with(r"\\")
        || (bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'\\' | b'/'))
}

/// Splits a command line with the rules of Windows (`CommandLineToArgvW`):
/// the program name ends at the first space outside quotes, without
/// escapes; in the arguments, `2n` backslashes before a quote give `n`
/// backslashes and a quote, `2n + 1` give `n` and a literal quote, and `""`
/// inside quotes is a literal quote.
fn split_args(command: &str) -> Vec<String> {
    let chars: Vec<char> = command.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    // The program name.
    let mut program = String::new();
    let mut quoted = false;
    while i < chars.len() {
        match chars[i] {
            '"' => quoted = !quoted,
            ' ' | '\t' if !quoted => break,
            c => program.push(c),
        }
        i += 1;
    }
    out.push(program);
    loop {
        while i < chars.len() && matches!(chars[i], ' ' | '\t') {
            i += 1;
        }
        if i >= chars.len() {
            return out;
        }
        let mut arg = String::new();
        let mut quoted = false;
        while i < chars.len() {
            match chars[i] {
                '\\' => {
                    let start = i;
                    while i < chars.len() && chars[i] == '\\' {
                        i += 1;
                    }
                    let count = i - start;
                    if i < chars.len() && chars[i] == '"' {
                        arg.extend(std::iter::repeat_n('\\', count / 2));
                        if count % 2 == 1 {
                            arg.push('"');
                            i += 1;
                        }
                    } else {
                        arg.extend(std::iter::repeat_n('\\', count));
                    }
                    continue;
                }
                '"' if quoted && chars.get(i + 1) == Some(&'"') => {
                    arg.push('"');
                    i += 2;
                    continue;
                }
                '"' => quoted = !quoted,
                ' ' | '\t' if !quoted => break,
                c => arg.push(c),
            }
            i += 1;
        }
        out.push(arg);
    }
}

impl Editor {
    /// The arguments that open `target` in this editor.
    #[must_use]
    pub fn command(&self, t: &Target) -> Vec<String> {
        let position = |separator: &str| {
            let mut s = t.file.clone();
            if t.line > 0 {
                let _ = write!(s, "{separator}{}", t.line);
                if t.column > 0 {
                    let _ = write!(s, "{separator}{}", t.column);
                }
            }
            s
        };
        if t.file.is_empty() && self.kind != Kind::Custom {
            return vec![t.folder.clone()];
        }
        match self.kind {
            Kind::VsCode => vec![t.folder.clone(), "--goto".into(), position(":")],
            Kind::JetBrains => {
                let mut args = vec![t.folder.clone()];
                if t.line > 0 {
                    args.extend(["--line".into(), t.line.to_string()]);
                    if t.column > 0 {
                        args.extend(["--column".into(), t.column.to_string()]);
                    }
                }
                args.push(t.file.clone());
                args
            }
            Kind::VisualStudio => vec!["/Edit".into(), t.file.clone()],
            Kind::Sublime => vec![t.folder.clone(), position(":")],
            Kind::Custom => {
                let file = if t.file.is_empty() { &t.folder } else { &t.file };
                self.args
                    .iter()
                    .map(|a| {
                        a.replace("{path}", &t.folder)
                            .replace("{file}", file)
                            .replace("{line}", &t.line.max(1).to_string())
                            .replace("{column}", &t.column.max(1).to_string())
                    })
                    .collect()
            }
        }
    }
}

/// Starts a detached program: `nexora_process::Runner::launch`.
pub type Launcher<'a> = &'a dyn Fn(&Path, &[OsString], Option<&str>) -> Result<(), AppError>;

/// Opens `target` in `editor`. Folder and file must be absolute; they are
/// passed as separate arguments, never through a shell.
///
/// # Errors
///
/// `INVALID_ARGUMENT` (`field`: `path`), and the errors of `launch`.
pub fn open(launch: Launcher<'_>, editor: &Editor, target: &Target) -> Result<(), AppError> {
    let absolute = |p: &str| is_absolute(Path::new(p));
    if !absolute(&target.folder) || (!target.file.is_empty() && !absolute(&target.file)) {
        return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "path"));
    }
    let args: Vec<OsString> = editor.command(target).into_iter().map(OsString::from).collect();
    launch(&editor.path, &args, Some(&target.folder))
}

/// The editor `id` among `editors`, or the first one when `id` is empty or
/// not installed; `None` when no editor is installed.
#[must_use]
pub fn pick<'a>(editors: &'a [Editor], id: &str) -> Option<&'a Editor> {
    editors.iter().find(|e| e.id == id).or_else(|| editors.first())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn system(files: &[&str]) -> System {
        let files: HashSet<PathBuf> = files.iter().map(PathBuf::from).collect();
        let listed: Vec<PathBuf> = files.iter().cloned().collect();
        System {
            getenv: Box::new(|key| match key {
                "LOCALAPPDATA" => r"C:\Users\me\AppData\Local".into(),
                "ProgramFiles" => r"C:\Program Files".into(),
                "ProgramFiles(x86)" => r"C:\Program Files (x86)".into(),
                _ => String::new(),
            }),
            is_file: Box::new(move |p| files.contains(p)),
            // Every listed file under the root whose relative path matches.
            glob: Box::new(move |root, pattern| {
                listed
                    .iter()
                    .filter(|f| {
                        f.strip_prefix(root).is_ok_and(|rel| {
                            let rel = rel.to_string_lossy().replace('\\', "/");
                            let parts: Vec<&str> = rel.split('/').collect();
                            let wanted: Vec<&str> = pattern.split('/').collect();
                            parts.len() == wanted.len()
                                && parts.iter().zip(&wanted).all(|(p, w)| crate::glob::matches(w, p))
                        })
                    })
                    .cloned()
                    .collect()
            }),
        }
    }

    #[cfg(windows)]
    #[test]
    fn installed_editors_are_listed_in_order() {
        let sys = system(&[
            r"C:\Users\me\AppData\Local\Programs\Microsoft VS Code\Code.exe",
            r"C:\Program Files\JetBrains\GoLand 2024.1\bin\goland64.exe",
            r"C:\Program Files\JetBrains\GoLand 2025.2\bin\goland64.exe",
            r"C:\Users\me\AppData\Local\JetBrains\Toolbox\apps\IDEA-U\ch-0\241.1\bin\idea64.exe",
            r"C:\Program Files\Microsoft Visual Studio\2022\Community\Common7\IDE\devenv.exe",
            r"C:\Tools\ed.exe",
        ]);
        let editors = detect(&sys, r#"C:\Tools\ed.exe --open "{path}""#);
        let ids: Vec<&str> = editors.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "vscode",
                "jetbrains:goland",
                "jetbrains:idea",
                "visualstudio",
                "custom"
            ]
        );
        assert!(editors[1].path.to_string_lossy().contains("2025.2"));
        assert_eq!(pick(&editors, "jetbrains:idea").unwrap().name, "IntelliJ IDEA");
        assert_eq!(pick(&editors, "sublime").unwrap().id, "vscode");
        assert!(pick(&[], "").is_none());
    }

    #[test]
    fn command_lines_open_a_folder_or_a_position() {
        let folder = r"C:\code\app".to_string();
        let file = r"C:\code\app\main.go".to_string();
        let at = Target {
            folder: folder.clone(),
            file: file.clone(),
            line: 12,
            column: 3,
        };
        let only = Target {
            folder: folder.clone(),
            ..Target::default()
        };
        let code = editor("vscode", "Code", Kind::VsCode, PathBuf::from(r"C:\c.exe"));
        assert_eq!(code.command(&only), std::slice::from_ref(&folder));
        assert_eq!(
            code.command(&at),
            [folder.clone(), "--goto".into(), format!("{file}:12:3")]
        );
        let jb = editor(
            "jetbrains:goland",
            "GoLand",
            Kind::JetBrains,
            PathBuf::from(r"C:\g.exe"),
        );
        assert_eq!(
            jb.command(&at),
            [
                folder.clone(),
                "--line".into(),
                "12".into(),
                "--column".into(),
                "3".into(),
                file.clone()
            ]
        );
        let vs = editor(
            "visualstudio",
            "VS",
            Kind::VisualStudio,
            PathBuf::from(r"C:\d.exe"),
        );
        assert_eq!(vs.command(&at), ["/Edit".to_string(), file.clone()]);
        let custom = parse_custom(r#""C:\Program Files\Ed\ed.exe" -g {file}:{line}"#).unwrap();
        assert_eq!(custom.path, PathBuf::from(r"C:\Program Files\Ed\ed.exe"));
        assert_eq!(custom.command(&only), ["-g".to_string(), format!("{folder}:1")]);
    }

    #[test]
    fn custom_command_lines_are_checked() {
        assert_eq!(parse_custom("  ").unwrap_err().code(), ErrorCode::InvalidArgument);
        assert_eq!(
            parse_custom("ed.exe {path}").unwrap_err().code(),
            ErrorCode::PathInvalid
        );
        assert_eq!(
            parse_custom(r"C:\x\run.bat").unwrap_err().code(),
            ErrorCode::InvalidArgument
        );
        let long = format!(r"C:\x\e.exe {}", "a".repeat(MAX_CUSTOM_COMMAND));
        assert!(parse_custom(&long).is_err());
        let plain = parse_custom(r"C:\x\e.exe --new").unwrap();
        assert_eq!(plain.args, ["--new", "{path}"]);
    }

    #[test]
    fn command_lines_are_split_like_windows() {
        assert_eq!(
            split_args(r#""C:\Program Files\a.exe" x "y z" a\\\"b c\\"#),
            [r"C:\Program Files\a.exe", "x", "y z", r#"a\"b"#, r"c\\"]
        );
        assert_eq!(
            split_args(r#"C:\a.exe "say ""hi""""#),
            [r"C:\a.exe", r#"say "hi""#]
        );
    }

    #[test]
    fn only_absolute_targets_are_opened() {
        let code = editor("vscode", "Code", Kind::VsCode, PathBuf::from(r"C:\c.exe"));
        let launched = std::sync::Mutex::new(Vec::new());
        let launch = |program: &Path, args: &[OsString], dir: Option<&str>| {
            launched
                .lock()
                .unwrap()
                .push((program.to_path_buf(), args.to_vec(), dir.map(str::to_string)));
            Ok(())
        };
        let relative = Target {
            folder: "code".into(),
            ..Target::default()
        };
        assert_eq!(
            open(&launch, &code, &relative).unwrap_err().code(),
            ErrorCode::InvalidArgument
        );
        let target = Target {
            folder: r"C:\code".into(),
            ..Target::default()
        };
        open(&launch, &code, &target).unwrap();
        let launched = launched.into_inner().unwrap();
        assert_eq!(launched.len(), 1);
        assert_eq!(launched[0].1, [OsString::from(r"C:\code")]);
        assert_eq!(launched[0].2.as_deref(), Some(r"C:\code"));
    }
}
