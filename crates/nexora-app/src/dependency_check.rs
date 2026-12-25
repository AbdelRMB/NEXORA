//! Looks for newer versions and known vulnerabilities of the dependencies
//! of a project. Nothing leaves the computer before the user agrees, and
//! only the names and versions of public packages do.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use nexora_core::{AppError, ErrorCode};
use nexora_projects::packages::{Ecosystem, Package};
use nexora_registry::{Advisory, Client, System};
use nexora_settings::{Registry, definitions};

/// Packages asked at once.
const WORKERS: usize = 8;
/// Packages asked for a project at most.
pub const MAX_PACKAGES: usize = 1_000;
/// How long an answer is kept, in memory only.
const FRESH: Duration = Duration::from_hours(1);

/// What is known of a package.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Finding {
    /// Its newest version; `None` when nobody published it.
    pub latest: Option<String>,
    /// The version used comes before.
    pub outdated: bool,
    /// The vulnerabilities of the version used, the worst first.
    pub advisories: Vec<Advisory>,
}

/// What was found, by package.
pub type Findings = HashMap<Package, Finding>;

struct Inner {
    settings: Arc<Registry>,
    server: String,
    known: Mutex<HashMap<Package, (Instant, Finding)>>,
    advisories: Mutex<HashMap<String, Advisory>>,
}

/// Asks what is published. Clones share what they learnt. Blocks: views
/// call it from a background task.
#[derive(Clone)]
pub struct DependencyCheck {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for DependencyCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DependencyCheck").finish_non_exhaustive()
    }
}

const fn system(ecosystem: Ecosystem) -> System {
    match ecosystem {
        Ecosystem::Npm => System::Npm,
        Ecosystem::Cargo => System::Cargo,
        Ecosystem::Go => System::Go,
        Ecosystem::PyPi => System::PyPi,
        Ecosystem::Maven => System::Maven,
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl DependencyCheck {
    /// Asks `server` ([`nexora_registry::SERVER`] but in tests).
    #[must_use]
    pub fn new(settings: Arc<Registry>, server: String) -> Self {
        Self {
            inner: Arc::new(Inner {
                settings,
                server,
                known: Mutex::default(),
                advisories: Mutex::default(),
            }),
        }
    }

    /// Whether the user agreed.
    #[must_use]
    pub fn allowed(&self) -> bool {
        self.inner.settings.bool(definitions::CHECK_DEPENDENCIES)
    }

    /// The user agrees; the settings take it back.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn allow(&self) -> Result<(), AppError> {
        self.inner
            .settings
            .set(&[(definitions::CHECK_DEPENDENCIES, true.into())])
    }

    fn advisory(&self, client: &Client, id: &str) -> Result<Advisory, AppError> {
        if let Some(known) = lock(&self.inner.advisories).get(id) {
            return Ok(known.clone());
        }
        let advisory = client.advisory(id)?;
        lock(&self.inner.advisories).insert(id.to_string(), advisory.clone());
        Ok(advisory)
    }

    fn ask(&self, client: &Client, package: &Package) -> Result<Finding, AppError> {
        if let Some((at, finding)) = lock(&self.inner.known).get(package)
            && at.elapsed() < FRESH
        {
            return Ok(finding.clone());
        }
        let system = system(package.ecosystem);
        let latest = client.latest(system, &package.name)?;
        let mut advisories: Vec<Advisory> = Vec::new();
        if latest.is_some() && !package.version.is_empty() {
            for id in client.advisories(system, &package.name, &package.version)? {
                let found = self.advisory(client, &id)?;
                match advisories.iter_mut().find(|a| a.same(&found)) {
                    // Told twice: the one with a score says more.
                    Some(first) if first.score < found.score => *first = found,
                    Some(_) => {}
                    None => advisories.push(found),
                }
            }
        }
        advisories.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.id.cmp(&b.id)));
        let finding = Finding {
            outdated: latest
                .as_deref()
                .is_some_and(|l| nexora_registry::is_newer(l, &package.version)),
            latest,
            advisories,
        };
        lock(&self.inner.known).insert(package.clone(), (Instant::now(), finding.clone()));
        Ok(finding)
    }

    /// Asks for each of `packages`, [`MAX_PACKAGES`] at most. The first
    /// failure stops everything: the service cannot be reached.
    ///
    /// # Errors
    ///
    /// `PERMISSION_DENIED` (the user did not agree), `REGISTRY_UNAVAILABLE`.
    pub fn check(&self, packages: &[Package]) -> Result<Findings, AppError> {
        if !self.allowed() {
            return Err(AppError::new(ErrorCode::PermissionDenied));
        }
        let client = Client::new(&self.inner.server)?;
        let packages = &packages[..packages.len().min(MAX_PACKAGES)];
        let next = AtomicUsize::new(0);
        let findings = Mutex::new(Findings::new());
        let failed: Mutex<Option<AppError>> = Mutex::new(None);
        std::thread::scope(|scope| {
            for _ in 0..WORKERS.min(packages.len()) {
                scope.spawn(|| {
                    while let Some(package) = packages.get(next.fetch_add(1, Ordering::Relaxed)) {
                        if lock(&failed).is_some() {
                            return;
                        }
                        match self.ask(&client, package) {
                            Ok(finding) => {
                                lock(&findings).insert(package.clone(), finding);
                            }
                            // A name the service cannot be asked for.
                            Err(e) if e.code() == ErrorCode::InvalidArgument => {}
                            Err(e) => {
                                lock(&failed).get_or_insert(e);
                                return;
                            }
                        }
                    }
                });
            }
        });
        match failed.into_inner().unwrap_or_else(PoisonError::into_inner) {
            Some(e) => Err(e),
            None => Ok(findings.into_inner().unwrap_or_else(PoisonError::into_inner)),
        }
    }
}

#[cfg(test)]
mod tests {
    use nexora_core::SystemClock;

    use super::*;

    #[test]
    fn nothing_is_asked_before_the_user_agrees() {
        let store = Box::new(nexora_settings::MemoryStore::default());
        let settings = Registry::new(definitions::all(), store, None, Arc::new(SystemClock)).unwrap();
        // Nobody listens there: an answer would be an error of its own.
        let service = DependencyCheck::new(Arc::new(settings), "http://127.0.0.1:9".into());
        let package = Package {
            ecosystem: Ecosystem::Npm,
            name: "react".into(),
            version: "19.1.0".into(),
            exact: true,
        };
        let refused = service.check(std::slice::from_ref(&package)).unwrap_err();
        assert_eq!(refused.code(), ErrorCode::PermissionDenied);
        service.allow().unwrap();
        let unreachable = service.check(&[package]).unwrap_err();
        assert_eq!(unreachable.code(), ErrorCode::RegistryUnavailable);
    }
}
