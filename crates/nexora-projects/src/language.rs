//! The main language of a project, guessed from the extensions of a
//! bounded sample of its file names.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::UNIX_EPOCH;

use crate::glob;
use crate::markers::extension;

/// File extensions (lower case) and their language.
static EXTENSION_LANGUAGES: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    [
        (".go", "go"),
        (".rs", "rust"),
        (".py", "python"),
        (".pyw", "python"),
        (".ts", "typescript"),
        (".tsx", "typescript"),
        (".mts", "typescript"),
        (".cts", "typescript"),
        (".js", "javascript"),
        (".jsx", "javascript"),
        (".mjs", "javascript"),
        (".cjs", "javascript"),
        (".java", "java"),
        (".kt", "kotlin"),
        (".kts", "kotlin"),
        (".scala", "scala"),
        (".groovy", "groovy"),
        (".cs", "csharp"),
        (".fs", "fsharp"),
        (".vb", "vbnet"),
        (".c", "c"),
        (".h", "c"),
        (".cpp", "cpp"),
        (".cc", "cpp"),
        (".cxx", "cpp"),
        (".hpp", "cpp"),
        (".hh", "cpp"),
        (".php", "php"),
        (".rb", "ruby"),
        (".swift", "swift"),
        (".m", "objectivec"),
        (".dart", "dart"),
        (".ex", "elixir"),
        (".exs", "elixir"),
        (".erl", "erlang"),
        (".hs", "haskell"),
        (".lua", "lua"),
        (".zig", "zig"),
        (".nim", "nim"),
        (".jl", "julia"),
        (".r", "r"),
        (".clj", "clojure"),
        (".vue", "vue"),
        (".svelte", "svelte"),
        (".sh", "shell"),
        (".bash", "shell"),
        (".ps1", "powershell"),
        (".sql", "sql"),
    ]
    .into_iter()
    .collect()
});

/// The language a marker technology stands for.
const MARKER_LANGUAGES: &[(&str, &str)] = &[
    ("node", "javascript"),
    ("deno", "typescript"),
    ("typescript", "typescript"),
    ("go", "go"),
    ("rust", "rust"),
    ("python", "python"),
    ("java", "java"),
    ("kotlin", "kotlin"),
    ("csharp", "csharp"),
    ("fsharp", "fsharp"),
    ("vbnet", "vbnet"),
    ("php", "php"),
    ("ruby", "ruby"),
    ("dart", "dart"),
    ("swift", "swift"),
    ("elixir", "elixir"),
];

/// Folders never sampled: dependencies, build output, tools.
const SKIPPED_DIRS: &[&str] = &[
    "node_modules",
    "vendor",
    "dist",
    "build",
    "target",
    "out",
    "bin",
    "obj",
    "__pycache__",
    "venv",
    "Pods",
    "DerivedData",
    "coverage",
];

/// Bounds of the sample.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SampleLimits {
    /// 0: 5,000.
    pub max_files: usize,
    /// 0: 6.
    pub max_depth: usize,
}

/// The result of [`sample_language`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanguageSample {
    /// Empty when no source file was seen.
    pub language: String,
    /// Files whose name was read.
    pub files: usize,
    /// Source files per language.
    pub counts: BTreeMap<String, usize>,
    /// Latest modification time among the sampled files (Unix
    /// milliseconds, 0 when unknown).
    pub modified: i64,
}

/// Guesses the main language of the project at `dir` from the extensions
/// of a bounded sample of its files (names only: no file is opened, so
/// cloud placeholders are never downloaded), weighted by the marker
/// `technologies`. Hidden folders, dependency and build folders, and the
/// patterns of the root `.gitignore` are skipped.
#[must_use]
pub fn sample_language(dir: &Path, technologies: &[String], limits: SampleLimits) -> LanguageSample {
    let max_files = if limits.max_files == 0 {
        5000
    } else {
        limits.max_files
    };
    let max_depth = if limits.max_depth == 0 {
        6
    } else {
        limits.max_depth
    };
    let ignore = Gitignore::read(dir);
    let mut res = LanguageSample::default();
    let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::from([(dir.to_path_buf(), 0)]);
    'walk: while let Some((path, depth)) = queue.pop_front() {
        if res.files >= max_files {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&path) else {
            continue;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let full = path.join(&name);
            let rel = full
                .strip_prefix(dir)
                .map_or_default(|r| r.to_string_lossy().replace('\\', "/"));
            if ignore.matches(&rel, kind.is_dir()) {
                continue;
            }
            if kind.is_dir() {
                if name.starts_with('.') || SKIPPED_DIRS.contains(&name.as_str()) || depth + 1 > max_depth {
                    continue;
                }
                queue.push_back((full, depth + 1));
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            res.files += 1;
            // Read from the folder listing: no file is opened.
            if let Some(ms) = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .and_then(|d| i64::try_from(d.as_millis()).ok())
            {
                res.modified = res.modified.max(ms);
            }
            let lower = name.to_lowercase();
            if let Some(lang) = EXTENSION_LANGUAGES.get(extension(&lower)) {
                *res.counts.entry((*lang).to_string()).or_default() += 1;
            }
            if res.files >= max_files {
                break 'walk;
            }
        }
    }
    res.language = pick_language(&res.counts, technologies);
    res
}

/// Weighs the counts with the markers: a marker is worth a tenth of the
/// source files seen (10 at least), so a Go module with a few scripts stays
/// a Go project. Ties go to the first language by name.
fn pick_language(counts: &BTreeMap<String, usize>, technologies: &[String]) -> String {
    let total: usize = counts.values().sum();
    if total == 0 {
        return String::new();
    }
    let bonus = (total / 10).max(10);
    let mut scores: BTreeMap<&str, usize> = counts.iter().map(|(l, n)| (l.as_str(), *n)).collect();
    for tech in technologies {
        if let Some((_, lang)) = MARKER_LANGUAGES.iter().find(|(t, _)| t == tech)
            && counts.get(*lang).is_some_and(|n| *n > 0)
            && let Some(score) = scores.get_mut(lang)
        {
            *score += bonus;
        }
    }
    let mut best = ("", 0);
    for (lang, score) in scores {
        if best.0.is_empty() || score > best.1 {
            best = (lang, score);
        }
    }
    best.0.to_string()
}

/// The simple patterns of a `.gitignore`: names and globs matched against
/// the last path component, or anchored paths (`/build`). Negations and
/// `**` in the middle are not supported: the sample only needs to skip the
/// big generated folders.
#[derive(Debug, Default)]
struct Gitignore {
    names: Vec<String>,
    anchored: Vec<String>,
    dirs_only: Vec<String>,
}

impl Gitignore {
    fn read(dir: &Path) -> Self {
        let mut g = Self::default();
        let path = dir.join(".gitignore");
        if std::fs::metadata(&path).map_or(true, |m| m.len() > 1 << 20) {
            return g;
        }
        let Ok(data) = std::fs::read_to_string(&path) else {
            return g;
        };
        for line in data.lines() {
            let raw = line.trim();
            if raw.is_empty() || raw.starts_with('#') || raw.starts_with('!') {
                continue;
            }
            let dir_only = raw.ends_with('/');
            let p = raw.trim_matches('/');
            let p = p.strip_prefix("**/").unwrap_or(p);
            if p.is_empty() || p.contains("**") {
                continue;
            }
            if dir_only {
                g.dirs_only.push(p.to_string());
            }
            if p.contains('/') || raw.starts_with('/') {
                g.anchored.push(p.to_string());
            } else {
                g.names.push(p.to_string());
            }
        }
        g
    }

    fn matches(&self, rel: &str, is_dir: bool) -> bool {
        let base = rel.rsplit('/').next().unwrap_or(rel);
        let applies = |p: &String| is_dir || !self.dirs_only.contains(p);
        self.names.iter().any(|p| applies(p) && glob::matches(p, base))
            || self.anchored.iter().any(|p| applies(p) && glob::matches(p, rel))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(root: &Path, rel: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }

    #[test]
    fn dependencies_ignored_and_hidden_folders_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for i in 0..30 {
            file(root, &format!("internal/pkg{i}/file.go"));
        }
        for i in 0..12 {
            file(root, &format!("scripts/s{i}.py"));
        }
        for i in 0..200 {
            file(root, &format!("node_modules/lib/f{i}.js"));
            file(root, &format!("generated/api/f{i}.ts"));
            file(root, &format!(".cache/f{i}.ts"));
        }
        std::fs::write(
            root.join(".gitignore"),
            "# generated code\n/generated/\n*.tmp\n!keep.tmp\n",
        )
        .unwrap();
        file(root, "go.mod");
        let got = sample_language(root, &["go".to_string()], SampleLimits::default());
        assert_eq!(got.language, "go");
        assert_eq!(got.counts.get("go"), Some(&30));
        assert_eq!(got.counts.get("python"), Some(&12));
        assert_eq!(got.counts.get("typescript"), None);
        assert_eq!(got.counts.get("javascript"), None);
        assert!(got.modified > 0);
    }

    #[test]
    fn markers_weigh_on_the_choice() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..15 {
            file(dir.path(), &format!("app/m{i}.py"));
        }
        for i in 0..18 {
            file(dir.path(), &format!("tools/t{i}.go"));
        }
        let got = sample_language(dir.path(), &["python".to_string()], SampleLimits::default());
        assert_eq!(got.language, "python");
    }

    #[test]
    fn the_sample_is_bounded() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..50 {
            file(dir.path(), &format!("a/f{i}.rs"));
        }
        file(dir.path(), "deep/1/2/3/4/5/6/7/8/x.go");
        let limits = SampleLimits {
            max_files: 20,
            max_depth: 6,
        };
        let got = sample_language(dir.path(), &[], limits);
        assert_eq!(got.files, 20);
        assert_eq!(got.counts.get("go"), None);
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(
            sample_language(empty.path(), &[], SampleLimits::default()).language,
            ""
        );
    }
}
