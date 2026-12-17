//! The main language of the projects, guessed in the background.

use std::path::Path;
use std::time::Duration;

use nexora_core::AppError;
use nexora_core::clock::unix_millis;
use nexora_db::DbResultExt;
use nexora_db::queries::{discovery as q, projects as pq};
use nexora_projects::language::{SampleLimits, sample_language};
use tracing::info;

use crate::events::{LANGUAGES_DETECTED, LanguagesDetected};
use crate::service::Service;

/// How long a detected language is kept before being computed again.
pub const LANGUAGE_REFRESH: Duration = Duration::from_hours(7 * 24);

impl Service {
    /// Guesses the language of up to `limit` projects never examined (or
    /// examined more than [`LANGUAGE_REFRESH`] ago), favourites and
    /// recently opened ones first, from a bounded sample of their files.
    /// `keep_going` is asked before each project. Returns the number of
    /// projects examined.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn detect_languages(&self, limit: i64, keep_going: &dyn Fn() -> bool) -> Result<usize, AppError> {
        let before = self
            .cfg
            .clock
            .now()
            .checked_sub(LANGUAGE_REFRESH)
            .map(unix_millis);
        let rows = self.cfg.db.read(|conn| {
            q::list_language_candidates(conn, &q::ListLanguageCandidatesParams { before, max: limit }).db()
        })?;
        let mut done = 0;
        for row in rows {
            if !keep_going() {
                break;
            }
            let technologies: Vec<String> = serde_json::from_str(&row.technologies_json).unwrap_or_default();
            let sample = sample_language(Path::new(&row.path), &technologies, SampleLimits::default());
            let now = self.now();
            self.cfg.db.write(|tx| {
                q::set_detected_language(
                    tx,
                    &q::SetDetectedLanguageParams {
                        language: (!sample.language.is_empty()).then(|| sample.language.clone()),
                        checked_at: Some(now),
                        id: row.id.clone(),
                    },
                )
                .db()?;
                if sample.modified > 0 {
                    pq::set_project_modified(
                        tx,
                        &pq::SetProjectModifiedParams {
                            modified_at: rusqlite::types::Value::Integer(sample.modified),
                            id: row.id.clone(),
                        },
                    )
                    .db()?;
                }
                Ok(())
            })?;
            done += 1;
        }
        if done > 0 {
            info!(projects = done, "languages detected");
            self.cfg
                .bus
                .publish(LANGUAGES_DETECTED, LanguagesDetected { count: done });
        }
        Ok(done)
    }
}
