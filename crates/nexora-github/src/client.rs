//! The REST client: `ETag` cache, slots, rate limits, offline mode.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError, Weak};
use std::time::{Duration, SystemTime};

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Bus, Clock, ErrorCode, EventName};
use nexora_db::queries::github as q;
use nexora_db::{Db, DbResultExt};
use nexora_secrets::Secret;
use regex::Regex;
use serde::de::DeserializeOwned;

use crate::slots::{Slots, lock};
use crate::wire::{self, Reply};

/// The public API.
pub const DEFAULT_API_URL: &str = "https://api.github.com";

/// The host files are uploaded to for the API at `base`: its own for
/// github.com, `/api/uploads` on GitHub Enterprise Server, `base` itself
/// otherwise (a local server).
pub(crate) fn upload_base(base: &str) -> String {
    if base == DEFAULT_API_URL {
        "https://uploads.github.com".to_string()
    } else if let Some(host) = base.strip_suffix("/api/v3") {
        format!("{host}/api/uploads")
    } else {
        base.to_string()
    }
}
const API_VERSION: &str = "2022-11-28";
/// Bound of a response body.
const MAX_BODY: u64 = 16 << 20;
/// Bound of one request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Attempts of a failed read (network or server error).
const MAX_RETRIES: u32 = 3;
/// Consecutive network failures that switch to offline mode.
const OFFLINE_AFTER: u32 = 3;
/// Share of the quota under which background requests wait.
const LOW_QUOTA: f64 = 0.1;
/// Bound of a paged read.
pub const MAX_PAGES: usize = 10;
/// Cached responses expired for longer are purged.
const PURGE_AFTER: Duration = Duration::from_hours(720);

/// Requests in flight: what a pull request shows is read at once.
pub(crate) const MAX_REQUESTS: usize = 8;

/// How long a repository is trusted.
pub const TTL_REPOSITORY: Duration = Duration::from_secs(3600);
/// How long a branch head is trusted.
pub const TTL_BRANCH: Duration = Duration::from_secs(120);
/// How long a list is trusted.
pub const TTL_LIST: Duration = Duration::from_secs(300);
/// How long a user is trusted.
pub const TTL_USER: Duration = Duration::from_hours(6);

/// The quota is low or used up. Payload: [`RateLimit`].
pub const RATE_LIMITED: EventName = EventName::new("github.rateLimited");
/// GitHub became reachable or unreachable. Payload: [`ConnectionChanged`].
pub const CONNECTION_CHANGED: EventName = EventName::new("github.connectionChanged");

/// Orders the requests waiting for a slot, most urgent first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    /// An action of the user.
    User,
    /// The view shown.
    View,
    /// The global page.
    Page,
    /// Periodic refreshes.
    Background,
}

/// The state of the core API quota.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RateLimit {
    /// Requests per hour.
    pub limit: i64,
    /// Requests left.
    pub remaining: i64,
    /// When the quota resets, Unix milliseconds.
    pub reset: i64,
    /// End of a secondary limit, Unix milliseconds (0: none).
    pub paused_until: i64,
}

/// Payload of [`CONNECTION_CHANGED`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnectionChanged {
    /// Whether GitHub is reachable.
    pub online: bool,
}

/// Where a response came from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    /// Served from the cache, without a request or after a `304`.
    pub from_cache: bool,
    /// GitHub could not be reached: the cached copy is shown.
    pub stale: bool,
    /// When it was read, Unix milliseconds.
    pub fetched_at: i64,
    /// Scopes granted to the token, when GitHub sent them.
    pub scopes: Option<Vec<String>>,
    /// The pagination header.
    pub link: String,
}

/// Gives the token of the connected account.
pub trait Tokens: Send + Sync {
    /// The account ID and its token.
    ///
    /// # Errors
    ///
    /// `GITHUB_NOT_CONNECTED`, `GITHUB_AUTH_EXPIRED`, vault errors.
    fn token(&self) -> Result<(String, Secret), AppError>;
    /// GitHub refused the token.
    fn expired(&self);
}

/// Configures a [`Client`].
#[derive(Clone)]
pub struct Config {
    /// The API, [`DEFAULT_API_URL`] by default.
    pub base_url: String,
    /// The database, for the cache.
    pub db: Arc<Db>,
    /// Where the events go.
    pub bus: Bus,
    /// The time.
    pub clock: Arc<dyn Clock>,
    /// First delay between two attempts of a read (doubled each time).
    pub retry_delay: Duration,
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl Config {
    /// The default configuration.
    #[must_use]
    pub fn new(db: Arc<Db>, bus: Bus, clock: Arc<dyn Clock>) -> Self {
        Self {
            base_url: DEFAULT_API_URL.to_string(),
            db,
            bus,
            clock,
            retry_delay: Duration::from_millis(200),
        }
    }
}

#[derive(Clone, Debug)]
struct Cached {
    body: Arc<Vec<u8>>,
    meta: Meta,
}

type Shared = Result<Cached, (ErrorCode, BTreeMap<String, String>)>;

/// A read in flight, shared by identical requests.
#[derive(Debug, Default)]
struct Flight {
    done: Mutex<Option<Shared>>,
    ready: Condvar,
}

#[derive(Debug, Default)]
struct State {
    rate: RateLimit,
    failures: u32,
    offline: bool,
}

struct Inner {
    base: String,
    agent: ureq::Agent,
    db: Arc<Db>,
    bus: Bus,
    clock: Arc<dyn Clock>,
    retry_delay: Duration,
    tokens: OnceLock<Weak<dyn Tokens>>,
    slots: Slots,
    writes: Mutex<()>,
    flights: Mutex<HashMap<String, Arc<Flight>>>,
    state: Mutex<State>,
}

/// Calls the REST API. Cheap to clone; safe to share between threads.
#[derive(Clone)]
pub struct Client {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("base", &self.inner.base)
            .finish_non_exhaustive()
    }
}

fn next_link() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    #[allow(clippy::expect_used, reason = "constant pattern")]
    RE.get_or_init(|| Regex::new(r#"<([^>]+)>;\s*rel="next""#).expect("valid pattern"))
}

fn org_restricted() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    #[allow(clippy::expect_used, reason = "constant pattern")]
    RE.get_or_init(|| {
        Regex::new(r"(?i)organization has enabled OAuth App access restrictions|the `([^`]+)` organization has enabled")
            .expect("valid pattern")
    })
}

fn rebuild(code: ErrorCode, params: &BTreeMap<String, String>) -> AppError {
    params
        .iter()
        .fold(AppError::new(code), |e, (k, v)| e.param(k.clone(), v.clone()))
}

fn millis(d: Duration) -> i64 {
    i64::try_from(d.as_millis()).unwrap_or(i64::MAX)
}

impl Client {
    /// A client.
    #[must_use]
    pub fn new(cfg: Config) -> Self {
        Self {
            inner: Arc::new(Inner {
                base: cfg.base_url.trim_end_matches('/').to_string(),
                agent: wire::agent(REQUEST_TIMEOUT),
                db: cfg.db,
                bus: cfg.bus,
                clock: cfg.clock,
                retry_delay: cfg.retry_delay,
                tokens: OnceLock::new(),
                slots: Slots::new(MAX_REQUESTS),
                writes: Mutex::new(()),
                flights: Mutex::new(HashMap::new()),
                state: Mutex::new(State::default()),
            }),
        }
    }

    /// Sets where the tokens come from (once).
    pub fn set_tokens(&self, tokens: Weak<dyn Tokens>) {
        let _ = self.inner.tokens.set(tokens);
    }

    fn tokens(&self) -> Result<Arc<dyn Tokens>, AppError> {
        self.inner
            .tokens
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| AppError::new(ErrorCode::GitHubNotConnected))
    }

    pub(crate) fn now(&self) -> i64 {
        unix_millis(self.inner.clock.now())
    }

    pub(crate) fn db(&self) -> &Arc<Db> {
        &self.inner.db
    }

    /// The last known quota.
    #[must_use]
    pub fn rate(&self) -> RateLimit {
        lock(&self.inner.state).rate
    }

    /// Whether GitHub was reachable at the last request.
    #[must_use]
    pub fn online(&self) -> bool {
        !lock(&self.inner.state).offline
    }

    /// Reads a resource, from the cache while it is fresh, then with a
    /// conditional request. When GitHub cannot be reached, a cached copy is
    /// returned with [`Meta::stale`].
    ///
    /// # Errors
    ///
    /// `GITHUB_*` codes; `GITHUB_UNAVAILABLE` when the answer does not decode.
    pub fn get<T: DeserializeOwned>(
        &self,
        p: Priority,
        path: &str,
        ttl: Duration,
        force: bool,
    ) -> Result<(T, Meta), AppError> {
        let (body, meta) = self.get_raw(p, path, ttl, force)?;
        let value = serde_json::from_slice(&body)
            .map_err(|e| AppError::new(ErrorCode::GitHubUnavailable).with_cause(e))?;
        Ok((value, meta))
    }

    /// Like [`Client::get`], without decoding.
    ///
    /// # Errors
    ///
    /// `GITHUB_*` codes.
    pub fn get_raw(
        &self,
        p: Priority,
        path: &str,
        ttl: Duration,
        force: bool,
    ) -> Result<(Arc<Vec<u8>>, Meta), AppError> {
        let (account, token) = self.tokens()?.token()?;
        let key = format!("{account} GET {path}");
        let flight = {
            let mut flights = lock(&self.inner.flights);
            if let Some(f) = flights.get(&key) {
                Some(f.clone())
            } else {
                flights.insert(key.clone(), Arc::new(Flight::default()));
                None
            }
        };
        if let Some(flight) = flight {
            let mut done = lock(&flight.done);
            while done.is_none() {
                done = flight.ready.wait(done).unwrap_or_else(PoisonError::into_inner);
            }
            return match done.as_ref() {
                Some(Ok(c)) => Ok((c.body.clone(), c.meta.clone())),
                Some(Err((code, params))) => Err(rebuild(*code, params)),
                None => Err(AppError::new(ErrorCode::Internal)),
            };
        }
        let result = self.cached_get(p, &key, path, ttl, force, &token);
        if let Some(flight) = lock(&self.inner.flights).remove(&key) {
            *lock(&flight.done) = Some(match &result {
                Ok(c) => Ok(c.clone()),
                Err(e) => Err((e.code(), e.params().clone())),
            });
            flight.ready.notify_all();
        }
        result.map(|c| (c.body, c.meta))
    }

    fn cached_get(
        &self,
        p: Priority,
        key: &str,
        path: &str,
        ttl: Duration,
        force: bool,
        token: &Secret,
    ) -> Result<Cached, AppError> {
        let now = self.now();
        let cached = self.inner.db.read(|c| q::get_github_cache(c, key).db()).ok();
        if let Some(c) = cached.as_ref().filter(|c| !force && now < c.expires_at) {
            return Ok(Cached {
                body: Arc::new(c.body.clone()),
                meta: Meta {
                    from_cache: true,
                    fetched_at: c.fetched_at,
                    link: c.link.clone(),
                    ..Meta::default()
                },
            });
        }
        let mut headers = Vec::new();
        if let Some(c) = cached.as_ref().filter(|c| !c.etag.is_empty()) {
            headers.push(("If-None-Match", c.etag.clone()));
        }
        let reply = match self.send(p, "GET", path, None, &headers, token, true, false) {
            Ok(r) => r,
            Err(e) => {
                return match cached {
                    Some(c) if e.code() == ErrorCode::GitHubOffline => Ok(Cached {
                        body: Arc::new(c.body),
                        meta: Meta {
                            from_cache: true,
                            stale: true,
                            fetched_at: c.fetched_at,
                            link: c.link,
                            ..Meta::default()
                        },
                    }),
                    _ => Err(e),
                };
            }
        };
        let expires = now.saturating_add(millis(ttl));
        let mut meta = Meta {
            fetched_at: now,
            scopes: wire::scopes(&reply),
            ..Meta::default()
        };
        if reply.status == 304
            && let Some(c) = cached
        {
            let touch = q::TouchGitHubCacheParams {
                fetched_at: now,
                expires_at: expires,
                key: key.to_string(),
            };
            if let Err(e) = self.inner.db.write(|tx| q::touch_github_cache(tx, &touch).db()) {
                tracing::debug!(error = %e, "cache not refreshed");
            }
            meta.from_cache = true;
            meta.link = c.link;
            return Ok(Cached {
                body: Arc::new(c.body),
                meta,
            });
        }
        meta.link = reply.header("link").to_string();
        let put = q::PutGitHubCacheParams {
            key: key.to_string(),
            etag: reply.header("etag").to_string(),
            last_modified: reply.header("last-modified").to_string(),
            body: reply.body.clone(),
            link: meta.link.clone(),
            fetched_at: now,
            expires_at: expires,
        };
        if let Err(e) = self.inner.db.write(|tx| q::put_github_cache(tx, &put).db()) {
            tracing::debug!(error = %e, "response not cached");
        }
        Ok(Cached {
            body: Arc::new(reply.body),
            meta,
        })
    }

    /// Reads up to `max_pages` pages of a list (`per_page=100`).
    ///
    /// # Errors
    ///
    /// As [`Client::get`].
    pub fn get_pages<T: DeserializeOwned>(
        &self,
        p: Priority,
        path: &str,
        ttl: Duration,
        force: bool,
        max_pages: usize,
    ) -> Result<(Vec<T>, Meta), AppError> {
        let max_pages = if max_pages == 0 {
            MAX_PAGES
        } else {
            max_pages.min(MAX_PAGES)
        };
        let sep = if path.contains('?') { '&' } else { '?' };
        let mut next = Some(format!("{path}{sep}per_page=100"));
        let mut out = Vec::new();
        let mut first = None;
        for _ in 0..max_pages {
            let Some(page) = next.take() else { break };
            let (items, meta): (Vec<T>, Meta) = self.get(p, &page, ttl, force)?;
            out.extend(items);
            next = next_link()
                .captures(&meta.link)
                .and_then(|m| m.get(1))
                .and_then(|m| m.as_str().strip_prefix(self.inner.base.as_str()))
                .filter(|rest| rest.starts_with('/'))
                .map(String::from);
            first.get_or_insert(meta);
        }
        Ok((out, first.unwrap_or_default()))
    }

    /// Sends a write (`POST`, `PATCH`, `PUT`, `DELETE`) and decodes the
    /// answer, `None` when it is empty. Writes run one at a time and are
    /// never retried.
    ///
    /// # Errors
    ///
    /// `GITHUB_*` codes.
    pub fn write<T: DeserializeOwned>(
        &self,
        method: &str,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<Option<T>, AppError> {
        let (_, token) = self.tokens()?.token()?;
        let _one = lock(&self.inner.writes);
        let payload = body
            .map(serde_json::to_vec)
            .transpose()
            .map_err(AppError::internal)?;
        let reply = self.send(
            Priority::User,
            method,
            path,
            payload.as_deref(),
            &[],
            &token,
            false,
            false,
        )?;
        if reply.body.iter().all(u8::is_ascii_whitespace) {
            return Ok(None);
        }
        serde_json::from_slice(&reply.body)
            .map(Some)
            .map_err(|e| AppError::new(ErrorCode::GitHubUnavailable).with_cause(e))
    }

    /// Runs a GraphQL query that only reads, as often as a read is tried;
    /// what GitHub could not give is null in the answer.
    pub(crate) fn graphql_read(
        &self,
        p: Priority,
        query: &str,
        variables: &serde_json::Value,
    ) -> Result<serde_json::Value, AppError> {
        let (_, token) = self.tokens()?.token()?;
        let body = serde_json::to_vec(&serde_json::json!({ "query": query, "variables": variables }))
            .map_err(AppError::internal)?;
        let reply = self.send(p, "POST", "/graphql", Some(&body), &[], &token, true, false)?;
        let mut answer: serde_json::Value = serde_json::from_slice(&reply.body)
            .map_err(|e| AppError::new(ErrorCode::GitHubUnavailable).with_cause(e))?;
        if !answer["data"].is_object() {
            return Err(AppError::new(ErrorCode::GitHubValidation).param(
                "message",
                answer["errors"][0]["message"].as_str().unwrap_or_default(),
            ));
        }
        Ok(answer["data"].take())
    }

    /// Sends `bytes` to the upload host of the API (release assets), at
    /// `path`.
    pub(crate) fn upload<T: DeserializeOwned>(
        &self,
        path: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<Option<T>, AppError> {
        let (_, token) = self.tokens()?.token()?;
        let _one = lock(&self.inner.writes);
        let base = upload_base(&self.inner.base);
        let invalid = |e: ureq::http::Error| AppError::new(ErrorCode::InvalidArgument).with_cause(e);
        let mut b = ureq::http::Request::builder()
            .method("POST")
            .uri(format!("{base}{path}"))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", API_VERSION)
            .header("User-Agent", wire::user_agent())
            .header("Content-Type", content_type);
        if !token.is_empty() {
            b = b.header("Authorization", format!("Bearer {}", token.reveal()));
        }
        let req = b.body(bytes).map_err(invalid)?;
        let reply = match self
            .inner
            .agent
            .run(req)
            .map_err(|e| wire::network(&e))
            .and_then(|r| wire::read(r, MAX_BODY))
        {
            Ok(r) => r,
            Err(e) => {
                if e.code() == ErrorCode::GitHubOffline {
                    self.network_failure();
                }
                return Err(e);
            }
        };
        self.network_success();
        self.read_rate(&reply);
        if !(200..300).contains(&reply.status) {
            return Err(self.status_error(&reply, false));
        }
        if reply.body.iter().all(u8::is_ascii_whitespace) {
            return Ok(None);
        }
        serde_json::from_slice(&reply.body)
            .map(Some)
            .map_err(|e| AppError::new(ErrorCode::GitHubUnavailable).with_cause(e))
    }

    /// Reads a file GitHub redirects to, at most `limit` bytes; says
    /// whether some are missing. Never cached.
    pub(crate) fn download(&self, p: Priority, path: &str, limit: u64) -> Result<(Vec<u8>, bool), AppError> {
        self.download_as(p, path, limit, None)
    }

    /// Like [`Client::download`], asking for the media type `accept`.
    pub(crate) fn download_as(
        &self,
        p: Priority,
        path: &str,
        limit: u64,
        accept: Option<&str>,
    ) -> Result<(Vec<u8>, bool), AppError> {
        let headers: Vec<(&str, String)> = accept.map(|a| ("Accept", a.to_string())).into_iter().collect();
        let (_, token) = self.tokens()?.token()?;
        self.admit(p)?;
        let _slot = self.inner.slots.acquire(p);
        let mut cut = false;
        let reply = self.once_with("GET", path, None, &headers, &token, false, |res| {
            let (reply, more) = wire::read_start(res, limit)?;
            cut = more;
            Ok(reply)
        })?;
        Ok((reply.body, cut))
    }

    /// Checks whether GitHub is reachable again and refreshes the quota
    /// (`GET /rate_limit` costs nothing).
    ///
    /// # Errors
    ///
    /// `GITHUB_*` codes.
    pub fn probe(&self) -> Result<(), AppError> {
        let (_, token) = self.tokens()?.token()?;
        self.once("GET", "/rate_limit", None, &[], &token, false)
            .map(|_| ())
    }

    /// The cached lists of issues and pull requests of the account.
    pub(crate) fn cached_lists(&self, limit: i64) -> Result<Vec<Vec<u8>>, AppError> {
        let (account, _) = self.tokens()?.token()?;
        self.inner
            .db
            .read(|c| q::list_github_cached_subjects(c, &format!("{account} GET "), limit).db())
    }

    /// Removes the cached responses expired for more than 30 days.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn purge_cache(&self) -> Result<usize, AppError> {
        let before = self.now().saturating_sub(millis(PURGE_AFTER));
        self.inner.db.write(|tx| q::purge_github_cache(tx, before).db())
    }

    /// Reads the account of a token that is not stored yet: a `401` says
    /// nothing about the connected account.
    pub(crate) fn user_of(&self, token: &Secret) -> Result<(crate::User, Vec<String>), AppError> {
        let reply = self.send(Priority::User, "GET", "/user", None, &[], token, true, true)?;
        let user: crate::User = serde_json::from_slice(&reply.body)
            .map_err(|e| AppError::new(ErrorCode::GitHubUnavailable).with_cause(e))?;
        if user.id == 0 {
            return Err(AppError::new(ErrorCode::GitHubUnavailable).with_cause("invalid user"));
        }
        Ok((user, wire::scopes(&reply).unwrap_or_default()))
    }

    /// One request with retries (reads only), under the slots and limits.
    #[allow(clippy::too_many_arguments, reason = "internal plumbing")]
    fn send(
        &self,
        p: Priority,
        method: &str,
        path: &str,
        payload: Option<&[u8]>,
        headers: &[(&str, String)],
        token: &Secret,
        read: bool,
        validating: bool,
    ) -> Result<Reply, AppError> {
        self.admit(p)?;
        let _slot = self.inner.slots.acquire(p);
        let attempts = if read { MAX_RETRIES } else { 1 };
        let mut last = AppError::new(ErrorCode::GitHubUnavailable);
        for attempt in 0..attempts {
            if attempt > 0 {
                let jitter = SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .map_or(0, |d| u64::from(d.subsec_nanos() % 1000));
                let base = self.inner.retry_delay * (1 << attempt);
                std::thread::sleep(
                    base + base.mul_f64(f64::from(u32::try_from(jitter).unwrap_or(0)) / 1000.0),
                );
            }
            match self.once(method, path, payload, headers, token, validating) {
                Ok(reply) => return Ok(reply),
                Err(e) => {
                    let retry = matches!(e.code(), ErrorCode::GitHubOffline | ErrorCode::GitHubUnavailable);
                    last = e;
                    if !retry {
                        break;
                    }
                }
            }
        }
        Err(last)
    }

    fn once(
        &self,
        method: &str,
        path: &str,
        payload: Option<&[u8]>,
        headers: &[(&str, String)],
        token: &Secret,
        validating: bool,
    ) -> Result<Reply, AppError> {
        self.once_with(method, path, payload, headers, token, validating, |res| {
            wire::read(res, MAX_BODY)
        })
    }

    /// One request, its answer read by `read`.
    #[allow(clippy::too_many_arguments, reason = "internal plumbing")]
    fn once_with(
        &self,
        method: &str,
        path: &str,
        payload: Option<&[u8]>,
        headers: &[(&str, String)],
        token: &Secret,
        validating: bool,
        read: impl FnOnce(ureq::http::Response<ureq::Body>) -> Result<Reply, AppError>,
    ) -> Result<Reply, AppError> {
        let mut b = ureq::http::Request::builder()
            .method(method)
            .uri(format!("{}{path}", self.inner.base))
            .header("X-GitHub-Api-Version", API_VERSION)
            .header("User-Agent", wire::user_agent());
        if !headers.iter().any(|(k, _)| *k == "Accept") {
            b = b.header("Accept", "application/vnd.github+json");
        }
        for (k, v) in headers {
            b = b.header(*k, v);
        }
        if !token.is_empty() {
            b = b.header("Authorization", format!("Bearer {}", token.reveal()));
        }
        let invalid = |e: ureq::http::Error| AppError::new(ErrorCode::InvalidArgument).with_cause(e);
        // A write without a body says it is empty, or it would be sent in
        // chunks whose end the server may not wait for.
        let payload = payload.or(matches!(method, "POST" | "PUT" | "PATCH").then_some(&[]));
        let sent = match payload {
            Some(body) => {
                let req = b
                    .header("Content-Type", "application/json")
                    .body(body)
                    .map_err(invalid)?;
                self.inner.agent.run(req)
            }
            None => self
                .inner
                .agent
                .run(b.body(ureq::SendBody::none()).map_err(invalid)?),
        };
        let reply = match sent.map_err(|e| wire::network(&e)).and_then(read) {
            Ok(r) => r,
            Err(e) => {
                if e.code() == ErrorCode::GitHubOffline {
                    self.network_failure();
                }
                return Err(e);
            }
        };
        self.network_success();
        self.read_rate(&reply);
        if reply.status == 304 || (200..300).contains(&reply.status) {
            return Ok(reply);
        }
        Err(self.status_error(&reply, validating))
    }

    fn status_error(&self, reply: &Reply, validating: bool) -> AppError {
        #[derive(serde::Deserialize, Default)]
        struct ApiError {
            #[serde(default)]
            message: String,
            #[serde(default)]
            errors: Vec<SubError>,
        }
        #[derive(serde::Deserialize, Default)]
        struct SubError {
            #[serde(default)]
            message: String,
        }
        let e: ApiError = serde_json::from_slice(&reply.body).unwrap_or_default();
        let mut msg = e.message;
        for sub in e.errors.into_iter().filter(|s| !s.message.is_empty()) {
            msg.push_str(" — ");
            msg.push_str(&sub.message);
        }
        let msg: String = msg.chars().take(500).collect();
        let limited = reply.status == 429
            || (reply.status == 403
                && (!reply.header("retry-after").is_empty()
                    || reply.header("x-ratelimit-remaining") == "0"
                    || msg.to_lowercase().contains("rate limit")));
        match reply.status {
            401 => {
                if !validating && let Ok(tokens) = self.tokens() {
                    tokens.expired();
                }
                AppError::new(ErrorCode::GitHubAuthExpired)
            }
            _ if limited => {
                let reset = self.secondary_pause(reply);
                AppError::new(ErrorCode::GitHubRateLimited).param("reset", reset.to_string())
            }
            403 => match org_restricted().captures(&msg) {
                Some(m) => AppError::new(ErrorCode::GitHubOrgRestricted)
                    .param("org", m.get(1).map_or("", |g| g.as_str())),
                None => AppError::new(ErrorCode::GitHubForbidden)
                    .param("scopes", reply.header("x-accepted-oauth-scopes")),
            },
            404 => AppError::new(ErrorCode::GitHubNotFound),
            // Disabled (the issues of a repository) or deleted (an old log).
            410 => AppError::new(ErrorCode::GitHubNotFound).param("gone", "true"),
            // 405: a pull request that cannot be merged.
            400 | 405 | 409 | 422 => AppError::new(ErrorCode::GitHubValidation).param("message", msg),
            status => AppError::new(ErrorCode::GitHubUnavailable).with_cause(format!("status {status}")),
        }
    }

    /// Background work waits for the reset when the quota is low; nothing
    /// is sent during a secondary pause.
    fn admit(&self, p: Priority) -> Result<(), AppError> {
        let (rate, offline) = {
            let s = lock(&self.inner.state);
            (s.rate, s.offline)
        };
        let now = self.now();
        if offline && p == Priority::Background {
            return Err(AppError::new(ErrorCode::GitHubOffline));
        }
        if rate.paused_until > now {
            return Err(
                AppError::new(ErrorCode::GitHubRateLimited).param("reset", rate.paused_until.to_string())
            );
        }
        #[allow(clippy::cast_precision_loss, reason = "quotas are small")]
        let low =
            rate.limit > 0 && rate.reset > now && (rate.remaining as f64) < LOW_QUOTA * rate.limit as f64;
        if low && (p >= Priority::Page || rate.remaining == 0) {
            return Err(AppError::new(ErrorCode::GitHubRateLimited).param("reset", rate.reset.to_string()));
        }
        Ok(())
    }

    fn read_rate(&self, reply: &Reply) {
        let resource = reply.header("x-ratelimit-resource");
        if !resource.is_empty() && resource != "core" {
            return;
        }
        let num = |name: &str| reply.header(name).parse::<i64>().ok();
        let (Some(limit), Some(remaining), Some(reset)) = (
            num("x-ratelimit-limit"),
            num("x-ratelimit-remaining"),
            num("x-ratelimit-reset"),
        ) else {
            return;
        };
        #[allow(clippy::cast_precision_loss, reason = "quotas are small")]
        let is_low = |r: &RateLimit| r.limit > 0 && (r.remaining as f64) < LOW_QUOTA * r.limit as f64;
        let (became_low, rate) = {
            let mut s = lock(&self.inner.state);
            let was = is_low(&s.rate);
            s.rate.limit = limit;
            s.rate.remaining = remaining;
            s.rate.reset = reset.saturating_mul(1000);
            (is_low(&s.rate) && !was, s.rate)
        };
        if became_low {
            self.inner.bus.publish(RATE_LIMITED, rate);
        }
    }

    /// Records a secondary limit and returns its end.
    fn secondary_pause(&self, reply: &Reply) -> i64 {
        let now = self.now();
        let mut wait = 60_000;
        if let Some(s) = reply.header("retry-after").parse::<i64>().ok().filter(|s| *s > 0) {
            wait = s.saturating_mul(1000);
        } else if let Ok(reset) = reply.header("x-ratelimit-reset").parse::<i64>() {
            let d = reset.saturating_mul(1000) - now;
            if d > 0 {
                wait = d;
            }
        }
        let until = now.saturating_add(wait);
        let rate = {
            let mut s = lock(&self.inner.state);
            s.rate.paused_until = until;
            s.rate
        };
        self.inner.bus.publish(RATE_LIMITED, rate);
        until
    }

    fn network_failure(&self) {
        let changed = {
            let mut s = lock(&self.inner.state);
            s.failures += 1;
            let changed = s.failures >= OFFLINE_AFTER && !s.offline;
            s.offline |= changed;
            changed
        };
        if changed {
            self.inner
                .bus
                .publish(CONNECTION_CHANGED, ConnectionChanged { online: false });
        }
    }

    fn network_success(&self) {
        let changed = {
            let mut s = lock(&self.inner.state);
            let changed = s.offline;
            s.failures = 0;
            s.offline = false;
            changed
        };
        if changed {
            self.inner
                .bus
                .publish(CONNECTION_CHANGED, ConnectionChanged { online: true });
        }
    }
}
