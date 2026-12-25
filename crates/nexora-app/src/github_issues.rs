//! The issues of a project's repository on GitHub: lists, detail, what a
//! new issue starts with (the templates of the repository) and the changes.

use std::io::Read;
use std::path::Path;

use nexora_core::AppError;
use nexora_core::pathguard::Guard;
use nexora_github::{CloseReason, Comment, Issue, IssueEdit, IssueEvent, NewIssue, Priority, PullState};

use super::{GitHubService, joined};

/// Folder of the templates, and the single template used before them.
const TEMPLATES: &str = ".github/ISSUE_TEMPLATE";
const SINGLE: [&str; 4] = [
    ".github/ISSUE_TEMPLATE.md",
    ".github/issue_template.md",
    "ISSUE_TEMPLATE.md",
    "docs/ISSUE_TEMPLATE.md",
];
/// Largest template read.
const MAX_TEMPLATE: u64 = 64 * 1024;
/// At most this many templates.
const MAX_TEMPLATES: usize = 50;

/// What the detail of an issue shows.
#[derive(Clone, Debug, Default)]
pub struct IssueDetail {
    /// The issue.
    pub issue: Issue,
    /// Its comments.
    pub comments: Vec<Comment>,
    /// What happened to it.
    pub events: Vec<IssueEvent>,
    /// Pinned, and whether it may be deleted.
    pub flags: nexora_github::IssueFlags,
    /// Its sub-issues.
    pub sub_issues: Vec<Issue>,
    /// The types an issue of its organization may have.
    pub types: Vec<nexora_github::IssueType>,
    /// The reactions, and what mentions it.
    pub echoes: nexora_github::Echoes,
}

/// A template of the repository (`.github/ISSUE_TEMPLATE/*.md`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IssueTemplate {
    /// Its name, empty for the single template of a repository.
    pub name: String,
    /// Title it starts with.
    pub title: String,
    /// Labels it sets.
    pub labels: Vec<String>,
    /// People it assigns.
    pub assignees: Vec<String>,
    /// Description it starts with.
    pub body: String,
}

/// What the form of a new issue starts with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IssueDraft {
    /// `owner/name` of the repository on GitHub.
    pub repository: String,
    /// Its templates, by name.
    pub templates: Vec<IssueTemplate>,
}

fn unquoted(value: &str) -> String {
    let v = value.trim();
    ['"', '\'']
        .iter()
        .find_map(|q| v.strip_prefix(*q)?.strip_suffix(*q))
        .unwrap_or(v)
        .to_string()
}

/// The values of a front matter field: `a, b`, `[a, b]`.
fn values(text: &str) -> Vec<String> {
    let text = unquoted(text);
    let inner = text
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .unwrap_or(&text);
    inner
        .split(',')
        .map(|v| unquoted(v).trim().to_string())
        .filter(|v| !v.is_empty())
        .collect()
}

/// Reads a template: a front matter between `---` lines (only the simple
/// fields GitHub documents), then the description. `file` names it when it
/// has no name.
fn parse_template(text: &str, file: &str) -> IssueTemplate {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let mut out = IssueTemplate {
        name: file.to_string(),
        ..IssueTemplate::default()
    };
    let Some((front, body)) = text
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---"))
        .map(|(front, rest)| (front, rest.split_once('\n').map_or("", |(_, body)| body)))
    else {
        out.body = text;
        return out;
    };
    out.body = body.trim_start_matches('\n').to_string();
    let mut key = "";
    for line in front.lines() {
        // `- item` lines belong to the field above.
        let (field, value) = if let Some(item) = line.trim_start().strip_prefix("- ") {
            (key, item)
        } else if let Some((k, v)) = line.split_once(':') {
            key = k.trim();
            (key, v)
        } else {
            continue;
        };
        match field {
            "name" if !unquoted(value).trim().is_empty() => out.name = unquoted(value),
            "title" => out.title = unquoted(value),
            "labels" => out.labels.extend(values(value)),
            "assignees" => out.assignees.extend(values(value)),
            _ => {}
        }
    }
    out
}

/// The templates of the repository at `dir`. Links leaving the repository
/// are refused. Issue forms (`.yml`) are not read: only GitHub knows how to
/// turn their answers into an issue.
fn templates(dir: &Path) -> Vec<IssueTemplate> {
    let Ok(guard) = Guard::new(&[dir.display().to_string()]) else {
        return Vec::new();
    };
    let read = |rel: &str| -> Option<String> {
        let file = std::fs::File::open(guard.join(dir, rel).ok()?).ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() || meta.len() > MAX_TEMPLATE {
            return None;
        }
        let mut text = String::new();
        file.take(MAX_TEMPLATE).read_to_string(&mut text).ok()?;
        Some(text)
    };
    // In the order of the file names, as on GitHub.
    let mut names: Vec<String> = guard
        .join(dir, TEMPLATES)
        .ok()
        .and_then(|folder| std::fs::read_dir(folder).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            Some(name.strip_suffix(".md")?.to_string())
        })
        .collect();
    names.sort();
    let mut out: Vec<IssueTemplate> = names
        .iter()
        .filter_map(|stem| {
            let text = read(&format!("{TEMPLATES}/{stem}.md"))?;
            Some(parse_template(&text, stem))
        })
        .take(MAX_TEMPLATES)
        .collect();
    if out.is_empty() {
        out.extend(
            SINGLE
                .iter()
                .find_map(|rel| read(rel))
                .map(|text| parse_template(&text, "")),
        );
    }
    out
}

impl GitHubService {
    /// The issues of a project's repository on GitHub, most recently
    /// updated first.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` (not a GitHub repository), `GITHUB_*`.
    pub fn issues(&self, project_id: &str, state: PullState, force: bool) -> Result<Vec<Issue>, AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .issues(Priority::View, &item.owner, &item.name, state, force)
    }

    /// Everything shown of an issue. Comments and events that cannot be
    /// read are left empty rather than failing the whole.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*` (for the issue).
    pub fn issue(&self, project_id: &str, number: u64, force: bool) -> Result<IssueDetail, AppError> {
        let item = self.project(project_id)?;
        let (owner, name, c, p) = (&item.owner, &item.name, &self.inner.client, Priority::View);
        std::thread::scope(|s| {
            let comments = s.spawn(|| {
                c.issue_comments(p, owner, name, number, force)
                    .unwrap_or_default()
            });
            let events = s.spawn(|| c.issue_events(p, owner, name, number, force).unwrap_or_default());
            let flags = s.spawn(|| c.issue_flags(owner, name, number).unwrap_or_default());
            let subs = s.spawn(|| c.sub_issues(owner, name, number, force).unwrap_or_default());
            let types = s.spawn(|| c.issue_types(owner).unwrap_or_default());
            let echoes = s.spawn(|| c.echoes(owner, name, number).unwrap_or_default());
            Ok(IssueDetail {
                issue: c.issue(p, owner, name, number, force)?,
                comments: joined(comments),
                events: joined(events),
                flags: joined(flags),
                sub_issues: joined(subs),
                types: joined(types),
                echoes: joined(echoes),
            })
        })
    }

    /// What a new issue of a project starts with. Sends nothing.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` (not a GitHub repository).
    pub fn issue_draft(&self, project_id: &str) -> Result<IssueDraft, AppError> {
        let item = self.project(project_id)?;
        Ok(IssueDraft {
            repository: format!("{}/{}", item.owner, item.name),
            templates: templates(Path::new(&item.path)),
        })
    }

    /// Opens an issue.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn create_issue(&self, project_id: &str, new: &NewIssue) -> Result<Issue, AppError> {
        let item = self.project(project_id)?;
        self.inner.client.create_issue(&item.owner, &item.name, new)
    }

    /// Changes the title or the description of an issue.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn edit_issue(&self, project_id: &str, number: u64, edit: &IssueEdit) -> Result<Issue, AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .edit_issue(&item.owner, &item.name, number, edit)
    }

    /// Closes an issue for `reason`, or reopens it (`None`).
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn close_issue(
        &self,
        project_id: &str,
        number: u64,
        reason: Option<CloseReason>,
    ) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .close_issue(&item.owner, &item.name, number, reason)
            .map(drop)
    }

    /// Locks the conversation of an issue, or unlocks it (`None`).
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn lock_issue(
        &self,
        project_id: &str,
        number: u64,
        lock: Option<Option<nexora_github::LockReason>>,
    ) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .lock_issue(&item.owner, &item.name, number, lock)
    }

    /// Pins an issue, or unpins it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn pin_issue(&self, node: &str, pinned: bool) -> Result<(), AppError> {
        self.inner.client.pin_issue(node, pinned)
    }

    /// Moves an issue to `target` (`owner/name`); gives its new number.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, `GITHUB_*`.
    pub fn transfer_issue(&self, node: &str, target: &str) -> Result<u64, AppError> {
        let (owner, name) = target.trim().split_once('/').ok_or_else(|| {
            AppError::new(nexora_core::ErrorCode::InvalidArgument).param("field", "repository")
        })?;
        self.inner.client.transfer_issue(node, owner.trim(), name.trim())
    }

    /// Deletes an issue for good.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn delete_issue(&self, node: &str) -> Result<(), AppError> {
        self.inner.client.delete_issue(node)
    }

    /// Makes the issue `child` of the same repository a sub-issue of
    /// `number`.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn add_sub_issue(&self, project_id: &str, number: u64, child: u64) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        let c = &self.inner.client;
        let id = c.issue(Priority::User, &item.owner, &item.name, child, true)?.id;
        c.add_sub_issue(&item.owner, &item.name, number, id)
    }

    /// Takes the sub-issue whose REST identifier is `child` away.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn remove_sub_issue(&self, project_id: &str, number: u64, child: u64) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .remove_sub_issue(&item.owner, &item.name, number, child)
    }

    /// Gives an issue a type, or none.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn set_issue_type(&self, project_id: &str, number: u64, kind: Option<&str>) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .set_issue_type(&item.owner, &item.name, number, kind)
            .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_template_gives_its_fields_and_its_description() {
        let t = parse_template(
            "\u{feff}---\r\nname: Bug report\r\nabout: Something is wrong\r\ntitle: \"[BUG] \"\r\nlabels: bug, 'needs triage'\r\nassignees:\r\n  - octo\r\n---\r\n\r\n## Steps\r\n",
            "bug",
        );
        assert_eq!((t.name.as_str(), t.title.as_str()), ("Bug report", "[BUG] "));
        assert_eq!(t.labels, ["bug", "needs triage"]);
        assert_eq!(t.assignees, ["octo"]);
        assert_eq!(t.body, "## Steps\n");
        assert_eq!(
            parse_template("---\nlabels: [\"a\", b]\n---\n", "x").labels,
            ["a", "b"]
        );
        // Without a front matter, everything is the description.
        let plain = parse_template("Hello\n---\n", "plain");
        assert_eq!(
            (plain.name.as_str(), plain.body.as_str()),
            ("plain", "Hello\n---\n")
        );
    }

    #[test]
    fn templates_are_read_from_the_repository() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(templates(dir.path()), [] as [IssueTemplate; 0]);
        std::fs::write(dir.path().join("ISSUE_TEMPLATE.md"), "Old").unwrap();
        assert_eq!(templates(dir.path())[0].body, "Old");
        let folder = dir.path().join(".github/ISSUE_TEMPLATE");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("b.md"), "---\nname: Bug\n---\nB").unwrap();
        std::fs::write(folder.join("c.md"), "A").unwrap();
        std::fs::write(folder.join("form.yml"), "name: Form").unwrap();
        let names: Vec<String> = templates(dir.path()).into_iter().map(|t| t.name).collect();
        assert_eq!(names, ["Bug", "c"]);
    }
}
