//! The pull requests that concern the account, in one request: what is
//! needed to say what happened to them since the last time.

use nexora_core::AppError;
use serde_json::{Value, json};

use crate::client::Client;
use crate::pulls::CheckState;

/// Someone who did something, with what identifies it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trace {
    /// GraphQL identifier.
    pub id: String,
    /// Who.
    pub author: String,
    /// For a review: `APPROVED`, `CHANGES_REQUESTED`, `COMMENTED`…
    pub state: String,
}

/// An open pull request followed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WatchedPull {
    /// Its repository, `owner/name`.
    pub repository: String,
    /// Its number.
    pub number: u64,
    /// Its title.
    pub title: String,
    /// The account opened it, or is assigned to it.
    pub own: bool,
    /// The review of the account is asked.
    pub to_review: bool,
    /// Its last review.
    pub review: Option<Trace>,
    /// Its last comment.
    pub comment: Option<Trace>,
    /// Its last commit.
    pub head: String,
    /// The checks of its last commit; none without any.
    pub checks: Option<CheckState>,
}

/// What happened to a pull request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PullNews {
    /// The review of the account is asked.
    ReviewAsked,
    /// Approved by someone.
    Approved(String),
    /// Changes asked by someone.
    ChangesAsked(String),
    /// Reviewed or commented by someone.
    Commented(String),
    /// The checks passed.
    ChecksPassed,
    /// A check failed.
    ChecksFailed,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn last(v: &Value) -> Option<Trace> {
    let v = v["nodes"].as_array()?.last()?;
    Some(Trace {
        id: text(&v["id"]),
        author: text(&v["author"]["login"]),
        state: text(&v["state"]),
    })
}

fn watched(v: &Value) -> WatchedPull {
    let commit = &v["commits"]["nodes"][0]["commit"];
    WatchedPull {
        repository: text(&v["repository"]["nameWithOwner"]),
        number: v["number"].as_u64().unwrap_or_default(),
        title: text(&v["title"]),
        own: false,
        to_review: false,
        review: last(&v["reviews"]),
        comment: last(&v["comments"]),
        head: text(&commit["oid"]),
        checks: match commit["statusCheckRollup"]["state"].as_str() {
            Some("SUCCESS") => Some(CheckState::Success),
            Some("FAILURE" | "ERROR") => Some(CheckState::Failure),
            Some(_) => Some(CheckState::Pending),
            None => None,
        },
    }
}

impl WatchedPull {
    /// What happened since `before`, except what `me` did.
    #[must_use]
    pub fn news(&self, before: Option<&Self>, me: &str) -> Vec<PullNews> {
        let Some(before) = before else {
            // Opened by the account, or asked for its review.
            return if self.to_review {
                vec![PullNews::ReviewAsked]
            } else {
                Vec::new()
            };
        };
        let mut news = Vec::new();
        if self.to_review && !before.to_review {
            news.push(PullNews::ReviewAsked);
        }
        let new = |now: &Option<Trace>, then: &Option<Trace>| {
            now.clone()
                .filter(|n| then.as_ref().is_none_or(|t| t.id != n.id) && !n.author.eq_ignore_ascii_case(me))
        };
        if let Some(review) = new(&self.review, &before.review) {
            news.push(match review.state.as_str() {
                "APPROVED" => PullNews::Approved(review.author),
                "CHANGES_REQUESTED" => PullNews::ChangesAsked(review.author),
                _ => PullNews::Commented(review.author),
            });
        }
        if let Some(comment) = new(&self.comment, &before.comment) {
            let said = PullNews::Commented(comment.author);
            if !news.contains(&said) {
                news.push(said);
            }
        }
        // The checks of the others are theirs.
        if self.own && (self.checks != before.checks || self.head != before.head) {
            match self.checks {
                Some(CheckState::Success) => news.push(PullNews::ChecksPassed),
                Some(CheckState::Failure) => news.push(PullNews::ChecksFailed),
                _ => {}
            }
        }
        news
    }
}

impl Client {
    /// The open pull requests opened by the account, assigned to it, or
    /// waiting for its review (30 of each at most, the last changed first).
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn watched_pulls(&self) -> Result<Vec<WatchedPull>, AppError> {
        const QUERY: &str = "query($own: String!, $assigned: String!, $review: String!) { \
            own: search(query: $own, type: ISSUE, first: 30) { nodes { ...P } } \
            assigned: search(query: $assigned, type: ISSUE, first: 30) { nodes { ...P } } \
            review: search(query: $review, type: ISSUE, first: 30) { nodes { ...P } } } \
            fragment P on PullRequest { number title repository { nameWithOwner } \
            reviews(last: 1) { nodes { id state author { login } } } \
            comments(last: 1) { nodes { id author { login } } } \
            commits(last: 1) { nodes { commit { oid statusCheckRollup { state } } } } }";
        let about = |who: &str| format!("is:pr is:open archived:false sort:updated-desc {who}:@me");
        let data = self.graphql(
            QUERY,
            &json!({
                "own": about("author"), "assigned": about("assignee"), "review": about("review-requested"),
            }),
        )?;
        let mut out: Vec<WatchedPull> = Vec::new();
        for part in ["own", "assigned", "review"] {
            let found = data[part]["nodes"].as_array().into_iter().flatten();
            for pull in found.filter(|v| v["number"].is_u64()).map(watched) {
                let same = |p: &&mut WatchedPull| p.number == pull.number && p.repository == pull.repository;
                let at = if let Some(known) = out.iter_mut().find(same) {
                    known
                } else {
                    out.push(pull);
                    let end = out.len() - 1;
                    &mut out[end]
                };
                if part == "review" {
                    at.to_review = true;
                } else {
                    at.own = true;
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trace(id: &str, author: &str, state: &str) -> Trace {
        Trace {
            id: id.into(),
            author: author.into(),
            state: state.into(),
        }
    }

    #[test]
    fn only_what_the_others_did_is_news() {
        let before = WatchedPull {
            own: true,
            head: "a".into(),
            checks: Some(CheckState::Pending),
            ..WatchedPull::default()
        };
        assert_eq!(before.news(Some(&before), "me"), []);
        assert_eq!(before.news(None, "me"), []);
        let mut now = before.clone();
        now.review = Some(trace("R1", "ana", "APPROVED"));
        now.comment = Some(trace("C1", "Me", ""));
        now.checks = Some(CheckState::Failure);
        assert_eq!(
            now.news(Some(&before), "me"),
            [PullNews::Approved("ana".into()), PullNews::ChecksFailed]
        );
        let asked = WatchedPull {
            to_review: true,
            ..WatchedPull::default()
        };
        assert_eq!(asked.news(None, "me"), [PullNews::ReviewAsked]);
    }

    #[test]
    fn checks_that_run_again_with_the_same_end_are_news_for_a_new_commit() {
        let before = WatchedPull {
            own: true,
            head: "a".into(),
            checks: Some(CheckState::Success),
            ..WatchedPull::default()
        };
        let mut now = before.clone();
        assert_eq!(now.news(Some(&before), "me"), []);
        now.head = "b".into();
        assert_eq!(now.news(Some(&before), "me"), [PullNews::ChecksPassed]);
        now.own = false;
        assert_eq!(now.news(Some(&before), "me"), []);
    }
}
