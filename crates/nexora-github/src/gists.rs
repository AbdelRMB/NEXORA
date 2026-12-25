//! The gists of the account: small sets of files, secret or public.

use std::collections::BTreeMap;

use nexora_core::{AppError, ErrorCode};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::client::{Client, Priority, TTL_LIST};
use crate::pulls::{Actor, bad};
use crate::time_millis;

/// Files of a gist written here at most.
pub const MAX_GIST_FILES: usize = 20;
/// Bytes of a file at most: more is not given whole by GitHub.
pub const MAX_GIST_FILE: usize = 900 << 10;
/// Pages of gists read.
const PAGES: usize = 3;

/// A file of a gist.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct GistFile {
    /// Its name.
    #[serde(default)]
    pub filename: String,
    /// Its language, as GitHub names it.
    #[serde(default)]
    pub language: Option<String>,
    /// Its size, in bytes.
    #[serde(default)]
    pub size: u64,
    /// Only its beginning is here.
    #[serde(default)]
    pub truncated: bool,
    /// Its text; empty in a list.
    #[serde(default)]
    pub content: Option<String>,
}

/// A gist.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Gist {
    /// Its identifier.
    pub id: String,
    /// What it is.
    #[serde(default)]
    pub description: Option<String>,
    /// Listed for everyone; otherwise only who has its address sees it.
    #[serde(default)]
    pub public: bool,
    /// Its page.
    #[serde(default)]
    pub html_url: String,
    /// The address `git` clones.
    #[serde(default)]
    pub git_pull_url: String,
    /// Who wrote it.
    #[serde(default)]
    pub owner: Option<Actor>,
    #[serde(default)]
    updated_at: String,
    #[serde(default)]
    files: BTreeMap<String, GistFile>,
    /// Some files are missing: too many of them.
    #[serde(default)]
    pub truncated: bool,
}

impl Gist {
    /// Its files, by name.
    pub fn files(&self) -> impl Iterator<Item = &GistFile> {
        self.files.values()
    }

    /// What names it: its description, or its first file.
    #[must_use]
    pub fn title(&self) -> &str {
        self.description
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .or_else(|| self.files.keys().next().map(String::as_str))
            .unwrap_or(&self.id)
    }

    /// Changed at, Unix milliseconds.
    #[must_use]
    pub fn updated_millis(&self) -> i64 {
        time_millis(&self.updated_at)
    }

    /// Whether every file is here whole: the gist can be changed.
    #[must_use]
    pub fn whole(&self) -> bool {
        !self.truncated && self.files().all(|f| !f.truncated && f.content.is_some())
    }
}

/// A gist being written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GistDraft {
    /// What it is.
    pub description: String,
    /// Public; only chosen when it is created.
    pub public: bool,
    /// Its files: the former name when it was there, the name, the text.
    pub files: Vec<(Option<String>, String, String)>,
}

/// A name GitHub takes for a file of a gist.
#[must_use]
pub fn valid_gist_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= 255
        && !name.contains(['/', '\\'])
        && !name.contains(char::is_control)
}

fn id_of(id: &str) -> Result<&str, AppError> {
    let good = !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric());
    if good { Ok(id) } else { Err(bad("gist")) }
}

/// What GitHub is asked for `draft`; the files of `was` that are not in it
/// any more are deleted.
fn body(draft: &GistDraft, was: Option<&Gist>) -> Result<Value, AppError> {
    if draft.files.is_empty() || draft.files.len() > MAX_GIST_FILES {
        return Err(bad("files"));
    }
    let mut files = Map::new();
    for (i, (former, name, text)) in draft.files.iter().enumerate() {
        let twice = draft.files[..i].iter().any(|(_, n, _)| n == name);
        if !valid_gist_name(name) || twice {
            return Err(bad("name"));
        }
        if text.trim().is_empty() || text.len() > MAX_GIST_FILE {
            return Err(bad("content"));
        }
        let mut file = json!({ "content": text });
        if former.as_ref().is_some_and(|f| f != name) {
            file["filename"] = json!(name);
        }
        files.insert(former.clone().unwrap_or_else(|| name.clone()), file);
    }
    for name in was.into_iter().flat_map(|g| g.files.keys()) {
        files.entry(name.clone()).or_insert(Value::Null);
    }
    let mut out = json!({ "description": draft.description.trim(), "files": files });
    if was.is_none() {
        out["public"] = json!(draft.public);
    }
    Ok(out)
}

impl Client {
    /// The gists of the account, or those it starred, the last changed
    /// first (300 at most). Their files come without their text.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn gists(&self, starred: bool, force: bool) -> Result<Vec<Gist>, AppError> {
        let path = if starred { "/gists/starred" } else { "/gists" };
        self.get_pages(Priority::View, path, TTL_LIST, force, PAGES)
            .map(|(list, _)| list)
    }

    /// A gist with the text of its files, and whether the account starred
    /// it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn gist(&self, id: &str) -> Result<(Gist, bool), AppError> {
        let path = format!("/gists/{}", id_of(id)?);
        let (gist, _) = self.get(Priority::User, &path, std::time::Duration::ZERO, true)?;
        // 204 when it is starred, 404 otherwise.
        let star = format!("{path}/star");
        let starred = match self.get_raw(Priority::User, &star, std::time::Duration::ZERO, true) {
            Ok(_) => true,
            Err(e) if e.code() == ErrorCode::GitHubNotFound => false,
            Err(e) => return Err(e),
        };
        Ok((gist, starred))
    }

    /// A gist with the text of its files, when only that is needed.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn gist_text(&self, id: &str) -> Result<Gist, AppError> {
        let path = format!("/gists/{}", id_of(id)?);
        self.get(Priority::View, &path, TTL_LIST, false)
            .map(|(gist, _)| gist)
    }

    /// Creates a gist, or changes `was`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn save_gist(&self, was: Option<&Gist>, draft: &GistDraft) -> Result<Gist, AppError> {
        let body = body(draft, was)?;
        match was {
            Some(g) => self.write("PATCH", &format!("/gists/{}", id_of(&g.id)?), Some(&body)),
            None => self.write("POST", "/gists", Some(&body)),
        }?
        .ok_or_else(|| AppError::new(ErrorCode::GitHubUnavailable))
    }

    /// Deletes a gist.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn delete_gist(&self, id: &str) -> Result<(), AppError> {
        self.write::<Value>("DELETE", &format!("/gists/{}", id_of(id)?), None)
            .map(drop)
    }

    /// Adds or takes back a star.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn star_gist(&self, id: &str, on: bool) -> Result<(), AppError> {
        let method = if on { "PUT" } else { "DELETE" };
        self.write::<Value>(method, &format!("/gists/{}/star", id_of(id)?), None)
            .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(files: &[(Option<&str>, &str)]) -> GistDraft {
        GistDraft {
            files: files
                .iter()
                .map(|(former, name)| (former.map(String::from), (*name).to_string(), "x".into()))
                .collect(),
            ..GistDraft::default()
        }
    }

    #[test]
    fn files_are_renamed_added_and_deleted() {
        let was: Gist = serde_json::from_value(json!({"id": "a1", "files": {
            "a.rs": {"filename": "a.rs"}, "b.rs": {"filename": "b.rs"}}}))
        .unwrap();
        assert_eq!(was.title(), "a.rs");
        assert!(!was.whole());
        let sent = body(&draft(&[(Some("a.rs"), "z.rs"), (None, "new.rs")]), Some(&was)).unwrap();
        assert_eq!(
            sent["files"],
            json!({"a.rs": {"content": "x", "filename": "z.rs"}, "new.rs": {"content": "x"}, "b.rs": null})
        );
        assert_eq!(sent.get("public"), None);
        assert_eq!(body(&draft(&[(None, "a")]), None).unwrap()["public"], false);
    }

    #[test]
    fn what_github_refuses_is_not_sent() {
        for wrong in [
            &[][..],
            &[(None, "a"), (None, "a")],
            &[(None, "a/b")],
            &[(None, " ")],
        ] {
            assert!(body(&draft(wrong), None).is_err(), "{wrong:?}");
        }
        assert!(id_of("../user").is_err());
    }
}
