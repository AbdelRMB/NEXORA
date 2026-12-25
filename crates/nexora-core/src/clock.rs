//! The current time, injectable so that tests control it.

use std::fmt::Debug;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

/// Gives the current time. Code that depends on time takes a `Clock`.
pub trait Clock: Send + Sync + Debug {
    /// The current time.
    fn now(&self) -> SystemTime;
}

/// The real time.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

/// A manually advanced clock, for tests.
#[derive(Debug)]
pub struct FakeClock {
    now: Mutex<SystemTime>,
}

impl FakeClock {
    /// A clock stopped at `start`.
    #[must_use]
    pub fn new(start: SystemTime) -> Self {
        Self {
            now: Mutex::new(start),
        }
    }

    /// Sets the current time.
    pub fn set(&self, time: SystemTime) {
        *self.now.lock().unwrap_or_else(PoisonError::into_inner) = time;
    }

    /// Moves the clock forward.
    pub fn advance(&self, by: Duration) {
        let mut now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        *now += by;
    }
}

impl Clock for FakeClock {
    fn now(&self) -> SystemTime {
        *self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Milliseconds since the Unix epoch, the format of dates in the database.
#[must_use]
pub fn unix_millis(time: SystemTime) -> i64 {
    match time.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_millis()).unwrap_or(i64::MAX),
        Err(e) => -i64::try_from(e.duration().as_millis()).unwrap_or(i64::MAX),
    }
}

/// Days since 1970-01-01 to (year, month, day), proleptic Gregorian.
#[must_use]
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (
        year,
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

/// (year, month, day) to days since 1970-01-01.
#[must_use]
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The UTC time as `YYYYMMDD-HHMMSS`, the stamp of backup file names.
#[must_use]
pub fn utc_stamp(time: SystemTime) -> String {
    let secs = unix_millis(time).div_euclid(1000);
    let (year, month, day) = civil_from_days(secs.div_euclid(86_400));
    let rest = secs.rem_euclid(86_400);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// Reads a stamp of [`utc_stamp`]; `None` if it is not a valid time.
#[must_use]
pub fn parse_utc_stamp(stamp: &str) -> Option<SystemTime> {
    let bytes = stamp.as_bytes();
    if bytes.len() != 15
        || bytes[8] != b'-'
        || !stamp[..8]
            .bytes()
            .chain(stamp[9..].bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let num = |range: std::ops::Range<usize>| stamp[range].parse::<u32>().ok();
    let (year, month, day) = (num(0..4)?, num(4..6)?, num(6..8)?);
    let (hour, minute, second) = (num(9..11)?, num(11..13)?, num(13..15)?);
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => return None,
    };
    if day == 0 || day > days_in_month || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let days = days_from_civil(i64::from(year), month, day);
    let secs = days * 86_400 + i64::from(hour * 3600 + minute * 60 + second);
    Some(SystemTime::UNIX_EPOCH + Duration::from_secs(u64::try_from(secs).ok()?))
}

/// Parses an RFC 3339 time (`2024-05-01T10:00:00Z`, with or without parts of
/// a second, in any time zone) into Unix milliseconds.
#[must_use]
pub fn rfc3339_millis(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    if !text.is_ascii() || b.len() < 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| text.get(r)?.parse::<u32>().ok().map(i64::from);
    let small = |v: i64| u32::try_from(v).ok();
    let (month, day) = (small(n(5..7)?)?, small(n(8..10)?)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let (hour, minute, second) = (n(11..13)?, n(14..16)?, n(17..19)?);
    let zone = text[19..].trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match zone.as_bytes() {
        b"Z" => 0,
        [sign @ (b'+' | b'-'), _, _, b':', _, _] => {
            let at = text.len() - 5;
            let minutes = n(at..at + 2)? * 60 + n(at + 3..at + 5)?;
            if *sign == b'-' { -minutes } else { minutes }
        }
        _ => return None,
    };
    let days = days_from_civil(n(0..4)?, month, day);
    Some((days * 86_400 + hour * 3600 + (minute - offset) * 60 + second) * 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_of_the_web_are_read() {
        assert_eq!(rfc3339_millis("1970-01-01T00:00:00Z"), Some(0));
        let at = Some(1_709_296_215_000);
        for text in [
            "2024-03-01T12:30:15Z",
            "2024-03-01T12:30:15.123456Z",
            "2024-03-01T12:30:15.1+00:00",
            "2024-03-01T14:00:15+01:30",
            "2024-03-01T07:30:15-05:00",
        ] {
            assert_eq!(rfc3339_millis(text), at, "{text}");
        }
        for text in [
            "",
            "nope",
            "2024-13-01T12:30:15Z",
            "2024-03-01T12:30:15",
            "2024-03-01T12:30:15é",
        ] {
            assert_eq!(rfc3339_millis(text), None, "{text}");
        }
    }

    #[test]
    fn stamps_round_trip() {
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_070_400 + 3723); // 2026-12-24 01:02:03
        assert_eq!(utc_stamp(at), "20261224-010203");
        assert_eq!(parse_utc_stamp("20261224-010203"), Some(at));
        assert_eq!(utc_stamp(SystemTime::UNIX_EPOCH), "19700101-000000");
        assert_eq!(
            parse_utc_stamp("20240229-235959").map(utc_stamp).as_deref(),
            Some("20240229-235959")
        );
        for bad in [
            "20230229-000000",
            "20261301-000000",
            "20261224-240000",
            "20261224_010203",
            "2026122-0102030",
            "",
        ] {
            assert_eq!(parse_utc_stamp(bad), None, "{bad}");
        }
    }

    #[test]
    #[allow(
        clippy::duration_suboptimal_units,
        reason = "a Unix timestamp reads best in seconds"
    )]
    fn fake_clock_moves_only_when_told() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_767_225_600);
        let clock = FakeClock::new(start);
        assert_eq!(clock.now(), start);
        clock.advance(Duration::from_secs(90));
        assert_eq!(clock.now(), start + Duration::from_secs(90));
        clock.set(start);
        assert_eq!(unix_millis(clock.now()), 1_767_225_600_000);
    }
}
