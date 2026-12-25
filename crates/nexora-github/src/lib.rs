//! GitHub integration: Device Flow, REST client with `ETag` cache, rate
//! limits and repository matching.
//!
//! [`Client`] calls the REST API: GET responses are cached in the database
//! with their `ETag` (a `304` costs no quota), requests wait for one of four
//! slots by priority, identical reads in flight are shared, and the client
//! switches to offline mode after three network failures. [`Auth`] connects
//! the account (Device Flow or personal token) and keeps its token in the
//! system vault.

mod about;
mod account;
mod action_settings;
mod alerts;
mod alias;
mod artifacts;
mod auth;
mod boards;
mod client;
mod code;
mod commits;
mod discussions;
mod explore;
mod gists;
mod history;
mod hooks;
mod issue_admin;
mod issues;
mod joblog;
mod labels;
mod merging;
mod notifications;
mod overview;
mod owners;
mod people;
mod pulls;
mod reactions;
mod releases;
mod repo_admin;
mod repos;
mod review;
mod rulesets;
mod runs;
mod search;
mod slots;
mod stats;
mod watched;
mod wire;
mod workflow_check;
mod workflows;

#[cfg(any(test, feature = "fake"))]
#[allow(
    clippy::unwrap_used,
    missing_debug_implementations,
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "a test tool, built as a library for the end-to-end tests"
)]
pub mod fake;
#[cfg(any(test, feature = "fake"))]
#[allow(clippy::unwrap_used, reason = "a test tool")]
mod test_server;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_fake;

pub use about::About;
pub use account::{GpgKey, KeyUse, Profile, ProfileDraft, Status, hidden, valid_email, valid_gpg_key};
pub use action_settings::{
    Approver, DeployFrom, Environment, MAX_WAIT, Place, SecretName, Variable, valid_setting_name,
};
pub use alerts::{Advisory, Alert, AlertKind, Severity};
pub use alias::{parse_hostname, resolve_aliases, valid_alias};
pub use artifacts::{Artifact, Cache, MAX_ARTIFACT};
pub use auth::{
    ACCOUNT_CHANGED, Account, AccountChanged, Auth, AuthConfig, BASE_SCOPES, DEFAULT_OAUTH_URL, Device,
    EXTRA_SCOPES, User, valid_scopes,
};
pub use boards::{
    Board, BoardField, BoardInfo, Card, CardKind, CardValue, FieldKind, FieldOption, parse_day,
    parse_reference,
};
pub use client::{
    CONNECTION_CHANGED, Client, Config, ConnectionChanged, DEFAULT_API_URL, MAX_PAGES, Meta, Priority,
    RATE_LIMITED, RateLimit, TTL_BRANCH, TTL_LIST, TTL_REPOSITORY, TTL_USER, Tokens,
};
pub use code::{BlameRange, Contributor, EntryKind, FileTree, GitRef, MAX_FILE, Readme, TreeEntry};
pub use commits::{FileChange, FileCommit};
pub use discussions::{Category, Discussion, DiscussionComment, DiscussionThread, Discussions, Said};
pub use explore::{
    CodeHit, Hit, Hits, MAX_HITS, Membership, OrgInvitation, OrgMember, Person, PersonHit, SearchKind,
};
pub use gists::{Gist, GistDraft, GistFile, MAX_GIST_FILE, MAX_GIST_FILES, valid_gist_name};
pub use history::{COMMIT_PAGE, CommitFiles, CommitPage, CommitStats, Range, files_cut};
pub use hooks::{
    DeployKey, EVERY_EVENT, HOOK_EVENTS, Pages, PagesDraft, PagesSource, Webhook, WebhookDraft,
    valid_public_key,
};
pub use issue_admin::{IssueFlags, IssueType, LockReason, SubIssues};
pub use issues::{CloseReason, Issue, IssueEdit, IssueEvent, IssueFilter, IssueStatus, NewIssue, Rename};
pub use joblog::{LogKind, LogLine, LogStyle, log_lines};
pub use labels::{LabelDraft, MilestoneDraft, MilestoneInfo};
pub use merging::{AutoMerge, Blocker, MergeRequest, Rerun, blockers, job_of};
pub use notifications::{Notification, Subject, Subjects, ThreadRepository, rfc3339};
pub use overview::{Asked, MAX_OVERVIEW, Overview};
pub use owners::{Owners, ReviewHints};
pub use people::{Invitation, Member, Role};
pub use pulls::{
    Actor, Check, CheckState, Checks, Comment, GitAuthor, GitCommit, Label, MergeMethod, Milestone, NewPull,
    PullCommit, PullEdit, PullFile, PullFilter, PullMeta, PullRef, PullRequest, PullState, PullStatus,
    RefRepo, Review, time_millis,
};
pub use reactions::{CrossReference, Echoes, Reaction, ReactionCount, Reactions};
pub use releases::{MAX_ASSET, Release, ReleaseAsset, ReleaseDraft};
pub use repo_admin::{Attention, RepoOption, RepoSettings, StarList, Starred, Stars, Watch, valid_topic};
pub use repos::{
    Access, Collaborator, Comparison, Email, NewRepository, Organization, Repository, key, no_reply_email,
    valid_name,
};
pub use review::{DraftComment, ReviewEvent, ReviewState, ReviewThread, Side, ThreadComment, suggestion};
pub use rulesets::{Branches, MAX_APPROVALS, ProtectedBranch, Rule, Ruleset, RulesetDraft};
pub use runs::{Job, JobLog, Run, RunFilter, RunRepository, RunState, RunStatusFilter, Step, branch_state};
pub use search::{CachedSubject, Concern, FoundPull};
pub use stats::{Package, PackageVersion, Traffic};
pub use watched::{PullNews, Trace, WatchedPull};
pub use workflow_check::{Fault, WorkflowProblem, is_workflow_file, workflow_problems};
pub use workflows::{InputKind, Workflow, WorkflowInput, dispatch_inputs};
