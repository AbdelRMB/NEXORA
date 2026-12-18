//! `cargo xtask version` and `cargo xtask changelog`: version numbers
//! (`SemVer`, pre-releases `-alpha.N`, `-beta.N`, `-rc.N` only) and the draft
//! of the changelog from the Conventional Commits since the last tag
//! (ADR-0014).

use std::cmp::Ordering;
use std::fmt;
use std::fmt::Write as _;

use crate::{package, tools};

/// Heading of the changes not released yet in `CHANGELOG.md`.
const UNRELEASED: &str = "## [Non publié]";

/// A pre-release stage, in release order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Alpha,
    Beta,
    Rc,
}

impl Stage {
    const fn name(self) -> &'static str {
        match self {
            Stage::Alpha => "alpha",
            Stage::Beta => "beta",
            Stage::Rc => "rc",
        }
    }
}

/// A version of NEXORA: `X.Y.Z` or `X.Y.Z-<stage>.N`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<(Stage, u64)>,
}

impl Version {
    /// Reads `text`, refusing build metadata, leading zeros and any other
    /// pre-release than `alpha.N`, `beta.N` and `rc.N` (N ≥ 1).
    pub fn parse(text: &str) -> Result<Self, String> {
        let bad = || format!("`{text}` is not X.Y.Z or X.Y.Z-alpha.N, -beta.N, -rc.N");
        let number = |part: &str| -> Result<u64, String> {
            if part.is_empty()
                || (part.len() > 1 && part.starts_with('0'))
                || !part.bytes().all(|b| b.is_ascii_digit())
            {
                return Err(bad());
            }
            part.parse().map_err(|_| bad())
        };
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };
        let parts: Vec<&str> = core.split('.').collect();
        let [major, minor, patch] = parts.as_slice() else {
            return Err(bad());
        };
        let pre = match pre {
            None => None,
            Some(pre) => {
                let (stage, n) = pre.split_once('.').ok_or_else(bad)?;
                let stage = match stage {
                    "alpha" => Stage::Alpha,
                    "beta" => Stage::Beta,
                    "rc" => Stage::Rc,
                    _ => return Err(bad()),
                };
                let n = number(n)?;
                if n == 0 {
                    return Err(bad());
                }
                Some((stage, n))
            }
        };
        Ok(Self {
            major: number(major)?,
            minor: number(minor)?,
            patch: number(patch)?,
            pre,
        })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre, other.pre) {
                (None, None) => Ordering::Equal,
                // A release comes after its pre-releases.
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => a.cmp(&b),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some((stage, n)) = self.pre {
            write!(f, "-{}.{n}", stage.name())?;
        }
        Ok(())
    }
}

/// `Cargo.toml` with the version of `[workspace.package]` replaced.
fn with_version(manifest: &str, version: &Version) -> Result<String, String> {
    let start = manifest
        .find("[workspace.package]")
        .ok_or("no [workspace.package] in Cargo.toml")?;
    let line_start = manifest[start..]
        .find("\nversion = \"")
        .map(|i| start + i + 1)
        .ok_or("no version in [workspace.package]")?;
    let line_end = manifest[line_start..]
        .find('\n')
        .map_or(manifest.len(), |i| line_start + i);
    Ok(format!(
        "{}version = \"{version}\"{}",
        &manifest[..line_start],
        &manifest[line_end..]
    ))
}

/// `CHANGELOG.md` with the unreleased changes moved under `version`, and
/// an empty unreleased section above them.
fn with_release(changelog: &str, version: &Version, date: &str) -> Result<String, String> {
    let start = changelog
        .find(UNRELEASED)
        .ok_or_else(|| format!("no `{UNRELEASED}` section in CHANGELOG.md"))?;
    let body_start = start + UNRELEASED.len();
    let body_end = changelog[body_start..]
        .find("\n## ")
        .map_or(changelog.len(), |i| body_start + i + 1);
    let body = changelog[body_start..body_end].trim();
    if !body.lines().any(|l| l.starts_with("- ")) {
        return Err("the unreleased section of CHANGELOG.md is empty: describe the changes first".into());
    }
    Ok(format!(
        "{}{UNRELEASED}\n\n## [{version}] - {date}\n\n{body}\n\n{}",
        &changelog[..start],
        &changelog[body_end..]
    ))
}

/// Today in UTC, `YYYY-MM-DD`.
fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    civil(i64::try_from(secs / 86_400).unwrap_or(0))
}

/// The date of a day counted from 1970-01-01 (Howard Hinnant's algorithm).
fn civil(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// `cargo xtask version <X.Y.Z[-stage.N]>`: sets the version of the
/// workspace and dates the changelog. Commit and tag stay with the owner.
pub fn bump(args: &[String]) -> Result<(), String> {
    let wanted = args
        .first()
        .ok_or("usage: cargo xtask version <X.Y.Z[-alpha.N|-beta.N|-rc.N]>")?;
    let next = Version::parse(wanted.trim_start_matches('v'))?;
    let current = Version::parse(&package::version()?)?;
    if next <= current {
        return Err(format!("{next} must come after the current version {current}"));
    }
    let root = tools::root();
    let manifest_file = root.join("Cargo.toml");
    let changelog_file = root.join("CHANGELOG.md");
    let manifest = std::fs::read_to_string(&manifest_file).map_err(|e| e.to_string())?;
    let changelog = std::fs::read_to_string(&changelog_file).map_err(|e| e.to_string())?;
    // Both checked before anything is written.
    let manifest = with_version(&manifest, &next)?;
    let changelog = with_release(&changelog, &next, &today())?;
    std::fs::write(&manifest_file, manifest).map_err(|e| e.to_string())?;
    std::fs::write(&changelog_file, changelog).map_err(|e| e.to_string())?;
    tools::cargo(&["update", "--workspace", "--offline"])?;
    let channel = if next.pre.is_some() { " --channel beta" } else { "" };
    println!("version {current} -> {next}: Cargo.toml, Cargo.lock and CHANGELOG.md updated");
    println!("next steps:");
    println!("  1. reread CHANGELOG.md (section [{next}])");
    println!("  2. git commit -am \"chore(release): version {next}\"");
    println!("  3. git tag -a v{next} -m \"NEXORA {next}\"");
    println!("  4. cargo xtask release{channel}");
    Ok(())
}

/// A commit, read from its subject line.
#[derive(Debug, PartialEq, Eq)]
struct Commit<'a> {
    kind: &'a str,
    scope: Option<&'a str>,
    breaking: bool,
    description: &'a str,
}

/// `type(scope)!: description`, or `None` for a subject that does not
/// follow Conventional Commits.
fn commit(subject: &str) -> Option<Commit<'_>> {
    let (head, description) = subject.split_once(": ")?;
    let (head, breaking) = match head.strip_suffix('!') {
        Some(head) => (head, true),
        None => (head, false),
    };
    let (kind, scope) = match head.split_once('(') {
        Some((kind, rest)) => (kind, Some(rest.strip_suffix(')')?)),
        None => (head, None),
    };
    (!kind.is_empty() && kind.bytes().all(|b| b.is_ascii_lowercase())).then_some(Commit {
        kind,
        scope,
        breaking,
        description: description.trim(),
    })
}

/// Sections of the changelog, in order, and the commit types they take.
const SECTIONS: &[(&str, &[&str])] = &[
    ("Ajouté", &["feat"]),
    ("Modifié", &["perf", "refactor", "revert"]),
    ("Corrigé", &["fix"]),
    ("Sécurité", &["security"]),
];

/// The draft of the changelog for `subjects` (newest first): one line per
/// commit that changes the application; documentation, tests, build and
/// maintenance are counted, not listed.
fn draft(subjects: &[&str]) -> String {
    let commits: Vec<Commit<'_>> = subjects.iter().filter_map(|s| commit(s)).collect();
    let mut out = String::new();
    for (title, kinds) in SECTIONS {
        let lines: Vec<String> = commits
            .iter()
            .filter(|c| kinds.contains(&c.kind))
            .map(|c| {
                let scope = c.scope.map_or_else(String::new, |s| format!(" ({s})"));
                let warning = if c.breaking { "**Incompatible** : " } else { "" };
                format!("- {warning}{}{scope}", c.description)
            })
            .collect();
        if !lines.is_empty() {
            let _ = write!(out, "### {title}\n\n{}\n\n", lines.join("\n"));
        }
    }
    let other = commits
        .iter()
        .filter(|c| !SECTIONS.iter().any(|(_, kinds)| kinds.contains(&c.kind)))
        .count();
    let unknown = subjects.len() - commits.len();
    let _ = writeln!(
        out,
        "<!-- Not listed: {other} commits of documentation, tests, build or maintenance; {unknown} outside Conventional Commits. -->"
    );
    out
}

/// `cargo xtask changelog [--since <ref>]`: prints the draft of the
/// changes since the last `v*` tag (or `<ref>`), to reread and rewrite for
/// the users in `CHANGELOG.md`.
pub fn changelog(args: &[String]) -> Result<(), String> {
    let since = match args {
        [flag, value, ..] if flag == "--since" => Some(value.clone()),
        [] => tools::output("git", &["describe", "--tags", "--abbrev=0", "--match", "v*"]),
        _ => return Err("usage: cargo xtask changelog [--since <ref>]".into()),
    };
    let range = since
        .as_ref()
        .map_or_else(|| "HEAD".to_string(), |s| format!("{s}..HEAD"));
    let log = tools::output("git", &["log", "--no-merges", "--format=%s", &range])
        .ok_or("cannot read the history with git")?;
    let subjects: Vec<&str> = log.lines().filter(|l| !l.is_empty()).collect();
    println!(
        "<!-- Changes since {}: reread and rewrite for the users before copying into CHANGELOG.md. -->\n",
        since.as_deref().unwrap_or("the first commit")
    );
    print!("{}", draft(&subjects));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_parsed_and_ordered_as_semver() {
        let v = |s| Version::parse(s).unwrap();
        assert_eq!(v("1.2.3-rc.2").to_string(), "1.2.3-rc.2");
        assert!(v("1.0.0-alpha.1") < v("1.0.0-alpha.2"));
        assert!(v("1.0.0-alpha.9") < v("1.0.0-beta.1"));
        assert!(v("1.0.0-rc.1") < v("1.0.0"));
        assert!(v("1.0.0") < v("1.0.1-alpha.1"));
        assert!(v("0.9.10") > v("0.9.9"));
        for bad in [
            "1.2",
            "1.2.3.4",
            "01.2.3",
            "1.2.3-beta",
            "1.2.3-beta.0",
            "1.2.3-dev.1",
            "1.2.3+build",
            "v1.2.3",
        ] {
            assert!(Version::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_workspace_version_is_replaced_alone() {
        let manifest = "[workspace.package]\nedition = \"2024\"\nversion = \"0.0.0\"\n\n[dependencies]\nversion = \"9\"\n";
        let out = with_version(manifest, &Version::parse("0.1.0-beta.1").unwrap()).unwrap();
        assert_eq!(
            out,
            "[workspace.package]\nedition = \"2024\"\nversion = \"0.1.0-beta.1\"\n\n[dependencies]\nversion = \"9\"\n"
        );
    }

    #[test]
    fn the_changelog_gets_a_dated_section() {
        let version = Version::parse("0.1.0").unwrap();
        let text = "# Changelog\n\n## [Non publié]\n\n### Ajouté\n\n- A thing.\n";
        assert_eq!(
            with_release(text, &version, "2026-12-18").unwrap(),
            "# Changelog\n\n## [Non publié]\n\n## [0.1.0] - 2026-12-18\n\n### Ajouté\n\n- A thing.\n\n"
        );
        let released = "# Changelog\n\n## [Non publié]\n\n## [0.1.0] - 2026-12-18\n\n- A thing.\n";
        assert!(with_release(released, &version, "2026-12-19").is_err());
    }

    #[test]
    fn dates_are_computed_without_a_library() {
        assert_eq!(civil(0), "1970-01-01");
        assert_eq!(civil(20_805), "2026-12-18");
        assert_eq!(civil(11_016), "2000-02-29");
    }

    #[test]
    fn the_draft_groups_conventional_commits() {
        let subjects = [
            "feat(settings): rechercher les paramètres",
            "fix(git)!: ignorer les hooks",
            "docs: décrire la base",
            "security(process): refuser les chemins relatifs",
            "Merge branch x",
        ];
        assert_eq!(
            commit("feat(db)!: x"),
            Some(Commit {
                kind: "feat",
                scope: Some("db"),
                breaking: true,
                description: "x"
            })
        );
        assert_eq!(
            draft(&subjects),
            "### Ajouté\n\n- rechercher les paramètres (settings)\n\n### Corrigé\n\n- **Incompatible** : ignorer les hooks (git)\n\n### Sécurité\n\n- refuser les chemins relatifs (process)\n\n<!-- Not listed: 1 commits of documentation, tests, build or maintenance; 1 outside Conventional Commits. -->\n"
        );
    }
}
