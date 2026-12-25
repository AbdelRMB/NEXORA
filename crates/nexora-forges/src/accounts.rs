//! The accounts connected, one for each server: their name in the database,
//! what proves them in the vault.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Clock, ErrorCode, Id};
use nexora_db::queries::forges::{self as q, ForgeAccountRow};
use nexora_db::{Db, DbResultExt};
use nexora_secrets::{Secret, Store as Vault};
use serde::{Deserialize, Serialize};

use crate::model::{Kind, host, line};
use crate::wire;

/// What NEXORA asks of GitLab: reading.
const SCOPE: &str = "read_api";
const DEVICE: &str = "urn:ietf:params:oauth:grant-type:device_code";
/// A token is replaced this long before its end.
const MARGIN: i64 = 60_000;
/// Characters of an identifier or a secret at most.
const MAX_KEY: usize = 512;

/// An account connected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    /// Its server.
    pub host: String,
    /// What the server is.
    pub kind: Kind,
    /// The name of the user there.
    pub login: String,
}

/// What the user needs to approve a connection in the browser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approval {
    /// This connection.
    pub id: String,
    /// The code to enter.
    pub code: String,
    /// Where.
    pub url: String,
    /// The end of the code, Unix milliseconds.
    pub until: i64,
}

/// What is kept in the vault.
#[derive(Clone, Deserialize, Serialize)]
enum Kept {
    /// The tokens of GitLab.
    Tokens(Tokens),
    /// The secret of a consumer of Bitbucket.
    Consumer(String),
}

#[derive(Clone, Deserialize, Serialize)]
struct Tokens {
    access: String,
    refresh: String,
    /// Unix milliseconds.
    until: i64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Answer {
    access_token: String,
    refresh_token: String,
    expires_in: Option<i64>,
    error: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct DeviceAnswer {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: i64,
    interval: u64,
    error: String,
}

struct Session {
    host: String,
    app: String,
    code: String,
    interval: Duration,
    until: i64,
    stop: Arc<AtomicBool>,
}

/// The accounts, and their tokens.
pub(crate) struct Accounts {
    db: Arc<Db>,
    vault: Arc<Vault>,
    clock: Arc<dyn Clock>,
    pub(crate) agent: ureq::Agent,
    /// Instead of every server, for the tests.
    base: Option<String>,
    /// The tokens read, by server. Held while one is replaced: GitLab
    /// accepts a refresh token only once.
    tokens: Mutex<HashMap<String, Tokens>>,
    sessions: Mutex<HashMap<String, Session>>,
}

fn reference(host: &str) -> String {
    format!("forge:{host}")
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An identifier or a secret typed by the user.
fn key<'a>(text: &'a str, field: &str) -> Result<&'a str, AppError> {
    let text = text.trim();
    let ok = !text.is_empty() && text.len() <= MAX_KEY && text.bytes().all(|b| b.is_ascii_graphic());
    ok.then_some(text)
        .ok_or_else(|| AppError::new(ErrorCode::InvalidArgument).param("field", field))
}

impl Accounts {
    pub(crate) fn new(db: Arc<Db>, vault: Arc<Vault>, clock: Arc<dyn Clock>, base: Option<String>) -> Self {
        Self {
            db,
            vault,
            clock,
            agent: wire::agent(),
            base,
            tokens: Mutex::default(),
            sessions: Mutex::default(),
        }
    }

    fn now(&self) -> i64 {
        unix_millis(self.clock.now())
    }

    /// The address of a server.
    pub(crate) fn server(&self, host: &str) -> String {
        self.base.clone().unwrap_or_else(|| format!("https://{host}"))
    }

    /// The address of the API of a server.
    pub(crate) fn api(&self, kind: Kind, host: &str) -> String {
        match (kind, &self.base) {
            (_, Some(base)) => format!("{base}/api/{}", kind.id()),
            (Kind::GitLab, None) => format!("https://{host}/api/v4"),
            (Kind::Bitbucket, None) => "https://api.bitbucket.org/2.0".to_string(),
        }
    }

    fn rows(&self) -> Result<Vec<ForgeAccountRow>, AppError> {
        self.db.read(|c| q::list_forge_accounts(c).db())
    }

    pub(crate) fn list(&self) -> Result<Vec<Account>, AppError> {
        let account = |r: ForgeAccountRow| {
            Some(Account {
                kind: Kind::from_id(&r.kind)?,
                host: r.host,
                login: r.login,
            })
        };
        Ok(self.rows()?.into_iter().filter_map(account).collect())
    }

    /// The token for a server; `None` without an account.
    pub(crate) fn token(&self, host: &str) -> Result<Option<String>, AppError> {
        let mut tokens = lock(&self.tokens);
        let fresh = |t: &Tokens| t.until > self.now().saturating_add(MARGIN);
        if let Some(t) = tokens.get(host).filter(|t| fresh(t)) {
            return Ok(Some(t.access.clone()));
        }
        let Some(row) = self.rows()?.into_iter().find(|r| r.host == host) else {
            return Ok(None);
        };
        let expired = || AppError::new(ErrorCode::ForgeExpired);
        let kept = self.vault.get(&reference(host)).map_err(|e| {
            if e.code() == ErrorCode::SecretNotFound {
                expired()
            } else {
                e
            }
        })?;
        let new = match serde_json::from_str(kept.reveal()).map_err(|_| expired())? {
            Kept::Tokens(t) if fresh(&t) => t,
            Kept::Tokens(t) => {
                let new = self.ask(
                    host,
                    None,
                    &[
                        ("grant_type", "refresh_token"),
                        ("refresh_token", &t.refresh),
                        ("client_id", &row.app_id),
                    ],
                )?;
                self.keep(host, &Kept::Tokens(new.clone()))?;
                new
            }
            Kept::Consumer(secret) => self.consumer(&row.app_id, &secret)?,
        };
        let access = new.access.clone();
        tokens.insert(host.to_string(), new);
        Ok(Some(access))
    }

    /// The server refused the token: the next question reads it again.
    pub(crate) fn refused(&self, host: &str) {
        lock(&self.tokens).remove(host);
    }

    fn keep(&self, host: &str, kept: &Kept) -> Result<(), AppError> {
        let text = serde_json::to_string(kept).map_err(AppError::internal)?;
        self.vault.set(&reference(host), &Secret::new(text))
    }

    fn form<T: for<'a> Deserialize<'a>>(
        &self,
        url: String,
        basic: Option<(&str, &str)>,
        values: &[(&str, &str)],
    ) -> Result<T, AppError> {
        let mut request = self.agent.post(url).header("Accept", "application/json");
        if let Some((user, password)) = basic {
            let pair = base64(format!("{user}:{password}").as_bytes());
            request = request.header("Authorization", format!("Basic {pair}"));
        }
        let mut response = request
            .send_form(values.iter().copied())
            .map_err(wire::unavailable)?;
        if response.status().as_u16() >= 500 {
            return Err(wire::unavailable(response.status()));
        }
        wire::json(&mut response)
    }

    /// Asks for tokens. What the server refuses is the application or what
    /// was approved: the account has to be connected again.
    fn ask(
        &self,
        host: &str,
        basic: Option<(&str, &str)>,
        values: &[(&str, &str)],
    ) -> Result<Tokens, AppError> {
        let path = if basic.is_some() {
            "/site/oauth2/access_token"
        } else {
            "/oauth/token"
        };
        let answer: Answer = self.form(format!("{}{path}", self.server(host)), basic, values)?;
        self.tokens_of(answer)
    }

    fn tokens_of(&self, answer: Answer) -> Result<Tokens, AppError> {
        match answer.error.as_str() {
            "" if !answer.access_token.is_empty() => Ok(Tokens {
                access: answer.access_token,
                refresh: answer.refresh_token,
                // A server that says nothing: tokens without an end.
                until: answer
                    .expires_in
                    .map_or(i64::MAX, |s| self.now().saturating_add(s.saturating_mul(1000))),
            }),
            "invalid_client" | "unauthorized_client" | "unsupported_grant_type" => {
                Err(AppError::new(ErrorCode::ForgeAppRefused))
            }
            "invalid_grant" => Err(AppError::new(ErrorCode::ForgeExpired)),
            other => Err(wire::unavailable(format!("no token: {}", line(other)))),
        }
    }

    fn consumer(&self, id: &str, secret: &str) -> Result<Tokens, AppError> {
        self.ask(
            Kind::Bitbucket.public(),
            Some((id, secret)),
            &[("grant_type", "client_credentials")],
        )
    }

    fn record(
        &self,
        kind: Kind,
        host: &str,
        app: &str,
        login: &str,
        kept: &Kept,
    ) -> Result<Account, AppError> {
        self.keep(host, kept)?;
        let row = ForgeAccountRow {
            host: host.to_string(),
            kind: kind.id().to_string(),
            app_id: app.to_string(),
            login: login.to_string(),
            created_at: self.now(),
        };
        self.db.write(|tx| q::upsert_forge_account(tx, &row).db())?;
        Ok(Account {
            host: row.host,
            kind,
            login: row.login,
        })
    }

    /// Connects Bitbucket with a consumer; `login` names the account of a
    /// token.
    pub(crate) fn connect_bitbucket(
        &self,
        id: &str,
        secret: &str,
        login: impl Fn(&str) -> Result<String, AppError>,
    ) -> Result<Account, AppError> {
        let (id, secret) = (key(id, "key")?, key(secret, "secret")?);
        let host = Kind::Bitbucket.public();
        let tokens = self.consumer(id, secret).map_err(|e| {
            if e.code() == ErrorCode::ForgeExpired {
                AppError::new(ErrorCode::ForgeAppRefused)
            } else {
                e
            }
        })?;
        let name = login(&tokens.access)?;
        let account = self.record(
            Kind::Bitbucket,
            host,
            id,
            &name,
            &Kept::Consumer(secret.to_string()),
        )?;
        lock(&self.tokens).insert(host.to_string(), tokens);
        Ok(account)
    }

    /// Asks a GitLab server for a code the user approves in the browser.
    pub(crate) fn approve(&self, server: &str, app: &str) -> Result<Approval, AppError> {
        let (host, app) = (host(server)?, key(app, "app")?);
        if host == Kind::Bitbucket.public() {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "host"));
        }
        let address = self.server(&host);
        let a: DeviceAnswer = self.form(
            format!("{address}/oauth/authorize_device"),
            None,
            &[("client_id", app), ("scope", SCOPE)],
        )?;
        if !a.error.is_empty() {
            return Err(AppError::new(ErrorCode::ForgeAppRefused));
        }
        // The page opened is one of this server, never another one.
        let same = a.verification_uri.starts_with(&format!("{address}/"));
        if a.device_code.is_empty() || a.user_code.is_empty() || !same {
            return Err(wire::unavailable("unexpected device answer"));
        }
        let approval = Approval {
            id: Id::new().to_string(),
            code: line(&a.user_code),
            url: a.verification_uri,
            until: self.now().saturating_add(a.expires_in.saturating_mul(1000)),
        };
        let shortest = if self.base.is_some() { 0 } else { 5 };
        lock(&self.sessions).insert(
            approval.id.clone(),
            Session {
                host,
                app: app.to_string(),
                code: a.device_code,
                interval: Duration::from_secs(a.interval.max(shortest)),
                until: approval.until,
                stop: Arc::default(),
            },
        );
        Ok(approval)
    }

    /// Stops waiting for an approval.
    pub(crate) fn give_up(&self, id: &str) {
        if let Some(s) = lock(&self.sessions).get(id) {
            s.stop.store(true, Ordering::Relaxed);
        }
    }

    /// Waits until the user approves or refuses; `login` names the account
    /// of a token on a server.
    pub(crate) fn wait(
        &self,
        id: &str,
        login: impl Fn(&str, &str) -> Result<String, AppError>,
    ) -> Result<Account, AppError> {
        let (host, app, code, interval, until, stop) = {
            let sessions = lock(&self.sessions);
            let s = sessions
                .get(id)
                .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
            (
                s.host.clone(),
                s.app.clone(),
                s.code.clone(),
                s.interval,
                s.until,
                s.stop.clone(),
            )
        };
        let result = self
            .poll(&host, &app, &code, interval, until, &stop)
            .and_then(|tokens| {
                let name = login(&host, &tokens.access)?;
                let account = self.record(Kind::GitLab, &host, &app, &name, &Kept::Tokens(tokens.clone()))?;
                lock(&self.tokens).insert(host.clone(), tokens);
                Ok(account)
            });
        lock(&self.sessions).remove(id);
        result
    }

    fn poll(
        &self,
        host: &str,
        app: &str,
        code: &str,
        mut interval: Duration,
        until: i64,
        stop: &AtomicBool,
    ) -> Result<Tokens, AppError> {
        let turn = Duration::from_millis(100);
        loop {
            let mut waited = Duration::ZERO;
            while waited < interval.max(turn) {
                if stop.load(Ordering::Relaxed) {
                    return Err(AppError::new(ErrorCode::Cancelled));
                }
                std::thread::sleep(turn);
                waited += turn;
            }
            if self.now() > until {
                return Err(AppError::new(ErrorCode::ForgeCodeExpired));
            }
            let values = [("grant_type", DEVICE), ("device_code", code), ("client_id", app)];
            let answer: Answer = match self.form(format!("{}/oauth/token", self.server(host)), None, &values)
            {
                Ok(answer) => answer,
                // Asked again at the next turn, until the code ends.
                Err(e) if e.code() == ErrorCode::ForgeUnavailable => continue,
                Err(e) => return Err(e),
            };
            match answer.error.as_str() {
                "authorization_pending" => {}
                "slow_down" => interval += Duration::from_secs(5),
                "expired_token" => return Err(AppError::new(ErrorCode::ForgeCodeExpired)),
                "access_denied" => return Err(AppError::new(ErrorCode::ForgeDenied)),
                _ => return self.tokens_of(answer),
            }
        }
    }

    /// Forgets an account. The server keeps what was approved: the user
    /// removes it there.
    pub(crate) fn remove(&self, host: &str) -> Result<(), AppError> {
        match self.vault.delete(&reference(host)) {
            Err(e) if e.code() != ErrorCode::SecretNotFound => return Err(e),
            _ => {}
        }
        self.db.write(|tx| q::delete_forge_account(tx, host).db())?;
        self.refused(host);
        Ok(())
    }
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let at = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let all = at(0) << 16 | at(1) << 8 | at(2);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(TABLE[(all >> (18 - 6 * i) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
#[test]
fn a_pair_is_written_in_base64() {
    for (text, expected) in [
        ("", ""),
        ("a", "YQ=="),
        ("ab", "YWI="),
        ("abc", "YWJj"),
        ("key:s3cret", "a2V5OnMzY3JldA=="),
    ] {
        assert_eq!(base64(text.as_bytes()), expected);
    }
}
