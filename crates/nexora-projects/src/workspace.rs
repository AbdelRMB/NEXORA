//! The monorepo layout of a project: the internal modules declared by its
//! workspace files.

use std::collections::HashSet;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::glob;
use crate::model::Workspace;

/// Most modules listed for one project.
const MAX_MODULES: usize = 500;

/// Largest workspace file read.
const MAX_MANIFEST: u64 = 1 << 20;

/// Reads the workspace files at the root of `dir` and lists the internal
/// modules that exist. Globs (`packages/*`) are expanded; paths leaving the
/// project are ignored.
#[must_use]
pub fn detect_workspace(dir: &Path) -> Workspace {
    let read = |name: &str| -> String {
        let path = dir.join(name);
        match std::fs::metadata(&path) {
            Ok(meta) if meta.len() <= MAX_MANIFEST => std::fs::read_to_string(&path).unwrap_or_default(),
            _ => String::new(),
        }
    };
    let sources: [(&str, &dyn Fn() -> Vec<String>); 5] = [
        ("pnpm", &|| pnpm_workspace(&read("pnpm-workspace.yaml"))),
        ("npm", &|| npm_workspaces(&read("package.json"))),
        ("go", &|| go_work(&read("go.work"))),
        ("cargo", &|| cargo_workspace(&read("Cargo.toml"))),
        ("gradle", &|| {
            let kts = read("settings.gradle.kts");
            if kts.is_empty() {
                gradle_includes(&read("settings.gradle"))
            } else {
                gradle_includes(&kts)
            }
        }),
    ];
    for (kind, parse) in sources {
        let patterns = parse();
        if patterns.is_empty() {
            continue;
        }
        let modules = expand_modules(dir, &patterns);
        if !modules.is_empty() {
            return Workspace {
                kind: kind.to_string(),
                modules,
            };
        }
    }
    Workspace::default()
}

static YAML_LIST_ITEM: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r##"^\s*-\s*['"]?([^'"#]+?)['"]?\s*(#.*)?$"##).ok());

/// The `packages` list of `pnpm-workspace.yaml`.
fn pnpm_workspace(s: &str) -> Vec<String> {
    let Some(item) = YAML_LIST_ITEM.as_ref() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut inside = false;
    for line in s.lines() {
        let trimmed = line.trim();
        if line.starts_with("packages:") {
            inside = true;
        } else if let Some(caps) = item.captures(line).filter(|_| inside) {
            out.push(caps[1].to_string());
        } else if inside && !trimmed.is_empty() && !trimmed.starts_with('#') {
            inside = false;
        }
    }
    out
}

/// The `workspaces` field of `package.json`: a list, or an object with
/// `packages`.
fn npm_workspaces(s: &str) -> Vec<String> {
    let Ok(pkg) = serde_json::from_str::<serde_json::Value>(s) else {
        return Vec::new();
    };
    let list = match pkg.get("workspaces") {
        Some(serde_json::Value::Array(list)) => list,
        Some(serde_json::Value::Object(obj)) => match obj.get("packages") {
            Some(serde_json::Value::Array(list)) => list,
            _ => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    list.iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

/// The `use` directives of `go.work`.
fn go_work(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut block = false;
    for line in s.lines() {
        let line = line.split("//").next().unwrap_or_default().trim();
        if line == "use (" {
            block = true;
        } else if block && line == ")" {
            block = false;
        } else if block && !line.is_empty() {
            out.push(line.trim_matches('"').to_string());
        } else if let Some(rest) = line.strip_prefix("use ") {
            out.push(rest.trim().trim_matches('"').to_string());
        }
    }
    out
}

static TOML_STRING: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r#""([^"]+)""#).ok());

/// `members` in the `[workspace]` table of `Cargo.toml`.
fn cargo_workspace(s: &str) -> Vec<String> {
    let Some(start) = s.find("[workspace]") else {
        return Vec::new();
    };
    let mut section = &s[start + "[workspace]".len()..];
    if let Some(next) = section.find("\n[") {
        section = &section[..next];
    }
    let Some(i) = section.find("members") else {
        return Vec::new();
    };
    let rest = &section[i..];
    let (Some(open), Some(end)) = (rest.find('['), rest.find(']')) else {
        return Vec::new();
    };
    if end < open {
        return Vec::new();
    }
    let Some(string) = TOML_STRING.as_ref() else {
        return Vec::new();
    };
    string
        .captures_iter(&rest[open..end])
        .map(|c| c[1].to_string())
        .collect()
}

static GRADLE_PROJECT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"['"]:?([A-Za-z0-9_.:-]+)['"]"#).ok());

/// The `include` statements of `settings.gradle(.kts)`: project `:a:b`
/// lives in folder `a/b`.
fn gradle_includes(s: &str) -> Vec<String> {
    let Some(project) = GRADLE_PROJECT.as_ref() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in s.lines() {
        let line = line.trim();
        if !line.starts_with("include") {
            continue;
        }
        for caps in project.captures_iter(line) {
            out.push(caps[1].trim_matches(':').replace(':', "/"));
        }
    }
    out
}

/// `rel` cleaned like Go's `path.Clean`, with `/`.
fn clean_slash(rel: &str) -> String {
    let rel = rel.replace('\\', "/");
    let absolute = rel.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in rel.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|p| *p != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            p => parts.push(p),
        }
    }
    let joined = parts.join("/");
    match (absolute, joined.is_empty()) {
        (true, _) => format!("/{joined}"),
        (false, true) => ".".to_string(),
        (false, false) => joined,
    }
}

/// The patterns as existing folders, relative to `dir`, sorted.
fn expand_modules(dir: &Path, patterns: &[String]) -> Vec<String> {
    let excluded: HashSet<String> = patterns
        .iter()
        .filter_map(|p| p.trim().strip_prefix('!'))
        .map(|rest| clean_slash(rest.trim_start_matches("./")))
        .collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut add = |rel: &str, out: &mut Vec<String>| {
        let rel = clean_slash(rel);
        if rel == "."
            || rel == ".."
            || rel.starts_with("../")
            || rel.starts_with('/')
            || Path::new(&rel).is_absolute()
            || excluded.contains(&rel)
            || seen.contains(&rel)
        {
            return;
        }
        if !dir.join(&rel).is_dir() {
            return;
        }
        seen.insert(rel.clone());
        out.push(rel);
    };
    for pattern in patterns {
        let p = pattern.replace('\\', "/");
        let p = p.trim().trim_start_matches("./");
        if p.is_empty() || p.starts_with('!') {
            continue;
        }
        let p = p.strip_suffix("/**").unwrap_or(p);
        let p = p.strip_suffix('/').unwrap_or(p);
        if !glob::has_meta(p) {
            add(p, &mut out);
            continue;
        }
        for found in glob::glob(dir, p) {
            if let Ok(rel) = found.strip_prefix(dir) {
                add(&rel.to_string_lossy(), &mut out);
            }
        }
        if out.len() >= MAX_MODULES {
            break;
        }
    }
    out.sort();
    out.truncate(MAX_MODULES);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[(&str, &str)], dirs: &[&str]) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join("p");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(root.path().join("outside")).unwrap();
        for (name, content) in files {
            std::fs::write(project.join(name), content).unwrap();
        }
        for d in dirs {
            std::fs::create_dir_all(project.join(d)).unwrap();
        }
        root
    }

    fn check(files: &[(&str, &str)], dirs: &[&str], kind: &str, modules: &[&str]) {
        let root = tree(files, dirs);
        let got = detect_workspace(&root.path().join("p"));
        assert_eq!(got.kind, kind);
        assert_eq!(got.modules, modules);
    }

    #[test]
    fn pnpm_lists_its_packages_without_the_exclusions() {
        check(
            &[(
                "pnpm-workspace.yaml",
                "packages:\n  - 'apps/*'\n  - \"packages/ui\" # shared\n  - '!apps/old'\ncatalog:\n  - x\n",
            )],
            &[
                "apps/web",
                "apps/admin",
                "apps/old",
                "packages/ui",
                "packages/other",
            ],
            "pnpm",
            &["apps/admin", "apps/web", "packages/ui"],
        );
    }

    #[test]
    fn npm_reads_the_object_form() {
        check(
            &[("package.json", r#"{"workspaces":{"packages":["libs/*"]}}"#)],
            &["libs/a", "libs/b"],
            "npm",
            &["libs/a", "libs/b"],
        );
    }

    #[test]
    fn go_work_reads_blocks_and_single_lines() {
        check(
            &[(
                "go.work",
                "go 1.27\n\nuse (\n\t./api // the API\n\t./cli\n)\nuse ./tools\n",
            )],
            &["api", "cli", "tools"],
            "go",
            &["api", "cli", "tools"],
        );
    }

    #[test]
    fn cargo_reads_the_members() {
        check(
            &[(
                "Cargo.toml",
                "[workspace]\nmembers = [\n  \"crates/*\",\n  \"xtask\",\n]\n\n[profile.release]\nlto = true\n",
            )],
            &["crates/core", "crates/cli", "xtask"],
            "cargo",
            &["crates/cli", "crates/core", "xtask"],
        );
    }

    #[test]
    fn gradle_reads_the_includes() {
        check(
            &[(
                "settings.gradle.kts",
                "rootProject.name = \"x\"\ninclude(\":app\", \":libs:net\")\ninclude 'missing'\n",
            )],
            &["app", "libs/net"],
            "gradle",
            &["app", "libs/net"],
        );
    }

    #[test]
    fn paths_leaving_the_project_are_ignored() {
        check(
            &[("go.work", "use ../outside\nuse ./in\n")],
            &["in"],
            "go",
            &["in"],
        );
    }

    #[test]
    fn a_single_package_is_no_workspace() {
        check(&[("package.json", r#"{"name":"single"}"#)], &[], "", &[]);
    }

    #[test]
    fn paths_are_cleaned_like_go() {
        assert_eq!(clean_slash("./a//b/../c"), "a/c");
        assert_eq!(clean_slash("../x"), "../x");
        assert_eq!(clean_slash("."), ".");
    }
}
