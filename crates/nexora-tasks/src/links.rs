//! What a task is linked to: notes, commits, issues and pull requests.

use nexora_core::{AppError, ErrorCode, Id};
use nexora_db::DbResultExt;
use nexora_db::queries::task_links::{self as q, TaskLinkRow};

use crate::repository::{MAX_TITLE, Repository, clean_title, read};

/// What a link leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LinkKind {
    /// A note, by its identifier.
    Note,
    /// A commit, by its whole hash.
    Commit,
    /// An issue, by its page on GitHub.
    Issue,
    /// A pull request, by its page on GitHub.
    Pull,
}

impl LinkKind {
    /// Every kind.
    pub const ALL: [Self; 4] = [Self::Note, Self::Commit, Self::Issue, Self::Pull];

    /// The code kept in the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Commit => "commit",
            Self::Issue => "issue",
            Self::Pull => "pull",
        }
    }

    /// The kind of a code.
    #[must_use]
    pub fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == code)
    }
}

/// A link of a task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// What it leads to.
    pub kind: LinkKind,
    /// The identifier of the note, the hash of the commit, the page of the
    /// issue.
    pub reference: String,
    /// The title of the note, the subject of the commit, the title of the
    /// issue.
    pub title: String,
    /// The project of the commit or of the issue.
    pub project_id: Option<String>,
}

/// The number of an issue or of a pull request, from its page on GitHub.
#[must_use]
pub fn number_of(page: &str) -> Option<u64> {
    let mut parts = nexora_core::github_host::current().path_of(page)?.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    let number = match parts.next()? {
        "issues" | "pull" => parts.next()?,
        _ => return None,
    };
    (!owner.is_empty() && !name.is_empty() && parts.next().is_none())
        .then(|| number.parse().ok().filter(|n| *n > 0))
        .flatten()
}

pub(crate) fn row_of(link: &Link) -> Result<TaskLinkRow, AppError> {
    let reference = match link.kind {
        LinkKind::Note => Id::parse(&link.reference)?.to_string(),
        LinkKind::Commit
            if matches!(link.reference.len(), 40 | 64)
                && link.reference.bytes().all(|b| b.is_ascii_hexdigit()) =>
        {
            link.reference.to_ascii_lowercase()
        }
        LinkKind::Issue | LinkKind::Pull if number_of(&link.reference).is_some() => link.reference.clone(),
        _ => return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "reference")),
    };
    let title: String = link.title.chars().take(MAX_TITLE).collect();
    Ok(TaskLinkRow {
        kind: link.kind.as_str().to_string(),
        reference,
        project_id: link
            .project_id
            .as_ref()
            .map(|p| Id::parse(p))
            .transpose()?
            .map(|p| p.to_string()),
        title: clean_title(&title)?,
    })
}

impl Repository {
    /// What a task is linked to.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn links(&self, task: &str) -> Result<Vec<Link>, AppError> {
        Ok(self
            .db
            .read(|c| q::list_task_links(c, task).db())?
            .into_iter()
            .filter_map(|r| {
                Some(Link {
                    kind: LinkKind::parse(&r.kind)?,
                    reference: r.reference,
                    title: r.title,
                    project_id: r.project_id,
                })
            })
            .collect())
    }

    /// Links a task.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (field), `NOT_FOUND`, database errors.
    pub fn link(&self, task: &str, link: &Link) -> Result<(), AppError> {
        let (row, now) = (row_of(link)?, self.now());
        self.db.write(|tx| {
            read(tx, task)?;
            q::put_task_link(tx, task, &row, now).db()
        })
    }

    /// Removes a link of a task.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn unlink(&self, task: &str, kind: LinkKind, reference: &str) -> Result<(), AppError> {
        self.db.write(|tx| {
            q::delete_task_link(tx, task, kind.as_str(), reference)
                .db()
                .map(drop)
        })
    }

    /// Identifier and title of the tasks linked to something, those to do
    /// first.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn linked_to(&self, kind: LinkKind, reference: &str) -> Result<Vec<(String, String)>, AppError> {
        self.db
            .read(|c| q::list_linked_tasks(c, kind.as_str(), reference).db())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_page_of_an_issue_has_a_number() {
        assert_eq!(number_of("https://github.com/octo/app/issues/12"), Some(12));
        assert_eq!(number_of("https://github.com/octo/app/pull/3"), Some(3));
        for page in [
            "https://github.com/octo/app",
            "https://github.com/octo/app/issues/0",
            "https://github.com/octo/app/issues/12/x",
            "https://github.com//app/issues/12",
            "https://example.com/octo/app/issues/12",
            "http://github.com/octo/app/issues/12",
        ] {
            assert_eq!(number_of(page), None, "{page}");
        }
    }
}
