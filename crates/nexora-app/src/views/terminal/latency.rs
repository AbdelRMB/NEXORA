//! Latency measurement, off unless `NEXORA_TERMINAL_METRICS=1`: the time
//! between a key sent to the shell and the next frame that shows output,
//! summarised in the log every `REPORT_EVERY` keys. It reads nothing else
//! and changes nothing.

use std::collections::VecDeque;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Values kept.
const MAX_SAMPLES: usize = 1000;
/// A summary is logged after this many keys.
const REPORT_EVERY: usize = 100;

/// Whether the measurement is on (read once).
#[must_use]
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("NEXORA_TERMINAL_METRICS").is_ok_and(|v| v == "1"))
}

/// Median, 95th percentile and maximum, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summary {
    /// Values summarised.
    pub samples: usize,
    /// Median.
    pub p50: f64,
    /// 95th percentile.
    pub p95: f64,
    /// Maximum.
    pub max: f64,
}

/// The measures of one terminal.
#[derive(Debug, Default)]
pub struct Latency {
    samples: VecDeque<f64>,
    key_at: Option<Instant>,
    output: bool,
    since_report: usize,
}

impl Latency {
    /// A key was sent (the first one counts until output is shown).
    pub fn key(&mut self, at: Instant) {
        let stale = self
            .key_at
            .is_some_and(|k| at.saturating_duration_since(k) > GIVE_UP);
        if self.key_at.is_none() || stale {
            self.key_at = Some(at);
            self.output = false;
        }
    }

    /// The shell wrote.
    pub fn output(&mut self) {
        if self.key_at.is_some() {
            self.output = true;
        }
    }

    /// A frame is drawn with output written after a key: the value to
    /// record once it is shown.
    #[must_use]
    pub fn pending(&self) -> bool {
        self.key_at.is_some() && self.output
    }

    /// The frame is shown; a summary every `REPORT_EVERY` values.
    pub fn shown(&mut self, at: Instant) -> Option<Summary> {
        let key = self.key_at.take()?;
        if !std::mem::take(&mut self.output) {
            self.key_at = Some(key);
            return None;
        }
        if at.saturating_duration_since(key) > GIVE_UP {
            // A key without echo, then later output.
            return None;
        }
        self.samples
            .push_back(at.saturating_duration_since(key).as_secs_f64() * 1000.0);
        if self.samples.len() > MAX_SAMPLES {
            self.samples.pop_front();
        }
        self.since_report += 1;
        if self.since_report < REPORT_EVERY {
            return None;
        }
        self.since_report = 0;
        summary(self.samples.iter().copied())
    }
}

/// Median, 95th percentile and maximum of `values`.
#[must_use]
pub fn summary(values: impl Iterator<Item = f64>) -> Option<Summary> {
    let mut v: Vec<f64> = values.filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let at = |q: f64| {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "an index of a short list"
        )]
        let i = ((v.len() - 1) as f64 * q).round() as usize;
        v[i]
    };
    Some(Summary {
        samples: v.len(),
        p50: at(0.5),
        p95: at(0.95),
        max: v[v.len() - 1],
    })
}

/// Logs a summary.
pub fn report(session: &str, s: Summary) {
    tracing::info!(
        session,
        samples = s.samples,
        p50_ms = format!("{:.2}", s.p50),
        p95_ms = format!("{:.2}", s.p95),
        max_ms = format!("{:.2}", s.max),
        "terminal key latency"
    );
}

/// The longest a measure waits for output (a key without echo).
pub const GIVE_UP: Duration = Duration::from_secs(2);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_counts_until_its_output_is_shown() {
        let t0 = Instant::now();
        let mut l = Latency::default();
        assert!(l.shown(t0).is_none(), "no key");
        l.key(t0);
        l.key(t0 + Duration::from_millis(3));
        assert!(!l.pending());
        assert!(l.shown(t0 + Duration::from_millis(4)).is_none(), "no output yet");
        l.output();
        assert!(l.pending());
        assert!(l.shown(t0 + Duration::from_millis(6)).is_none());
        assert_eq!(l.samples.len(), 1);
        assert!((l.samples[0] - 6.0).abs() < 0.01, "from the first key");
        assert!(!l.pending());
    }

    #[test]
    fn a_key_without_echo_is_not_measured() {
        let t0 = Instant::now();
        let mut l = Latency::default();
        l.key(t0);
        l.output();
        assert!(l.shown(t0 + GIVE_UP + Duration::from_millis(1)).is_none());
        assert!(l.samples.is_empty());
        l.key(t0);
        l.key(t0 + GIVE_UP + Duration::from_millis(1));
        l.output();
        let _ = l.shown(t0 + GIVE_UP + Duration::from_millis(3));
        assert!((l.samples[0] - 2.0).abs() < 0.01, "a stale key is replaced");
    }

    #[test]
    fn a_summary_comes_every_hundred_keys() {
        let t0 = Instant::now();
        let mut l = Latency::default();
        let mut last = None;
        for i in 0..REPORT_EVERY {
            l.key(t0);
            l.output();
            last = l.shown(t0 + Duration::from_millis(u64::try_from(i % 10).unwrap() + 1));
        }
        let s = last.unwrap();
        assert_eq!(s.samples, REPORT_EVERY);
        assert!((s.max - 10.0).abs() < 0.01);
        assert!(s.p50 >= 5.0 && s.p50 <= 6.0);
    }

    #[test]
    fn percentiles_of_a_list() {
        let s = summary([4.0, 1.0, 3.0, 2.0, f64::NAN].into_iter()).unwrap();
        assert_eq!(s.samples, 4);
        assert!((s.max - 4.0).abs() < f64::EPSILON);
        assert!(summary(std::iter::empty()).is_none());
    }
}
