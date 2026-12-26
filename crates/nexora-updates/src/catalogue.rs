//! The catalogue of extensions: `extensions.json` on the update server,
//! signed like the manifest of an update, and the `.dwx` files next to it.
//! `community.json`: those accepted on the site, signed by its own key.

use std::collections::{BTreeMap, BTreeSet};

use nexora_core::{AppError, ErrorCode};
use serde::{Deserialize, Serialize};

use crate::manifest::{Installer, Notes, PublicKey, SecretKey, is_sha256, plain_name, seal, unseal};

/// Name of the catalogue on the server.
pub const FILE: &str = "extensions.json";
/// Name of the catalogue of the extensions accepted on the site.
pub const COMMUNITY_FILE: &str = "community.json";
/// Identifiers kept for the extensions of NEXORA.
const OWN: [&str; 2] = ["app.nexora.", "com.nexora."];
/// Largest catalogue read.
pub const MAX_CATALOGUE: u64 = 1024 * 1024;
/// Largest extension.
pub const MAX_EXTENSION: u64 = 8 * 1024 * 1024;
/// Most extensions listed.
const MAX_LISTED: usize = 1_000;
/// Longest text of an entry.
const MAX_TEXT: usize = 500;

fn invalid(reason: &str) -> AppError {
    AppError::new(ErrorCode::UpdateInvalid).param("reason", reason)
}

/// What the signed text is: a manifest of update is never read as a
/// catalogue, nor the other way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Extensions,
}

/// What the accounts of the site think of an extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rating {
    /// Average, in tenths of a star: 10 to 50.
    pub tenths: u32,
    /// How many accounts gave one.
    pub count: u32,
}

impl Rating {
    fn valid(self) -> bool {
        (10..=50).contains(&self.tenths) && self.count > 0
    }

    /// The average, 1 to 5.
    #[must_use]
    pub fn average(self) -> f64 {
        f64::from(self.tenths) / 10.0
    }
}

/// The ratings, by identifier of extension.
pub type Ratings = BTreeMap<String, Rating>;

/// An extension that can be installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    /// Its identifier.
    pub id: String,
    /// Its name.
    pub name: Notes,
    /// Its version.
    pub version: String,
    /// The versions of the interface of extensions it accepts.
    pub engine: String,
    /// Its author.
    pub author: String,
    /// What it does.
    pub description: Notes,
    /// The permissions it asks for.
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Its file, next to the catalogue.
    pub file: Installer,
    /// What the accounts of the site think of it; set by [`merge`].
    #[serde(skip)]
    pub rating: Option<Rating>,
}

impl Listed {
    /// Whether this version of the application can run it; `api`: the
    /// version of its interface of extensions.
    #[must_use]
    pub fn accepts(&self, api: &str) -> bool {
        match (
            semver::VersionReq::parse(&self.engine),
            semver::Version::parse(api),
        ) {
            (Ok(engine), Ok(api)) => engine.matches(&api),
            _ => false,
        }
    }

    fn valid(&self) -> Result<(), AppError> {
        let texts = [&self.name.en, &self.author, &self.description.en];
        let short = |t: &&String| !t.trim().is_empty() && t.chars().count() <= MAX_TEXT;
        if self.id.is_empty() || self.id.len() > 100 || !texts.iter().all(short) {
            return Err(invalid("payload"));
        }
        let french = [&self.name.fr, &self.description.fr];
        if french.iter().any(|t| t.chars().count() > MAX_TEXT) {
            return Err(invalid("payload"));
        }
        if semver::Version::parse(&self.version).is_err() || semver::VersionReq::parse(&self.engine).is_err()
        {
            return Err(invalid("version"));
        }
        if !plain_name(&self.file.file, ".dwx") || self.file.size == 0 || self.file.size > MAX_EXTENSION {
            return Err(invalid("file"));
        }
        if !is_sha256(&self.file.sha256) {
            return Err(invalid("sha256"));
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Catalogue {
    kind: Kind,
    extensions: Vec<Listed>,
    /// Only in that of the site, for the extensions of NEXORA too.
    #[serde(default, skip_serializing_if = "Ratings::is_empty")]
    ratings: Ratings,
}

fn validate(list: &[Listed]) -> Result<(), AppError> {
    let ids: BTreeSet<&str> = list.iter().map(|e| e.id.as_str()).collect();
    if list.len() > MAX_LISTED || ids.len() != list.len() {
        return Err(invalid("payload"));
    }
    list.iter().try_for_each(Listed::valid)
}

/// The signed catalogue of `extensions`.
///
/// # Errors
///
/// `UPDATE_INVALID` when an entry is not valid.
pub fn sign(extensions: Vec<Listed>, key: &SecretKey) -> Result<String, AppError> {
    sign_rated(extensions, Ratings::new(), key)
}

/// The signed catalogue of the site, with the ratings.
///
/// # Errors
///
/// Those of [`sign`].
pub fn sign_rated(extensions: Vec<Listed>, ratings: Ratings, key: &SecretKey) -> Result<String, AppError> {
    validate(&extensions)?;
    let catalogue = Catalogue {
        kind: Kind::Extensions,
        extensions,
        ratings,
    };
    seal(
        serde_json::to_string_pretty(&catalogue).map_err(|_| invalid("payload"))?,
        key,
    )
}

/// The extensions of a catalogue, once its signature and content are
/// checked.
///
/// # Errors
///
/// `UPDATE_INVALID`, as [`manifest::open`](crate::manifest::open).
pub fn open(bytes: &[u8], key: &PublicKey) -> Result<Vec<Listed>, AppError> {
    open_rated(bytes, key).map(|(extensions, _)| extensions)
}

/// The extensions of the catalogue of the site, with the ratings. A rating
/// out of the rules is left out.
///
/// # Errors
///
/// Those of [`open`].
pub fn open_rated(bytes: &[u8], key: &PublicKey) -> Result<(Vec<Listed>, Ratings), AppError> {
    let payload = unseal(bytes, MAX_CATALOGUE, key)?;
    let mut catalogue: Catalogue = serde_json::from_str(&payload).map_err(|_| invalid("payload"))?;
    validate(&catalogue.extensions)?;
    catalogue.ratings.retain(|_, r| r.valid());
    Ok((catalogue.extensions, catalogue.ratings))
}

/// The extensions of NEXORA, then those accepted on the site: the key of
/// the site cannot speak for NEXORA. Each one gets its rating.
#[must_use]
pub fn merge(own: Vec<Listed>, community: Vec<Listed>, ratings: &Ratings) -> Vec<Listed> {
    let mut all = own;
    for entry in community {
        if !OWN.iter().any(|o| entry.id.starts_with(o)) && !all.iter().any(|e| e.id == entry.id) {
            all.push(entry);
        }
    }
    for entry in &mut all {
        entry.rating = ratings.get(&entry.id).copied();
    }
    all
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    fn listed(id: &str) -> Listed {
        Listed {
            id: id.into(),
            name: Notes {
                en: "Tool".into(),
                fr: String::new(),
            },
            version: "1.0.0".into(),
            engine: "^1.1".into(),
            author: "Example".into(),
            description: Notes {
                en: "A tool.".into(),
                fr: String::new(),
            },
            permissions: vec!["projects:read".into()],
            file: Installer {
                file: format!("{id}-1.0.0.dwx"),
                size: 10,
                sha256: "a".repeat(64),
            },
            rating: None,
        }
    }

    #[test]
    fn only_what_was_signed_opens() {
        let key = SecretKey::from_bytes(&[3; 32]);
        let list = vec![listed("com.example.a"), listed("com.example.b")];
        let signed = sign(list.clone(), &key).unwrap();
        assert_eq!(open(signed.as_bytes(), &key.public_key()).unwrap(), list);
        let other = SecretKey::from_bytes(&[4; 32]).public_key();
        assert!(open(signed.as_bytes(), &other).is_err());
        let changed = signed.replace("Tool", "Evil");
        assert!(open(changed.as_bytes(), &key.public_key()).is_err());
        // Signed too, but not a manifest of update.
        assert!(crate::manifest::open(signed.as_bytes(), &key.public_key()).is_err());
    }

    #[test]
    fn an_entry_out_of_the_rules_is_refused() {
        let key = SecretKey::from_bytes(&[3; 32]);
        assert!(sign(vec![listed("a"), listed("a")], &key).is_err(), "twice");
        let bad: [fn(&mut Listed); 6] = [
            |e| e.file.file = "../a.dwx".into(),
            |e| e.file.file = "a.exe".into(),
            |e| e.file.size = MAX_EXTENSION + 1,
            |e| e.file.sha256 = "A".repeat(64),
            |e| e.version = "one".into(),
            |e| e.name.en = " ".into(),
        ];
        for change in bad {
            let mut entry = listed("com.example.a");
            change(&mut entry);
            assert!(sign(vec![entry], &key).is_err());
        }
    }

    #[test]
    fn the_site_cannot_speak_for_nexora() {
        let own = vec![listed("app.nexora.todos"), listed("com.example.a")];
        let mut false_one = listed("com.example.a");
        false_one.version = "9.0.0".into();
        let site = vec![
            false_one,
            listed("app.nexora.new"),
            listed("com.nexora.git"),
            listed("com.example.b"),
        ];
        let rating = Rating { tenths: 45, count: 2 };
        let ratings = Ratings::from([("app.nexora.todos".into(), rating)]);
        let all = merge(own, site, &ratings);
        assert_eq!(all[0].rating, Some(rating));
        assert_eq!(all[1].rating, None);
        let ids: Vec<&str> = all.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["app.nexora.todos", "com.example.a", "com.example.b"]);
        assert_eq!(all[1].version, "1.0.0");
    }

    #[test]
    fn the_ratings_of_the_site_are_read_and_checked() {
        let key = SecretKey::from_bytes(&[3; 32]);
        let rating = |tenths, count| Rating { tenths, count };
        let given = Ratings::from([
            ("com.example.a".into(), rating(45, 2)),
            ("com.example.b".into(), rating(51, 2)),
            ("com.example.c".into(), rating(40, 0)),
        ]);
        let signed = sign_rated(Vec::new(), given, &key).unwrap();
        let (_, ratings) = open_rated(signed.as_bytes(), &key.public_key()).unwrap();
        assert_eq!(ratings.keys().collect::<Vec<_>>(), ["com.example.a"]);
        assert!((ratings["com.example.a"].average() - 4.5).abs() < f64::EPSILON);
    }

    #[test]
    fn an_engine_says_which_version_runs_it() {
        assert!(listed("a").accepts("1.1.0"));
        assert!(!listed("a").accepts("1.0.0"));
        assert!(!listed("a").accepts("2.0.0"));
    }
}
