//! Interface languages.

/// A language of the interface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    /// English, the source language and the fallback.
    #[default]
    En,
    /// French.
    Fr,
    /// Pseudo-localisation (`en-XA`): English, accented, 40 % longer and
    /// wrapped in `⟦ ⟧`, to find untranslated texts and cramped layouts.
    Pseudo,
}

impl Lang {
    /// Every language, in the order of the language setting.
    pub const ALL: [Lang; 3] = [Lang::En, Lang::Fr, Lang::Pseudo];

    /// The BCP 47 tag: `en`, `fr`, `en-XA`.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Fr => "fr",
            Lang::Pseudo => "en-XA",
        }
    }

    /// The language whose catalogue and formats are used (`en` for the
    /// pseudo-localisation).
    #[must_use]
    pub const fn base(self) -> Lang {
        match self {
            Lang::Pseudo => Lang::En,
            other => other,
        }
    }

    /// The language for the `general.language` setting: `en`, `fr`, `en-XA`,
    /// or `system` (and anything else), which follows the language of
    /// Windows (`system_locale`, such as `fr-FR`), English when unknown.
    #[must_use]
    pub fn from_setting(value: &str, system_locale: &str) -> Lang {
        match value {
            "en" => Lang::En,
            "fr" => Lang::Fr,
            "en-XA" => Lang::Pseudo,
            _ => Lang::from_locale(system_locale),
        }
    }

    /// The closest language for a locale such as `fr-CA`; English otherwise.
    #[must_use]
    pub fn from_locale(locale: &str) -> Lang {
        let primary = locale
            .split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if primary == "fr" { Lang::Fr } else { Lang::En }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_picks_a_language_or_follows_windows() {
        assert_eq!(Lang::from_setting("fr", "en-US"), Lang::Fr);
        assert_eq!(Lang::from_setting("en", "fr-FR"), Lang::En);
        assert_eq!(Lang::from_setting("en-XA", "fr-FR"), Lang::Pseudo);
        assert_eq!(Lang::from_setting("system", "fr-CA"), Lang::Fr);
        assert_eq!(Lang::from_setting("system", "fr_BE"), Lang::Fr);
        assert_eq!(Lang::from_setting("system", "de-DE"), Lang::En);
        assert_eq!(Lang::from_setting("", ""), Lang::En);
        assert_eq!(Lang::Pseudo.base(), Lang::En);
        assert_eq!(Lang::Pseudo.tag(), "en-XA");
    }
}
