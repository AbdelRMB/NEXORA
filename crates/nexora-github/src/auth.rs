//! The GitHub account: personal token or Device Flow, token in the vault.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use nexora_core::{AppError, Bus, ErrorCode, EventName, Id};
use nexora_db::queries::github as q;
use nexora_db::{Db, DbResultExt};
use nexora_secrets::{Secret, Store};
use serde::Deserialize;

use crate::about::About;
use crate::client::{Client, Held, Priority, Tokens};
use crate::slots::lock;
use crate::wire;

/// An account connected, disconnected or expired. Payload: [`AccountChanged`].
pub const ACCOUNT_CHANGED: EventName = EventName::new("github.accountChanged");

/// Payload of [`ACCOUNT_CHANGED`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountChanged {
    /// Whether an account is recorded.
    pub connected: bool,
    /// `connected`, `expired`, or empty when disconnected.
    pub status: String,
}

/// Where the Device Flow runs.
pub const DEFAULT_OAUTH_URL: &str = "https://github.com";

/// Asked for at the first connection: private repositories, organisations,
/// e-mail addresses (commit attribution).
pub const BASE_SCOPES: &[&str] = &["repo", "read:org", "user:email"];

/// May be added when a feature needs them.
pub const EXTRA_SCOPES: &[&str] = &[
    "workflow",
    "delete_repo",
    "read:packages",
    "delete:packages",
    "gist",
    "notifications",
    "user",
    "admin:public_key",
    "admin:ssh_signing_key",
    "admin:gpg_key",
    "admin:repo_hook",
    "project",
    "write:discussion",
    "admin:org",
];

/// Bound of a token entered by the user.
const MAX_TOKEN: usize = 512;
/// Bound of an OAuth answer.
const MAX_FORM_ANSWER: u64 = 1 << 20;

/// A connected account. Its token stays in the vault.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Account {
    /// GitHub user ID.
    pub id: String,
    /// Login.
    pub login: String,
    /// Display name.
    pub name: String,
    /// Avatar.
    pub avatar_url: String,
    /// Scopes granted to the token.
    pub scopes: Vec<String>,
    /// `device` or `pat`.
    pub method: String,
    /// `connected` or `expired`.
    pub status: String,
    /// Last check, Unix milliseconds.
    pub checked_at: i64,
    /// Used where no other account is chosen.
    pub main: bool,
}

/// A user as the API describes it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct User {
    /// ID.
    #[serde(default)]
    pub id: i64,
    /// Login.
    #[serde(default)]
    pub login: String,
    /// Display name.
    #[serde(default)]
    pub name: Option<String>,
    /// Avatar.
    #[serde(default)]
    pub avatar_url: String,
    /// Public address.
    #[serde(default)]
    pub email: Option<String>,
}

/// What the user needs to approve a connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// The session (never the device code).
    pub id: String,
    /// The code to enter on GitHub.
    pub user_code: String,
    /// Where to enter it.
    pub verification_uri: String,
    /// Expiry, Unix milliseconds.
    pub expires_at: i64,
    /// Poll interval.
    pub interval: Duration,
}

#[derive(Debug)]
struct Session {
    code: String,
    interval: Duration,
    expires: i64,
    cancel: Arc<AtomicBool>,
}

/// Configures [`Auth`].
#[derive(Clone)]
pub struct AuthConfig {
    /// The database.
    pub db: Arc<Db>,
    /// The vault.
    pub store: Arc<Store>,
    /// Where the events go.
    pub bus: Bus,
    /// Device Flow endpoints, [`DEFAULT_OAUTH_URL`] by default.
    pub oauth_url: String,
    /// OAuth App client ID; empty disables the Device Flow.
    pub client_id: String,
    /// Shortest poll interval of the Device Flow (GitHub asks for 5 s).
    pub min_interval: Duration,
}

impl std::fmt::Debug for AuthConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthConfig")
            .field("oauth_url", &self.oauth_url)
            .finish_non_exhaustive()
    }
}

impl AuthConfig {
    /// The default configuration.
    #[must_use]
    pub fn new(db: Arc<Db>, store: Arc<Store>, bus: Bus, client_id: impl Into<String>) -> Self {
        Self {
            db,
            store,
            bus,
            oauth_url: DEFAULT_OAUTH_URL.to_string(),
            client_id: client_id.into(),
            min_interval: Duration::from_secs(5),
        }
    }
}

/// Connects and disconnects the account and gives its token to the client.
pub struct Auth {
    cfg: AuthConfig,
    api: Client,
    agent: ureq::Agent,
    /// The tokens read from the vault, by account.
    tokens: Mutex<HashMap<String, Secret>>,
    /// Read again when the accounts change.
    choices: Mutex<Option<Arc<Choices>>>,
    devices: Mutex<HashMap<String, Session>>,
    checking: Mutex<()>,
}

impl std::fmt::Debug for Auth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Auth").finish_non_exhaustive()
    }
}

fn secret_ref(account: &str) -> String {
    format!("github:{account}")
}

fn split_scopes(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

/// The scopes NEXORA may ask for, base scopes first.
///
/// # Errors
///
/// `INVALID_ARGUMENT` for a scope outside [`EXTRA_SCOPES`].
pub fn valid_scopes(extra: &[String]) -> Result<Vec<String>, AppError> {
    let mut out: Vec<String> = BASE_SCOPES.iter().map(|s| (*s).to_string()).collect();
    for s in extra {
        if !EXTRA_SCOPES.contains(&s.as_str()) {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "scopes"));
        }
        if !out.contains(s) {
            out.push(s.clone());
        }
    }
    Ok(out)
}

/// Which account is used where, as the database says.
#[derive(Debug, Default)]
struct Choices {
    /// Identifier and login of the accounts, the main one first.
    accounts: Vec<(String, String)>,
    /// The account of an owner or a repository, in lower case.
    rules: HashMap<String, String>,
}

impl Choices {
    /// The account for `place`: chosen for the repository, chosen for its
    /// owner, the owner itself, or the main one.
    fn account(&self, place: &About) -> Option<&str> {
        let main = self.accounts.first().map(|(id, _)| id.as_str());
        match place {
            About::Main => main,
            About::Account(id) => self.accounts.iter().map(|a| a.0.as_str()).find(|a| a == id),
            About::Owner(place) => {
                let place = place.to_lowercase();
                let owner = place.split('/').next().unwrap_or_default();
                let chosen = self.rules.get(&place).or_else(|| self.rules.get(owner));
                chosen.map(String::as_str).or_else(|| self.automatic(owner))
            }
        }
    }

    /// The account of `owner` when nothing was chosen.
    fn automatic(&self, owner: &str) -> Option<&str> {
        self.accounts
            .iter()
            .find(|(_, login)| login.eq_ignore_ascii_case(owner))
            .or_else(|| self.accounts.first())
            .map(|(id, _)| id.as_str())
    }
}

/// `place` as a choice keeps it: `owner` or `owner/name`, in lower case.
fn choice_place(place: &str) -> Result<String, AppError> {
    let valid = |s: &str| {
        !s.is_empty()
            && s.len() <= 100
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    let mut parts = place.split('/');
    let known = parts.next().is_some_and(valid) && parts.next().is_none_or(valid) && parts.next().is_none();
    if known {
        Ok(place.to_lowercase())
    } else {
        Err(AppError::new(ErrorCode::InvalidArgument).param("field", "place"))
    }
}

impl Tokens for Auth {
    fn token(&self, place: &About) -> Result<Held, AppError> {
        let (id, main) = {
            let choices = self.choices()?;
            let id = choices
                .account(place)
                .ok_or_else(|| AppError::new(ErrorCode::GitHubNotConnected))?;
            (id.to_string(), choices.accounts[0].0 == id)
        };
        let held = |token| Held {
            account: id.clone(),
            main,
            token,
        };
        if let Some(t) = lock(&self.tokens).get(&id) {
            return Ok(held(t.clone()));
        }
        let expired = self
            .accounts()?
            .iter()
            .any(|a| a.id == id && a.status == "expired");
        if expired {
            return Err(AppError::new(ErrorCode::GitHubAuthExpired));
        }
        let secret = self.cfg.store.get(&secret_ref(&id)).map_err(|e| {
            if e.code() == ErrorCode::SecretNotFound {
                AppError::new(ErrorCode::GitHubAuthExpired)
            } else {
                e
            }
        })?;
        lock(&self.tokens).insert(id.clone(), secret.clone());
        Ok(held(secret))
    }

    fn refused(&self, account: &str) -> bool {
        // One check at a time: the requests refused together share it.
        let _one = lock(&self.checking);
        let Ok(accounts) = self.accounts() else {
            return true;
        };
        let Some(known) = accounts.iter().find(|a| a.id == account) else {
            return true;
        };
        if known.status == "expired" {
            return true;
        }
        let token = lock(&self.tokens).get(account).cloned();
        if token.is_some_and(|t| !self.api.is_dead(&t)) {
            return false;
        }
        tracing::warn!("the GitHub token is no longer accepted");
        self.mark(account, "expired");
        true
    }
}

impl Auth {
    /// Records whether the token of an account works, and tells it.
    fn mark(&self, account: &str, status: &str) {
        lock(&self.tokens).remove(account);
        let p = q::SetGitHubAccountStatusParams {
            status: status.into(),
            checked_at: self.api.now(),
            id: account.to_string(),
        };
        if let Err(e) = self.cfg.db.write(|tx| q::set_github_account_status(tx, &p).db()) {
            tracing::warn!(error = %e, "account status not saved");
        }
        self.cfg.bus.publish(
            ACCOUNT_CHANGED,
            AccountChanged {
                connected: true,
                status: status.into(),
            },
        );
    }

    /// The account manager; it gives its tokens to `api`.
    #[must_use]
    pub fn new(cfg: AuthConfig, api: &Client) -> Arc<Self> {
        let auth = Arc::new(Self {
            cfg: AuthConfig {
                oauth_url: cfg.oauth_url.trim_end_matches('/').to_string(),
                ..cfg
            },
            api: api.clone(),
            agent: wire::agent(Duration::from_secs(30)),
            tokens: Mutex::default(),
            choices: Mutex::new(None),
            devices: Mutex::new(HashMap::new()),
            checking: Mutex::default(),
        });
        let weak: Weak<dyn Tokens> = Arc::downgrade(&auth) as Weak<dyn Tokens>;
        api.set_tokens(weak);
        auth
    }

    /// Whether this build can use the Device Flow.
    #[must_use]
    pub fn device_flow_available(&self) -> bool {
        !self.cfg.client_id.is_empty()
    }

    /// The accounts, the main one first.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn accounts(&self) -> Result<Vec<Account>, AppError> {
        let rows = self.cfg.db.read(|c| q::list_github_accounts(c).db())?;
        Ok(rows
            .into_iter()
            .map(|row| Account {
                id: row.id,
                login: row.login,
                name: row.name,
                avatar_url: row.avatar_url,
                scopes: split_scopes(&row.scopes),
                method: row.method,
                status: row.status,
                checked_at: row.checked_at,
                main: row.is_main != 0,
            })
            .collect())
    }

    /// The main account, if any.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn account(&self) -> Result<Option<Account>, AppError> {
        Ok(self.accounts()?.into_iter().next())
    }

    /// The account used for `place`, if any.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn account_for(&self, place: &About) -> Result<Option<Account>, AppError> {
        let Some(id) = self.choices()?.account(place).map(str::to_string) else {
            return Ok(None);
        };
        Ok(self.accounts()?.into_iter().find(|a| a.id == id))
    }

    fn choices(&self) -> Result<Arc<Choices>, AppError> {
        let mut known = lock(&self.choices);
        if let Some(choices) = known.as_ref() {
            return Ok(choices.clone());
        }
        let choices = Arc::new(Choices {
            accounts: self.accounts()?.into_iter().map(|a| (a.id, a.login)).collect(),
            rules: self
                .cfg
                .db
                .read(|c| q::list_github_account_rules(c).db())?
                .into_iter()
                .collect(),
        });
        *known = Some(choices.clone());
        Ok(choices)
    }

    /// The identifier of the account used for `place`, if any.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn id_for(&self, place: &About) -> Result<String, AppError> {
        Ok(self.choices()?.account(place).map_or_default(str::to_string))
    }

    /// The account used for an owner or a repository (`owner/name`) when
    /// nothing is chosen for it: the one of its owner for a repository.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn automatic_for(&self, place: &str) -> Result<Option<Account>, AppError> {
        let choices = self.choices()?;
        let owner = place.split('/').next().unwrap_or_default();
        let id = if place.contains('/') {
            choices.account(&About::Owner(owner.to_string()))
        } else {
            choices.automatic(owner)
        };
        Ok(self.accounts()?.into_iter().find(|a| Some(a.id.as_str()) == id))
    }

    /// The account chosen by the user for each owner or repository, in lower
    /// case.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn chosen(&self) -> Result<HashMap<String, String>, AppError> {
        Ok(self.choices()?.rules.clone())
    }

    /// Chooses the account of an owner or of a repository (`owner/name`),
    /// or lets NEXORA choose (`None`).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND` (no such account), database errors.
    pub fn choose(&self, place: &str, account: Option<&str>) -> Result<(), AppError> {
        let place = choice_place(place)?;
        if let Some(id) = account
            && !self.accounts()?.iter().any(|a| a.id == id)
        {
            return Err(AppError::new(ErrorCode::NotFound));
        }
        self.cfg.db.write(|tx| match account {
            Some(id) => q::set_github_account_rule(tx, &place, id).db(),
            None => q::delete_github_account_rule(tx, &place).db(),
        })?;
        self.changed();
        self.announce()
    }

    /// Makes an account the main one.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn set_main(&self, account: &str) -> Result<(), AppError> {
        if !self.accounts()?.iter().any(|a| a.id == account) {
            return Err(AppError::new(ErrorCode::NotFound));
        }
        self.cfg
            .db
            .write(|tx| q::set_main_github_account(tx, account).db())?;
        self.changed();
        self.announce()
    }

    /// The accounts, or what is chosen for them, changed.
    fn changed(&self) {
        *lock(&self.choices) = None;
        self.api.forget_nodes();
    }

    /// Tells the views how the main account stands.
    fn announce(&self) -> Result<(), AppError> {
        let main = self.account()?;
        self.cfg.bus.publish(
            ACCOUNT_CHANGED,
            AccountChanged {
                connected: main.is_some(),
                status: main.map_or_default(|a| a.status),
            },
        );
        Ok(())
    }

    /// Whether the main account is connected and not expired.
    #[must_use]
    pub fn connected(&self) -> bool {
        matches!(self.account(), Ok(Some(a)) if a.status == "connected")
    }

    /// Connects with a personal access token, once GitHub accepted it.
    ///
    /// # Errors
    ///
    /// `GITHUB_TOKEN_INVALID`, `GITHUB_*`, vault and database errors.
    pub fn login_with_token(&self, token: &str) -> Result<Account, AppError> {
        let token = token.trim();
        if token.is_empty() || token.len() > MAX_TOKEN || token.contains(char::is_whitespace) {
            return Err(AppError::new(ErrorCode::GitHubTokenInvalid));
        }
        self.complete(&Secret::new(token), "pat")
    }

    /// Validates a token, stores it in the vault and records the account,
    /// beside the others; the first one is the main one.
    fn complete(&self, token: &Secret, method: &str) -> Result<Account, AppError> {
        let (user, scopes) = self.api.user_of(token).map_err(|e| match e.code() {
            ErrorCode::GitHubAuthExpired | ErrorCode::GitHubForbidden => {
                AppError::new(ErrorCode::GitHubTokenInvalid)
            }
            _ => e,
        })?;
        let id = user.id.to_string();
        let first = self.accounts()?.is_empty();
        self.cfg.store.set(&secret_ref(&id), token)?;
        let now = self.api.now();
        let p = q::UpsertGitHubAccountParams {
            id: id.clone(),
            login: user.login,
            name: user.name.unwrap_or_default(),
            avatar_url: user.avatar_url,
            scopes: scopes.join(","),
            method: method.to_string(),
            secret_ref: secret_ref(&id),
            created_at: now,
            checked_at: now,
        };
        self.cfg.db.write(|tx| {
            q::upsert_github_account(tx, &p).db()?;
            if first {
                q::set_main_github_account(tx, &p.id).db()?;
            }
            Ok(())
        })?;
        lock(&self.tokens).insert(id.clone(), token.clone());
        self.changed();
        self.cfg.bus.publish(
            ACCOUNT_CHANGED,
            AccountChanged {
                connected: true,
                status: "connected".into(),
            },
        );
        self.accounts()?
            .into_iter()
            .find(|a| a.id == id)
            .ok_or_else(|| AppError::new(ErrorCode::Internal))
    }

    /// Reads the profile of every account again (`GET /user`).
    ///
    /// # Errors
    ///
    /// `GITHUB_*` and database errors: the first one, once every account was
    /// tried.
    pub fn refresh_accounts(&self) -> Result<(), AppError> {
        let mut result = Ok(());
        for acc in self.accounts()? {
            if acc.status == "expired" && !self.revive(&acc.id) {
                continue;
            }
            result = result.and(self.refresh_account(acc));
        }
        // A login may have changed.
        self.changed();
        result
    }

    /// Tries again the token of an account said expired: the user does not
    /// connect again for a refusal that did not last.
    fn revive(&self, account: &str) -> bool {
        let Ok(token) = self.cfg.store.get(&secret_ref(account)) else {
            return false;
        };
        if self.api.user_of(&token).is_err() {
            return false;
        }
        tracing::info!("the GitHub token works again");
        lock(&self.tokens).insert(account.to_string(), token);
        self.mark(account, "connected");
        true
    }

    /// Whether an account waits for its token to work again.
    #[must_use]
    pub fn any_expired(&self) -> bool {
        self.accounts()
            .is_ok_and(|all| all.iter().any(|a| a.status == "expired"))
    }

    fn refresh_account(&self, acc: Account) -> Result<(), AppError> {
        let api = self.api.at(About::Account(acc.id.clone()));
        let (user, meta): (User, _) = api.get(Priority::Background, "/user", Duration::ZERO, true)?;
        let scopes = meta.scopes.unwrap_or(acc.scopes);
        let p = q::UpdateGitHubAccountProfileParams {
            login: user.login,
            name: user.name.unwrap_or_default(),
            avatar_url: user.avatar_url,
            scopes: scopes.join(","),
            checked_at: self.api.now(),
            id: acc.id,
        };
        self.cfg
            .db
            .write(|tx| q::update_github_account_profile(tx, &p).db())
    }

    /// Removes an account: its token, what was chosen for it, and what it
    /// read. The next one becomes the main one if it was. GitHub keeps the
    /// authorisation: the user revokes it on the site (an application cannot
    /// revoke its own token without a secret).
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, vault and database errors.
    pub fn remove(&self, account: &str) -> Result<(), AppError> {
        let accounts = self.accounts()?;
        let gone = accounts
            .iter()
            .find(|a| a.id == account)
            .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
        let next = accounts.iter().find(|a| a.id != account).filter(|_| gone.main);
        self.forget(account)?;
        self.cfg.db.write(|tx| {
            q::delete_github_account(tx, account).db()?;
            if let Some(next) = next {
                q::set_main_github_account(tx, &next.id).db()?;
            }
            q::clear_github_cache_for(tx, account).db()?;
            // Read by one or another: they are read again.
            q::clear_github_ci(tx).db()?;
            q::clear_github_repositories(tx).db()
        })?;
        lock(&self.tokens).remove(account);
        self.changed();
        self.announce()
    }

    /// Removes every account.
    ///
    /// # Errors
    ///
    /// Vault and database errors.
    pub fn logout(&self) -> Result<(), AppError> {
        for acc in self.accounts()? {
            self.forget(&acc.id)?;
        }
        self.cfg.db.write(|tx| {
            q::delete_github_accounts(tx).db()?;
            q::clear_github_cache(tx).db()?;
            q::clear_github_ci(tx).db()?;
            q::clear_github_repositories(tx).db()
        })?;
        lock(&self.tokens).clear();
        self.changed();
        self.announce()
    }

    fn forget(&self, account: &str) -> Result<(), AppError> {
        match self.cfg.store.delete(&secret_ref(account)) {
            Err(e) if e.code() != ErrorCode::SecretNotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Asks GitHub for a user code (`POST /login/device/code`).
    ///
    /// # Errors
    ///
    /// `GITHUB_DEVICE_FLOW_UNAVAILABLE`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn device_start(&self, extra: &[String]) -> Result<Device, AppError> {
        #[derive(Deserialize, Default)]
        struct Answer {
            #[serde(default)]
            device_code: String,
            #[serde(default)]
            user_code: String,
            #[serde(default)]
            verification_uri: String,
            #[serde(default)]
            expires_in: i64,
            #[serde(default)]
            interval: u64,
        }
        if !self.device_flow_available() {
            return Err(AppError::new(ErrorCode::GitHubDeviceFlowUnavailable));
        }
        let scopes = valid_scopes(extra)?.join(" ");
        let a: Answer = self.form(
            "/login/device/code",
            &[("client_id", &self.cfg.client_id), ("scope", &scopes)],
        )?;
        if a.device_code.is_empty()
            || a.user_code.is_empty()
            || nexora_core::github_host::current()
                .path_of(&a.verification_uri)
                .is_none()
        {
            return Err(
                AppError::new(ErrorCode::GitHubUnavailable).with_cause("unexpected device code answer")
            );
        }
        let interval = Duration::from_secs(a.interval).max(self.cfg.min_interval);
        let device = Device {
            id: Id::new().as_str().to_string(),
            user_code: a.user_code,
            verification_uri: a.verification_uri,
            expires_at: self.api.now().saturating_add(a.expires_in.saturating_mul(1000)),
            interval,
        };
        lock(&self.devices).insert(
            device.id.clone(),
            Session {
                code: a.device_code,
                interval,
                expires: device.expires_at,
                cancel: Arc::new(AtomicBool::new(false)),
            },
        );
        Ok(device)
    }

    /// Polls GitHub until the user approves, refuses, or the code expires,
    /// then connects the account.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `CANCELLED`, `GITHUB_DEVICE_EXPIRED`,
    /// `GITHUB_DEVICE_DENIED`, `GITHUB_*`.
    pub fn device_wait(&self, id: &str) -> Result<Account, AppError> {
        #[derive(Deserialize, Default)]
        struct Answer {
            #[serde(default)]
            access_token: String,
            #[serde(default)]
            error: String,
            #[serde(default)]
            interval: u64,
        }
        let (code, mut interval, expires, cancel) = {
            let devices = lock(&self.devices);
            let s = devices
                .get(id)
                .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
            (s.code.clone(), s.interval, s.expires, s.cancel.clone())
        };
        let result = (|| loop {
            let mut waited = Duration::ZERO;
            while waited < interval {
                if cancel.load(Ordering::Relaxed) {
                    return Err(AppError::new(ErrorCode::Cancelled));
                }
                let step = interval.saturating_sub(waited).min(Duration::from_millis(100));
                std::thread::sleep(step);
                waited += step;
            }
            if self.api.now() > expires {
                return Err(AppError::new(ErrorCode::GitHubDeviceExpired));
            }
            let a: Answer = match self.form(
                "/login/oauth/access_token",
                &[
                    ("client_id", &self.cfg.client_id),
                    ("device_code", &code),
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ],
            ) {
                Ok(a) => a,
                // Tried again at the next interval.
                Err(e) if e.code() == ErrorCode::GitHubOffline => continue,
                Err(e) => return Err(e),
            };
            match a.error.as_str() {
                "" if a.access_token.is_empty() => {
                    return Err(AppError::new(ErrorCode::GitHubUnavailable).with_cause("no token"));
                }
                "" => return self.complete(&Secret::new(a.access_token), "device"),
                "authorization_pending" => {}
                "slow_down" => {
                    interval = Duration::from_secs(a.interval).max(interval + Duration::from_secs(5));
                }
                "expired_token" => return Err(AppError::new(ErrorCode::GitHubDeviceExpired)),
                "access_denied" => return Err(AppError::new(ErrorCode::GitHubDeviceDenied)),
                _ => return Err(AppError::new(ErrorCode::GitHubUnavailable).with_cause("device flow error")),
            }
        })();
        lock(&self.devices).remove(id);
        result
    }

    /// Stops waiting for an approval.
    pub fn device_cancel(&self, id: &str) {
        if let Some(s) = lock(&self.devices).get(id) {
            s.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Posts a form to the OAuth endpoints and decodes the JSON answer.
    fn form<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        values: &[(&str, &str)],
    ) -> Result<T, AppError> {
        let req = ureq::http::Request::builder()
            .method("POST")
            .uri(format!("{}{path}", self.cfg.oauth_url))
            .header("Accept", "application/json")
            .header("Content-Type", "application/x-www-form-urlencoded")
            .header("User-Agent", wire::user_agent())
            .body(wire::form(values))
            .map_err(AppError::internal)?;
        let reply = self
            .agent
            .run(req)
            .map_err(|e| wire::network(&e))
            .and_then(|r| wire::read(r, MAX_FORM_ANSWER))?;
        if reply.status >= 500 {
            return Err(AppError::new(ErrorCode::GitHubUnavailable));
        }
        serde_json::from_slice(&reply.body)
            .map_err(|_| AppError::new(ErrorCode::GitHubUnavailable).with_cause("invalid answer"))
    }
}
