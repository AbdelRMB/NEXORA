//! The files Windows offers to open with NEXORA, the same for each
//! installer. NEXORA is one more choice of "Open with": it never becomes
//! the default application by itself.

/// Text and code. Nothing Windows runs with a double click (`bat`, `js`,
/// `ps1`…) is changed by being listed: only the choice is added.
pub const TYPES: &[&str] = &[
    "txt",
    "log",
    "md",
    "markdown",
    "rst",
    "adoc",
    "csv",
    "tsv",
    "json",
    "jsonc",
    "yaml",
    "yml",
    "toml",
    "ini",
    "cfg",
    "conf",
    "env",
    "properties",
    "editorconfig",
    "gitignore",
    "gitattributes",
    "xml",
    "html",
    "htm",
    "css",
    "scss",
    "sass",
    "less",
    "js",
    "mjs",
    "cjs",
    "jsx",
    "ts",
    "tsx",
    "vue",
    "svelte",
    "astro",
    "rs",
    "go",
    "py",
    "rb",
    "php",
    "java",
    "kt",
    "kts",
    "swift",
    "dart",
    "scala",
    "c",
    "h",
    "cc",
    "cpp",
    "hpp",
    "cs",
    "fs",
    "vb",
    "lua",
    "pl",
    "r",
    "sql",
    "graphql",
    "proto",
    "sh",
    "bash",
    "zsh",
    "ps1",
    "psm1",
    "bat",
    "cmd",
    "tf",
    "gradle",
    "cmake",
    "diff",
    "patch",
    "tex",
    "lock",
];

/// The lines of the NSIS script that add NEXORA to each type, and those
/// that take it away. `${ROOT}`, `${FILES_ID}` and `${CAPABILITIES}` are
/// those of the script.
pub fn nsis() -> String {
    use std::fmt::Write as _;
    let (mut add, mut remove) = (String::new(), String::new());
    for ext in TYPES {
        let key = format!(r"Software\Classes\.{ext}");
        let _ = writeln!(
            add,
            "    WriteRegStr ${{ROOT}} \"{key}\\OpenWithProgids\" \"${{FILES_ID}}\" \"\"\n    \
             WriteRegStr ${{ROOT}} \"${{CAPABILITIES}}\\FileAssociations\" \".{ext}\" \"${{FILES_ID}}\""
        );
        // The keys go only when nothing else is in them.
        let _ = writeln!(
            remove,
            "    DeleteRegValue ${{ROOT}} \"{key}\\OpenWithProgids\" \"${{FILES_ID}}\"\n    \
             DeleteRegKey /ifempty ${{ROOT}} \"{key}\\OpenWithProgids\"\n    \
             DeleteRegKey /ifempty ${{ROOT}} \"{key}\""
        );
    }
    format!("!macro AddTypes\n{add}!macroend\n!macro RemoveTypes\n{remove}!macroend\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_type_is_given_once_and_taken_away() {
        let known: std::collections::HashSet<_> = TYPES.iter().collect();
        assert_eq!(known.len(), TYPES.len());
        let plain = |t: &&str| t.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
        assert!(TYPES.iter().all(plain));
        let script = nsis();
        assert_eq!(
            script.matches("\\OpenWithProgids\" \"${FILES_ID}\" \"\"").count(),
            TYPES.len()
        );
        assert_eq!(script.matches("DeleteRegValue").count(), TYPES.len());
    }
}
