//! The extensions the user added: installed from a file, run alone, and
//! answered only what they were allowed.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use nexora_core::events::EventName;
use nexora_core::{AppError, Bus, CancelToken, ErrorCode};
use nexora_db::Db;
use nexora_plugins::protocol::{Call, Event, HttpCall, Reply, answer};
use nexora_plugins::{Host, Installed, Manifest, Package, Point, package};
use nexora_requests::{Ready, Sender};
use nexora_updates::catalogue::Listed;
use serde_json::{Value, json};

use crate::extensions::Extensions;
use crate::files::Files;
use crate::git::GitService;
use crate::projects::Projects;

/// An extension sent a notification.
pub const PLUGIN_NOTIFIED: EventName = EventName::new("plugins.notified");

/// Most notifications for one event.
const MAX_NOTIFIED: u32 = 3;
/// Longest notification, in characters.
const MAX_NOTICE: usize = 200;
/// Most files listed.
const MAX_FILES: usize = 20_000;

/// The payload of [`PLUGIN_NOTIFIED`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginNotified {
    /// The name of the extension.
    pub name: String,
    /// What it says.
    pub text: String,
}

/// What the service needs.
#[derive(Debug)]
pub struct Deps {
    /// The database.
    pub db: Arc<Db>,
    /// The events.
    pub bus: Bus,
    /// Which extensions are on.
    pub extensions: Extensions,
    /// The projects.
    pub projects: Projects,
    /// Their files.
    pub files: Files,
    /// Their repositories.
    pub git: GitService,
}

/// The extensions the user added. Every method but the ones that only name
/// things blocks.
#[derive(Clone)]
pub struct Plugins {
    installed: Installed,
    bus: Bus,
    extensions: Extensions,
    projects: Projects,
    files: Files,
    git: GitService,
    sender: Sender,
    packages: Arc<Mutex<HashMap<String, Package>>>,
}

impl std::fmt::Debug for Plugins {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Plugins").finish_non_exhaustive()
    }
}

/// A file read, before the user agrees to install it.
#[derive(Clone, Debug)]
pub struct Candidate {
    /// What it holds.
    pub package: Package,
    /// The version it replaces.
    pub replaces: Option<String>,
    /// It comes from the catalogue of NEXORA.
    pub listed: bool,
    file: Vec<u8>,
}

/// A page or a command of an extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The extension.
    pub extension: String,
    /// The page or the command.
    pub id: String,
    /// A command, not a page.
    pub command: bool,
}

impl Entry {
    /// A stable identifier for the palette.
    #[must_use]
    pub fn key(&self) -> uuid::Uuid {
        use sha2::Digest;
        let digest = sha2::Sha256::digest(format!("{} {}", self.command, self.id));
        let mut bytes = [0; 16];
        bytes.copy_from_slice(&digest[..16]);
        uuid::Uuid::from_bytes(bytes)
    }
}

/// The pages and the commands of an extension.
#[must_use]
pub fn entries(manifest: &Manifest) -> Vec<Entry> {
    [Point::View, Point::Command]
        .into_iter()
        .flat_map(|point| {
            manifest.contributes.at(point).iter().map(move |id| Entry {
                extension: manifest.id.clone(),
                id: id.clone(),
                command: point == Point::Command,
            })
        })
        .collect()
}

impl Plugins {
    /// Finds the extensions kept in the database, in the state the user
    /// left them.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn new(deps: Deps) -> Result<Self, AppError> {
        let installed = Installed::new(deps.db);
        let mut packages = HashMap::new();
        for package in installed.packages()? {
            deps.extensions.restore(package.manifest.clone())?;
            packages.insert(package.manifest.id.clone(), package);
        }
        Ok(Self {
            installed,
            bus: deps.bus,
            extensions: deps.extensions,
            projects: deps.projects,
            files: deps.files,
            git: deps.git,
            sender: Sender::new(std::time::Duration::from_secs(15)),
            packages: Arc::new(Mutex::new(packages)),
        })
    }

    fn package(&self, id: &str) -> Option<Package> {
        let packages = self.packages.lock().unwrap_or_else(PoisonError::into_inner);
        packages.get(id).cloned()
    }

    /// The key of the author of an extension, as it is shown.
    #[must_use]
    pub fn fingerprint(&self, id: &str) -> Option<String> {
        self.package(id).map(|p| p.fingerprint())
    }

    /// Reads the file the user chose. Nothing is installed yet.
    ///
    /// # Errors
    ///
    /// `PLUGIN_INVALID`, `PLUGIN_INCOMPATIBLE`, the `PATH_*` codes.
    pub fn read(&self, file: &Path) -> Result<Candidate, AppError> {
        let invalid = |reason: &str| AppError::new(ErrorCode::PluginInvalid).param("reason", reason);
        let size = std::fs::metadata(file).map_err(|e| invalid("format").with_cause(e.kind().to_string()))?;
        if !size.is_file() || size.len() > package::MAX_FILE as u64 {
            return Err(invalid("size"));
        }
        let file = std::fs::read(file).map_err(|e| invalid("format").with_cause(e.kind().to_string()))?;
        self.candidate(file, false)
    }

    /// Reads an extension of the catalogue, downloaded. Nothing is
    /// installed yet.
    ///
    /// # Errors
    ///
    /// As [`Plugins::read`]; `PLUGIN_INVALID` when it is not the one listed.
    pub fn read_listed(&self, listed: &Listed, file: Vec<u8>) -> Result<Candidate, AppError> {
        let candidate = self.candidate(file, true)?;
        let manifest = &candidate.package.manifest;
        if manifest.id != listed.id || manifest.version.to_string() != listed.version {
            return Err(AppError::new(ErrorCode::PluginInvalid).param("reason", "catalogue"));
        }
        Ok(candidate)
    }

    fn candidate(&self, file: Vec<u8>, listed: bool) -> Result<Candidate, AppError> {
        let package = Package::open(&file)?;
        let current = self.package(&package.manifest.id);
        if let Some(current) = &current {
            package.replaces(current)?;
        }
        Ok(Candidate {
            package,
            replaces: current.map(|c| c.manifest.version.to_string()),
            listed,
            file,
        })
    }

    /// Installs and turns on an extension whose permissions the user has
    /// just accepted.
    ///
    /// # Errors
    ///
    /// Those of [`Installed::save`], [`Package::replaces`] and of the
    /// registry.
    pub fn install(&self, candidate: Candidate) -> Result<(), AppError> {
        let Candidate { package, file, .. } = candidate;
        let id = package.manifest.id.clone();
        // Another version may have come since the file was read.
        if let Some(current) = self.package(&id) {
            package.replaces(&current)?;
        }
        self.installed.save(&package, &file)?;
        let manifest = package.manifest.clone();
        self.packages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, package);
        self.extensions.install(manifest)
    }

    /// Removes an extension and all it keeps.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn uninstall(&self, id: &str) -> Result<(), AppError> {
        self.extensions.uninstall(id)?;
        self.packages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        self.installed.remove(id)
    }

    /// Gives an event to an extension that is on; its answer. One that
    /// fails is turned off.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`: it is off or gone; `PLUGIN_FAILED`; database errors.
    pub fn run(&self, id: &str, event: &Event, language: &str) -> Result<Reply, AppError> {
        let package = self
            .package(id)
            .filter(|_| self.extensions.enabled(id))
            .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
        let mut reply = Reply::default();
        self.extensions
            .run(id, || {
                let host = AppHost {
                    plugins: self,
                    id,
                    name: &package.manifest.name,
                    files: HashMap::new(),
                    notified: 0,
                };
                let message = package.program.run(event.message(language), Box::new(host));
                reply = Reply::read(&message?)?;
                Ok(())
            })
            .inspect_err(|e| {
                tracing::warn!(extension = id, error = %e, "extension stopped");
                // A panic has turned it off already.
                if self.extensions.enabled(id)
                    && let Err(e) = self.extensions.fail(id, ErrorCode::PluginFailed)
                {
                    tracing::error!(extension = id, error = %e, "extension not turned off");
                }
            })?;
        Ok(reply)
    }
}

/// Whether the name of a file says that it holds secrets: an extension
/// never reads it, whatever it was allowed.
fn holds_secrets(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    let name = path.rsplit('/').next().unwrap_or_default();
    let ends = |list: &[&str]| list.iter().any(|e| name.ends_with(e));
    (name.starts_with(".env") && !ends(&[".example", ".sample", ".template"]))
        || ends(&[
            ".pem",
            ".key",
            ".pfx",
            ".p12",
            ".jks",
            ".keystore",
            ".kdbx",
            ".ppk",
        ])
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
        || name.starts_with("id_ecdsa")
        || name.contains("credentials")
        || name.contains("secret")
        || matches!(
            name,
            ".npmrc" | ".netrc" | "_netrc" | ".pypirc" | ".pgpass" | ".htpasswd"
        )
        || path.split('/').any(|part| part == ".git")
}

/// Answers the calls of one run.
struct AppHost<'a> {
    plugins: &'a Plugins,
    id: &'a str,
    name: &'a str,
    /// The files of the projects read, that may be read.
    files: HashMap<String, HashSet<String>>,
    notified: u32,
}

fn invalid(field: &str) -> AppError {
    AppError::new(ErrorCode::InvalidArgument).param("field", field)
}

impl AppHost<'_> {
    fn answer(&mut self, message: &[u8]) -> Result<Value, AppError> {
        let call = Call::read(message)?;
        self.plugins.extensions.check(self.id, &call.permission()?)?;
        let plugins = self.plugins;
        match call {
            Call::Projects {} => {
                let projects = plugins.projects.names()?;
                Ok(projects
                    .into_iter()
                    .map(|(id, name)| json!({ "id": id, "name": name }))
                    .collect())
            }
            Call::GitStatus { project } => {
                let status = plugins.git.status(&project)?;
                let counts = status.counts();
                let distance = status.ahead_behind.as_ref();
                Ok(json!({
                    "branch": status.head.branch,
                    "staged": counts.staged,
                    "unstaged": counts.unstaged,
                    "untracked": counts.untracked,
                    "conflicts": counts.conflicts,
                    "ahead": distance.map(|d| d.ahead),
                    "behind": distance.map(|d| d.behind),
                }))
            }
            Call::Files { project } => {
                let mut names: Vec<&String> = self.files(&project)?.iter().collect();
                names.sort();
                names.truncate(MAX_FILES);
                Ok(json!(names))
            }
            Call::ReadFile { project, path } => {
                // Only a path of the list: no other way to write the name of
                // a file that is not in it.
                if !self.files(&project)?.contains(&path) {
                    return Err(AppError::new(ErrorCode::NotFound));
                }
                Ok(json!(plugins.files.open(&project, &path)?.text))
            }
            Call::Notify { text } => self.notify(&text),
            Call::Keys {} => Ok(json!(plugins.installed.keys(self.id)?)),
            Call::Get { key } => Ok(json!(plugins.installed.get(self.id, &key)?)),
            Call::Set { key, value } => {
                plugins.installed.set(self.id, &key, value.as_deref())?;
                Ok(Value::Null)
            }
            Call::Http(http) => self.send(http),
        }
    }

    fn files(&mut self, project: &str) -> Result<&HashSet<String>, AppError> {
        if !self.files.contains_key(project) {
            let names = self.plugins.files.names(project, &CancelToken::new())?;
            let names = names.into_iter().filter(|n| !holds_secrets(n)).collect();
            self.files.insert(project.to_string(), names);
        }
        self.files
            .get(project)
            .ok_or_else(|| AppError::new(ErrorCode::NotFound))
    }

    fn notify(&mut self, text: &str) -> Result<Value, AppError> {
        self.notified += 1;
        if self.notified > MAX_NOTIFIED {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "call"));
        }
        let bidi = |c: char| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
        let text: String = text
            .chars()
            .filter(|c| !c.is_control() && !bidi(*c))
            .take(MAX_NOTICE)
            .collect();
        if text.trim().is_empty() {
            return Err(invalid("text"));
        }
        let name = self.name.to_string();
        self.plugins
            .bus
            .publish(PLUGIN_NOTIFIED, PluginNotified { name, text });
        Ok(Value::Null)
    }

    fn send(&self, http: HttpCall) -> Result<Value, AppError> {
        // `Host` would reach another site of the same server; the others
        // are written by the sender.
        let refused = [
            "host",
            "content-length",
            "transfer-encoding",
            "connection",
            "upgrade",
        ];
        let named = |name: &String| refused.iter().any(|r| name.eq_ignore_ascii_case(r));
        if http.headers.keys().any(named) {
            return Err(invalid("headers"));
        }
        let answer = self.plugins.sender.send(&Ready {
            method: http.method,
            url: http.url,
            headers: http.headers.into_iter().collect(),
            body: http.body,
        })?;
        Ok(json!({ "status": answer.status, "headers": answer.headers, "body": answer.text() }))
    }
}

impl Host for AppHost<'_> {
    fn call(&mut self, message: &[u8]) -> Vec<u8> {
        answer(self.answer(message))
    }

    fn refuse(&mut self, code: ErrorCode) -> Vec<u8> {
        answer(Err(AppError::new(code)))
    }

    fn log(&mut self, line: &str) {
        tracing::info!(extension = self.id, line, "log of an extension");
    }
}

#[cfg(test)]
mod tests {
    use nexora_plugins::{AuthorKey, Permission};

    use super::*;

    const ID: &str = "com.example.test";

    fn started() -> (tempfile::TempDir, crate::startup::Services) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        let paths =
            nexora_platform::paths::AppPaths::resolve(|key| (key == "NEXORA_DATA_DIR").then(|| root.clone()));
        let services = crate::startup::start(paths.unwrap()).unwrap();
        (dir, services)
    }

    /// Installs an extension with these permissions, whose code is `body`.
    fn install(dir: &Path, plugins: &Plugins, version: &str, permissions: &[&str], body: &str) {
        let manifest = json!({
            "id": ID, "name": "Test", "version": version, "engine": "^1.1",
            "description": "A test.", "author": "Example", "license": "MIT",
            "permissions": permissions,
        });
        let code = format!(
            r#"(module (import "nexora" "answer" (func $answer (param i32 i32)))
                (memory (export "memory") 1) (data (i32.const 0) "{{}}")
                (func (export "nexora_run") (param i32) {body}))"#
        );
        let code = wat::parse_str(code).unwrap();
        let file = Package::build(&manifest.to_string(), &code, &AuthorKey::from_bytes(&[7; 32])).unwrap();
        let path = dir.join("test.dwx");
        std::fs::write(&path, file).unwrap();
        plugins.install(plugins.read(&path).unwrap()).unwrap();
    }

    const ANSWERS: &str = "(call $answer (i32.const 0) (i32.const 2))";

    fn host(plugins: &Plugins) -> AppHost<'_> {
        AppHost {
            plugins,
            id: ID,
            name: "Test",
            files: HashMap::new(),
            notified: 0,
        }
    }

    fn ask(host: &mut AppHost<'_>, call: &Value) -> Result<Value, ErrorCode> {
        host.answer(call.to_string().as_bytes()).map_err(|e| e.code())
    }

    #[test]
    fn an_extension_gets_only_what_it_was_allowed() {
        let (dir, services) = started();
        let plugins = &services.plugins;
        let project = dir.path().join("demo");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("a.txt"), "hello").unwrap();
        std::fs::write(project.join(".env"), "TOKEN=1").unwrap();
        let service = services.discovery.service();
        let id = service.add_project(&project.display().to_string()).unwrap();
        install(
            dir.path(),
            plugins,
            "1.0.0",
            &["projects:read", "files:read:project", "storage:own"],
            ANSWERS,
        );
        let mut host = host(plugins);
        let list = ask(&mut host, &json!({ "call": "projects.list" })).unwrap();
        assert_eq!(list, json!([{ "id": id, "name": "demo" }]), "no path");
        let files = ask(&mut host, &json!({ "call": "files.list", "project": id })).unwrap();
        assert_eq!(files, json!(["a.txt"]));
        let mut read = |path: &str| {
            ask(
                &mut host,
                &json!({ "call": "files.read", "project": id, "path": path }),
            )
        };
        assert_eq!(read("a.txt"), Ok(json!("hello")));
        for path in [".env", "./.env", "../demo/a.txt", ".env::$DATA", "ENV~1", "A.TXT"] {
            assert_eq!(read(path), Err(ErrorCode::NotFound), "{path}");
        }
        let kept = json!({ "call": "storage.set", "key": "k", "value": "v" });
        ask(&mut host, &kept).unwrap();
        let get = json!({ "call": "storage.get", "key": "k" });
        assert_eq!(ask(&mut host, &get), Ok(json!("v")));

        let denied = Err(ErrorCode::PluginPermissionDenied);
        for call in [
            json!({ "call": "git.status", "project": id }),
            json!({ "call": "notifications.send", "text": "x" }),
            json!({ "call": "http.send", "url": "https://example.com/" }),
        ] {
            assert_eq!(ask(&mut host, &call), denied, "{call}");
        }
        let extensions = &services.extensions;
        extensions.revoke(ID, &Permission::StorageOwn).unwrap();
        assert_eq!(ask(&mut host, &get), denied, "taken back");

        // Removed with all it kept.
        plugins.uninstall(ID).unwrap();
        assert!(extensions.list().iter().all(|e| e.manifest.id != ID));
        assert_eq!(plugins.installed.get(ID, "k").unwrap(), None);
    }

    #[test]
    fn an_extension_cannot_flood_nor_reach_another_site() {
        let (dir, services) = started();
        let plugins = &services.plugins;
        install(
            dir.path(),
            plugins,
            "1.0.0",
            &["notifications:send", "network:example.com"],
            ANSWERS,
        );
        let mut host = host(plugins);
        let notify = json!({ "call": "notifications.send", "text": "x" });
        for _ in 0..MAX_NOTIFIED {
            ask(&mut host, &notify).unwrap();
        }
        assert_eq!(ask(&mut host, &notify), Err(ErrorCode::InvalidArgument));
        let named = json!({ "call": "http.send", "url": "https://example.com/",
            "headers": { "HOST": "example.org" } });
        assert_eq!(ask(&mut host, &named), Err(ErrorCode::InvalidArgument));
        let other = json!({ "call": "http.send", "url": "https://example.org/" });
        assert_eq!(ask(&mut host, &other), Err(ErrorCode::PluginPermissionDenied));
    }

    #[test]
    fn an_extension_that_fails_is_turned_off_and_an_update_repairs_it() {
        let (dir, services) = started();
        let plugins = &services.plugins;
        let event = Event::View { id: "x".into() };
        install(dir.path(), plugins, "1.0.0", &[], "unreachable");
        assert!(services.extensions.enabled(ID));
        let e = plugins.run(ID, &event, "en").unwrap_err();
        assert_eq!(e.code(), ErrorCode::PluginFailed);
        assert!(!services.extensions.enabled(ID));
        assert_eq!(
            plugins.run(ID, &event, "en").unwrap_err().code(),
            ErrorCode::NotFound
        );

        install(dir.path(), plugins, "1.0.1", &[], ANSWERS);
        assert_eq!(plugins.run(ID, &event, "en").unwrap(), Reply::default());
        // Found again at the next start.
        let again = Plugins::new(Deps {
            db: services.db.clone(),
            bus: services.bus.clone(),
            extensions: Extensions::new(services.db.clone(), services.bus.clone()).unwrap(),
            projects: services.projects.clone(),
            files: services.files.clone(),
            git: services.git.clone(),
        });
        assert_eq!(again.unwrap().run(ID, &event, "en").unwrap(), Reply::default());
    }

    #[test]
    fn files_that_hold_secrets_are_never_given() {
        for path in [
            ".env",
            "app/.env.local",
            ".ENV",
            "certs/server.pem",
            "id_rsa",
            "a/.git/config",
            ".npmrc",
            "aws-credentials.json",
            "client_secret.json",
        ] {
            assert!(holds_secrets(path), "{path}");
        }
        for path in [
            ".env.example",
            "src/main.rs",
            "README.md",
            ".gitignore",
            "environment.ts",
        ] {
            assert!(!holds_secrets(path), "{path}");
        }
    }
}
