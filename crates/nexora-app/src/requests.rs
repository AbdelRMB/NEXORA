//! The HTTP requests for the views: kept by project, filled with a profile
//! of its variables, and sent when the user asks.

use std::path::Path;
use std::sync::Arc;

use nexora_core::{AppError, Bus, ErrorCode, EventName, SystemClock};
use nexora_db::Db;
use nexora_environments::Profile;
use nexora_requests::{Answer, Draft, MAX_DESCRIPTION, Request, Requests, Sender, filled, read_openapi};

use crate::environments::EnvService;
use crate::projects::Projects;

/// The requests of a project changed.
pub const REQUESTS_CHANGED: EventName = EventName::new("requests.changed");

/// The requests.
#[derive(Clone, Debug)]
pub struct RequestService {
    store: Requests,
    sender: Sender,
    environments: EnvService,
    projects: Projects,
    bus: Bus,
}

impl RequestService {
    /// The requests of `db`, with the variables of `environments`.
    #[must_use]
    pub fn new(db: Arc<Db>, environments: EnvService, projects: Projects, bus: Bus) -> Self {
        Self {
            store: Requests::new(db, Arc::new(SystemClock)),
            sender: Sender::default(),
            environments,
            projects,
            bus,
        }
    }

    fn changed<T>(&self, result: Result<T, AppError>) -> Result<T, AppError> {
        if result.is_ok() {
            self.bus.publish(REQUESTS_CHANGED, ());
        }
        result
    }

    /// The requests of a project.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn list(&self, project: &str) -> Result<Vec<Request>, AppError> {
        self.store.list(project)
    }

    /// The profiles of variables of a project, the default first.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn profiles(&self, project: &str) -> Result<Vec<Profile>, AppError> {
        self.environments.profiles(project)
    }

    /// Adds a request; gives its id.
    ///
    /// # Errors
    ///
    /// Those of [`Requests::add`].
    pub fn add(&self, project: &str, draft: Draft) -> Result<String, AppError> {
        let mut ids = self.changed(self.store.add(project, vec![draft]))?;
        ids.pop().ok_or_else(|| AppError::new(ErrorCode::Internal))
    }

    /// Writes a request again. Nothing is told: only the view that writes it
    /// shows it.
    ///
    /// # Errors
    ///
    /// Those of [`Requests::save`].
    pub fn save(&self, id: &str, draft: Draft) -> Result<(), AppError> {
        self.store.save(id, draft)
    }

    /// Removes a request.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn delete(&self, id: &str) -> Result<(), AppError> {
        self.changed(self.store.delete(id))
    }

    /// The `OpenAPI` descriptions found in the folder of a project.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn descriptions(&self, project: &str) -> Result<Vec<String>, AppError> {
        let root = self.projects.repository().get(project)?.path;
        Ok(nexora_requests::descriptions(Path::new(&root)))
    }

    /// Adds the requests of a description: one of [`Self::descriptions`], or
    /// a file the user chose. Gives how many.
    ///
    /// # Errors
    ///
    /// `REQUEST_DESCRIPTION_INVALID`, `PATH_*`, those of [`Requests::add`].
    pub fn import(&self, project: &str, file: &Path) -> Result<usize, AppError> {
        let file = if file.is_absolute() {
            file.to_path_buf()
        } else {
            let known = self.descriptions(project)?;
            if !known.iter().any(|k| Path::new(k) == file) {
                return Err(AppError::new(ErrorCode::PathNotFound));
            }
            Path::new(&self.projects.repository().get(project)?.path).join(file)
        };
        let failed =
            |e: &std::io::Error| AppError::new(ErrorCode::of_io(e)).param("path", file.to_string_lossy());
        if std::fs::metadata(&file).map_err(|e| failed(&e))?.len() > MAX_DESCRIPTION {
            return Err(AppError::new(ErrorCode::RequestDescriptionInvalid));
        }
        let bytes = std::fs::read(&file).map_err(|e| failed(&e))?;
        let text =
            String::from_utf8(bytes).map_err(|_| AppError::new(ErrorCode::RequestDescriptionInvalid))?;
        let added = self.changed(self.store.add(project, read_openapi(&text)?))?;
        Ok(added.len())
    }

    /// Sends `draft` with the variables of `profile`. Only on a click of the
    /// user; nothing of the answer is kept.
    ///
    /// # Errors
    ///
    /// `REQUEST_*`, `INVALID_ARGUMENT`, database and vault errors.
    pub fn send(&self, profile: Option<&str>, draft: &Draft) -> Result<Answer, AppError> {
        let vars = profile.map_or_else(|| Ok(Vec::new()), |p| self.environments.resolved(p))?;
        let ready = filled(draft, &|name| {
            let (_, value) = vars.iter().find(|(key, _)| key == name)?;
            Some(value.reveal().to_string())
        })?;
        self.sender.send(&ready)
    }
}
