//! The rules that protect the branches of a repository: its rulesets, and
//! the older protection of a branch, read and removed only.
//!
//! What NEXORA does not know in a ruleset (other rules, bypasses, excluded
//! branches) is kept as it is when the ruleset is changed.

use nexora_core::AppError;
use serde_json::{Map, Value, json};

use crate::client::{Client, Priority};
use crate::pulls::{bad, valid_branch};
use crate::repos::repo_path;
use crate::wire::path_segment;

/// Longest name of a ruleset.
const MAX_NAME: usize = 100;
/// Branches and checks a ruleset may name.
const MAX_NAMED: usize = 50;
/// Approvals GitHub can require at most.
pub const MAX_APPROVALS: u8 = 10;
/// How GitHub names the default branch in a ruleset.
const DEFAULT_BRANCH: &str = "~DEFAULT_BRANCH";
const ALL_BRANCHES: &str = "~ALL";
const HEADS: &str = "refs/heads/";

/// A protection a ruleset gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rule {
    /// The branch cannot be deleted.
    Deletion,
    /// No forced push.
    ForcePush,
    /// No merge commit.
    Linear,
    /// Signed commits only.
    Signatures,
    /// Changes come through a pull request.
    PullRequest,
    /// An approval does not outlive a new commit.
    StaleReviews,
    /// The owners of the code approve.
    CodeOwners,
    /// The conversations are resolved.
    Threads,
    /// Checks succeed.
    Checks,
    /// The branch is up to date with its base.
    UpToDate,
}

impl Rule {
    /// Every rule.
    pub const ALL: [Self; 10] = [
        Self::Deletion,
        Self::ForcePush,
        Self::Linear,
        Self::Signatures,
        Self::PullRequest,
        Self::StaleReviews,
        Self::CodeOwners,
        Self::Threads,
        Self::Checks,
        Self::UpToDate,
    ];

    /// The rule of GitHub it belongs to, and its parameter there.
    const fn wire(self) -> (&'static str, Option<&'static str>) {
        match self {
            Self::Deletion => ("deletion", None),
            Self::ForcePush => ("non_fast_forward", None),
            Self::Linear => ("required_linear_history", None),
            Self::Signatures => ("required_signatures", None),
            Self::PullRequest => ("pull_request", None),
            Self::StaleReviews => ("pull_request", Some("dismiss_stale_reviews_on_push")),
            Self::CodeOwners => ("pull_request", Some("require_code_owner_review")),
            Self::Threads => ("pull_request", Some("required_review_thread_resolution")),
            Self::Checks => ("required_status_checks", None),
            Self::UpToDate => (
                "required_status_checks",
                Some("strict_required_status_checks_policy"),
            ),
        }
    }

    /// The rule it refines, without which it means nothing.
    #[must_use]
    pub const fn parent(self) -> Option<Self> {
        match self {
            Self::StaleReviews | Self::CodeOwners | Self::Threads => Some(Self::PullRequest),
            Self::UpToDate => Some(Self::Checks),
            _ => None,
        }
    }
}

/// Which branches a ruleset protects.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Branches {
    /// The default one.
    #[default]
    Default,
    /// All of them.
    All,
    /// Those with these names, `*` standing for any text.
    Named(Vec<String>),
}

/// What can be chosen in a ruleset.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RulesetDraft {
    /// Name.
    pub name: String,
    /// Applied; when not, it is kept without effect.
    pub active: bool,
    /// The branches.
    pub branches: Branches,
    /// The protections.
    pub rules: Vec<Rule>,
    /// Approvals a pull request needs.
    pub approvals: u8,
    /// Checks that have to succeed.
    pub checks: Vec<String>,
}

/// A ruleset.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ruleset {
    /// Its number.
    pub id: i64,
    /// What it protects.
    pub draft: RulesetDraft,
    /// Set by the organization: it is changed there.
    pub inherited: bool,
    /// It protects branches, not tags or pushes.
    pub of_branches: bool,
    /// Rules it has that NEXORA does not show.
    pub others: usize,
    /// As GitHub gave it.
    raw: Value,
}

/// A branch with the older protection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProtectedBranch {
    /// Its name.
    pub name: String,
    /// The protections it has.
    pub rules: Vec<Rule>,
    /// Approvals a pull request needs.
    pub approvals: u8,
}

fn strings(v: &Value) -> impl Iterator<Item = &str> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str)
}

fn approvals_of(v: &Value) -> u8 {
    v["required_approving_review_count"]
        .as_u64()
        .and_then(|n| u8::try_from(n).ok())
        .unwrap_or_default()
}

impl RulesetDraft {
    /// Whether a protection is chosen.
    #[must_use]
    pub fn has(&self, rule: Rule) -> bool {
        self.rules.contains(&rule)
    }

    /// Chooses a protection or not.
    pub fn set(&mut self, rule: Rule, on: bool) {
        self.rules.retain(|r| *r != rule);
        if on {
            self.rules.push(rule);
        }
    }

    fn of(raw: &Value) -> Self {
        let named: Vec<String> = strings(&raw["conditions"]["ref_name"]["include"])
            .map(|r| r.strip_prefix(HEADS).unwrap_or(r).to_string())
            .collect();
        let branches = match named.as_slice() {
            [one] if one == DEFAULT_BRANCH => Branches::Default,
            [one] if one == ALL_BRANCHES => Branches::All,
            _ => Branches::Named(named),
        };
        let rule = |kind: &str| {
            let rules = raw["rules"].as_array().into_iter().flatten();
            rules.into_iter().find(|r| r["type"] == kind)
        };
        let rules = Rule::ALL
            .into_iter()
            .filter(|r| {
                let (kind, parameter) = r.wire();
                rule(kind).is_some_and(|v| parameter.is_none_or(|p| v["parameters"][p] == true))
            })
            .collect();
        let checks = rule("required_status_checks")
            .and_then(|v| v["parameters"]["required_status_checks"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|c| c["context"].as_str().map(String::from))
            .collect();
        Self {
            name: raw["name"].as_str().unwrap_or_default().to_string(),
            active: raw["enforcement"] == "active",
            branches,
            rules,
            approvals: rule("pull_request").map_or_default(|v| approvals_of(&v["parameters"])),
            checks,
        }
    }

    /// Checks the fields before anything is sent.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`).
    pub fn validate(&self) -> Result<(), AppError> {
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME || name.contains(char::is_control) {
            return Err(bad("name"));
        }
        if let Branches::Named(names) = &self.branches
            && (names.is_empty()
                || names.len() > MAX_NAMED
                // `~DEFAULT_BRANCH` among others is one GitHub knows.
                || !names.iter().all(|n| n == DEFAULT_BRANCH || valid_branch(&n.replace('*', "x"))))
        {
            return Err(bad("branches"));
        }
        if self.approvals > MAX_APPROVALS {
            return Err(bad("approvals"));
        }
        let check = |c: &String| !c.trim().is_empty() && c.len() <= 200 && !c.contains(char::is_control);
        if self.has(Rule::Checks)
            && (self.checks.is_empty() || self.checks.len() > MAX_NAMED || !self.checks.iter().all(check))
        {
            return Err(bad("checks"));
        }
        Ok(())
    }

    fn include(&self) -> Vec<String> {
        match &self.branches {
            Branches::Default => vec![DEFAULT_BRANCH.into()],
            Branches::All => vec![ALL_BRANCHES.into()],
            Branches::Named(names) => names
                .iter()
                .map(|n| {
                    if n.starts_with('~') {
                        n.clone()
                    } else {
                        format!("{HEADS}{n}")
                    }
                })
                .collect(),
        }
    }

    /// The rule `kind`, over what `was` had there.
    fn rule(&self, kind: &str, was: Option<&Value>) -> Value {
        let mut parameters = was
            .and_then(|w| w["parameters"].as_object().cloned())
            .unwrap_or_default();
        for rule in Rule::ALL {
            if let (k, Some(parameter)) = rule.wire()
                && k == kind
            {
                parameters.insert(parameter.into(), json!(self.has(rule)));
            }
        }
        match kind {
            "pull_request" => {
                parameters.insert("required_approving_review_count".into(), json!(self.approvals));
                // Asked by GitHub, whether chosen or not.
                parameters
                    .entry("require_last_push_approval")
                    .or_insert(json!(false));
            }
            "required_status_checks" => {
                // A check may name the application it comes from.
                let known = parameters
                    .get("required_status_checks")
                    .cloned()
                    .unwrap_or_default();
                let known = known.as_array().cloned().unwrap_or_default();
                let checks: Vec<Value> = self
                    .checks
                    .iter()
                    .map(|c| {
                        let same = known.iter().find(|k| k["context"] == c.as_str());
                        same.cloned().unwrap_or_else(|| json!({ "context": c }))
                    })
                    .collect();
                parameters.insert("required_status_checks".into(), Value::Array(checks));
            }
            _ => {}
        }
        let mut rule = Map::new();
        rule.insert("type".into(), json!(kind));
        if !parameters.is_empty() {
            rule.insert("parameters".into(), Value::Object(parameters));
        }
        Value::Object(rule)
    }

    /// The ruleset to send, over the one GitHub gave (`Null`: a new one).
    fn body(&self, raw: &Value) -> Value {
        let known = |kind: &str| Rule::ALL.iter().any(|r| r.wire().0 == kind);
        let had = raw["rules"].as_array().cloned().unwrap_or_default();
        let mut rules: Vec<Value> = had
            .iter()
            .filter(|r| !r["type"].as_str().is_some_and(known))
            .cloned()
            .collect();
        for rule in Rule::ALL
            .into_iter()
            .filter(|r| r.parent().is_none() && self.has(*r))
        {
            let kind = rule.wire().0;
            rules.push(self.rule(kind, had.iter().find(|r| r["type"] == kind)));
        }
        let mut conditions = raw["conditions"].as_object().cloned().unwrap_or_default();
        let excluded = raw["conditions"]["ref_name"]["exclude"].clone();
        conditions.insert(
            "ref_name".into(),
            json!({
                "include": self.include(),
                "exclude": if excluded.is_array() { excluded } else { json!([]) },
            }),
        );
        let mut body = json!({
            "name": self.name.trim(),
            "target": "branch",
            "enforcement": if self.active { "active" } else { "disabled" },
            "conditions": conditions,
            "rules": rules,
        });
        if raw["bypass_actors"].is_array() {
            body["bypass_actors"] = raw["bypass_actors"].clone();
        }
        body
    }
}

impl Ruleset {
    fn of(raw: Value) -> Self {
        let known = |kind: &str| Rule::ALL.iter().any(|r| r.wire().0 == kind);
        let rules = raw["rules"].as_array().into_iter().flatten();
        Self {
            id: raw["id"].as_i64().unwrap_or_default(),
            draft: RulesetDraft::of(&raw),
            inherited: raw["source_type"].as_str().is_some_and(|s| s != "Repository"),
            of_branches: raw["target"].as_str().is_none_or(|t| t == "branch"),
            others: rules.filter(|r| !r["type"].as_str().is_some_and(known)).count(),
            raw,
        }
    }
}

impl ProtectedBranch {
    fn of(name: &str, v: &Value) -> Self {
        let on = |field: &str| v[field]["enabled"] == true;
        let reviews = &v["required_pull_request_reviews"];
        let checks = &v["required_status_checks"];
        let rules = [
            (Rule::Deletion, !on("allow_deletions")),
            (Rule::ForcePush, !on("allow_force_pushes")),
            (Rule::Linear, on("required_linear_history")),
            (Rule::Signatures, on("required_signatures")),
            (Rule::PullRequest, reviews.is_object()),
            (Rule::StaleReviews, reviews["dismiss_stale_reviews"] == true),
            (Rule::CodeOwners, reviews["require_code_owner_reviews"] == true),
            (Rule::Threads, on("required_conversation_resolution")),
            (Rule::Checks, checks.is_object()),
            (Rule::UpToDate, checks["strict"] == true),
        ];
        Self {
            name: name.into(),
            rules: rules.into_iter().filter(|(_, on)| *on).map(|(r, _)| r).collect(),
            approvals: approvals_of(reviews),
        }
    }
}

impl Client {
    fn now_json(&self, path: &str) -> Result<Value, AppError> {
        self.get(Priority::User, path, std::time::Duration::ZERO, true)
            .map(|(v, _)| v)
    }

    /// The rulesets of a repository, those of its organization included.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*` (`GITHUB_FORBIDDEN` for a private
    /// repository whose plan has none).
    pub fn rulesets(&self, owner: &str, name: &str) -> Result<Vec<Ruleset>, AppError> {
        let path = format!("{}/rulesets", repo_path(owner, name)?);
        let list = self.now_json(&format!("{path}?per_page=50"))?;
        list.as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r["id"].as_i64())
            // The list does not say what the rules are.
            .map(|id| self.now_json(&format!("{path}/{id}")).map(Ruleset::of))
            .collect()
    }

    /// Creates a ruleset, or changes `ruleset`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_VALIDATION`,
    /// `GITHUB_*`.
    pub fn save_ruleset(
        &self,
        owner: &str,
        name: &str,
        ruleset: Option<&Ruleset>,
        draft: &RulesetDraft,
    ) -> Result<(), AppError> {
        draft.validate()?;
        let path = format!("{}/rulesets", repo_path(owner, name)?);
        match ruleset {
            Some(r) if r.inherited || !r.of_branches => Err(bad("ruleset")),
            Some(r) => self.write::<Value>("PUT", &format!("{path}/{}", r.id), Some(&draft.body(&r.raw))),
            None => self.write::<Value>("POST", &path, Some(&draft.body(&Value::Null))),
        }
        .map(drop)
    }

    /// Deletes a ruleset.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn delete_ruleset(&self, owner: &str, name: &str, id: i64) -> Result<(), AppError> {
        if id <= 0 {
            return Err(bad("ruleset"));
        }
        let path = format!("{}/rulesets/{id}", repo_path(owner, name)?);
        self.write::<Value>("DELETE", &path, None).map(drop)
    }

    /// The branches with the older protection (100 at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn protected_branches(&self, owner: &str, name: &str) -> Result<Vec<ProtectedBranch>, AppError> {
        let path = format!("{}/branches", repo_path(owner, name)?);
        let list = self.now_json(&format!("{path}?protected=true&per_page=100"))?;
        let mut out = Vec::new();
        for branch in list
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|b| b["name"].as_str())
        {
            match self.now_json(&format!("{path}/{}/protection", path_segment(branch))) {
                Ok(v) => out.push(ProtectedBranch::of(branch, &v)),
                // Protected by a ruleset only.
                Err(e) if e.code() == nexora_core::ErrorCode::GitHubNotFound => {}
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }

    /// Removes the older protection of a branch.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn unprotect_branch(&self, owner: &str, name: &str, branch: &str) -> Result<(), AppError> {
        if !valid_branch(branch) {
            return Err(bad("branch"));
        }
        let path = format!(
            "{}/branches/{}/protection",
            repo_path(owner, name)?,
            path_segment(branch)
        );
        self.write::<Value>("DELETE", &path, None).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn given() -> Value {
        json!({
            "id": 7, "name": "main", "target": "branch", "source_type": "Repository",
            "enforcement": "active",
            "bypass_actors": [{"actor_id": 1, "actor_type": "RepositoryRole", "bypass_mode": "always"}],
            "conditions": {"ref_name": {"include": ["~DEFAULT_BRANCH"], "exclude": ["refs/heads/wip"]}},
            "rules": [
                {"type": "deletion"},
                {"type": "commit_message_pattern", "parameters": {"pattern": "^feat"}},
                {"type": "pull_request", "parameters": {
                    "required_approving_review_count": 2, "require_code_owner_review": true,
                    "require_last_push_approval": true, "allowed_merge_methods": ["squash"]}},
                {"type": "required_status_checks", "parameters": {
                    "required_status_checks": [{"context": "build", "integration_id": 15}]}},
            ],
        })
    }

    #[test]
    fn a_ruleset_is_read() {
        let r = Ruleset::of(given());
        assert!(r.draft.active && r.of_branches && !r.inherited);
        assert_eq!(r.others, 1);
        assert_eq!(r.draft.branches, Branches::Default);
        assert_eq!(r.draft.approvals, 2);
        assert_eq!(r.draft.checks, ["build"]);
        assert_eq!(
            r.draft.rules,
            [Rule::Deletion, Rule::PullRequest, Rule::CodeOwners, Rule::Checks]
        );
    }

    #[test]
    fn what_is_not_known_is_kept() {
        let r = Ruleset::of(given());
        let mut draft = r.draft.clone();
        draft.set(Rule::Deletion, false);
        draft.set(Rule::ForcePush, true);
        draft.approvals = 1;
        draft.checks.push("lint".into());
        draft.branches = Branches::Named(vec!["release/*".into()]);
        let body = draft.body(&r.raw);
        assert_eq!(body["bypass_actors"], given()["bypass_actors"]);
        assert_eq!(
            body["conditions"]["ref_name"],
            json!({"include": ["refs/heads/release/*"], "exclude": ["refs/heads/wip"]})
        );
        assert_eq!(
            body["rules"],
            json!([
                {"type": "commit_message_pattern", "parameters": {"pattern": "^feat"}},
                {"type": "non_fast_forward"},
                {"type": "pull_request", "parameters": {
                    "allowed_merge_methods": ["squash"], "dismiss_stale_reviews_on_push": false,
                    "require_code_owner_review": true, "require_last_push_approval": true,
                    "required_approving_review_count": 1, "required_review_thread_resolution": false}},
                {"type": "required_status_checks", "parameters": {
                    "required_status_checks": [{"context": "build", "integration_id": 15}, {"context": "lint"}],
                    "strict_required_status_checks_policy": false}},
            ])
        );
    }

    #[test]
    fn a_draft_is_checked() {
        let good = RulesetDraft {
            name: "main".into(),
            ..RulesetDraft::default()
        };
        assert!(good.validate().is_ok());
        let refused = |change: fn(&mut RulesetDraft), field: &str| {
            let mut d = good.clone();
            change(&mut d);
            let e = d.validate().unwrap_err();
            assert_eq!(e.params().get("field").map(String::as_str), Some(field));
        };
        refused(|d| d.name = " ".into(), "name");
        refused(|d| d.branches = Branches::Named(Vec::new()), "branches");
        refused(|d| d.branches = Branches::Named(vec!["a..b".into()]), "branches");
        refused(|d| d.approvals = 11, "approvals");
        refused(|d| d.set(Rule::Checks, true), "checks");
    }

    #[test]
    fn the_older_protection_is_read() {
        let v = json!({"allow_force_pushes": {"enabled": true}, "required_status_checks": {"strict": true},
            "required_pull_request_reviews": {"required_approving_review_count": 1}});
        let b = ProtectedBranch::of("main", &v);
        assert_eq!(
            b.rules,
            [Rule::Deletion, Rule::PullRequest, Rule::Checks, Rule::UpToDate]
        );
        assert_eq!(b.approvals, 1);
    }
}
