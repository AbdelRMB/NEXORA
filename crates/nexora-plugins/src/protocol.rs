//! The messages between the application and the code of an extension, in
//! JSON.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use nexora_core::{AppError, ErrorCode};

use crate::manifest::API_VERSION;
use crate::permission::Permission;

/// Most blocks of a screen.
const MAX_BLOCKS: usize = 300;
/// Most lines of a list or a table.
const MAX_ROWS: usize = 1_000;
/// Most columns of a table.
const MAX_COLUMNS: usize = 20;
/// Longest text.
const MAX_TEXT: usize = 100_000;

/// What an extension is started for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    /// One of its commands was chosen.
    Command {
        /// The command.
        id: String,
    },
    /// One of its pages is shown.
    View {
        /// The page.
        id: String,
    },
    /// A button of one of its pages was pressed.
    Action {
        /// The page.
        view: String,
        /// The button.
        id: String,
        /// What the fields of the page hold.
        values: BTreeMap<String, String>,
    },
}

impl Event {
    /// The message given to the extension; `language`: `en`, `fr`.
    #[must_use]
    pub fn message(&self, language: &str) -> Vec<u8> {
        json!({ "api": API_VERSION.to_string(), "language": language, "event": self })
            .to_string()
            .into_bytes()
    }
}

/// What an extension answers to an event.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Reply {
    /// The page to show; nothing: the one shown stays.
    pub screen: Option<Screen>,
    /// A short message.
    pub message: Option<String>,
}

/// A page, drawn by the application.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Screen {
    /// What it holds, from top to bottom.
    pub blocks: Vec<Block>,
}

/// A part of a page.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Block {
    /// A title.
    Heading {
        /// Its text.
        text: String,
    },
    /// A paragraph.
    Text {
        /// Its text.
        text: String,
        /// Less visible.
        #[serde(default)]
        muted: bool,
    },
    /// Text with a fixed width.
    Code {
        /// Its text.
        text: String,
    },
    /// A list.
    List {
        /// Its lines.
        items: Vec<String>,
    },
    /// A table.
    Table {
        /// The names of the columns.
        columns: Vec<String>,
        /// The lines, with a cell for each column.
        rows: Vec<Vec<String>>,
    },
    /// A field.
    Input {
        /// Its name in the values given with an action.
        id: String,
        /// Its label.
        label: String,
        /// What it holds at first.
        #[serde(default)]
        value: String,
    },
    /// A button.
    Button {
        /// Its name in the action.
        id: String,
        /// Its label.
        label: String,
    },
}

/// Leaves out what could change how the text around is read: control
/// characters (but line breaks) and marks of direction.
fn clean(text: &mut String) {
    text.retain(|c| {
        (c == '\n' || c == '\t' || !c.is_control())
            && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
    });
}

impl Block {
    fn texts(&mut self) -> Vec<&mut String> {
        match self {
            Block::Heading { text } | Block::Text { text, .. } | Block::Code { text } => vec![text],
            Block::List { items } => items.iter_mut().collect(),
            Block::Table { columns, rows } => columns.iter_mut().chain(rows.iter_mut().flatten()).collect(),
            Block::Input { label, value, .. } => vec![label, value],
            Block::Button { label, .. } => vec![label],
        }
    }

    fn fits(&self) -> bool {
        let id = |id: &str| !id.is_empty() && id.len() <= 100;
        match self {
            Block::List { items } => items.len() <= MAX_ROWS,
            Block::Table { columns, rows } => {
                (1..=MAX_COLUMNS).contains(&columns.len())
                    && rows.len() <= MAX_ROWS
                    && rows.iter().all(|r| r.len() == columns.len())
            }
            Block::Input { id: name, label, .. } | Block::Button { id: name, label } => {
                id(name) && !label.trim().is_empty()
            }
            Block::Heading { .. } | Block::Text { .. } | Block::Code { .. } => true,
        }
    }
}

impl Reply {
    /// Reads what an extension answered.
    ///
    /// # Errors
    ///
    /// `PLUGIN_FAILED`: not an answer, or past the limits of a page.
    pub fn read(message: &[u8]) -> Result<Self, AppError> {
        let failed = |cause: String| AppError::new(ErrorCode::PluginFailed).with_cause(cause);
        let mut reply: Reply = serde_json::from_slice(message).map_err(|e| failed(format!("answer: {e}")))?;
        let mut size = 0_usize;
        if let Some(message) = &mut reply.message {
            clean(message);
            size = message.len();
        }
        if let Some(screen) = &mut reply.screen {
            if screen.blocks.len() > MAX_BLOCKS || !screen.blocks.iter().all(Block::fits) {
                return Err(failed("answer: page past the limits".into()));
            }
            for text in screen.blocks.iter_mut().flat_map(Block::texts) {
                clean(text);
                size = size.max(text.len());
            }
        }
        if size > MAX_TEXT {
            return Err(failed("answer: text too long".into()));
        }
        Ok(reply)
    }
}

/// What an extension asks the application for.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "call", deny_unknown_fields)]
pub enum Call {
    /// The projects: identifier and name.
    #[serde(rename = "projects.list")]
    Projects {},
    /// The branch and the number of changes of a repository.
    #[serde(rename = "git.status")]
    GitStatus {
        /// The project.
        project: String,
    },
    /// The paths of the files of a project.
    #[serde(rename = "files.list")]
    Files {
        /// The project.
        project: String,
    },
    /// The text of a file.
    #[serde(rename = "files.read")]
    ReadFile {
        /// The project.
        project: String,
        /// The file, from the folder of the project.
        path: String,
    },
    /// Sends a notification.
    #[serde(rename = "notifications.send")]
    Notify {
        /// Its text.
        text: String,
    },
    /// The names of what it keeps.
    #[serde(rename = "storage.keys")]
    Keys {},
    /// What it keeps under a name; `null`: nothing.
    #[serde(rename = "storage.get")]
    Get {
        /// The name.
        key: String,
    },
    /// Keeps a text; without `value`, forgets it.
    #[serde(rename = "storage.set")]
    Set {
        /// The name.
        key: String,
        /// The text.
        #[serde(default)]
        value: Option<String>,
    },
    /// Sends an HTTPS request to a domain of its permissions.
    #[serde(rename = "http.send")]
    Http(HttpCall),
}

/// An HTTPS request.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HttpCall {
    /// The method; `GET` by default.
    #[serde(default = "get")]
    pub method: String,
    /// The address: `https`, no user, no port.
    pub url: String,
    /// The headers.
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// The body.
    #[serde(default)]
    pub body: String,
}

fn get() -> String {
    "GET".into()
}

/// The domain of an address an extension may ask for.
fn domain(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest.get(..end)?;
    // Anything else than a bare name (user, port, backslash, escape) is
    // refused: two readers of the address could not agree on the server.
    let bare = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-');
    let printable = url.bytes().all(|b| b.is_ascii_graphic() && b != b'\\');
    (printable && host.bytes().all(bare)).then_some(host)
}

impl Call {
    /// Reads what an extension asks for.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`call`).
    pub fn read(message: &[u8]) -> Result<Self, AppError> {
        serde_json::from_slice(message).map_err(|e| {
            AppError::new(ErrorCode::InvalidArgument)
                .param("field", "call")
                .with_cause(e.to_string())
        })
    }

    /// The permission it needs.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`url`): the address of no domain.
    pub fn permission(&self) -> Result<Permission, AppError> {
        Ok(match self {
            Call::Projects {} => Permission::ProjectsRead,
            Call::GitStatus { .. } => Permission::GitRead,
            Call::Files { .. } | Call::ReadFile { .. } => Permission::FilesReadProject,
            Call::Notify { .. } => Permission::NotificationsSend,
            Call::Keys {} | Call::Get { .. } | Call::Set { .. } => Permission::StorageOwn,
            Call::Http(http) => domain(&http.url)
                .and_then(|d| format!("network:{d}").parse().ok())
                .ok_or_else(|| AppError::new(ErrorCode::InvalidArgument).param("field", "url"))?,
        })
    }
}

/// The answer to a call: `{"ok": …}` or `{"error": "<code>"}`.
#[must_use]
pub fn answer(result: Result<Value, AppError>) -> Vec<u8> {
    match result {
        Ok(value) => json!({ "ok": value }),
        Err(e) => json!({ "error": e.code().as_str() }),
    }
    .to_string()
    .into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_says_the_language_and_the_version() {
        let event = Event::Action {
            view: "a.b.c.page".into(),
            id: "go".into(),
            values: BTreeMap::from([("name".into(), "Ada".into())]),
        };
        let message: Value = serde_json::from_slice(&event.message("fr")).unwrap();
        assert_eq!(
            message,
            json!({ "api": "1.1.0", "language": "fr", "event": {
                "type": "action", "view": "a.b.c.page", "id": "go", "values": { "name": "Ada" } } })
        );
    }

    #[test]
    fn a_page_is_read_and_cleaned() {
        let reply = Reply::read(
            json!({ "message": "a\u{202e}b\u{7}", "screen": { "blocks": [
                { "type": "heading", "text": "T" },
                { "type": "text", "text": "x\ny", "muted": true },
                { "type": "table", "columns": ["A"], "rows": [["1\u{0}"]] },
                { "type": "input", "id": "n", "label": "Name" },
                { "type": "button", "id": "go", "label": "Go" }
            ] } })
            .to_string()
            .as_bytes(),
        )
        .unwrap();
        assert_eq!(reply.message.as_deref(), Some("ab"));
        let blocks = reply.screen.unwrap().blocks;
        assert_eq!(
            blocks[1],
            Block::Text {
                text: "x\ny".into(),
                muted: true
            }
        );
        assert_eq!(
            blocks[2],
            Block::Table {
                columns: vec!["A".into()],
                rows: vec![vec!["1".into()]]
            }
        );
        assert_eq!(Reply::read(b"{}").unwrap(), Reply::default());
    }

    #[test]
    fn a_page_past_the_limits_is_refused() {
        let refused = |blocks: Value| {
            let message = json!({ "screen": { "blocks": blocks } }).to_string();
            let e = Reply::read(message.as_bytes()).unwrap_err();
            assert_eq!(e.code(), ErrorCode::PluginFailed);
        };
        refused(json!(vec![
            json!({ "type": "heading", "text": "a" });
            MAX_BLOCKS + 1
        ]));
        refused(json!([{ "type": "list", "items": vec!["a"; MAX_ROWS + 1] }]));
        refused(json!([{ "type": "table", "columns": ["A", "B"], "rows": [["1"]] }]));
        refused(json!([{ "type": "text", "text": "a".repeat(MAX_TEXT + 1) }]));
        refused(json!([{ "type": "button", "id": "", "label": "x" }]));
        refused(json!([{ "type": "image", "url": "https://example.com" }]));
        assert!(Reply::read(b"nothing").is_err());
    }

    #[test]
    fn each_call_needs_its_permission() {
        let needs = |call: Value| {
            Call::read(call.to_string().as_bytes())
                .unwrap()
                .permission()
                .map(|p| p.to_string())
                .map_err(|e| e.code())
        };
        for (call, permission) in [
            (json!({ "call": "projects.list" }), "projects:read"),
            (json!({ "call": "git.status", "project": "p" }), "git:read"),
            (
                json!({ "call": "files.list", "project": "p" }),
                "files:read:project",
            ),
            (
                json!({ "call": "files.read", "project": "p", "path": "a" }),
                "files:read:project",
            ),
            (
                json!({ "call": "notifications.send", "text": "t" }),
                "notifications:send",
            ),
            (json!({ "call": "storage.keys" }), "storage:own"),
            (json!({ "call": "storage.get", "key": "k" }), "storage:own"),
            (
                json!({ "call": "storage.set", "key": "k", "value": "v" }),
                "storage:own",
            ),
            (
                json!({ "call": "http.send", "url": "https://api.example.com/a?b" }),
                "network:api.example.com",
            ),
        ] {
            assert_eq!(needs(call).unwrap(), permission);
        }
        assert!(Call::read(br#"{"call":"process.run"}"#).is_err());
    }

    #[test]
    fn an_address_that_hides_its_server_is_refused() {
        for url in [
            "http://example.com",
            "https://example.com:8443/",
            "https://example.com@evil.org/",
            "https://evil.org\\@example.com/",
            "https://127.0.0.1/",
            "https://localhost/",
            "https://[::1]/",
            "https://EXAMPLE.com/",
            "https://example.com/a b",
            "https://ex%61mple.com/",
            "https://",
            "file:///c:/",
        ] {
            let call = Call::Http(HttpCall {
                method: get(),
                url: url.into(),
                headers: BTreeMap::new(),
                body: String::new(),
            });
            assert!(call.permission().is_err(), "{url}");
        }
    }
}
