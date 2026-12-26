//! A simulated GitHub for the tests: a local HTTP server that keeps an
//! account, its repositories and organisations, and answers the endpoints the
//! client uses the way GitHub does: `ETag` and `304`, pagination with `Link`,
//! rate limit headers and quota, errors, and the Device Flow.
//!
//! Scenarios are set on the running server: failures by path prefix (some
//! times or until cleared), quota left, page size, Device Flow answers.

use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::test_server::{Reply, Request, Server};

/// The token the fake account accepts.
pub const TOKEN: &str = "fake-token";
/// The device code given by the Device Flow.
pub const DEVICE_CODE: &str = "fake-device-code";
/// The user code shown to the user.
pub const USER_CODE: &str = "WDJB-MJHT";
/// End of the quota window (Unix seconds), as sent in `X-RateLimit-Reset`.
pub const RESET: i64 = 1_700_003_600;

/// A failure to answer instead of the normal reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Any status, with GitHub's `{"message": …}` body.
    Status(u16),
    /// `401 Bad credentials`.
    Unauthorized,
    /// Secondary rate limit: `403` with `Retry-After`.
    SecondaryRateLimit {
        /// Seconds to wait.
        retry_after: u64,
    },
    /// `403` of an organisation that restricts OAuth applications.
    OrgRestricted(String),
    /// `422 Validation Failed` with a detail.
    Validation(String),
}

/// An answer of `POST /login/oauth/access_token`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceAnswer {
    /// `authorization_pending`.
    Pending,
    /// `expired_token`.
    Expired,
    /// `access_denied`.
    Denied,
    /// The token of the account.
    Approve,
    /// The token of another account.
    ApproveAs(&'static str),
}

/// Tokens with an end, as GitHub gives them to an application that asks for
/// it: a renewal replaces both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expiring {
    /// The only token of the account that works.
    pub access: String,
    /// The only one that renews it.
    pub refresh: String,
    /// Renewals made.
    pub renewed: usize,
}

struct Scripted {
    prefix: String,
    failure: Failure,
    /// Times left; `None`: until cleared.
    times: Option<usize>,
}

/// The data and scenarios of the fake GitHub.
pub struct State {
    /// The answers of another service, by path: asked without a token.
    pub elsewhere: HashMap<String, Value>,
    /// The account (`/user`).
    pub user: Value,
    /// The tokens of the account have an end; `None`: [`TOKEN`] has none.
    pub expiring: Option<Expiring>,
    /// Other accounts, by token.
    pub others: HashMap<String, Value>,
    /// The login of the account of each API request, and its path.
    pub asked: Vec<(String, String)>,
    /// Scopes sent in `X-OAuth-Scopes`.
    pub scopes: String,
    /// Repositories of the account (`/user/repos`, `/repos/{o}/{n}`).
    pub repos: Vec<Value>,
    /// Organisations of the account.
    pub orgs: Vec<Value>,
    /// Addresses (`/user/emails`).
    pub emails: Vec<Value>,
    /// Largest page served, whatever `per_page` asks.
    pub max_page: usize,
    /// Quota of the window.
    pub limit: u32,
    /// Quota left; at zero, every API request is refused.
    pub remaining: u32,
    /// Answers of the Device Flow, in order; the last one repeats.
    pub device: VecDeque<DeviceAnswer>,
    /// Other GET answers, by path (without query): an array is paged, and
    /// filtered by `state` for a `/pulls` or an `/issues` list.
    pub routes: HashMap<String, Value>,
    /// Answers of other writes, by `METHOD /path` (without query): status
    /// and body.
    pub write_routes: HashMap<String, (u16, Value)>,
    /// Answers of GraphQL requests whose query contains the key; checked
    /// before the built-in ones.
    pub graphql: Vec<(String, Value)>,
    /// Every write received: method, path and body.
    pub writes: Vec<(String, String, Value)>,
    failures: Vec<Scripted>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            elsewhere: HashMap::new(),
            user: json!({"id": 42, "login": "octo", "name": "Octo Cat", "avatar_url": "https://avatars.test/42"}),
            others: HashMap::new(),
            expiring: None,
            asked: Vec::new(),
            scopes: "repo, read:org, user:email".into(),
            repos: Vec::new(),
            orgs: Vec::new(),
            emails: vec![
                json!({"email": "octo@example.com", "primary": true, "verified": true, "visibility": "private"}),
            ],
            max_page: 100,
            limit: 5000,
            remaining: 5000,
            device: VecDeque::from([DeviceAnswer::Approve]),
            routes: HashMap::new(),
            write_routes: HashMap::new(),
            graphql: Vec::new(),
            writes: Vec::new(),
            failures: Vec::new(),
        }
    }
}

/// A repository as GitHub sends it.
#[must_use]
pub fn repository(id: i64, owner: &str, name: &str) -> Value {
    json!({
        "id": id,
        "name": name,
        "full_name": format!("{owner}/{name}"),
        "owner": {"login": owner},
        "private": false,
        "visibility": "public",
        "default_branch": "main",
        "fork": false,
        "archived": false,
        "disabled": false,
        "html_url": format!("https://github.com/{owner}/{name}"),
        "clone_url": format!("https://github.com/{owner}/{name}.git"),
        "ssh_url": format!("git@github.com:{owner}/{name}.git"),
        "pushed_at": "2026-12-01T10:00:00Z",
        "permissions": {"admin": true, "push": true, "pull": true}
    })
}

/// The running fake GitHub; it serves both the API and the OAuth endpoints.
pub struct FakeGitHub {
    server: Server,
    state: Arc<Mutex<State>>,
}

impl FakeGitHub {
    /// Starts a fake GitHub with `state`.
    pub fn start(state: State) -> Self {
        let state = Arc::new(Mutex::new(state));
        let shared = state.clone();
        let server = Server::start(move |req| answer(&mut shared.lock().unwrap(), req));
        Self { server, state }
    }

    /// Its address, for `Config::base_url` and `AuthConfig::oauth_url`.
    pub fn url(&self) -> &str {
        &self.server.url
    }

    /// Changes the data or the scenario.
    pub fn with<R>(&self, change: impl FnOnce(&mut State) -> R) -> R {
        change(&mut self.state.lock().unwrap())
    }

    /// Answers `failure` to the requests whose path starts with `prefix`,
    /// `times` times (`None`: until [`Self::clear_failures`]).
    pub fn fail(&self, prefix: &str, failure: Failure, times: Option<usize>) {
        self.with(|s| {
            s.failures.push(Scripted {
                prefix: prefix.into(),
                failure,
                times,
            });
        });
    }

    /// Back to normal answers.
    pub fn clear_failures(&self) {
        self.with(|s| s.failures.clear());
    }

    /// Paths requested so far, query included.
    pub fn paths(&self) -> Vec<String> {
        self.server.paths()
    }

    /// Number of requests whose path starts with `prefix`.
    pub fn count(&self, prefix: &str) -> usize {
        self.paths().iter().filter(|p| p.starts_with(prefix)).count()
    }
}

fn error(status: u16, message: &str) -> Reply {
    Reply::json(status, &json!({"message": message}).to_string())
}

fn etag(body: &str) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    body.hash(&mut h);
    format!("\"{:016x}\"", h.finish())
}

fn query(path: &str) -> (&str, Vec<(String, String)>) {
    let (path, q) = path.split_once('?').unwrap_or((path, ""));
    let params = q
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (k.to_string(), v.to_string())
        })
        .collect();
    (path, params)
}

fn form(body: &str) -> HashMap<String, String> {
    query(&format!("?{body}")).1.into_iter().collect()
}

fn answer(s: &mut State, req: &Request) -> Reply {
    if let Some(reply) = scripted(s, req) {
        return reply;
    }
    let (path, params) = query(&req.path);
    if let Some(found) = s.elsewhere.get(path) {
        return Reply::json(200, &found.to_string());
    }
    if path.starts_with("/login/") {
        return oauth(s, req, path);
    }
    let token = req
        .headers
        .get("authorization")
        .and_then(|h| h.strip_prefix("Bearer "));
    let user = match token {
        Some(t) if t == s.expiring.as_ref().map_or(TOKEN, |e| &e.access) => s.user.clone(),
        Some(other) if s.others.contains_key(other) => s.others[other].clone(),
        _ => return error(401, "Bad credentials"),
    };
    let login = user["login"].as_str().unwrap_or_default().to_string();
    s.asked.push((login, path.to_string()));
    if req.method == "GET" && path == "/user" {
        let reply = cached(req, &user.to_string()).header("X-OAuth-Scopes", &s.scopes);
        return rated(s, reply);
    }
    if s.remaining == 0 {
        return rated(s, error(403, "API rate limit exceeded for user ID 42."));
    }
    if req.method != "GET" {
        let body = serde_json::from_str(&req.body).unwrap_or(Value::Null);
        s.writes.push((req.method.clone(), path.to_string(), body));
    }
    let reply = api(s, req, path, &params);
    // As on GitHub, a 304 costs no quota.
    if reply.status != 304 {
        s.remaining -= 1;
    }
    rated(s, reply)
}

fn scripted(s: &mut State, req: &Request) -> Option<Reply> {
    let i = s.failures.iter().position(|f| req.path.starts_with(&f.prefix))?;
    let failure = s.failures[i].failure.clone();
    if let Some(times) = &mut s.failures[i].times {
        *times -= 1;
        if *times == 0 {
            s.failures.remove(i);
        }
    }
    Some(match failure {
        Failure::Status(status) => error(status, "Server Error"),
        Failure::Unauthorized => error(401, "Bad credentials"),
        Failure::SecondaryRateLimit { retry_after } => error(
            403,
            "You have exceeded a secondary rate limit. Please wait a few minutes before you try again.",
        )
        .header("Retry-After", &retry_after.to_string()),
        Failure::OrgRestricted(org) => error(
            403,
            &format!(
                "Although you appear to have the correct authorization credentials, the `{org}` organization has enabled OAuth App access restrictions"
            ),
        ),
        Failure::Validation(detail) => Reply::json(
            422,
            &json!({"message": "Validation Failed", "errors": [{"message": detail}]}).to_string(),
        ),
    })
}

fn rated(s: &State, reply: Reply) -> Reply {
    reply
        .header("X-RateLimit-Limit", &s.limit.to_string())
        .header("X-RateLimit-Remaining", &s.remaining.to_string())
        .header("X-RateLimit-Reset", &RESET.to_string())
        .header("X-RateLimit-Resource", "core")
}

/// A JSON body with its `ETag`, or `304` when the client already has it.
fn cached(req: &Request, body: &str) -> Reply {
    let tag = etag(body);
    if req.headers.get("if-none-match") == Some(&tag) {
        return Reply::json(304, "").header("ETag", &tag);
    }
    Reply::json(200, body).header("ETag", &tag)
}

#[allow(clippy::too_many_lines, reason = "one arm per route")]
fn api(s: &mut State, req: &Request, path: &str, params: &[(String, String)]) -> Reply {
    let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match (req.method.as_str(), segments.as_slice()) {
        ("GET", ["user"]) => cached(req, &s.user.to_string()).header("X-OAuth-Scopes", &s.scopes),
        ("GET", ["user", "emails"]) => cached(req, &Value::from(s.emails.clone()).to_string()),
        ("GET", ["user", "repos"]) => page(s, req, path, params, &s.repos.clone()),
        ("GET", ["user", "orgs"]) => page(s, req, path, params, &s.orgs.clone()),
        ("GET", ["orgs", org, "repos"]) => {
            let prefix = format!("{org}/");
            let repos: Vec<Value> = s
                .repos
                .iter()
                .filter(|r| r["full_name"].as_str().is_some_and(|n| n.starts_with(&prefix)))
                .cloned()
                .collect();
            page(s, req, path, params, &repos)
        }
        ("GET", ["rate_limit"]) => Reply::json(
            200,
            &json!({"resources": {"core": {"limit": s.limit, "remaining": s.remaining, "reset": RESET}}})
                .to_string(),
        ),
        ("GET", ["repos", owner, name]) => {
            let full = format!("{owner}/{name}");
            match s.repos.iter().find(|r| {
                r["full_name"]
                    .as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case(&full))
            }) {
                Some(repo) => cached(req, &repo.to_string()),
                None => error(404, "Not Found"),
            }
        }
        ("POST", ["user", "repos"]) => {
            let Ok(body) = serde_json::from_str::<Value>(&req.body) else {
                return error(400, "Problems parsing JSON");
            };
            let name = body["name"].as_str().unwrap_or_default();
            let login = s.user["login"].as_str().unwrap_or_default().to_string();
            let full = format!("{login}/{name}");
            if s.repos.iter().any(|r| r["full_name"] == full.as_str()) {
                return Reply::json(
                    422,
                    &json!({"message": "Repository creation failed.", "errors": [{"message": "name already exists on this account"}]})
                        .to_string(),
                );
            }
            let id = i64::try_from(s.repos.len()).unwrap_or(0) + 1000;
            let mut repo = repository(id, &login, name);
            repo["private"] = body["private"].clone();
            repo["description"] = body["description"].clone();
            s.repos.push(repo.clone());
            Reply::json(201, &repo.to_string())
        }
        ("POST", ["repos", _, _, "pulls"]) => {
            let Ok(body) = serde_json::from_str::<Value>(&req.body) else {
                return error(400, "Problems parsing JSON");
            };
            let list = s
                .routes
                .entry(path.to_string())
                .or_insert_with(|| Value::Array(Vec::new()));
            let Some(items) = list.as_array_mut() else {
                return error(404, "Not Found");
            };
            if items
                .iter()
                .any(|i| i["state"] == "open" && i["head"]["ref"] == body["head"])
            {
                return Reply::json(
                    422,
                    &json!({"message": "Validation Failed", "errors": [{"message": "A pull request already exists"}]})
                        .to_string(),
                );
            }
            let pull = json!({
                "number": items.len() + 1,
                "state": "open",
                "title": body["title"],
                "body": body["body"],
                "draft": body["draft"],
                "head": {"ref": body["head"]},
                "base": {"ref": body["base"]},
            });
            items.push(pull.clone());
            Reply::json(201, &pull.to_string())
        }
        ("POST", ["repos", _, _, "actions", "workflows", _, "dispatches"])
        | ("PUT", ["repos", _, _, "actions", "workflows", _, "enable" | "disable"]) => Reply::json(204, ""),
        ("POST", ["repos", _, _, "actions", "runs", _, "cancel"]) => Reply::json(202, "{}"),
        ("POST", ["repos", _, _, "actions", "runs", _, "rerun" | "rerun-failed-jobs"]) => {
            Reply::json(201, "{}")
        }
        ("POST", ["repos", _, _, "issues"]) => {
            let Ok(body) = serde_json::from_str::<Value>(&req.body) else {
                return error(400, "Problems parsing JSON");
            };
            let user = s.user.clone();
            let list = s
                .routes
                .entry(path.to_string())
                .or_insert_with(|| Value::Array(Vec::new()));
            let Some(items) = list.as_array_mut() else {
                return error(404, "Not Found");
            };
            let mut issue = json!({
                "number": items.len() + 1,
                "state": "open",
                "title": body["title"],
                "body": body["body"],
                "user": user,
            });
            set_issue_fields(&mut issue, &body);
            items.push(issue.clone());
            Reply::json(201, &issue.to_string())
        }
        ("POST", ["repos", _, _, "issues", _, "comments"]) => {
            let Ok(body) = serde_json::from_str::<Value>(&req.body) else {
                return error(400, "Problems parsing JSON");
            };
            let list = s
                .routes
                .entry(path.to_string())
                .or_insert_with(|| Value::Array(Vec::new()));
            let Some(items) = list.as_array_mut() else {
                return error(404, "Not Found");
            };
            let comment = json!({"id": items.len() + 1, "user": s.user.clone(), "body": body["body"]});
            items.push(comment.clone());
            Reply::json(201, &comment.to_string())
        }
        ("PATCH", ["repos", owner, name, "pulls", number]) => {
            let Ok(body) = serde_json::from_str::<Value>(&req.body) else {
                return error(400, "Problems parsing JSON");
            };
            let list = format!("/repos/{owner}/{name}/pulls");
            match pull_mut(s, &list, number) {
                Some(pull) if pull["merged_at"].is_string() && body["state"] == "open" => {
                    error(422, "Validation Failed")
                }
                Some(pull) => {
                    for field in ["state", "title", "body"] {
                        if !body[field].is_null() {
                            pull[field] = body[field].clone();
                        }
                    }
                    if !body["base"].is_null() {
                        pull["base"]["ref"] = body["base"].clone();
                    }
                    Reply::json(200, &pull.to_string())
                }
                None => error(404, "Not Found"),
            }
        }
        ("PATCH", ["repos", owner, name, "issues", number]) => {
            let Ok(body) = serde_json::from_str::<Value>(&req.body) else {
                return error(400, "Problems parsing JSON");
            };
            // A pull request is an issue too.
            let lists = ["pulls", "issues"].map(|l| format!("/repos/{owner}/{name}/{l}"));
            let Some(list) = lists.iter().find(|l| pull_mut(s, l, number).is_some()) else {
                return error(404, "Not Found");
            };
            match pull_mut(s, list, number) {
                Some(item) => {
                    for field in ["state", "state_reason", "title", "body"] {
                        if !body[field].is_null() {
                            item[field] = body[field].clone();
                        }
                    }
                    set_issue_fields(item, &body);
                    Reply::json(200, &item.to_string())
                }
                None => error(404, "Not Found"),
            }
        }
        (method @ ("POST" | "DELETE"), ["repos", owner, name, "pulls", number, "requested_reviewers"]) => {
            let Ok(body) = serde_json::from_str::<Value>(&req.body) else {
                return error(400, "Problems parsing JSON");
            };
            let list = format!("/repos/{owner}/{name}/pulls");
            let asked: Vec<Value> = body["reviewers"].as_array().cloned().unwrap_or_default();
            match pull_mut(s, &list, number) {
                Some(pull) => {
                    let mut now: Vec<Value> = pull["requested_reviewers"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    now.retain(|r| !asked.contains(&r["login"]));
                    if method == "POST" {
                        now.extend(asked.iter().map(|l| json!({"login": l})));
                    }
                    pull["requested_reviewers"] = Value::Array(now);
                    Reply::json(if method == "POST" { 201 } else { 200 }, &pull.to_string())
                }
                None => error(404, "Not Found"),
            }
        }
        ("PUT", ["repos", owner, name, "pulls", number, "merge"]) => {
            let Ok(body) = serde_json::from_str::<Value>(&req.body) else {
                return error(400, "Problems parsing JSON");
            };
            let list = format!("/repos/{owner}/{name}/pulls");
            match pull_mut(s, &list, number) {
                None => error(404, "Not Found"),
                Some(pull) if pull["state"] != "open" || pull["mergeable"] == false => {
                    error(405, "Pull Request is not mergeable")
                }
                Some(pull) if pull["head"]["sha"] != body["sha"] => {
                    error(409, "Head branch was modified. Review and try the merge again.")
                }
                Some(pull) => {
                    pull["state"] = json!("closed");
                    pull["merged_at"] = json!("2026-01-02T03:04:05Z");
                    pull["merge_method"] = body["merge_method"].clone();
                    Reply::json(
                        200,
                        &json!({"merged": true, "message": "Pull Request successfully merged"}).to_string(),
                    )
                }
            }
        }
        ("POST", ["graphql"]) => {
            let Ok(body) = serde_json::from_str::<Value>(&req.body) else {
                return error(400, "Problems parsing JSON");
            };
            let query = body["query"].as_str().unwrap_or_default();
            let variables = body["variables"].to_string();
            if let Some((_, reply)) = s
                .graphql
                .iter()
                .find(|(key, _)| query.contains(key.as_str()) || variables.contains(key.as_str()))
            {
                return Reply::json(200, &reply.to_string());
            }
            let id = body["variables"]["id"].clone();
            let draft = query.contains("convertPullRequestToDraft");
            let pull = s
                .routes
                .values_mut()
                .filter_map(Value::as_array_mut)
                .flatten()
                .find(|p| p["node_id"] == id);
            match pull {
                Some(pull) => {
                    pull["draft"] = json!(draft);
                    Reply::json(200, &json!({"data": {}}).to_string())
                }
                None => Reply::json(
                    200,
                    &json!({"errors": [{"message": "Could not resolve to a node"}]}).to_string(),
                ),
            }
        }
        ("GET", _) => match s.routes.get(path).cloned() {
            Some(Value::Array(items)) => {
                let state = params.iter().find(|(k, _)| k == "state").map(|(_, v)| v.as_str());
                let items: Vec<Value> = match state {
                    Some(wanted)
                        if (path.ends_with("/pulls") || path.ends_with("/issues")) && wanted != "all" =>
                    {
                        items
                            .into_iter()
                            .filter(|i| i["state"].as_str() == Some(wanted))
                            .collect()
                    }
                    _ => items,
                };
                page(s, req, path, params, &items)
            }
            Some(value) => cached(req, &value.to_string()),
            None => error(404, "Not Found"),
        },
        (method, _) => match s.write_routes.get(&format!("{method} {path}")) {
            Some((status, body)) => Reply::json(*status, &body.to_string()),
            None => error(404, "Not Found"),
        },
    }
}

/// Labels, assignees and milestone of a write, set on an issue.
fn set_issue_fields(item: &mut Value, body: &Value) {
    if let Some(labels) = body["labels"].as_array() {
        item["labels"] = labels
            .iter()
            .map(|l| json!({"name": l, "color": "ededed"}))
            .collect();
    }
    if let Some(people) = body["assignees"].as_array() {
        item["assignees"] = people.iter().map(|l| json!({"login": l})).collect();
    }
    match body.get("milestone") {
        Some(Value::Null) => item["milestone"] = Value::Null,
        Some(number) => item["milestone"] = json!({"number": number, "title": "M"}),
        None => {}
    }
}

/// The pull request or issue `number` of the list at `path`.
fn pull_mut<'a>(s: &'a mut State, path: &str, number: &str) -> Option<&'a mut Value> {
    let number: u64 = number.parse().ok()?;
    s.routes
        .get_mut(path)?
        .as_array_mut()?
        .iter_mut()
        .find(|p| p["number"].as_u64() == Some(number))
}

/// One page of `items`, with the `Link` header of GitHub.
fn page(s: &State, req: &Request, path: &str, params: &[(String, String)], items: &[Value]) -> Reply {
    let get = |k: &str| params.iter().find(|(p, _)| p == k).map(|(_, v)| v.as_str());
    let size = get("per_page")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(30)
        .clamp(1, s.max_page);
    let number = get("page")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(1)
        .max(1);
    let pages = items.len().div_ceil(size).max(1);
    let body = Value::from(
        items
            .iter()
            .skip((number - 1) * size)
            .take(size)
            .cloned()
            .collect::<Vec<_>>(),
    )
    .to_string();
    let mut reply = cached(req, &body);
    if pages > 1 {
        let host = req.headers.get("host").cloned().unwrap_or_default();
        let link_to = |n: usize, rel: &str| {
            let mut q: Vec<String> = params
                .iter()
                .filter(|(k, _)| k != "page")
                .map(|(k, v)| format!("{k}={v}"))
                .collect();
            q.push(format!("page={n}"));
            format!("<http://{host}{path}?{}>; rel=\"{rel}\"", q.join("&"))
        };
        let mut links = Vec::new();
        if number < pages {
            links.push(link_to(number + 1, "next"));
            links.push(link_to(pages, "last"));
        }
        if number > 1 {
            links.push(link_to(1, "first"));
            links.push(link_to(number - 1, "prev"));
        }
        if !links.is_empty() {
            reply = reply.header("Link", &links.join(", "));
        }
    }
    reply
}

fn tokens(e: &Expiring) -> Value {
    json!({
        "access_token": e.access, "expires_in": 28800, "refresh_token": e.refresh,
        "refresh_token_expires_in": 15_897_600, "token_type": "bearer", "scope": "repo,read:org,user:email"
    })
}

fn oauth(s: &mut State, req: &Request, path: &str) -> Reply {
    let f = form(&req.body);
    if req.method != "POST" || f.get("client_id").is_none_or(String::is_empty) {
        return error(400, "Bad Request");
    }
    match path {
        "/login/device/code" => Reply::json(
            200,
            &json!({
                "device_code": DEVICE_CODE,
                "user_code": USER_CODE,
                "verification_uri": "https://github.com/login/device",
                "expires_in": 900,
                "interval": 0
            })
            .to_string(),
        ),
        "/login/oauth/access_token" => {
            if f.get("grant_type").map(String::as_str) == Some("refresh_token") {
                let body = match &mut s.expiring {
                    Some(e) if f.get("refresh_token") == Some(&e.refresh) => {
                        e.renewed += 1;
                        e.access = format!("access-{}", e.renewed);
                        e.refresh = format!("refresh-{}", e.renewed);
                        tokens(e)
                    }
                    _ => json!({"error": "bad_refresh_token"}),
                };
                return Reply::json(200, &body.to_string());
            }
            if f.get("device_code").map(String::as_str) != Some(DEVICE_CODE) {
                return Reply::json(200, r#"{"error":"incorrect_device_code"}"#);
            }
            let next = if s.device.len() > 1 {
                s.device.pop_front()
            } else {
                s.device.front().copied()
            };
            let body = match next.unwrap_or(DeviceAnswer::Approve) {
                DeviceAnswer::Pending => json!({"error": "authorization_pending"}),
                DeviceAnswer::Expired => json!({"error": "expired_token"}),
                DeviceAnswer::Denied => json!({"error": "access_denied"}),
                DeviceAnswer::Approve if s.expiring.is_some() => tokens(s.expiring.as_ref().unwrap()),
                answer @ (DeviceAnswer::Approve | DeviceAnswer::ApproveAs(_)) => {
                    let token = match answer {
                        DeviceAnswer::ApproveAs(token) => token,
                        _ => TOKEN,
                    };
                    json!({"access_token": token, "token_type": "bearer", "scope": "repo,read:org,user:email"})
                }
            };
            Reply::json(200, &body.to_string())
        }
        _ => error(404, "Not Found"),
    }
}
