//! The discussions of a repository: only GraphQL gives them.

use nexora_core::{AppError, ErrorCode};
use serde_json::{Value, json};

use crate::client::Client;
use crate::pulls::{bad, valid_title};
use crate::repos::repo_path;
use crate::time_millis;

/// Longest text.
const MAX_BODY: usize = 65_536;

/// A category.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Category {
    /// GraphQL identifier.
    pub id: String,
    /// Its name.
    pub name: String,
    /// A comment can be the answer.
    pub answerable: bool,
}

/// A discussion, in a list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Discussion {
    /// Its number.
    pub number: u64,
    /// Title.
    pub title: String,
    /// Author.
    pub author: String,
    /// Its category.
    pub category: Category,
    /// A comment answers it.
    pub answered: bool,
    /// Comments, without the answers to them.
    pub comments: u64,
    /// Last change, Unix milliseconds.
    pub at: i64,
}

/// The discussions of a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Discussions {
    /// The repository has some.
    pub enabled: bool,
    /// GraphQL identifier of the repository.
    pub repository: String,
    /// The categories.
    pub categories: Vec<Category>,
    /// The discussions, the last changed first (50 at most).
    pub list: Vec<Discussion>,
}

/// Something said in a discussion.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    /// GraphQL identifier.
    pub id: String,
    /// Author; empty when the account is gone.
    pub author: String,
    /// Text, Markdown.
    pub body: String,
    /// When, Unix milliseconds.
    pub at: i64,
}

/// A comment, and what was answered to it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscussionComment {
    /// The comment.
    pub said: Said,
    /// It answers the discussion.
    pub answer: bool,
    /// The account may say that it does, or that it does not any more.
    pub can_mark: bool,
    /// The answers to it (50 at most).
    pub replies: Vec<Said>,
}

/// A discussion read whole.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscussionThread {
    /// What the list says of it.
    pub discussion: Discussion,
    /// Its text; the identifier is that of the discussion.
    pub said: Said,
    /// Nobody can answer any more.
    pub locked: bool,
    /// Page on GitHub.
    pub url: String,
    /// The comments (100 at most).
    pub comments: Vec<DiscussionComment>,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn category(v: &Value) -> Category {
    Category {
        id: text(&v["id"]),
        name: text(&v["name"]),
        answerable: v["isAnswerable"] == true,
    }
}

fn discussion(v: &Value) -> Discussion {
    Discussion {
        number: v["number"].as_u64().unwrap_or_default(),
        title: text(&v["title"]),
        author: text(&v["author"]["login"]),
        category: category(&v["category"]),
        answered: v["isAnswered"] == true,
        comments: v["comments"]["totalCount"].as_u64().unwrap_or_default(),
        at: v["updatedAt"].as_str().map_or_default(time_millis),
    }
}

fn said(v: &Value) -> Said {
    Said {
        id: text(&v["id"]),
        author: text(&v["author"]["login"]),
        body: text(&v["body"]),
        at: v["createdAt"].as_str().map_or_default(time_millis),
    }
}

fn nodes(v: &Value) -> impl Iterator<Item = &Value> {
    v["nodes"].as_array().into_iter().flatten()
}

fn valid_body(body: &str) -> Result<&str, AppError> {
    let body = body.trim();
    if body.is_empty() || body.len() > MAX_BODY {
        return Err(bad("body"));
    }
    Ok(body)
}

impl Client {
    /// The discussions of a repository, in one category when given.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn discussions(
        &self,
        owner: &str,
        name: &str,
        of_category: Option<&str>,
    ) -> Result<Discussions, AppError> {
        repo_path(owner, name)?;
        let data = self.graphql(
            "query($owner: String!, $name: String!, $category: ID) { \
             repository(owner: $owner, name: $name) { id hasDiscussionsEnabled \
             discussionCategories(first: 50) { nodes { id name isAnswerable } } \
             discussions(first: 50, categoryId: $category, \
             orderBy: { field: UPDATED_AT, direction: DESC }) { nodes { number title \
             author { login } category { id name isAnswerable } isAnswered updatedAt \
             comments { totalCount } } } } }",
            &json!({ "owner": owner, "name": name, "category": of_category }),
        )?;
        let r = &data["repository"];
        if r.is_null() {
            return Err(AppError::new(ErrorCode::GitHubNotFound));
        }
        Ok(Discussions {
            enabled: r["hasDiscussionsEnabled"] == true,
            repository: text(&r["id"]),
            categories: nodes(&r["discussionCategories"]).map(category).collect(),
            list: nodes(&r["discussions"]).map(discussion).collect(),
        })
    }

    /// A discussion with its comments.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_NOT_FOUND`, `GITHUB_*`.
    pub fn discussion(&self, owner: &str, name: &str, number: u64) -> Result<DiscussionThread, AppError> {
        repo_path(owner, name)?;
        let data = self.graphql(
            "query($owner: String!, $name: String!, $number: Int!) { \
             repository(owner: $owner, name: $name) { discussion(number: $number) { id number title \
             body url locked createdAt updatedAt isAnswered author { login } \
             category { id name isAnswerable } comments(first: 100) { totalCount nodes { id body \
             createdAt isAnswer viewerCanMarkAsAnswer viewerCanUnmarkAsAnswer author { login } \
             replies(first: 50) { nodes { id body createdAt author { login } } } } } } } }",
            &json!({ "owner": owner, "name": name, "number": number }),
        )?;
        let v = &data["repository"]["discussion"];
        if v.is_null() {
            return Err(AppError::new(ErrorCode::GitHubNotFound));
        }
        Ok(DiscussionThread {
            discussion: discussion(v),
            said: said(v),
            locked: v["locked"] == true,
            url: text(&v["url"]),
            comments: nodes(&v["comments"])
                .map(|c| DiscussionComment {
                    said: said(c),
                    answer: c["isAnswer"] == true,
                    can_mark: c["viewerCanMarkAsAnswer"] == true || c["viewerCanUnmarkAsAnswer"] == true,
                    replies: nodes(&c["replies"]).map(said).collect(),
                })
                .collect(),
        })
    }

    /// Starts a discussion in a category; returns its number.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn create_discussion(
        &self,
        repository: &str,
        category: &str,
        title: &str,
        body: &str,
    ) -> Result<u64, AppError> {
        if !valid_title(title) {
            return Err(bad("title"));
        }
        if repository.is_empty() || category.is_empty() {
            return Err(bad("category"));
        }
        let input = json!({
            "repositoryId": repository, "categoryId": category,
            "title": title.trim(), "body": valid_body(body)?,
        });
        let data = self.graphql(
            "mutation($input: CreateDiscussionInput!) { createDiscussion(input: $input) { \
             discussion { number } } }",
            &json!({ "input": input }),
        )?;
        data["createDiscussion"]["discussion"]["number"]
            .as_u64()
            .ok_or_else(|| AppError::new(ErrorCode::GitHubUnavailable))
    }

    /// Comments a discussion, or answers one of its comments.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn comment_discussion(&self, discussion: &str, to: Option<&str>, body: &str) -> Result<(), AppError> {
        if discussion.is_empty() {
            return Err(bad("discussion"));
        }
        let mut input = json!({ "discussionId": discussion, "body": valid_body(body)? });
        if let Some(to) = to {
            input["replyToId"] = json!(to);
        }
        self.graphql(
            "mutation($input: AddDiscussionCommentInput!) { addDiscussionComment(input: $input) { \
             comment { id } } }",
            &json!({ "input": input }),
        )
        .map(drop)
    }

    /// Says that a comment answers the discussion, or that it does not any
    /// more.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn mark_answer(&self, comment: &str, on: bool) -> Result<(), AppError> {
        if comment.is_empty() {
            return Err(bad("comment"));
        }
        let query = if on {
            "mutation($id: ID!) { markDiscussionCommentAsAnswer(input: { id: $id }) { clientMutationId } }"
        } else {
            "mutation($id: ID!) { unmarkDiscussionCommentAsAnswer(input: { id: $id }) { clientMutationId } }"
        };
        self.graphql(query, &json!({ "id": comment })).map(drop)
    }
}
