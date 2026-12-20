//! The assistant: an Ollama server of the owner, whose address is fixed at
//! compile time (`NEXORA_AI_URL`), writes a commit message from the staged
//! patch. Without an address the build has no assistant.
//!
//! HTTPS only (plain HTTP to `localhost` for tests), no redirect, a bounded
//! patch and a bounded answer. The caller leaves out the files that may
//! hold secrets before giving the patch.

use std::time::Duration;

use nexora_core::{AppError, ErrorCode};
use serde::{Deserialize, Serialize};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Model asked when the build names none (`NEXORA_AI_MODEL`).
pub const DEFAULT_MODEL: &str = "qwen2.5-coder:3b";
/// Bytes of patch sent at most; the rest is cut, with a note. A model on a
/// CPU reads about 50 tokens a second: 6 KiB keeps the answer under a
/// minute, below the 100 s a proxy such as Cloudflare waits.
pub const MAX_PATCH: usize = 6 * 1024;
/// Characters kept from the title written by the model.
pub const MAX_TITLE: usize = 100;
/// Bytes of answer read at most.
const MAX_ANSWER: u64 = 256 * 1024;
/// Longest wait: a model on a modest server takes its time.
const TIMEOUT: Duration = Duration::from_secs(90);

/// Address of the assistant of this build (`NEXORA_AI_URL` at compile
/// time); `None`: this build has no assistant.
#[must_use]
pub fn server_url() -> Option<&'static str> {
    match option_env!("NEXORA_AI_URL") {
        Some(url) if !url.trim().is_empty() => Some(url),
        _ => None,
    }
}

/// The model of this build (`NEXORA_AI_MODEL` at compile time, else
/// [`DEFAULT_MODEL`]).
#[must_use]
pub fn model() -> &'static str {
    match option_env!("NEXORA_AI_MODEL") {
        Some(model) if !model.trim().is_empty() => model,
        _ => DEFAULT_MODEL,
    }
}

/// Whether `url` may be an assistant server: `https://host…`, or
/// `http://localhost`, `http://127.0.0.1`, `http://[::1]` (tests).
#[must_use]
pub fn valid_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("https://") {
        return rest.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) && !rest.contains('@');
    }
    let Some(rest) = lower.strip_prefix("http://") else {
        return false;
    };
    ["localhost", "127.0.0.1", "[::1]"].iter().any(|host| {
        rest.strip_prefix(host)
            .is_some_and(|after| after.is_empty() || after.starts_with(':') || after.starts_with('/'))
    })
}

fn unavailable(cause: impl std::fmt::Display) -> AppError {
    AppError::new(ErrorCode::AiUnavailable).with_cause(cause.to_string())
}

/// A commit message: its title and its description (possibly empty).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommitMessage {
    /// First line.
    pub title: String,
    /// Lines after the blank line.
    pub body: String,
}

/// The patch as sent: at most [`MAX_PATCH`] bytes, cut on a line, with a
/// note when something was left out.
#[must_use]
pub fn trim_patch(patch: &str) -> String {
    if patch.len() <= MAX_PATCH {
        return patch.to_string();
    }
    let mut end = MAX_PATCH;
    while !patch.is_char_boundary(end) {
        end -= 1;
    }
    let cut = patch[..end].rfind('\n').map_or(end, |i| i + 1);
    format!("{}[... the rest of the diff is left out ...]\n", &patch[..cut])
}

/// The instructions given to the model for `patch`, the message written
/// in `language` (an English language name, such as `French`).
#[must_use]
pub fn prompt(patch: &str, language: &str) -> String {
    format!(
        "You write Git commit messages.\n\
         Read the staged diff below and write one commit message for it.\n\
         Rules:\n\
         - Follow Conventional Commits: `type(scope): description`, type among \
         feat, fix, docs, style, refactor, perf, test, build, ci, chore, revert; \
         the scope is optional and short.\n\
         - The first line has at most 72 characters, uses the imperative mood, \
         starts in lowercase after the colon and has no final period.\n\
         - If the change needs it, add a blank line and a short description \
         of what changed and why, wrapped at 72 characters.\n\
         - Write the description in {language}; keep the type in English.\n\
         - Answer with the commit message only: no introduction, no quotes, \
         no Markdown code block.\n\n\
         Diff:\n{}",
        trim_patch(patch)
    )
}

/// Removes the reasoning some models write first (`<think>…</think>`).
fn without_reasoning(answer: &str) -> &str {
    match answer.rfind("</think>") {
        Some(end) => &answer[end + "</think>".len()..],
        None => answer,
    }
}

/// The commit message in the answer of the model, cleaned of what models
/// add around it (reasoning, a Markdown code block, quotes, a label);
/// `None` when nothing usable is left.
#[must_use]
pub fn parse_message(answer: &str) -> Option<CommitMessage> {
    let text = without_reasoning(answer);
    let mut lines: Vec<&str> = text
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim_start().starts_with("```"))
        .collect();
    while lines.first().is_some_and(|l| l.trim().is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    let (first, rest) = lines.split_first()?;
    let mut title = first.trim();
    for label in ["commit message:", "message:", "title:"] {
        if title.len() >= label.len() && title[..label.len()].eq_ignore_ascii_case(label) {
            title = title[label.len()..].trim();
        }
    }
    let title: String = title
        .trim_matches(|c| matches!(c, '"' | '\'' | '`' | '*'))
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_TITLE)
        .collect();
    if title.is_empty() {
        return None;
    }
    let body = rest
        .iter()
        .skip_while(|l| l.trim().is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("\n")
        .trim_matches(|c| matches!(c, '"' | '`'))
        .trim_end()
        .to_string();
    Some(CommitMessage { title, body })
}

#[derive(Serialize)]
struct Request<'a> {
    model: &'a str,
    prompt: &'a str,
    stream: bool,
    options: Options,
}

#[derive(Serialize)]
struct Options {
    temperature: f32,
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    response: String,
}

/// An Ollama server.
pub struct Assistant {
    endpoint: String,
    model: String,
    agent: ureq::Agent,
}

impl std::fmt::Debug for Assistant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Assistant")
            .field("endpoint", &self.endpoint)
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

impl Assistant {
    /// The server at `url`, asking `model`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` for an address that is not HTTPS or an empty
    /// model.
    pub fn new(url: &str, model: &str) -> Result<Self, AppError> {
        if !valid_url(url) {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "url"));
        }
        if model.trim().is_empty() {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "model"));
        }
        let agent = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_recv_response(Some(TIMEOUT))
            .timeout_recv_body(Some(TIMEOUT))
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent(concat!("NEXORA/", env!("CARGO_PKG_VERSION")))
            .tls_config(
                TlsConfig::builder()
                    .provider(TlsProvider::NativeTls)
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .build()
            .into();
        Ok(Self {
            endpoint: format!("{}/api/generate", url.trim().trim_end_matches('/')),
            model: model.trim().to_string(),
            agent,
        })
    }

    /// The assistant of this build, when it has one.
    #[must_use]
    pub fn of_build() -> Option<Self> {
        Self::new(server_url()?, model()).ok()
    }

    /// Writes a commit message for the staged `patch`, its description in
    /// `language` (an English language name).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (empty patch), `AI_UNAVAILABLE` (network, server
    /// error, unusable answer).
    pub fn commit_message(&self, patch: &str, language: &str) -> Result<CommitMessage, AppError> {
        if patch.trim().is_empty() {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "patch"));
        }
        let prompt = prompt(patch, language);
        let request = Request {
            model: &self.model,
            prompt: &prompt,
            stream: false,
            options: Options { temperature: 0.2 },
        };
        let json = serde_json::to_vec(&request).map_err(unavailable)?;
        let mut response = self
            .agent
            .post(&self.endpoint)
            .header("Content-Type", "application/json")
            .send(&json[..])
            .map_err(unavailable)?;
        if response.status() != 200 {
            return Err(unavailable(format!("status {}", response.status())));
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(MAX_ANSWER)
            .read_to_vec()
            .map_err(unavailable)?;
        let answer: Answer = serde_json::from_slice(&bytes).map_err(unavailable)?;
        parse_message(&answer.response).ok_or_else(|| unavailable("empty answer"))
    }
}

#[cfg(test)]
mod tests;
