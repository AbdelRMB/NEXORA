//! The labels and milestones of a repository: created, changed, deleted.

use nexora_core::AppError;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::client::{Client, Priority, TTL_LIST};
use crate::notifications::rfc3339;
use crate::pulls::{Label, bad, valid_title};
use crate::repos::{repo_path, rfc3339_millis};
use crate::wire;

/// Milliseconds of a day.
const DAY: i64 = 86_400_000;
/// Longest name of a label.
const MAX_LABEL: usize = 50;
/// Longest description of a label.
const MAX_LABEL_TEXT: usize = 100;
/// Longest description of a milestone.
const MAX_TEXT: usize = 10_000;

/// A milestone with its progress.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct MilestoneInfo {
    /// Number, the key GitHub expects.
    #[serde(default)]
    pub number: u64,
    /// Title.
    #[serde(default)]
    pub title: String,
    /// What it is about.
    #[serde(default)]
    pub description: Option<String>,
    /// `open` or `closed`.
    #[serde(default)]
    pub state: String,
    /// When it is due (RFC 3339).
    #[serde(default)]
    pub due_on: Option<String>,
    /// Issues and pull requests still open.
    #[serde(default)]
    pub open_issues: u32,
    /// Those done.
    #[serde(default)]
    pub closed_issues: u32,
}

impl MilestoneInfo {
    /// The day it is due, counted from 1970-01-01.
    #[must_use]
    pub fn due_day(&self) -> Option<i64> {
        let at = self.due_on.as_deref().and_then(rfc3339_millis)?;
        Some(at.div_euclid(DAY))
    }

    /// What is done, in percent; `None` without anything in it.
    #[must_use]
    pub fn progress(&self) -> Option<u32> {
        let total = u64::from(self.open_issues) + u64::from(self.closed_issues);
        let done = (u64::from(self.closed_issues) * 100).checked_div(total)?;
        u32::try_from(done).ok()
    }
}

/// A label to create, or what an existing one becomes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LabelDraft {
    /// Name.
    pub name: String,
    /// Colour, `rrggbb` without `#`.
    pub color: String,
    /// What it is for.
    pub description: String,
}

impl LabelDraft {
    /// Checks the fields before anything is sent.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`).
    pub fn validate(&self) -> Result<(), AppError> {
        if !valid_title(&self.name) || self.name.trim().chars().count() > MAX_LABEL {
            return Err(bad("name"));
        }
        if self.color.len() != 6 || !self.color.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(bad("color"));
        }
        if self.description.chars().count() > MAX_LABEL_TEXT || self.description.chars().any(char::is_control)
        {
            return Err(bad("description"));
        }
        Ok(())
    }
}

/// A milestone to create, or what an existing one becomes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MilestoneDraft {
    /// Title.
    pub title: String,
    /// What it is about.
    pub description: String,
    /// The day it is due, counted from 1970-01-01.
    pub due: Option<i64>,
}

impl MilestoneDraft {
    /// Checks the fields before anything is sent.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`).
    pub fn validate(&self) -> Result<(), AppError> {
        if !valid_title(&self.title) {
            return Err(bad("title"));
        }
        if self.description.chars().count() > MAX_TEXT {
            return Err(bad("description"));
        }
        Ok(())
    }

    fn body(&self) -> Value {
        json!({
            "title": self.title.trim(),
            "description": self.description.trim(),
            // GitHub keeps the day only, in the Pacific time zone: noon is
            // the same day there and in UTC.
            "due_on": self.due.map(|day| rfc3339(day.saturating_mul(DAY).saturating_add(DAY / 2))),
        })
    }
}

impl Client {
    /// Creates a label.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION` (the name is taken),
    /// `GITHUB_*`.
    pub fn create_label(&self, owner: &str, name: &str, label: &LabelDraft) -> Result<(), AppError> {
        label.validate()?;
        let path = format!("{}/labels", repo_path(owner, name)?);
        let body = json!({ "name": label.name.trim(), "color": label.color, "description": label.description.trim() });
        self.write::<Label>("POST", &path, Some(&body)).map(drop)
    }

    /// Changes the label `current`; the issues that have it keep it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION`, `GITHUB_*`.
    pub fn edit_label(
        &self,
        owner: &str,
        name: &str,
        current: &str,
        label: &LabelDraft,
    ) -> Result<(), AppError> {
        label.validate()?;
        let path = label_path(owner, name, current)?;
        let body = json!({ "new_name": label.name.trim(), "color": label.color, "description": label.description.trim() });
        self.write::<Label>("PATCH", &path, Some(&body)).map(drop)
    }

    /// Deletes a label, also from the issues that have it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn delete_label(&self, owner: &str, name: &str, label: &str) -> Result<(), AppError> {
        let path = label_path(owner, name, label)?;
        self.write::<Value>("DELETE", &path, None).map(drop)
    }

    /// The milestones of a repository, open and closed (300 at most), with
    /// their progress.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn all_milestones(
        &self,
        owner: &str,
        name: &str,
        force: bool,
    ) -> Result<Vec<MilestoneInfo>, AppError> {
        let path = format!("{}/milestones?state=all", repo_path(owner, name)?);
        self.get_pages(Priority::View, &path, TTL_LIST, force, 3)
            .map(|(list, _)| list)
    }

    /// Creates a milestone (`number` `None`), or changes one.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION` (the title is taken),
    /// `GITHUB_*`.
    pub fn save_milestone(
        &self,
        owner: &str,
        name: &str,
        number: Option<u64>,
        milestone: &MilestoneDraft,
    ) -> Result<(), AppError> {
        milestone.validate()?;
        let (method, path) = match number {
            Some(number) => ("PATCH", milestone_path(owner, name, number)?),
            None => ("POST", format!("{}/milestones", repo_path(owner, name)?)),
        };
        self.write::<Value>(method, &path, Some(&milestone.body()))
            .map(drop)
    }

    /// Closes a milestone, or opens it again.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn set_milestone_open(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        open: bool,
    ) -> Result<(), AppError> {
        let path = milestone_path(owner, name, number)?;
        let state = if open { "open" } else { "closed" };
        self.write::<Value>("PATCH", &path, Some(&json!({ "state": state })))
            .map(drop)
    }

    /// Deletes a milestone; its issues stay.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn delete_milestone(&self, owner: &str, name: &str, number: u64) -> Result<(), AppError> {
        let path = milestone_path(owner, name, number)?;
        self.write::<Value>("DELETE", &path, None).map(drop)
    }
}

fn label_path(owner: &str, name: &str, label: &str) -> Result<String, AppError> {
    // `.` and `..` would change the address.
    if !valid_title(label) || label.bytes().all(|b| b == b'.') {
        return Err(bad("name"));
    }
    Ok(format!(
        "{}/labels/{}",
        repo_path(owner, name)?,
        wire::path_segment(label)
    ))
}

fn milestone_path(owner: &str, name: &str, number: u64) -> Result<String, AppError> {
    if number == 0 {
        return Err(bad("number"));
    }
    Ok(format!("{}/milestones/{number}", repo_path(owner, name)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_milestone_keeps_its_day() {
        let sent = MilestoneDraft {
            title: " v1 ".into(),
            due: Some(20_088),
            ..MilestoneDraft::default()
        }
        .body();
        assert_eq!(
            (sent["title"].as_str(), sent["due_on"].as_str()),
            (Some("v1"), Some("2024-12-31T12:00:00Z"))
        );
        let read: MilestoneInfo = serde_json::from_value(json!({"due_on": "2024-12-31T08:00:00Z"})).unwrap();
        assert_eq!(read.due_day(), Some(20_088));
    }

    #[test]
    fn a_label_needs_a_name_and_a_colour() {
        let label = |name: &str, color: &str| LabelDraft {
            name: name.into(),
            color: color.into(),
            description: String::new(),
        };
        assert!(label("bug", "d73a4a").validate().is_ok());
        for (name, color) in [
            (" ", "d73a4a"),
            ("bug", "red"),
            ("bug", "#d73a4"),
            ("a\nb", "d73a4a"),
        ] {
            assert!(label(name, color).validate().is_err(), "{name} {color}");
        }
        assert!(label_path("octo", "demo", "..").is_err());
        assert_eq!(
            label_path("octo", "demo", "help wanted/x").unwrap(),
            "/repos/octo/demo/labels/help%20wanted%2Fx"
        );
    }

    #[test]
    fn the_progress_of_a_milestone_is_what_is_closed() {
        let of = |open, closed| MilestoneInfo {
            open_issues: open,
            closed_issues: closed,
            ..MilestoneInfo::default()
        };
        assert_eq!((of(1, 3).progress(), of(0, 0).progress()), (Some(75), None));
    }
}
