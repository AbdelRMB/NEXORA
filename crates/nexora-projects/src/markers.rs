//! The files that reveal a project and its technologies.

use std::collections::HashMap;
use std::sync::LazyLock;

/// Whether a marker file alone makes a folder a project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Strength {
    /// A Makefile or a Dockerfile alone: many folders that are not projects
    /// have one.
    Weak,
    /// A language manifest.
    Strong,
}

/// A file name (or a `*.ext` pattern) and the technology it reveals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marker {
    /// Lower-case file name, or `*.ext`.
    pub pattern: &'static str,
    /// Technology.
    pub technology: &'static str,
    /// Strength.
    pub strength: Strength,
}

const fn m(pattern: &'static str, technology: &'static str, strength: Strength) -> Marker {
    Marker {
        pattern,
        technology,
        strength,
    }
}

use Strength::{Strong, Weak};

/// The table of marker files.
pub const MARKERS: &[Marker] = &[
    // JavaScript and TypeScript.
    m("package.json", "node", Strong),
    m("deno.json", "deno", Strong),
    m("deno.jsonc", "deno", Strong),
    m("tsconfig.json", "typescript", Weak),
    m("pnpm-lock.yaml", "pnpm", Weak),
    m("yarn.lock", "yarn", Weak),
    m("package-lock.json", "npm", Weak),
    m("bun.lockb", "bun", Weak),
    m("bun.lock", "bun", Weak),
    // Go, Rust, Python.
    m("go.mod", "go", Strong),
    m("go.work", "go", Strong),
    m("cargo.toml", "rust", Strong),
    m("pyproject.toml", "python", Strong),
    m("requirements.txt", "python", Strong),
    m("setup.py", "python", Strong),
    m("pipfile", "python", Strong),
    m("uv.lock", "uv", Weak),
    m("poetry.lock", "poetry", Weak),
    // JVM.
    m("pom.xml", "java", Strong),
    m("build.gradle", "gradle", Strong),
    m("build.gradle.kts", "kotlin", Strong),
    m("settings.gradle", "gradle", Strong),
    m("settings.gradle.kts", "kotlin", Strong),
    // .NET.
    m("*.sln", "dotnet", Strong),
    m("*.csproj", "csharp", Strong),
    m("*.fsproj", "fsharp", Strong),
    m("*.vbproj", "vbnet", Strong),
    m("global.json", "dotnet", Weak),
    // Other languages.
    m("composer.json", "php", Strong),
    m("gemfile", "ruby", Strong),
    m("pubspec.yaml", "dart", Strong),
    m("package.swift", "swift", Strong),
    m("mix.exs", "elixir", Strong),
    m("cmakelists.txt", "cmake", Strong),
    m("meson.build", "meson", Strong),
    m("makefile", "make", Weak),
    // Containers and infrastructure.
    m("dockerfile", "docker", Weak),
    m("docker-compose.yml", "docker", Weak),
    m("docker-compose.yaml", "docker", Weak),
    m("compose.yaml", "docker", Weak),
    m("compose.yml", "docker", Weak),
    m("*.tf", "terraform", Weak),
    // Desktop frameworks with their own file.
    m("wails.json", "wails", Weak),
    m("tauri.conf.json", "tauri", Weak),
];

struct Tables {
    exact: HashMap<&'static str, Marker>,
    ext: HashMap<&'static str, Marker>,
}

static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    let mut exact = HashMap::new();
    let mut ext = HashMap::new();
    for marker in MARKERS {
        if let Some(e) = marker.pattern.strip_prefix('*') {
            ext.insert(e, *marker);
        } else {
            exact.insert(marker.pattern, *marker);
        }
    }
    Tables { exact, ext }
});

/// The extension of `name` with its dot (`.sln`), empty when none.
pub(crate) fn extension(name: &str) -> &str {
    name.rfind('.').map_or("", |i| &name[i..])
}

/// The marker matching a file name, if any.
#[must_use]
pub fn match_marker(name: &str) -> Option<Marker> {
    let lower = name.to_lowercase();
    if let Some(marker) = TABLES.exact.get(lower.as_str()) {
        return Some(*marker);
    }
    let ext = extension(&lower);
    if ext.is_empty() {
        return None;
    }
    TABLES.ext.get(ext).copied()
}

/// A technology found in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detection {
    /// Technology.
    pub technology: &'static str,
    /// The marker file name, as found on disk.
    pub file: String,
    /// Strength.
    pub strength: Strength,
}

/// The technologies revealed by the file names of a folder, one per
/// technology (the first file found wins, unless a stronger one follows),
/// sorted by technology.
#[must_use]
pub fn detect<S: AsRef<str>>(file_names: &[S]) -> Vec<Detection> {
    let mut out: Vec<Detection> = Vec::new();
    for name in file_names {
        let name = name.as_ref();
        let Some(marker) = match_marker(name) else {
            continue;
        };
        let found = Detection {
            technology: marker.technology,
            file: name.to_string(),
            strength: marker.strength,
        };
        match out.iter_mut().find(|d| d.technology == marker.technology) {
            None => out.push(found),
            Some(existing) if marker.strength > existing.strength => *existing = found,
            Some(_) => {}
        }
    }
    out.sort_by_key(|d| d.technology);
    out
}

/// Whether the detections make the folder a project: at least one strong
/// marker.
#[must_use]
pub fn is_project(detections: &[Detection]) -> bool {
    detections.iter().any(|d| d.strength == Strong)
}

/// Largest `package.json` read for its frameworks.
pub const MAX_MANIFEST_SIZE: usize = 1 << 20;

/// An npm dependency and the framework it reveals.
const FRAMEWORK_PACKAGES: &[(&str, &str)] = &[
    ("react", "react"),
    ("vue", "vue"),
    ("svelte", "svelte"),
    ("@sveltejs/kit", "sveltekit"),
    ("@angular/core", "angular"),
    ("next", "nextjs"),
    ("nuxt", "nuxt"),
    ("vite", "vite"),
    ("electron", "electron"),
    ("@tauri-apps/api", "tauri"),
    ("@tauri-apps/cli", "tauri"),
    ("@wailsio/runtime", "wails"),
    ("astro", "astro"),
    ("@remix-run/react", "remix"),
    ("solid-js", "solid"),
    ("express", "express"),
    ("@nestjs/core", "nestjs"),
];

/// The frameworks used by a `package.json`, sorted. Invalid or oversized
/// content gives nothing.
#[must_use]
pub fn frameworks_from_package_json(data: &[u8]) -> Vec<String> {
    if data.len() > MAX_MANIFEST_SIZE {
        return Vec::new();
    }
    let Ok(manifest) = serde_json::from_slice::<serde_json::Value>(data) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for field in ["dependencies", "devDependencies"] {
        let Some(deps) = manifest.get(field).and_then(serde_json::Value::as_object) else {
            continue;
        };
        for dep in deps.keys() {
            if let Some((_, framework)) = FRAMEWORK_PACKAGES.iter().find(|(p, _)| p == dep)
                && !out.iter().any(|f| f == framework)
            {
                out.push((*framework).to_string());
            }
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers_are_matched_by_name_and_extension_without_case() {
        assert_eq!(match_marker("Cargo.toml").map(|m| m.technology), Some("rust"));
        assert_eq!(match_marker("App.CSPROJ").map(|m| m.technology), Some("csharp"));
        assert_eq!(match_marker("main.rs"), None);
        assert_eq!(match_marker("README"), None);
    }

    #[test]
    fn a_strong_marker_makes_a_project() {
        let weak = detect(&["Makefile", "Dockerfile"]);
        assert!(!is_project(&weak));
        let both = detect(&["Dockerfile", "go.mod", "Makefile"]);
        assert!(is_project(&both));
        let names: Vec<_> = both.iter().map(|d| d.technology).collect();
        assert_eq!(names, ["docker", "go", "make"]);
    }

    #[test]
    fn a_stronger_file_replaces_a_weaker_one_of_the_same_technology() {
        let found = detect(&["global.json", "App.sln"]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].file, "App.sln");
        assert_eq!(found[0].strength, Strong);
    }

    #[test]
    fn frameworks_come_from_the_dependencies() {
        let json =
            br#"{"dependencies":{"react":"19","vite":"7"},"devDependencies":{"electron":"1","react":"1"}}"#;
        assert_eq!(frameworks_from_package_json(json), ["electron", "react", "vite"]);
        assert_eq!(frameworks_from_package_json(b"not json"), Vec::<String>::new());
        assert_eq!(
            frameworks_from_package_json(&vec![b' '; MAX_MANIFEST_SIZE + 1]),
            Vec::<String>::new()
        );
    }

    proptest::proptest! {
        /// Any `package.json`, valid or not, gives known frameworks, sorted.
        #[test]
        fn fuzz_any_package_json_is_read_safely(data in nexora_core::fuzz::inputs(
            nexora_core::fuzz::crate_corpus(env!("CARGO_MANIFEST_DIR"), "package_json"),
            4096,
        )) {
            let found = frameworks_from_package_json(&data);
            proptest::prop_assert!(found.windows(2).all(|w| w[0] < w[1]), "{found:?}");
            for f in &found {
                proptest::prop_assert!(FRAMEWORK_PACKAGES.iter().any(|(_, name)| name == f));
            }
        }
    }
}
