//! Whether an installed version meets what a project asks: npm ranges
//! (`^18`, `>=18 <21`, `18.x`, `18 || 20`), exact versions, Python
//! specifiers (`>=3.10,<4`, `~=3.11`, `==3.12.*`) and plain prefixes
//! (`20` accepts every 20.x).

use serde::{Deserialize, Serialize};

/// How an installed tool compares with what the project asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Fit {
    /// The installed version meets it.
    Compatible,
    /// It does not.
    Incompatible,
    /// The tool is not installed.
    Missing,
    /// The constraint (`lts/iron`, `stable`) or the version cannot be read.
    Unknown,
}

/// A version read loosely: up to three numbers, missing ones are zero.
fn numbers(text: &str) -> Option<(Vec<u64>, usize)> {
    let text = text.trim().trim_start_matches(['v', 'V']);
    let mut parts = Vec::new();
    for piece in text.split('.') {
        let digits: String = piece.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            break;
        }
        parts.push(digits.parse().ok()?);
        if digits.len() != piece.len() {
            break;
        }
    }
    if parts.is_empty() {
        return None;
    }
    let given = parts.len();
    parts.resize(3, 0);
    Some((parts, given))
}

fn version(text: &str) -> Option<semver::Version> {
    let (n, _) = numbers(text)?;
    Some(semver::Version::new(n[0], n[1], n[2]))
}

/// A Python specifier (`>=3.10`, `~=3.11`, `==3.12.*`) as an npm one.
fn python_to_npm(part: &str) -> Option<String> {
    let part = part.trim();
    if let Some(v) = part.strip_prefix("~=") {
        // ~=3.11 means >=3.11, <4 ; ~=3.11.2 means >=3.11.2, <3.12.
        let (n, given) = numbers(v)?;
        let upper = if given >= 3 {
            format!("{}.{}.0", n[0], n[1] + 1)
        } else {
            format!("{}.0.0", n[0] + 1)
        };
        return Some(format!(">={v}, <{upper}"));
    }
    if let Some(v) = part.strip_prefix("==") {
        return Some(v.trim_end_matches(".*").to_string());
    }
    if let Some(v) = part.strip_prefix("!=") {
        // Not expressible in one range; ignored (rarely decisive).
        let _ = v;
        return Some("*".to_string());
    }
    Some(part.to_string())
}

/// A plain version (`20`, `20.11`, `1.85.0`) as a range: what it names
/// and everything under it.
fn plain(text: &str) -> Option<String> {
    let text = text.trim().trim_start_matches(['v', '=']);
    if !text.chars().all(|c| c.is_ascii_digit() || c == '.') || text.is_empty() {
        return None;
    }
    let (_, given) = numbers(text)?;
    Some(if given >= 3 {
        format!("={text}")
    } else {
        format!("~{text}")
    })
}

/// Whether `installed` meets `constraint`.
#[must_use]
pub fn fit(constraint: &str, installed: Option<&str>) -> Fit {
    let Some(installed) = installed else {
        return Fit::Missing;
    };
    let Some(have) = version(installed) else {
        return Fit::Unknown;
    };
    let constraint = constraint.trim();
    // Prefixed versions (`temurin-17`, `python-3.12`): the number counts.
    let constraint = constraint
        .rsplit_once('-')
        .filter(|(name, v)| {
            name.chars().all(char::is_alphabetic) && v.starts_with(|c: char| c.is_ascii_digit())
        })
        .map_or(constraint, |(_, v)| v);
    let alternatives: Vec<String> = constraint
        .split("||")
        .map(|alt| {
            if let Some(range) = plain(alt) {
                return Some(range);
            }
            if alt.contains(['~', '!']) && alt.contains('=') || alt.contains("==") {
                let parts: Option<Vec<String>> = alt.split(',').map(python_to_npm).collect();
                return parts.map(|p| p.join(", "));
            }
            Some(alt.replace(',', " "))
        })
        .collect::<Option<_>>()
        .unwrap_or_default();
    if alternatives.is_empty() {
        return Fit::Unknown;
    }
    let mut understood = false;
    for alt in alternatives {
        // npm allows spaces between comparators; semver wants commas.
        let normalised = normalise(&alt);
        let Ok(req) = semver::VersionReq::parse(&normalised) else {
            continue;
        };
        understood = true;
        if req.matches(&have) {
            return Fit::Compatible;
        }
    }
    if understood {
        Fit::Incompatible
    } else {
        Fit::Unknown
    }
}

/// `>=18 <21` as `>=18, <21`; `18.x` as `18.*`.
fn normalise(range: &str) -> String {
    let range = range.replace(".x", ".*").replace(".X", ".*");
    let mut out: Vec<String> = Vec::new();
    for word in range.split([' ', ',']).filter(|w| !w.is_empty()) {
        if matches!(word, ">" | ">=" | "<" | "<=" | "=" | "^" | "~") {
            out.push(word.to_string());
            continue;
        }
        match out.last_mut() {
            Some(last) if matches!(last.as_str(), ">" | ">=" | "<" | "<=" | "=" | "^" | "~") => {
                last.push_str(word);
            }
            _ => out.push(word.to_string()),
        }
    }
    out.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_with_constraints() {
        let cases = [
            ("20", "20.11.1", Fit::Compatible),
            ("20", "18.19.0", Fit::Incompatible),
            ("20.11.1", "v20.11.1", Fit::Compatible),
            ("20.11.1", "20.11.0", Fit::Incompatible),
            (">=18", "20.0.0", Fit::Compatible),
            (">=18 <20", "20.0.0", Fit::Incompatible),
            ("^18.17", "18.19.0", Fit::Compatible),
            ("18.x", "18.2.0", Fit::Compatible),
            ("16 || 18", "18.0.0", Fit::Compatible),
            (">=3.10,<4", "3.12.1", Fit::Compatible),
            ("~=3.11", "3.13.0", Fit::Compatible),
            ("~=3.11.2", "3.12.0", Fit::Incompatible),
            ("==3.12.*", "3.12.4", Fit::Compatible),
            ("temurin-17", "17.0.10", Fit::Compatible),
            ("1.85.0", "1.86.0", Fit::Incompatible),
            ("lts/iron", "20.0.0", Fit::Unknown),
            ("stable", "1.85.0", Fit::Unknown),
            ("21", "21", Fit::Compatible),
        ];
        for (constraint, installed, want) in cases {
            assert_eq!(
                fit(constraint, Some(installed)),
                want,
                "{constraint} vs {installed}"
            );
        }
        assert_eq!(fit("20", None), Fit::Missing);
        assert_eq!(fit("20", Some("garbage")), Fit::Unknown);
    }
}
