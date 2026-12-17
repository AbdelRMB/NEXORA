//! The folders a scan skips: system folders, caches and dependencies, the
//! exclusions of the user, and the folders holding a `.nexora-ignore` file.

use std::collections::HashMap;
use std::path::{MAIN_SEPARATOR, Path};

use nexora_core::{AppError, ErrorCode, pathguard};
use regex::Regex;

/// How an exclusion matches a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RuleKind {
    /// This exact folder (and everything below).
    Path,
    /// Any folder with this name, at any level.
    Name,
    /// Any folder whose path ends with these components.
    Suffix,
    /// The whole path of a folder: `*` and `?` within a name, `**` across
    /// folders. A relative glob matches at any level (`backup*` is
    /// `**/backup*`); a trailing `/**` is ignored, the folder being skipped
    /// with everything below.
    Glob,
    /// A folder name skipped only inside a project: `build` or `dist` next
    /// to a manifest is output, elsewhere it may be a repository named
    /// `build`.
    BuildOutput,
}

impl RuleKind {
    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            RuleKind::Path => "path",
            RuleKind::Name => "name",
            RuleKind::Suffix => "suffix",
            RuleKind::Glob => "glob",
            RuleKind::BuildOutput => "buildOutput",
        }
    }

    /// Reads a stored kind.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "path" => Some(RuleKind::Path),
            "name" => Some(RuleKind::Name),
            "suffix" => Some(RuleKind::Suffix),
            "glob" => Some(RuleKind::Glob),
            "buildOutput" => Some(RuleKind::BuildOutput),
            _ => None,
        }
    }
}

/// Where an exclusion comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RuleSource {
    /// Operating system folders.
    System,
    /// Caches and dependency folders.
    Default,
    /// Added by the user.
    User,
}

impl RuleSource {
    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            RuleSource::System => "system",
            RuleSource::Default => "default",
            RuleSource::User => "user",
        }
    }
}

/// One exclusion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    /// Identifies a rule of the user; empty for built-in rules.
    pub id: String,
    /// How it matches.
    pub kind: RuleKind,
    /// What it matches.
    pub pattern: String,
    /// Where it comes from.
    pub source: RuleSource,
    /// Limits the rule to a folder (a volume root, a project…); empty
    /// applies everywhere.
    pub scope: String,
}

impl Rule {
    /// A built-in rule.
    #[must_use]
    pub fn new(kind: RuleKind, pattern: impl Into<String>, source: RuleSource) -> Self {
        Self {
            id: String::new(),
            kind,
            pattern: pattern.into(),
            source,
            scope: String::new(),
        }
    }

    /// Checks a rule of the user and returns it cleaned: a path or a scope
    /// is absolute and clean, a name has no separator, a glob compiles.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`field`: `pattern` or `kind`), and the errors of
    /// `pathguard::clean`.
    pub fn validate(mut self) -> Result<Self, AppError> {
        let invalid = |field: &str| AppError::new(ErrorCode::InvalidArgument).param("field", field);
        self.pattern = self.pattern.trim().to_string();
        if self.pattern.is_empty()
            || self.pattern.len() > MAX_PATTERN_LENGTH
            || self.scope.len() > MAX_PATTERN_LENGTH
        {
            return Err(invalid("pattern"));
        }
        match self.kind {
            RuleKind::Path => self.pattern = pathguard::clean(&self.pattern)?.display().to_string(),
            RuleKind::Name => {
                if self.pattern.contains(['/', '\\']) || self.pattern == "." || self.pattern == ".." {
                    return Err(invalid("pattern"));
                }
            }
            RuleKind::Glob => {
                compile_glob(&self.pattern, false).ok_or_else(|| invalid("pattern"))?;
            }
            RuleKind::Suffix | RuleKind::BuildOutput => return Err(invalid("kind")),
        }
        if !self.scope.is_empty() {
            self.scope = pathguard::clean(&self.scope)?.display().to_string();
        }
        Ok(self)
    }
}

/// Longest pattern and scope of a rule.
pub const MAX_PATTERN_LENGTH: usize = 1024;

/// A glob as a regular expression on a path written with `/`; `None` when
/// it is empty or does not compile.
fn compile_glob(pattern: &str, fold_case: bool) -> Option<Regex> {
    let p = pattern.trim().replace('\\', "/");
    let p = p.strip_suffix("/**").unwrap_or(&p).trim_end_matches('/');
    if p.is_empty() {
        return None;
    }
    let bytes = p.as_bytes();
    let absolute = p.starts_with('/') || (bytes.len() >= 2 && bytes[1] == b':');
    let p = if absolute || p.starts_with("**/") {
        p.to_string()
    } else {
        format!("**/{p}")
    };
    let mut out = String::from(if fold_case { "(?i)^" } else { "^" });
    let mut rest = p.as_str();
    while let Some(c) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("**/") {
            out.push_str("(?:.*/)?");
            rest = after;
        } else if let Some(after) = rest.strip_prefix("**") {
            out.push_str(".*");
            rest = after;
        } else {
            match c {
                '*' => out.push_str("[^/]*"),
                '?' => out.push_str("[^/]"),
                c => out.push_str(&regex::escape(c.encode_utf8(&mut [0; 4]))),
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    out.push('$');
    Regex::new(&out).ok()
}

/// The file that excludes its folder from scans.
pub const IGNORE_FILE: &str = ".nexora-ignore";

/// Dependency and tool folders skipped at any level.
const DEFAULT_NAMES: &[&str] = &[
    "node_modules",
    "bower_components",
    "jspm_packages",
    ".pnpm-store",
    ".venv",
    "venv",
    "__pycache__",
    ".tox",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    ".gradle",
    ".idea",
    ".vs",
    ".terraform",
    ".rustup",
    ".npm",
    ".yarn-cache",
];

/// Build output folders, skipped inside a project only.
const BUILD_OUTPUT_NAMES: &[&str] = &[
    "target",
    "dist",
    "build",
    "out",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".output",
    ".angular",
    ".turbo",
    "Pods",
    "DerivedData",
    "obj",
    "bin",
];

/// Cache and tool folders recognised by the end of their path, in any user
/// profile (written with `/`).
const DEFAULT_SUFFIXES: &[&str] = &[
    "AppData/Local/Temp",
    "AppData/Local/Packages",
    "AppData/Local/Microsoft",
    "AppData/Roaming/Microsoft",
    "AppData/Local/Programs",
    "AppData/Roaming/Code",
    "AppData/Local/Google/Chrome",
    "AppData/Local/BraveSoftware",
    "AppData/Local/Mozilla",
    "AppData/Roaming/Mozilla",
    "AppData/Roaming/Opera Software",
    "AppData/Local/npm-cache",
    "AppData/Roaming/npm-cache",
    "AppData/Local/pnpm",
    "AppData/Local/Yarn",
    "AppData/Local/pip",
    "AppData/Local/NuGet",
    "AppData/Local/JetBrains",
    "AppData/Local/Docker",
    "go/pkg/mod",
    ".cargo/registry",
    ".cargo/git",
    ".m2/repository",
    ".nuget/packages",
    ".cache",
    ".vscode/extensions",
    ".vscode-server",
    ".cursor/extensions",
    "Library/Caches",
    "Library/Containers",
    "Library/Developer/Xcode/DerivedData",
];

/// Folders at the root of every Windows volume.
const WINDOWS_VOLUME_FOLDERS: &[&str] = &[
    "$Recycle.Bin",
    "System Volume Information",
    "Recovery",
    "PerfLogs",
    "$WinREAgent",
    "Config.Msi",
    "MSOCache",
    "Windows.old",
    "$SysReset",
    "$Windows.~BT",
    "$Windows.~WS",
];

/// What the default exclusions depend on.
#[derive(Clone, Debug, Default)]
pub struct Environment {
    /// `windows`, `linux`, `macos`.
    pub os: String,
    /// The system folders (`SystemRoot`, `ProgramFiles`…), read from the
    /// environment.
    pub system_dirs: Vec<String>,
    /// Mount points of the known volumes.
    pub volume_roots: Vec<String>,
    /// Folders of NEXORA itself.
    pub app_dirs: Vec<String>,
}

impl Environment {
    /// The environment of this computer: the system folders from the
    /// environment variables.
    #[must_use]
    pub fn current(volume_roots: Vec<String>, app_dirs: Vec<String>) -> Self {
        let system_dirs = [
            "SystemRoot",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramW6432",
            "ProgramData",
        ]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .collect();
        Self {
            os: std::env::consts::OS.to_string(),
            system_dirs,
            volume_roots,
            app_dirs,
        }
    }
}

/// The built-in exclusions for `env`.
#[must_use]
pub fn default_rules(env: &Environment) -> Vec<Rule> {
    let mut rules = Vec::new();
    let mut add = |kind: RuleKind, source: RuleSource, patterns: &mut dyn Iterator<Item = String>| {
        rules.extend(
            patterns
                .filter(|p| !p.is_empty())
                .map(|p| Rule::new(kind, p, source)),
        );
    };
    if env.os == "windows" {
        add(
            RuleKind::Path,
            RuleSource::System,
            &mut env.system_dirs.iter().cloned(),
        );
        for root in &env.volume_roots {
            add(
                RuleKind::Path,
                RuleSource::System,
                &mut WINDOWS_VOLUME_FOLDERS
                    .iter()
                    .map(|name| Path::new(root).join(name).display().to_string()),
            );
        }
    } else {
        add(
            RuleKind::Path,
            RuleSource::System,
            &mut [
                "/proc",
                "/sys",
                "/dev",
                "/run",
                "/snap",
                "/var/lib/docker",
                "/var/lib/containers",
                "/System",
                "/Library/Caches",
                "/private/var",
                "/Volumes/Recovery",
            ]
            .iter()
            .map(ToString::to_string),
        );
    }
    add(
        RuleKind::Path,
        RuleSource::Default,
        &mut env.app_dirs.iter().cloned(),
    );
    add(
        RuleKind::Name,
        RuleSource::Default,
        &mut DEFAULT_NAMES.iter().map(ToString::to_string),
    );
    add(
        RuleKind::BuildOutput,
        RuleSource::Default,
        &mut BUILD_OUTPUT_NAMES.iter().map(ToString::to_string),
    );
    add(
        RuleKind::Suffix,
        RuleSource::Default,
        &mut DEFAULT_SUFFIXES.iter().map(ToString::to_string),
    );
    rules
}

/// Decides which folders are skipped. Names and paths are matched through
/// hash tables; it is safe to share once built.
#[derive(Debug, Default)]
pub struct Matcher {
    fold_case: bool,
    names: HashMap<String, Rule>,
    build_outputs: HashMap<String, Rule>,
    paths: HashMap<String, Rule>,
    suffixes: Vec<(String, Rule)>,
    globs: Vec<(Regex, Rule)>,
    // The rules limited to a folder, checked one by one (there are few).
    scoped: Vec<Matcher>,
    scope: String,
}

impl Matcher {
    /// Compiles `rules`. A rule with a scope only applies inside its
    /// folder. An invalid glob is ignored.
    #[must_use]
    pub fn new(rules: &[Rule]) -> Self {
        let mut m = Self::empty();
        let mut scoped: HashMap<String, usize> = HashMap::new();
        for rule in rules {
            if rule.scope.is_empty() {
                m.add(rule);
                continue;
            }
            let Ok(clean) = pathguard::clean(&rule.scope) else {
                continue;
            };
            let key = pathguard::key(&clean);
            let index = *scoped.entry(key).or_insert_with(|| {
                let mut sm = Self::empty();
                sm.scope = clean.display().to_string();
                m.scoped.push(sm);
                m.scoped.len() - 1
            });
            m.scoped[index].add(rule);
        }
        m
    }

    fn empty() -> Self {
        Self {
            fold_case: cfg!(any(windows, target_os = "macos")),
            ..Self::default()
        }
    }

    fn add(&mut self, rule: &Rule) {
        match rule.kind {
            RuleKind::Name => {
                self.names.insert(self.fold(&rule.pattern), rule.clone());
            }
            RuleKind::BuildOutput => {
                self.build_outputs.insert(self.fold(&rule.pattern), rule.clone());
            }
            RuleKind::Path => {
                if let Ok(clean) = pathguard::clean(&rule.pattern) {
                    self.paths.insert(pathguard::key(&clean), rule.clone());
                }
            }
            RuleKind::Suffix => {
                let tail = format!(
                    "{MAIN_SEPARATOR}{}",
                    rule.pattern
                        .trim_matches(['/', '\\'])
                        .replace(['/', '\\'], MAIN_SEPARATOR.encode_utf8(&mut [0; 4]))
                );
                self.suffixes.push((self.fold(&tail), rule.clone()));
            }
            RuleKind::Glob => {
                if let Some(re) = compile_glob(&rule.pattern, self.fold_case) {
                    self.globs.push((re, rule.clone()));
                }
            }
        }
    }

    /// Lower-cases names where the file system ignores case.
    fn fold(&self, s: &str) -> String {
        if self.fold_case {
            s.to_lowercase()
        } else {
            s.to_string()
        }
    }

    /// The rule skipping the folder `path` (named `name`), if any.
    /// `in_project` is true when its parent is a project, which also skips
    /// build output folders.
    #[must_use]
    pub fn match_dir(&self, path: &str, name: &str, in_project: bool) -> Option<&Rule> {
        let folded = self.fold(name);
        if let Some(rule) = self.names.get(&folded) {
            return Some(rule);
        }
        if in_project && let Some(rule) = self.build_outputs.get(&folded) {
            return Some(rule);
        }
        if !self.paths.is_empty()
            && let Some(rule) = self.paths.get(&pathguard::key(Path::new(path)))
        {
            return Some(rule);
        }
        if !self.suffixes.is_empty() {
            let key = self.fold(path);
            if let Some((_, rule)) = self
                .suffixes
                .iter()
                .find(|(tail, _)| key.ends_with(tail.as_str()))
            {
                return Some(rule);
            }
        }
        if !self.globs.is_empty() {
            let slashed = path.replace('\\', "/");
            if let Some((_, rule)) = self.globs.iter().find(|(re, _)| re.is_match(&slashed)) {
                return Some(rule);
            }
        }
        self.scoped
            .iter()
            .filter(|sm| pathguard::within(Path::new(&sm.scope), Path::new(path)))
            .find_map(|sm| sm.match_dir(path, name, in_project))
    }

    /// The rule excluding `path` or one of its parents, if any. Build output
    /// folders are not considered: they depend on the content of the parent
    /// folder.
    #[must_use]
    pub fn explain(&self, path: &str) -> Option<&Rule> {
        let mut current = Path::new(path);
        loop {
            let name = current.file_name().map_or_else(
                || current.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            if let Some(rule) = self.match_dir(&current.display().to_string(), &name, false) {
                return Some(rule);
            }
            current = current.parent()?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(p: &str) -> String {
        if cfg!(windows) {
            format!("C:{}", p.replace('/', "\\"))
        } else {
            p.to_string()
        }
    }

    #[test]
    fn names_build_outputs_and_suffixes_are_skipped() {
        let env = Environment {
            os: std::env::consts::OS.to_string(),
            ..Environment::default()
        };
        let m = Matcher::new(&default_rules(&env));
        let modules = path("/src/app/node_modules");
        assert!(m.match_dir(&modules, "node_modules", false).is_some());
        let build = path("/src/app/build");
        assert!(m.match_dir(&build, "build", false).is_none());
        assert!(m.match_dir(&build, "build", true).is_some());
        let temp = path("/Users/me/AppData/Local/Temp");
        assert_eq!(
            m.match_dir(&temp, "Temp", false).map(|r| r.kind),
            Some(RuleKind::Suffix)
        );
        let inside = path("/Users/me/AppData/Local/Temp/x/y");
        assert!(m.explain(&inside).is_some());
        assert!(m.explain(&path("/Users/me/code/app")).is_none());
    }

    #[test]
    fn globs_match_at_any_level_unless_absolute() {
        let rules = [Rule::new(RuleKind::Glob, "backup*", RuleSource::User)];
        let m = Matcher::new(&rules);
        assert!(
            m.match_dir(&path("/a/b/backup-2024"), "backup-2024", false)
                .is_some()
        );
        assert!(m.match_dir(&path("/a/b/mybackup"), "mybackup", false).is_none());
        let deep = Matcher::new(&[Rule::new(RuleKind::Glob, "**/cache/**", RuleSource::User)]);
        assert!(deep.match_dir(&path("/x/cache"), "cache", false).is_some());
        let re = compile_glob("/srv/*/tmp", false).unwrap();
        assert!(re.is_match("/srv/a/tmp"));
        assert!(!re.is_match("/srv/a/b/tmp"));
    }

    #[test]
    fn scoped_rules_apply_inside_their_folder_only() {
        let mut rule = Rule::new(RuleKind::Name, "data", RuleSource::User);
        rule.scope = path("/work");
        let m = Matcher::new(&[rule]);
        assert!(m.match_dir(&path("/work/a/data"), "data", false).is_some());
        assert!(m.match_dir(&path("/other/data"), "data", false).is_none());
    }

    #[test]
    fn rules_of_the_user_are_validated() {
        let name = |p: &str| Rule::new(RuleKind::Name, p, RuleSource::User).validate();
        assert!(name("cache").is_ok());
        assert!(name("a/b").is_err());
        assert!(name("..").is_err());
        assert!(name("  ").is_err());
        assert!(
            Rule::new(RuleKind::Glob, "/**", RuleSource::User)
                .validate()
                .is_err()
        );
        assert!(
            Rule::new(RuleKind::Suffix, "x", RuleSource::User)
                .validate()
                .is_err()
        );
        let p = Rule::new(RuleKind::Path, path("/a/./b/"), RuleSource::User)
            .validate()
            .unwrap();
        assert_eq!(p.pattern, path("/a/b"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_system_folders_are_skipped() {
        let env = Environment {
            os: "windows".into(),
            system_dirs: vec![r"C:\Windows".into()],
            volume_roots: vec![r"D:\".into()],
            app_dirs: vec![r"C:\Users\me\AppData\Roaming\NEXORA".into()],
        };
        let m = Matcher::new(&default_rules(&env));
        assert_eq!(
            m.match_dir(r"C:\WINDOWS", "WINDOWS", false).map(|r| r.source),
            Some(RuleSource::System)
        );
        assert!(m.match_dir(r"D:\$Recycle.Bin", "$Recycle.Bin", false).is_some());
        assert!(m.explain(r"C:\Users\me\AppData\Roaming\NEXORA\logs").is_some());
    }
}
