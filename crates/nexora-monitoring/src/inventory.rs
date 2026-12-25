//! What the catalogue holds: counts by disk, language and technology.

use std::collections::HashMap;

use nexora_projects::{Project, Status};

/// Days without a change after which a project is not active any more.
pub const ACTIVE_DAYS: i64 = 30;
const DAY: i64 = 86_400_000;

/// The projects of the catalogue, counted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inventory {
    /// Projects, archived ones left out.
    pub projects: u64,
    /// Those that are Git repositories.
    pub repositories: u64,
    /// Those with a GitHub remote.
    pub github: u64,
    /// Those modified in the last [`ACTIVE_DAYS`] days.
    pub active: u64,
    /// Projects by disk, the fullest first.
    pub disks: Vec<(String, u64)>,
    /// Projects by main language, the most used first; the empty name:
    /// no language known.
    pub languages: Vec<(String, u64)>,
    /// Projects by technology, the most used first.
    pub technologies: Vec<(String, u64)>,
}

/// The disk of a folder: `C:`, or `\\server\share`.
#[must_use]
pub fn disk(path: &str) -> String {
    let path = path.replace('/', "\\");
    if let Some(rest) = path.strip_prefix("\\\\") {
        let parts: Vec<&str> = rest.splitn(3, '\\').take(2).collect();
        return format!("\\\\{}", parts.join("\\"));
    }
    match path.as_bytes() {
        [letter, b':', ..] => format!("{}:", char::from(*letter).to_ascii_uppercase()),
        _ => String::new(),
    }
}

/// The most frequent first, then by name.
fn ranked(counts: HashMap<String, u64>) -> Vec<(String, u64)> {
    let mut rows: Vec<(String, u64)> = counts.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    rows
}

/// Whether the project counts: the archived and the hidden ones do not.
#[must_use]
pub fn counted(p: &Project) -> bool {
    !matches!(p.status, Status::Archived | Status::Hidden)
}

impl Inventory {
    /// Counts `projects` at `now` (Unix milliseconds).
    #[must_use]
    pub fn of(projects: &[Project], now: i64) -> Self {
        let mut out = Self::default();
        let (mut disks, mut languages, mut technologies) = (HashMap::new(), HashMap::new(), HashMap::new());
        for p in projects.iter().filter(|p| counted(p)) {
            out.projects += 1;
            out.repositories += u64::from(p.is_git);
            out.github += u64::from(p.remote.as_ref().is_some_and(nexora_projects::Remote::is_github));
            out.active += u64::from(p.last_modified_at > now - ACTIVE_DAYS * DAY);
            *disks.entry(disk(&p.path)).or_default() += 1;
            *languages.entry(p.language.clone()).or_default() += 1;
            for t in &p.technologies {
                *technologies.entry(t.clone()).or_default() += 1;
            }
        }
        out.disks = ranked(disks);
        out.languages = ranked(languages);
        out.technologies = ranked(technologies);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disk_is_read_from_a_path() {
        assert_eq!(disk("c:\\Code\\app"), "C:");
        assert_eq!(disk("D:/Code"), "D:");
        assert_eq!(
            disk("\\\\wsl.localhost\\Ubuntu\\home\\me"),
            "\\\\wsl.localhost\\Ubuntu"
        );
        assert_eq!(disk("/home/me"), "");
    }

    #[test]
    fn the_most_frequent_comes_first() {
        let counts = HashMap::from([("Go".to_string(), 1), ("Rust".into(), 4), ("C".into(), 1)]);
        let names: Vec<String> = ranked(counts).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["Rust", "C", "Go"]);
    }
}
