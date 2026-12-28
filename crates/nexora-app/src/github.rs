//! What the views know of GitHub: the account, the local repositories
//! linked to GitHub with their verified sync state, and the background
//! work (periodic verification, profile, probe while offline, cache purge,
//! SSH aliases). Never runs `git fetch`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use nexora_core::clock::unix_millis;
use nexora_core::github_host::{self, GitHubHost};
use nexora_core::{AppError, Bus, CancelToken, Clock, ErrorCode, EventName, Id, SystemClock};
use nexora_db::queries::app_meta::{SetMetaParams, get_meta, set_meta};
use nexora_db::queries::github::{self as q, ListGitHubRemotesRow};
use nexora_db::queries::models::GithubRepository;
use nexora_db::{Db, DbResultExt};
use nexora_discovery::events::{REMOTES_CHANGED, RemotesChanged};
use nexora_github::{
    Access, Account, Auth, AuthConfig, Client, Config, Device, Priority, RateLimit, key, no_reply_email,
};
use nexora_jobs::{Manager, PRIORITY_LOW, Scheduler, Spec, Task};
use nexora_secrets::Store;
use nexora_settings::{Registry, definitions as keys};

use crate::extensions::ids;
use crate::git::{GitService, OPERATION_COMPLETED, OperationCompleted, joined};

/// OAuth App client ID of this build (`NEXORA_GITHUB_CLIENT_ID` when it
/// was compiled); empty disables the Device Flow.
pub const CLIENT_ID: &str = match option_env!("NEXORA_GITHUB_CLIENT_ID") {
    Some(id) => id,
    None => "",
};

/// What is known of the repositories changed. Payload: [`RepositoriesChanged`].
pub const REPOSITORIES_CHANGED: EventName = EventName::new("github.repositoriesChanged");
/// Kind of the job that verifies every repository.
pub const JOB_SYNC: &str = "github.sync";
/// A verification on GitHub stays recent this long.
const VERIFIED_FOR: i64 = 3600 * 1000;
/// Repositories verified at the same time.
const SYNC_CONCURRENCY: usize = 4;
/// Repositories read together: few enough for GitHub to answer quickly.
const SYNC_GROUP: usize = 20;

/// Where the server chosen is kept: not a setting, which could be imported or
/// reset while accounts of another server are connected.
const SERVER_KEY: &str = "github.server";
/// Where the client ID of its OAuth App is kept.
const CLIENT_KEY: &str = "github.clientId";

/// The server chosen; github.com by default.
pub(crate) fn chosen_server(db: &Db) -> GitHubHost {
    let kept = db.read(|c| get_meta(c, SERVER_KEY).db()).unwrap_or_default();
    GitHubHost::parse(&kept).unwrap_or_default()
}

fn server_client_id(db: &Db) -> String {
    db.read(|c| get_meta(c, CLIENT_KEY).db()).unwrap_or_default()
}

/// The branch of the repository that the current branch follows, if any.
fn tracked_branch(item: &Repo) -> Option<&str> {
    let (remote, branch) = item.upstream.split_once('/')?;
    (remote == item.remote && !item.detached).then_some(branch)
}

/// Payload of [`REPOSITORIES_CHANGED`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepositoriesChanged {
    /// The projects concerned; empty: every one.
    pub project_ids: Vec<String>,
}

/// The account, the connection and the quota.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitHubStatus {
    /// The main account.
    pub account: Option<Account>,
    /// This build can use the Device Flow.
    pub device_flow: bool,
    /// GitHub was reachable at the last request.
    pub online: bool,
    /// The quota.
    pub rate: RateLimit,
}

/// The sync state of a repository with GitHub.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SyncState {
    /// Verified on GitHub: nothing to push or pull.
    Synced,
    /// Commits to push.
    Ahead,
    /// Commits to pull.
    Behind,
    /// Both.
    Diverged,
    /// The branch follows no remote branch.
    NoUpstream,
    /// Detached `HEAD`.
    Detached,
    /// GitHub has commits the last fetch did not bring.
    RemoteChangedSinceFetch,
    /// Not verified.
    #[default]
    Unknown,
}

/// Where the sync state comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SyncSource {
    /// The local remote-tracking refs (last fetch).
    #[default]
    Fetch,
    /// A recent verification on GitHub.
    GitHub,
}

/// How far a repository is known on GitHub.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// A GitHub remote, not verified.
    #[default]
    Remote,
    /// Readable on GitHub.
    Accessible,
    /// Unavailable (deleted, refused, restricted, archived, unreachable).
    Unavailable,
}

/// What the detail of a pull request shows.
#[derive(Clone, Debug, Default)]
pub struct PullDetail {
    /// The pull request, with its counts.
    pub pull: nexora_github::PullRequest,
    /// Its commits.
    pub commits: Vec<nexora_github::PullCommit>,
    /// The files it changes.
    pub files: Vec<nexora_github::PullFile>,
    /// The comments of its conversation.
    pub comments: Vec<nexora_github::Comment>,
    /// Its reviews.
    pub reviews: Vec<nexora_github::Review>,
    /// The checks of its last commit.
    pub checks: nexora_github::Checks,
    /// Its repository: the merge methods it accepts; `None` when unread.
    pub repo: Option<nexora_github::Repository>,
    /// Its base branch merges through a merge queue.
    pub queue: bool,
    /// Who could review it (an open one only).
    pub hints: nexora_github::ReviewHints,
    /// The reactions, and what mentions it.
    pub echoes: nexora_github::Echoes,
}

impl PullDetail {
    /// The owners of the files it changes (`CODEOWNERS`), without its
    /// author.
    #[must_use]
    pub fn code_owners(&self) -> Vec<String> {
        let Some(owners) = &self.hints.owners else {
            return Vec::new();
        };
        let mut list = owners.of_all(self.files.iter().map(|f| f.filename.as_str()));
        list.retain(|o| !o.eq_ignore_ascii_case(&self.pull.user.login));
        list
    }
}

/// A local repository linked to GitHub.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "flags of the table")]
pub struct Repo {
    /// The project.
    pub project_id: String,
    /// Its name.
    pub title: String,
    /// Its folder.
    pub path: String,
    /// Its status (`active`, `missing`…).
    pub project_status: String,
    /// Owner on GitHub.
    pub owner: String,
    /// Name on GitHub.
    pub name: String,
    /// The remote linked to it.
    pub remote: String,
    /// Its URL, without credentials.
    pub remote_url: String,
    /// How far it is known.
    pub level: Level,
    /// `accessible`, `not_found`, `forbidden`, `org_restricted`, `network`,
    /// `archived` or `unknown`.
    pub access: String,
    /// `owner/name` as GitHub says.
    pub full_name: String,
    /// Description.
    pub description: String,
    /// `public`, `private`, `internal`.
    pub visibility: String,
    /// Default branch.
    pub default_branch: String,
    /// A fork.
    pub fork: bool,
    /// Parent of a fork.
    pub parent: String,
    /// Archived.
    pub archived: bool,
    /// Stars.
    pub stars: i64,
    /// The account may push.
    pub can_push: bool,
    /// New name after a rename or a transfer.
    pub renamed_to: String,
    /// Page on GitHub.
    pub html_url: String,
    /// Last push, Unix milliseconds.
    pub pushed_at: i64,
    /// Last read on GitHub, Unix milliseconds.
    pub checked_at: i64,
    /// Current branch.
    pub branch: String,
    /// Its upstream (`origin/main`).
    pub upstream: String,
    /// Detached `HEAD`.
    pub detached: bool,
    /// Commits to push.
    pub ahead: i64,
    /// Commits to pull.
    pub behind: i64,
    /// `ahead` and `behind` are known.
    pub has_ahead_behind: bool,
    /// Changed files.
    pub changes: i64,
    /// Last commit, Unix milliseconds.
    pub last_commit_at: i64,
    /// Its subject.
    pub last_commit_subject: String,
    /// Last fetch, Unix milliseconds (0: never).
    pub fetched_at: i64,
    /// Sync state.
    pub sync: SyncState,
    /// Its source.
    pub sync_source: SyncSource,
    /// Verification on GitHub, Unix milliseconds.
    pub verified_at: i64,
    /// Commits on GitHub not fetched yet.
    pub remote_behind: i64,
    /// Local clones of the same repository.
    pub clones: usize,
    /// Where the last runs of the current branch stand, if it has any.
    pub ci: Option<nexora_github::RunState>,
}

/// Every local repository linked to GitHub.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Repositories {
    /// The repositories.
    pub items: Vec<Repo>,
    /// Repositories without any remote.
    pub local_only: i64,
    /// An account is connected.
    pub connected: bool,
}

/// Whether the commits will be credited to the connected account.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attribution {
    /// E-mail of the Git identity of the repository.
    pub identity_email: String,
    /// An account is connected.
    pub connected: bool,
    /// Its private address.
    pub no_reply: String,
    /// Its verified addresses.
    pub account_emails: Vec<String>,
    /// They could be read: without them, nothing is known.
    pub emails_read: bool,
    /// The identity is one of them.
    pub matches: bool,
}

impl Attribution {
    /// Whether to say that the commits are not linked to the account: only
    /// when its addresses were read and none of them is the identity's.
    #[must_use]
    pub fn warns(&self) -> bool {
        self.connected && self.emails_read && !self.matches && !self.identity_email.is_empty()
    }
}

/// A person who can be credited as co-author.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoAuthor {
    /// Login.
    pub login: String,
    /// Private address.
    pub email: String,
}

/// What [`GitHubService::kept`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeptAnswer<T> {
    /// The answer.
    pub value: T,
    /// GitHub need not be asked: it was read a moment ago.
    pub fresh: bool,
    /// Nothing is missing from it.
    pub whole: bool,
}

/// The collaborators of [`GitHubService`].
#[derive(Clone, Debug)]
pub struct Deps {
    /// The database.
    pub db: Arc<Db>,
    /// The event bus.
    pub bus: Bus,
    /// The settings.
    pub settings: Arc<Registry>,
    /// The background jobs.
    pub jobs: Manager,
    /// The vault of the token.
    pub store: Arc<Store>,
    /// Git (tracking refs, identity).
    pub git: GitService,
    /// Discovery (projects added by a clone or a creation).
    pub discovery: Arc<nexora_discovery::Service>,
    /// The API of a simulated GitHub (`None`: the server in use).
    pub api_url: Option<String>,
    /// Whether GitHub is on.
    pub extensions: crate::extensions::Extensions,
    /// The folder of the copies of the wikis.
    pub wikis: PathBuf,
}

struct Inner {
    auth: Arc<Auth>,
    db: Arc<Db>,
    bus: Bus,
    clock: Arc<dyn Clock>,
    settings: Arc<Registry>,
    jobs: Manager,
    git: GitService,
    discovery: Arc<nexora_discovery::Service>,
    extensions: crate::extensions::Extensions,
    wikis: PathBuf,
    runner: nexora_process::Runner,
    background: Mutex<Option<(CancelToken, JoinHandle<()>)>>,
    watches: Mutex<actions::Watches>,
    /// The pull requests followed.
    watched: Mutex<watched::Watched>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The GitHub service of the views. Cheap to clone.
#[derive(Clone)]
pub struct GitHubService {
    inner: Arc<Inner>,
    client: Client,
}

impl std::fmt::Debug for GitHubService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GitHubService").finish_non_exhaustive()
    }
}

/// Owner and name of a GitHub remote, directly or through an SSH alias.
fn github_remote(r: &ListGitHubRemotesRow) -> Option<(&str, &str)> {
    if r.owner.is_empty() || r.repo_name.is_empty() || r.owner.contains('/') {
        return None;
    }
    let server = github_host::current();
    let github = (r.provider == "github" && server.is(&r.host)) || server.is(&r.alias_hostname);
    github.then_some((r.owner.as_str(), r.repo_name.as_str()))
}

/// `origin`, else the remote of the upstream branch, else the first GitHub
/// remote.
fn primary_remote(rows: &[&ListGitHubRemotesRow]) -> Option<usize> {
    let gh: Vec<usize> = (0..rows.len())
        .filter(|i| github_remote(rows[*i]).is_some())
        .collect();
    let first = *gh.first()?;
    if let Some(i) = gh.iter().find(|i| rows[**i].remote_name == "origin") {
        return Some(*i);
    }
    if let Some((up, _)) = rows[first].upstream.split_once('/')
        && let Some(i) = gh.iter().find(|i| rows[**i].remote_name == up)
    {
        return Some(*i);
    }
    Some(first)
}

/// The sync state and its source. Never `Synced` without an upstream and
/// a recent verification on GitHub.
fn sync_state(item: &Repo, cache: &GithubRepository, now: i64) -> (SyncState, SyncSource) {
    if item.detached {
        return (SyncState::Detached, SyncSource::Fetch);
    }
    let Some((_, branch)) = item.upstream.split_once('/') else {
        return (SyncState::NoUpstream, SyncSource::Fetch);
    };
    let verified = cache.verified_at > 0
        && now - cache.verified_at < VERIFIED_FOR
        && cache.remote_branch == branch
        && !cache.remote_sha.is_empty();
    let source = if verified {
        SyncSource::GitHub
    } else {
        SyncSource::Fetch
    };
    match () {
        () if verified && cache.tracking_sha != cache.remote_sha => {
            (SyncState::RemoteChangedSinceFetch, SyncSource::GitHub)
        }
        () if item.ahead > 0 && item.behind > 0 => (SyncState::Diverged, source),
        () if item.ahead > 0 => (SyncState::Ahead, source),
        () if item.behind > 0 => (SyncState::Behind, source),
        () if verified => (SyncState::Synced, SyncSource::GitHub),
        () => (SyncState::Unknown, SyncSource::Fetch),
    }
}

/// Last fetch: the date of `FETCH_HEAD`.
fn fetched_at(git_dir: &str) -> i64 {
    std::fs::metadata(Path::new(git_dir).join("FETCH_HEAD"))
        .and_then(|m| m.modified())
        .map_or(0, unix_millis)
}

fn repo_item(
    r: &ListGitHubRemotesRow,
    owner: &str,
    name: &str,
    cache: Option<&GithubRepository>,
    now: i64,
) -> Repo {
    let title = r
        .display_name
        .clone()
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| r.name.clone());
    let mut item = Repo {
        project_id: r.project_id.clone(),
        title,
        path: r.path.clone(),
        project_status: r.project_status.clone(),
        owner: owner.to_string(),
        name: name.to_string(),
        remote: r.remote_name.clone(),
        remote_url: r.fetch_url.clone(),
        level: Level::Remote,
        access: Access::Unknown.as_str().to_string(),
        full_name: format!("{owner}/{name}"),
        description: String::new(),
        visibility: String::new(),
        default_branch: String::new(),
        fork: false,
        parent: String::new(),
        archived: false,
        stars: 0,
        can_push: false,
        renamed_to: String::new(),
        html_url: String::new(),
        pushed_at: 0,
        checked_at: 0,
        branch: r.head_branch.clone(),
        upstream: r.upstream.clone(),
        detached: r.is_detached == 1,
        ahead: r.ahead.unwrap_or(0),
        behind: r.behind.unwrap_or(0),
        has_ahead_behind: r.ahead.is_some() && r.behind.is_some(),
        changes: r.staged_count + r.unstaged_count + r.untracked_count + r.conflict_count,
        last_commit_at: r.last_commit_at.unwrap_or(0),
        last_commit_subject: r.last_commit_subject.clone(),
        fetched_at: fetched_at(&r.git_dir),
        sync: SyncState::Unknown,
        sync_source: SyncSource::Fetch,
        verified_at: 0,
        remote_behind: 0,
        clones: 1,
        ci: None,
    };
    let empty = GithubRepository::default();
    if let Some(c) = cache {
        item.access.clone_from(&c.access);
        item.checked_at = c.checked_at;
        if !c.full_name.is_empty() {
            item.full_name.clone_from(&c.full_name);
        }
        item.description.clone_from(&c.description);
        item.visibility.clone_from(&c.visibility);
        item.default_branch.clone_from(&c.default_branch);
        item.fork = c.is_fork == 1;
        item.parent.clone_from(&c.parent_full_name);
        item.archived = c.is_archived == 1;
        item.stars = c.stars;
        item.can_push = c.can_push == 1;
        item.renamed_to.clone_from(&c.renamed_to);
        item.html_url.clone_from(&c.html_url);
        item.pushed_at = c.pushed_at;
        let accessible = c.access == Access::Accessible.as_str();
        if accessible && c.is_archived == 1 {
            item.level = Level::Unavailable;
            item.access = "archived".into();
        } else if accessible {
            item.level = Level::Accessible;
        } else if c.access != Access::Unknown.as_str() {
            item.level = Level::Unavailable;
        }
    }
    let cache = cache.unwrap_or(&empty);
    (item.sync, item.sync_source) = sync_state(&item, cache, now);
    if item.sync_source == SyncSource::GitHub {
        item.verified_at = cache.verified_at;
        item.remote_behind = cache.compare_behind.unwrap_or(0);
    }
    item
}

impl GitHubService {
    /// The service, with the account's token in `deps.store`.
    #[must_use]
    pub fn new(deps: Deps) -> Self {
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let mut cfg = Config::new(deps.db.clone(), deps.bus.clone(), clock.clone());
        let server = github_host::current();
        cfg.base_url = server.api();
        // A server of a company does not know the application of this build.
        let client_id = if server.is_public() {
            CLIENT_ID.to_string()
        } else {
            server_client_id(&deps.db)
        };
        let mut account = AuthConfig::new(deps.db.clone(), deps.store, deps.bus.clone(), client_id);
        account.oauth_url = server.web();
        if let Some(url) = deps.api_url {
            // A simulated GitHub also connects the account.
            account.client_id = "simulated".into();
            account.oauth_url.clone_from(&url);
            cfg.base_url = url;
        }
        let client = Client::new(cfg);
        let auth = Auth::new(account, &client);
        Self {
            client,
            inner: Arc::new(Inner {
                auth,
                db: deps.db,
                bus: deps.bus,
                clock,
                settings: deps.settings,
                jobs: deps.jobs,
                git: deps.git,
                discovery: deps.discovery,
                extensions: deps.extensions,
                wikis: deps.wikis,
                runner: nexora_process::Runner::new(),
                background: Mutex::new(None),
                watches: Mutex::default(),
                watched: Mutex::default(),
            }),
        }
    }

    /// What `read` gives with the answers already on this computer, however
    /// old, without asking GitHub; `None` when what it needs is not there.
    pub fn kept<T>(&self, read: impl FnOnce(&Self) -> Result<T, AppError>) -> Option<KeptAnswer<T>> {
        let (client, seen) = self.client.kept();
        let service = Self {
            inner: self.inner.clone(),
            client,
        };
        let value = read(&service).ok()?;
        Some(KeptAnswer {
            value,
            fresh: seen.is_fresh(),
            whole: seen.is_whole(),
        })
    }

    fn now(&self) -> i64 {
        unix_millis(self.inner.clock.now())
    }

    /// The client ID given for the server of a company; empty without one.
    #[must_use]
    pub fn client_id(&self) -> String {
        server_client_id(&self.inner.db)
    }

    /// Chooses another server, used from the next start: every account is
    /// disconnected first, since a token only belongs to its server.
    /// `client_id` is the one of the OAuth App made there: without it nobody
    /// could connect. github.com needs none.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`client`), vault and database errors.
    pub fn change_server(&self, host: &GitHubHost, client_id: &str) -> Result<(), AppError> {
        let known = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
        let missing = client_id.is_empty() && !host.is_public();
        if missing || client_id.len() > 100 || !client_id.chars().all(known) {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "client"));
        }
        self.inner.auth.logout()?;
        self.inner.db.write(|tx| {
            for (key, value) in [(SERVER_KEY, host.name()), (CLIENT_KEY, client_id)] {
                let (key, value) = (key.to_string(), value.to_string());
                set_meta(tx, &SetMetaParams { key, value }).db()?;
            }
            q::change_github_server(tx, host.name()).db().map(drop)
        })
    }

    /// The account, the connection and the quota. Never fails on the
    /// network.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn status(&self) -> Result<GitHubStatus, AppError> {
        let account = self.inner.auth.account()?;
        Ok(GitHubStatus {
            rate: account.as_ref().map_or_default(|a| self.client.rate(&a.id)),
            account,
            device_flow: self.inner.auth.device_flow_available(),
            online: self.client.online(),
        })
    }

    /// Whether an account is connected and not expired.
    #[must_use]
    pub fn connected(&self) -> bool {
        self.inner.auth.connected()
    }

    /// Starts the Device Flow: the user enters the code on GitHub.
    ///
    /// # Errors
    ///
    /// `GITHUB_DEVICE_FLOW_UNAVAILABLE`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn device_start(&self, extra_scopes: &[String]) -> Result<Device, AppError> {
        self.inner.auth.device_start(extra_scopes)
    }

    /// Waits for the approval of a Device Flow and connects (blocks: run
    /// it off the interface thread).
    ///
    /// # Errors
    ///
    /// `CANCELLED`, `GITHUB_DEVICE_EXPIRED`, `GITHUB_DEVICE_DENIED`, `GITHUB_*`.
    pub fn device_wait(&self, id: &str) -> Result<Account, AppError> {
        let account = self.inner.auth.device_wait(id)?;
        self.after_login();
        Ok(account)
    }

    /// Stops a Device Flow.
    pub fn device_cancel(&self, id: &str) {
        self.inner.auth.device_cancel(id);
    }

    /// Disconnects every account: tokens, accounts and cache are removed.
    ///
    /// # Errors
    ///
    /// Vault and database errors.
    pub fn logout(&self) -> Result<(), AppError> {
        self.inner.auth.logout()?;
        self.inner
            .bus
            .publish(REPOSITORIES_CHANGED, RepositoriesChanged::default());
        Ok(())
    }

    /// Forgets the answers kept about `repository` (`owner/name`): they are
    /// asked again.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn clear_cache_of(&self, repository: &str) -> Result<(), AppError> {
        self.inner
            .db
            .write(|tx| q::clear_github_cache_of(tx, repository).db())
            .map(drop)
    }

    fn after_login(&self) {
        if let Err(e) = self.refresh_all() {
            tracing::info!(error = %e, "GitHub repositories not verified");
        }
    }

    /// The local repositories linked to GitHub, with what GitHub said of
    /// them and their sync state.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn repositories(&self) -> Result<Repositories, AppError> {
        Ok(Repositories {
            items: self.items()?,
            local_only: self.inner.db.read(|c| q::count_local_only_repositories(c).db())?,
            connected: self.connected(),
        })
    }

    fn items(&self) -> Result<Vec<Repo>, AppError> {
        let rows = self.inner.db.read(|c| q::list_github_remotes(c).db())?;
        let cache: HashMap<String, GithubRepository> = self
            .inner
            .db
            .read(|c| q::list_github_repository_cache(c).db())?
            .into_iter()
            .map(|c| (c.repo_key.clone(), c))
            .collect();
        let mut order: Vec<&str> = Vec::new();
        let mut by_project: HashMap<&str, Vec<&ListGitHubRemotesRow>> = HashMap::new();
        for r in &rows {
            let list = by_project.entry(r.project_id.as_str()).or_default();
            if list.is_empty() {
                order.push(r.project_id.as_str());
            }
            list.push(r);
        }
        let now = self.now();
        let mut items = Vec::with_capacity(order.len());
        let mut clones: HashMap<String, usize> = HashMap::new();
        for id in order {
            let list = &by_project[id];
            let Some(i) = primary_remote(list) else { continue };
            let Some((owner, name)) = github_remote(list[i]) else {
                continue;
            };
            let repo_key = key(owner, name);
            *clones.entry(repo_key.clone()).or_default() += 1;
            items.push(repo_item(list[i], owner, name, cache.get(&repo_key), now));
        }
        let ci: HashMap<(String, String), String> = self
            .inner
            .db
            .read(|c| q::list_github_ci(c).db())?
            .into_iter()
            .map(|c| ((c.repo_key, c.branch), c.state))
            .collect();
        for item in &mut items {
            if !item.detached {
                item.ci = ci
                    .get(&(key(&item.owner, &item.name), item.branch.clone()))
                    .and_then(|s| nexora_github::RunState::parse(s));
            }
            item.clones = clones.get(&key(&item.owner, &item.name)).copied().unwrap_or(1);
        }
        Ok(items)
    }

    /// What is known on GitHub of a project's repository.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND` (no GitHub remote), database errors.
    pub fn project(&self, project_id: &str) -> Result<Repo, AppError> {
        Id::parse(project_id)?;
        self.items()?
            .into_iter()
            .find(|i| i.project_id == project_id)
            .ok_or_else(|| AppError::new(ErrorCode::NotFound))
    }

    /// Reads a project's repository on GitHub now.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, `GITHUB_*` (an unavailable repository
    /// is not an error: its access says why).
    pub fn refresh(&self, project_id: &str) -> Result<Repo, AppError> {
        let item = self.project(project_id)?;
        if let Err(e) = self.refresh_one(Priority::User, &item, true)
            && !matches!(
                e.code(),
                ErrorCode::GitHubNotFound | ErrorCode::GitHubForbidden | ErrorCode::GitHubOrgRestricted
            )
        {
            return Err(e);
        }
        self.inner.bus.publish(
            REPOSITORIES_CHANGED,
            RepositoriesChanged {
                project_ids: vec![project_id.to_string()],
            },
        );
        self.project(project_id)
    }

    /// Reads the metadata of a repository and verifies the tracked branch
    /// against GitHub.
    fn refresh_one(&self, p: Priority, item: &Repo, force: bool) -> Result<(), AppError> {
        let client = &self.client;
        client.repository(p, &item.owner, &item.name, force)?;
        self.read_ci(p, item, force);
        let Some(branch) = tracked_branch(item) else {
            return Ok(());
        };
        let remote_sha = match client.branch_head(p, &item.owner, &item.name, branch, force) {
            Ok(sha) => sha,
            // The branch was deleted on GitHub.
            Err(e) if e.code() == ErrorCode::GitHubNotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        self.verify(p, item, branch, remote_sha)
    }

    /// Compares the tracked branch with its commit on GitHub, and keeps the
    /// answer.
    fn verify(&self, p: Priority, item: &Repo, branch: &str, remote_sha: String) -> Result<(), AppError> {
        let client = &self.client;
        let tracking = self
            .inner
            .git
            .head_of(&item.project_id, &format!("refs/remotes/{}", item.upstream))
            .unwrap_or_default();
        let (mut ahead, mut behind) = (None, None);
        if !tracking.is_empty()
            && tracking != remote_sha
            && let Ok(cmp) = client.compare(p, &item.owner, &item.name, &tracking, &remote_sha)
        {
            ahead = Some(cmp.behind_by);
            behind = Some(cmp.ahead_by);
        }
        let params = q::SetGitHubVerificationParams {
            remote_branch: branch.to_string(),
            remote_sha,
            tracking_sha: tracking,
            compare_ahead: ahead,
            compare_behind: behind,
            verified_at: self.now(),
            repo_key: key(&item.owner, &item.name),
        };
        self.inner
            .db
            .write(|tx| q::set_github_verification(tx, &params).db())
    }

    /// Verifies every repository on GitHub in a background job and returns
    /// its ID (the running one if there is one). Never runs `git fetch`.
    ///
    /// # Errors
    ///
    /// `GITHUB_NOT_CONNECTED`, job errors.
    pub fn refresh_all(&self) -> Result<Id, AppError> {
        if !self.connected() {
            return Err(AppError::new(ErrorCode::GitHubNotConnected));
        }
        let this = self.clone();
        match self
            .inner
            .jobs
            .submit(Spec::new(JOB_SYNC, "all", PRIORITY_LOW, move |job| {
                this.sync_all(job.cancel_token(), &|done, total| {
                    job.progress(done, total, "", "");
                })
            })) {
            Err(e) if e.code() == ErrorCode::JobAlreadyRunning => self
                .inner
                .jobs
                .list()
                .into_iter()
                .find(|j| j.kind == JOB_SYNC)
                .map(|j| j.id)
                .ok_or(e),
            other => other,
        }
    }

    /// Verifies `items`, read with one account, their description and their branch read in one
    /// request. Those GitHub did not give, or all of them if it refused, are
    /// read one by one: that tells why.
    fn refresh_some(&self, items: &[Repo], cancel: &CancelToken, done: &(dyn Fn(&Repo) + Sync)) {
        let p = Priority::Background;
        let asked: Vec<nexora_github::Asked> = items
            .iter()
            .map(|i| nexora_github::Asked {
                owner: i.owner.clone(),
                name: i.name.clone(),
                branch: tracked_branch(i).unwrap_or_default().to_string(),
            })
            .collect();
        let client = items
            .first()
            .map_or_else(|| self.client.clone(), |item| self.client_of(item));
        let seen = client.overview(p, &asked).unwrap_or_else(|e| {
            tracing::debug!(error = %e, "repositories not read together");
            vec![None; items.len()]
        });
        for (item, seen) in items.iter().zip(seen) {
            if cancel.is_cancelled() {
                return;
            }
            let result = if let Some(seen) = seen {
                self.read_ci(p, item, false);
                match (tracked_branch(item), seen.head) {
                    (Some(branch), Some(head)) => self.verify(p, item, branch, head),
                    // No branch followed, or deleted on GitHub.
                    _ => Ok(()),
                }
            } else {
                self.refresh_one(p, item, false)
            };
            if let Err(e) = result {
                tracing::debug!(project = %item.project_id, error = %e, "repository not verified");
            }
            done(item);
        }
    }

    /// Verifies the repositories, a few at a time.
    fn sync_all(&self, cancel: &CancelToken, progress: &(dyn Fn(i64, i64) + Sync)) -> Result<(), AppError> {
        if !self.connected() {
            return Ok(());
        }
        let items = self.items()?;
        let groups = self.by_account(&items, SYNC_GROUP);
        let next = AtomicUsize::new(0);
        let done = AtomicI64::new(0);
        let total = i64::try_from(items.len()).unwrap_or(i64::MAX);
        let ids = Mutex::new(Vec::new());
        std::thread::scope(|s| {
            for _ in 0..SYNC_CONCURRENCY.min(groups.len()) {
                s.spawn(|| {
                    while !cancel.is_cancelled() {
                        let Some(group) = groups.get(next.fetch_add(1, Ordering::Relaxed)) else {
                            break;
                        };
                        self.refresh_some(group, cancel, &|item| {
                            ids.lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .push(item.project_id.clone());
                            progress(done.fetch_add(1, Ordering::Relaxed) + 1, total);
                        });
                    }
                });
            }
        });
        self.inner.bus.publish(
            REPOSITORIES_CHANGED,
            RepositoriesChanged {
                project_ids: ids.into_inner().unwrap_or_else(PoisonError::into_inner),
            },
        );
        if cancel.is_cancelled() {
            return Err(AppError::new(ErrorCode::Cancelled));
        }
        Ok(())
    }

    /// The repositories of the account and of its organisations.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn user_repositories(&self, force: bool) -> Result<Vec<nexora_github::Repository>, AppError> {
        self.client.user_repositories(force)
    }

    /// The organisations of the account.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn organizations(&self) -> Result<Vec<nexora_github::Organization>, AppError> {
        self.client.organizations()
    }

    /// The login of the main account, if any.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn login(&self) -> Result<Option<String>, AppError> {
        Ok(self.inner.auth.account()?.map(|a| a.login))
    }

    /// The pull requests of a project's repository on GitHub, most
    /// recently updated first.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` (not a GitHub repository), `GITHUB_*`.
    pub fn pull_requests(
        &self,
        project_id: &str,
        state: nexora_github::PullState,
        force: bool,
    ) -> Result<Vec<nexora_github::PullRequest>, AppError> {
        let item = self.project(project_id)?;
        self.client
            .pulls(Priority::View, &item.owner, &item.name, state, force)
    }

    /// Everything shown of a pull request: the pull request itself, its
    /// conversation, commits, files and checks. Comments, reviews and checks
    /// that cannot be read are left empty rather than failing the whole.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*` (for the pull request,
    /// its commits and its files).
    ///
    /// `head` is its last commit when the caller knows it: the checks are
    /// then read with the rest.
    pub fn pull_request(
        &self,
        project_id: &str,
        number: u64,
        head: Option<&str>,
        force: bool,
    ) -> Result<PullDetail, AppError> {
        let item = self.project(project_id)?;
        let (owner, name, c, p) = (&item.owner, &item.name, &self.client, Priority::View);
        let checks_of = |sha: &str| c.checks(p, owner, name, sha, force).unwrap_or_default();
        // Side by side: one after the other, the answers add up to seconds.
        std::thread::scope(|s| {
            let commits = s.spawn(|| c.pull_commits(p, owner, name, number, force));
            let files = s.spawn(|| c.pull_files(p, owner, name, number, force));
            let comments = s.spawn(|| {
                c.issue_comments(p, owner, name, number, force)
                    .unwrap_or_default()
            });
            let reviews = s.spawn(|| c.pull_reviews(p, owner, name, number, force).unwrap_or_default());
            let repo = s.spawn(|| c.repository(p, owner, name, false).ok());
            let early = head.map(|sha| (sha, s.spawn(move || checks_of(sha))));
            let pull = c.pull(p, owner, name, number, force)?;
            let early = early.map(|(sha, checks)| (sha, joined(checks)));
            let checks = match early {
                Some((sha, checks)) if sha == pull.head.sha => checks,
                // Commits were pushed since.
                _ => checks_of(&pull.head.sha),
            };
            // Only an open pull request may join a queue, or be reviewed.
            let open = pull.state == "open";
            let base = pull.base.branch.clone();
            let echoes = s.spawn(|| c.echoes(owner, name, number).unwrap_or_default());
            let queue = s.spawn({
                let base = base.clone();
                move || open && c.merge_queue(owner, name, &base).unwrap_or(false)
            });
            let hints = if open {
                c.review_hints(owner, name, number, &base).unwrap_or_default()
            } else {
                nexora_github::ReviewHints::default()
            };
            let queue = joined(queue);
            Ok(PullDetail {
                pull,
                commits: joined(commits)?,
                files: joined(files)?,
                comments: joined(comments),
                reviews: joined(reviews),
                checks,
                repo: joined(repo),
                queue,
                hints,
                echoes: joined(echoes),
            })
        })
    }

    /// The people who can be credited as co-authors of a commit, with
    /// their private address.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_*`.
    pub fn co_authors(&self, project_id: &str) -> Result<Vec<CoAuthor>, AppError> {
        let item = self.project(project_id)?;
        // The connected account makes the commit: never its own co-author.
        let me = self.account_of(&item)?.map_or_default(|a| a.login);
        Ok(self
            .client
            .collaborators(&item.owner, &item.name)?
            .into_iter()
            .filter(|c| !c.login.eq_ignore_ascii_case(&me))
            .map(|c| CoAuthor {
                email: no_reply_email(c.id, &c.login),
                login: c.login,
            })
            .collect())
    }

    /// Whether the commits of a repository will be credited to the
    /// connected account (the e-mail of the Git identity is one of its
    /// addresses, or its private address).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_*`, database errors.
    pub fn attribution(&self, project_id: &str) -> Result<Attribution, AppError> {
        Id::parse(project_id)?;
        let identity = self.inner.git.identity(project_id)?;
        let mut out = Attribution {
            identity_email: identity.email,
            ..Attribution::default()
        };
        // A repository that is not on GitHub: the main account.
        let item = self.project(project_id).ok();
        let acc = match &item {
            Some(item) => self.account_of(item)?,
            None => self.inner.auth.account()?,
        };
        let Some(acc) = acc else {
            return Ok(out);
        };
        out.connected = true;
        out.no_reply = no_reply_email(acc.id.parse().unwrap_or(0), &acc.login);
        let client = item
            .as_ref()
            .map_or_else(|| self.client.clone(), |item| self.client_of(item));
        match client.emails() {
            Ok(emails) => {
                out.emails_read = true;
                out.account_emails = emails
                    .into_iter()
                    .filter(|e| e.verified)
                    .map(|e| e.email)
                    .collect();
            }
            // Never says "not linked" on a guess.
            Err(e) => tracing::info!(error = %e, "account addresses not read"),
        }
        let lower = out.identity_email.to_lowercase();
        out.matches = !lower.is_empty()
            && (lower == out.no_reply.to_lowercase()
                || lower.ends_with(&format!(
                    "+{}@{}",
                    acc.login.to_lowercase(),
                    github_host::current().no_reply()
                ))
                || out
                    .account_emails
                    .iter()
                    .any(|e| e.eq_ignore_ascii_case(&out.identity_email)));
        Ok(out)
    }

    fn sync_interval(&self) -> Option<Duration> {
        self.inner
            .settings
            .string(keys::GITHUB_SYNC_INTERVAL)
            .parse::<u64>()
            .ok()
            .filter(|m| *m > 0)
            .map(|m| Duration::from_secs(m * 60))
    }

    /// Starts the background work: periodic verification (never a fetch),
    /// profile check every 6 hours, probe while offline, cache purge, SSH
    /// aliases, and the reclassification of a repository whose remotes
    /// changed.
    pub fn start_background(&self, scheduler: &Scheduler) {
        let (this, due) = (self.clone(), self.clone());
        scheduler.add(
            Task::new(
                "github.sync",
                {
                    let this = self.clone();
                    move || this.sync_interval().unwrap_or(Duration::from_hours(1))
                },
                move |cancel| {
                    this.inner.extensions.run(ids::GITHUB, || {
                        this.resolve_aliases();
                        this.sync_all(cancel, &|_, _| {})
                    })
                },
            )
            .first_delay(Duration::from_mins(3))
            .ready(move || {
                due.inner.extensions.enabled(ids::GITHUB)
                    && due.sync_interval().is_some()
                    && due.client.online()
                    && due.connected()
            }),
        );
        let (this, due, late) = (self.clone(), self.clone(), self.clone());
        scheduler.add(
            Task::new(
                "github.account",
                // A connection said expired is tried again soon.
                move || {
                    if late.inner.auth.any_expired() {
                        Duration::from_mins(15)
                    } else {
                        Duration::from_hours(6)
                    }
                },
                move |_| this.inner.auth.refresh_accounts(),
            )
            .first_delay(Duration::from_secs(10))
            .ready(move || {
                due.inner.extensions.enabled(ids::GITHUB)
                    && due.inner.auth.account().is_ok_and(|a| a.is_some())
            }),
        );
        let (this, due) = (self.clone(), self.clone());
        scheduler.add(
            Task::new(
                "github.probe",
                || Duration::from_mins(1),
                move |_| this.client.probe(),
            )
            .first_delay(Duration::from_mins(1))
            .ready(move || {
                due.inner.extensions.enabled(ids::GITHUB) && !due.client.online() && due.connected()
            }),
        );
        let this = self.clone();
        scheduler.add(
            Task::new(
                "github.cache",
                || Duration::from_hours(24),
                move |_| this.client.purge_cache().map(drop),
            )
            .first_delay(Duration::from_mins(15)),
        );
        let this = self.clone();
        scheduler.add(
            Task::new(
                "github.aliases",
                || Duration::from_hours(24),
                move |_| {
                    this.resolve_aliases();
                    Ok(())
                },
            )
            .first_delay(Duration::from_mins(2)),
        );
        self.schedule_runs(scheduler);
        self.schedule_pulls(scheduler);
        self.schedule_ahead(scheduler);
        self.follow_events();
    }

    fn resolve_aliases(&self) {
        if let Err(e) =
            nexora_github::resolve_aliases(&self.inner.runner, &self.inner.db, self.inner.clock.as_ref())
        {
            tracing::debug!(error = %e, "SSH aliases not resolved");
        }
    }

    /// A repository whose remotes changed is classified again; the runs a
    /// push may start are followed.
    fn follow_events(&self) {
        let events = self.inner.bus.subscribe(
            Some(Box::new(|name| {
                name == REMOTES_CHANGED || name == OPERATION_COMPLETED
            })),
            64,
        );
        let cancel = CancelToken::new();
        let (this, stop) = (self.clone(), cancel.clone());
        let thread = std::thread::Builder::new()
            .name("github-remotes".into())
            .spawn(move || {
                while !stop.is_cancelled() {
                    let Ok(event) = events.recv_timeout(Duration::from_millis(200)) else {
                        continue;
                    };
                    if let Some(done) = event.payload::<OperationCompleted>()
                        && done.operation == "push"
                        && done.error.is_none()
                    {
                        this.follow_push(&done.project_id);
                    }
                    let Some(change) = event.payload::<RemotesChanged>() else {
                        continue;
                    };
                    if this.connected()
                        && let Ok(item) = this.project(&change.project_id)
                        && let Err(e) = this.refresh_one(Priority::Background, &item, false)
                    {
                        tracing::debug!(error = %e, "repository not reclassified");
                    }
                    this.inner.bus.publish(
                        REPOSITORIES_CHANGED,
                        RepositoriesChanged {
                            project_ids: vec![change.project_id.clone()],
                        },
                    );
                }
            });
        match thread {
            Ok(t) => {
                *self
                    .inner
                    .background
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = Some((cancel, t));
            }
            Err(e) => tracing::warn!(error = %e, "cannot follow the remote changes"),
        }
    }

    /// Stops the background thread.
    pub fn stop_background(&self) {
        let taken = self
            .inner
            .background
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some((cancel, thread)) = taken {
            cancel.cancel();
            let _ = thread.join();
        }
    }
}

#[path = "github_desktop.rs"]
mod desktop;
pub use desktop::{CreateRequest, CreatedRemote, PublishRequest, RemoteRequest};

#[path = "github_pulls.rs"]
mod new_pull;
pub use new_pull::{PullChoices, PullDraft, PushFirst};

#[path = "github_actions.rs"]
mod actions;
pub use actions::{FOLLOW_EVERY, LogView, RunDetail, WORKFLOW_COMPLETED, WorkflowChoices, WorkflowCompleted};

#[path = "github_code.rs"]
mod code;
pub use code::{CodeCommit, RepoHome, RepoRefs};
#[path = "github_accounts.rs"]
mod accounts;
#[path = "github_admin.rs"]
mod admin;
pub use admin::{
    IntegrationChange, PeopleChange, ProtectionChange, RepoAdmin, RepoIntegrations, RepoPeople,
    RepoProtection,
};
#[path = "github_workflows.rs"]
mod workflow_settings;
pub use workflow_settings::{ActionsChange, RepoActions, read_secret_file};
#[path = "github_account.rs"]
mod account;
pub use account::{AccountChange, AccountPage};
#[path = "github_explore.rs"]
mod explore;
pub use explore::{ExploreHome, OrgChange, OrgInside, PersonPage, RemoteRepository, RemoteSubject};
#[path = "github_watched.rs"]
mod watched;
pub use accounts::AccountChoice;
pub use watched::{PULL_NEWS, PullChange};
#[path = "github_boards.rs"]
mod boards;
pub use boards::{BoardChange, Boards};
#[path = "github_discussions.rs"]
mod discussions;
pub use discussions::DiscussionChange;
#[path = "github_insights.rs"]
mod insights;
pub use insights::{CloseAlert, DeleteVersion, RepoPackages, RepoSecurity, RepoStats};
#[path = "github_warm.rs"]
mod warm;
#[path = "github_wiki.rs"]
mod wiki;
pub use wiki::Wiki;
#[path = "github_gists.rs"]
mod gists;
pub use gists::{GistList, gist_drafts};
#[path = "github_mentions.rs"]
mod mentions;
#[path = "github_sorting.rs"]
mod sorting;
pub use sorting::{Sorting, SortingChange, branch_for_issue};
#[path = "github_history.rs"]
mod history;
pub use history::{BranchAt, Presence, Timeline, TimelineCommit, TimelineRefs};
#[path = "github_issues.rs"]
mod issues;
#[path = "github_my_pulls.rs"]
mod my_pulls;
#[path = "github_notifications.rs"]
mod notifications;
pub use my_pulls::MyPull;
pub use notifications::{InboxThread, ThreadAction};
#[path = "github_releases.rs"]
mod releases;

#[path = "github_review.rs"]
mod review;
pub use issues::{IssueDetail, IssueDraft, IssueTemplate};
pub use review::PendingReview;

#[cfg(test)]
#[path = "github_tests.rs"]
mod tests;
