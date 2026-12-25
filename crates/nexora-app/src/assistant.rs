//! The assistant of the application: Gemini, with the key the user gave in
//! the settings. The key lives in the vault of the system only: no view
//! ever reads it back.

use std::sync::Arc;

use nexora_ai::{CommitMessage, Gemini, Topic};
use nexora_core::{AppError, ErrorCode};
use nexora_secrets::{Secret, Store};

/// Where the key is in the vault.
const KEY: &str = "gemini:key";

/// What would be sent to explain something: shown to the user, who agrees
/// first.
#[derive(Clone, Debug)]
pub struct Question {
    topic: Topic,
    text: String,
}

impl Question {
    /// Exactly what is sent, but the instructions.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// Gemini with the key of the user. Clones share the vault. Every method
/// blocks: views call them from a background task.
#[derive(Clone)]
pub struct Assistant {
    store: Arc<Store>,
    server: String,
}

impl std::fmt::Debug for Assistant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Assistant").finish_non_exhaustive()
    }
}

impl Assistant {
    /// The assistant, its key in `store`; `server` replaces Google in
    /// tests.
    #[must_use]
    pub fn new(store: Arc<Store>, server: Option<String>) -> Self {
        Self {
            store,
            server: server.unwrap_or_else(|| nexora_ai::SERVER.to_string()),
        }
    }

    /// Whether a key is stored.
    ///
    /// # Errors
    ///
    /// `SECRET_STORE_UNAVAILABLE`.
    pub fn has_key(&self) -> Result<bool, AppError> {
        match self.store.get(KEY) {
            Ok(_) => Ok(true),
            Err(e) if e.code() == ErrorCode::SecretNotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Stores `key` in place of the previous one.
    ///
    /// # Errors
    ///
    /// `AI_KEY_INVALID` (not a key), `SECRET_STORE_UNAVAILABLE`.
    pub fn set_key(&self, key: &str) -> Result<(), AppError> {
        let key = key.trim();
        if !nexora_ai::valid_key(key) {
            return Err(AppError::new(ErrorCode::AiKeyInvalid));
        }
        self.store.set(KEY, &Secret::new(key))
    }

    /// Deletes the key.
    ///
    /// # Errors
    ///
    /// `SECRET_STORE_UNAVAILABLE`.
    pub fn remove_key(&self) -> Result<(), AppError> {
        self.store.delete(KEY)
    }

    fn gemini(&self) -> Result<Gemini, AppError> {
        let key = self.store.get(KEY).map_err(|e| {
            if e.code() == ErrorCode::SecretNotFound {
                AppError::new(ErrorCode::AiKeyMissing)
            } else {
                e
            }
        })?;
        Gemini::new(&self.server, key.reveal())
    }

    /// Asks Gemini for one word with the stored key.
    ///
    /// # Errors
    ///
    /// `AI_KEY_MISSING`, `AI_KEY_INVALID`, `AI_QUOTA`, `AI_UNAVAILABLE`,
    /// `SECRET_STORE_UNAVAILABLE`.
    pub fn test(&self) -> Result<(), AppError> {
        self.gemini()?.test()
    }

    /// Writes a commit message for the patch `patch` gives, which is only
    /// asked for when there is a key.
    ///
    /// # Errors
    ///
    /// Those of [`Self::test`] and of `patch`, `INVALID_ARGUMENT` (empty
    /// patch).
    pub(crate) fn commit_message(
        &self,
        patch: impl FnOnce() -> Result<String, AppError>,
        language: &str,
    ) -> Result<CommitMessage, AppError> {
        let gemini = self.gemini()?;
        gemini.commit_message(&patch()?, language)
    }

    /// What to send to explain what `read` gives, the known secrets masked.
    /// Nothing is read without a key, and nothing is sent.
    ///
    /// # Errors
    ///
    /// `AI_KEY_MISSING`, `SECRET_STORE_UNAVAILABLE`, those of `read`,
    /// `INVALID_ARGUMENT` (nothing to explain).
    pub(crate) fn question(
        &self,
        topic: Topic,
        read: impl FnOnce() -> Result<String, AppError>,
    ) -> Result<Question, AppError> {
        if !self.has_key()? {
            return Err(AppError::new(ErrorCode::AiKeyMissing));
        }
        let read = read()?;
        let text = nexora_ai::trim_text(topic, nexora_secrets::redact(&read).trim());
        if text.is_empty() {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "text"));
        }
        Ok(Question { topic, text })
    }

    /// Sends `question` and gives the answer, in Markdown.
    ///
    /// # Errors
    ///
    /// Those of [`Self::test`].
    pub(crate) fn explain(&self, question: &Question, language: &str) -> Result<String, AppError> {
        self.gemini()?.explain(question.topic, &question.text, language)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_stored_and_removed() {
        let store = Arc::new(Store::memory());
        let assistant = Assistant::new(store.clone(), Some("http://127.0.0.1:1".into()));
        assert!(!assistant.has_key().unwrap());
        assert_eq!(assistant.test().unwrap_err().code(), ErrorCode::AiKeyMissing);
        let unread = || -> Result<String, AppError> { panic!("no patch is read without a key") };
        let e = assistant.commit_message(unread, "English").unwrap_err();
        assert_eq!(e.code(), ErrorCode::AiKeyMissing);
        assert_eq!(
            assistant.set_key("not a key").unwrap_err().code(),
            ErrorCode::AiKeyInvalid
        );
        assistant.set_key(" some-key \n").unwrap();
        assert!(assistant.has_key().unwrap());
        assert_eq!(store.get(KEY).unwrap().reveal(), "some-key");
        let token = format!("push with ghp_{}\n", "a".repeat(36));
        let question = assistant.question(Topic::Output, || Ok(token)).unwrap();
        assert_eq!(question.text(), "push with ***");
        let empty = assistant.question(Topic::Diff, || Ok(" \n".into()));
        assert_eq!(empty.unwrap_err().code(), ErrorCode::InvalidArgument);
        assistant.remove_key().unwrap();
        let unread = || -> Result<String, AppError> { panic!("nothing is read without a key") };
        let e = assistant.question(Topic::Output, unread).unwrap_err();
        assert_eq!(e.code(), ErrorCode::AiKeyMissing);
        assert!(!assistant.has_key().unwrap());
    }
}
