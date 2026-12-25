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
pub(crate) const LOG_FORMAT: &str = "--format=%H\u{1f}%P\u{1f}%an\u{1f}%ae\u{1f}%at\u{1f}%D\u{1f}%s";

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

/// Most branches read together.
pub const MAX_LOG_REFERENCES: usize = 50;
/// Most commits of a page of history.
pub const MAX_LOG_PAGE: usize = 500;

/// Most characters of a history search.
const MAX_SEARCH: usize = 200;

/// A page of history.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct LogOptions {
    /// A branch or a commit; empty: `HEAD`.
    pub reference: String,
    /// Several branches together, instead of `reference`.
    pub references: Vec<String>,
    /// Every branch, remote branch and tag; not the stashes.
    pub all: bool,
    /// Only the commits that changed this file (renames followed).
    pub path: String,
    /// Keeps the commits whose message or author contains it (case
    /// ignored); a commit hash finds that commit.
    pub search: String,
    /// Only the first parent of each merge: the commits of a branch, not
    /// those it received.
    pub first_parent: bool,
    /// Never a commit before its children, as the graph needs.
    pub graph: bool,
    /// Commits skipped (pages).
    pub skip: usize,
    /// Commits returned (at most [`MAX_LOG_PAGE`]; 0: the maximum).
    pub max: usize,
}

/// Whether `s` looks like an abbreviated or full commit hash.
#[must_use]
pub fn is_hash(s: &str) -> bool {
    (4..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Git {
    /// Reads the commit of `HEAD`, if there is one.
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes of the executor, `INTERNAL` for an output that
    /// cannot be read.
    pub fn last_commit(&self, dir: &str, cancel: &CancelToken) -> Result<Option<Commit>, AppError> {
        let page = self.log(
            dir,
            &LogOptions {
                max: 1,
                ..LogOptions::default()
            },
            cancel,
        )?;
        Ok(page.into_iter().next())
    }

    /// Reads a page of history; an empty repository has none. A search
    /// returns a single page (`skip` is ignored): the commits whose message
    /// or author contains the text, most recent first, then the commit
    /// named by a hash in front.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `PATH_INVALID`, `INVALID_ARGUMENT` (`search`), and
    /// the `GIT_*` codes.
    pub fn log(&self, dir: &str, o: &LogOptions, cancel: &CancelToken) -> Result<Vec<Commit>, AppError> {
        let max = if o.max == 0 {
            MAX_LOG_PAGE
        } else {
            o.max.min(MAX_LOG_PAGE)
        };
        let mut tail: Vec<String> = Vec::new();
        if !o.path.is_empty() {
            crate::paths::check_relative(&o.path)?;
            tail.push("--follow".into());
        }
        if o.all {
            // The commits git makes for a stash belong to no branch.
            tail.push("--exclude=refs/stash".into());
            tail.push("--all".into());
        } else if !o.references.is_empty() {
            if o.references.len() > MAX_LOG_REFERENCES {
                return Err(crate::ops::invalid("references"));
            }
            for reference in &o.references {
                crate::refs::validate_ref(reference)?;
                tail.push(reference.clone());
            }
        } else if !o.reference.is_empty() {
            crate::refs::validate_ref(&o.reference)?;
            tail.push(o.reference.clone());
        }
        if o.graph {
            tail.push("--date-order".into());
        }
        if o.first_parent {
            tail.push("--first-parent".into());
        }
        let base = |extra: &[String]| {
            let mut c = Command::new(OpKind::Read, Some(dir), &["log", "-z", LOG_FORMAT])
                .arg(format!("--max-count={max}"))
                .max_output(32 << 20);
            for a in extra.iter().chain(&tail) {
                c = c.arg(a.as_str());
            }
            if o.path.is_empty() {
                // A branch may have the name of a file.
                c = c.arg("--");
            } else {
                c = c.paths(&[&o.path]);
            }
            c
        };
        let search = o.search.trim();
        if search.is_empty() {
            return self.log_page(&base(&[format!("--skip={}", o.skip)]), cancel);
        }
        if search.chars().count() > MAX_SEARCH || search.contains(['\0', '\r', '\n']) {
            return Err(crate::ops::invalid("search"));
        }
        // git joins --grep and --author with AND: two queries. Each value
        // is one argument, never read as an option.
        let mut found: Vec<Commit> = Vec::new();
        for filter in [format!("--grep={search}"), format!("--author={search}")] {
            let extra = [
                "--regexp-ignore-case".to_string(),
                "--fixed-strings".to_string(),
                filter,
            ];
            for c in self.log_page(&base(&extra), cancel)? {
                if !found.iter().any(|f| f.hash == c.hash) {
                    found.push(c);
                }
            }
        }
        found.sort_by_key(|c| std::cmp::Reverse(c.author_time));
        found.truncate(max);
        if is_hash(search)
            && let Ok(c) = self.show(dir, search, cancel)
        {
            found.retain(|f| f.hash != c.hash);
            found.insert(0, c);
        }
        Ok(found)
    }

    fn log_page(&self, c: &Command, cancel: &CancelToken) -> Result<Vec<Commit>, AppError> {
        match self.run(c, cancel) {
            Ok(out) => parse_log(&out.stdout_text()).map_err(AppError::internal),
            Err(e) if is_unborn(&e) => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    /// Reads one commit (hash, abbreviated hash or branch).
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `NOT_FOUND`, and the `GIT_*` codes.
    pub fn show(&self, dir: &str, rev: &str, cancel: &CancelToken) -> Result<Commit, AppError> {
        if !is_hash(rev) {
            crate::refs::validate_ref(rev)?;
        }
        let c = Command::new(OpKind::Read, Some(dir), &["log", "-z", "-1", LOG_FORMAT])
            .arg(rev)
            .arg("--");
        parse_log(&self.run(&c, cancel)?.stdout_text())
            .map_err(AppError::internal)?
            .into_iter()
            .next()
            .ok_or_else(|| AppError::new(nexora_core::ErrorCode::NotFound))
    }
}
