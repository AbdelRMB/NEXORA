//! The account page: profile, status, addresses and keys.

use nexora_core::AppError;
use nexora_github::{DeployKey, Email, GpgKey, KeyUse, Profile, ProfileDraft, Status, hidden};

use super::GitHubService;

/// The account, and what the connection allows. A list is absent when a
/// permission is missing to read it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountPage {
    /// The profile.
    pub profile: Profile,
    /// The status, when GitHub shows it.
    pub status: Option<Status>,
    /// The email addresses.
    pub emails: Option<Vec<Email>>,
    /// The keys that pull and push.
    pub sign_in: Option<Vec<DeployKey>>,
    /// The SSH keys that sign commits.
    pub signing: Option<Vec<DeployKey>>,
    /// The GPG keys.
    pub gpg: Option<Vec<GpgKey>>,
    /// The profile, the status and the addresses can be changed.
    pub can_edit: bool,
}

/// A change to the account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountChange {
    /// The profile.
    Profile(ProfileDraft),
    /// The status.
    Status(Status),
    /// A new address.
    AddEmail(String),
    /// An address taken away.
    DeleteEmail(String),
    /// A new SSH key: its use, name and text.
    AddKey(KeyUse, String, String),
    /// An SSH key deleted.
    DeleteKey(KeyUse, i64),
    /// A new GPG key: its name and text.
    AddGpg(String, String),
    /// A GPG key deleted.
    DeleteGpg(i64),
}

/// `read`, or nothing when a permission is missing.
fn allowed<T>(scope: bool, read: impl FnOnce() -> Result<T, AppError>) -> Result<Option<T>, AppError> {
    if !scope {
        return Ok(None);
    }
    match read() {
        Ok(value) => Ok(Some(value)),
        Err(e) if hidden(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

impl GitHubService {
    /// The account, read now.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn account_page(&self) -> Result<AccountPage, AppError> {
        let scopes = self.inner.auth.account()?.map_or_default(|a| a.scopes);
        // A token that says nothing of its permissions is tried.
        let has = |any: &[&str]| scopes.is_empty() || scopes.iter().any(|s| any.contains(&s.as_str()));
        let client = &self.inner.client;
        Ok(AccountPage {
            profile: client.profile()?,
            // Its absence prevents nothing.
            status: client.status().ok(),
            emails: allowed(has(&["user", "user:email"]), || client.emails_now())?,
            sign_in: allowed(has(&["admin:public_key"]), || client.ssh_keys(KeyUse::SignIn))?,
            signing: allowed(has(&["admin:ssh_signing_key"]), || {
                client.ssh_keys(KeyUse::Signing)
            })?,
            gpg: allowed(has(&["admin:gpg_key"]), || client.gpg_keys())?,
            can_edit: has(&["user"]),
        })
    }

    /// Changes the account.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn change_account(&self, change: &AccountChange) -> Result<(), AppError> {
        let client = &self.inner.client;
        match change {
            AccountChange::Profile(draft) => client.save_profile(draft),
            AccountChange::Status(status) => client.set_status(status),
            AccountChange::AddEmail(email) => client.add_email(email),
            AccountChange::DeleteEmail(email) => client.delete_email(email),
            AccountChange::AddKey(of, title, key) => client.add_ssh_key(*of, title, key),
            AccountChange::DeleteKey(of, id) => client.delete_ssh_key(*of, *id),
            AccountChange::AddGpg(title, key) => client.add_gpg_key(title, key),
            AccountChange::DeleteGpg(id) => client.delete_gpg_key(*id),
        }
    }
}
