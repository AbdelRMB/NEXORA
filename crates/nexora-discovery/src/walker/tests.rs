//! Tests of the walker on real folder trees.

use std::path::Path;
use std::sync::Mutex;

use super::Walker;
use crate::exclusions::{Environment, Matcher, default_rules};
use crate::plan::Root;
use crate::types::{Candidate, Counters, Kind, Options};

fn write(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

/// A repository at `rel` whose origin is `url`.
fn repo(root: &Path, rel: &str, url: &str) {
    write(root, &format!("{rel}/.git/HEAD"), "ref: refs/heads/main\n");
    std::fs::create_dir_all(root.join(rel).join(".git/objects")).unwrap();
    write(
        root,
        &format!("{rel}/.git/config"),
        &format!("[remote \"origin\"]\n\turl = {url}\n"),
    );
}

fn walk(root: &Path, options: &Options) -> (Vec<Candidate>, crate::types::Totals) {
    let env = Environment {
        os: std::env::consts::OS.to_string(),
        ..Environment::default()
    };
    let matcher = Matcher::new(&default_rules(&env));
    let plan_root = Root {
        path: root.display().to_string(),
        volume_id: "v".into(),
        concurrency: 3,
        ..Root::default()
    };
    let stats = Counters::default();
    let found = Mutex::new(Vec::new());
    let emit = |c: Candidate| found.lock().unwrap().push(c);
    let gate = || Ok(());
    Walker::new(options, &matcher, &plan_root, &stats, &emit, &gate)
        .walk()
        .unwrap();
    let mut found = found.into_inner().unwrap();
    found.sort_by(|a, b| a.path.cmp(&b.path));
    (found, stats.snapshot())
}

fn rel(root: &Path, c: &Candidate) -> String {
    Path::new(&c.path)
        .strip_prefix(root)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/")
}

#[test]
fn repositories_and_projects_are_found_and_exclusions_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repo(root, "code/app", "git@github.com:owner/app.git");
    write(
        root,
        "code/app/package.json",
        r#"{"dependencies":{"react":"19"}}"#,
    );
    write(root, "code/app/inner/go.mod", "module x");
    repo(root, "code/lab", "https://gitlab.com/g/lab.git");
    write(root, "code/tool/Cargo.toml", "[package]");
    write(root, "code/tool/target/other/go.mod", "module y");
    write(root, "code/web/node_modules/dep/package.json", "{}");
    write(root, "code/web/package.json", "{}");
    write(root, "code/hidden/.nexora-ignore", "");
    write(root, "code/hidden/go.mod", "module z");
    write(root, "notes/readme.txt", "");
    let options = Options {
        detect_non_git: true,
        ..Options::default()
    };
    let (found, totals) = walk(root, &options);
    let names: Vec<_> = found.iter().map(|c| (rel(root, c), c.kind)).collect();
    assert_eq!(
        names,
        [
            ("code/app".to_string(), Kind::Repository),
            ("code/lab".to_string(), Kind::Repository),
            ("code/tool".to_string(), Kind::Project),
            ("code/web".to_string(), Kind::Project),
        ]
    );
    let app = &found[0];
    assert!(app.git.as_ref().unwrap().is_github());
    assert_eq!(app.git.as_ref().unwrap().head.branch, "main");
    let techs: Vec<_> = app.technologies.iter().map(|d| d.technology).collect();
    assert_eq!(techs, ["node", "react"]);
    assert!(app.last_activity.is_some());
    assert_eq!(totals.repos, 2);
    assert_eq!(totals.github, 1);
    assert_eq!(totals.projects, 2);
    assert!(totals.pruned >= 2);
}

#[test]
fn github_only_keeps_github_repositories() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repo(root, "a", "https://github.com/o/a");
    repo(root, "b", "https://gitlab.com/o/b");
    write(root, "c/go.mod", "module c");
    let options = Options {
        github_only: true,
        detect_non_git: true,
        ..Options::default()
    };
    let (found, totals) = walk(root, &options);
    assert_eq!(found.iter().map(|c| rel(root, c)).collect::<Vec<_>>(), ["a"]);
    assert_eq!(totals.repos, 2);
}

#[test]
fn submodules_come_with_their_repository() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repo(root, "main", "https://github.com/o/main");
    write(
        root,
        "main/.gitmodules",
        "[submodule \"lib\"]\n\tpath = libs/lib\n[submodule \"bad\"]\n\tpath = ../escape\n",
    );
    write(root, "main/.git/modules/lib/HEAD", "ref: refs/heads/dev\n");
    write(root, "main/libs/lib/.git", "gitdir: ../../.git/modules/lib\n");
    let (found, _) = walk(root, &Options::default());
    assert_eq!(found.len(), 2);
    let sub = found.iter().find(|c| c.kind == Kind::Submodule).unwrap();
    assert_eq!(rel(root, sub), "main/libs/lib");
    assert_eq!(sub.parent, root.join("main").display().to_string());
    assert_eq!(sub.git.as_ref().unwrap().head.branch, "dev");
}

#[test]
fn nested_repositories_are_found_on_request_and_depth_is_bounded() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repo(root, "outer", "https://github.com/o/outer");
    repo(root, "outer/vendor/inner", "https://github.com/o/inner");
    repo(root, "a/b/c/deep", "https://github.com/o/deep");
    let (flat, _) = walk(root, &Options::default());
    assert_eq!(flat.len(), 2);
    let nested = Options {
        nested_repositories: true,
        ..Options::default()
    };
    assert_eq!(walk(root, &nested).0.len(), 3);
    let shallow = Options {
        max_depth: 2,
        ..Options::default()
    };
    let (found, _) = walk(root, &shallow);
    assert_eq!(found.iter().map(|c| rel(root, c)).collect::<Vec<_>>(), ["outer"]);
}

#[test]
fn a_broken_git_folder_is_not_a_repository() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "x/.git/HEAD", "ref: refs/heads/main\n");
    let (found, _) = walk(root, &Options::default());
    assert_eq!(found.len(), 0);
}

/// A drive letter given to a folder, taken back when dropped.
#[cfg(windows)]
struct Drive(String);

#[cfg(windows)]
impl Drive {
    fn subst(args: &[&str]) -> bool {
        let root = std::env::var("SystemRoot").unwrap();
        std::process::Command::new(Path::new(&root).join(r"System32\subst.exe"))
            .args(args)
            .status()
            .is_ok_and(|s| s.success())
    }

    fn plug(folder: &Path) -> Self {
        let folder = folder.display().to_string();
        let letter = (b'G'..=b'Z')
            .rev()
            .map(|c| format!("{}:", char::from(c)))
            .find(|d| std::fs::metadata(format!("{d}\\")).is_err() && Self::subst(&[d, &folder]))
            .expect("a free drive letter");
        Self(letter)
    }

    fn unplug(&self) {
        assert!(Self::subst(&[&self.0, "/D"]));
    }
}

#[cfg(windows)]
impl Drop for Drive {
    fn drop(&mut self) {
        Self::subst(&[&self.0, "/D"]);
    }
}

/// The drive goes away in the middle of a scan: the walk ends at once and
/// says so, instead of failing on each folder left.
#[cfg(windows)]
#[test]
fn a_drive_unplugged_during_a_scan_ends_it() {
    use std::sync::atomic::Ordering;
    const FOLDERS: usize = 400;

    let dir = tempfile::tempdir().unwrap();
    for i in 0..FOLDERS {
        std::fs::create_dir_all(dir.path().join(format!("d{i}/sub"))).unwrap();
    }
    let drive = Drive::plug(dir.path());
    let root = Root {
        path: format!("{}\\", drive.0),
        volume_id: "v".into(),
        concurrency: 1,
        ..Root::default()
    };
    let options = Options::default();
    let matcher = Matcher::new(&[]);
    let stats = Counters::default();
    let checks = std::sync::atomic::AtomicUsize::new(0);
    let gate = || {
        // The second check comes after the first folders.
        if checks.fetch_add(1, Ordering::Relaxed) == 1 {
            drive.unplug();
        }
        Ok(())
    };
    let walker = Walker::new(&options, &matcher, &root, &stats, &|_| {}, &gate);
    walker.walk().unwrap();
    assert!(walker.lost.load(Ordering::Relaxed));
    let totals = stats.snapshot();
    assert!(totals.visited > 0, "{totals:?}");
    assert!(totals.errors <= 2, "stops at the first folder lost: {totals:?}");
}
