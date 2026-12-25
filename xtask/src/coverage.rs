//! Line coverage of the tests, per crate, against the thresholds of the
//! project: 80 % for the domains that handle data and the system, 60 %
//! elsewhere. Measured with `cargo llvm-cov`; the thresholds only warn until
//! the release candidates, where `--strict` makes them blocking.

use std::collections::BTreeMap;
use std::path::Path;

use crate::tools;

/// What the tests without a window cannot reach: the views and what drives
/// them. Only `--screens` holds them to their threshold.
const SCREENS: [&str; 2] = ["nexora-app", "nexora-e2e"];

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

/// `cargo xtask coverage [--strict] [--screens]`: runs the tests with
/// coverage and prints the table; with `--strict`, a crate under its
/// threshold fails; with `--screens`, the end-to-end scenarios count too
/// (they open windows).
///
/// # Errors
///
/// `cargo-llvm-cov` is missing or fails, the tests fail, or `--strict` with
/// a crate under its threshold.
pub fn run(args: &[String]) -> Result<(), String> {
    let strict = args.iter().any(|a| a == "--strict");
    let screens = args.iter().any(|a| a == "--screens");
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
    if screens {
        with_screens()?;
    } else {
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
    }
    report(&summary, strict, screens)
}

/// The tests, then the end-to-end scenarios on an application that counts
/// its lines too.
fn with_screens() -> Result<(), String> {
    let target = tools::root().join("target/llvm-cov-target");
    let target = target.to_string_lossy().into_owned();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let output = std::process::Command::new(cargo)
        .args(["llvm-cov", "show-env"])
        .env("CARGO_TARGET_DIR", &target)
        .current_dir(tools::root())
        .output()
        .map_err(|e| format!("cannot run cargo: {e}"))?;
    let mut env = variables(&String::from_utf8_lossy(&output.stdout));
    if !output.status.success() || env.is_empty() {
        return Err("`cargo llvm-cov show-env` failed".into());
    }
    env.push(("CARGO_TARGET_DIR".into(), target));
    env.push(("NEXORA_E2E_LANG".into(), "en".into()));
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let cargo = |line: &str| tools::cargo_with(&line.split(' ').collect::<Vec<_>>(), &env);
    cargo("llvm-cov clean --workspace")?;
    cargo("test --workspace --exclude xtask --locked")?;
    cargo("build --locked --package nexora-app")?;
    cargo("test --locked --package nexora-e2e --test scenarios -- --ignored --test-threads=3")?;
    cargo(&format!(
        "llvm-cov report --json --summary-only --output-path {SUMMARY}"
    ))
}

/// The variables of `cargo llvm-cov show-env`: `NAME=value` or
/// `NAME='value'`.
fn variables(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| line.trim().split_once('='))
        .map(|(name, value)| (name.to_string(), value.trim_matches('\'').to_string()))
        .collect()
}

fn report(summary: &Path, strict: bool, screens: bool) -> Result<(), String> {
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
    let mut below = below(&crates);
    if !screens {
        let seen = below.len();
        below.retain(|name| !SCREENS.contains(&name.as_str()));
        if below.len() < seen {
            println!("{} count only with --screens", SCREENS.join(" and "));
        }
    }
    if below.is_empty() {
        println!("every crate reaches its threshold");
        Ok(())
    } else if strict {
        Err(format!("coverage below the threshold: {}", below.join(", ")))
    } else {
        println!("warning: coverage below the threshold: {}", below.join(", "));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variables_lose_their_quotes() {
        assert_eq!(
            variables("CARGO_LLVM_COV=1\nRUSTC_WRAPPER='C:\\a b\\x.exe'\n\n"),
            [
                ("CARGO_LLVM_COV".to_string(), "1".to_string()),
                ("RUSTC_WRAPPER".to_string(), "C:\\a b\\x.exe".to_string()),
            ]
        );
    }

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
