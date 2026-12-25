//! Interface languages.

/// The languages of the interface: one line each, and a folder
/// `locales/<tag>/`. English comes first: it is the source of the others.
macro_rules! languages {
    ($($(#[$doc:meta])* $variant:ident = $tag:literal, $name:literal, $english:literal;)+) => {
        /// A language of the interface.
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
        pub enum Lang {
            $($(#[$doc])* $variant,)+
            /// Pseudo-localisation (`en-XA`): English, accented, 40 % longer
            /// and wrapped in `⟦ ⟧`, to find untranslated texts and cramped
            /// layouts.
            Pseudo,
        }

        impl Lang {
            /// The languages of the interface, in the order of the language
            /// setting.
            pub const TRANSLATED: &'static [Lang] = &[$(Lang::$variant,)+];

            /// The BCP 47 tag: `en`, `fr`, `en-XA`.
            #[must_use]
            pub const fn tag(self) -> &'static str {
                match self {
                    $(Lang::$variant => $tag,)+
                    Lang::Pseudo => "en-XA",
                }
            }

            /// Its name in its own language, never translated.
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(Lang::$variant => $name,)+
                    Lang::Pseudo => "English",
                }
            }

            /// Its name in English.
            #[must_use]
            pub const fn english_name(self) -> &'static str {
                match self {
                    $(Lang::$variant => $english,)+
                    Lang::Pseudo => "English",
                }
            }

            /// Its catalogue, one source per namespace.
            pub(crate) const fn sources(self) -> &'static [&'static str; 22] {
                match self.base() {
                    $(Lang::$variant => &crate::catalog::catalogue!($tag),)+
                    Lang::Pseudo => &crate::catalog::catalogue!("en"),
                }
            }
        }
    };
}

languages! {
    /// English, the source language and the fallback.
    #[default]
    En = "en", "English", "English";
    /// French.
    Fr = "fr", "Français", "French";
}

impl Lang {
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
            "en-XA" => Lang::Pseudo,
            _ => Self::with_tag(value).unwrap_or_else(|| Lang::from_locale(system_locale)),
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
        Self::with_tag(&primary).unwrap_or_default()
    }

    fn with_tag(tag: &str) -> Option<Lang> {
        Self::TRANSLATED.iter().copied().find(|l| l.tag() == tag)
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
        assert_eq!(Lang::from_setting("system", "zz-ZZ"), Lang::En);
        assert_eq!(Lang::from_setting("", ""), Lang::En);
        assert_eq!(Lang::Pseudo.base(), Lang::En);
        assert_eq!(Lang::Pseudo.tag(), "en-XA");
    }
}
