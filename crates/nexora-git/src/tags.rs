//! The tags of a repository: the local list, and the names the remote has.

use nexora_core::{AppError, CancelToken};

use crate::exec::{Command, Git, OpKind};
use crate::refs::validate_ref;

const SEP: char = '\u{1f}';
const TAG_FORMAT: &str = "--format=%(refname:strip=2)\u{1f}%(objecttype)\u{1f}%(objectname)\u{1f}\
%(*objectname)\u{1f}%(creatordate:unix)\u{1f}%(subject)";

/// A local tag.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagRef {
    /// Name, without `refs/tags/`.
    pub name: String,
    /// The commit it points to.
    pub commit: String,
    /// When it was made (annotated) or when its commit was (light), Unix
    /// seconds.
    pub date: i64,
    /// First line of the tag message (annotated) or of the commit.
    pub subject: String,
    /// Annotated (it has its own message and author).
    pub annotated: bool,
}

/// Reads the output of `for-each-ref` with [`TAG_FORMAT`]; tags that do
/// not point to a commit are left out.
#[must_use]
pub fn parse_tags(out: &str) -> Vec<TagRef> {
    out.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.splitn(6, SEP).collect();
            let [name, kind, object, peeled, date, subject] = f.as_slice() else {
                return None;
            };
            let annotated = *kind == "tag";
            let commit = if annotated { peeled } else { object };
            (!name.is_empty() && !commit.is_empty() && (*kind == "commit" || annotated)).then(|| TagRef {
                name: (*name).to_string(),
                commit: (*commit).to_string(),
                date: date.parse().unwrap_or(0),
                subject: (*subject).to_string(),
                annotated,
            })
        })
        .collect()
}

/// Reads the output of `ls-remote --tags --refs`: the tag names.
#[must_use]
pub fn parse_remote_tags(out: &str) -> Vec<String> {
    out.lines()
        .filter_map(|line| line.split_once('\t'))
        .filter_map(|(_, r)| r.trim().strip_prefix("refs/tags/"))
        .filter(|n| !n.is_empty())
        .map(String::from)
        .collect()
}

impl Git {
    /// Sends every local tag to `remote`.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, and the `GIT_*` codes.
    pub fn push_tags(
        &self,
        dir: &str,
        remote: &str,
        progress: Option<&crate::exec::Progress>,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        validate_ref(remote)?;
        let c = Command::new(OpKind::Network, Some(dir), &["push", "--progress"])
            .progress(progress)
            .arg(remote)
            .arg("--tags");
        self.write(&c, cancel).map(drop)
    }

    /// The local tags, most recent first.
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes.
    pub fn tags(&self, dir: &str, cancel: &CancelToken) -> Result<Vec<TagRef>, AppError> {
        let c = Command::new(
            OpKind::Read,
            Some(dir),
            &["for-each-ref", "--sort=-creatordate", TAG_FORMAT, "refs/tags"],
        )
        .max_output(16 << 20);
        Ok(parse_tags(&self.run(&c, cancel)?.stdout_text()))
    }

    /// The names of the tags `remote` has (it is asked over the network).
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, and the `GIT_*` codes.
    pub fn remote_tags(
        &self,
        dir: &str,
        remote: &str,
        cancel: &CancelToken,
    ) -> Result<Vec<String>, AppError> {
        validate_ref(remote)?;
        let c = Command::new(OpKind::Network, Some(dir), &["ls-remote", "--tags", "--refs"])
            .arg(remote)
            .max_output(16 << 20);
        Ok(parse_remote_tags(&self.run(&c, cancel)?.stdout_text()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_and_annotated_tags_are_read() {
        let out = "v2\u{1f}tag\u{1f}aaaa\u{1f}cccc\u{1f}1700000100\u{1f}Version 2\n\
                   v1\u{1f}commit\u{1f}bbbb\u{1f}\u{1f}1700000000\u{1f}feat: one\n\
                   blob\u{1f}blob\u{1f}dddd\u{1f}\u{1f}0\u{1f}\n";
        let tags = parse_tags(out);
        assert_eq!(tags.len(), 2);
        assert_eq!((tags[0].commit.as_str(), tags[0].annotated), ("cccc", true));
        assert_eq!((tags[1].commit.as_str(), tags[1].date), ("bbbb", 1_700_000_000));
        assert_eq!(tags[1].subject, "feat: one");
    }

    #[test]
    fn the_tags_of_the_remote_are_named() {
        let out = "aaaa\trefs/tags/v1\nbbbb\trefs/tags/release/2\n";
        assert_eq!(
            parse_remote_tags(out),
            vec!["v1".to_string(), "release/2".to_string()]
        );
    }
}
