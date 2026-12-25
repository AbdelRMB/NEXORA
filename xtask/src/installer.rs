//! `cargo xtask installer-test`: installs, updates and removes a test
//! product beside an installed NEXORA (another name, folder, registry keys
//! and link scheme), without administrator rights, and checks what each step
//! leaves on the computer. The application is a development build that only
//! sees a temporary folder and a vault in memory.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use crate::{package, tools};

const UNINSTALL: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\NEXORANEXORA Test";
const LINKS: &str = r"HKCU\Software\Classes\nexora-test";
/// Longest wait for the uninstaller, which goes on after it returns.
const WAIT: Duration = Duration::from_secs(60);

struct Bench {
    /// Where the product goes: a space and an accent, on purpose.
    dir: PathBuf,
    data: PathBuf,
}

pub fn run() -> Result<(), String> {
    if !cfg!(windows) {
        return Err("the installer only runs on Windows".into());
    }
    if registry(UNINSTALL, "DisplayVersion").is_some() {
        return Err("the test product is already installed: remove \"NEXORA Test\" first".into());
    }
    tools::cargo(&["build", "--locked", "--package", "nexora-app"])?;
    let root = std::env::temp_dir().join("nexora-installer");
    remove(&root)?;
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let bench = Bench {
        dir: root.join("dossier d'été"),
        data: root.join("data"),
    };
    let result = bench.play(&root);
    // Whatever failed, the test product does not stay.
    if bench.dir.join("uninstall.exe").is_file() {
        let _ = bench.uninstall(&["/S"]);
    }
    remove(&root)?;
    result?;
    println!("installer: install, update, links, removal with and without the data: ok");
    Ok(())
}

impl Bench {
    fn play(&self, root: &Path) -> Result<(), String> {
        let binary = tools::root().join("target").join("debug").join("nexora.exe");
        let first = root.join("first.exe");
        let second = root.join("second.exe");
        package::make("0.0.1", &binary, &first, &["SCOPE=user", "TEST=1"])?;
        package::make("0.0.2", &binary, &second, &["SCOPE=user", "TEST=1"])?;

        self.install(&first, &["/S"])?;
        self.expect_installed("0.0.1")?;
        let desktop = shortcut("Desktop")?;
        check(desktop.is_file(), "a shortcut on the desktop")?;

        // The user removed the shortcut: an update does not bring it back.
        std::fs::remove_file(&desktop).map_err(|e| e.to_string())?;
        self.keep_something()?;
        self.install(&second, &["/S", "/UPDATE"])?;
        self.expect_installed("0.0.2")?;
        check(!desktop.exists(), "no shortcut after an update")?;

        self.uninstall(&["/S"])?;
        self.expect_removed()?;
        check(
            self.data.join("data").join("nexora.db").is_file(),
            "the data kept",
        )?;

        self.install(&second, &["/S"])?;
        self.uninstall(&["/S", "/DELETEDATA"])?;
        self.expect_removed()?;
        check(!self.data.exists(), "no data left")
    }

    fn install(&self, setup: &Path, args: &[&str]) -> Result<(), String> {
        let mut cmd = Command::new(setup);
        cmd.args(args);
        // The last argument, never quoted: how NSIS reads the folder.
        #[cfg(windows)]
        std::os::windows::process::CommandExt::raw_arg(&mut cmd, format!("/D={}", self.dir.display()));
        let status = cmd.status().map_err(|e| format!("{}: {e}", setup.display()))?;
        check(status.success(), "the installer succeeds")
    }

    fn uninstall(&self, args: &[&str]) -> Result<(), String> {
        let file = self.dir.join("uninstall.exe");
        let status = Command::new(&file)
            .args(args)
            .env("NEXORA_E2E", "installer")
            .env("NEXORA_DATA_DIR", &self.data)
            .status()
            .map_err(|e| format!("{}: {e}", file.display()))?;
        check(status.success(), "the uninstaller starts")?;
        // It runs from a copy of itself, and the registry goes last.
        let start = Instant::now();
        while self.dir.exists() || registry(UNINSTALL, "DisplayVersion").is_some() {
            check(start.elapsed() < WAIT, "the uninstaller ends")?;
            std::thread::sleep(Duration::from_millis(200));
        }
        Ok(())
    }

    /// Files where NEXORA keeps its own.
    fn keep_something(&self) -> Result<(), String> {
        for (dir, file) in [("data", "nexora.db"), ("backups", "x.db"), ("logs", "a.log")] {
            let dir = self.data.join(dir);
            std::fs::create_dir_all(&dir)
                .and_then(|()| std::fs::write(dir.join(file), "x"))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn expect_installed(&self, version: &str) -> Result<(), String> {
        let exe = self.dir.join("nexora.exe");
        check(exe.is_file(), "the application")?;
        check(shortcut("Programs")?.is_file(), "a shortcut in the Start menu")?;
        check(
            registry(UNINSTALL, "DisplayVersion").as_deref() == Some(version),
            "its version in Apps & features",
        )?;
        let command = format!("\"{}\" --open \"%1\"", exe.display());
        check(
            registry(&format!(r"{LINKS}\shell\open\command"), "") == Some(command),
            "the command of the links",
        )
    }

    fn expect_removed(&self) -> Result<(), String> {
        check(!self.dir.exists(), "no folder left")?;
        check(!shortcut("Programs")?.exists(), "no shortcut left")?;
        check(
            registry(LINKS, "URL Protocol").is_none() && registry(UNINSTALL, "Links").is_none(),
            "no registry key left",
        )
    }
}

fn check(ok: bool, what: &str) -> Result<(), String> {
    ok.then_some(()).ok_or_else(|| format!("expected: {what}"))
}

/// The shortcut of the test product in a folder of the user (`Desktop`,
/// `Programs`), wherever Windows puts it.
fn shortcut(folder: &str) -> Result<PathBuf, String> {
    let script =
        format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8;[Environment]::GetFolderPath('{folder}')");
    let dir = tools::output(
        "powershell",
        &["-NoProfile", "-NonInteractive", "-Command", &script],
    )
    .filter(|d| !d.is_empty())
    .ok_or_else(|| format!("folder {folder} not found"))?;
    Ok(Path::new(&dir).join("NEXORA Test.lnk"))
}

/// A value of the registry; an empty name is the default value.
fn registry(key: &str, name: &str) -> Option<String> {
    let key = key.replace("HKCU", "HKCU:");
    let name = if name.is_empty() { "(default)" } else { name };
    let script = format!(
        "[Console]::OutputEncoding=[Text.Encoding]::UTF8;\
         (Get-ItemProperty -LiteralPath '{key}' -Name '{name}' -ErrorAction Stop).'{name}'"
    );
    // `powershell` ends with 1 when the value is missing.
    tools::output(
        "powershell",
        &["-NoProfile", "-NonInteractive", "-Command", &script],
    )
}

fn remove(dir: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{}: {e}", dir.display())),
        _ => Ok(()),
    }
}
