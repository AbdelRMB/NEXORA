//! The settings of a repository on GitHub, its danger zone (archive,
//! transfer, delete), and the stars and notifications of the account.

use nexora_core::{AppError, ErrorCode};
use serde_json::{Map, Value, json};

use crate::client::Client;
use crate::pulls::{bad, valid_branch};
use crate::repos::{Repository, repo_path, valid_name};

/// Longest description GitHub accepts.
const MAX_DESCRIPTION: usize = 350;
/// Longest address of a site.
const MAX_SITE: usize = 255;
/// GitHub keeps 20 topics, of 50 characters.
const MAX_TOPICS: usize = 20;
const MAX_TOPIC: usize = 50;
/// Pages of 100 starred repositories read at most.
const MAX_STAR_PAGES: usize = 10;

/// Something of a repository that is on or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RepoOption {
    /// Issues.
    Issues,
    /// Wiki.
    Wiki,
    /// Discussions.
    Discussions,
    /// Projects.
    Projects,
    /// Other repositories can be made from it.
    Template,
    /// Merge commits.
    Merge,
    /// Squash merges.
    Squash,
    /// Rebase merges.
    Rebase,
    /// Pull requests may merge by themselves.
    AutoMerge,
    /// The branch of a merged pull request is deleted.
    DeleteBranch,
}

impl RepoOption {
    /// What the repository offers.
    pub const FEATURES: [Self; 5] = [
        Self::Issues,
        Self::Wiki,
        Self::Discussions,
        Self::Projects,
        Self::Template,
    ];
    /// How its pull requests merge.
    pub const MERGES: [Self; 5] = [
        Self::Merge,
        Self::Squash,
        Self::Rebase,
        Self::AutoMerge,
        Self::DeleteBranch,
    ];

    const fn field(self) -> &'static str {
        match self {
            Self::Issues => "has_issues",
            Self::Wiki => "has_wiki",
            Self::Discussions => "has_discussions",
            Self::Projects => "has_projects",
            Self::Template => "is_template",
            Self::Merge => "allow_merge_commit",
            Self::Squash => "allow_squash_merge",
            Self::Rebase => "allow_rebase_merge",
            Self::AutoMerge => "allow_auto_merge",
            Self::DeleteBranch => "delete_branch_on_merge",
        }
    }

    fn of(self, r: &Repository) -> bool {
        match self {
            Self::Issues => r.has_issues,
            Self::Wiki => r.has_wiki,
            Self::Discussions => r.has_discussions,
            Self::Projects => r.has_projects,
            Self::Template => r.is_template,
            Self::Merge => r.allow_merge_commit.unwrap_or_default(),
            Self::Squash => r.allow_squash_merge.unwrap_or_default(),
            Self::Rebase => r.allow_rebase_merge.unwrap_or_default(),
            Self::AutoMerge => r.allow_auto_merge.unwrap_or_default(),
            Self::DeleteBranch => r.delete_branch_on_merge.unwrap_or_default(),
        }
    }
}

/// The settings of a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoSettings {
    /// Name.
    pub name: String,
    /// Description.
    pub description: String,
    /// Address of its site, may be empty.
    pub site: String,
    /// Topics.
    pub topics: Vec<String>,
    /// `public`, `private` or `internal`.
    pub visibility: String,
    /// Default branch.
    pub default_branch: String,
    /// What is on.
    pub options: Vec<RepoOption>,
}

impl RepoSettings {
    /// Those of a repository just read.
    #[must_use]
    pub fn of(r: &Repository) -> Self {
        let all = RepoOption::FEATURES.into_iter().chain(RepoOption::MERGES);
        Self {
            name: r.name.clone(),
            description: r.description.clone().unwrap_or_default(),
            site: r.homepage.clone().unwrap_or_default(),
            topics: r.topics.clone(),
            visibility: r.visibility().to_string(),
            default_branch: r.default_branch.clone().unwrap_or_default(),
            options: all.filter(|o| o.of(r)).collect(),
        }
    }

    /// Whether an option is on.
    #[must_use]
    pub fn has(&self, option: RepoOption) -> bool {
        self.options.contains(&option)
    }

    /// Turns an option on or off.
    pub fn set(&mut self, option: RepoOption, on: bool) {
        self.options.retain(|o| *o != option);
        if on {
            self.options.push(option);
        }
    }

    /// Checks the fields before anything is sent.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`).
    pub fn validate(&self) -> Result<(), AppError> {
        valid_name(&self.name)?;
        if self.description.chars().count() > MAX_DESCRIPTION || self.description.contains(['\n', '\r']) {
            return Err(bad("description"));
        }
        if !valid_site(&self.site) {
            return Err(bad("site"));
        }
        if self.topics.len() > MAX_TOPICS || !self.topics.iter().all(|t| valid_topic(t)) {
            return Err(bad("topics"));
        }
        if !matches!(self.visibility.as_str(), "public" | "private" | "internal") {
            return Err(bad("visibility"));
        }
        // An empty repository has no branch.
        if !self.default_branch.is_empty() && !valid_branch(&self.default_branch) {
            return Err(bad("branch"));
        }
        // GitHub wants one way to merge at least.
        if ![RepoOption::Merge, RepoOption::Squash, RepoOption::Rebase]
            .into_iter()
            .any(|o| self.has(o))
        {
            return Err(bad("merge"));
        }
        Ok(())
    }

    /// The fields that differ from `was`, as the API names them.
    fn changes(&self, was: &Self) -> Map<String, Value> {
        let mut body = Map::new();
        for (field, now, before) in [
            ("name", &self.name, &was.name),
            ("description", &self.description, &was.description),
            ("homepage", &self.site, &was.site),
            ("visibility", &self.visibility, &was.visibility),
            ("default_branch", &self.default_branch, &was.default_branch),
        ] {
            if now != before {
                body.insert(field.into(), json!(now));
            }
        }
        for option in RepoOption::FEATURES.into_iter().chain(RepoOption::MERGES) {
            if self.has(option) != was.has(option) {
                body.insert(option.field().into(), json!(self.has(option)));
            }
        }
        body
    }
}

fn valid_site(site: &str) -> bool {
    site.is_empty()
        || (site.len() <= MAX_SITE
            && ["https://", "http://"]
                .iter()
                .any(|s| site.strip_prefix(s).is_some_and(|r| !r.is_empty()))
            && !site.contains(|c: char| c.is_whitespace() || c.is_control()))
}

/// Lower case letters, digits and hyphens, a letter or a digit first.
#[must_use]
pub fn valid_topic(topic: &str) -> bool {
    !topic.is_empty()
        && topic.len() <= MAX_TOPIC
        && !topic.starts_with('-')
        && topic
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// What the account is told of a repository.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Watch {
    /// When it takes part or is mentioned.
    #[default]
    Participating,
    /// Everything.
    All,
    /// Nothing.
    Ignored,
}

impl Watch {
    /// Every level.
    pub const ALL: [Self; 3] = [Self::Participating, Self::All, Self::Ignored];

    /// As GraphQL names it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Participating => "UNSUBSCRIBED",
            Self::All => "SUBSCRIBED",
            Self::Ignored => "IGNORED",
        }
    }
}

/// The star and the notifications of the account on a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attention {
    /// GraphQL identifier of the repository.
    pub id: String,
    /// The account starred it.
    pub starred: bool,
    /// What it is told; none when GitHub does not say.
    pub watch: Option<Watch>,
    /// The lists of stars it is in, by GraphQL identifier.
    pub lists: Vec<String>,
}

/// A list of starred repositories.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StarList {
    /// GraphQL identifier.
    pub id: String,
    /// Name.
    pub name: String,
}

/// A repository the account starred.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Starred {
    /// GraphQL identifier.
    pub id: String,
    /// `owner/name`.
    pub full_name: String,
    /// Description.
    pub description: String,
    /// Main language.
    pub language: String,
    /// Stars.
    pub stars: i64,
    /// Archived.
    pub archived: bool,
    /// HTTPS clone URL.
    pub url: String,
    /// The lists it is in, by GraphQL identifier.
    pub lists: Vec<String>,
}

/// The stars of the account, the last given first, and its lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stars {
    /// The repositories.
    pub repositories: Vec<Starred>,
    /// The lists.
    pub lists: Vec<StarList>,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

impl Client {
    /// Changes what differs between `was` and `now`; the repository as it
    /// is then.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_VALIDATION`,
    /// `GITHUB_*`.
    pub fn edit_repository(
        &self,
        owner: &str,
        name: &str,
        was: &RepoSettings,
        now: &RepoSettings,
    ) -> Result<(), AppError> {
        now.validate()?;
        let path = repo_path(owner, name)?;
        // The topics first: the path changes with the name.
        if now.topics != was.topics {
            self.write::<Value>(
                "PUT",
                &format!("{path}/topics"),
                Some(&json!({ "names": now.topics })),
            )?;
        }
        let body = now.changes(was);
        if !body.is_empty() {
            self.write::<Value>("PATCH", &path, Some(&Value::Object(body)))?;
        }
        Ok(())
    }

    /// Archives a repository (read only for everyone), or brings it back.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn archive_repository(&self, owner: &str, name: &str, archived: bool) -> Result<(), AppError> {
        self.write::<Value>(
            "PATCH",
            &repo_path(owner, name)?,
            Some(&json!({ "archived": archived })),
        )
        .map(drop)
    }

    /// Asks to give a repository to another account or organization, which
    /// may have to accept it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION`, `GITHUB_*`.
    pub fn transfer_repository(&self, owner: &str, name: &str, to: &str) -> Result<(), AppError> {
        valid_name(to)?;
        if to.eq_ignore_ascii_case(owner) {
            return Err(bad("owner"));
        }
        let path = format!("{}/transfer", repo_path(owner, name)?);
        self.write::<Value>("POST", &path, Some(&json!({ "new_owner": to })))
            .map(drop)
    }

    /// Deletes a repository, for good (scope `delete_repo`).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_FORBIDDEN` (without the scope),
    /// `GITHUB_*`.
    pub fn delete_repository(&self, owner: &str, name: &str) -> Result<(), AppError> {
        self.write::<Value>("DELETE", &repo_path(owner, name)?, None)
            .map(drop)
    }

    /// The star and the notifications of the account on a repository.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn attention(&self, owner: &str, name: &str) -> Result<Attention, AppError> {
        repo_path(owner, name)?;
        let data = self.graphql(
            "query($owner: String!, $name: String!) { repository(owner: $owner, name: $name) { \
             id viewerHasStarred viewerSubscription } }",
            &json!({ "owner": owner, "name": name }),
        )?;
        let r = &data["repository"];
        if r.is_null() {
            return Err(AppError::new(ErrorCode::GitHubNotFound));
        }
        let told = r["viewerSubscription"].as_str();
        Ok(Attention {
            id: text(&r["id"]),
            starred: r["viewerHasStarred"] == true,
            watch: told.and_then(|w| Watch::ALL.into_iter().find(|k| k.as_str() == w)),
            lists: Vec::new(),
        })
    }

    /// Stars the repository `id` (GraphQL identifier), or takes the star
    /// back.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn star(&self, id: &str, on: bool) -> Result<(), AppError> {
        if id.is_empty() {
            return Err(bad("repository"));
        }
        let query = if on {
            "mutation($id: ID!) { addStar(input: { starrableId: $id }) { clientMutationId } }"
        } else {
            "mutation($id: ID!) { removeStar(input: { starrableId: $id }) { clientMutationId } }"
        };
        self.graphql(query, &json!({ "id": id })).map(drop)
    }

    /// Chooses what the account is told of the repository `id`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn watch(&self, id: &str, watch: Watch) -> Result<(), AppError> {
        if id.is_empty() {
            return Err(bad("repository"));
        }
        self.graphql(
            "mutation($id: ID!, $state: SubscriptionState!) { \
             updateSubscription(input: { subscribableId: $id, state: $state }) { clientMutationId } }",
            &json!({ "id": id, "state": watch.as_str() }),
        )
        .map(drop)
    }

    /// The repositories the account starred (1 000 at most) and its lists.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn stars(&self) -> Result<Stars, AppError> {
        let mut stars = Stars::default();
        let mut after = Value::Null;
        for _ in 0..MAX_STAR_PAGES {
            let data = self.graphql(
                "query($after: String) { viewer { starredRepositories(first: 100, after: $after, \
                 orderBy: { field: STARRED_AT, direction: DESC }) { pageInfo { hasNextPage endCursor } \
                 nodes { id nameWithOwner description url stargazerCount isArchived \
                 primaryLanguage { name } } } } }",
                &json!({ "after": after }),
            )?;
            let page = &data["viewer"]["starredRepositories"];
            let nodes = page["nodes"].as_array().into_iter().flatten();
            stars.repositories.extend(nodes.map(|r| Starred {
                id: text(&r["id"]),
                full_name: text(&r["nameWithOwner"]),
                description: text(&r["description"]),
                language: text(&r["primaryLanguage"]["name"]),
                stars: r["stargazerCount"].as_i64().unwrap_or_default(),
                archived: r["isArchived"] == true,
                url: text(&r["url"]),
                lists: Vec::new(),
            }));
            if page["pageInfo"]["hasNextPage"] != true {
                break;
            }
            after = page["pageInfo"]["endCursor"].clone();
        }
        // The stars are worth showing without the lists.
        let lists = self.graphql(
            "query { viewer { lists(first: 32) { nodes { id name items(first: 100) { \
             nodes { ... on Repository { id } } } } } } }",
            &json!({}),
        );
        for list in lists.unwrap_or_default()["viewer"]["lists"]["nodes"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let id = text(&list["id"]);
            for item in list["items"]["nodes"].as_array().into_iter().flatten() {
                let of = |r: &&mut Starred| item["id"] == r.id.as_str();
                if let Some(r) = stars.repositories.iter_mut().find(of) {
                    r.lists.push(id.clone());
                }
            }
            stars.lists.push(StarList {
                id,
                name: text(&list["name"]),
            });
        }
        Ok(stars)
    }

    /// Puts the repository `id` in these lists of stars, and in no other.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn set_star_lists(&self, id: &str, lists: &[String]) -> Result<(), AppError> {
        if id.is_empty() {
            return Err(bad("repository"));
        }
        self.graphql(
            "mutation($id: ID!, $lists: [ID!]!) { \
             updateUserListsForItem(input: { itemId: $id, listIds: $lists }) { clientMutationId } }",
            &json!({ "id": id, "lists": lists }),
        )
        .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> RepoSettings {
        RepoSettings {
            name: "demo".into(),
            visibility: "private".into(),
            default_branch: "main".into(),
            options: vec![RepoOption::Merge, RepoOption::Issues],
            ..RepoSettings::default()
        }
    }

    #[test]
    fn only_what_changed_is_sent() {
        let was = settings();
        let mut now = was.clone();
        assert!(now.changes(&was).is_empty());
        now.description = "A demo".into();
        now.set(RepoOption::Issues, false);
        now.set(RepoOption::Squash, true);
        assert_eq!(
            Value::Object(now.changes(&was)),
            json!({"description": "A demo", "has_issues": false, "allow_squash_merge": true})
        );
    }

    #[test]
    fn settings_are_checked() {
        assert!(settings().validate().is_ok());
        let refused = |change: fn(&mut RepoSettings), field: &str| {
            let mut s = settings();
            change(&mut s);
            let e = s.validate().unwrap_err();
            assert_eq!(e.params().get("field").map(String::as_str), Some(field));
        };
        refused(|s| s.name = "a/b".into(), "name");
        refused(|s| s.site = "javascript:alert(1)".into(), "site");
        refused(|s| s.topics = vec!["Rust".into()], "topics");
        refused(|s| s.visibility = "secret".into(), "visibility");
        refused(|s| s.default_branch = "a..b".into(), "branch");
        refused(|s| s.set(RepoOption::Merge, false), "merge");
        assert!(valid_topic("rust-lang") && !valid_topic("-a") && !valid_topic("a b"));
    }
}
