//! The manifest of an extension: who it is, the API it was written for,
//! what it may do and what it adds to the interface.

use std::collections::{BTreeMap, BTreeSet};

use semver::{Version, VersionReq};
use serde::Deserialize;

use crate::permission::Permission;

/// The version of the extension API. It follows `SemVer` on its own, apart
/// from the version of the application.
pub const API_VERSION: Version = Version::new(1, 1, 0);

/// Largest manifest read.
pub const MAX_BYTES: usize = 64 * 1024;
/// Most entries of each kind of contribution.
const MAX_CONTRIBUTIONS: usize = 100;

/// A manifest read and checked.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    /// Address of the schema, for the editors. Not used.
    #[serde(rename = "$schema", default)]
    pub schema: Option<String>,
    /// Identifier: a domain name written backwards, then a name.
    pub id: String,
    /// Name, in English.
    pub name: String,
    /// Its version.
    pub version: Version,
    /// The versions of the extension API it works with.
    pub engine: VersionReq,
    /// One sentence, in English.
    pub description: String,
    /// Who wrote it.
    pub author: String,
    /// SPDX identifier of its licence.
    pub license: String,
    /// What it asks for.
    #[serde(default)]
    pub permissions: BTreeSet<Permission>,
    /// What it adds.
    #[serde(default)]
    pub contributes: Contributes,
    /// The names of its pages and commands, by identifier. Not used for the
    /// modules of the application.
    #[serde(default)]
    pub titles: BTreeMap<String, Title>,
    /// When it is started.
    #[serde(default)]
    pub activation_events: Vec<Activation>,
}

/// The name of a page or a command.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Title {
    /// In English.
    pub en: String,
    /// In French.
    #[serde(default)]
    pub fr: Option<String>,
}

impl Title {
    /// The name in `language` (`fr`), or else in English.
    #[must_use]
    pub fn get(&self, language: &str) -> &str {
        match &self.fr {
            Some(fr) if language.starts_with("fr") => fr,
            _ => &self.en,
        }
    }
}

/// What an extension adds to the interface, by identifier.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Contributes {
    /// Commands of the palette, with their shortcuts.
    pub commands: BTreeSet<String>,
    /// Widgets of the dashboard.
    pub widgets: BTreeSet<String>,
    /// Pages of the sidebar and tabs of the projects (`project.<tab>`).
    pub views: BTreeSet<String>,
    /// Kinds of results of the search.
    pub search_providers: BTreeSet<String>,
    /// Entries of the status bar.
    pub status_bar_items: BTreeSet<String>,
    /// Sections of the settings.
    pub settings: BTreeSet<String>,
}

/// A place of the interface an extension can add to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Point {
    /// A command.
    Command,
    /// A widget of the dashboard.
    Widget,
    /// A page, or a tab of the projects.
    View,
    /// A kind of results of the search.
    SearchProvider,
    /// An entry of the status bar.
    StatusBarItem,
    /// A section of the settings.
    Settings,
}

impl Point {
    /// Every point.
    pub const ALL: [Point; 6] = [
        Point::View,
        Point::Command,
        Point::Widget,
        Point::SearchProvider,
        Point::StatusBarItem,
        Point::Settings,
    ];
}

impl Contributes {
    /// The identifiers added at `point`.
    #[must_use]
    pub const fn at(&self, point: Point) -> &BTreeSet<String> {
        match point {
            Point::Command => &self.commands,
            Point::Widget => &self.widgets,
            Point::View => &self.views,
            Point::SearchProvider => &self.search_providers,
            Point::StatusBarItem => &self.status_bar_items,
            Point::Settings => &self.settings,
        }
    }
}

/// When an extension starts.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub enum Activation {
    /// With the application.
    Startup,
    /// When a page or a tab is opened (`onView:<id>`).
    View(String),
    /// When a command runs (`onCommand:<id>`).
    Command(String),
}

impl TryFrom<String> for Activation {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        if text == "onStartup" {
            return Ok(Activation::Startup);
        }
        match text.split_once(':') {
            Some(("onView", id)) if is_name(id) => Ok(Activation::View(id.to_string())),
            Some(("onCommand", id)) if is_name(id) => Ok(Activation::Command(id.to_string())),
            _ => Err("unknown activation event"),
        }
    }
}

/// Why a manifest is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invalid {
    /// Larger than [`MAX_BYTES`].
    TooLarge,
    /// Not the JSON of a manifest: where, and what is wrong.
    Format {
        /// Line, from 1.
        line: usize,
        /// The message of the reader (for the logs).
        reason: String,
    },
    /// A field with a value that is not accepted.
    Field(&'static str),
}

impl Manifest {
    /// Reads and checks a manifest.
    ///
    /// # Errors
    ///
    /// [`Invalid`]: too large, unreadable, an unknown field or permission,
    /// or a value out of its rules.
    pub fn parse(text: &str) -> Result<Self, Invalid> {
        if text.len() > MAX_BYTES {
            return Err(Invalid::TooLarge);
        }
        let manifest: Manifest = serde_json::from_str(text).map_err(|e| Invalid::Format {
            line: e.line(),
            reason: e.to_string(),
        })?;
        manifest.check()?;
        Ok(manifest)
    }

    fn check(&self) -> Result<(), Invalid> {
        let line = |s: &str, max: usize| {
            !s.trim().is_empty() && s.chars().count() <= max && !s.chars().any(unreadable)
        };
        let fields = [
            ("id", is_id(&self.id)),
            ("name", line(&self.name, 60)),
            ("description", line(&self.description, 200)),
            ("author", line(&self.author, 100)),
            ("license", line(&self.license, 60)),
            (
                "titles",
                self.titles.len() <= MAX_CONTRIBUTIONS
                    && self.titles.iter().all(|(id, title)| {
                        is_name(id) && line(&title.en, 60) && title.fr.as_deref().is_none_or(|t| line(t, 60))
                    }),
            ),
            (
                "contributes",
                Point::ALL.into_iter().all(|p| {
                    let ids = self.contributes.at(p);
                    ids.len() <= MAX_CONTRIBUTIONS && ids.iter().all(|id| is_name(id))
                }),
            ),
        ];
        match fields.into_iter().find(|(_, ok)| !ok) {
            Some((name, _)) => Err(Invalid::Field(name)),
            None => Ok(()),
        }
    }

    /// Whether it works with this version of the API.
    #[must_use]
    pub fn compatible(&self) -> bool {
        self.engine.matches(&API_VERSION)
    }
}

/// A character that is not seen, or that reorders the text around it.
const fn unreadable(c: char) -> bool {
    c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
}

/// A domain written backwards: `com.example.name`, two dots at least.
fn is_id(s: &str) -> bool {
    s.len() <= 100
        && s.split('.').count() >= 3
        && s.split('.').all(|part| {
            part.starts_with(|c: char| c.is_ascii_lowercase())
                && !part.ends_with('-')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

/// An identifier of a contribution: letters, digits, dots and dashes.
fn is_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s.starts_with(|c: char| c.is_ascii_alphabetic())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn valid() -> Value {
        json!({
            "id": "com.example.hello",
            "name": "Hello",
            "version": "1.2.3",
            "engine": "^1.0",
            "description": "Says hello.",
            "author": "Example",
            "license": "MIT",
            "permissions": ["projects:read"],
            "contributes": { "commands": ["hello.say"] },
            "activationEvents": ["onStartup", "onCommand:hello.say", "onView:hello"]
        })
    }

    fn with(field: &str, value: Value) -> Result<Manifest, Invalid> {
        let mut manifest = valid();
        manifest[field] = value;
        Manifest::parse(&manifest.to_string())
    }

    #[test]
    fn a_manifest_is_read() {
        let m = Manifest::parse(&valid().to_string()).unwrap();
        assert_eq!(m.version, Version::new(1, 2, 3));
        assert!(m.permissions.contains(&Permission::ProjectsRead));
        assert!(m.contributes.at(Point::Command).contains("hello.say"));
        assert!(m.contributes.at(Point::Widget).is_empty());
        assert_eq!(m.activation_events.len(), 3);
        assert!(m.compatible());
    }

    #[test]
    fn the_api_version_decides_the_compatibility() {
        for (engine, works) in [("1", true), (">=1.0, <2", true), ("^2.0", false), ("^1.2", false)] {
            assert_eq!(
                with("engine", json!(engine)).unwrap().compatible(),
                works,
                "{engine}"
            );
        }
    }

    #[test]
    fn a_wrong_manifest_is_refused() {
        for (field, value) in [
            ("id", json!("hello")),
            ("id", json!("com.example.Hello")),
            ("id", json!("com..hello")),
            ("id", json!("../../hello.a.b")),
            ("name", json!(" ")),
            ("name", json!("a\nb")),
            ("name", json!("a\u{202e}b")),
            ("titles", json!({ "hello.say": { "en": "" } })),
            ("titles", json!({ "../x": { "en": "X" } })),
            ("description", json!("x".repeat(201))),
            ("contributes", json!({ "commands": ["../x"] })),
        ] {
            assert_eq!(with(field, value.clone()), Err(Invalid::Field(field)), "{value}");
        }
        for (field, value) in [
            ("version", json!("1.2")),
            ("engine", json!("latest")),
            ("permissions", json!(["everything"])),
            ("contributes", json!({ "secrets": ["x"] })),
            ("activationEvents", json!(["always"])),
            ("unknown", json!(1)),
        ] {
            assert!(
                matches!(with(field, value), Err(Invalid::Format { .. })),
                "{field}"
            );
        }
        let mut missing = valid();
        missing.as_object_mut().unwrap().remove("engine");
        assert!(Manifest::parse(&missing.to_string()).is_err());
        assert_eq!(
            Manifest::parse(&" ".repeat(MAX_BYTES + 1)),
            Err(Invalid::TooLarge)
        );
    }

    /// The published schema and the reader accept the same fields.
    #[test]
    fn the_schema_matches_the_reader() {
        let schema: Value = serde_json::from_str(include_str!("../schema/manifest.schema.json")).unwrap();
        let mut fields: Vec<&String> = schema["properties"].as_object().unwrap().keys().collect();
        fields.sort();
        assert_eq!(
            fields,
            [
                "$schema",
                "activationEvents",
                "author",
                "contributes",
                "description",
                "engine",
                "id",
                "license",
                "name",
                "permissions",
                "titles",
                "version"
            ]
        );
        for field in fields {
            let accepted = with(
                field,
                valid()
                    .get(field)
                    .cloned()
                    .unwrap_or_else(|| match field.as_str() {
                        "titles" => json!({ "hello.say": { "en": "Say hello" } }),
                        _ => json!("x"),
                    }),
            );
            assert!(accepted.is_ok(), "{field}: {accepted:?}");
        }
        for name in schema["properties"]["contributes"]["properties"]
            .as_object()
            .unwrap()
            .keys()
        {
            assert!(with("contributes", json!({ name: ["a"] })).is_ok(), "{name}");
        }
        let names: Vec<&str> = schema["properties"]["permissions"]["items"]["anyOf"][0]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let known = Permission::FIXED.map(|p| p.kind());
        assert_eq!(names, known);
        for required in schema["required"].as_array().unwrap() {
            let mut manifest = valid();
            manifest
                .as_object_mut()
                .unwrap()
                .remove(required.as_str().unwrap());
            assert!(Manifest::parse(&manifest.to_string()).is_err(), "{required}");
        }
    }
}
