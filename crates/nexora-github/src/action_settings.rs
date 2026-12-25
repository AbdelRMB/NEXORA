//! What the workflows of a repository are given: secrets, variables and
//! environments. A secret is sealed with the public key GitHub gives before
//! it leaves the computer; it is never read back, and never kept.

use std::time::Duration;

use dryoc::classic::crypto_box::{PublicKey, crypto_box_seal};
use dryoc::constants::CRYPTO_BOX_SEALBYTES;
use nexora_core::{AppError, ErrorCode};
use nexora_secrets::Secret;
use serde_json::{Value, json};

use crate::client::{Client, Priority};
use crate::pulls::bad;
use crate::repos::{repo_path, valid_name};
use crate::time_millis;
use crate::wire::{base64, path_segment, to_base64};

/// Largest value GitHub keeps.
const MAX_VALUE: usize = 48 << 10;
/// Longest name of a secret, a variable or an environment.
const MAX_NAME: usize = 255;
/// GitHub waits 30 days at most before a deployment.
pub const MAX_WAIT: u32 = 43_200;
/// People who may approve a deployment.
const MAX_REVIEWERS: usize = 6;

/// Where a secret or a variable is kept.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Place {
    /// The repository.
    #[default]
    Repository,
    /// One of its environments.
    Environment(String),
    /// The organization that owns it.
    Organization,
}

/// The name of a secret.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SecretName {
    /// Its name.
    pub name: String,
    /// Changed at, Unix milliseconds.
    pub at: i64,
}

/// A variable.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Variable {
    /// Its name.
    pub name: String,
    /// Its value: not a secret.
    pub value: String,
}

/// Which branches may be deployed in an environment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeployFrom {
    /// Any of them.
    #[default]
    Any,
    /// The protected ones.
    Protected,
    /// Those chosen on GitHub.
    Chosen,
}

/// Who approves a deployment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approver {
    /// Login, or short name of a team.
    pub name: String,
    /// A team, not a person.
    pub team: bool,
    /// Its number, asked by GitHub.
    pub id: i64,
}

/// An environment and what protects it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Environment {
    /// Its name.
    pub name: String,
    /// Minutes waited before a deployment.
    pub wait: u32,
    /// Who approves a deployment.
    pub approvers: Vec<Approver>,
    /// Who starts a deployment cannot approve it.
    pub no_self_review: bool,
    /// The branches.
    pub from: DeployFrom,
}

/// Letters, digits and underscores, not a digit first, nor a name kept by
/// GitHub.
#[must_use]
pub fn valid_setting_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !name.to_ascii_uppercase().starts_with("GITHUB_")
}

fn valid_environment(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= MAX_NAME && !name.contains(char::is_control)
}

/// Seals `value` for the owner of the public key `key` (base64), who alone
/// can open it.
fn sealed(key: &str, value: &[u8]) -> Result<String, AppError> {
    let wrong = || AppError::new(ErrorCode::GitHubUnavailable);
    let key: PublicKey = base64(key).and_then(|k| k.try_into().ok()).ok_or_else(wrong)?;
    let mut out = vec![0; value.len() + CRYPTO_BOX_SEALBYTES];
    crypto_box_seal(&mut out, value, &key).map_err(|_| wrong())?;
    Ok(to_base64(&out))
}

impl Place {
    /// `…/secrets` or `…/variables` there.
    fn path(&self, owner: &str, name: &str, what: &str) -> Result<String, AppError> {
        let repo = repo_path(owner, name)?;
        Ok(match self {
            Self::Repository => format!("{repo}/actions/{what}"),
            Self::Environment(env) if valid_environment(env) => {
                format!("{repo}/environments/{}/{what}", path_segment(env))
            }
            Self::Environment(_) => return Err(bad("environment")),
            Self::Organization => format!("/orgs/{owner}/actions/{what}"),
        })
    }
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn environment(v: &Value) -> Environment {
    let mut out = Environment {
        name: text(&v["name"]),
        ..Environment::default()
    };
    for rule in v["protection_rules"].as_array().into_iter().flatten() {
        match rule["type"].as_str() {
            Some("wait_timer") => {
                out.wait = rule["wait_timer"]
                    .as_u64()
                    .and_then(|w| u32::try_from(w).ok())
                    .unwrap_or_default();
            }
            Some("required_reviewers") => {
                out.no_self_review = rule["prevent_self_review"] == true;
                let list = rule["reviewers"].as_array().into_iter().flatten();
                out.approvers.extend(list.map(|r| {
                    let team = r["type"] == "Team";
                    Approver {
                        name: text(&r["reviewer"][if team { "slug" } else { "login" }]),
                        team,
                        id: r["reviewer"]["id"].as_i64().unwrap_or_default(),
                    }
                }));
            }
            _ => {}
        }
    }
    let policy = &v["deployment_branch_policy"];
    out.from = if policy["protected_branches"] == true {
        DeployFrom::Protected
    } else if policy["custom_branch_policies"] == true {
        DeployFrom::Chosen
    } else {
        DeployFrom::Any
    };
    out
}

impl Client {
    fn fresh(&self, path: &str) -> Result<Value, AppError> {
        self.get(Priority::User, path, Duration::ZERO, true)
            .map(|(v, _)| v)
    }

    /// The names of the secrets kept somewhere (100 at most). Of an
    /// organization: those the repository may use.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn action_secrets(
        &self,
        owner: &str,
        name: &str,
        place: &Place,
    ) -> Result<Vec<SecretName>, AppError> {
        let path = match place {
            Place::Organization => format!("{}/actions/organization-secrets", repo_path(owner, name)?),
            _ => place.path(owner, name, "secrets")?,
        };
        let page = self.fresh(&format!("{path}?per_page=100"))?;
        let list = page["secrets"].as_array().into_iter().flatten();
        Ok(list
            .map(|s| SecretName {
                name: text(&s["name"]),
                at: s["updated_at"].as_str().map_or_default(time_millis),
            })
            .collect())
    }

    /// The variables kept somewhere (30 at most, as GitHub gives them).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn action_variables(
        &self,
        owner: &str,
        name: &str,
        place: &Place,
    ) -> Result<Vec<Variable>, AppError> {
        let path = match place {
            Place::Organization => format!("{}/actions/organization-variables", repo_path(owner, name)?),
            _ => place.path(owner, name, "variables")?,
        };
        let page = self.fresh(&format!("{path}?per_page=30"))?;
        let list = page["variables"].as_array().into_iter().flatten();
        Ok(list
            .map(|v| Variable {
                name: text(&v["name"]),
                value: text(&v["value"]),
            })
            .collect())
    }

    /// Who may use a secret or a variable of an organization: as it was, or
    /// this repository alone when it is new.
    fn shared_with(&self, path: &str, owner: &str, name: &str) -> Result<Value, AppError> {
        match self.fresh(path) {
            Ok(v) => {
                let visibility = text(&v["visibility"]);
                if visibility != "selected" {
                    return Ok(json!({ "visibility": visibility }));
                }
                let list = self.fresh(&format!("{path}/repositories?per_page=100"))?;
                let ids = list["repositories"].as_array().into_iter().flatten();
                let ids: Vec<i64> = ids.filter_map(|r| r["id"].as_i64()).collect();
                Ok(json!({ "visibility": "selected", "selected_repository_ids": ids }))
            }
            Err(e) if e.code() == ErrorCode::GitHubNotFound => {
                let repo = self.fresh(&repo_path(owner, name)?)?;
                Ok(json!({ "visibility": "selected", "selected_repository_ids": [repo["id"]] }))
            }
            Err(e) => Err(e),
        }
    }

    /// Creates a secret, or replaces it. Its value is sealed here, and
    /// nothing but GitHub can open it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn set_action_secret(
        &self,
        owner: &str,
        name: &str,
        place: &Place,
        secret: &str,
        value: &Secret,
    ) -> Result<(), AppError> {
        if !valid_setting_name(secret) {
            return Err(bad("name"));
        }
        if value.is_empty() || value.reveal().len() > MAX_VALUE {
            return Err(bad("value"));
        }
        let path = place.path(owner, name, "secrets")?;
        let key = self.fresh(&format!("{path}/public-key"))?;
        let sealed = sealed(key["key"].as_str().unwrap_or_default(), value.reveal().as_bytes())?;
        let mut body = json!({});
        if *place == Place::Organization {
            body = self.shared_with(&format!("{path}/{secret}"), owner, name)?;
        }
        body["encrypted_value"] = json!(sealed);
        body["key_id"] = key["key_id"].clone();
        self.write::<Value>("PUT", &format!("{path}/{secret}"), Some(&body))
            .map(drop)
    }

    /// Creates a variable, or changes the one named `was`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn set_action_variable(
        &self,
        owner: &str,
        name: &str,
        place: &Place,
        was: Option<&str>,
        variable: &Variable,
    ) -> Result<(), AppError> {
        if !valid_setting_name(&variable.name) || was.is_some_and(|w| !valid_setting_name(w)) {
            return Err(bad("name"));
        }
        if variable.value.is_empty() || variable.value.len() > MAX_VALUE {
            return Err(bad("value"));
        }
        let path = place.path(owner, name, "variables")?;
        let mut body = json!({});
        if *place == Place::Organization && was.is_none() {
            body = self.shared_with(&format!("{path}/{}", variable.name), owner, name)?;
        }
        body["name"] = json!(variable.name);
        body["value"] = json!(variable.value);
        match was {
            Some(was) => self.write::<Value>("PATCH", &format!("{path}/{was}"), Some(&body)),
            None => self.write::<Value>("POST", &path, Some(&body)),
        }
        .map(drop)
    }

    /// Deletes a secret or a variable.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn delete_action_setting(
        &self,
        owner: &str,
        name: &str,
        place: &Place,
        setting: &str,
        secret: bool,
    ) -> Result<(), AppError> {
        if !valid_setting_name(setting) {
            return Err(bad("name"));
        }
        let path = place.path(owner, name, if secret { "secrets" } else { "variables" })?;
        self.write::<Value>("DELETE", &format!("{path}/{setting}"), None)
            .map(drop)
    }

    /// The environments of a repository (100 at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn environments(&self, owner: &str, name: &str) -> Result<Vec<Environment>, AppError> {
        let path = format!("{}/environments?per_page=100", repo_path(owner, name)?);
        let page = self.fresh(&path)?;
        let list = page["environments"].as_array().into_iter().flatten();
        Ok(list.map(environment).collect())
    }

    /// Creates an environment, or changes what protects it. The people of
    /// `logins` approve its deployments, with the teams it already had.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_NOT_FOUND` (no such
    /// account), `GITHUB_*`.
    pub fn save_environment(
        &self,
        owner: &str,
        name: &str,
        env: &Environment,
        logins: &[String],
    ) -> Result<(), AppError> {
        if !valid_environment(&env.name) {
            return Err(bad("name"));
        }
        if env.wait > MAX_WAIT {
            return Err(bad("wait"));
        }
        let mut reviewers: Vec<Value> = env
            .approvers
            .iter()
            .filter(|a| a.team)
            .map(|a| json!({ "type": "Team", "id": a.id }))
            .collect();
        for login in logins {
            let known = env.approvers.iter().find(|a| !a.team && a.name == *login);
            let id = if let Some(a) = known {
                json!(a.id)
            } else {
                valid_name(login)?;
                self.fresh(&format!("/users/{login}"))?["id"].clone()
            };
            reviewers.push(json!({ "type": "User", "id": id }));
        }
        if reviewers.len() > MAX_REVIEWERS {
            return Err(bad("reviewers"));
        }
        let policy = match env.from {
            DeployFrom::Any => Value::Null,
            from => json!({
                "protected_branches": from == DeployFrom::Protected,
                "custom_branch_policies": from == DeployFrom::Chosen,
            }),
        };
        let body = json!({
            "wait_timer": env.wait,
            "prevent_self_review": env.no_self_review,
            "reviewers": reviewers,
            "deployment_branch_policy": policy,
        });
        let path = format!(
            "{}/environments/{}",
            repo_path(owner, name)?,
            path_segment(&env.name)
        );
        self.write::<Value>("PUT", &path, Some(&body)).map(drop)
    }

    /// Deletes an environment, with its secrets and its variables.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn delete_environment(&self, owner: &str, name: &str, env: &str) -> Result<(), AppError> {
        if !valid_environment(env) {
            return Err(bad("name"));
        }
        let path = format!("{}/environments/{}", repo_path(owner, name)?, path_segment(env));
        self.write::<Value>("DELETE", &path, None).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sealed_secret_opens_with_the_private_key_only() {
        use dryoc::classic::crypto_box::{SecretKey, crypto_box_seal_open};
        let private: SecretKey = std::array::from_fn(|i| u8::try_from(i + 1).unwrap());
        let public = "B6N8vBQgk8i3VdwbEOhstCY3StFqqFPtC9/AsrhtHHw=";
        let key: PublicKey = base64(public).unwrap().try_into().unwrap();
        let open = |sealed: &str| {
            let sealed = base64(sealed).unwrap();
            let mut out = vec![0; sealed.len() - CRYPTO_BOX_SEALBYTES];
            crypto_box_seal_open(&mut out, &sealed, &key, &private).map(|()| out)
        };
        // Sealed by libsodium, which GitHub uses.
        let theirs = "BLFmg4JxbnZ1yBshrrHATYEfQudNjrVynvTlmeTksD/wuF09oZFC/JoZmb+ZmWrLd071oNM=";
        assert_eq!(open(theirs).unwrap(), b"value");
        let ours = sealed(public, b"value").unwrap();
        assert_eq!(open(&ours).unwrap(), b"value");
        // Never twice the same.
        assert_ne!(ours, sealed(public, b"value").unwrap());
        assert!(sealed("AAAA", b"value").is_err());
        assert!(sealed("not base64", b"value").is_err());
    }

    #[test]
    fn names_are_those_github_accepts() {
        for good in ["TOKEN", "_a1", "Deploy_Key"] {
            assert!(valid_setting_name(good), "{good}");
        }
        for wrong in ["", "1A", "A-B", "github_token", "É"] {
            assert!(!valid_setting_name(wrong), "{wrong}");
        }
    }

    #[test]
    fn an_environment_is_read() {
        let env = environment(&json!({"name": "production",
            "deployment_branch_policy": {"protected_branches": true, "custom_branch_policies": false},
            "protection_rules": [{"type": "wait_timer", "wait_timer": 30},
                {"type": "required_reviewers", "prevent_self_review": true, "reviewers": [
                    {"type": "User", "reviewer": {"login": "ada", "id": 1}},
                    {"type": "Team", "reviewer": {"slug": "ops", "id": 2}}]},
                {"type": "branch_policy"}]}));
        assert_eq!(
            (env.wait, env.no_self_review, env.from),
            (30, true, DeployFrom::Protected)
        );
        assert_eq!(env.approvers.len(), 2);
        assert!(env.approvers[1].team);
    }
}
