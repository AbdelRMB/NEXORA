//! Line coverage of the tests, per crate, against the thresholds of the
//! project: 80 % for the domains that handle data and the system, 60 %
//! elsewhere. Measured with `cargo llvm-cov`; the thresholds only warn until
//! the release candidates, where `--strict` makes them blocking.

use std::collections::BTreeMap;
use std::path::Path;

use crate::tools;

/// Crates held to 80 % of their lines.
const STRICT_CRATES: [&str; 7] = [
    "nexora-core",
    "nexora-discovery",
    "nexora-git",
    "nexora-github",
    "nexora-process",
    "nexora-secrets",
    "nexora-db",
];
/// Threshold of the crates of [`STRICT_CRATES`], in percent.
const STRICT_THRESHOLD: f64 = 80.0;
/// Threshold of the other crates, in percent.
const DEFAULT_THRESHOLD: f64 = 60.0;
/// The summary written by `cargo llvm-cov`.
const SUMMARY: &str = "target/coverage/summary.json";

/// Lines of a crate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lines {
    /// Lines with code.
    pub count: u64,
    /// Lines run by a test.
    pub covered: u64,
}

impl Lines {
    /// Covered lines, in percent (100 without any line).
    #[must_use]
    #[allow(clippy::cast_precision_loss, reason = "line counts stay far below 2^52")]
    pub fn percent(self) -> f64 {
        if self.count == 0 {
            100.0
        } else {
            self.covered as f64 * 100.0 / self.count as f64
        }
    }
}

/// The threshold of `krate`, in percent.
#[must_use]
pub fn threshold(krate: &str) -> f64 {
    if STRICT_CRATES.contains(&krate) {
        STRICT_THRESHOLD
    } else {
        DEFAULT_THRESHOLD
    }
}

/// The crate of a source file (`…/crates/<crate>/src/…`); `None` outside
/// the crates (xtask, dependencies).
fn crate_of(file: &str) -> Option<String> {
    let file = file.replace('\\', "/");
    let rest = &file[file.rfind("/crates/")? + "/crates/".len()..];
    let (name, inside) = rest.split_once('/')?;
    inside.starts_with("src/").then(|| name.to_string())
}

/// Lines per crate of an `llvm-cov export` JSON summary.
///
/// # Errors
///
/// The text is not such a summary.
pub fn summarize(json: &str) -> Result<BTreeMap<String, Lines>, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("coverage summary: {e}"))?;
    let files = value["data"][0]["files"]
        .as_array()
        .ok_or("coverage summary: no `data[0].files`")?;
    let mut crates: BTreeMap<String, Lines> = BTreeMap::new();
    for file in files {
        let Some(krate) = file["filename"].as_str().and_then(crate_of) else {
            continue;
        };
        let lines = &file["summary"]["lines"];
        let entry = crates.entry(krate).or_default();
        entry.count += lines["count"].as_u64().unwrap_or(0);
        entry.covered += lines["covered"].as_u64().unwrap_or(0);
    }
    Ok(crates)
}

/// The crates under their threshold.
#[must_use]
pub fn below(crates: &BTreeMap<String, Lines>) -> Vec<String> {
    crates
        .iter()
        .filter(|(name, lines)| lines.percent() < threshold(name))
        .map(|(name, _)| name.clone())
        .collect()
}

/// `cargo xtask coverage [--strict]`: runs the tests with coverage and
/// prints the table; with `--strict`, a crate under its threshold fails.
///
/// # Errors
///
/// `cargo-llvm-cov` is missing or fails, the tests fail, or `--strict` with
/// a crate under its threshold.
pub fn run(args: &[String]) -> Result<(), String> {
    let strict = args.iter().any(|a| a == "--strict");
    if !tools::has_cargo_subcommand("llvm-cov") {
        return Err(
            "cargo-llvm-cov is required: rustup component add llvm-tools-preview, \
                    then cargo install --locked cargo-llvm-cov"
                .into(),
        );
    }
    let summary = tools::root().join(SUMMARY);
    if let Some(dir) = summary.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    tools::cargo(&[
        "llvm-cov",
        "--workspace",
        "--exclude",
        "xtask",
        "--locked",
        "--json",
        "--summary-only",
        "--output-path",
        SUMMARY,
    ])?;
    report(&summary, strict)
}

fn report(summary: &Path, strict: bool) -> Result<(), String> {
    let text = std::fs::read_to_string(summary).map_err(|e| format!("{}: {e}", summary.display()))?;
    let crates = summarize(&text)?;
    println!(
        "{:<22} {:>8} {:>8} {:>9}",
        "crate", "lines", "covered", "threshold"
    );
    for (name, lines) in &crates {
        let mark = if lines.percent() < threshold(name) {
            "  below"
        } else {
            ""
        };
        println!(
            "{name:<22} {:>8} {:>7.1}% {:>8.0}%{mark}",
            lines.count,
            lines.percent(),
            threshold(name)
        );
    }
    let below = below(&crates);
    if below.is_empty() {
        println!("every crate reaches its threshold");
        Ok(())
    } else if strict {
        Err(format!("coverage below the threshold: {}", below.join(", ")))
    } else {
        println!(
            "warning: coverage below the threshold (not blocking before the release candidates): {}",
            below.join(", ")
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_summed_per_crate_against_their_threshold() {
        let json = r#"{"data":[{"files":[
            {"filename":"C:\\w\\crates\\nexora-git\\src\\status.rs","summary":{"lines":{"count":100,"covered":90}}},
            {"filename":"C:\\w\\crates\\nexora-git\\src\\log.rs","summary":{"lines":{"count":100,"covered":50}}},
            {"filename":"/w/crates/nexora-ui/src/theme.rs","summary":{"lines":{"count":10,"covered":7}}},
            {"filename":"/w/crates/nexora-ui/tests/x.rs","summary":{"lines":{"count":10,"covered":0}}},
            {"filename":"/w/xtask/src/main.rs","summary":{"lines":{"count":10,"covered":0}}}
        ]}]}"#;
        let crates = summarize(json).unwrap();
        assert_eq!(crates.len(), 2);
        assert_eq!(
            crates["nexora-git"],
            Lines {
                count: 200,
                covered: 140
            }
        );
        assert!((crates["nexora-git"].percent() - 70.0).abs() < 1e-9);
        assert_eq!(below(&crates), ["nexora-git"]);
        assert!((threshold("nexora-ui") - 60.0).abs() < f64::EPSILON);
        assert!((Lines::default().percent() - 100.0).abs() < f64::EPSILON);
        assert!(summarize("{}").is_err());
    }
}
