//! GitHub Projects: the boards of the account and of its organizations.

use nexora_core::AppError;
use nexora_github::{Board, BoardInfo, CardValue, parse_reference};

use super::GitHubService;

/// Organizations asked at most.
const MAX_ORGANIZATIONS: usize = 20;

/// The boards the account sees.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Boards {
    /// The connection may read them (scope `project` or `read:project`).
    pub can_read: bool,
    /// It may change them (scope `project`).
    pub can_write: bool,
    /// The boards.
    pub list: Vec<BoardInfo>,
}

/// A change of a board, whose identifier comes first.
#[derive(Clone, Debug, PartialEq)]
pub enum BoardChange {
    /// A field of a card: the card, the field, its value if any.
    Value(String, String, String, Option<CardValue>),
    /// An issue or a pull request (`owner/name#12`, or its page), or the
    /// title of a draft.
    Add(String, String),
    /// A card put away.
    Archive(String, String),
    /// A card taken off.
    Remove(String, String),
}

impl GitHubService {
    /// The open boards of the account, then those of its organizations.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn boards(&self) -> Result<Boards, AppError> {
        let scopes = self.inner.auth.account()?.map_or_default(|a| a.scopes);
        let has = |scope: &str| scopes.is_empty() || scopes.iter().any(|s| s == scope);
        let can_write = has("project");
        if !can_write && !has("read:project") {
            return Ok(Boards::default());
        }
        let client = &self.inner.client;
        let mut list = client.boards()?;
        for organization in client.organizations()?.iter().take(MAX_ORGANIZATIONS) {
            // One that refuses this application does not hide the others.
            match client.organization_boards(&organization.login) {
                Ok(boards) => list.extend(boards),
                Err(e) => tracing::debug!(error = %e, "boards of an organization not read"),
            }
        }
        // The viewer may see the same board twice.
        let mut seen = std::collections::HashSet::new();
        list.retain(|b| seen.insert(b.id.clone()));
        Ok(Boards {
            can_read: true,
            can_write,
            list,
        })
    }

    /// A board with its cards.
    ///
    /// # Errors
    ///
    /// `GITHUB_NOT_FOUND`, `GITHUB_*`.
    pub fn board(&self, id: &str) -> Result<Board, AppError> {
        self.inner.client.board(id)
    }

    /// Changes a board.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn change_board(&self, change: &BoardChange) -> Result<(), AppError> {
        let client = &self.inner.client;
        match change {
            BoardChange::Value(board, card, field, value) => {
                client.set_card_value(board, card, field, value.as_ref())
            }
            BoardChange::Add(board, what) => {
                if let Some((owner, name, number)) = parse_reference(what) {
                    client.add_card(board, &owner, &name, number)
                } else {
                    client.add_draft(board, what)
                }
            }
            BoardChange::Archive(board, card) => client.remove_card(board, card, true),
            BoardChange::Remove(board, card) => client.remove_card(board, card, false),
        }
    }
}
