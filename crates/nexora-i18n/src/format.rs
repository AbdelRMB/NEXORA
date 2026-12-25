//! Numbers, sizes, durations and dates for each language, written like
//! `Intl` writes them in a browser.
//!
//! French uses a narrow no-break space (U+202F) to group thousands and a
//! no-break space (U+00A0) between a number and its unit.

use crate::Lang;

/// Narrow no-break space: thousands separator in French.
const NNBSP: char = '\u{202f}';
/// No-break space: between a number and its unit in French.
const NBSP: char = '\u{a0}';

/// A number with at most three decimals, grouped: `1,234.5` or `1 234,5`.
#[must_use]
pub fn number(value: f64, lang: Lang) -> String {
    number_with(value, lang, 3)
}

/// A number with at most `max_fraction` decimals (trailing zeros removed).
#[must_use]
pub fn number_with(value: f64, lang: Lang, max_fraction: usize) -> String {
    if !value.is_finite() {
        return if value.is_nan() {
            "NaN".into()
        } else if value > 0.0 {
            "∞".into()
        } else {
            "-∞".into()
        };
    }
    let (group, decimal) = match lang.base() {
        Lang::Fr => (NNBSP, ','),
        _ => (',', '.'),
    };
    let fixed = format!("{:.*}", max_fraction, value.abs());
    let (int, frac) = fixed.split_once('.').unwrap_or((&fixed, ""));
    let frac = frac.trim_end_matches('0');
    let mut out = String::new();
    let negative = value < 0.0 && (int != "0" || !frac.is_empty());
    if negative {
        out.push('-');
    }
    let digits = int.len();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (digits - i) % 3 == 0 {
            out.push(group);
        }
        out.push(c);
    }
    if !frac.is_empty() {
        out.push(decimal);
        out.push_str(frac);
    }
    out
}

fn unit_space(lang: Lang) -> char {
    if lang.base() == Lang::Fr { NBSP } else { ' ' }
}

/// A size in bytes with the largest unit that keeps the value at 1 or more
/// (base 1024): `512 byte`, `1.5 kB` / `512 o`, `1,5 ko`.
#[must_use]
pub fn bytes(bytes: u64, lang: Lang) -> String {
    const EN: [&str; 5] = ["byte", "kB", "MB", "GB", "TB"];
    const FR: [&str; 5] = ["o", "ko", "Mo", "Go", "To"];
    let units = if lang.base() == Lang::Fr { FR } else { EN };
    // Sizes shown to people are far below 2^53.
    #[allow(clippy::cast_precision_loss)]
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    let max_fraction = usize::from(unit != 0);
    // `1 byte`, `2 bytes`; the other units do not change.
    let plural = unit == 0 && lang.base() != Lang::Fr && !is_singular(value, lang);
    format!(
        "{}{}{}{}",
        number_with(value, lang, max_fraction),
        unit_space(lang),
        units[unit],
        if plural { "s" } else { "" }
    )
}

/// Whether `value` takes the singular form (`one` category) in `lang`.
fn is_singular(value: f64, lang: Lang) -> bool {
    match lang.base() {
        // French: 0 ≤ n < 2.
        Lang::Fr => (0.0..2.0).contains(&value.abs()),
        _ => (value.abs() - 1.0).abs() < f64::EPSILON,
    }
}

fn unit_word(unit: Unit, plural: bool, lang: Lang) -> &'static str {
    let (one, other) = match (lang.base(), unit) {
        (Lang::Fr, Unit::Year) => ("an", "ans"),
        (Lang::Fr, Unit::Month) => ("mois", "mois"),
        (Lang::Fr, Unit::Week) => ("semaine", "semaines"),
        (Lang::Fr, Unit::Day) => ("jour", "jours"),
        (Lang::Fr, Unit::Hour) => ("heure", "heures"),
        (Lang::Fr, Unit::Second) => ("seconde", "secondes"),
        (_, Unit::Year) => ("year", "years"),
        (_, Unit::Month) => ("month", "months"),
        (_, Unit::Week) => ("week", "weeks"),
        (_, Unit::Day) => ("day", "days"),
        (_, Unit::Hour) => ("hour", "hours"),
        (_, Unit::Minute) => ("minute", "minutes"),
        (_, Unit::Second) => ("second", "seconds"),
    };
    if plural { other } else { one }
}

/// A unit of time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    Year,
    Month,
    Week,
    Day,
    Hour,
    Minute,
    Second,
}

/// A duration with its largest meaningful unit, at most one decimal:
/// `1.5 hours`, `2 days` / `1,5 heure`, `2 jours`; below a second, `250 ms`.
#[must_use]
pub fn duration(millis: f64, lang: Lang) -> String {
    const STEPS: [(Unit, f64); 4] = [
        (Unit::Day, 86_400_000.0),
        (Unit::Hour, 3_600_000.0),
        (Unit::Minute, 60_000.0),
        (Unit::Second, 1000.0),
    ];
    let space = unit_space(lang);
    for (unit, size) in STEPS {
        if millis.abs() >= size {
            let value = millis / size;
            let shown = (value * 10.0).round() / 10.0;
            let word = unit_word(unit, !is_singular(shown, lang), lang);
            return format!("{}{space}{word}", number_with(value, lang, 1));
        }
    }
    format!("{}{space}ms", number_with(millis.round(), lang, 0))
}

/// A time relative to `now` (both in milliseconds since the epoch), with
/// words for the near ones: `3 minutes ago`, `yesterday`, `in 2 weeks` /
/// `il y a 3 minutes`, `hier`, `dans 2 semaines`.
#[must_use]
pub fn relative(at_millis: i64, now_millis: i64, lang: Lang) -> String {
    const STEPS: [(Unit, i64); 6] = [
        (Unit::Year, 31_536_000_000),
        (Unit::Month, 2_592_000_000),
        (Unit::Week, 604_800_000),
        (Unit::Day, 86_400_000),
        (Unit::Hour, 3_600_000),
        (Unit::Minute, 60_000),
    ];
    let diff = at_millis.saturating_sub(now_millis);
    let (unit, value) = STEPS
        .iter()
        .find(|(_, size)| diff.abs() >= *size)
        .map_or((Unit::Second, round_div(diff, 1000)), |(unit, size)| {
            (*unit, round_div(diff, *size))
        });
    if let Some(word) = named_relative(unit, value, lang) {
        return word.to_string();
    }
    #[allow(clippy::cast_precision_loss)]
    let count = value.unsigned_abs() as f64;
    let word = unit_word(unit, !is_singular(count, lang), lang);
    let n = number(count, lang);
    let space = unit_space(lang);
    match (lang.base(), value < 0) {
        (Lang::Fr, true) => format!("il y a {n}{space}{word}"),
        (Lang::Fr, false) => format!("dans {n}{space}{word}"),
        (_, true) => format!("{n} {word} ago"),
        (_, false) => format!("in {n} {word}"),
    }
}

/// `Math.round(a / b)`: halves go up.
fn round_div(a: i64, b: i64) -> i64 {
    (a * 2 + b).div_euclid(b * 2)
}

/// The words of `numeric: "auto"` (`yesterday`, `last week`…).
fn named_relative(unit: Unit, value: i64, lang: Lang) -> Option<&'static str> {
    let fr = lang.base() == Lang::Fr;
    Some(match (unit, value, fr) {
        (Unit::Year, -1, false) => "last year",
        (Unit::Year, 1, false) => "next year",
        (Unit::Month, -1, false) => "last month",
        (Unit::Month, 1, false) => "next month",
        (Unit::Week, -1, false) => "last week",
        (Unit::Week, 1, false) => "next week",
        (Unit::Day, -1, false) => "yesterday",
        (Unit::Day, 1, false) => "tomorrow",
        (Unit::Second, 0, false) => "now",
        (Unit::Year, -1, true) => "l’année dernière",
        (Unit::Year, 1, true) => "l’année prochaine",
        (Unit::Month, -1, true) => "le mois dernier",
        (Unit::Month, 1, true) => "le mois prochain",
        (Unit::Week, -1, true) => "la semaine dernière",
        (Unit::Week, 1, true) => "la semaine prochaine",
        (Unit::Day, -2, true) => "avant-hier",
        (Unit::Day, -1, true) => "hier",
        (Unit::Day, 1, true) => "demain",
        (Unit::Day, 2, true) => "après-demain",
        (Unit::Second, 0, true) => "maintenant",
        _ => return None,
    })
}

const MONTHS_EN: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const MONTHS_FR: [&str; 12] = [
    "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc.",
];

/// The local date and time of a Unix time in milliseconds, for a time zone
/// `offset_minutes` east of UTC: (year, month, day, hour, minute).
fn local(at_millis: i64, offset_minutes: i32) -> (i64, usize, u32, i64, i64) {
    let secs = at_millis.div_euclid(1000) + i64::from(offset_minutes) * 60;
    let (year, month, day) = nexora_core::clock::civil_from_days(secs.div_euclid(86_400));
    let rest = secs.rem_euclid(86_400);
    (year, month as usize, day, rest / 3600, rest % 3600 / 60)
}

/// A date, medium style: `Dec 17, 2026` / `17 déc. 2026`.
#[must_use]
pub fn date(at_millis: i64, offset_minutes: i32, lang: Lang) -> String {
    let (year, month, day, _, _) = local(at_millis, offset_minutes);
    let index = month.clamp(1, 12) - 1;
    match lang.base() {
        Lang::Fr => format!("{day} {} {year}", MONTHS_FR[index]),
        _ => format!("{} {day}, {year}", MONTHS_EN[index]),
    }
}

/// A calendar day (days since 1970-01-01), medium style.
#[must_use]
pub fn day(days: i64, lang: Lang) -> String {
    date(days * 86_400_000, 0, lang)
}

/// A calendar day without its year: `Dec 17` / `17 déc.`.
#[must_use]
pub fn day_month(days: i64, lang: Lang) -> String {
    let (_, month, day) = nexora_core::clock::civil_from_days(days);
    let index = month.clamp(1, 12) as usize - 1;
    match lang.base() {
        Lang::Fr => format!("{day} {}", MONTHS_FR[index]),
        _ => format!("{} {day}", MONTHS_EN[index]),
    }
}

/// The short name of a month (1 to 12): `Dec` / `déc.`.
#[must_use]
pub fn month_short(month: u32, lang: Lang) -> &'static str {
    let index = month.clamp(1, 12) as usize - 1;
    match lang.base() {
        Lang::Fr => MONTHS_FR[index],
        _ => MONTHS_EN[index],
    }
}

/// The month of a calendar day: `December 2026` / `Décembre 2026`.
#[must_use]
pub fn month(days: i64, lang: Lang) -> String {
    const EN: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    const FR: [&str; 12] = [
        "Janvier",
        "Février",
        "Mars",
        "Avril",
        "Mai",
        "Juin",
        "Juillet",
        "Août",
        "Septembre",
        "Octobre",
        "Novembre",
        "Décembre",
    ];
    let (year, month, _) = nexora_core::clock::civil_from_days(days);
    let index = month.clamp(1, 12) as usize - 1;
    let names = if lang.base() == Lang::Fr { FR } else { EN };
    format!("{} {year}", names[index])
}

/// The day of the week of a calendar day, short: `Mon` / `lun.`.
#[must_use]
pub fn weekday(days: i64, lang: Lang) -> &'static str {
    const EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    const FR: [&str; 7] = ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."];
    // 1970-01-01 was a Thursday.
    let index = usize::try_from((days + 3).rem_euclid(7)).unwrap_or(0);
    if lang.base() == Lang::Fr {
        FR[index]
    } else {
        EN[index]
    }
}

/// A time, short style: `3:04 PM` / `15:04`.
#[must_use]
pub fn time(at_millis: i64, offset_minutes: i32, lang: Lang) -> String {
    let (_, _, _, hour, minute) = local(at_millis, offset_minutes);
    if lang.base() == Lang::Fr {
        return format!("{hour:02}:{minute:02}");
    }
    let suffix = if hour < 12 { "AM" } else { "PM" };
    let h12 = match hour % 12 {
        0 => 12,
        h => h,
    };
    format!("{h12}:{minute:02}{NNBSP}{suffix}")
}

/// A date and a time (medium date, short time): `Dec 17, 2026, 3:04 PM` /
/// `17 déc. 2026, 15:04`.
#[must_use]
pub fn date_time(at_millis: i64, offset_minutes: i32, lang: Lang) -> String {
    format!(
        "{}, {}",
        date(at_millis, offset_minutes, lang),
        time(at_millis, offset_minutes, lang)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const EN: Lang = Lang::En;
    const FR: Lang = Lang::Fr;

    #[test]
    fn numbers_are_grouped_and_use_the_decimal_mark_of_the_language() {
        assert_eq!(number(1_234_567.891_2, EN), "1,234,567.891");
        assert_eq!(number(1_234_567.891_2, FR), "1\u{202f}234\u{202f}567,891");
        assert_eq!(number(-1500.0, EN), "-1,500");
        assert_eq!(number(0.5, FR), "0,5");
        assert_eq!(number(999.0, EN), "999");
        assert_eq!(number(-0.0001, EN), "0");
        assert_eq!(number_with(2.25, EN, 1), "2.2");
    }

    #[test]
    fn sizes_use_base_1024_and_the_units_of_the_language() {
        assert_eq!(bytes(512, EN), "512 bytes");
        assert_eq!(bytes(1, EN), "1 byte");
        assert_eq!(bytes(512, FR), "512\u{a0}o");
        assert_eq!(bytes(1536, EN), "1.5 kB");
        assert_eq!(bytes(1536, FR), "1,5\u{a0}ko");
        assert_eq!(bytes(5 * 1024 * 1024, EN), "5 MB");
        assert_eq!(bytes(3 * 1024_u64.pow(4) * 1024, EN), "3,072 TB");
    }

    #[test]
    fn durations_take_their_largest_unit() {
        assert_eq!(duration(250.4, EN), "250 ms");
        assert_eq!(duration(1000.0, EN), "1 second");
        assert_eq!(duration(90_000.0, EN), "1.5 minutes");
        assert_eq!(duration(90_000.0, FR), "1,5\u{a0}minute");
        assert_eq!(duration(2.0 * 86_400_000.0, FR), "2\u{a0}jours");
        assert_eq!(duration(3_600_000.0, EN), "1 hour");
    }

    #[test]
    fn relative_times_use_words_for_the_near_ones() {
        let now = 1_800_000_000_000;
        let ago = |ms: i64| now - ms;
        assert_eq!(relative(ago(10_000), now, EN), "10 seconds ago");
        assert_eq!(relative(now, now, EN), "now");
        assert_eq!(relative(now + 400, now, FR), "maintenant");
        assert_eq!(relative(ago(3 * 60_000), now, EN), "3 minutes ago");
        assert_eq!(relative(ago(3 * 60_000), now, FR), "il y a 3\u{a0}minutes");
        assert_eq!(relative(ago(86_400_000), now, EN), "yesterday");
        assert_eq!(relative(ago(2 * 86_400_000), now, FR), "avant-hier");
        assert_eq!(relative(now + 2 * 604_800_000, now, EN), "in 2 weeks");
        assert_eq!(relative(now + 604_800_000, now, FR), "la semaine prochaine");
        // Like `Math.round`, -1.5 rounds up.
        assert_eq!(relative(ago(90 * 60_000), now, EN), "1 hour ago");
        assert_eq!(relative(ago(3_600_000), now, FR), "il y a 1\u{a0}heure");
    }

    #[test]
    fn dates_and_times_in_the_local_time_zone() {
        // 2026-12-17 14:04 UTC.
        let at = 1_797_516_240_000;
        assert_eq!(date_time(at, 60, EN), "Dec 17, 2026, 3:04\u{202f}PM");
        assert_eq!(date_time(at, 60, FR), "17 déc. 2026, 15:04");
        assert_eq!(time(at, -14 * 60 - 4, EN), "12:00\u{202f}AM");
        assert_eq!(date(at, 10 * 60, FR), "18 déc. 2026");
    }
}

#[cfg(test)]
mod day_tests {
    use super::*;

    #[test]
    fn calendar_days_are_named() {
        // 2026-12-21, a Monday.
        let at = 20_808;
        assert_eq!(day(at, Lang::Fr), "21 déc. 2026");
        assert_eq!(day_month(at, Lang::En), "Dec 21");
        assert_eq!(month(at, Lang::Fr), "Décembre 2026");
        assert_eq!(
            (weekday(at, Lang::En), weekday(at + 6, Lang::Fr)),
            ("Mon", "dim.")
        );
    }
}
