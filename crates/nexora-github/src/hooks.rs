//! What a repository tells or opens to other services: its webhooks, its
//! deploy keys and its site (GitHub Pages).

use nexora_core::{AppError, ErrorCode};
use serde_json::{Value, json};

use crate::client::{Client, Priority};
use crate::pulls::{bad, valid_branch, valid_title};
use crate::repos::repo_path;
use crate::time_millis;

/// Longest address of a webhook, secret of one, and key.
const MAX_URL: usize = 2_000;
const MAX_SECRET: usize = 255;
const MAX_KEY: usize = 8_000;

/// The events offered for a webhook, as GitHub names them.
pub const HOOK_EVENTS: [&str; 10] = [
    "push",
    "pull_request",
    "issues",
    "issue_comment",
    "pull_request_review",
    "release",
    "create",
    "delete",
    "workflow_run",
    "deployment_status",
];
/// Every event.
pub const EVERY_EVENT: &str = "*";

/// A webhook. Its secret is never read back: GitHub hides it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Webhook {
    /// Its number.
    pub id: i64,
    /// Where the events are sent.
    pub url: String,
    /// Sends the events.
    pub active: bool,
    /// The events, `*` for all of them.
    pub events: Vec<String>,
    /// It signs what it sends.
    pub signed: bool,
    /// Status of the last answer; none before the first event.
    pub last: Option<u16>,
}

/// What is chosen for a webhook.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct WebhookDraft {
    /// Where the events are sent.
    pub url: String,
    /// Sends the events.
    pub active: bool,
    /// The events, `*` for all of them.
    pub events: Vec<String>,
    /// A new secret; empty keeps the one there is.
    pub secret: String,
}

impl std::fmt::Debug for WebhookDraft {
    // Never the secret.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebhookDraft")
            .field("active", &self.active)
            .field("events", &self.events)
            .finish_non_exhaustive()
    }
}

impl WebhookDraft {
    /// Checks the fields before anything is sent.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`).
    pub fn validate(&self) -> Result<(), AppError> {
        let rest = ["https://", "http://"]
            .iter()
            .find_map(|s| self.url.strip_prefix(s))
            .unwrap_or_default();
        if rest.is_empty()
            || self.url.len() > MAX_URL
            || self.url.contains(|c: char| c.is_whitespace() || c.is_control())
        {
            return Err(bad("url"));
        }
        let known = |e: &String| {
            !e.is_empty() && e.len() <= 50 && e.chars().all(|c| c.is_ascii_lowercase() || c == '_')
        };
        if self.events.is_empty() || !(self.events == [EVERY_EVENT] || self.events.iter().all(known)) {
            return Err(bad("events"));
        }
        if self.secret.len() > MAX_SECRET || self.secret.contains(char::is_control) {
            return Err(bad("secret"));
        }
        Ok(())
    }

    fn config(&self) -> Value {
        let mut config = json!({ "url": self.url, "content_type": "json" });
        if !self.secret.is_empty() {
            config["secret"] = json!(self.secret);
        }
        config
    }
}

/// An SSH key that opens one repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeployKey {
    /// Its number.
    pub id: i64,
    /// Name.
    pub title: String,
    /// It cannot push.
    pub read_only: bool,
    /// Created at, Unix milliseconds.
    pub at: i64,
}

/// Where the site of a repository comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PagesSource {
    /// A workflow builds it.
    Workflow,
    /// A branch, and `/` or `/docs` in it.
    Branch(String, String),
}

impl Default for PagesSource {
    fn default() -> Self {
        Self::Branch(String::new(), "/".into())
    }
}

/// The site of a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pages {
    /// Its address.
    pub url: String,
    /// Its own domain, may be empty.
    pub domain: String,
    /// HTTPS only.
    pub https: bool,
    /// Where it comes from.
    pub source: PagesSource,
    /// `built`, `building`, `errored`, or empty before the first build.
    pub status: String,
    /// Why the last build failed.
    pub error: String,
}

/// What is chosen for the site.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PagesDraft {
    /// Where it comes from.
    pub source: PagesSource,
    /// Its own domain, may be empty.
    pub domain: String,
    /// HTTPS only.
    pub https: bool,
}

impl PagesDraft {
    /// Checks the fields before anything is sent.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`).
    pub fn validate(&self) -> Result<(), AppError> {
        if let PagesSource::Branch(branch, folder) = &self.source
            && (!valid_branch(branch) || !matches!(folder.as_str(), "/" | "/docs"))
        {
            return Err(bad("source"));
        }
        let label = |l: &str| {
            !l.is_empty()
                && l.len() <= 63
                && l.chars().all(|c| c.is_alphanumeric() || c == '-')
                && !l.starts_with('-')
                && !l.ends_with('-')
        };
        let domain = &self.domain;
        if !domain.is_empty()
            && (domain.len() > 253 || !domain.contains('.') || !domain.split('.').all(label))
        {
            return Err(bad("domain"));
        }
        Ok(())
    }

    fn source(&self) -> Value {
        match &self.source {
            PagesSource::Workflow => json!({ "build_type": "workflow" }),
            PagesSource::Branch(branch, folder) => json!({
                "build_type": "legacy",
                "source": { "branch": branch, "path": folder },
            }),
        }
    }
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

impl Client {
    fn list_now(&self, path: &str) -> Result<Vec<Value>, AppError> {
        self.get_pages(Priority::User, path, std::time::Duration::ZERO, true, 1)
            .map(|(list, _)| list)
    }

    /// The webhooks of a repository (100 at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn webhooks(&self, owner: &str, name: &str) -> Result<Vec<Webhook>, AppError> {
        let list = self.list_now(&format!("{}/hooks", repo_path(owner, name)?))?;
        Ok(list
            .iter()
            .map(|v| Webhook {
                id: v["id"].as_i64().unwrap_or_default(),
                url: text(&v["config"]["url"]),
                active: v["active"] == true,
                events: v["events"].as_array().into_iter().flatten().map(text).collect(),
                signed: v["config"]["secret"].is_string(),
                last: v["last_response"]["code"]
                    .as_u64()
                    .and_then(|c| u16::try_from(c).ok()),
            })
            .collect())
    }

    /// Creates a webhook, or changes the one numbered `id`. The secret goes
    /// to GitHub and nowhere else.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_VALIDATION`,
    /// `GITHUB_*`.
    pub fn save_webhook(
        &self,
        owner: &str,
        name: &str,
        id: Option<i64>,
        draft: &WebhookDraft,
    ) -> Result<(), AppError> {
        draft.validate()?;
        let path = format!("{}/hooks", repo_path(owner, name)?);
        let Some(id) = id else {
            let body = json!({
                "name": "web", "active": draft.active, "events": draft.events, "config": draft.config(),
            });
            return self.write::<Value>("POST", &path, Some(&body)).map(drop);
        };
        // The configuration apart: sent with the rest, it would lose the
        // secret it does not name.
        self.write::<Value>("PATCH", &format!("{path}/{id}/config"), Some(&draft.config()))?;
        let body = json!({ "active": draft.active, "events": draft.events });
        self.write::<Value>("PATCH", &format!("{path}/{id}"), Some(&body))
            .map(drop)
    }

    /// Asks GitHub to send a test event to a webhook.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn ping_webhook(&self, owner: &str, name: &str, id: i64) -> Result<(), AppError> {
        let path = format!("{}/hooks/{id}/pings", repo_path(owner, name)?);
        self.write::<Value>("POST", &path, None).map(drop)
    }

    /// Deletes a webhook.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn delete_webhook(&self, owner: &str, name: &str, id: i64) -> Result<(), AppError> {
        let path = format!("{}/hooks/{id}", repo_path(owner, name)?);
        self.write::<Value>("DELETE", &path, None).map(drop)
    }

    /// The deploy keys of a repository (100 at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn deploy_keys(&self, owner: &str, name: &str) -> Result<Vec<DeployKey>, AppError> {
        let list = self.list_now(&format!("{}/keys", repo_path(owner, name)?))?;
        Ok(list
            .iter()
            .map(|v| DeployKey {
                id: v["id"].as_i64().unwrap_or_default(),
                title: text(&v["title"]),
                read_only: v["read_only"] == true,
                at: v["created_at"].as_str().map_or_default(time_millis),
            })
            .collect())
    }

    /// Adds a deploy key: a public key only.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_VALIDATION`,
    /// `GITHUB_*`.
    pub fn add_deploy_key(
        &self,
        owner: &str,
        name: &str,
        title: &str,
        key: &str,
        read_only: bool,
    ) -> Result<(), AppError> {
        if !valid_title(title) {
            return Err(bad("title"));
        }
        if !valid_public_key(key) {
            return Err(bad("key"));
        }
        let path = format!("{}/keys", repo_path(owner, name)?);
        let body = json!({ "title": title.trim(), "key": key.trim(), "read_only": read_only });
        self.write::<Value>("POST", &path, Some(&body)).map(drop)
    }

    /// Deletes a deploy key.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn delete_deploy_key(&self, owner: &str, name: &str, id: i64) -> Result<(), AppError> {
        let path = format!("{}/keys/{id}", repo_path(owner, name)?);
        self.write::<Value>("DELETE", &path, None).map(drop)
    }

    /// The site of a repository; none when it has no site.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn pages(&self, owner: &str, name: &str) -> Result<Option<Pages>, AppError> {
        let path = format!("{}/pages", repo_path(owner, name)?);
        let read = |path: &str| {
            self.get::<Value>(Priority::User, path, std::time::Duration::ZERO, true)
                .map(|(v, _)| v)
        };
        let v = match read(&path) {
            Ok(v) => v,
            Err(e) if e.code() == ErrorCode::GitHubNotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let source = if v["build_type"] == "workflow" {
            PagesSource::Workflow
        } else {
            PagesSource::Branch(text(&v["source"]["branch"]), text(&v["source"]["path"]))
        };
        let status = text(&v["status"]);
        // Why, when it failed.
        let error = if status == "errored" {
            read(&format!("{path}/builds/latest")).map_or_default(|b| text(&b["error"]["message"]))
        } else {
            String::new()
        };
        Ok(Some(Pages {
            url: text(&v["html_url"]),
            domain: text(&v["cname"]),
            https: v["https_enforced"] == true,
            source,
            status,
            error,
        }))
    }

    /// Publishes the site of a repository, or changes it (`was`).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_VALIDATION`,
    /// `GITHUB_*`.
    pub fn save_pages(
        &self,
        owner: &str,
        name: &str,
        was: Option<&Pages>,
        draft: &PagesDraft,
    ) -> Result<(), AppError> {
        draft.validate()?;
        let path = format!("{}/pages", repo_path(owner, name)?);
        let none = Pages::default();
        if was.is_none() {
            self.write::<Value>("POST", &path, Some(&draft.source()))?;
        }
        let before = was.unwrap_or(&none);
        let mut body = json!({});
        if was.is_some() && before.source != draft.source {
            body = draft.source();
        }
        if before.domain != draft.domain {
            // Null takes the domain back.
            body["cname"] = if draft.domain.is_empty() {
                Value::Null
            } else {
                json!(draft.domain)
            };
        }
        if was.is_some() && before.https != draft.https {
            body["https_enforced"] = json!(draft.https);
        }
        if body.as_object().is_some_and(|b| !b.is_empty()) {
            self.write::<Value>("PUT", &path, Some(&body))?;
        }
        Ok(())
    }

    /// Takes the site of a repository down.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn delete_pages(&self, owner: &str, name: &str) -> Result<(), AppError> {
        self.write::<Value>("DELETE", &format!("{}/pages", repo_path(owner, name)?), None)
            .map(drop)
    }
}

/// A public SSH key on one line: a private one must never be sent.
#[must_use]
pub fn valid_public_key(key: &str) -> bool {
    let key = key.trim();
    let mut parts = key.split(' ');
    let kind = parts.next().unwrap_or_default();
    let body = parts.next().unwrap_or_default();
    key.len() <= MAX_KEY
        && !key.contains(char::is_control)
        && ["ssh-", "ecdsa-", "sk-"].iter().any(|p| kind.starts_with(p))
        && body.len() >= 40
        && body
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '='))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_private_key_is_refused() {
        let body = "A".repeat(68);
        assert!(valid_public_key(&format!("ssh-ed25519 {body} me@pc\n")));
        assert!(!valid_public_key(&format!("ssh-ed25519\n{body}")));
        assert!(!valid_public_key(&format!("OPENSSH PRIVATE KEY {body}")));
        assert!(!valid_public_key("ssh-ed25519 AAAA"));
    }

    #[test]
    fn a_webhook_is_checked_and_its_secret_never_shown() {
        let good = WebhookDraft {
            url: "https://ci.test/hook".into(),
            active: true,
            events: vec!["push".into()],
            secret: "hidden-value".into(),
        };
        assert!(good.validate().is_ok());
        assert!(!format!("{good:?}").contains("hidden-value"));
        let refused = |change: fn(&mut WebhookDraft)| {
            let mut d = good.clone();
            change(&mut d);
            assert!(d.validate().is_err());
        };
        refused(|d| d.url = "ftp://ci.test".into());
        refused(|d| d.url = "https://".into());
        refused(|d| d.events.clear());
        refused(|d| d.events.push(EVERY_EVENT.into()));
        refused(|d| d.secret = "a\nb".into());
    }

    #[test]
    fn a_site_is_checked() {
        let of = |domain: &str, folder: &str| PagesDraft {
            source: PagesSource::Branch("main".into(), folder.into()),
            domain: domain.into(),
            https: true,
        };
        assert!(of("", "/docs").validate().is_ok());
        assert!(of("docs.example.com", "/").validate().is_ok());
        assert!(of("example", "/").validate().is_err());
        assert!(of("https://example.com", "/").validate().is_err());
        assert!(of("", "/src").validate().is_err());
    }
}
