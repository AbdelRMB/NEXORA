//! Translations in the interface: the catalogue of the active language is a
//! GPUI global; views and components turn a [`Text`] into a string with
//! [`text`], and format numbers, sizes and dates with [`Format`].
//!
//! Changing the language replaces the catalogue and redraws every window: no
//! restart is needed.

use std::sync::{Arc, OnceLock};

use gpui::{App, Global, SharedString};
use nexora_i18n::{Catalog, Lang, Msg, Text, format, visible};

/// Whether the times of the last hour are all "now".
static STILL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Shows the times of the last hour as "now", so that a screen looks the
/// same at every run of a test.
pub fn keep_times_still() {
    STILL.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// The catalogue of the active language and the local time zone.
#[derive(Clone, Debug)]
pub struct Translations {
    catalog: Arc<Catalog>,
    utc_offset_minutes: i32,
}

impl Global for Translations {}

impl Translations {
    /// The catalogue of `lang`, dates shown `utc_offset_minutes` east of UTC.
    #[must_use]
    pub fn new(lang: Lang, utc_offset_minutes: i32) -> Self {
        Self {
            catalog: Arc::new(Catalog::new(lang)),
            utc_offset_minutes,
        }
    }

    /// The catalogue.
    #[must_use]
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }
}

/// English, for a context where no language was installed (tests, early errors).
fn english() -> &'static Translations {
    static ENGLISH: OnceLock<Translations> = OnceLock::new();
    ENGLISH.get_or_init(|| Translations::new(Lang::En, 0))
}

/// The active translations.
#[must_use]
pub fn translations(cx: &App) -> &Translations {
    cx.try_global::<Translations>().unwrap_or_else(|| english())
}

/// Installs the translations of `lang`, or switches to them: every window is
/// redrawn in the new language. Nothing happens if `lang` is already active.
pub fn set_language(lang: Lang, cx: &mut App) {
    if cx
        .try_global::<Translations>()
        .is_some_and(|t| t.catalog.lang() == lang)
    {
        return;
    }
    let offset = nexora_platform::locale::utc_offset_minutes();
    cx.set_global(Translations::new(lang, offset));
    cx.refresh_windows();
}

/// The active language.
#[must_use]
pub fn language(cx: &App) -> Lang {
    translations(cx).catalog.lang()
}

/// A visible text in the active language.
#[must_use]
pub fn text(text: &Text, cx: &App) -> SharedString {
    match text {
        Text::Msg(msg) => t(msg, cx),
        Text::Data(value) => SharedString::from(visible(value).into_owned()),
    }
}

/// A message in the active language.
#[must_use]
pub fn t(msg: &Msg, cx: &App) -> SharedString {
    let text = translations(cx).catalog.format(msg);
    visible(&text).into_owned().into()
}

/// Formats for the active language (see [`nexora_i18n::format`]).
#[derive(Clone, Copy, Debug)]
pub struct Format {
    lang: Lang,
    offset: i32,
}

impl Format {
    /// The formats of the active language.
    #[must_use]
    pub fn of(cx: &App) -> Self {
        let t = translations(cx);
        Self {
            lang: t.catalog.lang(),
            offset: t.utc_offset_minutes,
        }
    }

    /// A number: `1,234.5` / `1 234,5`.
    #[must_use]
    pub fn number(self, value: f64) -> String {
        format::number(value, self.lang)
    }

    /// A size in bytes: `1.5 kB` / `1,5 ko`.
    #[must_use]
    pub fn bytes(self, bytes: u64) -> String {
        format::bytes(bytes, self.lang)
    }

    /// A duration in milliseconds: `1.5 hours` / `1,5 heure`.
    #[must_use]
    pub fn duration(self, millis: f64) -> String {
        format::duration(millis, self.lang)
    }

    /// A time relative to `now`, both in Unix milliseconds: `3 minutes ago`.
    #[must_use]
    pub fn relative(self, at_millis: i64, now_millis: i64) -> String {
        let recent = (now_millis - at_millis).abs() < 3_600_000;
        let now = if recent && STILL.load(std::sync::atomic::Ordering::Relaxed) {
            at_millis
        } else {
            now_millis
        };
        format::relative(at_millis, now, self.lang)
    }

    /// A local date and time: `Dec 17, 2026, 3:04 PM` / `17 déc. 2026, 15:04`.
    #[must_use]
    pub fn date_time(self, at_millis: i64) -> String {
        format::date_time(at_millis, self.offset, self.lang)
    }

    /// The day it is, counted from 1970-01-01.
    #[must_use]
    pub fn today(self) -> i64 {
        let now = nexora_core::clock::unix_millis(std::time::SystemTime::now());
        (now + i64::from(self.offset) * 60_000).div_euclid(86_400_000)
    }

    /// A calendar day (counted from 1970-01-01): `Dec 17, 2026`.
    #[must_use]
    pub fn day(self, days: i64) -> String {
        format::day(days, self.lang)
    }

    /// A calendar day without its year: `Dec 17`.
    #[must_use]
    pub fn day_month(self, days: i64) -> String {
        format::day_month(days, self.lang)
    }

    /// The month of a calendar day: `December 2026`.
    #[must_use]
    pub fn month(self, days: i64) -> String {
        format::month(days, self.lang)
    }

    /// The day of the week of a calendar day, short: `Mon`.
    #[must_use]
    pub fn weekday(self, days: i64) -> &'static str {
        format::weekday(days, self.lang)
    }

    /// A local date: `Dec 17, 2026` / `17 déc. 2026`.
    #[must_use]
    pub fn date(self, at_millis: i64) -> String {
        format::date(at_millis, self.offset, self.lang)
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use nexora_i18n::msg;

    use super::*;

    #[gpui::test]
    fn the_language_switches_without_restart(cx: &mut TestAppContext) {
        cx.update(|cx| {
            assert_eq!(t(&msg!("ui-dialog-close"), cx), "Close", "English without setup");
            set_language(Lang::Fr, cx);
            assert_eq!(t(&msg!("ui-dialog-close"), cx), "Fermer");
            assert_eq!(text(&Text::data("main"), cx), "main");
            assert_eq!(Format::of(cx).bytes(1536), "1,5\u{a0}ko");
            set_language(Lang::En, cx);
            assert_eq!(language(cx), Lang::En);
        });
    }
}
