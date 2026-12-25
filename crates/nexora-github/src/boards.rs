//! GitHub Projects: the boards of the account and of its organizations.
//! Only GraphQL gives them.

use std::collections::BTreeMap;

use nexora_core::clock::days_from_civil;
use nexora_core::{AppError, ErrorCode};
use serde_json::{Value, json};

use crate::client::Client;
use crate::pulls::{bad, valid_title};
use crate::repos::{repo_path, valid_name};

/// Pages of cards read at most, 100 each.
const MAX_PAGES: usize = 5;
/// What is read of a board in the lists.
const BOARD: &str =
    "id number title url closed owner { ... on User { login } ... on Organization { login } }";
/// What is read of a card.
const CARD: &str = "id isArchived content { __typename \
    ... on Issue { number title url state repository { nameWithOwner } } \
    ... on PullRequest { number title url state isDraft repository { nameWithOwner } } \
    ... on DraftIssue { title } } \
    fieldValues(first: 50) { nodes { \
    ... on ProjectV2ItemFieldTextValue { text field { ... on ProjectV2FieldCommon { id } } } \
    ... on ProjectV2ItemFieldNumberValue { number field { ... on ProjectV2FieldCommon { id } } } \
    ... on ProjectV2ItemFieldDateValue { date field { ... on ProjectV2FieldCommon { id } } } \
    ... on ProjectV2ItemFieldSingleSelectValue { optionId field { ... on ProjectV2FieldCommon { id } } } \
    ... on ProjectV2ItemFieldIterationValue { iterationId field { ... on ProjectV2FieldCommon { id } } } } }";
/// What is read of the fields.
const FIELDS: &str = "fields(first: 50) { nodes { ... on ProjectV2FieldCommon { id name dataType } \
    ... on ProjectV2SingleSelectField { options { id name color } } \
    ... on ProjectV2IterationField { configuration { iterations { id title } \
    completedIterations { id title } } } } }";

/// A board, in the list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BoardInfo {
    /// GraphQL identifier.
    pub id: String,
    /// Title.
    pub title: String,
    /// Whose it is.
    pub owner: String,
}

/// What a field holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    /// A text.
    Text,
    /// A number.
    Number,
    /// A day.
    Date,
    /// One of its options.
    Choice,
    /// One of its iterations.
    Iteration,
}

/// An option of a field, or an iteration.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldOption {
    /// Identifier.
    pub id: String,
    /// Name.
    pub name: String,
    /// Colour as GitHub names it (`BLUE`), may be empty.
    pub color: String,
}

/// A field that can be changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardField {
    /// Identifier.
    pub id: String,
    /// Name.
    pub name: String,
    /// What it holds.
    pub kind: FieldKind,
    /// The options or the iterations.
    pub options: Vec<FieldOption>,
}

/// The value of a field.
#[derive(Clone, Debug, PartialEq)]
pub enum CardValue {
    /// A text.
    Text(String),
    /// A number.
    Number(f64),
    /// A day, `YYYY-MM-DD`.
    Date(String),
    /// The identifier of an option.
    Choice(String),
    /// The identifier of an iteration.
    Iteration(String),
}

impl CardValue {
    /// The option or the iteration chosen.
    #[must_use]
    pub fn chosen(&self) -> Option<&str> {
        match self {
            Self::Choice(id) | Self::Iteration(id) => Some(id),
            _ => None,
        }
    }
}

/// What a card is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CardKind {
    /// An issue.
    Issue,
    /// A pull request.
    Pull,
    /// A draft, only on the board.
    Draft,
    /// Something the account may not see.
    #[default]
    Hidden,
}

/// A card.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    /// GraphQL identifier.
    pub id: String,
    /// What it is.
    pub kind: CardKind,
    /// Title.
    pub title: String,
    /// Its repository (`owner/name`), empty for a draft.
    pub repository: String,
    /// Its number, 0 for a draft.
    pub number: u64,
    /// Closed or merged.
    pub closed: bool,
    /// Page on GitHub, may be empty.
    pub url: String,
    /// The values, by field.
    pub values: BTreeMap<String, CardValue>,
}

/// A board read whole.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Board {
    /// GraphQL identifier.
    pub id: String,
    /// Title.
    pub title: String,
    /// Page on GitHub.
    pub url: String,
    /// The account may change it.
    pub can_write: bool,
    /// The fields that can be changed.
    pub fields: Vec<BoardField>,
    /// The cards, in the order of the board, without the archived ones.
    pub cards: Vec<Card>,
    /// There are more cards than those read.
    pub partial: bool,
}

/// The day `text` (`YYYY-MM-DD`) names, counted from 1970-01-01.
#[must_use]
pub fn parse_day(text: &str) -> Option<i64> {
    let mut parts = text.split('-');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    let (y, m, d) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    let valid = parts.next().is_none() && (1..=12).contains(&m) && (1..=31).contains(&d);
    valid.then(|| days_from_civil(y, m, d))
}

/// The issue or the pull request `text` names: `owner/name#12`, or its page
/// on GitHub.
#[must_use]
pub fn parse_reference(text: &str) -> Option<(String, String, u64)> {
    let text = text.trim();
    let (repository, number) = if let Some(path) = nexora_core::github_host::current().path_of(text) {
        let mut parts = path.split(['/', '?', '#']);
        let (owner, name) = (parts.next()?, parts.next()?);
        if !matches!(parts.next()?, "issues" | "pull") {
            return None;
        }
        (format!("{owner}/{name}"), parts.next()?.to_string())
    } else {
        let (repository, number) = text.split_once('#')?;
        (repository.to_string(), number.to_string())
    };
    let (owner, name) = repository.split_once('/')?;
    repo_path(owner, name).ok()?;
    let number = number.parse().ok().filter(|n| *n > 0)?;
    Some((owner.to_string(), name.to_string(), number))
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn nodes(v: &Value) -> impl Iterator<Item = &Value> {
    v["nodes"].as_array().into_iter().flatten()
}

fn infos(v: &Value) -> Vec<BoardInfo> {
    nodes(v)
        .filter(|b| b["id"].is_string() && b["closed"] != true)
        .map(|b| BoardInfo {
            id: text(&b["id"]),
            title: text(&b["title"]),
            owner: text(&b["owner"]["login"]),
        })
        .collect()
}

fn field(v: &Value) -> Option<BoardField> {
    let kind = match v["dataType"].as_str()? {
        "TEXT" => FieldKind::Text,
        "NUMBER" => FieldKind::Number,
        "DATE" => FieldKind::Date,
        "SINGLE_SELECT" => FieldKind::Choice,
        "ITERATION" => FieldKind::Iteration,
        // The title, the people, the labels: they are those of the issue.
        _ => return None,
    };
    let config = &v["configuration"];
    let lists = [
        &v["options"],
        &config["iterations"],
        &config["completedIterations"],
    ];
    let options = lists.into_iter().filter_map(Value::as_array).flatten();
    Some(BoardField {
        id: text(&v["id"]),
        name: text(&v["name"]),
        kind,
        options: options
            .map(|o| FieldOption {
                id: text(&o["id"]),
                name: o["name"]
                    .as_str()
                    .map_or_else(|| text(&o["title"]), str::to_string),
                color: text(&o["color"]),
            })
            .collect(),
    })
}

fn value(v: &Value) -> Option<(String, CardValue)> {
    let id = v["field"]["id"].as_str()?.to_string();
    let value = if let Some(option) = v["optionId"].as_str() {
        CardValue::Choice(option.into())
    } else if let Some(iteration) = v["iterationId"].as_str() {
        CardValue::Iteration(iteration.into())
    } else if let Some(date) = v["date"].as_str() {
        CardValue::Date(date.into())
    } else if let Some(number) = v["number"].as_f64() {
        CardValue::Number(number)
    } else {
        CardValue::Text(v["text"].as_str()?.into())
    };
    Some((id, value))
}

fn card(v: &Value) -> Card {
    let c = &v["content"];
    Card {
        id: text(&v["id"]),
        kind: match c["__typename"].as_str() {
            Some("Issue") => CardKind::Issue,
            Some("PullRequest") => CardKind::Pull,
            Some("DraftIssue") => CardKind::Draft,
            _ => CardKind::Hidden,
        },
        title: text(&c["title"]),
        repository: text(&c["repository"]["nameWithOwner"]),
        number: c["number"].as_u64().unwrap_or_default(),
        closed: matches!(c["state"].as_str(), Some("CLOSED" | "MERGED")),
        url: text(&c["url"]),
        values: nodes(&v["fieldValues"]).filter_map(value).collect(),
    }
}

impl Client {
    /// The open boards of the account.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn boards(&self) -> Result<Vec<BoardInfo>, AppError> {
        let query = format!("query {{ viewer {{ projectsV2(first: 50) {{ nodes {{ {BOARD} }} }} }} }}");
        let data = self.graphql(&query, &json!({}))?;
        Ok(infos(&data["viewer"]["projectsV2"]))
    }

    /// The open boards of an organization.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn organization_boards(&self, login: &str) -> Result<Vec<BoardInfo>, AppError> {
        valid_name(login)?;
        let query = format!(
            "query($login: String!) {{ organization(login: $login) {{ projectsV2(first: 50) {{ \
             nodes {{ {BOARD} }} }} }} }}"
        );
        let data = self.graphql(&query, &json!({ "login": login }))?;
        Ok(infos(&data["organization"]["projectsV2"]))
    }

    /// A board with its cards (500 at most).
    ///
    /// # Errors
    ///
    /// `GITHUB_NOT_FOUND`, `GITHUB_*`.
    pub fn board(&self, id: &str) -> Result<Board, AppError> {
        let query = format!(
            "query($id: ID!, $after: String) {{ node(id: $id) {{ ... on ProjectV2 {{ id title url \
             viewerCanUpdate {FIELDS} items(first: 100, after: $after) {{ \
             pageInfo {{ hasNextPage endCursor }} nodes {{ {CARD} }} }} }} }} }}"
        );
        let mut board = Board::default();
        let mut after = Value::Null;
        for _ in 0..MAX_PAGES {
            let data = self.graphql(&query, &json!({ "id": id, "after": after }))?;
            let v = &data["node"];
            if !v["id"].is_string() {
                return Err(AppError::new(ErrorCode::GitHubNotFound));
            }
            if after.is_null() {
                board.id = text(&v["id"]);
                board.title = text(&v["title"]);
                board.url = text(&v["url"]);
                board.can_write = v["viewerCanUpdate"] == true;
                board.fields = nodes(&v["fields"]).filter_map(field).collect();
            }
            let live = nodes(&v["items"]).filter(|i| i["isArchived"] != true);
            board.cards.extend(live.map(card));
            let page = &v["items"]["pageInfo"];
            board.partial = page["hasNextPage"] == true;
            if !board.partial {
                break;
            }
            after = page["endCursor"].clone();
        }
        Ok(board)
    }

    /// Changes a field of a card; nothing empties it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn set_card_value(
        &self,
        board: &str,
        card: &str,
        field: &str,
        value: Option<&CardValue>,
    ) -> Result<(), AppError> {
        let mut input = json!({ "projectId": board, "itemId": card, "fieldId": field });
        let Some(value) = value else {
            return self
                .graphql(
                    "mutation($input: ClearProjectV2ItemFieldValueInput!) { \
                     clearProjectV2ItemFieldValue(input: $input) { clientMutationId } }",
                    &json!({ "input": input }),
                )
                .map(drop);
        };
        input["value"] = match value {
            CardValue::Text(text) => json!({ "text": text }),
            CardValue::Number(n) if n.is_finite() => json!({ "number": n }),
            CardValue::Number(_) => return Err(bad("number")),
            CardValue::Date(day) if parse_day(day).is_some() => json!({ "date": day }),
            CardValue::Date(_) => return Err(bad("date")),
            CardValue::Choice(id) => json!({ "singleSelectOptionId": id }),
            CardValue::Iteration(id) => json!({ "iterationId": id }),
        };
        self.graphql(
            "mutation($input: UpdateProjectV2ItemFieldValueInput!) { \
             updateProjectV2ItemFieldValue(input: $input) { clientMutationId } }",
            &json!({ "input": input }),
        )
        .map(drop)
    }

    /// Adds an issue or a pull request to a board.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_NOT_FOUND`, `GITHUB_*`.
    pub fn add_card(&self, board: &str, owner: &str, name: &str, number: u64) -> Result<(), AppError> {
        repo_path(owner, name)?;
        let data = self.graphql(
            "query($owner: String!, $name: String!, $number: Int!) { \
             repository(owner: $owner, name: $name) { issueOrPullRequest(number: $number) { \
             ... on Issue { id } ... on PullRequest { id } } } }",
            &json!({ "owner": owner, "name": name, "number": number }),
        )?;
        let id = data["repository"]["issueOrPullRequest"]["id"]
            .as_str()
            .ok_or_else(|| AppError::new(ErrorCode::GitHubNotFound))?;
        self.graphql(
            "mutation($input: AddProjectV2ItemByIdInput!) { \
             addProjectV2ItemById(input: $input) { clientMutationId } }",
            &json!({ "input": { "projectId": board, "contentId": id } }),
        )
        .map(drop)
    }

    /// Adds a draft to a board.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn add_draft(&self, board: &str, title: &str) -> Result<(), AppError> {
        if !valid_title(title) {
            return Err(bad("title"));
        }
        self.graphql(
            "mutation($input: AddProjectV2DraftIssueInput!) { \
             addProjectV2DraftIssue(input: $input) { clientMutationId } }",
            &json!({ "input": { "projectId": board, "title": title.trim() } }),
        )
        .map(drop)
    }

    /// Takes a card off a board: archived, or deleted for good. The issue
    /// or the pull request stays.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn remove_card(&self, board: &str, card: &str, archive: bool) -> Result<(), AppError> {
        let query = if archive {
            "mutation($input: ArchiveProjectV2ItemInput!) { \
             archiveProjectV2Item(input: $input) { clientMutationId } }"
        } else {
            "mutation($input: DeleteProjectV2ItemInput!) { \
             deleteProjectV2Item(input: $input) { clientMutationId } }"
        };
        self.graphql(query, &json!({ "input": { "projectId": board, "itemId": card } }))
            .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reference_names_an_issue_or_a_pull_request() {
        let found = Some(("octo".to_string(), "demo".to_string(), 12));
        for text in [
            "octo/demo#12",
            " https://github.com/octo/demo/issues/12 ",
            "https://github.com/octo/demo/pull/12?tab=files",
            "https://github.com/octo/demo/pull/12#comment",
        ] {
            assert_eq!(parse_reference(text), found, "{text}");
        }
        for text in [
            "Fix #12",
            "octo/demo#0",
            "https://github.com/octo/demo",
            "https://example.com/octo/demo/issues/12",
            "Write the guide",
        ] {
            assert_eq!(parse_reference(text), None, "{text}");
        }
    }

    #[test]
    fn a_day_is_read() {
        assert_eq!(parse_day("1970-01-02"), Some(1));
        assert_eq!(parse_day("1970-13-02"), None);
        assert_eq!(parse_day("tomorrow"), None);
    }
}
