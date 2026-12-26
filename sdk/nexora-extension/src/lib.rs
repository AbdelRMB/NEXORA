//! Writes an extension of NEXORA in Rust.
//!
//! Implement [`Extension`], hand it to [`export!`], compile to
//! `wasm32-unknown-unknown`. Every event starts from nothing: what has to
//! last goes in [`Nexora::set`]. The whole interface is described in
//! <https://nexora.abdelrahimriche.com/developers/>.

use std::collections::BTreeMap;

pub use serde_json::{Value, json};

/// What an extension does.
pub trait Extension {
    /// One of its commands was chosen.
    fn command(nexora: &Nexora, id: &str) -> Reply;
    /// One of its pages is shown.
    fn view(nexora: &Nexora, id: &str) -> Reply;
    /// A button of a page was pressed; `values`: what its fields hold.
    fn action(nexora: &Nexora, view: &str, id: &str, values: &BTreeMap<String, String>) -> Reply;
}

/// The application, which answers what the user allowed.
#[derive(Debug)]
pub struct Nexora {
    /// The language of the interface: `en`, `fr`.
    pub language: String,
}

/// Why the application did not do something: the code of the error, such as
/// `PLUGIN_PERMISSION_DENIED`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused(pub String);

/// A project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    /// Its identifier, for the other calls.
    pub id: String,
    /// Its name.
    pub name: String,
}

impl Nexora {
    /// The text in the language of the interface.
    #[must_use]
    pub fn text<'a>(&self, english: &'a str, french: &'a str) -> &'a str {
        if self.language == "fr" { french } else { english }
    }

    /// Any call, by its message.
    ///
    /// # Errors
    ///
    /// The code of the application.
    pub fn call(&self, message: &Value) -> Result<Value, Refused> {
        let answer = guest::call(message.to_string().as_bytes());
        let mut answer: Value = serde_json::from_slice(&answer).map_err(|_| Refused("INTERNAL".into()))?;
        match answer.get("error").and_then(Value::as_str) {
            Some(code) => Err(Refused(code.to_string())),
            None => Ok(answer["ok"].take()),
        }
    }

    /// The projects (`projects:read`).
    ///
    /// # Errors
    ///
    /// The code of the application.
    pub fn projects(&self) -> Result<Vec<Project>, Refused> {
        let list = self.call(&json!({ "call": "projects.list" }))?;
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        Ok(list
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| Project {
                id: text(&p["id"]),
                name: text(&p["name"]),
            })
            .collect())
    }

    /// Sends a notification (`notifications:send`).
    ///
    /// # Errors
    ///
    /// The code of the application.
    pub fn notify(&self, text: &str) -> Result<(), Refused> {
        self.call(&json!({ "call": "notifications.send", "text": text }))
            .map(drop)
    }

    /// What was kept under `key` (`storage:own`).
    ///
    /// # Errors
    ///
    /// The code of the application.
    pub fn get(&self, key: &str) -> Result<Option<String>, Refused> {
        let value = self.call(&json!({ "call": "storage.get", "key": key }))?;
        Ok(value.as_str().map(ToString::to_string))
    }

    /// Keeps `value` under `key` (`storage:own`).
    ///
    /// # Errors
    ///
    /// The code of the application.
    pub fn set(&self, key: &str, value: &str) -> Result<(), Refused> {
        self.call(&json!({ "call": "storage.set", "key": key, "value": value }))
            .map(drop)
    }

    /// Writes a line in the log of the application.
    pub fn log(&self, line: &str) {
        guest::log(line.as_bytes());
    }
}

/// What is answered to an event: a page, a message, or both.
#[derive(Clone, Debug, Default)]
pub struct Reply {
    blocks: Option<Vec<Value>>,
    message: Option<String>,
}

impl Reply {
    /// A page, empty.
    #[must_use]
    pub fn page() -> Self {
        Self {
            blocks: Some(Vec::new()),
            message: None,
        }
    }

    /// A message, over the page shown.
    #[must_use]
    pub fn message(text: impl Into<String>) -> Self {
        Self {
            blocks: None,
            message: Some(text.into()),
        }
    }

    /// Adds a block, by its message.
    #[must_use]
    pub fn block(mut self, block: Value) -> Self {
        self.blocks.get_or_insert_default().push(block);
        self
    }

    /// Adds a title.
    #[must_use]
    pub fn heading(self, text: &str) -> Self {
        self.block(json!({ "type": "heading", "text": text }))
    }

    /// Adds a paragraph.
    #[must_use]
    pub fn text(self, text: &str) -> Self {
        self.block(json!({ "type": "text", "text": text }))
    }

    /// Adds a table; each line has a cell for each column.
    #[must_use]
    pub fn table(self, columns: &[&str], rows: &[Vec<String>]) -> Self {
        self.block(json!({ "type": "table", "columns": columns, "rows": rows }))
    }

    /// Adds a field.
    #[must_use]
    pub fn input(self, id: &str, label: &str, value: &str) -> Self {
        self.block(json!({ "type": "input", "id": id, "label": label, "value": value }))
    }

    /// Adds a button.
    #[must_use]
    pub fn button(self, id: &str, label: &str) -> Self {
        self.block(json!({ "type": "button", "id": id, "label": label }))
    }

    fn to_json(&self) -> Value {
        json!({
            "message": self.message,
            "screen": self.blocks.as_ref().map(|blocks| json!({ "blocks": blocks })),
        })
    }
}

/// Reads the event, hands it to the extension and answers. Called by
/// [`export!`].
#[doc(hidden)]
pub fn run<E: Extension>(length: u32) {
    let message: Value = serde_json::from_slice(&guest::read(length)).unwrap_or_default();
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let nexora = Nexora {
        language: text(&message["language"]),
    };
    let event = &message["event"];
    let id = text(&event["id"]);
    let reply = match event["type"].as_str() {
        Some("command") => E::command(&nexora, &id),
        Some("view") => E::view(&nexora, &id),
        Some("action") => {
            let values = event["values"].as_object().into_iter().flatten();
            let values = values.map(|(k, v)| (k.clone(), text(v))).collect();
            E::action(&nexora, &text(&event["view"]), &id, &values)
        }
        _ => Reply::default(),
    };
    guest::answer(reply.to_json().to_string().as_bytes());
}

/// Makes a type the extension of this crate.
#[macro_export]
macro_rules! export {
    ($extension:ty) => {
        #[unsafe(no_mangle)]
        extern "C" fn nexora_run(length: u32) {
            $crate::run::<$extension>(length);
        }
    };
}

/// The four functions of the application.
#[cfg(target_arch = "wasm32")]
mod guest {
    mod host {
        #[link(wasm_import_module = "nexora")]
        unsafe extern "C" {
            pub fn read(at: *mut u8);
            pub fn call(at: *const u8, length: usize) -> usize;
            pub fn answer(at: *const u8, length: usize);
            pub fn log(at: *const u8, length: usize);
        }
    }

    pub fn read(length: u32) -> Vec<u8> {
        let mut message = vec![0; length as usize];
        // SAFETY: the application writes the `length` bytes it announced,
        // which `message` holds.
        unsafe { host::read(message.as_mut_ptr()) };
        message
    }

    pub fn call(message: &[u8]) -> Vec<u8> {
        // SAFETY: the application only reads `message`, during the call.
        let length = unsafe { host::call(message.as_ptr(), message.len()) };
        read(u32::try_from(length).unwrap_or_default())
    }

    pub fn answer(message: &[u8]) {
        // SAFETY: the application only reads `message`, during the call.
        unsafe { host::answer(message.as_ptr(), message.len()) };
    }

    pub fn log(line: &[u8]) {
        // SAFETY: the application only reads `line`, during the call.
        unsafe { host::log(line.as_ptr(), line.len()) };
    }
}

/// Out of the application, nothing answers: enough for the tests of an
/// extension to be compiled.
#[cfg(not(target_arch = "wasm32"))]
mod guest {
    pub fn read(_: u32) -> Vec<u8> {
        Vec::new()
    }
    pub fn call(_: &[u8]) -> Vec<u8> {
        br#"{"error":"NOT_FOUND"}"#.to_vec()
    }
    pub fn answer(_: &[u8]) {}
    pub fn log(_: &[u8]) {}
}
