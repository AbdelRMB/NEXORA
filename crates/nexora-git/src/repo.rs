//! What the status does not say: operation in progress, last fetch,
//! identity, remotes, size.

use std::collections::HashSet;
use std::path::Path;
use std::time::SystemTime;

use nexora_core::{AppError, CancelToken, ErrorCode};

use crate::exec::{Command, Git, OpKind, redact};
use crate::paths::check_relative;
use crate::status::MalformedOutput;

/// An operation in progress, left by git when it stops for the user.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Operation {
    /// Nothing in progress.
    #[default]
    None,
    /// A merge with conflicts.
    Merge,
    /// A rebase stopped on a step.
    Rebase,
    /// A cherry-pick with conflicts.
    CherryPick,
    /// A revert with conflicts.
    Revert,
    /// A bisection.
    Bisect,
}

impl Operation {
    /// The stable name (empty for none).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Merge => "merge",
            Self::Rebase => "rebase",
            Self::CherryPick => "cherry-pick",
            Self::Revert => "revert",
            Self::Bisect => "bisect",
        }
    }
}

/// Files of the git directory that reveal an operation, in the order they
/// are checked.
const OPERATION_MARKERS: &[(&str, Operation)] = &[
    ("rebase-merge", Operation::Rebase),
    ("rebase-apply", Operation::Rebase),
    ("MERGE_HEAD", Operation::Merge),
    ("CHERRY_PICK_HEAD", Operation::CherryPick),
    ("REVERT_HEAD", Operation::Revert),
    ("BISECT_LOG", Operation::Bisect),
];

/// What the status does not say about a repository.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// The operation in progress.
    pub operation: Operation,
    /// Time of the last fetch (`FETCH_HEAD`), if any.
    pub fetched_at: Option<SystemTime>,
}

/// The author of the next commits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Identity {
    /// `user.name`.
    pub name: String,
    /// `user.email`.
    pub email: String,
}

/// How the next commits are signed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Signing {
    /// They are not.
    #[default]
    Off,
    /// With this format, and a key known or found by it.
    On(SigningFormat),
    /// Asked for, without a key this format could find by itself: every
    /// commit fails.
    NoKey(SigningFormat),
}

/// What signs a commit (`gpg.format`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SigningFormat {
    /// GPG.
    #[default]
    Gpg,
    /// An SSH key.
    Ssh,
    /// An X.509 certificate.
    X509,
}

/// Reads the answer of `git config --null --get-regexp`: `key\nvalue`
/// entries, the last one of a key wins.
fn parse_signing(out: &str) -> Signing {
    let (mut on, mut format, mut key) = (false, SigningFormat::Gpg, false);
    for entry in out.split('\0').filter(|e| !e.is_empty()) {
        // A key without a value is a boolean that is true.
        let (name, value) = entry.split_once('\n').unwrap_or((entry, "true"));
        match name {
            "commit.gpgsign" => {
                on = matches!(value.to_ascii_lowercase().as_str(), "true" | "yes" | "on" | "1");
            }
            "gpg.format" => {
                format = match value {
                    "ssh" => SigningFormat::Ssh,
                    "x509" => SigningFormat::X509,
                    _ => SigningFormat::Gpg,
                };
            }
            "user.signingkey" | "gpg.ssh.defaultkeycommand" => key |= !value.is_empty(),
            _ => {}
        }
    }
    match (on, format) {
        (false, _) => Signing::Off,
        // GPG looks for the key of the e-mail address.
        (true, SigningFormat::Ssh) if !key => Signing::NoKey(format),
        (true, _) => Signing::On(format),
    }
}

/// A remote, URLs as git resolves them (`insteadOf` applied),
/// credentials removed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitRemote {
    /// `origin`.
    pub name: String,
    /// Fetch URL.
    pub fetch_url: String,
    /// Push URL, when it differs.
    pub push_url: String,
}

/// How big a repository is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    /// Tracked files.
    pub tracked_files: u64,
    /// Size of the objects (loose and packed), in bytes.
    pub git_bytes: u64,
}

/// Above these, the interface warns that the repository is large.
pub const LARGE_TRACKED_FILES: u64 = 50_000;
/// See [`LARGE_TRACKED_FILES`].
pub const LARGE_GIT_BYTES: u64 = 2 << 30;

impl Size {
    /// Whether the repository is large.
    #[must_use]
    pub fn is_large(&self) -> bool {
        self.tracked_files >= LARGE_TRACKED_FILES || self.git_bytes >= LARGE_GIT_BYTES
    }
}

/// Most characters of a name or an e-mail address.
const MAX_IDENTITY: usize = 200;

/// Reads `name<TAB>url (fetch|push)` lines.
#[must_use]
pub fn parse_remotes(out: &str) -> Vec<GitRemote> {
    let mut list: Vec<GitRemote> = Vec::new();
    for line in out.lines() {
        let Some((name, rest)) = line.trim_end_matches('\r').split_once('\t') else {
            continue;
        };
        let Some((url, kind)) = rest.rsplit_once(' ') else {
            continue;
        };
        let url = redact(url);
        let at = if let Some(i) = list.iter().position(|r| r.name == name) {
            i
        } else {
            list.push(GitRemote {
                name: name.to_string(),
                ..GitRemote::default()
            });
            list.len() - 1
        };
        match kind {
            "(fetch)" => list[at].fetch_url = url,
            "(push)" => list[at].push_url = url,
            _ => {}
        }
    }
    for r in &mut list {
        if r.push_url == r.fetch_url {
            r.push_url.clear();
        }
    }
    list
}

impl Git {
    /// Resolves paths of the git directory (`git rev-parse --git-path`),
    /// which also works in worktrees and submodules.
    fn git_paths(
        &self,
        dir: &str,
        names: &[&str],
        cancel: &CancelToken,
    ) -> Result<Vec<std::path::PathBuf>, AppError> {
        let mut c = Command::new(OpKind::Read, Some(dir), &["rev-parse"]);
        for n in names {
            c = c.arg("--git-path").arg(*n);
        }
        let out = self.run(&c, cancel)?.stdout_text();
        let lines: Vec<&str> = out.trim_end_matches(['\r', '\n']).lines().collect();
        if lines.len() != names.len() {
            return Err(AppError::internal(MalformedOutput::new(format!(
                "git-path: {} lines for {} names",
                lines.len(),
                names.len()
            ))));
        }
        Ok(lines
            .into_iter()
            .map(|l| {
                let p = Path::new(l.trim_end_matches('\r'));
                if p.is_absolute() {
                    p.to_path_buf()
                } else {
                    Path::new(dir).join(p)
                }
            })
            .collect())
    }

    /// Reads the operation in progress and the time of the last fetch.
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes.
    pub fn read_state(&self, dir: &str, cancel: &CancelToken) -> Result<State, AppError> {
        let mut names: Vec<&str> = OPERATION_MARKERS.iter().map(|(n, _)| *n).collect();
        names.push("FETCH_HEAD");
        let paths = self.git_paths(dir, &names, cancel)?;
        let operation = OPERATION_MARKERS
            .iter()
            .zip(&paths)
            .find(|(_, p)| p.exists())
            .map_or(Operation::None, |((_, op), _)| *op);
        let fetched_at = paths
            .last()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok());
        Ok(State {
            operation,
            fetched_at,
        })
    }

    /// Reads the effective `user.name` and `user.email` (all scopes).
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes.
    pub fn read_identity(&self, dir: &str, cancel: &CancelToken) -> Result<Identity, AppError> {
        let get = |key: &str| -> Result<String, AppError> {
            let c = Command::new(OpKind::Read, Some(dir), &["config", "--get"])
                .arg(key)
                .exit_ok(&[1]);
            Ok(self.run(&c, cancel)?.stdout_text().trim().to_string())
        };
        Ok(Identity {
            name: get("user.name")?,
            email: get("user.email")?,
        })
    }

    /// Reads how the next commits are signed (all scopes).
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes.
    pub fn read_signing(&self, dir: &str, cancel: &CancelToken) -> Result<Signing, AppError> {
        let keys = r"^(commit\.gpgsign|gpg\.format|user\.signingkey|gpg\.ssh\.defaultkeycommand)$";
        let c = Command::new(
            OpKind::Read,
            Some(dir),
            &["config", "--null", "--get-regexp", keys],
        )
        .exit_ok(&[1]);
        Ok(parse_signing(&self.run(&c, cancel)?.stdout_text()))
    }

    /// Writes `user.name` and `user.email` for the repository, or for the
    /// user (`global`).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`identity`, `email`), and the `GIT_*` codes.
    pub fn set_identity(
        &self,
        dir: &str,
        id: &Identity,
        global: bool,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        let (name, email) = (id.name.trim(), id.email.trim());
        for v in [name, email] {
            if v.is_empty() || v.chars().count() > MAX_IDENTITY || v.contains(['\r', '\n', '\0', '<', '>']) {
                return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "identity"));
            }
        }
        if !email.contains('@') {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "email"));
        }
        let scope = if global { "--global" } else { "--local" };
        for (key, value) in [("user.name", name), ("user.email", email)] {
            // The value follows the key: git never reads it as an option.
            let c = Command::new(OpKind::Write, Some(dir), &["config", scope, key]).arg(value);
            self.write(&c, cancel)?;
        }
        Ok(())
    }

    /// Lists the remotes (`git remote -v`), credentials removed.
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes.
    pub fn remotes(&self, dir: &str, cancel: &CancelToken) -> Result<Vec<GitRemote>, AppError> {
        let out = self.run(&Command::new(OpKind::Read, Some(dir), &["remote", "-v"]), cancel)?;
        Ok(parse_remotes(&out.stdout_text()))
    }

    /// The files of the working tree that git knows or could add (what is
    /// ignored is left out), sorted; `/`-separated.
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes.
    pub fn list_files(&self, dir: &str, cancel: &CancelToken) -> Result<Vec<String>, AppError> {
        let out = self.run(
            &Command::new(
                OpKind::Read,
                Some(dir),
                &["ls-files", "-z", "--cached", "--others", "--exclude-standard"],
            )
            .raw()
            .max_output(256 << 20),
            cancel,
        )?;
        let mut files: Vec<String> = out
            .stdout
            .split(|b| *b == 0)
            .filter(|name| !name.is_empty())
            .filter_map(|name| String::from_utf8(name.to_vec()).ok())
            .collect();
        files.sort_unstable();
        // A file in conflict is listed once per side.
        files.dedup();
        Ok(files)
    }

    /// Which of `paths` (relative to `dir`) git ignores.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID`, the `GIT_*` codes.
    pub fn ignored(
        &self,
        dir: &str,
        paths: &[String],
        cancel: &CancelToken,
    ) -> Result<HashSet<String>, AppError> {
        if paths.is_empty() {
            return Ok(HashSet::new());
        }
        paths.iter().try_for_each(|p| check_relative(p))?;
        let out = self.run(
            &Command::new(OpKind::Read, Some(dir), &["check-ignore", "--stdin", "-z"])
                .stdin(paths.join("\0"))
                // 1: none of them is ignored.
                .exit_ok(&[1])
                .raw()
                .max_output(64 << 20),
            cancel,
        )?;
        Ok(out
            .stdout
            .split(|b| *b == 0)
            .filter(|name| !name.is_empty())
            .filter_map(|name| String::from_utf8(name.to_vec()).ok())
            .collect())
    }

    /// Counts the tracked files and the size of the objects.
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes.
    #[allow(clippy::naive_bytecount, reason = "once per repository, no extra dependency")]
    pub fn read_size(&self, dir: &str, cancel: &CancelToken) -> Result<Size, AppError> {
        let files = self.run(
            &Command::new(OpKind::Read, Some(dir), &["ls-files", "-z"])
                .raw()
                .max_output(256 << 20),
            cancel,
        )?;
        let mut size = Size {
            tracked_files: files.stdout.iter().filter(|b| **b == 0).count() as u64,
            git_bytes: 0,
        };
        let objects = self.run(
            &Command::new(OpKind::Read, Some(dir), &["count-objects", "-v"]),
            cancel,
        )?;
        for line in objects.stdout_text().lines() {
            if let Some((k, v)) = line.trim().split_once(": ")
                && (k == "size" || k == "size-pack")
                && let Ok(kib) = v.parse::<u64>()
            {
                size.git_bytes += kib << 10;
            }
        }
        Ok(size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signature_is_read_from_the_configuration() {
        assert_eq!(parse_signing(""), Signing::Off);
        assert_eq!(parse_signing("user.signingkey\nABC\0"), Signing::Off);
        assert_eq!(
            parse_signing("commit.gpgsign\ntrue\0"),
            Signing::On(SigningFormat::Gpg)
        );
        let ssh = "commit.gpgsign\0gpg.format\nssh\0";
        assert_eq!(parse_signing(ssh), Signing::NoKey(SigningFormat::Ssh));
        assert_eq!(
            parse_signing(&format!("{ssh}user.signingkey\n~/.ssh/id.pub\0")),
            Signing::On(SigningFormat::Ssh)
        );
        // The repository turns it off again.
        assert_eq!(
            parse_signing("commit.gpgsign\ntrue\0commit.gpgsign\nfalse\0"),
            Signing::Off
        );
    }
}
