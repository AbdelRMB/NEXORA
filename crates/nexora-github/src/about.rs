//! Which account a request is sent with, when several are connected.

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::bytes::Regex;
use serde_json::Value;

/// What a request is about.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum About {
    /// Nothing in particular: the main account.
    #[default]
    Main,
    /// This account (its identifier).
    Account(String),
    /// An owner, or a repository (`owner/name`): the account chosen for it.
    Owner(String),
}

/// Identifiers remembered at most; past that, they are forgotten.
const MAX_NODES: usize = 50_000;

impl About {
    /// What the path of a REST request is about.
    pub(crate) fn of_path(path: &str) -> Self {
        let path = path.split(['?', '#']).next().unwrap_or_default();
        let mut parts = path.trim_start_matches('/').split('/');
        match (parts.next(), parts.next(), parts.next()) {
            (Some("repos"), Some(owner), Some(name)) if !name.is_empty() => {
                Self::Owner(format!("{owner}/{name}"))
            }
            (Some("orgs"), Some(owner), _) if !owner.is_empty() => Self::Owner(owner.to_string()),
            _ => Self::Main,
        }
    }

    /// What the variables of a GraphQL request are about: a repository, an
    /// owner, or something `nodes` remembers the account of.
    pub(crate) fn of_variables(variables: &Value, nodes: &Nodes) -> Self {
        if let Some(account) = nodes.account_in(variables) {
            return Self::Account(account);
        }
        match (variables["owner"].as_str(), variables["name"].as_str()) {
            (Some(owner), Some(name)) => Self::Owner(format!("{owner}/{name}")),
            _ => variables["login"]
                .as_str()
                .map_or(Self::Main, |login| Self::Owner(login.to_string())),
        }
    }
}

/// The accounts that read each thing GitHub gave a GraphQL identifier: a
/// later request may name nothing else. Only the accounts other than the
/// main one are remembered.
#[derive(Debug, Default)]
pub(crate) struct Nodes(HashMap<String, String>);

fn identifiers() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    #[allow(clippy::expect_used, reason = "constant pattern")]
    RE.get_or_init(|| {
        Regex::new(r#""(?:node_)?id"\s*:\s*"([A-Za-z0-9_=+/-]{4,120})""#).expect("valid pattern")
    })
}

impl Nodes {
    /// Remembers that `account` read what `body` describes; the main
    /// account (`main`) forgets it instead.
    pub(crate) fn read(&mut self, account: &str, main: bool, body: &[u8]) {
        if main && self.0.is_empty() {
            return;
        }
        if self.0.len() > MAX_NODES {
            self.0.clear();
        }
        for found in identifiers().captures_iter(body) {
            let Some(id) = found.get(1).and_then(|m| std::str::from_utf8(m.as_bytes()).ok()) else {
                continue;
            };
            if main {
                self.0.remove(id);
            } else {
                self.0.insert(id.to_string(), account.to_string());
            }
        }
    }

    /// Forgets everything: an account left, or the choices changed.
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    fn account_in(&self, v: &Value) -> Option<String> {
        if self.0.is_empty() {
            return None;
        }
        match v {
            Value::String(s) => self.0.get(s).cloned(),
            Value::Array(list) => list.iter().find_map(|v| self.account_in(v)),
            Value::Object(map) => map.values().find_map(|v| self.account_in(v)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_path_names_a_repository_or_an_owner() {
        let owner = |s: &str| About::Owner(s.into());
        assert_eq!(
            About::of_path("/repos/octo/demo/pulls?page=2"),
            owner("octo/demo")
        );
        assert_eq!(About::of_path("/repos/octo/demo?x=1"), owner("octo/demo"));
        assert_eq!(About::of_path("/orgs/acme/teams"), owner("acme"));
        assert_eq!(About::of_path("/user/repos"), About::Main);
        assert_eq!(About::of_path("/search/code?q=repos/a/b"), About::Main);
    }

    #[test]
    fn what_an_account_read_is_written_with_it() {
        let mut nodes = Nodes::default();
        let write = json!({"input": {"threadId": "PRRT_1"}});
        nodes.read("7", false, br#"{"node_id": "PR_1", "nodes": [{"id":"PRRT_1"}]}"#);
        assert_eq!(About::of_variables(&write, &nodes), About::Account("7".into()));
        // Read by the main account since.
        nodes.read("1", true, br#"{"id": "PRRT_1"}"#);
        assert_eq!(About::of_variables(&write, &nodes), About::Main);
        assert_eq!(
            About::of_variables(&json!({"owner": "acme", "name": "site"}), &nodes),
            About::Owner("acme/site".into())
        );
        assert_eq!(
            About::of_variables(&json!({"login": "acme"}), &nodes),
            About::Owner("acme".into())
        );
    }
}
