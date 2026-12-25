//! Who should review a pull request: the owners of the files it changes
//! (`CODEOWNERS`), and the people GitHub suggests.

use nexora_core::AppError;
use serde_json::json;

use crate::client::Client;
use crate::pulls::{bad, valid_branch};
use crate::repos::repo_path;

/// Where GitHub looks for the owners; the first found is used.
const PLACES: [&str; 3] = [".github/CODEOWNERS", "CODEOWNERS", "docs/CODEOWNERS"];
/// Largest file GitHub reads (3 MB).
const MAX_FILE: usize = 3 * 1024 * 1024;

/// Who could review a pull request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReviewHints {
    /// The people GitHub suggests: they changed the same lines before.
    pub suggested: Vec<String>,
    /// The `CODEOWNERS` file of the base branch, if any.
    pub owners: Option<Owners>,
}

/// A `CODEOWNERS` file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Owners(Vec<(String, Vec<String>)>);

impl Owners {
    /// Reads the file: a pattern and its owners by line. A line without a
    /// meaning is skipped, as GitHub does.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut rules = Vec::new();
        for line in text.lines() {
            // A space in a pattern is escaped.
            let line = line.replace("\\ ", "\u{0}");
            let mut words = line
                .split_whitespace()
                .take_while(|w| !w.starts_with('#'))
                .map(|w| w.replace('\u{0}', " "));
            let Some(pattern) = words.next() else { continue };
            // Not supported by GitHub: negation and character ranges.
            if pattern.starts_with('!') || pattern.contains('[') {
                continue;
            }
            rules.push((
                pattern,
                words.map(|w| w.trim_start_matches('@').to_string()).collect(),
            ));
        }
        Self(rules)
    }

    /// The owners of `path`: the last rule that matches decides, also when
    /// it names nobody.
    #[must_use]
    pub fn of(&self, path: &str) -> &[String] {
        self.0
            .iter()
            .rev()
            .find(|(pattern, _)| matches(pattern, path))
            .map_or(&[], |(_, owners)| owners.as_slice())
    }

    /// The owners of `paths`, each once, in order.
    #[must_use]
    pub fn of_all<'a>(&self, paths: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for path in paths {
            for owner in self.of(path) {
                if !out.contains(owner) {
                    out.push(owner.clone());
                }
            }
        }
        out
    }
}

/// Whether the pattern of a rule covers `path`: like `.gitignore`, a
/// pattern with a `/` before its end starts at the root, another one
/// matches anywhere, and a folder covers what it holds.
fn matches(pattern: &str, path: &str) -> bool {
    let folder_only = pattern.ends_with('/');
    let trimmed = pattern.trim_end_matches('/');
    let anchored = trimmed.contains('/');
    let wanted: Vec<&str> = trimmed.trim_start_matches('/').split('/').collect();
    let parts: Vec<&str> = path.split('/').collect();
    if wanted == [""] {
        return true;
    }
    // `docs/*` holds the files of the folder, not those of its folders.
    let direct = anchored && !folder_only && wanted.last() == Some(&"*");
    let starts = if anchored { 0..1 } else { 0..parts.len() };
    starts.into_iter().any(|start| {
        let rest = &parts[start..];
        (1..=rest.len()).any(|end| {
            let whole = end == rest.len();
            if (direct && !whole) || (folder_only && whole) {
                return false;
            }
            segments(&wanted, &rest[..end])
        })
    })
}

/// Whether the folders and the name of `path` are those of `pattern`; `**`
/// stands for any number of folders.
fn segments(pattern: &[&str], path: &[&str]) -> bool {
    // `reach[j]`: the pattern read so far covers the first `j` parts.
    let mut reach = vec![false; path.len() + 1];
    reach[0] = true;
    for wanted in pattern {
        let mut next = vec![false; path.len() + 1];
        if *wanted == "**" {
            let mut seen = false;
            for (from, to) in reach.iter().zip(&mut next) {
                seen |= *from;
                *to = seen;
            }
        } else {
            for (i, part) in path.iter().enumerate() {
                next[i + 1] = reach[i] && name(wanted, part);
            }
        }
        reach = next;
    }
    reach[path.len()]
}

/// Whether a name is that of a pattern with `*` and `?`.
fn name(pattern: &str, text: &str) -> bool {
    let text: Vec<char> = text.chars().collect();
    let mut reach = vec![false; text.len() + 1];
    reach[0] = true;
    for wanted in pattern.chars() {
        let mut next = vec![false; text.len() + 1];
        if wanted == '*' {
            let mut seen = false;
            for (from, to) in reach.iter().zip(&mut next) {
                seen |= *from;
                *to = seen;
            }
        } else {
            for (i, c) in text.iter().enumerate() {
                next[i + 1] = reach[i] && (wanted == '?' || wanted == *c);
            }
        }
        reach = next;
    }
    reach[text.len()]
}

impl Client {
    /// Who could review the pull request `number`, going into `base`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn review_hints(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        base: &str,
    ) -> Result<ReviewHints, AppError> {
        repo_path(owner, name)?;
        if number == 0 {
            return Err(bad("number"));
        }
        if !valid_branch(base) {
            return Err(bad("base"));
        }
        let at = |i: usize| format!("{base}:{}", PLACES[i]);
        let data = self.graphql(
            "query($owner: String!, $name: String!, $number: Int!, $a: String!, $b: String!, $c: String!) { \
             repository(owner: $owner, name: $name) { \
             pullRequest(number: $number) { suggestedReviewers { reviewer { login } } } \
             a: object(expression: $a) { ... on Blob { text } } \
             b: object(expression: $b) { ... on Blob { text } } \
             c: object(expression: $c) { ... on Blob { text } } } }",
            &json!({ "owner": owner, "name": name, "number": number, "a": at(0), "b": at(1), "c": at(2) }),
        )?;
        let repository = &data["repository"];
        let suggested = repository["pullRequest"]["suggestedReviewers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s["reviewer"]["login"].as_str().map(str::to_string))
            .collect();
        let owners = ["a", "b", "c"]
            .iter()
            .find_map(|k| repository[*k]["text"].as_str())
            .filter(|text| text.len() <= MAX_FILE)
            .map(Owners::parse);
        Ok(ReviewHints { suggested, owners })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_cover_what_github_says_they_do() {
        for (pattern, path, covered) in [
            ("*", "a/b.rs", true),
            ("*.js", "web/deep/app.js", true),
            ("*.js", "web/app.ts", false),
            ("/build/logs/", "build/logs/a/b.txt", true),
            ("/build/logs/", "x/build/logs/b.txt", false),
            ("docs/*", "docs/start.md", true),
            ("docs/*", "docs/app/deep.md", false),
            ("apps/", "x/apps/y/z", true),
            ("apps/", "apps", false),
            ("/docs/", "docs/a", true),
            ("/scripts", "scripts/run.sh", true),
            ("**/logs", "build/logs/a", true),
            ("**/logs", "logs/a", true),
            ("/apps/**/test?", "apps/a/b/test1", true),
            ("/", "a", true),
        ] {
            assert_eq!(matches(pattern, path), covered, "{pattern} {path}");
        }
    }

    #[test]
    fn the_last_rule_decides() {
        let owners = Owners::parse(
            "# all\n* @octo @team/core # why\n\n*.md docs@example.com\n/free/\n!no @x\nmy\\ file @zoe\n",
        );
        assert_eq!(owners.of("a.rs"), ["octo", "team/core"]);
        assert_eq!(owners.of("a.md"), ["docs@example.com"]);
        assert_eq!(owners.of("free/a.rs"), [""; 0]);
        assert_eq!(owners.of("my file"), ["zoe"]);
        assert_eq!(
            owners.of_all(["a.rs", "b.md", "c.rs"]),
            ["octo", "team/core", "docs@example.com"]
        );
    }

    #[test]
    fn many_stars_are_read_quickly() {
        let pattern = "*a".repeat(200);
        assert!(!name(&pattern, &"a".repeat(150)));
        assert!(!segments(&["**", "a"].repeat(100), &["a"; 60]));
    }
}
