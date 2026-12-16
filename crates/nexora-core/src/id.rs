//! Time-ordered unique identifiers (`UUIDv7`), stored as `TEXT` in the database.

use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{AppError, ErrorCode};

/// A `UUIDv7` identifier in canonical form, or empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct Id(String);

impl Id {
    /// A new identifier; identifiers sort by creation time.
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::now_v7().to_string())
    }

    /// Validates `text` and returns it in canonical form.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field` = `id`) if `text` is not a UUID.
    pub fn parse(text: &str) -> Result<Self, AppError> {
        Uuid::parse_str(text).map(|u| Self(u.to_string())).map_err(|e| {
            AppError::new(ErrorCode::InvalidArgument)
                .param("field", "id")
                .with_cause(e)
        })
    }

    /// The canonical text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether the identifier is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Accepts only valid identifiers or the empty string.
impl<'de> Deserialize<'de> for Id {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        if text.is_empty() {
            return Ok(Self::default());
        }
        Self::parse(&text).map_err(|_| serde::de::Error::custom("invalid identifier"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_canonical_and_ordered() {
        let a = Id::new();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let b = Id::new();
        assert!(a < b, "UUIDv7 sort by time");
        assert_eq!(Id::parse(&a.as_str().to_uppercase()).unwrap(), a);
        assert_eq!(
            Id::parse("not-an-id").unwrap_err().code(),
            ErrorCode::InvalidArgument
        );
    }

    #[test]
    fn json_accepts_valid_or_empty_identifiers() {
        let id = Id::new();
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(serde_json::from_str::<Id>(&json).unwrap(), id);
        assert!(serde_json::from_str::<Id>("\"\"").unwrap().is_empty());
        assert!(serde_json::from_str::<Id>("\"x\"").is_err());
    }
}
