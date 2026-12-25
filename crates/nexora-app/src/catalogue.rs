//! The extensions of NEXORA that can be installed, read on the update
//! server.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use nexora_core::{AppError, ErrorCode};
use nexora_plugins::API_VERSION;
use nexora_updates::catalogue::{self, Listed};
use nexora_updates::manifest::PublicKey;
use nexora_updates::server::Server;

/// How long a catalogue read is shown again as it is.
const FRESH: Duration = Duration::from_mins(30);

struct Source {
    server: Server,
    key: PublicKey,
    community: Option<PublicKey>,
    read: Mutex<Option<(Instant, Arc<Vec<Listed>>)>>,
}

/// The catalogue. Cheap to clone.
#[derive(Clone)]
pub struct Catalogue(Option<Arc<Source>>);

impl std::fmt::Debug for Catalogue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Catalogue").field(&self.0.is_some()).finish()
    }
}

/// What is wrong with an extension, not with an update.
fn about_extension(e: AppError) -> AppError {
    if e.code() == ErrorCode::UpdateInvalid {
        AppError::new(ErrorCode::PluginInvalid)
            .param("reason", "catalogue")
            .with_cause(e.to_string())
    } else {
        e
    }
}

impl Source {
    /// The extensions accepted on the site. Without them, those of NEXORA
    /// are still offered.
    fn community(&self) -> Vec<Listed> {
        let Some(key) = &self.community else {
            return Vec::new();
        };
        let read = || match self.server.community()? {
            Some(bytes) => catalogue::open(&bytes, key),
            None => Ok(Vec::new()),
        };
        read().unwrap_or_else(|e| {
            tracing::warn!(error = %e, "the extensions of the site cannot be read");
            Vec::new()
        })
    }
}

impl Catalogue {
    /// The catalogue at `url`, signed by `key`; without them, there is none.
    /// `community`: the key of the extensions accepted on the site.
    #[must_use]
    pub fn new(url: Option<&str>, key: Option<PublicKey>, community: Option<PublicKey>) -> Self {
        let source = url.zip(key).and_then(|(url, key)| {
            Some(Source {
                server: Server::new(url).ok()?,
                key,
                community,
                read: Mutex::default(),
            })
        });
        Self(source.map(Arc::new))
    }

    /// Whether this build has one.
    #[must_use]
    pub const fn exists(&self) -> bool {
        self.0.is_some()
    }

    /// The extensions this version can run; `again`: even if they were read
    /// a moment ago. Blocks.
    ///
    /// # Errors
    ///
    /// `UPDATE_UNAVAILABLE`, `PLUGIN_INVALID`.
    pub fn list(&self, again: bool) -> Result<Arc<Vec<Listed>>, AppError> {
        let Some(source) = &self.0 else {
            return Ok(Arc::default());
        };
        let mut read = source.read.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((at, list)) = read.as_ref()
            && !again
            && at.elapsed() < FRESH
        {
            return Ok(list.clone());
        }
        // No catalogue on the server: nothing published yet.
        let own = match source.server.catalogue()? {
            Some(bytes) => catalogue::open(&bytes, &source.key).map_err(about_extension)?,
            None => Vec::new(),
        };
        let mut list = catalogue::merge(own, source.community());
        let api = API_VERSION.to_string();
        list.retain(|e| e.accepts(&api));
        let list = Arc::new(list);
        *read = Some((Instant::now(), list.clone()));
        Ok(list)
    }

    /// The file of an extension of the list. Blocks.
    ///
    /// # Errors
    ///
    /// `UPDATE_UNAVAILABLE`, `PLUGIN_INVALID`.
    pub fn file(&self, extension: &Listed) -> Result<Vec<u8>, AppError> {
        let source = self
            .0
            .as_ref()
            .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
        source.server.extension(&extension.file).map_err(about_extension)
    }
}
