//! What is asked of the forges.

use std::sync::Arc;

use nexora_core::{AppError, Clock, ErrorCode};
use nexora_db::Db;
use nexora_secrets::Store as Vault;
use serde::de::DeserializeOwned;

use crate::accounts::{Account, Accounts, Approval};
use crate::model::{Change, Comment, Issue, Kind, PAGE, Page, Place, Repository, Run, Subject};
use crate::{bitbucket, gitlab, wire};

/// Comments read at most.
const MAX_COMMENTS: usize = 100;

/// GitLab and Bitbucket. Every method blocks.
///
/// The questions about a repository can answer `FORGE_UNAVAILABLE`,
/// `FORGE_NOT_FOUND` (or not seen by this account), `FORGE_ACCOUNT_NEEDED`
/// (GitLab tells the comments to nobody else), `FORGE_FORBIDDEN`,
/// `FORGE_EXPIRED` (to connect again), `FORGE_LIMITED`, `FORGE_APP_REFUSED`.
#[derive(Clone)]
pub struct Forges {
    accounts: Arc<Accounts>,
}

impl std::fmt::Debug for Forges {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Forges").finish_non_exhaustive()
    }
}

impl Forges {
    /// The forges, their accounts in `db` and in `vault`. `base`: a server
    /// that answers instead of all of them, for the tests.
    #[must_use]
    pub fn new(db: Arc<Db>, vault: Arc<Vault>, clock: Arc<dyn Clock>, base: Option<String>) -> Self {
        Self {
            accounts: Arc::new(Accounts::new(db, vault, clock, base)),
        }
    }

    /// The accounts, by server.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn accounts(&self) -> Result<Vec<Account>, AppError> {
        self.accounts.list()
    }

    /// Starts to connect a GitLab server: `app` is the identifier of an
    /// application the user created there. The user then enters the code in
    /// the browser, while [`Forges::wait`] waits.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`host`, `app`), `FORGE_APP_REFUSED`,
    /// `FORGE_UNAVAILABLE`.
    pub fn approve(&self, host: &str, app: &str) -> Result<Approval, AppError> {
        self.accounts.approve(host, app)
    }

    /// Waits for the user to approve, then records the account.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `CANCELLED`, `FORGE_CODE_EXPIRED`, `FORGE_DENIED`,
    /// `FORGE_*`, database and vault errors.
    pub fn wait(&self, approval: &str) -> Result<Account, AppError> {
        self.accounts.wait(approval, |host, token| {
            let me: gitlab::Me = self.get(Kind::GitLab, host, Some(token), "/user")?;
            Ok(crate::model::line(&me.username))
        })
    }

    /// Stops waiting for an approval.
    pub fn give_up(&self, approval: &str) {
        self.accounts.give_up(approval);
    }

    /// Connects Bitbucket with the key and the secret of a private consumer
    /// of the user.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`key`, `secret`), `FORGE_APP_REFUSED`,
    /// `FORGE_*`, database and vault errors.
    pub fn connect_bitbucket(&self, key: &str, secret: &str) -> Result<Account, AppError> {
        self.accounts.connect_bitbucket(key, secret, |token| {
            let host = Kind::Bitbucket.public();
            let user: Result<bitbucket::User, _> = self.get(Kind::Bitbucket, host, Some(token), "/user");
            match user {
                Ok(user) => Ok(crate::model::line(&user.display_name)),
                // A consumer may read repositories without reading its owner.
                Err(e) if e.code() == ErrorCode::ForgeForbidden => Ok(String::new()),
                Err(e) => Err(e),
            }
        })
    }

    /// Forgets the account of a server.
    ///
    /// # Errors
    ///
    /// Database and vault errors.
    pub fn disconnect(&self, host: &str) -> Result<(), AppError> {
        self.accounts.remove(host)
    }

    fn get<T: DeserializeOwned>(
        &self,
        kind: Kind,
        host: &str,
        token: Option<&str>,
        path: &str,
    ) -> Result<T, AppError> {
        let url = format!("{}{path}", self.accounts.api(kind, host));
        let mut request = self.accounts.agent.get(url).header("Accept", "application/json");
        if let Some(token) = token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        wire::read(request.call())
    }

    /// Asks about a repository, with the account of its server if there is
    /// one.
    fn about<T: DeserializeOwned>(&self, place: &Place, path: &str) -> Result<T, AppError> {
        let path = match place.kind {
            Kind::GitLab => format!("/projects/{}{path}", wire::segment(&place.path)),
            Kind::Bitbucket => format!("/repositories/{}{path}", place.path),
        };
        let token = self.accounts.token(&place.host)?;
        let result = self.get(place.kind, &place.host, token.as_deref(), &path);
        match result {
            Err(e) if e.code() == ErrorCode::ForgeExpired => {
                self.accounts.refused(&place.host);
                Err(if token.is_none() {
                    AppError::new(ErrorCode::ForgeAccountNeeded)
                } else {
                    e
                })
            }
            other => other,
        }
    }

    fn page<A: DeserializeOwned, T: From<A>>(&self, place: &Place, path: &str) -> Result<Page<T>, AppError> {
        let (list, more) = match place.kind {
            Kind::GitLab => {
                let list: Vec<A> = self.about(place, path)?;
                let more = list.len() >= PAGE;
                (list, more)
            }
            Kind::Bitbucket => {
                let answer: bitbucket::Values<A> = self.about(place, path)?;
                (answer.values, answer.next.is_some())
            }
        };
        Ok(Page {
            list: list.into_iter().map(T::from).collect(),
            more,
        })
    }

    /// The repository itself.
    ///
    /// # Errors
    ///
    /// See [`Forges`].
    pub fn repository(&self, place: &Place) -> Result<Repository, AppError> {
        match place.kind {
            Kind::GitLab => self.about::<gitlab::Project>(place, "").map(Into::into),
            Kind::Bitbucket => self
                .about::<bitbucket::RepositoryAnswer>(place, "")
                .map(Into::into),
        }
    }

    /// The changes proposed, the last ones changed first; `page` from 1.
    ///
    /// # Errors
    ///
    /// See [`Forges`].
    pub fn changes(&self, place: &Place, all: bool, page: u32) -> Result<Page<Change>, AppError> {
        match place.kind {
            Kind::GitLab => {
                let state = if all { "all" } else { "opened" };
                let path =
                    format!("/merge_requests?state={state}&order_by=updated_at&per_page={PAGE}&page={page}");
                self.page::<gitlab::MergeRequest, _>(place, &path)
            }
            Kind::Bitbucket => {
                let state = if all {
                    "state=OPEN&state=MERGED&state=DECLINED&state=SUPERSEDED"
                } else {
                    "state=OPEN"
                };
                let path = format!("/pullrequests?{state}&sort=-updated_on&pagelen={PAGE}&page={page}");
                self.page::<bitbucket::PullRequest, _>(place, &path)
            }
        }
    }

    /// The issues, the last ones changed first; `page` from 1. None on
    /// Bitbucket.
    ///
    /// # Errors
    ///
    /// See [`Forges`].
    pub fn issues(&self, place: &Place, all: bool, page: u32) -> Result<Page<Issue>, AppError> {
        if place.kind == Kind::Bitbucket {
            return Ok(Page {
                list: Vec::new(),
                more: false,
            });
        }
        let state = if all { "all" } else { "opened" };
        let path = format!("/issues?state={state}&order_by=updated_at&per_page={PAGE}&page={page}");
        self.page::<gitlab::IssueAnswer, _>(place, &path)
    }

    /// The pipelines, the last ones first; `page` from 1.
    ///
    /// # Errors
    ///
    /// See [`Forges`].
    pub fn runs(&self, place: &Place, page: u32) -> Result<Page<Run>, AppError> {
        match place.kind {
            Kind::GitLab => {
                self.page::<gitlab::Pipeline, _>(place, &format!("/pipelines?per_page={PAGE}&page={page}"))
            }
            Kind::Bitbucket => {
                let path = format!("/pipelines/?sort=-created_on&pagelen={PAGE}&page={page}");
                self.page::<bitbucket::Pipeline, _>(place, &path)
            }
        }
    }

    /// The first comments of a change or of an issue.
    ///
    /// # Errors
    ///
    /// See [`Forges`].
    pub fn comments(&self, place: &Place, subject: Subject) -> Result<Vec<Comment>, AppError> {
        match (place.kind, subject) {
            (Kind::GitLab, subject) => {
                let on = match subject {
                    Subject::Change(n) => format!("merge_requests/{n}"),
                    Subject::Issue(n) => format!("issues/{n}"),
                };
                let path = format!("/{on}/notes?sort=asc&order_by=created_at&per_page={MAX_COMMENTS}");
                self.about(place, &path).map(gitlab::comments)
            }
            (Kind::Bitbucket, Subject::Change(n)) => {
                let path = format!("/pullrequests/{n}/comments?sort=created_on&pagelen={MAX_COMMENTS}");
                let answer: bitbucket::Values<bitbucket::CommentAnswer> = self.about(place, &path)?;
                Ok(bitbucket::comments(answer.values))
            }
            (Kind::Bitbucket, Subject::Issue(_)) => Ok(Vec::new()),
        }
    }
}
