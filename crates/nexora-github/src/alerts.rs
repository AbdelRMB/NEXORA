//! The security of a repository: the alerts of Dependabot, of the code
//! scanning and of the secret scanning, and its advisories. A secret
//! found is never asked to GitHub nor kept: only where it was found.

use std::time::Duration;

use nexora_core::{AppError, ErrorCode};
use serde_json::{Value, json};

use crate::client::{Client, Priority};
use crate::pulls::bad;
use crate::repos::repo_path;
use crate::time_millis;

/// Largest list read.
const MAX_LIST: u64 = 8 << 20;

/// What raised an alert.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AlertKind {
    /// A dependency with a known flaw.
    Dependency,
    /// A mistake in the code.
    Code,
    /// A secret in the code.
    Secret,
}

impl AlertKind {
    /// Every kind.
    pub const ALL: [Self; 3] = [Self::Secret, Self::Dependency, Self::Code];

    /// Its stable name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dependency => "dependency",
            Self::Code => "code",
            Self::Secret => "secret",
        }
    }

    const fn path(self) -> &'static str {
        match self {
            Self::Dependency => "dependabot",
            Self::Code => "code-scanning",
            Self::Secret => "secret-scanning",
        }
    }

    /// Why an alert can be closed: a stable name, and the one of GitHub.
    #[must_use]
    pub const fn reasons(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Dependency => &[
                ("tolerable", "tolerable_risk"),
                ("notUsed", "not_used"),
                ("inaccurate", "inaccurate"),
                ("started", "fix_started"),
                ("noTime", "no_bandwidth"),
            ],
            Self::Code => &[
                ("inaccurate", "false positive"),
                ("tests", "used in tests"),
                ("wontFix", "won't fix"),
            ],
            Self::Secret => &[
                ("revoked", "revoked"),
                ("inaccurate", "false_positive"),
                ("tests", "used_in_tests"),
                ("wontFix", "wont_fix"),
            ],
        }
    }
}

/// How serious something is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Not said.
    #[default]
    Unknown,
    /// Low.
    Low,
    /// Medium.
    Medium,
    /// High.
    High,
    /// Critical.
    Critical,
}

impl Severity {
    fn parse(name: &str) -> Self {
        match name {
            "critical" => Self::Critical,
            "high" | "error" => Self::High,
            "medium" | "moderate" | "warning" => Self::Medium,
            "low" | "note" => Self::Low,
            _ => Self::Unknown,
        }
    }

    /// Its stable name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }
}

/// An open alert.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alert {
    /// What raised it.
    pub kind: AlertKind,
    /// Its number among its kind.
    pub number: u64,
    /// What it is.
    pub title: String,
    /// Where: a package, a file.
    pub place: String,
    /// More about it, Markdown.
    pub about: String,
    /// The first version without the flaw, may be empty.
    pub fixed_in: String,
    /// How serious it is.
    pub severity: Severity,
    /// Created at, Unix milliseconds.
    pub at: i64,
    /// Page on GitHub.
    pub url: String,
}

/// An advisory of the repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Advisory {
    /// Its identifier (`GHSA-…`).
    pub id: String,
    /// What it is.
    pub title: String,
    /// `draft`, `triage`, `published`, `closed` or `withdrawn`.
    pub state: String,
    /// How serious it is.
    pub severity: Severity,
    /// Page on GitHub.
    pub url: String,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn alert(kind: AlertKind, v: &Value) -> Alert {
    let (title, place, about, fixed_in, severity) = match kind {
        AlertKind::Dependency => {
            let advisory = &v["security_advisory"];
            let package = &v["dependency"]["package"];
            let mut place = text(&package["name"]);
            let manifest = text(&v["dependency"]["manifest_path"]);
            if !manifest.is_empty() {
                place = format!("{place} · {manifest}");
            }
            (
                text(&advisory["summary"]),
                place,
                text(&advisory["description"]),
                text(&v["security_vulnerability"]["first_patched_version"]["identifier"]),
                Severity::parse(advisory["severity"].as_str().unwrap_or_default()),
            )
        }
        AlertKind::Code => {
            let (rule, last) = (&v["rule"], &v["most_recent_instance"]);
            let mut place = text(&last["location"]["path"]);
            if let Some(line) = last["location"]["start_line"].as_u64() {
                place = format!("{place}:{line}");
            }
            let level = rule["security_severity_level"]
                .as_str()
                .or_else(|| rule["severity"].as_str());
            (
                text(&rule["description"]),
                place,
                text(&last["message"]["text"]),
                String::new(),
                Severity::parse(level.unwrap_or_default()),
            )
        }
        // The answer may hold the secret: nothing else is read.
        AlertKind::Secret => (
            text(&v["secret_type_display_name"]),
            String::new(),
            String::new(),
            String::new(),
            Severity::Critical,
        ),
    };
    Alert {
        kind,
        number: v["number"].as_u64().unwrap_or_default(),
        title,
        place,
        about,
        fixed_in,
        severity,
        at: v["created_at"].as_str().map_or_default(time_millis),
        url: text(&v["html_url"]),
    }
}

impl Client {
    /// The open alerts of a kind (100 at most), the most serious first.
    /// The answer is not cached: it could hold a secret.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_NOT_FOUND` or `GITHUB_FORBIDDEN` (off,
    /// or not allowed), `GITHUB_*`.
    pub fn alerts(&self, owner: &str, name: &str, kind: AlertKind) -> Result<Vec<Alert>, AppError> {
        let mut path = format!(
            "{}/{}/alerts?state=open&per_page=100",
            repo_path(owner, name)?,
            kind.path()
        );
        if kind == AlertKind::Secret {
            path.push_str("&hide_secret=true");
        }
        let (body, _) = self.download(Priority::User, &path, MAX_LIST)?;
        let list: Vec<Value> = serde_json::from_slice(&body)
            .map_err(|e| AppError::new(ErrorCode::GitHubUnavailable).with_cause(e))?;
        let mut alerts: Vec<Alert> = list.iter().map(|v| alert(kind, v)).collect();
        alerts.sort_by_key(|a| (std::cmp::Reverse(a.severity), std::cmp::Reverse(a.at)));
        Ok(alerts)
    }

    /// Closes an alert, for one of the reasons of its kind.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn close_alert(
        &self,
        owner: &str,
        name: &str,
        kind: AlertKind,
        number: u64,
        reason: &str,
    ) -> Result<(), AppError> {
        let path = format!("{}/{}/alerts/{number}", repo_path(owner, name)?, kind.path());
        let reason = kind
            .reasons()
            .iter()
            .find(|(key, _)| *key == reason)
            .map(|(_, sent)| *sent)
            .ok_or_else(|| bad("reason"))?;
        let body = if kind == AlertKind::Secret {
            json!({ "state": "resolved", "resolution": reason })
        } else {
            json!({ "state": "dismissed", "dismissed_reason": reason })
        };
        // What GitHub answers is not read: it could hold the secret.
        self.write::<serde::de::IgnoredAny>("PATCH", &path, Some(&body))
            .map(drop)
    }

    /// The security advisories of a repository (100 at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn advisories(&self, owner: &str, name: &str) -> Result<Vec<Advisory>, AppError> {
        let path = format!("{}/security-advisories", repo_path(owner, name)?);
        let (list, _): (Vec<Value>, _) = self.get_pages(Priority::User, &path, Duration::ZERO, true, 1)?;
        Ok(list
            .iter()
            .map(|v| Advisory {
                id: text(&v["ghsa_id"]),
                title: text(&v["summary"]),
                state: text(&v["state"]),
                severity: Severity::parse(v["severity"].as_str().unwrap_or_default()),
                url: text(&v["html_url"]),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_found_is_never_kept() {
        let v = json!({"number": 2, "secret_type_display_name": "API key", "secret": "hidden-value"});
        let found = alert(AlertKind::Secret, &v);
        assert_eq!(found.title, "API key");
        assert!(!format!("{found:?}").contains("hidden-value"));
    }

    #[test]
    fn an_alert_says_where_it_is() {
        let v = json!({"number": 1, "rule": {"description": "Path not checked", "severity": "warning"},
            "most_recent_instance": {"location": {"path": "src/a.rs", "start_line": 4}}});
        let found = alert(AlertKind::Code, &v);
        assert_eq!(
            (found.place.as_str(), found.severity),
            ("src/a.rs:4", Severity::Medium)
        );
        let v = json!({"dependency": {"package": {"name": "left"}, "manifest_path": "Cargo.lock"},
            "security_advisory": {"summary": "Overflow", "severity": "high"},
            "security_vulnerability": {"first_patched_version": {"identifier": "1.2"}}});
        let found = alert(AlertKind::Dependency, &v);
        assert_eq!(found.place, "left · Cargo.lock");
        assert_eq!(found.fixed_in, "1.2");
    }
}
