//! Development tasks of NEXORA, run with `cargo xtask <task>`.
//!
//! Only the standard library and `serde_json` are used, so that the tasks
//! build fast.

#![allow(clippy::print_stdout, clippy::print_stderr)]

mod catalogue;
mod coverage;
mod i18n;
mod installer;
mod layers;
mod licenses;
mod msi;
mod msix;
mod opens;
mod package;
mod release;
mod sbom;
mod tools;
mod version;
mod winget;

use std::process::ExitCode;

const HELP: &str = "\
Usage: cargo xtask <task>

Tasks:
  build          Release build of nexora.exe (target/release)
  run            Build and run the release application
  package        NSIS installer of the release build (--user: per-user, no administrator rights)
                 (--portable: a zip that keeps its data beside the program, instead)
                 (--msi: a package of Windows Installer, for managed computers, instead)
                 (--msix: the package sent to the Microsoft Store, instead)
  installer-test Install, update and remove a test product beside NEXORA, without administrator rights
                 (--msi: only the package of Windows Installer, faster)
  sbom           Inventory of the linked crates (CycloneDX), target/release/nexora-<version>.cdx.json
  keygen         Signing key of the updates (--backup <file outside the repository>)
  release        Installers and signed update manifest in target/release/update (--channel, --notes-en, --notes-fr)
  publish        lint, tests, release, then send the installers and the manifest to NEXORA_PUBLISH_TARGET (--skip-checks)
  version        Set the version (X.Y.Z, X.Y.Z-alpha.N, -beta.N, -rc.N) and date the changelog
  changelog      Draft of the changelog from the commits since the last tag (--since <ref>)
  dev            Build and start nexora-dev.exe, apart from the installed application
  test           Run every test of the workspace
  e2e            End-to-end tests on the real application, in every language; opens windows
                 (--lang en|fr|en-XA: one language; a name: only the scenarios that contain it)
  visual         Compare the main screens, in both themes, with the images accepted before
                 (--accept: accept the current ones); opens a window
  screenshots    Take the screenshots of the README (docs/screenshots) on made-up projects; opens a window
  lint           rustfmt, clippy, layers, licences and cargo-deny
  coverage       Line coverage per crate against its threshold (--strict: fail below it)
                 (--screens: with the end-to-end scenarios; opens windows)
  check-layers   Check the dependencies allowed between crates and the use of unsafe
  i18n-check     Check the Fluent catalogues (--unused: list keys no Rust code uses yet)
  i18n-extract   Add the keys used by the code and defined nowhere, empty, to every language
  licenses       Regenerate the crate list of THIRD_PARTY_NOTICES.md (--check: fail if out of date)
  gallery        Open the component gallery (development)
  doctor         Check the development environment
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(task) = args.first() else {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    };
    let rest = &args[1..];
    let result = match task.as_str() {
        "build" => package::build(),
        "run" => tools::cargo(&["run", "--release", "--locked", "--package", "nexora-app"]),
        "package" if rest.iter().any(|a| a == "--portable") => package::portable(),
        "package" if rest.iter().any(|a| a == "--msi") => msi::run(),
        "package" if rest.iter().any(|a| a == "--msix") => msix::run(),
        "package" => package::run(rest.iter().any(|a| a == "--user")),
        "installer-test" => installer::run(rest.iter().any(|a| a == "--msi")),
        "sbom" => sbom::write().map(|file| println!("{}", file.display())),
        "keygen" => release::keygen(rest),
        "release" => release::release(rest),
        "publish" => release::publish(rest),
        "extensions" => catalogue::extensions(rest),
        "version" => version::bump(rest),
        "changelog" => version::changelog(rest),
        "dev" => tools::dev(),
        "gallery" => tools::cargo(&["run", "--package", "nexora-widgets", "--example", "gallery"]),
        "test" => tools::test(),
        "e2e" => e2e(rest),
        "visual" => visual(rest),
        "screenshots" => screenshots(),
        "lint" => lint(),
        "coverage" => coverage::run(rest),
        "check-layers" => layers::check(),
        "i18n-check" => i18n::check(rest.iter().any(|a| a == "--unused")),
        "i18n-extract" => i18n::extract(),
        "licenses" => licenses::run(rest.iter().any(|a| a == "--check")),
        "doctor" => tools::doctor(),
        "help" | "--help" | "-h" => {
            print!("{HELP}");
            Ok(())
        }
        other => Err(format!("unknown task `{other}`\n\n{HELP}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Runs the end-to-end tests on a development build, once per language.
fn e2e(args: &[String]) -> Result<(), String> {
    let mut languages = vec!["en", "fr", "en-XA"];
    let mut filter = Vec::new();
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        if arg == "--lang" {
            let asked = args.next().unwrap_or_default();
            languages.retain(|l| *l == asked);
            if languages.is_empty() {
                return Err(format!("unknown language `{asked}` (en, fr, en-XA)"));
            }
        } else {
            filter.push(arg);
        }
    }
    tools::cargo(&["build", "--locked", "--package", "nexora-app"])?;
    let mut failed = Vec::new();
    for language in languages {
        println!("end-to-end tests: {language}");
        let mut command = vec![
            "test",
            "--locked",
            "--package",
            "nexora-e2e",
            "--test",
            "scenarios",
            "--",
            "--ignored",
            // Each scenario has its own window, data and GitHub.
            "--test-threads=3",
        ];
        command.extend(&filter);
        if let Err(e) = tools::cargo_with(&command, &[("NEXORA_E2E_LANG", language)]) {
            failed.push(format!("{language}: {e}"));
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("\n"))
    }
}

/// Compares the main screens with the images in `target/visual/accepted`.
fn visual(args: &[String]) -> Result<(), String> {
    tools::cargo(&["build", "--locked", "--package", "nexora-app"])?;
    let folder = std::env::current_dir()
        .map_err(|e| e.to_string())?
        .join("target/visual");
    let folder = folder.to_string_lossy();
    let mut env = vec![("NEXORA_E2E_LANG", "en"), ("NEXORA_VISUAL", folder.as_ref())];
    if args.iter().any(|a| a == "--accept") {
        env.push(("NEXORA_VISUAL_ACCEPT", "1"));
    }
    let command = [
        "test",
        "--locked",
        "--package",
        "nexora-e2e",
        "--test",
        "visual",
        "--",
        "--ignored",
    ];
    tools::cargo_with(&command, &env)
        .map_err(|e| format!("{e}\nthe screens that changed are in {folder} (current, changes)"))
}

/// Takes the screenshots of the README again, in both languages.
fn screenshots() -> Result<(), String> {
    tools::cargo(&["build", "--locked", "--package", "nexora-app"])?;
    let folder = tools::root().join("docs/screenshots");
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let folder = folder.to_string_lossy();
    for language in ["en", "fr"] {
        tools::cargo_with(
            &[
                "test",
                "--locked",
                "--package",
                "nexora-e2e",
                "--test",
                "screenshots",
                "--",
                "--ignored",
            ],
            &[
                ("NEXORA_E2E_LANG", language),
                ("NEXORA_E2E_SHOTS", folder.as_ref()),
            ],
        )?;
    }
    Ok(())
}

/// Every check that must pass before a commit.
pub(crate) fn lint() -> Result<(), String> {
    tools::cargo(&["fmt", "--all", "--check"])?;
    tools::cargo(&[
        "clippy",
        "--workspace",
        "--all-targets",
        "--locked",
        "--",
        "--deny",
        "warnings",
    ])?;
    layers::check()?;
    i18n::check(false)?;
    licenses::run(true)?;
    if tools::has_cargo_subcommand("deny") {
        tools::cargo(&["deny", "--log-level", "error", "check"])
    } else if std::env::var_os("CI").is_some() {
        Err("cargo-deny is required in CI".into())
    } else {
        eprintln!(
            "warning: cargo-deny is not installed (cargo install --locked cargo-deny): licences not checked"
        );
        Ok(())
    }
}
