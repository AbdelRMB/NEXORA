//! The direct dependencies a project declares, read from its manifests:
//! nothing is installed, resolved nor asked to a registry.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

/// The largest manifest read, in bytes.
const MAX_SIZE: u64 = 2 * 1024 * 1024;
/// Manifests read, at most.
const MAX_MANIFESTS: usize = 200;
/// Folders below the project that are looked into.
const DEPTH: usize = 3;
/// The manifests read, in lower case.
const MANIFESTS: &[&str] = &[
    "package.json",
    "composer.json",
    "go.mod",
    "cargo.toml",
    "pyproject.toml",
    "pom.xml",
    "requirements.txt",
    "requirements-dev.txt",
    "dev-requirements.txt",
];
/// Folders that hold the code of others, or what a build makes.
const SKIPPED: &[&str] = &[
    "node_modules",
    "target",
    "vendor",
    "dist",
    "build",
    "out",
    "bin",
    "obj",
    "venv",
    "env",
    "site-packages",
    "__pycache__",
];

/// What a dependency is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Scope {
    /// The program needs it.
    Runtime,
    /// Tests and tools.
    Dev,
    /// Building.
    Build,
    /// The program that uses this one brings it.
    Peer,
    /// Not always there.
    Optional,
}

/// A dependency declared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    /// Its name.
    pub name: String,
    /// The version as written; empty when none is.
    pub version: String,
    /// What it is for.
    pub scope: Scope,
    /// Its name in the registry, when the manifest gives it another one.
    pub package: Option<String>,
    /// It comes from somewhere else than the public registry: a folder, a
    /// repository, a registry named by the manifest.
    pub elsewhere: bool,
}

/// A manifest and what it declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// Its path in the project, with `/`.
    pub file: String,
    /// What it declares, by scope then name; `None` when it is not valid.
    pub dependencies: Option<Vec<Dependency>>,
}

fn dependency(name: &str, version: &str, scope: Scope) -> Dependency {
    Dependency {
        name: name.trim().to_string(),
        version: version.trim().to_string(),
        scope,
        package: None,
        elsewhere: false,
    }
}

/// The objects `name: version` of a JSON manifest.
fn json(text: &str, tables: &[(&str, Scope)]) -> Option<Vec<Dependency>> {
    let value: Value = serde_json::from_str(text).ok()?;
    let root = value.as_object()?;
    let mut out = Vec::new();
    for (table, scope) in tables {
        for (name, version) in root.get(*table).and_then(Value::as_object).into_iter().flatten() {
            out.push(dependency(name, version.as_str().unwrap_or_default(), *scope));
        }
    }
    Some(out)
}

fn go_mod(text: &str) -> Vec<Dependency> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        let entry = if inside {
            if line.starts_with(')') {
                inside = false;
                continue;
            }
            line
        } else if let Some(rest) = line.strip_prefix("require") {
            let rest = rest.trim();
            if rest.starts_with('(') {
                inside = true;
                continue;
            }
            rest
        } else {
            continue;
        };
        // An indirect one is not a choice of the project.
        let (entry, comment) = entry.split_once("//").unwrap_or((entry, ""));
        let mut words = entry.split_whitespace();
        if let (Some(name), Some(version)) = (words.next(), words.next())
            && comment.trim() != "indirect"
        {
            out.push(dependency(name.trim_matches('"'), version, Scope::Runtime));
        }
    }
    out
}

/// The version of a dependency written as a text or as a table (Cargo,
/// Poetry): its version, else where it comes from.
fn toml_version(value: &toml::Value) -> String {
    if let Some(text) = value.as_str() {
        return text.to_string();
    }
    let field = |name: &str| value.get(name).and_then(toml::Value::as_str);
    if let Some(version) = field("version") {
        return version.to_string();
    }
    if value.get("workspace").and_then(toml::Value::as_bool) == Some(true) {
        return "workspace".into();
    }
    ["path", "git", "url"]
        .iter()
        .find_map(|k| Some(format!("{k}: {}", field(k)?)))
        .unwrap_or_default()
}

fn toml_table(value: Option<&toml::Value>, scope: Scope, out: &mut Vec<Dependency>) {
    for (name, v) in value.and_then(toml::Value::as_table).into_iter().flatten() {
        let optional = v.get("optional").and_then(toml::Value::as_bool) == Some(true);
        let scope = if optional { Scope::Optional } else { scope };
        let field = |key: &str| v.get(key).and_then(toml::Value::as_str);
        let mut found = dependency(name, &toml_version(v), scope);
        found.package = field("package").map(String::from);
        found.elsewhere = ["path", "git", "url", "registry", "registry-index", "source"]
            .iter()
            .any(|k| field(k).is_some());
        out.push(found);
    }
}

fn cargo(text: &str) -> Option<Vec<Dependency>> {
    let value: toml::Value = toml::from_str(text).ok()?;
    let mut out = Vec::new();
    let targets = value.get("target").and_then(toml::Value::as_table);
    for table in std::iter::once(&value).chain(targets.into_iter().flatten().map(|(_, t)| t)) {
        toml_table(table.get("dependencies"), Scope::Runtime, &mut out);
        toml_table(table.get("dev-dependencies"), Scope::Dev, &mut out);
        toml_table(table.get("build-dependencies"), Scope::Build, &mut out);
    }
    let shared = value.get("workspace").and_then(|w| w.get("dependencies"));
    toml_table(shared, Scope::Runtime, &mut out);
    Some(out)
}

/// A requirement of Python: `requests[socks]>=2.0 ; python_version < "4"`.
fn requirement(text: &str, scope: Scope) -> Option<Dependency> {
    static NAME: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"^([A-Za-z0-9][A-Za-z0-9._-]*)\s*(?:\[[^\]]*\])?\s*(.*)$").ok());
    let text = text.split(';').next().unwrap_or_default().trim();
    let found = NAME.as_ref()?.captures(text)?;
    let version = found.get(2).map_or("", |m| m.as_str());
    let version = version.trim_start_matches('@').trim_matches(['(', ')', ' ']);
    Some(dependency(found.get(1)?.as_str(), version, scope))
}

fn requirements(text: &str, scope: Scope) -> Vec<Dependency> {
    text.lines()
        .map(|l| l.split(" #").next().unwrap_or_default().trim())
        // Options (`-r other.txt`, `--hash`) and comments.
        .filter(|l| !l.is_empty() && !l.starts_with(['#', '-']))
        .filter_map(|l| requirement(l.split(" --").next().unwrap_or_default(), scope))
        .collect()
}

fn pyproject(text: &str) -> Option<Vec<Dependency>> {
    let value: toml::Value = toml::from_str(text).ok()?;
    let at = |path: &[&str]| path.iter().try_fold(&value, |v, key| v.get(*key));
    let mut out = Vec::new();
    let mut list = |value: Option<&toml::Value>, scope| {
        let items = value.and_then(toml::Value::as_array).into_iter().flatten();
        out.extend(
            items
                .filter_map(toml::Value::as_str)
                .filter_map(|r| requirement(r, scope)),
        );
    };
    list(at(&["project", "dependencies"]), Scope::Runtime);
    list(at(&["build-system", "requires"]), Scope::Build);
    for (path, scope) in [
        (&["project", "optional-dependencies"][..], Scope::Optional),
        (&["dependency-groups"][..], Scope::Dev),
    ] {
        for (_, group) in at(path).and_then(toml::Value::as_table).into_iter().flatten() {
            list(Some(group), scope);
        }
    }
    toml_table(at(&["tool", "poetry", "dependencies"]), Scope::Runtime, &mut out);
    toml_table(at(&["tool", "poetry", "dev-dependencies"]), Scope::Dev, &mut out);
    let groups = at(&["tool", "poetry", "group"]).and_then(toml::Value::as_table);
    for (_, group) in groups.into_iter().flatten() {
        toml_table(group.get("dependencies"), Scope::Dev, &mut out);
    }
    // Poetry writes the version of Python itself there.
    out.retain(|d| d.name != "python");
    Some(out)
}

fn pom(text: &str) -> Option<Vec<Dependency>> {
    // No DTD: entities cannot be declared, so none can expand.
    let document = roxmltree::Document::parse(text).ok()?;
    let root = document.root_element();
    let child = |node: roxmltree::Node<'_, '_>, name: &str| {
        node.children()
            .find(|c| c.tag_name().name() == name)
            .and_then(|c| c.text())
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let list = root.children().find(|c| c.tag_name().name() == "dependencies");
    Some(
        list.into_iter()
            .flat_map(|l| l.children())
            .filter(|n| n.tag_name().name() == "dependency")
            .map(|n| {
                let scope = match child(n, "scope").as_str() {
                    "test" => Scope::Dev,
                    "provided" | "system" => Scope::Build,
                    _ if child(n, "optional") == "true" => Scope::Optional,
                    _ => Scope::Runtime,
                };
                let name = format!("{}:{}", child(n, "groupId"), child(n, "artifactId"));
                dependency(&name, &child(n, "version"), scope)
            })
            .collect(),
    )
}

/// Reads the manifest called `name`; `None` when it is not valid.
fn parse(name: &str, text: &str) -> Option<Vec<Dependency>> {
    let text = text.trim_start_matches('\u{feff}');
    match name.to_ascii_lowercase().as_str() {
        "package.json" => json(
            text,
            &[
                ("dependencies", Scope::Runtime),
                ("devDependencies", Scope::Dev),
                ("peerDependencies", Scope::Peer),
                ("optionalDependencies", Scope::Optional),
            ],
        ),
        "composer.json" => json(text, &[("require", Scope::Runtime), ("require-dev", Scope::Dev)]),
        "go.mod" => Some(go_mod(text)),
        "cargo.toml" => cargo(text),
        "pyproject.toml" => pyproject(text),
        "pom.xml" => pom(text),
        "requirements.txt" => Some(requirements(text, Scope::Runtime)),
        "requirements-dev.txt" | "dev-requirements.txt" => Some(requirements(text, Scope::Dev)),
        _ => None,
    }
}

fn is_manifest(name: &str) -> bool {
    MANIFESTS.iter().any(|m| name.eq_ignore_ascii_case(m))
}

fn visit(root: &Path, dir: &Path, depth: usize, out: &mut Vec<Manifest>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut folders = Vec::new();
    let mut files = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        // The type of the entry itself: links are not followed.
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_file() && is_manifest(&name) {
            files.push((name, entry.path()));
        } else if kind.is_dir()
            && depth < DEPTH
            && !name.starts_with('.')
            && !SKIPPED.iter().any(|s| name.eq_ignore_ascii_case(s))
        {
            folders.push(entry.path());
        }
    }
    files.sort();
    folders.sort();
    for (name, path) in files {
        if out.len() >= MAX_MANIFESTS {
            return;
        }
        if std::fs::metadata(&path).map_or(true, |m| m.len() > MAX_SIZE) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let mut dependencies = parse(&name, &String::from_utf8_lossy(&bytes));
        if let Some(list) = &mut dependencies {
            list.sort_by_cached_key(|d| (d.scope, d.name.to_lowercase()));
            list.dedup();
        }
        out.push(Manifest {
            file: path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/"),
            dependencies,
        });
    }
    for folder in folders {
        visit(root, &folder, depth + 1, out);
    }
}

/// The manifests of the project in `root` and what they declare, those of
/// the project itself first. One that declares nothing is left out.
#[must_use]
pub fn manifests(root: &Path) -> Vec<Manifest> {
    let mut out = Vec::new();
    visit(root, root, 0, &mut out);
    out.retain(|m| m.dependencies.as_ref().is_none_or(|d| !d.is_empty()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(name: &str, text: &str) -> Vec<(String, String, Scope)> {
        assert!(is_manifest(name));
        parse(name, text)
            .unwrap()
            .into_iter()
            .map(|d| (d.name, d.version, d.scope))
            .collect()
    }

    fn want(list: &[(&str, &str, Scope)]) -> Vec<(String, String, Scope)> {
        list.iter()
            .map(|(n, v, s)| ((*n).into(), (*v).into(), *s))
            .collect()
    }

    #[test]
    fn the_manifests_of_each_language_are_read() {
        assert_eq!(
            read(
                "package.json",
                r#"{"dependencies":{"react":"^19"},"devDependencies":{"vite":"7"}}"#
            ),
            want(&[("react", "^19", Scope::Runtime), ("vite", "7", Scope::Dev)])
        );
        assert_eq!(
            read(
                "composer.json",
                r#"{"require":{"php":">=8"},"require-dev":{"pest":"3"}}"#
            ),
            want(&[("php", ">=8", Scope::Runtime), ("pest", "3", Scope::Dev)])
        );
        assert_eq!(
            read(
                "go.mod",
                "module x\nrequire a.b/c v1.2.0\nrequire (\n\td.e/f v0.1.0 // why\n\tg.h/i v2.0.0 // indirect\n)\n"
            ),
            want(&[
                ("a.b/c", "v1.2.0", Scope::Runtime),
                ("d.e/f", "v0.1.0", Scope::Runtime)
            ])
        );
        assert_eq!(
            read(
                "Cargo.toml",
                "[dependencies]\nserde = \"1\"\nlocal = { path = \"../local\" }\nshared.workspace = true\nextra = { version = \"2\", optional = true }\n[dev-dependencies]\ntempfile = \"3\"\n[target.'cfg(windows)'.build-dependencies]\ncc = \"1\"\n"
            )
            .len(),
            6
        );
        assert_eq!(
            read(
                "pyproject.toml",
                "[project]\ndependencies = [\"requests[socks]>=2 ; python_version < '4'\", \"rich\"]\n[dependency-groups]\ndev = [\"pytest~=8\"]\n[tool.poetry.dependencies]\npython = \"^3.12\"\nflask = \"^3\"\n"
            ),
            want(&[
                ("requests", ">=2", Scope::Runtime),
                ("rich", "", Scope::Runtime),
                ("pytest", "~=8", Scope::Dev),
                ("flask", "^3", Scope::Runtime),
            ])
        );
        assert_eq!(
            read(
                "requirements.txt",
                "# all\n-r base.txt\nDjango==5.0 # lts\n\nuvicorn\n"
            ),
            want(&[
                ("Django", "==5.0", Scope::Runtime),
                ("uvicorn", "", Scope::Runtime)
            ])
        );
        assert_eq!(
            read(
                "pom.xml",
                "<project xmlns=\"http://maven.apache.org/POM/4.0.0\"><dependencies><dependency><groupId>org.junit</groupId><artifactId>junit</artifactId><version>5</version><scope>test</scope></dependency></dependencies></project>"
            ),
            want(&[("org.junit:junit", "5", Scope::Dev)])
        );
    }

    #[test]
    fn the_folders_of_others_are_left_out_and_a_broken_manifest_is_told() {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in [
            ("package.json", r#"{"dependencies":{"b":"1","a":"1"}}"#),
            ("apps/web/package.json", "{ not json"),
            ("apps/api/go.mod", "module empty\n"),
            ("node_modules/x/package.json", r#"{"dependencies":{"no":"1"}}"#),
        ] {
            let file = dir.path().join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        let found = manifests(dir.path());
        let files: Vec<_> = found
            .iter()
            .map(|m| (m.file.as_str(), m.dependencies.is_some()))
            .collect();
        assert_eq!(files, [("package.json", true), ("apps/web/package.json", false)]);
        assert_eq!(found[0].dependencies.as_ref().unwrap()[0].name, "a");
    }

    proptest::proptest! {
        #[test]
        fn fuzz_any_manifest_is_read_without_panic(text in "\\PC{0,200}", which in 0usize..7) {
            let names = ["package.json", "go.mod", "Cargo.toml", "pyproject.toml", "requirements.txt", "pom.xml", "composer.json"];
            let _ = parse(names[which], &text);
        }
    }
}
