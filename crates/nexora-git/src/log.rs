//! Commits of the history.

use nexora_core::{AppError, CancelToken};

use crate::exec::{Command, Git, OpKind};
use crate::status::MalformedOutput;

/// A commit of the history.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Commit {
    /// Full hash.
    pub hash: String,
    /// Hashes of the parents.
    pub parents: Vec<String>,
    /// Author name.
    pub author_name: String,
    /// Author e-mail address.
    pub author_email: String,
    /// Author date, in seconds since the Unix epoch.
    pub author_time: i64,
    /// First line of the message.
    pub subject: String,
    /// Branches and tags pointing at the commit (`HEAD -> main`,
    /// `origin/main`, `tag: v1.0`).
    pub refs: Vec<String>,
}

/// Field separator of [`LOG_FORMAT`].
const FIELD_SEP: char = '\u{1f}';
/// Hash, parents, author name, e-mail and date, refs, subject.
const LOG_FORMAT: &str = "--format=%H\u{1f}%P\u{1f}%an\u{1f}%ae\u{1f}%at\u{1f}%D\u{1f}%s";

/// Reads records of [`LOG_FORMAT`] separated by NUL.
///
/// # Errors
///
/// [`MalformedOutput`] for a record without every field or with a bad date.
pub fn parse_log(out: &str) -> Result<Vec<Commit>, MalformedOutput> {
    let mut commits = Vec::new();
    for rec in out.split('\0') {
        let rec = rec.trim_start_matches('\n');
        if rec.is_empty() {
            continue;
        }
        let f: Vec<&str> = rec.splitn(7, FIELD_SEP).collect();
        let [hash, parents, name, email, time, refs, subject] = f[..] else {
            return Err(MalformedOutput::new(format!(
                "log record with {} fields",
                f.len()
            )));
        };
        let author_time = time
            .parse()
            .map_err(|_| MalformedOutput::new(format!("log date {time:?}")))?;
        commits.push(Commit {
            hash: hash.to_string(),
            parents: parents.split_whitespace().map(str::to_string).collect(),
            author_name: name.to_string(),
            author_email: email.to_string(),
            author_time,
            subject: subject.trim_end_matches('\n').to_string(),
            refs: if refs.is_empty() {
                Vec::new()
            } else {
                refs.split(", ").map(str::to_string).collect()
            },
        });
    }
    Ok(commits)
}

/// Whether `err` says that the repository has no commit yet.
pub(crate) fn is_unborn(err: &AppError) -> bool {
    let out = err
        .params()
        .get("output")
        .map_or_else(String::new, |o| o.to_lowercase());
    out.contains("does not have any commits yet")
        || out.contains("bad default revision 'head'")
        || out.contains("ambiguous argument 'head'")
}

impl Git {
    /// Reads the commit of `HEAD`, if there is one.
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes of the executor, `INTERNAL` for an output that
    /// cannot be read.
    pub fn last_commit(&self, dir: &str, cancel: &CancelToken) -> Result<Option<Commit>, AppError> {
        let c = Command::new(
            OpKind::Read,
            Some(dir),
            &["log", "-z", LOG_FORMAT, "--max-count=1"],
        );
        match self.run(&c, cancel) {
            Ok(output) => Ok(parse_log(&output.stdout_text())
                .map_err(AppError::internal)?
                .into_iter()
                .next()),
            Err(e) if is_unborn(&e) => Ok(None),
            Err(e) => Err(e),
        }
    }
}
