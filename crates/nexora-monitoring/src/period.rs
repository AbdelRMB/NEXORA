//! The period shown, and its days put together for a chart.

use std::collections::BTreeMap;

/// How far back the statistics go, today included.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Period {
    /// 7 days.
    Week,
    /// 30 days.
    #[default]
    Month,
    /// 52 weeks and the current one.
    Year,
}

impl Period {
    /// Every period, the shortest first.
    pub const ALL: [Period; 3] = [Period::Week, Period::Month, Period::Year];

    /// Stable identifier.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Period::Week => "week",
            Period::Month => "month",
            Period::Year => "year",
        }
    }

    /// The period of an identifier.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }

    /// Its first day, `today` being the last one (days since 1970). A year
    /// starts on a Monday: its bars are whole weeks.
    #[must_use]
    pub fn first_day(self, today: i64) -> i64 {
        match self {
            Period::Week => today - 6,
            Period::Month => today - 29,
            Period::Year => monday(today) - 52 * 7,
        }
    }

    /// Days of one bar.
    #[must_use]
    pub const fn step(self) -> i64 {
        match self {
            Period::Week | Period::Month => 1,
            Period::Year => 7,
        }
    }
}

/// The Monday of the week of `day` (1970-01-01 was a Thursday).
#[must_use]
pub const fn monday(day: i64) -> i64 {
    day - (day + 3).rem_euclid(7)
}

/// One bar: its days and what they add up to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bucket {
    /// First day.
    pub first: i64,
    /// Last day.
    pub last: i64,
    /// The sum of its days.
    pub value: u64,
}

/// The days of `period` in bars, the empty ones included.
#[must_use]
pub fn buckets(days: &BTreeMap<i64, u64>, period: Period, today: i64) -> Vec<Bucket> {
    let step = period.step();
    let mut first = period.first_day(today);
    let mut out = Vec::new();
    while first <= today {
        let last = (first + step - 1).min(today);
        out.push(Bucket {
            first,
            last,
            value: days.range(first..=last).map(|(_, n)| n).sum(),
        });
        first += step;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_week_starts_on_monday() {
        // 2026-12-25 is a Friday.
        let friday = nexora_core::clock::days_from_civil(2026, 12, 25);
        assert_eq!(monday(friday), friday - 4);
        assert_eq!(monday(monday(friday)), monday(friday));
        assert_eq!(monday(friday + 2), monday(friday));
        assert_eq!(monday(friday + 3), monday(friday) + 7);
    }

    #[test]
    fn bars_cover_the_period_without_a_hole() {
        let today = nexora_core::clock::days_from_civil(2026, 12, 25);
        let days = BTreeMap::from([(today, 3), (today - 1, 2), (today - 6, 1), (today - 7, 9)]);
        let week = buckets(&days, Period::Week, today);
        assert_eq!(
            week.iter().map(|b| b.value).collect::<Vec<_>>(),
            [1, 0, 0, 0, 0, 2, 3]
        );
        assert_eq!(buckets(&days, Period::Month, today).len(), 30);
        let year = buckets(&days, Period::Year, today);
        assert_eq!(year.len(), 53);
        assert_eq!(year.last().map(|b| (b.last, b.value)), Some((today, 5)));
        assert_eq!(year.iter().map(|b| b.value).sum::<u64>(), 15);
        assert!(year.windows(2).all(|w| w[0].last + 1 == w[1].first));
        assert_eq!(Period::from_id("month"), Some(Period::Month));
        assert_eq!(Period::from_id("day"), None);
    }
}
