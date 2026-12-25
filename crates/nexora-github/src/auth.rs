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

use crate::client::{Client, Priority, Tokens};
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

/// The connected account. Its token stays in the vault.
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
    token: Mutex<Option<(String, Secret)>>,
    devices: Mutex<HashMap<String, Session>>,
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

impl Tokens for Auth {
    fn token(&self) -> Result<(String, Secret), AppError> {
        if let Some(t) = lock(&self.token).clone() {
            return Ok(t);
        }
        let acc = self
            .account()?
            .ok_or_else(|| AppError::new(ErrorCode::GitHubNotConnected))?;
        if acc.status == "expired" {
            return Err(AppError::new(ErrorCode::GitHubAuthExpired));
        }
        let secret = self.cfg.store.get(&secret_ref(&acc.id)).map_err(|e| {
            if e.code() == ErrorCode::SecretNotFound {
                AppError::new(ErrorCode::GitHubAuthExpired)
            } else {
                e
            }
        })?;
        let t = (acc.id, secret);
        *lock(&self.token) = Some(t.clone());
        Ok(t)
    }

    fn expired(&self) {
        let Ok(Some(acc)) = self.account() else { return };
        if acc.status == "expired" {
            return;
        }
        *lock(&self.token) = None;
        let p = q::SetGitHubAccountStatusParams {
            status: "expired".into(),
            checked_at: self.api.now(),
            id: acc.id,
        };
        if let Err(e) = self.cfg.db.write(|tx| q::set_github_account_status(tx, &p).db()) {
            tracing::warn!(error = %e, "account not marked expired");
        }
        self.cfg.bus.publish(
            ACCOUNT_CHANGED,
            AccountChanged {
                connected: true,
                status: "expired".into(),
            },
        );
    }
}

impl Auth {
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
            token: Mutex::new(None),
            devices: Mutex::new(HashMap::new()),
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

    /// The connected account, if any.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn account(&self) -> Result<Option<Account>, AppError> {
        match self.cfg.db.read(|c| q::get_github_account(c).db()) {
            Ok(row) => Ok(Some(Account {
                id: row.id,
                login: row.login,
                name: row.name,
                avatar_url: row.avatar_url,
                scopes: split_scopes(&row.scopes),
                method: row.method,
                status: row.status,
                checked_at: row.checked_at,
            })),
            Err(e) if e.code() == ErrorCode::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Whether an account is connected and not expired.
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
    /// replacing any previous one.
    fn complete(&self, token: &Secret, method: &str) -> Result<Account, AppError> {
        let (user, scopes) = self.api.user_of(token).map_err(|e| match e.code() {
            ErrorCode::GitHubAuthExpired | ErrorCode::GitHubForbidden => {
                AppError::new(ErrorCode::GitHubTokenInvalid)
            }
            _ => e,
        })?;
        let id = user.id.to_string();
        let previous = self.account()?;
        self.cfg.store.set(&secret_ref(&id), token)?;
        if let Some(prev) = previous.filter(|p| p.id != id) {
            self.forget(&prev.id)?;
        }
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
        self.cfg.db.write(|tx| q::upsert_github_account(tx, &p).db())?;
        *lock(&self.token) = Some((id, token.clone()));
        self.cfg.bus.publish(
            ACCOUNT_CHANGED,
            AccountChanged {
                connected: true,
                status: "connected".into(),
            },
        );
        self.account()?.ok_or_else(|| AppError::new(ErrorCode::Internal))
    }

    /// Reads the profile again (`GET /user`).
    ///
    /// # Errors
    ///
    /// `GITHUB_*` and database errors.
    pub fn refresh_account(&self) -> Result<Option<Account>, AppError> {
        let Some(acc) = self.account()? else {
            return Ok(None);
        };
        let (user, meta): (User, _) = self
            .api
            .get(Priority::Background, "/user", Duration::ZERO, true)?;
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
            .write(|tx| q::update_github_account_profile(tx, &p).db())?;
        self.account()
    }

    /// Removes the token from the vault, the account and every cached
    /// response. GitHub keeps the authorisation: the user revokes it on the
    /// site (an application cannot revoke its own token without a secret).
    ///
    /// # Errors
    ///
    /// Vault and database errors.
    pub fn logout(&self) -> Result<(), AppError> {
        if let Some(acc) = self.account()? {
            self.forget(&acc.id)?;
        }
        self.cfg.db.write(|tx| {
            q::delete_github_accounts(tx).db()?;
            q::clear_github_cache(tx).db()?;
            q::clear_github_ci(tx).db()?;
            q::clear_github_repositories(tx).db()
        })?;
        *lock(&self.token) = None;
        self.cfg.bus.publish(
            ACCOUNT_CHANGED,
            AccountChanged {
                connected: false,
                status: String::new(),
            },
        );
        Ok(())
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
            || !a.verification_uri.starts_with("https://github.com/")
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
