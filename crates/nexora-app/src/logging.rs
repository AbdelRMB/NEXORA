//! The application logger: JSON lines in a file rotated every day and kept
//! 14 days, plus readable coloured text on the console in development. Every
//! line goes through [`nexora_secrets::redact`] before it is written.

use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use tracing::{Level, Subscriber};
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;

/// Overrides the `advanced.logLevel` setting when set.
pub const ENV_LOG_LEVEL: &str = "NEXORA_LOG_LEVEL";
/// Number of daily log files kept.
pub const KEPT_FILES: usize = 14;
/// Prefix of the crates of NEXORA: other crates (GPUI, libraries) only log
/// warnings and errors, unless the level is `debug`.
const OWN_TARGETS: &[&str] = &["nexora", "proto_r01", "xtask"];

/// Parses `debug`, `info`, `warn` (or `warning`) and `error`.
#[must_use]
pub fn parse_level(text: &str) -> Option<Level> {
    match text.trim().to_ascii_lowercase().as_str() {
        "debug" => Some(Level::DEBUG),
        "info" => Some(Level::INFO),
        "warn" | "warning" => Some(Level::WARN),
        "error" => Some(Level::ERROR),
        _ => None,
    }
}

fn rank(level: Level) -> u8 {
    match level {
        Level::ERROR => 1,
        Level::WARN => 2,
        Level::INFO => 3,
        Level::DEBUG => 4,
        Level::TRACE => 5,
    }
}

/// Wraps a writer so that every line is redacted before it is written.
#[derive(Clone, Debug)]
pub struct Redacting<M>(M);

/// One event being written: buffered, then redacted and written at once.
#[derive(Debug)]
pub struct RedactingLine<W: Write> {
    inner: W,
    buffer: Vec<u8>,
}

impl<W: Write> Write for RedactingLine<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.buffer.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.buffer.is_empty() {
            let text = String::from_utf8_lossy(&self.buffer);
            self.inner.write_all(nexora_secrets::redact(&text).as_bytes())?;
            self.buffer.clear();
        }
        self.inner.flush()
    }
}

impl<W: Write> Drop for RedactingLine<W> {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

impl<'a, M: MakeWriter<'a>> MakeWriter<'a> for Redacting<M> {
    type Writer = RedactingLine<M::Writer>;

    fn make_writer(&'a self) -> Self::Writer {
        RedactingLine {
            inner: self.0.make_writer(),
            buffer: Vec::new(),
        }
    }
}

/// The level of the logger, changed at run time.
#[derive(Clone, Debug)]
pub struct LogLevel {
    level: Arc<AtomicU8>,
    pinned: Arc<AtomicBool>,
}

impl LogLevel {
    /// The current level.
    #[must_use]
    pub fn get(&self) -> Level {
        match self.level.load(Ordering::Relaxed) {
            1 => Level::ERROR,
            2 => Level::WARN,
            4 => Level::DEBUG,
            5 => Level::TRACE,
            _ => Level::INFO,
        }
    }

    /// Changes the level from the settings, unless the environment forces it.
    pub fn set(&self, text: &str) {
        if let (Some(level), false) = (parse_level(text), self.pinned.load(Ordering::Relaxed)) {
            self.level.store(rank(level), Ordering::Relaxed);
            tracing::callsite::rebuild_interest_cache();
        }
    }

    fn enabled(&self, level: Level, target: &str) -> bool {
        let current = self.level.load(Ordering::Relaxed);
        let own = OWN_TARGETS.iter().any(|t| target.starts_with(t));
        // Libraries: warnings and errors only, unless debugging.
        let limit = if own || current >= rank(Level::DEBUG) {
            current
        } else {
            current.min(rank(Level::WARN))
        };
        rank(level) <= limit
    }
}

/// Builds the subscriber of the application: `dir` receives the log files
/// (`nexora.<date>.log`); `dev` adds the coloured console output and starts
/// at the `debug` level. `getenv` is injected for tests.
///
/// # Errors
///
/// When the log folder cannot be used.
pub fn subscriber(
    dir: &Path,
    dev: bool,
    getenv: impl Fn(&str) -> Option<String>,
) -> Result<(impl Subscriber + Send + Sync, LogLevel), tracing_appender::rolling::InitError> {
    let file = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("nexora")
        .filename_suffix("log")
        .max_log_files(KEPT_FILES)
        .build(dir)?;
    let start = if dev { Level::DEBUG } else { Level::INFO };
    let forced = getenv(ENV_LOG_LEVEL).as_deref().and_then(parse_level);
    let level = LogLevel {
        level: Arc::new(AtomicU8::new(rank(forced.unwrap_or(start)))),
        pinned: Arc::new(AtomicBool::new(forced.is_some())),
    };
    let filter = {
        let level = level.clone();
        filter_fn(move |meta| level.enabled(*meta.level(), meta.target()))
    };
    let json = tracing_subscriber::fmt::layer()
        .json()
        .with_ansi(false)
        .with_writer(Redacting(file));
    let console = dev.then(|| {
        let colour = getenv("NO_COLOR").is_none_or(|v| v.is_empty());
        tracing_subscriber::fmt::layer()
            .with_ansi(colour)
            .with_writer(Redacting(io::stderr))
    });
    let subscriber = tracing_subscriber::registry().with(json.and_then(console).with_filter(filter));
    Ok((subscriber, level))
}

use tracing_subscriber::Layer as _;

/// Applies the `advanced.logLevel` setting now and whenever it changes
/// (`NEXORA_LOG_LEVEL`, when set, keeps the upper hand).
pub fn follow_setting(
    level: &LogLevel,
    settings: &Arc<nexora_settings::Registry>,
    bus: &nexora_core::events::Bus,
) {
    use nexora_settings::definitions as keys;
    level.set(&settings.string(keys::LOG_LEVEL));
    let events = bus.subscribe(
        nexora_core::events::names(&[nexora_core::events::SETTINGS_CHANGED]),
        16,
    );
    let (level, settings) = (level.clone(), Arc::clone(settings));
    let started = std::thread::Builder::new()
        .name("log-level".into())
        .spawn(move || {
            while let Some(event) = events.recv() {
                let concerned = event
                    .payload::<nexora_settings::SettingsChanged>()
                    .is_some_and(|c| c.keys.iter().any(|k| k == keys::LOG_LEVEL));
                if concerned {
                    level.set(&settings.string(keys::LOG_LEVEL));
                }
            }
        });
    if let Err(e) = started {
        tracing::warn!(error = %e, "cannot follow the log level");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| (*v).to_string())
    }

    fn log_text(dir: &Path) -> String {
        std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| std::fs::read_to_string(e.path()).unwrap())
            .collect()
    }

    #[test]
    fn writes_redacted_json_lines() {
        let dir = tempfile::tempdir().unwrap();
        let (subscriber, _) = subscriber(dir.path(), false, env(&[])).unwrap();
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!(target: "nexora_git", url = "https://user:pass@github.com/o/r", "fetch done");
            tracing::warn!(target: "nexora_github", "token ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZabcd0123 refused");
            tracing::debug!(target: "nexora_git", "hidden at the info level");
        });
        let text = log_text(dir.path());
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text}");
        for line in &lines {
            serde_json_check(line);
        }
        assert!(
            text.contains("fetch done") && text.contains("https://***@github.com"),
            "{text}"
        );
        assert!(!text.contains("pass@") && !text.contains("ghp_ABCD"), "{text}");
    }

    fn serde_json_check(line: &str) {
        assert!(
            line.starts_with('{') && line.ends_with('}'),
            "not a JSON line: {line}"
        );
    }

    #[test]
    fn the_setting_changes_the_level_while_running() {
        use nexora_settings::{MemoryStore, Registry, definitions};
        let dir = tempfile::tempdir().unwrap();
        let (_subscriber, level) = subscriber(dir.path(), false, env(&[])).unwrap();
        let bus = nexora_core::events::Bus::new(Arc::new(nexora_core::SystemClock));
        let settings = Arc::new(
            Registry::new(
                definitions::all(),
                Box::new(MemoryStore::default()),
                Some(bus.clone()),
                Arc::new(nexora_core::SystemClock),
            )
            .unwrap(),
        );
        follow_setting(&level, &settings, &bus);
        assert_eq!(level.get(), Level::INFO);
        settings
            .set(&[(definitions::LOG_LEVEL, serde_json::json!("debug"))])
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while level.get() != Level::DEBUG && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(level.get(), Level::DEBUG);
        bus.close();
    }

    #[test]
    fn libraries_only_log_warnings_unless_debugging() {
        let dir = tempfile::tempdir().unwrap();
        let (subscriber, level) = subscriber(dir.path(), false, env(&[])).unwrap();
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!(target: "gpui::window", "library info");
            tracing::warn!(target: "gpui::window", "library warning");
            level.set("debug");
            tracing::debug!(target: "gpui::window", "library debug");
            tracing::debug!(target: "nexora_core", "own debug");
        });
        let text = log_text(dir.path());
        assert!(!text.contains("library info"), "{text}");
        assert!(
            text.contains("library warning") && text.contains("library debug") && text.contains("own debug")
        );
    }

    #[test]
    fn the_environment_pins_the_level() {
        let dir = tempfile::tempdir().unwrap();
        let (subscriber, level) = subscriber(dir.path(), false, env(&[(ENV_LOG_LEVEL, "error")])).unwrap();
        level.set("debug");
        assert_eq!(
            level.get(),
            Level::ERROR,
            "the setting cannot override the environment"
        );
        tracing::subscriber::with_default(
            subscriber,
            || tracing::warn!(target: "nexora_core", "not written"),
        );
        assert!(!log_text(dir.path()).contains("not written"));
        assert_eq!(parse_level(" Warning "), Some(Level::WARN));
        assert_eq!(parse_level("verbose"), None);
    }
}
