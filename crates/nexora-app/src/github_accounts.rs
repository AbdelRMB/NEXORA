//! Several GitHub accounts: the main one, and the account used for an owner
//! or for one repository.

use std::collections::BTreeMap;

use nexora_core::AppError;
use nexora_github::{About, Account, Client};

use super::{GitHubService, REPOSITORIES_CHANGED, Repo, RepositoriesChanged};

/// The account used for an owner or a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountChoice {
    /// The owner, or the repository (`owner/name`), as GitHub writes it.
    pub place: String,
    /// The account the user chose (its identifier).
    pub chosen: Option<String>,
    /// The login of the account used when the user chose nothing.
    pub automatic: String,
}

impl GitHubService {
    /// The connected accounts, the main one first.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn accounts(&self) -> Result<Vec<Account>, AppError> {
        self.inner.auth.accounts()
    }

    /// The account used for `item`, if any.
    pub(super) fn account_of(&self, item: &Repo) -> Result<Option<Account>, AppError> {
        self.inner.auth.account_for(&about(item))
    }

    /// The client of the account used for `item`, for what names no
    /// repository.
    pub(super) fn client_of(&self, item: &Repo) -> Client {
        self.inner.client.at(about(item))
    }

    /// The login of the account used for a project, if any.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn login_of(&self, project_id: &str) -> Result<Option<String>, AppError> {
        let item = self.project(project_id)?;
        Ok(self.account_of(&item)?.map(|a| a.login))
    }

    fn choice(&self, place: &str) -> Result<AccountChoice, AppError> {
        Ok(AccountChoice {
            place: place.to_string(),
            chosen: self.inner.auth.chosen()?.remove(&place.to_lowercase()),
            automatic: self.inner.auth.automatic_for(place)?.map_or_default(|a| a.login),
        })
    }

    /// The account used for each owner of the repositories of this computer.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn owner_accounts(&self) -> Result<Vec<AccountChoice>, AppError> {
        let mut owners: BTreeMap<String, String> = BTreeMap::new();
        for item in self.items()? {
            owners.entry(item.owner.to_lowercase()).or_insert(item.owner);
        }
        // Chosen for an owner whose repositories are gone: still listed, to
        // be taken back.
        for place in self.inner.auth.chosen()?.into_keys() {
            if !place.contains('/') {
                owners.entry(place.clone()).or_insert(place);
            }
        }
        owners.values().map(|owner| self.choice(owner)).collect()
    }

    /// The account used for the repository of a project; none when it is
    /// not on GitHub.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn repository_account(&self, project_id: &str) -> Result<Option<AccountChoice>, AppError> {
        self.project(project_id)
            .ok()
            .map(|item| self.choice(&format!("{}/{}", item.owner, item.name)))
            .transpose()
    }

    /// Chooses the account of an owner or of a repository (`owner/name`),
    /// or lets NEXORA choose (`None`); the repositories are verified again.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, database errors.
    pub fn choose_account(&self, place: &str, account: Option<&str>) -> Result<(), AppError> {
        self.inner.auth.choose(place, account)?;
        self.after_login();
        Ok(())
    }

    /// Makes an account the main one.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn set_main_account(&self, account: &str) -> Result<(), AppError> {
        self.inner.auth.set_main(account)?;
        self.after_login();
        Ok(())
    }

    /// Disconnects an account: its token and what it read are removed.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, vault and database errors.
    pub fn remove_account(&self, account: &str) -> Result<(), AppError> {
        self.inner.auth.remove(account)?;
        self.inner
            .bus
            .publish(REPOSITORIES_CHANGED, RepositoriesChanged::default());
        if self.connected() {
            self.after_login();
        }
        Ok(())
    }

    /// `items` in groups of `size` at most, each read with one account.
    pub(super) fn by_account(&self, items: &[Repo], size: usize) -> Vec<Vec<Repo>> {
        let mut accounts: BTreeMap<String, Vec<Repo>> = BTreeMap::new();
        for item in items {
            let account = self.inner.auth.id_for(&about(item)).unwrap_or_default();
            accounts.entry(account).or_default().push(item.clone());
        }
        accounts
            .values()
            .flat_map(|list| list.chunks(size).map(<[Repo]>::to_vec))
            .collect()
    }
}

fn about(item: &Repo) -> About {
    About::Owner(format!("{}/{}", item.owner, item.name))
}
