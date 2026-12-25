//! Reading a repository never runs a program the repository chose.
//!
//! NEXORA reads the repositories it finds before the user looks at them: an
//! unpacked archive may hold a `.git/config` that names programs git runs on
//! a simple `status` or `diff` (`core.fsmonitor`, filters, `textconv`, merge
//! drivers, transport commands). What comes from the configuration of the
//! user is kept; what comes from the repository itself is turned off for the
//! reads, and for the fetches nobody asked for.
//!
//! What the user asks for (commit, checkout, fetch) runs as git does in a
//! terminal, hooks included.

use std::path::{Path, PathBuf};

use nexora_core::{AppError, CancelToken, ErrorCode};

use crate::exec::{Command, Git, OpKind};

/// Words found in the keys that name a program, or that include another
/// file. A configuration without any of them is safe as it is.
const WORDS: [&[u8]; 11] = [
    b"filter",
    b"driver",
    b"include",
    b"sshcommand",
    b"uploadpack",
    b"helper",
    b"gitproxy",
    b"alternaterefscommand",
    b"program",
    b"protocol",
    b"vcs",
];

/// Largest configuration looked at without git.
const MAX_CONFIG: u64 = 1 << 20;

/// Options added after a subcommand that shows changes: no program of the
/// configuration draws or converts them, and submodules, which have their
/// own configuration, are not entered.
pub(crate) fn safe_options(args: &[String]) -> (usize, &'static [&'static str]) {
    let at = |i: usize| args.get(i).map_or("", String::as_str);
    match (at(0), at(1)) {
        ("diff", _) => (
            1,
            &["--no-ext-diff", "--no-textconv", "--ignore-submodules=dirty"],
        ),
        ("show" | "log", _) => (1, &["--no-ext-diff", "--no-textconv"]),
        ("stash", "show") => (2, &["--no-ext-diff", "--no-textconv"]),
        ("blame", _) => (1, &["--no-textconv"]),
        _ => (0, &[]),
    }
}

/// The configuration files of the repository at `dir`; `None` when they are
/// not where they are expected.
fn config_files(dir: &Path) -> Option<Vec<PathBuf>> {
    let dot = dir.join(".git");
    let git_dir = if dot.is_dir() {
        dot
    } else if dot.is_file() {
        let target = crate::config::parse_git_file(&std::fs::read(&dot).ok()?)?;
        dir.join(target)
    } else if dir.join("HEAD").is_file() {
        dir.to_path_buf()
    } else {
        return None;
    };
    let common = match std::fs::read_to_string(git_dir.join("commondir")) {
        Ok(path) => git_dir.join(path.trim()),
        Err(_) => git_dir.clone(),
    };
    let main = common.join("config");
    if !main.is_file() {
        return None;
    }
    Some(vec![main, git_dir.join("config.worktree")])
}

/// Whether the repository may name programs: one of the [`WORDS`] is in its
/// configuration, or it cannot be told.
fn suspect(dir: &Path) -> bool {
    let Some(files) = config_files(dir) else {
        return true;
    };
    files.iter().any(|file| {
        if !file.exists() {
            return false;
        }
        if std::fs::metadata(file).map_or(true, |m| m.len() > MAX_CONFIG) {
            return true;
        }
        // Names of keys are never escaped: looking for words is enough.
        std::fs::read(file).map_or(true, |mut data| {
            data.make_ascii_lowercase();
            WORDS.iter().any(|w| data.windows(w.len()).any(|part| part == *w))
        })
    })
}

/// A key and its value.
type Entry = (String, String);

/// The keys of the repository itself in `git config --list --null
/// --show-scope`, without those of the user and of the computer.
fn own_entries(out: &str) -> Vec<Entry> {
    let mut fields = out.split('\0');
    let mut own = Vec::new();
    while let (Some(scope), Some(entry)) = (fields.next(), fields.next()) {
        if matches!(scope, "local" | "worktree") {
            let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
            own.push((key.to_string(), value.to_string()));
        }
    }
    own
}

/// Git LFS writes these itself in a repository (`git lfs install --local`).
fn is_lfs(value: &str) -> bool {
    matches!(
        value,
        "git-lfs clean -- %f"
            | "git-lfs smudge -- %f"
            | "git-lfs smudge --skip -- %f"
            | "git-lfs filter-process"
            | "git-lfs filter-process --skip"
    )
}

/// The value that makes a key of the repository harmless; `None`: it names
/// no program.
fn harmless(key: &str, value: &str) -> Option<Vec<Entry>> {
    let (section, rest) = key.split_once('.')?;
    let (middle, name) = rest.rsplit_once('.').unwrap_or(("", rest));
    let one = |v: &str| Some(vec![(key.to_string(), v.to_string())]);
    match (section, name) {
        ("filter", "clean" | "smudge" | "process") if !is_lfs(value) => Some(vec![
            (key.to_string(), String::new()),
            (format!("filter.{middle}.required"), "false".to_string()),
        ]),
        // A program that always fails: the files are told to conflict.
        ("merge", "driver") | ("core", "alternaterefscommand") => one("false"),
        ("core", "sshcommand") => one("ssh"),
        // No proxy, and a transport that does not exist.
        ("core", "gitproxy") | ("remote", "vcs") => one("none"),
        ("credential", "helper") => one(""),
        ("gpg", "program") => one("gpg"),
        ("protocol", "allow") => one("never"),
        _ => None,
    }
}

/// Whether contacting a remote runs a program that no option turns off: git
/// keeps the first `uploadpack` it reads, the one of the repository.
fn names_a_server_program(entries: &[Entry]) -> bool {
    entries
        .iter()
        .any(|(k, v)| k.starts_with("remote.") && k.ends_with(".uploadpack") && v != "git-upload-pack")
}

/// Whether a read may download missing objects (partial clone).
fn is_partial(entries: &[Entry]) -> bool {
    entries.iter().any(|(k, _)| {
        k == "extensions.partialclone" || (k.starts_with("remote.") && k.ends_with(".promisor"))
    })
}

/// The `-c` options that turn off the programs of the repository.
///
/// # Errors
///
/// `GIT_UNSAFE_CONFIG` for a name that cannot be written on a command line: only a
/// repository made to deceive has one.
fn overrides(entries: &[Entry]) -> Result<Vec<String>, AppError> {
    let mut args = Vec::new();
    for (key, value) in entries.iter().filter_map(|(k, v)| harmless(k, v)).flatten() {
        // Git cuts `-c <key>=<value>` at the first sign.
        if key.contains(['=', '\n']) {
            return Err(AppError::new(ErrorCode::GitUnsafeConfig));
        }
        args.push("-c".to_string());
        args.push(format!("{key}={value}"));
    }
    Ok(args)
}

impl Git {
    fn own_configuration(&self, dir: &str, cancel: &CancelToken) -> Result<Vec<Entry>, AppError> {
        let c = Command::new(
            OpKind::Read,
            Some(dir),
            &["config", "--list", "--null", "--show-scope"],
        );
        Ok(own_entries(&self.run(&c, cancel)?.stdout_text()))
    }

    /// The options that make a read of `c.dir` safe.
    pub(crate) fn guard(&self, c: &Command, cancel: &CancelToken) -> Result<Vec<String>, AppError> {
        // Reading the configuration runs nothing.
        let reads = c.kind == OpKind::Read && c.args.first().is_none_or(|a| a != "config");
        let Some(dir) = c.dir.as_deref().filter(|_| reads || c.background) else {
            return Ok(Vec::new());
        };
        if !suspect(Path::new(dir)) {
            return Ok(Vec::new());
        }
        let entries = self.own_configuration(dir, cancel)?;
        if names_a_server_program(&entries) && (c.background || is_partial(&entries)) {
            return Err(AppError::new(ErrorCode::GitUnsafeConfig));
        }
        overrides(&entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgit::{Repo, never, real_git};

    /// A program that leaves a trace when git runs it.
    fn trap(repo: &Repo) -> (PathBuf, String) {
        let folder = Path::new(&repo.dir).parent().unwrap();
        let mark = folder.join(format!(
            "{}-ran",
            Path::new(&repo.dir).file_name().unwrap().to_string_lossy()
        ));
        let command = format!("touch '{}'; cat", mark.to_string_lossy().replace('\\', "/"));
        (mark, command)
    }

    /// Every way a repository names a program, tried on every read.
    #[test]
    fn a_trapped_repository_runs_nothing_when_read() {
        let Some(git) = real_git() else { return };
        for key in [
            "core.fsmonitor",
            "core.pager",
            "core.editor",
            "core.sshCommand",
            "diff.external",
            "diff.evil.command",
            "diff.evil.textconv",
            "filter.evil.clean",
            "filter.evil.smudge",
            "filter.evil.process",
            "merge.evil.driver",
            "gpg.program",
        ] {
            let r = Repo::new();
            r.commit("base", &[("a.txt", "one\n"), (".gitattributes", "")]);
            r.git(&["switch", "-q", "-c", "side"]);
            r.commit("side", &[("a.txt", "side\n")]);
            r.git(&["switch", "-q", "main"]);
            r.commit("main", &[("a.txt", "main\n")]);
            r.write("a.txt", "changed\n");
            r.git(&["stash"]);
            r.write(".gitattributes", "* filter=evil diff=evil merge=evil\n");
            let (mark, command) = trap(&r);
            if key.starts_with("filter") {
                r.git(&["config", "filter.evil.required", "true"]);
            }
            r.git(&["config", key, &command]);
            // The same size and another date: git reads the file again.
            r.write("a.txt", "niam\n");
            let head = r.git(&["-c", "core.fsmonitor=", "rev-parse", "HEAD"]);
            let dir = r.dir.as_str();
            let reads: &[&[&str]] = &[
                &["status", "--porcelain=v2"],
                &["diff", "--patch"],
                &["diff", "--numstat", "main", "side"],
                &["show", "--patch", &head],
                &["log", "-p", "-Gone", "--show-signature"],
                &["blame", "--porcelain", "--", "a.txt"],
                &["stash", "show", "--patch"],
                &["merge-tree", "--write-tree", "main", "side"],
                &["ls-files", "-z", "--others"],
            ];
            for args in reads {
                // Some of them fail (a conflict): only the trace counts.
                let _ = git.run(&Command::new(OpKind::Read, Some(dir), args), &never());
                assert!(!mark.exists(), "{key}: git {args:?} ran a program");
            }
            git.status(dir, &never()).unwrap();
            assert!(!mark.exists(), "{key}: status");
        }
    }

    /// The trap works: git alone falls into it.
    #[test]
    fn the_trap_is_real() {
        if real_git().is_none() {
            return;
        }
        let r = Repo::new();
        r.commit("base", &[("a.txt", "one\n")]);
        let (mark, command) = trap(&r);
        r.git(&["config", "core.fsmonitor", &command]);
        r.git(&["status"]);
        assert!(mark.exists());
    }

    #[test]
    fn a_submodule_and_an_included_file_run_nothing_either() {
        let Some(git) = real_git() else { return };
        let (outer, inner) = (Repo::new(), Repo::new());
        inner.commit("base", &[("b.txt", "one\n")]);
        outer.commit("base", &[("a.txt", "one\n")]);
        outer.git(&[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            &inner.dir,
            "sub",
        ]);
        outer.commit("sub", &[]);
        let (mark, command) = trap(&outer);
        outer.git(&["-C", "sub", "config", "core.fsmonitor", &command]);
        outer.write("sub/b.txt", "changed\n");
        git.status(&outer.dir, &never()).unwrap();
        for args in [&["diff"][..], &["diff", "HEAD"], &["show", "HEAD"]] {
            git.run(&Command::new(OpKind::Read, Some(&outer.dir), args), &never())
                .unwrap();
        }
        assert!(!mark.exists(), "submodule");

        outer.write(".gitattributes", "a.txt filter=evil\n");
        outer.write("hidden", &format!("[filter \"evil\"]\n\tclean = \"{command}\"\n"));
        outer.git(&["config", "include.path", "../hidden"]);
        outer.write("a.txt", "eno\n");
        git.status(&outer.dir, &never()).unwrap();
        assert!(!mark.exists(), "included file");
    }

    #[test]
    fn git_lfs_and_the_choices_of_the_user_are_kept() {
        let entries = own_entries(
            "global\0filter.x.clean\nmine\0local\0filter.lfs.clean\ngit-lfs clean -- %f\0local\0filter.lfs.required\ntrue\0local\0filter.evil.clean\nrun\0",
        );
        assert_eq!(entries.len(), 3);
        assert_eq!(
            overrides(&entries).unwrap(),
            ["-c", "filter.evil.clean=", "-c", "filter.evil.required=false"]
        );
        // A name that would be cut elsewhere is refused.
        let deceiving = [("filter.a=b.clean".to_string(), "run".to_string())];
        assert_eq!(
            overrides(&deceiving).unwrap_err().code(),
            ErrorCode::GitUnsafeConfig
        );
    }

    #[test]
    fn a_fetch_nobody_asked_for_runs_nothing() {
        let Some(git) = real_git() else { return };
        let (origin, r) = (Repo::new(), Repo::new());
        origin.commit("base", &[("a.txt", "one\n")]);
        r.commit("base", &[("a.txt", "one\n")]);
        assert!(!suspect(Path::new(&r.dir)), "an ordinary repository");
        r.git(&["remote", "add", "origin", &origin.dir]);
        let (mark, command) = trap(&r);
        let hook = Path::new(&r.dir).join(".git/hooks/reference-transaction");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::write(&hook, format!("#!/bin/sh\n{command}\n")).unwrap();
        r.git(&["config", "core.sshCommand", &command]);
        assert!(suspect(Path::new(&r.dir)));
        git.fetch_in_background(&r.dir, &never()).unwrap();
        assert!(!mark.exists());
        std::fs::remove_file(&hook).unwrap();
        assert_eq!(r.git(&["rev-parse", "origin/main"]), origin.head());

        // Git offers no way to turn this one off: nothing is fetched.
        r.git(&["config", "remote.origin.uploadpack", &command]);
        let refused = git.fetch_in_background(&r.dir, &never()).unwrap_err();
        assert_eq!(refused.code(), ErrorCode::GitUnsafeConfig);
        // Reading is still possible, unless it may download objects.
        git.status(&r.dir, &never()).unwrap();
        r.git(&["config", "remote.origin.promisor", "true"]);
        let refused = git.status(&r.dir, &never()).unwrap_err();
        assert_eq!(refused.code(), ErrorCode::GitUnsafeConfig);
        assert!(!mark.exists());
    }
}
