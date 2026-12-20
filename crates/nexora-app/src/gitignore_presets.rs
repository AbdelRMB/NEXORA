//! The `.gitignore` proposed when a project becomes a repository, built
//! from the technologies detected in it. Written here, without the
//! network: it works with no GitHub account.

/// The lines to ignore for one technology (ids of `nexora_projects`).
fn lines_of(technology: &str) -> &'static [&'static str] {
    match technology {
        "rust" => &["/target/"],
        "node" | "typescript" | "npm" | "pnpm" | "yarn" | "bun" => &[
            "node_modules/",
            "dist/",
            "build/",
            ".next/",
            "coverage/",
            "npm-debug.log*",
            "yarn-error.log*",
        ],
        "deno" => &[".deno/"],
        "python" | "uv" | "poetry" => &[
            "__pycache__/",
            "*.py[cod]",
            ".venv/",
            "venv/",
            ".pytest_cache/",
            ".mypy_cache/",
            "*.egg-info/",
            "dist/",
            "build/",
        ],
        "go" => &["/bin/", "*.exe", "*.test", "*.out"],
        "java" | "gradle" | "kotlin" => &["target/", "build/", ".gradle/", "*.class", "out/"],
        "dotnet" | "csharp" | "fsharp" | "vbnet" => &["bin/", "obj/", ".vs/", "*.user", "*.suo"],
        "php" => &["vendor/"],
        "ruby" => &[".bundle/", "vendor/bundle/", "log/", "tmp/"],
        "dart" => &[".dart_tool/", "build/", ".packages"],
        "swift" => &[".build/", ".swiftpm/", "DerivedData/"],
        "elixir" => &["_build/", "deps/", "*.ez"],
        "cmake" | "meson" | "make" => &["build/", "*.o", "*.obj", "*.a", "*.lib"],
        _ => &[],
    }
}

/// Lines proposed for every project: local secrets and system files.
const ALWAYS: &[&str] = &[
    ".env",
    ".env.*",
    "!.env.example",
    ".DS_Store",
    "Thumbs.db",
    "*.log",
];

/// The proposed `.gitignore` for `technologies`: one section per known
/// technology, each line once, then the common lines.
#[must_use]
pub fn proposed(technologies: &[String]) -> String {
    let mut seen: Vec<&str> = Vec::new();
    let mut out = String::new();
    let mut section = |title: &str, lines: &[&'static str], out: &mut String| {
        let fresh: Vec<&'static str> = lines.iter().copied().filter(|l| !seen.contains(l)).collect();
        if fresh.is_empty() {
            return;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str("# ");
        out.push_str(title);
        out.push('\n');
        for line in fresh {
            seen.push(line);
            out.push_str(line);
            out.push('\n');
        }
    };
    for technology in technologies {
        section(technology, lines_of(technology), &mut out);
    }
    section("local", ALWAYS, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::proposed;

    #[test]
    fn the_gitignore_follows_the_technologies() {
        let text = proposed(&["node".into(), "typescript".into(), "rust".into()]);
        assert!(text.starts_with("# node\nnode_modules/\n"), "{text}");
        assert!(text.contains("# rust\n/target/\n"), "{text}");
        assert!(
            !text.contains("# typescript"),
            "the same lines are not repeated: {text}"
        );
        assert!(text.contains("# local\n.env\n"), "{text}");
        assert_eq!(text.matches("node_modules/").count(), 1);
    }

    #[test]
    fn an_unknown_technology_keeps_the_common_lines() {
        assert_eq!(proposed(&["cobol".into()]), proposed(&[]));
        assert!(proposed(&[]).starts_with("# local\n"));
    }
}
