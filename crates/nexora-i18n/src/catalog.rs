//! The embedded Fluent catalogues of one language, with the English
//! catalogue as fallback.

use std::collections::HashSet;
use std::fmt;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

use crate::format;
use crate::{Arg, Lang, Msg, pseudo};

/// The namespaces, one `.ftl` file each, in every language.
pub const NAMESPACES: [&str; 23] = [
    "commands",
    "common",
    "databases",
    "dev",
    "discovery",
    "docker",
    "forges",
    "kubernetes",
    "git",
    "github",
    "notifications",
    "projects",
    "settings",
    "shell",
    "sync",
    "tasks",
    "notes",
    "requests",
    "snippets",
    "files",
    "terminal",
    "ui",
    "views",
];

macro_rules! catalogue {
    ($lang:literal) => {
        [
            include_str!(concat!("../locales/", $lang, "/commands.ftl")),
            include_str!(concat!("../locales/", $lang, "/common.ftl")),
            include_str!(concat!("../locales/", $lang, "/databases.ftl")),
            include_str!(concat!("../locales/", $lang, "/dev.ftl")),
            include_str!(concat!("../locales/", $lang, "/discovery.ftl")),
            include_str!(concat!("../locales/", $lang, "/docker.ftl")),
            include_str!(concat!("../locales/", $lang, "/forges.ftl")),
            include_str!(concat!("../locales/", $lang, "/kubernetes.ftl")),
            include_str!(concat!("../locales/", $lang, "/git.ftl")),
            include_str!(concat!("../locales/", $lang, "/github.ftl")),
            include_str!(concat!("../locales/", $lang, "/notifications.ftl")),
            include_str!(concat!("../locales/", $lang, "/projects.ftl")),
            include_str!(concat!("../locales/", $lang, "/settings.ftl")),
            include_str!(concat!("../locales/", $lang, "/shell.ftl")),
            include_str!(concat!("../locales/", $lang, "/sync.ftl")),
            include_str!(concat!("../locales/", $lang, "/tasks.ftl")),
            include_str!(concat!("../locales/", $lang, "/notes.ftl")),
            include_str!(concat!("../locales/", $lang, "/requests.ftl")),
            include_str!(concat!("../locales/", $lang, "/snippets.ftl")),
            include_str!(concat!("../locales/", $lang, "/files.ftl")),
            include_str!(concat!("../locales/", $lang, "/terminal.ftl")),
            include_str!(concat!("../locales/", $lang, "/ui.ftl")),
            include_str!(concat!("../locales/", $lang, "/views.ftl")),
        ]
    };
}

pub(crate) use catalogue;

type Bundle = FluentBundle<FluentResource>;

/// The messages of a language, ready to format. Cheap to share; build one
/// per language change.
pub struct Catalog {
    lang: Lang,
    primary: Bundle,
    /// English, for the keys a translation lacks.
    fallback: Option<Bundle>,
    problems: Vec<String>,
}

impl fmt::Debug for Catalog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Catalog")
            .field("lang", &self.lang)
            .finish_non_exhaustive()
    }
}

fn number_en<M>(value: &FluentValue, _: &M) -> Option<String> {
    match value {
        FluentValue::Number(n) => Some(format::number(n.value, Lang::En)),
        _ => None,
    }
}

fn number_fr<M>(value: &FluentValue, _: &M) -> Option<String> {
    match value {
        FluentValue::Number(n) => Some(format::number(n.value, Lang::Fr)),
        _ => None,
    }
}

fn bundle(lang: Lang, problems: &mut Vec<String>) -> Bundle {
    let tag: LanguageIdentifier = lang.tag().parse().unwrap_or_default();
    let mut bundle = Bundle::new_concurrent(vec![tag]);
    // No Unicode isolation marks around arguments: the interface is left to right.
    bundle.set_use_isolating(false);
    bundle.set_formatter(Some(if lang.base() == Lang::Fr {
        number_fr
    } else {
        number_en
    }));
    for (ns, source) in NAMESPACES.iter().zip(lang.sources()) {
        let resource = match FluentResource::try_new((*source).to_string()) {
            Ok(r) => r,
            Err((r, errors)) => {
                problems.extend(errors.iter().map(|e| format!("{}/{ns}.ftl: {e:?}", lang.tag())));
                r
            }
        };
        if let Err(errors) = bundle.add_resource(resource) {
            problems.extend(errors.iter().map(|e| format!("{}/{ns}.ftl: {e:?}", lang.tag())));
        }
    }
    bundle
}

/// The messages of a language: the names at the start of the lines.
fn names(lang: Lang) -> HashSet<&'static str> {
    lang.sources()
        .iter()
        .flat_map(|source| source.lines())
        .filter(|line| line.starts_with(|c: char| c.is_ascii_alphabetic()))
        .filter_map(|line| line.split_once('=').map(|(name, _)| name.trim_end()))
        .collect()
}

/// How much of the interface `lang` translates, in percent; 100 only when
/// nothing is missing. The rest is shown in English.
#[must_use]
pub fn completeness(lang: Lang) -> u8 {
    if lang.base() == Lang::En {
        return 100;
    }
    let (source, translated) = (names(Lang::En), names(lang));
    let done = source.intersection(&translated).count();
    u8::try_from(done * 100 / source.len().max(1)).unwrap_or(100)
}

impl Catalog {
    /// The catalogue of `lang`.
    #[must_use]
    pub fn new(lang: Lang) -> Self {
        let mut problems = Vec::new();
        let primary = bundle(lang, &mut problems);
        let fallback = (lang.base() != Lang::En).then(|| bundle(Lang::En, &mut problems));
        Self {
            lang,
            primary,
            fallback,
            problems,
        }
    }

    /// The language.
    #[must_use]
    pub fn lang(&self) -> Lang {
        self.lang
    }

    /// Syntax errors and duplicate keys found while loading (none in a
    /// correct build: checked by the tests).
    #[must_use]
    pub fn problems(&self) -> &[String] {
        &self.problems
    }

    /// Whether `key` exists in this language (without the fallback).
    #[must_use]
    pub fn has(&self, key: &str) -> bool {
        self.primary.has_message(key)
    }

    /// The text of `msg`. A key missing from the language falls back to
    /// English; a key missing everywhere is shown as is, so that it is seen.
    #[must_use]
    pub fn format(&self, msg: &Msg) -> String {
        let mut args = FluentArgs::new();
        for (name, value) in msg.args() {
            match value {
                Arg::Text(text) => args.set(name.to_string(), FluentValue::from(text.clone())),
                Arg::Number(n) => args.set(name.to_string(), FluentValue::from(*n)),
            }
        }
        let text = std::iter::once(&self.primary)
            .chain(self.fallback.as_ref())
            .find_map(|bundle| {
                let pattern = bundle.get_message(msg.key())?.value()?;
                let mut errors = Vec::new();
                Some(
                    bundle
                        .format_pattern(pattern, Some(&args), &mut errors)
                        .into_owned(),
                )
            })
            .unwrap_or_else(|| msg.key().to_string());
        if self.lang == Lang::Pseudo {
            pseudo::localize(&text)
        } else {
            text
        }
    }
}

#[cfg(test)]
mod tests {
    use nexora_core::{AppError, ErrorCode};

    use super::*;
    use crate::msg;

    #[test]
    fn every_catalogue_loads_without_error() {
        for lang in Lang::TRANSLATED.iter().copied().chain([Lang::Pseudo]) {
            let catalog = Catalog::new(lang);
            assert!(
                catalog.problems().is_empty(),
                "{lang:?}: {:?}",
                catalog.problems()
            );
        }
    }

    #[test]
    fn english_and_french_are_complete() {
        assert_eq!((completeness(Lang::En), completeness(Lang::Fr)), (100, 100));
        assert_eq!(completeness(Lang::Pseudo), 100);
        let catalog = Catalog::new(Lang::En);
        let names = names(Lang::En);
        assert!(names.len() > 1000 && names.iter().all(|n| catalog.has(n)));
    }

    #[test]
    fn messages_are_translated_with_their_arguments() {
        let (en, fr) = (Catalog::new(Lang::En), Catalog::new(Lang::Fr));
        assert_eq!(en.format(&msg!("ui-dialog-close")), "Close");
        assert_eq!(fr.format(&msg!("ui-dialog-close")), "Fermer");
        assert_eq!(
            en.format(&msg!("ui-tabs-close", label = "main.rs")),
            "Close main.rs"
        );
    }

    #[test]
    fn plurals_follow_the_rules_of_each_language() {
        let (en, fr) = (Catalog::new(Lang::En), Catalog::new(Lang::Fr));
        let en_n = |n: f64| {
            en.format(&msg!(
                "common-errors-GIT_BRANCH_NOT_MERGED",
                commits = n,
                branch = "b"
            ))
        };
        let fr_n = |n: f64| {
            fr.format(&msg!(
                "common-errors-GIT_BRANCH_NOT_MERGED",
                commits = n,
                branch = "b"
            ))
        };
        assert_eq!(en_n(1.0), "1 commit of b exists nowhere else.");
        assert_eq!(en_n(2.0), "2 commits of b exist nowhere else.");
        assert_eq!(fr_n(1.0), "1 commit de b n'existe nulle part ailleurs.");
        assert_eq!(
            fr_n(0.0),
            "0 commit de b n'existe nulle part ailleurs.",
            "0 is singular in French"
        );
        // Large numbers are grouped for the language.
        assert_eq!(en_n(1234.0), "1,234 commits of b exist nowhere else.");
        assert_eq!(
            fr_n(1234.0),
            "1\u{202f}234 commits de b n'existent nulle part ailleurs."
        );
    }

    #[test]
    fn exact_values_win_over_plural_categories() {
        let en = Catalog::new(Lang::En);
        let text = en.format(&msg!("discovery-tags-deleteConsequence", count = 0));
        assert_eq!(text, "No project has it.");
        assert_eq!(
            en.format(&msg!("discovery-tags-deleteConsequence", count = 1)),
            "It is removed from 1 project."
        );
    }

    #[test]
    fn a_missing_translation_falls_back_to_english_then_to_the_key() {
        let fr = Catalog::new(Lang::Fr);
        assert_eq!(fr.format(&Msg::dynamic("nope-", "x")), "nope-x");
        assert!(fr.has("ui-dialog-close"));
    }

    #[test]
    fn every_error_code_has_a_message_in_every_language() {
        for lang in [Lang::En, Lang::Fr] {
            let catalog = Catalog::new(lang);
            for code in ErrorCode::ALL {
                let msg = Msg::error(&AppError::new(*code));
                assert!(catalog.has(msg.key()), "{lang:?}: {}", msg.key());
            }
        }
    }

    #[test]
    fn the_pseudo_language_wraps_english() {
        let text = Catalog::new(Lang::Pseudo).format(&msg!("ui-dialog-close"));
        assert!(text.starts_with("⟦Çļóšé"), "{text}");
        assert!(text.ends_with('⟧'));
    }
}
