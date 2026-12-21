//! A calendar day: what the dates of a task are. It has no time, so
//! neither the time zone nor daylight saving moves it.

use nexora_core::clock::{civil_from_days, days_from_civil};

/// A day, counted from 1970-01-01.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day(pub i64);

/// Days in a month.
#[must_use]
pub const fn month_length(year: i64, month: u32) -> u32 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 31,
    }
}

impl Day {
    /// The day of a time (Unix milliseconds) `offset_minutes` east of UTC.
    #[must_use]
    pub const fn from_millis(millis: i64, offset_minutes: i32) -> Self {
        Self((millis + offset_minutes as i64 * 60_000).div_euclid(86_400_000))
    }

    /// The day of a date; `None` if it does not exist.
    #[must_use]
    pub fn from_ymd(year: i64, month: u32, day: u32) -> Option<Self> {
        ((1..=9999).contains(&year)
            && (1..=12).contains(&month)
            && day >= 1
            && day <= month_length(year, month))
        .then(|| Self(days_from_civil(year, month, day)))
    }

    /// Year, month and day.
    #[must_use]
    pub fn ymd(self) -> (i64, u32, u32) {
        civil_from_days(self.0)
    }

    /// Day of the week, 0 on Monday.
    #[must_use]
    pub const fn weekday(self) -> u8 {
        // 1970-01-01 was a Thursday.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0 to 6")]
        {
            (self.0 + 3).rem_euclid(7) as u8
        }
    }

    /// The day `days` later.
    #[must_use]
    pub const fn plus(self, days: i64) -> Self {
        Self(self.0 + days)
    }

    /// The first day of the month `months` later.
    #[must_use]
    pub fn month_start(self, months: i64) -> Self {
        let (year, month, _) = self.ymd();
        let count = year * 12 + i64::from(month) - 1 + months;
        let month = u32::try_from(count.rem_euclid(12) + 1).unwrap_or(1);
        Self(days_from_civil(count.div_euclid(12), month, 1))
    }

    /// `YYYY-MM-DD`.
    #[must_use]
    pub fn iso(self) -> String {
        let (y, m, d) = self.ymd();
        format!("{y:04}-{m:02}-{d:02}")
    }

    /// Reads `YYYY-MM-DD`.
    #[must_use]
    pub fn parse_iso(text: &str) -> Option<Self> {
        let mut parts = text.trim().split('-');
        let mut next = || parts.next().filter(|p| p.bytes().all(|b| b.is_ascii_digit()));
        let (y, m, d) = (next()?, next()?, next()?);
        if parts.next().is_some() || y.len() != 4 {
            return None;
        }
        Self::from_ymd(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)
    }

    /// Noon of this day, in Unix milliseconds `offset_minutes` east of
    /// UTC: what the date formats take.
    #[must_use]
    pub const fn noon_millis(self, offset_minutes: i32) -> i64 {
        self.0 * 86_400_000 + 43_200_000 - offset_minutes as i64 * 60_000
    }
}
