//! The extensions known, their state and their permissions.
//!
//! An extension that fails is turned off and told so; the others and the
//! application go on.

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::SystemTime;

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Clock, ErrorCode};
use nexora_db::queries::plugins as q;
use nexora_db::{Db, DbResultExt};

use crate::manifest::{Manifest, Point};
use crate::permission::Permission;

/// Entries of the journal shown for an extension.
const JOURNAL: i64 = 50;

/// The manifests of the modules delivered with the application.
#[must_use]
pub fn internal() -> [&'static str; 10] {
    [
        include_str!("../internal/github.json"),
        include_str!("../internal/tasks.json"),
        include_str!("../internal/notes.json"),
        include_str!("../internal/snippets.json"),
        include_str!("../internal/environments.json"),
        include_str!("../internal/statistics.json"),
        include_str!("../internal/forges.json"),
        include_str!("../internal/docker.json"),
        include_str!("../internal/kubernetes.json"),
        include_str!("../internal/databases.json"),
    ]
}

/// The modules that are off until the user turns them on: not everyone has
/// what they are for.
const OPTIONAL: &[&str] = &[
    "com.nexora.forges",
    "com.nexora.docker",
    "com.nexora.kubernetes",
    "com.nexora.databases",
];

/// Where an extension comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Delivered with the application, on by default but for a few:
    /// installing NEXORA accepts what it does.
    Internal,
    /// Added by the user: off, and without any permission, until they
    /// agree.
    Installed,
}

/// The state of an extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// On.
    Enabled,
    /// Off.
    Disabled,
    /// Written for another version of the extension API.
    Incompatible,
    /// Turned off after an error.
    Failed,
}

/// An extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extension {
    /// What it declares.
    pub manifest: Manifest,
    /// Where it comes from.
    pub origin: Origin,
    /// Whether it is on.
    pub state: State,
    /// What the user agreed to.
    pub granted: BTreeSet<Permission>,
}

/// Something that happened to an extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JournalEntry {
    /// `enabled`, `disabled`, `granted`, `revoked`, `denied` or `failed`.
    pub kind: String,
    /// The permission, or the code of the error; may be empty.
    pub detail: String,
    /// Unix milliseconds.
    pub at: i64,
}

/// The registry of the extensions.
#[derive(Debug)]
pub struct Registry {
    db: Arc<Db>,
    clock: Arc<dyn Clock>,
    extensions: RwLock<Vec<Extension>>,
}

impl Registry {
    /// The extensions of `manifests`, in the state the user left them. A
    /// manifest that cannot be read, or an identifier already taken, is
    /// logged and left out.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn new(db: Arc<Db>, clock: Arc<dyn Clock>, manifests: &[(Origin, &str)]) -> Result<Self, AppError> {
        let saved = db.read(|c| q::list_plugin_configurations(c).db())?;
        let mut extensions: Vec<Extension> = Vec::new();
        for (origin, text) in manifests {
            let manifest = match Manifest::parse(text) {
                Ok(m) => m,
                Err(e) => {
                    tracing::error!(error = ?e, "manifest of an extension refused");
                    continue;
                }
            };
            if extensions.iter().any(|e| e.manifest.id == manifest.id) {
                tracing::error!(extension = %manifest.id, "two extensions with the same identifier");
                continue;
            }
            let row = saved.iter().find(|r| r.plugin_id == manifest.id);
            extensions.push(read(manifest, *origin, row));
        }
        Ok(Self {
            db,
            clock,
            extensions: RwLock::new(extensions),
        })
    }

    fn with<T>(&self, f: impl FnOnce(&[Extension]) -> T) -> T {
        f(&self.extensions.read().unwrap_or_else(PoisonError::into_inner))
    }

    fn now(&self) -> i64 {
        let now: SystemTime = self.clock.now();
        unix_millis(now)
    }

    /// Every extension.
    #[must_use]
    pub fn list(&self) -> Vec<Extension> {
        self.with(<[Extension]>::to_vec)
    }

    /// An extension.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`.
    pub fn get(&self, id: &str) -> Result<Extension, AppError> {
        self.with(|list| list.iter().find(|e| e.manifest.id == id).cloned())
            .ok_or_else(|| AppError::new(ErrorCode::NotFound))
    }

    /// Whether an extension is on.
    #[must_use]
    pub fn enabled(&self, id: &str) -> bool {
        self.with(|list| {
            list.iter()
                .any(|e| e.manifest.id == id && e.state == State::Enabled)
        })
    }

    /// The extension that adds `id` at `point`; `None`: a part of the
    /// application itself.
    #[must_use]
    pub fn owner(&self, point: Point, id: &str) -> Option<Extension> {
        self.with(|list| {
            list.iter()
                .find(|e| e.manifest.contributes.at(point).contains(id))
                .cloned()
        })
    }

    /// Whether what is called `id` at `point` is offered: it belongs to the
    /// application, or to an extension that is on.
    #[must_use]
    pub fn offers(&self, point: Point, id: &str) -> bool {
        self.with(|list| {
            list.iter()
                .find(|e| e.manifest.contributes.at(point).contains(id))
                .is_none_or(|e| e.state == State::Enabled)
        })
    }

    /// Adds an extension of the user, off, or puts a new version in its
    /// place: it keeps the permissions it still asks for, and is off until
    /// [`Registry::enable`].
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`: the identifier of a module of the application;
    /// database errors.
    pub fn add(&self, manifest: Manifest) -> Result<(), AppError> {
        let id = manifest.id.clone();
        let current = self.get(&id).ok();
        if current.as_ref().is_some_and(|e| e.origin == Origin::Internal) {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "id"));
        }
        let mut extension = read(manifest, Origin::Installed, None);
        if let Some(current) = current {
            extension.granted = current
                .granted
                .intersection(&extension.manifest.permissions)
                .cloned()
                .collect();
        }
        let (state, granted) = (extension.state, extension.granted.clone());
        {
            let mut list = self.extensions.write().unwrap_or_else(PoisonError::into_inner);
            list.retain(|e| e.manifest.id != id);
            list.push(extension);
        }
        self.write(&id, state, granted)
    }

    /// Puts back an extension of the user kept in the database, in the state
    /// they left it.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn restore(&self, manifest: Manifest) -> Result<(), AppError> {
        if self.get(&manifest.id).is_ok() {
            tracing::error!(extension = %manifest.id, "two extensions with the same identifier");
            return Ok(());
        }
        let saved = self.db.read(|c| q::list_plugin_configurations(c).db())?;
        let row = saved.iter().find(|r| r.plugin_id == manifest.id);
        let extension = read(manifest, Origin::Installed, row);
        self.extensions
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .push(extension);
        Ok(())
    }

    /// Forgets an extension of the user. Its data are those of
    /// [`Installed`](crate::Installed).
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT` for a module of the application.
    pub fn remove(&self, id: &str) -> Result<(), AppError> {
        if self.get(id)?.origin == Origin::Internal {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "id"));
        }
        self.extensions
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|e| e.manifest.id != id);
        Ok(())
    }

    /// Turns an extension on. For one the user added, `accepted` is what
    /// they have just agreed to: all that the manifest asks for.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `PLUGIN_INCOMPATIBLE`, `PLUGIN_PERMISSION_DENIED`
    /// (`permission`), database errors.
    pub fn enable(&self, id: &str, accepted: &BTreeSet<Permission>) -> Result<(), AppError> {
        let current = self.get(id)?;
        if !current.manifest.compatible() {
            return Err(AppError::new(ErrorCode::PluginIncompatible)
                .param("engine", current.manifest.engine.to_string()));
        }
        let asked = &current.manifest.permissions;
        if current.origin == Origin::Installed
            && let Some(refused) = asked.difference(accepted).next()
        {
            return Err(denied(refused));
        }
        let new: Vec<String> = asked
            .difference(&current.granted)
            .map(ToString::to_string)
            .collect();
        self.write(id, State::Enabled, asked.clone())?;
        for permission in &new {
            self.note(id, "granted", permission)?;
        }
        self.note(id, "enabled", "")
    }

    /// Turns an extension off: all that it adds goes, its data stay.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn disable(&self, id: &str) -> Result<(), AppError> {
        let current = self.get(id)?;
        self.write(id, State::Disabled, current.granted)?;
        self.note(id, "disabled", "")
    }

    /// Takes a permission back from an extension the user added; it stays
    /// on, and is refused what needs it.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` (no such extension, or no such permission given),
    /// `INVALID_ARGUMENT` for a module of the application, database errors.
    pub fn revoke(&self, id: &str, permission: &Permission) -> Result<(), AppError> {
        let current = self.get(id)?;
        if current.origin == Origin::Internal {
            return Err(AppError::new(ErrorCode::InvalidArgument));
        }
        let mut granted = current.granted;
        if !granted.remove(permission) {
            return Err(AppError::new(ErrorCode::NotFound));
        }
        self.write(id, current.state, granted)?;
        self.note(id, "revoked", &permission.to_string())
    }

    /// What stands before every call an extension makes: it is on, it asked
    /// for the permission and the user agreed.
    ///
    /// # Errors
    ///
    /// `PLUGIN_PERMISSION_DENIED` (`permission`), written in the journal.
    pub fn check(&self, id: &str, permission: &Permission) -> Result<(), AppError> {
        let allowed = self.with(|list| {
            list.iter().any(|e| {
                e.manifest.id == id
                    && e.state == State::Enabled
                    && e.manifest.permissions.contains(permission)
                    && e.granted.contains(permission)
            })
        });
        if allowed {
            return Ok(());
        }
        if self.get(id).is_ok()
            && let Err(e) = self.note(id, "denied", &permission.to_string())
        {
            tracing::warn!(error = %e, "refusal not written in the journal");
        }
        Err(denied(permission))
    }

    /// Runs the background work of an extension, if it is on. A panic turns
    /// the extension off; an error is only given back (a network that does
    /// not answer is not a defect).
    ///
    /// # Errors
    ///
    /// Those of `work`; `PLUGIN_FAILED` after a panic.
    pub fn run(&self, id: &str, work: impl FnOnce() -> Result<(), AppError>) -> Result<(), AppError> {
        if !self.enabled(id) {
            return Ok(());
        }
        catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
            self.fail(id, ErrorCode::PluginFailed)?;
            Err(AppError::new(ErrorCode::PluginFailed))
        })
    }

    /// Turns off an extension that failed, and keeps why.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn fail(&self, id: &str, code: ErrorCode) -> Result<(), AppError> {
        let current = self.get(id)?;
        tracing::error!(extension = id, code = code.as_str(), "extension turned off");
        self.write(id, State::Failed, current.granted)?;
        self.note(id, "failed", code.as_str())
    }

    /// What happened to an extension lately, last first.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn journal(&self, id: &str) -> Result<Vec<JournalEntry>, AppError> {
        let rows = self.db.read(|c| q::list_plugin_events(c, id, JOURNAL).db())?;
        Ok(rows
            .into_iter()
            .map(|r| JournalEntry {
                kind: r.kind,
                detail: r.detail,
                at: r.created_at,
            })
            .collect())
    }

    fn write(&self, id: &str, state: State, granted: BTreeSet<Permission>) -> Result<(), AppError> {
        let row = q::PluginConfigurationRow {
            plugin_id: id.to_string(),
            state: state_text(state).to_string(),
            permissions: serde_json::to_string(&granted).map_err(AppError::internal)?,
            updated_at: self.now(),
        };
        self.db.write(|c| q::set_plugin_configuration(c, &row).db())?;
        let mut list = self.extensions.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(e) = list.iter_mut().find(|e| e.manifest.id == id) {
            e.state = state;
            e.granted = granted;
        }
        Ok(())
    }

    fn note(&self, id: &str, kind: &str, detail: &str) -> Result<(), AppError> {
        let now = self.now();
        self.db.write(|c| {
            q::add_plugin_event(c, id, kind, detail, now).db()?;
            q::trim_plugin_events(c, id, JOURNAL).db()
        })
    }
}

fn denied(permission: &Permission) -> AppError {
    AppError::new(ErrorCode::PluginPermissionDenied).param("permission", permission.to_string())
}

const fn state_text(state: State) -> &'static str {
    match state {
        State::Enabled => "enabled",
        // Never saved: it depends on the version of the application.
        State::Disabled | State::Incompatible => "disabled",
        State::Failed => "failed",
    }
}

/// An extension in the state the user left it. A permission the manifest
/// no longer asks for is forgotten; a new one of an extension the user
/// added turns it off until they agree.
fn read(manifest: Manifest, origin: Origin, row: Option<&q::PluginConfigurationRow>) -> Extension {
    let given: Vec<String> = row
        .and_then(|r| serde_json::from_str(&r.permissions).ok())
        .unwrap_or_default();
    let granted: BTreeSet<Permission> = match origin {
        Origin::Internal => manifest.permissions.clone(),
        Origin::Installed => given
            .iter()
            .filter_map(|p| p.parse().ok())
            .filter(|p| manifest.permissions.contains(p))
            .collect(),
    };
    let state = if manifest.compatible() {
        match (row.map(|r| r.state.as_str()), origin) {
            (Some("failed"), _) => State::Failed,
            (Some("enabled"), _) => State::Enabled,
            (None, Origin::Internal) if !OPTIONAL.contains(&manifest.id.as_str()) => State::Enabled,
            _ => State::Disabled,
        }
    } else {
        State::Incompatible
    };
    Extension {
        manifest,
        origin,
        state,
        granted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexora_core::SystemClock;

    const HELLO: &str = r#"{"id":"com.example.hello","name":"Hello","version":"1.0.0","engine":"^1",
        "description":"Says hello.","author":"Example","license":"MIT",
        "permissions":["projects:read","network:example.com"],
        "contributes":{"commands":["hello.say"]}}"#;
    const ID: &str = "com.example.hello";

    fn database() -> (tempfile::TempDir, Arc<Db>) {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(&dir.path().join("t.db")).unwrap());
        nexora_db::migrate::migrate(&db, &dir.path().join("backups"), SystemTime::now()).unwrap();
        (dir, db)
    }

    fn registry(db: &Arc<Db>, manifests: &[(Origin, &str)]) -> Registry {
        Registry::new(db.clone(), Arc::new(SystemClock), manifests).unwrap()
    }

    fn all(e: &Extension) -> BTreeSet<Permission> {
        e.manifest.permissions.clone()
    }

    #[test]
    fn the_internal_modules_are_on_and_can_be_turned_off() {
        let (_dir, db) = database();
        let manifests = internal().map(|m| (Origin::Internal, m));
        let r = registry(&db, &manifests);
        let list = r.list();
        assert_eq!(list.len(), manifests.len(), "every manifest is valid");
        for e in &list {
            let on = !OPTIONAL.contains(&e.manifest.id.as_str());
            assert_eq!(e.state == State::Enabled, on, "{}", e.manifest.id);
        }
        r.enable("com.nexora.docker", &BTreeSet::new()).unwrap();
        assert!(registry(&db, &manifests).enabled("com.nexora.docker"));
        // Nothing is added twice.
        for point in Point::ALL {
            let names: Vec<_> = list
                .iter()
                .flat_map(|e| e.manifest.contributes.at(point))
                .collect();
            assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), names.len());
        }
        assert!(r.offers(Point::View, "notes"));
        assert!(r.offers(Point::View, "projects"), "of the application");
        r.disable("com.nexora.notes").unwrap();
        assert!(!r.offers(Point::View, "notes"));
        assert!(!r.offers(Point::View, "project.notes"));
        assert!(r.offers(Point::View, "tasks"));
        assert_eq!(r.owner(Point::View, "notes").unwrap().state, State::Disabled);

        // Kept at the next start.
        let r = registry(&db, &manifests);
        assert!(!r.enabled("com.nexora.notes"));
        r.enable("com.nexora.notes", &BTreeSet::new()).unwrap();
        assert!(r.offers(Point::View, "notes"));
        let kinds: Vec<String> = r
            .journal("com.nexora.notes")
            .unwrap()
            .into_iter()
            .map(|e| e.kind)
            .collect();
        assert_eq!(kinds, ["enabled", "disabled"]);
    }

    #[test]
    fn an_extension_is_added_replaced_and_removed() {
        let (_dir, db) = database();
        let r = registry(&db, &[(Origin::Internal, internal()[0])]);
        let hello = Manifest::parse(HELLO).unwrap();
        r.add(hello.clone()).unwrap();
        r.enable(ID, &hello.permissions).unwrap();
        let again = registry(&db, &[]);
        again.restore(hello.clone()).unwrap();
        assert!(again.enabled(ID), "in the state it was left");
        assert_eq!(again.get(ID).unwrap().granted, hello.permissions);
        // A new version, that asks for something else.
        let mut next = hello;
        next.permissions = BTreeSet::from([Permission::ProjectsRead, Permission::GitRead]);
        r.add(next).unwrap();
        let e = r.get(ID).unwrap();
        assert_eq!(e.state, State::Disabled);
        assert_eq!(e.granted, BTreeSet::from([Permission::ProjectsRead]));
        assert_eq!(r.list().len(), 2);
        r.remove(ID).unwrap();
        assert!(r.get(ID).is_err());

        let module = Manifest::parse(internal()[0]).unwrap();
        assert!(r.remove(&module.id).is_err());
        assert!(r.add(module).is_err());
    }

    #[test]
    fn an_added_extension_gets_nothing_without_an_agreement() {
        let (_dir, db) = database();
        let r = registry(&db, &[(Origin::Installed, HELLO)]);
        let e = r.get(ID).unwrap();
        assert_eq!((e.state, e.granted.len()), (State::Disabled, 0));
        assert!(r.check(ID, &Permission::ProjectsRead).is_err());
        let half = BTreeSet::from([Permission::ProjectsRead]);
        let refused = r.enable(ID, &half).unwrap_err();
        assert_eq!(refused.code(), ErrorCode::PluginPermissionDenied);
        assert_eq!(refused.params()["permission"], "network:example.com");
        assert!(!r.enabled(ID));

        r.enable(ID, &all(&e)).unwrap();
        r.check(ID, &Permission::ProjectsRead).unwrap();
        for other in [
            Permission::GitWrite,
            Permission::Network("example.org".into()),
            Permission::Network("www.example.com".into()),
        ] {
            assert!(r.check(ID, &other).is_err(), "not asked for: {other}");
        }
        r.revoke(ID, &Permission::ProjectsRead).unwrap();
        assert!(r.check(ID, &Permission::ProjectsRead).is_err());
        assert!(r.revoke(ID, &Permission::ProjectsRead).is_err());
        let details: Vec<String> = r
            .journal(ID)
            .unwrap()
            .into_iter()
            .filter(|e| e.kind == "revoked" || e.kind == "granted")
            .map(|e| e.detail)
            .collect();
        assert_eq!(details, ["projects:read", "network:example.com", "projects:read"]);

        // The agreement, and what was taken back, are kept.
        let r = registry(&db, &[(Origin::Installed, HELLO)]);
        assert!(r.enabled(ID));
        assert!(r.check(ID, &Permission::ProjectsRead).is_err());
        r.check(ID, &Permission::Network("example.com".into())).unwrap();
        r.disable(ID).unwrap();
        assert!(
            r.check(ID, &Permission::Network("example.com".into())).is_err(),
            "turned off"
        );
    }

    #[test]
    fn a_failure_turns_only_that_extension_off() {
        let (_dir, db) = database();
        let mut manifests = internal().map(|m| (Origin::Internal, m)).to_vec();
        manifests.push((Origin::Installed, HELLO));
        let r = registry(&db, &manifests);
        r.enable(ID, &all(&r.get(ID).unwrap())).unwrap();
        // An error is not a defect.
        let error = r.run(ID, || Err(AppError::new(ErrorCode::Timeout))).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Timeout);
        assert!(r.enabled(ID));
        let error = r.run(ID, || panic!("defect")).unwrap_err();
        assert_eq!(error.code(), ErrorCode::PluginFailed);
        assert_eq!(r.get(ID).unwrap().state, State::Failed);
        assert!(!r.offers(Point::Command, "hello.say"));
        assert_eq!(r.journal(ID).unwrap()[0].detail, "PLUGIN_FAILED");
        assert_eq!(r.list().iter().filter(|e| e.state == State::Enabled).count(), 6);
        // Not run any more, and still off at the next start.
        r.run(ID, || panic!("not run")).unwrap();
        let r = registry(&db, &manifests);
        assert_eq!(r.get(ID).unwrap().state, State::Failed);
        r.enable(ID, &all(&r.get(ID).unwrap())).unwrap();
        assert!(r.enabled(ID));
    }

    #[test]
    fn bad_and_incompatible_manifests_do_no_harm() {
        let (_dir, db) = database();
        let future = HELLO.replace("\"^1\"", "\"^2\"");
        let r = registry(
            &db,
            &[
                (Origin::Installed, "{"),
                (Origin::Installed, &future),
                (Origin::Installed, HELLO),
            ],
        );
        assert_eq!(r.list().len(), 1, "the first one with an identifier");
        let e = r.get(ID).unwrap();
        assert_eq!(e.state, State::Incompatible);
        assert_eq!(
            r.enable(ID, &all(&e)).unwrap_err().code(),
            ErrorCode::PluginIncompatible
        );
        assert!(!r.offers(Point::Command, "hello.say"));
        assert_eq!(r.disable("nobody").unwrap_err().code(), ErrorCode::NotFound);
    }

    #[test]
    fn the_journal_is_bounded() {
        let (_dir, db) = database();
        let r = registry(&db, &[(Origin::Internal, internal()[0])]);
        let id = r.list()[0].manifest.id.clone();
        for _ in 0..40 {
            r.disable(&id).unwrap();
            r.enable(&id, &BTreeSet::new()).unwrap();
        }
        assert_eq!(r.journal(&id).unwrap().len(), 50);
    }
}
