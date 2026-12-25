//! The reactions of a conversation, and the issues and pull requests that
//! mention it (GraphQL).

use std::collections::HashMap;

use nexora_core::AppError;
use serde_json::{Value, json};

use crate::client::Client;
use crate::pulls::{bad, time_millis};
use crate::repos::repo_path;

/// Pages of 100 messages read at most: as many as the messages themselves.
const MAX_PAGES: usize = 5;

/// A reaction GitHub knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reaction {
    /// Thumbs up.
    Up,
    /// Thumbs down.
    Down,
    /// Laugh.
    Laugh,
    /// Hooray.
    Hooray,
    /// Confused.
    Confused,
    /// Heart.
    Heart,
    /// Rocket.
    Rocket,
    /// Eyes.
    Eyes,
}

impl Reaction {
    /// All of them, in the order of GitHub.
    pub const ALL: [Self; 8] = [
        Self::Up,
        Self::Down,
        Self::Laugh,
        Self::Hooray,
        Self::Confused,
        Self::Heart,
        Self::Rocket,
        Self::Eyes,
    ];

    /// As GraphQL names it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Up => "THUMBS_UP",
            Self::Down => "THUMBS_DOWN",
            Self::Laugh => "LAUGH",
            Self::Hooray => "HOORAY",
            Self::Confused => "CONFUSED",
            Self::Heart => "HEART",
            Self::Rocket => "ROCKET",
            Self::Eyes => "EYES",
        }
    }

    /// Its picture.
    #[must_use]
    pub const fn emoji(self) -> &'static str {
        match self {
            Self::Up => "\u{1F44D}",
            Self::Down => "\u{1F44E}",
            Self::Laugh => "\u{1F604}",
            Self::Hooray => "\u{1F389}",
            Self::Confused => "\u{1F615}",
            Self::Heart => "\u{2764}\u{FE0F}",
            Self::Rocket => "\u{1F680}",
            Self::Eyes => "\u{1F440}",
        }
    }
}

/// How many people reacted in the same way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReactionCount {
    /// The reaction.
    pub reaction: Reaction,
    /// People.
    pub count: u64,
    /// The connected account is one of them.
    pub mine: bool,
}

/// The reactions to a message.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reactions {
    /// GraphQL identifier of the message; empty when unknown.
    pub subject: String,
    /// Those with at least one person.
    pub counts: Vec<ReactionCount>,
}

impl Reactions {
    fn read(node: &Value) -> Self {
        let groups = node["reactionGroups"].as_array().into_iter().flatten();
        Self {
            subject: node["id"].as_str().unwrap_or_default().to_string(),
            counts: groups
                .filter_map(|g| {
                    let name = g["content"].as_str()?;
                    let reaction = Reaction::ALL.into_iter().find(|r| r.as_str() == name)?;
                    let count = g["reactors"]["totalCount"].as_u64()?;
                    let mine = g["viewerHasReacted"].as_bool().unwrap_or_default();
                    (count > 0).then_some(ReactionCount {
                        reaction,
                        count,
                        mine,
                    })
                })
                .collect(),
        }
    }

    /// Whether the connected account reacted this way.
    #[must_use]
    pub fn mine(&self, reaction: Reaction) -> bool {
        self.counts.iter().any(|c| c.reaction == reaction && c.mine)
    }

    /// Adds the reaction of the connected account, or takes it back.
    pub fn toggle(&mut self, reaction: Reaction) {
        match self.counts.iter().position(|c| c.reaction == reaction) {
            Some(i) if self.counts[i].mine => {
                self.counts[i].mine = false;
                self.counts[i].count -= 1;
                self.counts.retain(|c| c.count > 0);
            }
            Some(i) => {
                self.counts[i].mine = true;
                self.counts[i].count += 1;
            }
            None => self.counts.push(ReactionCount {
                reaction,
                count: 1,
                mine: true,
            }),
        }
    }
}

/// An issue or a pull request that mentions another.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CrossReference {
    /// When, Unix milliseconds.
    pub at: i64,
    /// Who mentioned it.
    pub actor: String,
    /// `owner/name` of its repository.
    pub repository: String,
    /// Its number.
    pub number: u64,
    /// Its title.
    pub title: String,
    /// Its page on GitHub.
    pub url: String,
    /// A pull request, otherwise an issue.
    pub pull: bool,
    /// Merging it closes the issue.
    pub closes: bool,
}

impl CrossReference {
    fn read(node: &Value) -> Option<Self> {
        let source = &node["source"];
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        Some(Self {
            at: time_millis(node["createdAt"].as_str().unwrap_or_default()),
            actor: node["actor"]["login"].as_str().unwrap_or("ghost").to_string(),
            repository: text(&source["repository"]["nameWithOwner"]),
            // A source the account may not read is empty.
            number: source["number"].as_u64()?,
            title: text(&source["title"]),
            url: text(&source["url"]),
            pull: source["__typename"] == "PullRequest",
            closes: node["willCloseTarget"].as_bool().unwrap_or_default(),
        })
    }
}

/// What a conversation has besides its messages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Echoes {
    /// The reactions to the description.
    pub description: Reactions,
    /// Those to the comments, by REST identifier.
    pub comments: HashMap<u64, Reactions>,
    /// Those to the reviews, by REST identifier.
    pub reviews: HashMap<u64, Reactions>,
    /// What mentions it, oldest first.
    pub references: Vec<CrossReference>,
}

impl Echoes {
    /// The reactions of the message `subject` (GraphQL identifier).
    pub fn of_mut(&mut self, subject: &str) -> Option<&mut Reactions> {
        std::iter::once(&mut self.description)
            .chain(self.comments.values_mut())
            .chain(self.reviews.values_mut())
            .find(|r| !subject.is_empty() && r.subject == subject)
    }
}

fn by_id(nodes: &Value) -> impl Iterator<Item = (u64, Reactions)> + '_ {
    nodes
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| Some((n["databaseId"].as_u64()?, Reactions::read(n))))
}

impl Client {
    /// The reactions and the references of an issue or a pull request.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION`, `GITHUB_*`.
    pub fn echoes(&self, owner: &str, name: &str, number: u64) -> Result<Echoes, AppError> {
        repo_path(owner, name)?;
        if number == 0 {
            return Err(bad("number"));
        }
        let mut echoes = Echoes::default();
        let mut after = Value::Null;
        for page in 0..MAX_PAGES {
            let data = self.graphql(
                "query($owner: String!, $name: String!, $number: Int!, $after: String, $first: Boolean!) { \
                 repository(owner: $owner, name: $name) { target: issueOrPullRequest(number: $number) { \
                 ... on Issue { id ...R @include(if: $first) ...T comments(first: 100, after: $after) { ...C } } \
                 ... on PullRequest { id ...R @include(if: $first) ...P comments(first: 100, after: $after) { ...C } \
                 reviews(first: 100) @include(if: $first) { nodes { id databaseId ...R } } } } } } \
                 fragment R on Reactable { reactionGroups { content viewerHasReacted reactors(first: 1) { totalCount } } } \
                 fragment C on IssueCommentConnection { pageInfo { hasNextPage endCursor } nodes { id databaseId ...R } } \
                 fragment X on CrossReferencedEvent { createdAt willCloseTarget actor { login } source { __typename \
                 ... on Issue { number title url repository { nameWithOwner } } \
                 ... on PullRequest { number title url repository { nameWithOwner } } } } \
                 fragment T on Issue { timelineItems(last: 50, itemTypes: [CROSS_REFERENCED_EVENT]) \
                 @include(if: $first) { nodes { ...X } } } \
                 fragment P on PullRequest { timelineItems(last: 50, itemTypes: [CROSS_REFERENCED_EVENT]) \
                 @include(if: $first) { nodes { ...X } } }",
                &json!({ "owner": owner, "name": name, "number": number, "after": after, "first": page == 0 }),
            )?;
            let target = &data["repository"]["target"];
            if page == 0 {
                echoes.description = Reactions::read(target);
                echoes.reviews = by_id(&target["reviews"]["nodes"]).collect();
                let events = target["timelineItems"]["nodes"].as_array();
                echoes.references = events
                    .into_iter()
                    .flatten()
                    .filter_map(CrossReference::read)
                    .collect();
            }
            let comments = &target["comments"];
            echoes.comments.extend(by_id(&comments["nodes"]));
            if comments["pageInfo"]["hasNextPage"] != true {
                break;
            }
            after = comments["pageInfo"]["endCursor"].clone();
        }
        Ok(echoes)
    }

    /// Adds (`on`) or takes back a reaction to the message `subject`
    /// (GraphQL identifier).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION`, `GITHUB_*`.
    pub fn react(&self, subject: &str, reaction: Reaction, on: bool) -> Result<(), AppError> {
        if subject.is_empty() {
            return Err(bad("subject"));
        }
        let query = if on {
            "mutation($id: ID!, $content: ReactionContent!) { \
             addReaction(input: { subjectId: $id, content: $content }) { clientMutationId } }"
        } else {
            "mutation($id: ID!, $content: ReactionContent!) { \
             removeReaction(input: { subjectId: $id, content: $content }) { clientMutationId } }"
        };
        self.graphql(query, &json!({ "id": subject, "content": reaction.as_str() }))
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reaction_is_given_and_taken_back() {
        let mut r = Reactions::read(&json!({"id": "C_1", "reactionGroups": [
            {"content": "THUMBS_UP", "viewerHasReacted": false, "reactors": {"totalCount": 2}},
            {"content": "HEART", "viewerHasReacted": false, "reactors": {"totalCount": 0}},
            {"content": "UNKNOWN", "viewerHasReacted": false, "reactors": {"totalCount": 3}},
        ]}));
        assert_eq!(r.subject, "C_1");
        assert_eq!(r.counts.len(), 1);
        r.toggle(Reaction::Up);
        r.toggle(Reaction::Rocket);
        assert!(r.mine(Reaction::Up) && r.mine(Reaction::Rocket));
        assert_eq!(r.counts[0].count, 3);
        r.toggle(Reaction::Rocket);
        assert_eq!(r.counts.len(), 1);
    }
}
