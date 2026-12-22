//! The recurrence of a task: a small part of RRULE (RFC 5545), on days.

use std::fmt;

use crate::day::{Day, month_length};

/// How often a task comes back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Frequency {
    /// Every day.
    #[default]
    Daily,
    /// Every week, on chosen days.
    Weekly,
    /// Every month, on a day of the month.
    Monthly,
}

/// Days, weeks or months between two occurrences at most.
pub const MAX_INTERVAL: u16 = 365;

/// A recurrence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rule {
    /// The unit.
    pub frequency: Frequency,
    /// Units between two occurrences, from 1.
    pub interval: u16,
    /// Weekly: the days, one bit each from Monday (0: the day of the task).
    pub weekdays: u8,
    /// Monthly: the day (0: the day of the task). In a shorter month, its
    /// last day.
    pub month_day: u8,
    /// Last day of the series.
    pub until: Option<Day>,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            frequency: Frequency::Daily,
            interval: 1,
            weekdays: 0,
            month_day: 0,
            until: None,
        }
    }
}

const WEEKDAYS: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];

impl fmt::Display for Rule {
    /// `FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TH;UNTIL=20271231`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let frequency = match self.frequency {
            Frequency::Daily => "DAILY",
            Frequency::Weekly => "WEEKLY",
            Frequency::Monthly => "MONTHLY",
        };
        write!(f, "FREQ={frequency};INTERVAL={}", self.interval)?;
        if self.frequency == Frequency::Weekly && self.weekdays != 0 {
            let days: Vec<&str> = (0..7)
                .filter(|d| self.weekdays & (1 << d) != 0)
                .map(|d| WEEKDAYS[d])
                .collect();
            write!(f, ";BYDAY={}", days.join(","))?;
        }
        if self.frequency == Frequency::Monthly && self.month_day != 0 {
            write!(f, ";BYMONTHDAY={}", self.month_day)?;
        }
        if let Some(until) = self.until {
            write!(f, ";UNTIL={}", until.iso().replace('-', ""))?;
        }
        Ok(())
    }
}

impl Rule {
    /// Reads the text of [`Rule`]; `None` if anything of it is unknown.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut rule = Self::default();
        let mut frequency = None;
        for part in text.split(';') {
            let (key, value) = part.split_once('=')?;
            match key {
                "FREQ" => {
                    frequency = Some(match value {
                        "DAILY" => Frequency::Daily,
                        "WEEKLY" => Frequency::Weekly,
                        "MONTHLY" => Frequency::Monthly,
                        _ => return None,
                    });
                }
                "INTERVAL" => rule.interval = value.parse().ok()?,
                "BYDAY" => {
                    for day in value.split(',') {
                        rule.weekdays |= 1 << WEEKDAYS.iter().position(|d| *d == day)?;
                    }
                }
                "BYMONTHDAY" => rule.month_day = value.parse().ok()?,
                "UNTIL" => {
                    if value.len() != 8 || !value.bytes().all(|b| b.is_ascii_digit()) {
                        return None;
                    }
                    rule.until = Some(Day::parse_iso(&format!(
                        "{}-{}-{}",
                        &value[..4],
                        &value[4..6],
                        &value[6..]
                    ))?);
                }
                _ => return None,
            }
        }
        rule.frequency = frequency?;
        rule.is_valid().then_some(rule)
    }

    /// Whether its numbers are in range.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.interval >= 1 && self.interval <= MAX_INTERVAL && self.weekdays < 128 && self.month_day <= 31
    }

    /// The rule with its day written down from the first occurrence, so
    /// that a task of the 31 comes back on the 31 after February.
    #[must_use]
    pub fn anchored(mut self, first: Day) -> Self {
        if self.frequency == Frequency::Monthly && self.month_day == 0 {
            self.month_day = u8::try_from(first.ymd().2).unwrap_or(1);
        }
        if self.frequency == Frequency::Weekly && self.weekdays == 0 {
            self.weekdays = 1 << first.weekday();
        }
        self
    }

    /// The occurrence after `day`, whatever the end of the series.
    fn after(&self, day: Day) -> Day {
        let interval = i64::from(self.interval.max(1));
        match self.frequency {
            Frequency::Daily => day.plus(interval),
            Frequency::Weekly => {
                let mask = if self.weekdays == 0 {
                    1 << day.weekday()
                } else {
                    self.weekdays
                };
                let today = day.weekday();
                // Later this week, else the first day `interval` weeks on.
                if let Some(d) = (today + 1..7).find(|d| mask & (1 << d) != 0) {
                    return day.plus(i64::from(d - today));
                }
                let first = (0..7).find(|d| mask & (1 << d) != 0).unwrap_or(today);
                day.plus(7 * interval - i64::from(today) + i64::from(first))
            }
            Frequency::Monthly => {
                let wanted = if self.month_day == 0 {
                    day.ymd().2
                } else {
                    u32::from(self.month_day)
                };
                let in_month = |start: Day| {
                    let (year, month, _) = start.ymd();
                    start.plus(i64::from(wanted.min(month_length(year, month))) - 1)
                };
                let same = in_month(day.month_start(0));
                if same > day {
                    same
                } else {
                    in_month(day.month_start(interval))
                }
            }
        }
    }

    /// The occurrence that follows the one of `day`, not before `from`
    /// (occurrences missed in between are skipped); `None` once the series
    /// is over.
    #[must_use]
    pub fn next(&self, day: Day, from: Day) -> Option<Day> {
        let mut next = self.after(day);
        while next < from && self.until.is_none_or(|u| next <= u) {
            next = self.after(next);
        }
        self.until.is_none_or(|u| next <= u).then_some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Day {
        Day::parse_iso(text).unwrap()
    }

    fn series(rule: &str, first: &str, count: usize) -> Vec<String> {
        let rule = Rule::parse(rule).unwrap().anchored(day(first));
        let mut at = day(first);
        let mut out = Vec::new();
        while out.len() < count
            && let Some(next) = rule.next(at, Day(0))
        {
            out.push(next.iso());
            at = next;
        }
        out
    }

    #[test]
    fn days_follow_each_other_through_a_time_change() {
        // Europe moves its clocks on 2027-03-28, the United States on
        // 2027-03-14: a day stays a day.
        assert_eq!(
            series("FREQ=DAILY;INTERVAL=1", "2027-03-27", 3),
            ["2027-03-28", "2027-03-29", "2027-03-30"]
        );
        assert_eq!(series("FREQ=DAILY;INTERVAL=14", "2026-12-21", 1), ["2027-01-04"]);
    }

    #[test]
    fn weeks_take_the_chosen_days() {
        // 2026-12-21 is a Monday.
        assert_eq!(day("2026-12-21").weekday(), 0);
        assert_eq!(
            series("FREQ=WEEKLY;INTERVAL=1;BYDAY=MO,TH", "2026-12-21", 3),
            ["2026-12-24", "2026-12-28", "2026-12-31"]
        );
        assert_eq!(
            series("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TH", "2026-12-24", 2),
            ["2027-01-04", "2027-01-07"]
        );
        assert_eq!(series("FREQ=WEEKLY;INTERVAL=1", "2026-12-23", 1), ["2026-12-30"]);
    }

    #[test]
    fn months_keep_their_day_after_a_short_one() {
        assert_eq!(
            series("FREQ=MONTHLY;INTERVAL=1", "2027-01-31", 4),
            ["2027-02-28", "2027-03-31", "2027-04-30", "2027-05-31"]
        );
        assert_eq!(series("FREQ=MONTHLY;INTERVAL=1", "2028-01-30", 1), ["2028-02-29"]);
        assert_eq!(
            series("FREQ=MONTHLY;INTERVAL=12;BYMONTHDAY=29", "2028-02-29", 2),
            ["2029-02-28", "2030-02-28"]
        );
    }

    #[test]
    fn a_series_ends_and_skips_what_was_missed() {
        assert_eq!(
            series("FREQ=DAILY;INTERVAL=1;UNTIL=20261223", "2026-12-21", 9),
            ["2026-12-22", "2026-12-23"]
        );
        let rule = Rule::parse("FREQ=WEEKLY;INTERVAL=1").unwrap();
        assert_eq!(
            rule.next(day("2026-11-02"), day("2026-12-21")),
            Some(day("2026-12-21"))
        );
        let over = Rule {
            until: Some(day("2026-12-01")),
            ..rule
        };
        assert_eq!(over.next(day("2026-11-02"), day("2026-12-21")), None);
    }

    #[test]
    fn rules_read_back_and_unknown_ones_are_refused() {
        for text in [
            "FREQ=DAILY;INTERVAL=3",
            "FREQ=WEEKLY;INTERVAL=1;BYDAY=MO,SU",
            "FREQ=MONTHLY;INTERVAL=2;BYMONTHDAY=31;UNTIL=20271231",
        ] {
            assert_eq!(Rule::parse(text).unwrap().to_string(), text);
        }
        for text in [
            "",
            "INTERVAL=1",
            "FREQ=YEARLY",
            "FREQ=DAILY;INTERVAL=0",
            "FREQ=DAILY;INTERVAL=366",
            "FREQ=DAILY;COUNT=3",
            "FREQ=WEEKLY;BYDAY=XX",
            "FREQ=MONTHLY;BYMONTHDAY=32",
            "FREQ=DAILY;UNTIL=20271340",
            "FREQ=DAILY;UNTIL=é2027134",
        ] {
            assert_eq!(Rule::parse(text), None, "{text}");
        }
    }
}
