//! Checks the branch of a GitHub pull request out, like GitHub Desktop:
//! from the remote of its repository, added for a fork, into a local
//! branch that tracks it so new commits can be pushed back.

use nexora_core::{AppError, CancelToken};

use crate::Progress;
use crate::exec::{Command, Git, OpKind};
use crate::ops::invalid;
use crate::refs::validate_ref;
use crate::remote_url;
use crate::repo::GitRemote;

/// A pull request to check out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullCheckout {
    /// Its number.
    pub number: u64,
    /// The branch to merge.
    pub branch: String,
    /// The repository it merges into: `owner/name`.
    pub base: String,
    /// The repository of the branch: `owner/name`, a fork or the base.
    pub head: String,
}

impl PullCheckout {
    fn is_fork(&self) -> bool {
        !self.head.eq_ignore_ascii_case(&self.base)
    }

    /// The local branch: the branch itself, or `pr/<number>` for a fork,
    /// whose branch is often named like a local one (`main`).
    #[must_use]
    pub fn local_branch(&self) -> String {
        if self.is_fork() {
            format!("pr/{}", self.number)
        } else {
            self.branch.clone()
        }
    }
}

/// Checks `owner/name` of a GitHub repository.
fn split_repository(full_name: &str) -> Result<(&str, &str), AppError> {
    let ok = |s: &str| {
        !s.is_empty()
            && s.len() <= 100
            && !s.starts_with(['-', '.'])
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    match full_name.split_once('/') {
        Some((owner, name)) if ok(owner) && ok(name) => Ok((owner, name)),
        _ => Err(invalid("repository")),
    }
}

/// The remote whose URL is `owner/name` on GitHub.
fn remote_of<'a>(remotes: &'a [GitRemote], full_name: &str) -> Option<&'a GitRemote> {
    let wanted = format!("{}/{full_name}", nexora_core::github_host::current().name()).to_lowercase();
    remotes.iter().find(|r| {
        remote_url::parse(&r.fetch_url)
            .ok()
            .filter(remote_url::Remote::is_github)
            .is_some_and(|u| u.key() == wanted)
    })
}

/// The remote to fetch the branch from, and the remote to add first when
/// the fork has none: `(name, url)`.
fn source(remotes: &[GitRemote], pull: &PullCheckout) -> Result<(String, Option<String>), AppError> {
    if let Some(r) = remote_of(remotes, &pull.head) {
        return Ok((r.name.clone(), None));
    }
    if !pull.is_fork() {
        // The base under another URL form (a mirror, a local path): origin.
        let r = remotes
            .iter()
            .find(|r| r.name == "origin")
            .or_else(|| remotes.first())
            .ok_or_else(|| invalid("remote"))?;
        return Ok((r.name.clone(), None));
    }
    let (owner, name) = split_repository(&pull.head)?;
    let taken = |n: &str| remotes.iter().any(|r| r.name == n);
    let remote = [owner.to_string(), format!("{owner}-fork")]
        .into_iter()
        .chain((2..10).map(|i| format!("{owner}-fork-{i}")))
        .find(|n| !taken(n))
        .ok_or_else(|| invalid("remote"))?;
    Ok((
        remote,
        Some(nexora_core::github_host::current().page(&format!("{owner}/{name}.git"))),
    ))
}

impl Git {
    /// Fetches the branch of a pull request and checks it out in a local
    /// branch that tracks it; an existing local branch is checked out as
    /// it is. Returns the local branch.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`repository`, `remote`), `GIT_REF_INVALID`, and
    /// the `GIT_*` codes (`GIT_DIRTY` when local changes are in the way).
    pub fn checkout_pull(
        &self,
        dir: &str,
        pull: &PullCheckout,
        progress: Option<&Progress>,
        cancel: &CancelToken,
    ) -> Result<String, AppError> {
        validate_ref(&pull.branch)?;
        split_repository(&pull.base)?;
        split_repository(&pull.head)?;
        let (remote, add) = source(&self.remotes(dir, cancel)?, pull)?;
        if let Some(url) = add {
            self.add_remote(dir, &remote, &url, cancel)?;
        }
        self.fetch(dir, &remote, progress, cancel)?;
        let local = pull.local_branch();
        self.switch_tracking(dir, &local, &format!("{remote}/{}", pull.branch), cancel)?;
        Ok(local)
    }

    /// Checks `local` out, created first to track `remote_branch` when it
    /// does not exist.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, and the `GIT_*` codes.
    pub(crate) fn switch_tracking(
        &self,
        dir: &str,
        local: &str,
        remote_branch: &str,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        validate_ref(local)?;
        validate_ref(remote_branch)?;
        if self.branch_exists(dir, local, cancel)? {
            return self.switch(dir, local, cancel);
        }
        let c = Command::new(OpKind::Write, Some(dir), &["switch", "--create"])
            .arg(local)
            .arg("--track")
            .arg(format!("refs/remotes/{remote_branch}"));
        self.write(&c, cancel).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remote(name: &str, url: &str) -> GitRemote {
        GitRemote {
            name: name.into(),
            fetch_url: url.into(),
            push_url: String::new(),
        }
    }

    fn pull(head: &str) -> PullCheckout {
        PullCheckout {
            number: 7,
            branch: "main".into(),
            base: "acme/app".into(),
            head: head.into(),
        }
    }

    #[test]
    fn the_remote_of_the_branch_is_chosen_or_added() {
        let remotes = [
            remote("origin", "https://github.com/acme/app.git"),
            remote("bob", "git@github.com:Bob/App.git"),
        ];
        assert_eq!(
            source(&remotes, &pull("acme/app")).unwrap(),
            ("origin".into(), None)
        );
        assert_eq!(source(&remotes, &pull("bob/app")).unwrap(), ("bob".into(), None));
        assert_eq!(
            source(&remotes, &pull("eve/app")).unwrap(),
            ("eve".into(), Some("https://github.com/eve/app.git".into()))
        );
        // A remote already named like the owner is not reused for another URL.
        let taken = [
            remote("origin", "x"),
            remote("eve", "https://github.com/eve/other.git"),
        ];
        assert_eq!(source(&taken, &pull("eve/app")).unwrap().0, "eve-fork");
        // The base under an unknown URL form: origin.
        assert_eq!(
            source(&[remote("origin", "C:/mirror")], &pull("acme/app"))
                .unwrap()
                .0,
            "origin"
        );
        assert!(source(&[], &pull("acme/app")).is_err());
        for bad in ["-x/app", "eve", "eve/a b", "eve/..", "a/b/c"] {
            assert!(source(&remotes, &pull(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_fork_gets_its_own_local_branch() {
        assert_eq!(pull("acme/app").local_branch(), "main");
        assert_eq!(pull("ACME/App").local_branch(), "main");
        assert_eq!(pull("eve/app").local_branch(), "pr/7");
    }
}
