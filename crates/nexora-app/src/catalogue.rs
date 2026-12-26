//! The extensions of NEXORA that can be installed, read on the update
//! server.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use nexora_core::{AppError, ErrorCode};
use nexora_plugins::API_VERSION;
use nexora_updates::catalogue::{self, Listed, Ratings};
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
    /// The extensions accepted on the site, and the ratings. Without them,
    /// those of NEXORA are still offered.
    fn community(&self) -> (Vec<Listed>, Ratings) {
        let Some(key) = &self.community else {
            return Default::default();
        };
        let read = || match self.server.community()? {
            Some(bytes) => catalogue::open_rated(&bytes, key),
            None => Ok(Default::default()),
        };
        read().unwrap_or_else(|e| {
            tracing::warn!(error = %e, "the extensions of the site cannot be read");
            Default::default()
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
        let (community, ratings) = source.community();
        let mut list = catalogue::merge(own, community, &ratings);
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

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};

    use nexora_updates::catalogue::Rating;
    use nexora_updates::manifest::{Installer, Notes, SecretKey};

    use super::*;

    /// Serves `files` by name, on this computer.
    fn serve(files: Vec<(&'static str, String)>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let head: Vec<String> = lines
                    .map_while(Result::ok)
                    .take_while(|l| !l.is_empty())
                    .collect();
                let found = files.iter().find(|(name, _)| head[0].contains(name));
                let (status, body) = found.map_or((404, ""), |(_, body)| (200, body));
                let length = body.len();
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} x\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
                );
            }
        });
        url
    }

    #[test]
    fn the_ratings_of_the_site_reach_the_extensions_of_nexora() {
        let text = |en: &str| Notes {
            en: en.into(),
            fr: String::new(),
        };
        let own = Listed {
            id: "app.nexora.todos".into(),
            name: text("To-do finder"),
            version: "1.0.0".into(),
            engine: "^1.0".into(),
            author: "NEXORA".into(),
            description: text("Finds."),
            permissions: Vec::new(),
            file: Installer {
                file: "app.nexora.todos-1.0.0.dwx".into(),
                size: 1,
                sha256: "a".repeat(64),
            },
            rating: None,
        };
        let (key, site) = (SecretKey::from_bytes(&[1; 32]), SecretKey::from_bytes(&[2; 32]));
        let rating = Rating {
            tenths: 45,
            count: 12,
        };
        let ratings = Ratings::from([(own.id.clone(), rating)]);
        let read = |signer: &SecretKey| {
            let url = serve(vec![
                (catalogue::FILE, catalogue::sign(vec![own.clone()], &key).unwrap()),
                (
                    catalogue::COMMUNITY_FILE,
                    catalogue::sign_rated(Vec::new(), ratings.clone(), signer).unwrap(),
                ),
            ]);
            let source = Catalogue::new(Some(&url), Some(key.public_key()), Some(site.public_key()));
            source.list(false).unwrap()[0].rating
        };
        assert_eq!(read(&site), Some(rating));
        // Not signed by the site: the extension stays, without a rating.
        assert_eq!(read(&key), None);
    }
}
