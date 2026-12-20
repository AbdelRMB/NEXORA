//! The secret store, on top of the system vault.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Mutex, PoisonError};

use nexora_core::{AppError, ErrorCode};

use crate::Secret;

/// Service name of every entry (the targets are `NEXORA:<ref>`).
pub const SERVICE_NAME: &str = if cfg!(debug_assertions) {
    // A development build never reads nor replaces the secrets of the
    // installed application.
    "NEXORA-dev"
} else {
    "NEXORA"
};
/// The largest accepted value (Windows refuses larger credentials).
pub const MAX_SIZE: usize = 2560;
/// The entry listing the references stored by the application, since the
/// vaults cannot enumerate them portably. It contains no secret.
pub const INDEX_REF: &str = "nexora:index";

/// Errors of a raw vault.
#[derive(Debug)]
pub enum BackendError {
    /// Nothing stored under that name.
    NotFound,
    /// The value is too large for the vault.
    TooLarge,
    /// The vault cannot be used.
    Unavailable(Box<dyn std::error::Error + Send + Sync>),
}

/// A raw vault: the system one, or [`Memory`] in tests.
pub trait Backend: Send + Sync {
    /// The value stored under `service` and `user`.
    ///
    /// # Errors
    ///
    /// [`BackendError`].
    fn get(&self, service: &str, user: &str) -> Result<String, BackendError>;
    /// Stores a value.
    ///
    /// # Errors
    ///
    /// [`BackendError`].
    fn set(&self, service: &str, user: &str, value: &str) -> Result<(), BackendError>;
    /// Deletes a value.
    ///
    /// # Errors
    ///
    /// [`BackendError`].
    fn delete(&self, service: &str, user: &str) -> Result<(), BackendError>;
}

/// The Windows Credential Manager.
#[cfg(windows)]
#[derive(Debug, Default)]
struct System;

#[cfg(windows)]
impl Backend for System {
    fn get(&self, service: &str, user: &str) -> Result<String, BackendError> {
        use nexora_platform::credentials::{CredentialError, read};
        match read(&format!("{service}:{user}")) {
            Ok(bytes) => String::from_utf8(bytes).map_err(|e| BackendError::Unavailable(Box::new(e))),
            Err(CredentialError::NotFound) => Err(BackendError::NotFound),
            Err(CredentialError::TooLarge) => Err(BackendError::TooLarge),
            Err(CredentialError::Unavailable(e)) => Err(BackendError::Unavailable(Box::new(e))),
        }
    }

    fn set(&self, service: &str, user: &str, value: &str) -> Result<(), BackendError> {
        use nexora_platform::credentials::{CredentialError, write};
        write(&format!("{service}:{user}"), user, value.as_bytes()).map_err(|e| match e {
            CredentialError::NotFound => BackendError::NotFound,
            CredentialError::TooLarge => BackendError::TooLarge,
            CredentialError::Unavailable(e) => BackendError::Unavailable(Box::new(e)),
        })
    }

    fn delete(&self, service: &str, user: &str) -> Result<(), BackendError> {
        use nexora_platform::credentials::{CredentialError, delete};
        delete(&format!("{service}:{user}")).map_err(|e| match e {
            CredentialError::NotFound => BackendError::NotFound,
            CredentialError::TooLarge => BackendError::TooLarge,
            CredentialError::Unavailable(e) => BackendError::Unavailable(Box::new(e)),
        })
    }
}

/// A vault kept in memory, for tests. It enforces [`MAX_SIZE`] like the
/// Windows vault and can simulate an unavailable vault.
#[derive(Debug, Default)]
pub struct Memory {
    entries: Mutex<HashMap<String, String>>,
    /// When true, every call fails as an unavailable vault.
    pub unavailable: bool,
}

impl Backend for Memory {
    fn get(&self, service: &str, user: &str) -> Result<String, BackendError> {
        if self.unavailable {
            return Err(BackendError::Unavailable("vault unavailable".into()));
        }
        let entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        entries
            .get(&format!("{service}:{user}"))
            .cloned()
            .ok_or(BackendError::NotFound)
    }

    fn set(&self, service: &str, user: &str, value: &str) -> Result<(), BackendError> {
        if self.unavailable {
            return Err(BackendError::Unavailable("vault unavailable".into()));
        }
        if value.len() > MAX_SIZE {
            return Err(BackendError::TooLarge);
        }
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(format!("{service}:{user}"), value.into());
        Ok(())
    }

    fn delete(&self, service: &str, user: &str) -> Result<(), BackendError> {
        if self.unavailable {
            return Err(BackendError::Unavailable("vault unavailable".into()));
        }
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        entries
            .remove(&format!("{service}:{user}"))
            .map(drop)
            .ok_or(BackendError::NotFound)
    }
}

/// Keeps secrets in a vault under namespaced references such as
/// `github:<account id>`. It never falls back to storing secrets in clear:
/// when the vault is unavailable, every call fails with
/// `SECRET_STORE_UNAVAILABLE`.
pub struct Store {
    backend: Box<dyn Backend>,
    service: String,
    // Serialises the updates of the index.
    index: Mutex<()>,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store").finish_non_exhaustive()
    }
}

fn valid_ref(reference: &str) -> Result<(), AppError> {
    if reference.is_empty() || reference == INDEX_REF || reference.len() > 256 || !reference.contains(':') {
        return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "ref"));
    }
    Ok(())
}

fn map_error(error: BackendError, reference: &str) -> AppError {
    match error {
        BackendError::NotFound => AppError::new(ErrorCode::SecretNotFound).param("ref", reference),
        BackendError::TooLarge => AppError::new(ErrorCode::SecretTooLarge).param("ref", reference),
        // The cause may echo vault internals but never the value.
        BackendError::Unavailable(cause) => {
            AppError::new(ErrorCode::SecretStoreUnavailable).with_cause(cause)
        }
    }
}

impl Store {
    /// The store of the system vault.
    #[cfg(windows)]
    #[must_use]
    pub fn system() -> Self {
        Self::with_backend(Box::new(System))
    }

    /// The system vault under another service name: tests never touch the
    /// entries of the application.
    #[cfg(windows)]
    #[must_use]
    pub fn system_for(service: &str) -> Self {
        Self {
            service: service.to_string(),
            ..Self::system()
        }
    }

    /// A store kept in memory, for tests.
    #[must_use]
    pub fn memory() -> Self {
        Self::with_backend(Box::new(Memory::default()))
    }

    /// A store on top of `backend`.
    #[must_use]
    pub fn with_backend(backend: Box<dyn Backend>) -> Self {
        Self {
            backend,
            service: SERVICE_NAME.to_string(),
            index: Mutex::new(()),
        }
    }

    /// The secret stored under `reference`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `SECRET_NOT_FOUND`, `SECRET_STORE_UNAVAILABLE`.
    pub fn get(&self, reference: &str) -> Result<Secret, AppError> {
        valid_ref(reference)?;
        self.backend
            .get(&self.service, reference)
            .map(Secret::new)
            .map_err(|e| map_error(e, reference))
    }

    /// Stores `value` under `reference`, replacing any previous value.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `SECRET_TOO_LARGE`, `SECRET_STORE_UNAVAILABLE`.
    pub fn set(&self, reference: &str, value: &Secret) -> Result<(), AppError> {
        valid_ref(reference)?;
        if value.reveal().len() > MAX_SIZE {
            return Err(AppError::new(ErrorCode::SecretTooLarge).param("ref", reference));
        }
        let _guard = self.index.lock().unwrap_or_else(PoisonError::into_inner);
        self.backend
            .set(&self.service, reference, value.reveal())
            .map_err(|e| map_error(e, reference))?;
        self.update_index(|refs| {
            refs.insert(reference.to_string());
        })
    }

    /// Deletes `reference`; deleting a missing reference is not an error.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `SECRET_STORE_UNAVAILABLE`.
    pub fn delete(&self, reference: &str) -> Result<(), AppError> {
        valid_ref(reference)?;
        let _guard = self.index.lock().unwrap_or_else(PoisonError::into_inner);
        match self.backend.delete(&self.service, reference) {
            Ok(()) | Err(BackendError::NotFound) => {}
            Err(e) => return Err(map_error(e, reference)),
        }
        self.update_index(|refs| {
            refs.remove(reference);
        })
    }

    /// The references stored by the application, sorted.
    ///
    /// # Errors
    ///
    /// `SECRET_STORE_UNAVAILABLE`.
    pub fn list_refs(&self) -> Result<Vec<String>, AppError> {
        let _guard = self.index.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(self.read_index()?.into_iter().collect())
    }

    fn read_index(&self) -> Result<BTreeSet<String>, AppError> {
        match self.backend.get(&self.service, INDEX_REF) {
            Ok(raw) => serde_json::from_str::<Vec<String>>(&raw)
                .map(|refs| refs.into_iter().collect())
                .map_err(|e| AppError::new(ErrorCode::SecretStoreUnavailable).with_cause(e)),
            Err(BackendError::NotFound) => Ok(BTreeSet::new()),
            Err(e) => Err(map_error(e, INDEX_REF)),
        }
    }

    fn update_index(&self, change: impl FnOnce(&mut BTreeSet<String>)) -> Result<(), AppError> {
        let mut refs = self.read_index()?;
        change(&mut refs);
        if refs.is_empty() {
            return match self.backend.delete(&self.service, INDEX_REF) {
                Ok(()) | Err(BackendError::NotFound) => Ok(()),
                Err(e) => Err(map_error(e, INDEX_REF)),
            };
        }
        let list: Vec<&String> = refs.iter().collect();
        let data = serde_json::to_string(&list).map_err(AppError::internal)?;
        self.backend
            .set(&self.service, INDEX_REF, &data)
            .map_err(|e| map_error(e, INDEX_REF))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZabcd0123";

    #[test]
    fn store_keeps_an_index_of_references() {
        let store = Store::memory();
        store.set("github:1", &Secret::new(TOKEN)).unwrap();
        store.set("env:p:API_KEY", &Secret::new("v")).unwrap();
        store.set("github:1", &Secret::new(TOKEN)).unwrap();
        assert_eq!(store.get("github:1").unwrap().reveal(), TOKEN);
        assert_eq!(store.list_refs().unwrap(), ["env:p:API_KEY", "github:1"]);
        store.delete("github:1").unwrap();
        store.delete("github:1").unwrap(); // missing: not an error
        assert_eq!(
            store.get("github:1").unwrap_err().code(),
            ErrorCode::SecretNotFound
        );
        store.delete("env:p:API_KEY").unwrap();
        assert_eq!(store.list_refs().unwrap(), Vec::<String>::new());
    }

    #[test]
    fn invalid_references_and_sizes() {
        let store = Store::memory();
        for reference in ["", "nocolon", INDEX_REF] {
            assert_eq!(
                store.get(reference).unwrap_err().code(),
                ErrorCode::InvalidArgument,
                "{reference:?}"
            );
        }
        let big = Secret::new("x".repeat(MAX_SIZE + 1));
        assert_eq!(
            store.set("a:b", &big).unwrap_err().code(),
            ErrorCode::SecretTooLarge
        );
    }

    #[test]
    fn an_unavailable_vault_never_falls_back() {
        let store = Store::with_backend(Box::new(Memory {
            unavailable: true,
            ..Default::default()
        }));
        let err = store.set("github:1", &Secret::new(TOKEN)).unwrap_err();
        assert_eq!(err.code(), ErrorCode::SecretStoreUnavailable);
        assert!(
            !format!("{err} {err:?}").contains("ghp_"),
            "the value never reaches the error"
        );
        assert_eq!(
            store.get("github:1").unwrap_err().code(),
            ErrorCode::SecretStoreUnavailable
        );
        assert_eq!(
            store.list_refs().unwrap_err().code(),
            ErrorCode::SecretStoreUnavailable
        );
    }

    /// The real vault, with a reference of its own.
    #[cfg(windows)]
    #[test]
    fn the_system_vault_round_trips() {
        let reference = format!("test:{}", nexora_core::Id::new());
        let store = Store::system_for("NEXORA-test");
        store.set(&reference, &Secret::new("é-value")).unwrap();
        assert_eq!(store.get(&reference).unwrap().reveal(), "é-value");
        store.delete(&reference).unwrap();
        assert_eq!(
            store.get(&reference).unwrap_err().code(),
            ErrorCode::SecretNotFound
        );
    }
}
