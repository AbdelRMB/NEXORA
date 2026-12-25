//! The servers running, one by project and language: started with the first
//! file, stopped when none is open for a while, started again after a crash.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use nexora_process::{Cmd, Runner};
use serde_json::{Value, json};

use crate::client::{Client, Listener, Refusal, Told};
use crate::servers::{Custom, Server};
use crate::types::{self, Action, Changes, Completion, Hint, Location, Place, Problem, Signature, Symbol};
use crate::uri;

/// Largest text given to a server.
pub const MAX_TEXT: usize = 2 << 20;
/// A server without files stops after this long.
const IDLE: Duration = Duration::from_mins(5);
/// It is started again this many times.
const RESTARTS: u32 = 3;
/// After this long without a crash, the earlier ones are forgotten.
const STABLE: Duration = Duration::from_mins(10);
/// Lines kept of what it says.
const LOG_LINES: usize = 500;
/// A server that does not answer its first message is given up.
const START_TIME: Duration = Duration::from_secs(60);

/// What changed, for the views.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    /// The project.
    pub project: String,
    /// The file whose problems changed; `None`: the state of a server.
    pub path: Option<String>,
}

/// What a server is doing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// Not started, or stopped as nothing used it.
    #[default]
    Off,
    /// Being started.
    Starting,
    /// Answers.
    Ready,
    /// Its program is not on this computer.
    Missing,
    /// It stopped, in its words.
    Failed(String),
}

/// The server of a file, for the views.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// Its name.
    pub server: String,
    /// What it is doing.
    pub phase: Phase,
    /// What it works on, in its words.
    pub busy: Option<String>,
    /// The command that installs it; empty for one of the user.
    pub install: &'static str,
}

struct Doc {
    version: i64,
    text: String,
    language: String,
    /// The views that show it.
    users: usize,
}

#[derive(Default)]
struct State {
    phase: Phase,
    client: Option<Arc<Client>>,
    /// What the server can do.
    can: Value,
    docs: HashMap<String, Doc>,
    problems: BTreeMap<String, Vec<Problem>>,
    crashes: u32,
    ready_at: Option<Instant>,
    log: VecDeque<String>,
    /// The works in progress, by token.
    busy: Vec<(String, String)>,
    /// The start it belongs to: what an older process says is dropped.
    run: u64,
    /// The files were all closed at this count.
    closed: u64,
    /// Changes asked by the server while a command runs.
    applied: Option<Vec<Value>>,
}

struct Slot {
    project: String,
    root: PathBuf,
    server: Server,
    state: Mutex<State>,
}

struct Inner {
    runner: Arc<Runner>,
    notify: Box<dyn Fn(Changed) + Send + Sync>,
    custom: Mutex<Vec<Custom>>,
    slots: Mutex<Vec<Arc<Slot>>>,
}

/// The language servers. Cheap to clone.
#[derive(Clone)]
pub struct Servers(Arc<Inner>);

impl std::fmt::Debug for Servers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Servers").finish_non_exhaustive()
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl State {
    fn say(&mut self, line: &str) {
        let line: String = line.chars().take(2000).collect();
        if line.trim().is_empty() {
            return;
        }
        if self.log.len() >= LOG_LINES {
            self.log.pop_front();
        }
        self.log.push_back(line);
    }

    /// The work told by `$/progress`.
    fn progress(&mut self, params: &Value) {
        let token = params["token"].to_string();
        let value = &params["value"];
        self.busy
            .retain(|(t, _)| *t != token || value["kind"] == "report");
        if value["kind"] == "begin" {
            let title = value["title"].as_str().unwrap_or_default().to_string();
            self.busy.push((token, title));
        }
    }

    fn stop(&mut self) {
        self.run += 1;
        self.phase = Phase::Off;
        self.busy.clear();
        self.problems.clear();
        if let Some(client) = self.client.take() {
            // Told politely, then its process ends with the client.
            let bye = client.request("shutdown", &Value::Null);
            std::thread::spawn(move || {
                std::thread::spawn({
                    let client = client.clone();
                    move || {
                        std::thread::sleep(Duration::from_secs(2));
                        client.kill();
                    }
                });
                let _ = futures::executor::block_on(bye);
                client.notify("exit", &Value::Null);
            });
        }
    }
}

impl Slot {
    fn uri(&self, path: &str) -> String {
        uri::from_path(&self.root.join(path.replace('/', std::path::MAIN_SEPARATOR_STR)))
    }

    fn opened(&self, client: &Client, path: &str, doc: &Doc) {
        client.notify(
            "textDocument/didOpen",
            &json!({"textDocument": {
                "uri": self.uri(path), "languageId": doc.language, "version": doc.version, "text": doc.text
            }}),
        );
    }
}

/// What NEXORA understands.
fn abilities() -> Value {
    json!({
        "general": {"positionEncodings": ["utf-16"]},
        "window": {"workDoneProgress": true},
        "workspace": {
            "applyEdit": true, "configuration": true, "workspaceFolders": true,
            "workspaceEdit": {"documentChanges": true},
            "symbol": {}, "executeCommand": {}
        },
        "textDocument": {
            "synchronization": {"didSave": true},
            "publishDiagnostics": {"tagSupport": {"valueSet": [1, 2]}},
            "completion": {
                "completionItem": {
                    "snippetSupport": true, "documentationFormat": ["markdown", "plaintext"],
                    "insertReplaceSupport": true, "labelDetailsSupport": true,
                    "resolveSupport": {"properties": ["documentation", "detail", "additionalTextEdits"]}
                },
                "contextSupport": true
            },
            "hover": {"contentFormat": ["markdown", "plaintext"]},
            "signatureHelp": {"signatureInformation": {
                "documentationFormat": ["markdown", "plaintext"], "activeParameterSupport": true,
                "parameterInformation": {"labelOffsetSupport": true}
            }},
            "definition": {"linkSupport": true}, "references": {}, "rename": {"prepareSupport": false},
            "formatting": {}, "inlayHint": {},
            "codeAction": {
                "codeActionLiteralSupport": {"codeActionKind": {"valueSet": ["", "quickfix", "refactor", "source"]}},
                "isPreferredSupport": true, "disabledSupport": true, "dataSupport": true,
                "resolveSupport": {"properties": ["edit"]}
            }
        }
    })
}

impl Servers {
    /// No server yet; `notify` is told of each change, from any thread.
    #[must_use]
    pub fn new(runner: Arc<Runner>, notify: impl Fn(Changed) + Send + Sync + 'static) -> Self {
        Self(Arc::new(Inner {
            runner,
            notify: Box::new(notify),
            custom: Mutex::default(),
            slots: Mutex::default(),
        }))
    }

    /// The servers of the user, before the known ones. Those running stay.
    pub fn set_custom(&self, custom: Vec<Custom>) {
        *lock(&self.0.custom) = custom;
    }

    fn server_of(&self, path: &str) -> Option<(Server, String)> {
        Server::of(path, &lock(&self.0.custom))
    }

    /// The name of the server of a file, if there is one for its language.
    #[must_use]
    pub fn name_for(&self, path: &str) -> Option<String> {
        self.server_of(path).map(|(s, _)| s.name())
    }

    fn slot(&self, project: &str, path: &str) -> Option<Arc<Slot>> {
        let (server, _) = self.server_of(path)?;
        lock(&self.0.slots)
            .iter()
            .find(|s| s.project == project && s.server == server)
            .cloned()
    }

    fn tell(&self, project: &str, path: Option<String>) {
        (self.0.notify)(Changed {
            project: project.to_string(),
            path,
        });
    }

    /// Shows a file of the project in `root` to its server, started if
    /// needed: only call it for a project the user trusts.
    pub fn open(&self, project: &str, root: &Path, path: &str, text: &str) {
        let Some((server, language)) = self.server_of(path) else {
            return;
        };
        if text.len() > MAX_TEXT {
            return;
        }
        let slot = {
            let mut slots = lock(&self.0.slots);
            let known = slots.iter().find(|s| s.project == project && s.server == server);
            known.cloned().unwrap_or_else(|| {
                let slot = Arc::new(Slot {
                    project: project.to_string(),
                    root: root.to_path_buf(),
                    server,
                    state: Mutex::default(),
                });
                slots.push(slot.clone());
                slot
            })
        };
        let mut state = lock(&slot.state);
        if let Some(doc) = state.docs.get_mut(path) {
            doc.users += 1;
            drop(state);
            self.change(project, path, text);
            return;
        }
        let doc = Doc {
            version: 1,
            text: text.to_string(),
            language,
            users: 1,
        };
        if state.phase == Phase::Ready
            && let Some(client) = &state.client
        {
            slot.opened(client, path, &doc);
        }
        state.docs.insert(path.to_string(), doc);
        if matches!(state.phase, Phase::Off | Phase::Missing) {
            self.start(&slot, &mut state);
        }
    }

    /// The text of a file changed.
    pub fn change(&self, project: &str, path: &str, text: &str) {
        let Some(slot) = self.slot(project, path) else {
            return;
        };
        let mut state = lock(&slot.state);
        let client = state.client.clone().filter(|_| state.phase == Phase::Ready);
        let Some(doc) = state.docs.get_mut(path).filter(|d| d.text != text) else {
            return;
        };
        doc.version += 1;
        doc.text = text.to_string();
        if let Some(client) = client {
            client.notify(
                "textDocument/didChange",
                &json!({
                    "textDocument": {"uri": slot.uri(path), "version": doc.version},
                    "contentChanges": [{"text": text}]
                }),
            );
        }
    }

    /// A file was written.
    pub fn saved(&self, project: &str, path: &str) {
        self.with_client(project, path, |slot, client| {
            client.notify(
                "textDocument/didSave",
                &json!({"textDocument": {"uri": slot.uri(path)}}),
            );
        });
    }

    /// A view does not show the file any more.
    pub fn close(&self, project: &str, path: &str) {
        let Some(slot) = self.slot(project, path) else {
            return;
        };
        let mut state = lock(&slot.state);
        let Some(doc) = state.docs.get_mut(path) else {
            return;
        };
        doc.users -= 1;
        if doc.users > 0 {
            return;
        }
        state.docs.remove(path);
        if state.phase == Phase::Ready
            && let Some(client) = &state.client
        {
            client.notify(
                "textDocument/didClose",
                &json!({"textDocument": {"uri": slot.uri(path)}}),
            );
        }
        if state.docs.is_empty() {
            state.closed += 1;
            let closed = state.closed;
            let (inner, slot) = (Arc::downgrade(&self.0), Arc::downgrade(&slot));
            std::thread::spawn(move || {
                std::thread::sleep(IDLE);
                stop_idle(&inner, &slot, closed);
            });
        }
    }

    /// Stops the servers of a project and forgets them; every one without a
    /// project.
    pub fn stop(&self, project: Option<&str>) {
        let gone: Vec<Arc<Slot>> = {
            let mut slots = lock(&self.0.slots);
            let (gone, kept) = std::mem::take(&mut *slots)
                .into_iter()
                .partition(|s| project.is_none_or(|p| s.project == p));
            *slots = kept;
            gone
        };
        for slot in gone {
            lock(&slot.state).stop();
            self.tell(&slot.project, None);
        }
    }

    /// Starts again the server of a file, after a failure or an install.
    pub fn restart(&self, project: &str, path: &str) {
        self.0.runner.reset_cache();
        let Some(slot) = self.slot(project, path) else {
            return;
        };
        let mut state = lock(&slot.state);
        state.stop();
        state.crashes = 0;
        self.start(&slot, &mut state);
    }

    fn start(&self, slot: &Arc<Slot>, state: &mut State) {
        state.phase = Phase::Starting;
        state.run += 1;
        let run = state.run;
        let (inner, slot) = (Arc::downgrade(&self.0), slot.clone());
        std::thread::spawn(move || {
            if let Some(inner) = inner.upgrade() {
                Self(inner).launch(&slot, run);
            }
        });
    }

    fn fail(&self, slot: &Slot, run: u64, phase: Phase) {
        let mut state = lock(&slot.state);
        if state.run != run {
            return;
        }
        state.stop();
        state.phase = phase;
        drop(state);
        self.tell(&slot.project, None);
    }

    fn launch(&self, slot: &Arc<Slot>, run: u64) {
        self.tell(&slot.project, None);
        let Ok(start) = slot.server.find(&self.0.runner, &slot.root) else {
            self.fail(slot, run, Phase::Missing);
            return;
        };
        let cmd = Cmd::new(start.program.to_string_lossy())
            .args(start.args)
            .dir(slot.root.to_string_lossy());
        let (inner, to) = (Arc::downgrade(&self.0), Arc::downgrade(slot));
        let listener: Listener = Arc::new(move |told| {
            if let (Some(inner), Some(slot)) = (inner.upgrade(), to.upgrade()) {
                Self(inner).told(&slot, run, told);
            }
        });
        let client = match Client::start(&self.0.runner, cmd, &listener) {
            Ok(client) => Arc::new(client),
            Err(e) => {
                tracing::warn!(error = %e, "language server not started");
                self.fail(slot, run, Phase::Failed(String::new()));
                return;
            }
        };
        let root = uri::from_path(&slot.root);
        let hello = json!({
            "processId": std::process::id(),
            "clientInfo": {"name": "NEXORA"},
            "rootUri": root,
            "workspaceFolders": [{"uri": root, "name": slot.root.file_name().map(|n| n.to_string_lossy())}],
            "capabilities": abilities()
        });
        // Given up when it does not answer.
        let silent = client.clone();
        let (answered, wait) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            if wait.recv_timeout(START_TIME) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                silent.kill();
            }
        });
        let answer = futures::executor::block_on(client.request("initialize", &hello));
        drop(answered);
        let mut state = lock(&slot.state);
        if state.run != run {
            client.kill();
            return;
        }
        let Ok(answer) = answer else {
            let why = state.log.back().cloned().unwrap_or_default();
            drop(state);
            self.fail(slot, run, Phase::Failed(why));
            return;
        };
        client.notify("initialized", &json!({}));
        state.can = answer["capabilities"].clone();
        state.phase = Phase::Ready;
        state.ready_at = Some(Instant::now());
        for (path, doc) in &state.docs {
            slot.opened(&client, path, doc);
        }
        state.client = Some(client);
        drop(state);
        self.tell(&slot.project, None);
    }

    fn told(&self, slot: &Arc<Slot>, run: u64, told: Told) {
        let mut state = lock(&slot.state);
        if state.run != run {
            return;
        }
        match told {
            Told::Log(line) => state.say(&line),
            Told::Apply(edit) => {
                // Only a command the user ran may change files.
                if let Some(applied) = &mut state.applied {
                    applied.push(edit);
                }
            }
            Told::Notice(method, params) => match method.as_str() {
                "textDocument/publishDiagnostics" => {
                    let path = params["uri"].as_str().and_then(uri::to_path);
                    let Some(path) = path.and_then(|p| uri::inside(&slot.root, &p)) else {
                        return;
                    };
                    let problems = types::problems(&params["diagnostics"]);
                    let before = if problems.is_empty() {
                        state.problems.remove(&path)
                    } else {
                        state.problems.insert(path.clone(), problems.clone())
                    };
                    if before.unwrap_or_default() != problems {
                        drop(state);
                        self.tell(&slot.project, Some(path));
                    }
                }
                "$/progress" => {
                    let before = state.busy.last().cloned();
                    state.progress(&params);
                    if state.busy.last() != before.as_ref() {
                        drop(state);
                        self.tell(&slot.project, None);
                    }
                }
                "window/logMessage" | "window/showMessage" => {
                    state.say(params["message"].as_str().unwrap_or_default());
                }
                _ => {}
            },
            Told::Ended => {
                // While it starts, `launch` tells why.
                if state.phase != Phase::Ready {
                    return;
                }
                let why = state.log.back().cloned().unwrap_or_default();
                state.stop();
                let long = state.ready_at.is_some_and(|at| at.elapsed() > STABLE);
                state.crashes = if long { 1 } else { state.crashes + 1 };
                if state.crashes > RESTARTS {
                    state.phase = Phase::Failed(why);
                } else {
                    self.start(slot, &mut state);
                }
                drop(state);
                self.tell(&slot.project, None);
            }
        }
    }

    /// The server of a file, once the file was shown to it.
    #[must_use]
    pub fn status(&self, project: &str, path: &str) -> Option<Status> {
        let slot = self.slot(project, path)?;
        let state = lock(&slot.state);
        Some(Status {
            server: slot.server.name(),
            phase: state.phase.clone(),
            busy: state.busy.last().map(|(_, title)| title.clone()),
            install: slot.server.install(),
        })
    }

    /// What the server of a file said lately.
    #[must_use]
    pub fn log(&self, project: &str, path: &str) -> Vec<String> {
        self.slot(project, path)
            .map_or_default(|s| lock(&s.state).log.iter().cloned().collect())
    }

    /// The problems of a file.
    #[must_use]
    pub fn problems(&self, project: &str, path: &str) -> Vec<Problem> {
        self.slot(project, path)
            .map_or_default(|s| lock(&s.state).problems.get(path).cloned().unwrap_or_default())
    }

    /// The problems of a project, by file.
    #[must_use]
    pub fn all_problems(&self, project: &str) -> BTreeMap<String, Vec<Problem>> {
        let slots = lock(&self.0.slots).clone();
        let mut out: BTreeMap<String, Vec<Problem>> = BTreeMap::new();
        for slot in slots.iter().filter(|s| s.project == project) {
            for (path, problems) in &lock(&slot.state).problems {
                out.entry(path.clone())
                    .or_default()
                    .extend(problems.iter().cloned());
            }
        }
        out
    }

    fn with_client<T>(&self, project: &str, path: &str, run: impl FnOnce(&Slot, &Client) -> T) -> Option<T> {
        let slot = self.slot(project, path)?;
        let client = {
            let state = lock(&slot.state);
            state.client.clone().filter(|_| state.phase == Phase::Ready)?
        };
        Some(run(&slot, &client))
    }

    /// Whether the server of a file is ready and can do `what`
    /// (`hoverProvider`…).
    fn can(&self, project: &str, path: &str, what: &str) -> bool {
        self.slot(project, path).is_some_and(|slot| {
            let state = lock(&slot.state);
            state.phase == Phase::Ready && !matches!(state.can[what], Value::Null | Value::Bool(false))
        })
    }

    /// Asks `method` about a file when the server can do `what`; `more`
    /// adds to the parameters.
    fn ask<T>(
        &self,
        (project, path): (&str, &str),
        (method, what): (&str, &str),
        more: Value,
        read: fn(&Value) -> T,
    ) -> impl Future<Output = Result<T, Refusal>> + Send + use<T> + 'static
    where
        T: Default + Send + 'static,
    {
        let asked = self.can(project, path, what).then(|| {
            self.with_client(project, path, |slot, client| {
                let mut params = more;
                params["textDocument"] = json!({"uri": slot.uri(path)});
                client.request(method, &params)
            })
        });
        async move {
            match asked.flatten() {
                Some(answer) => Ok(read(&answer.await?)),
                None => Ok(T::default()),
            }
        }
    }

    /// What could be written at a place, and whether typing more must ask
    /// again. `trigger`: the character just typed that asks for it.
    pub fn complete(
        &self,
        project: &str,
        path: &str,
        at: Place,
        trigger: Option<char>,
    ) -> impl Future<Output = Result<(Vec<Completion>, bool), Refusal>> + Send + use<> + 'static {
        let context = match trigger {
            Some(c) => json!({"triggerKind": 2, "triggerCharacter": c.to_string()}),
            None => json!({"triggerKind": 1}),
        };
        self.ask(
            (project, path),
            ("textDocument/completion", "completionProvider"),
            json!({"position": at.json(), "context": context}),
            types::completions,
        )
    }

    /// The characters after which completions are asked by themselves, and
    /// those that show the signature of a call.
    #[must_use]
    pub fn triggers(&self, project: &str, path: &str) -> (Vec<char>, Vec<char>) {
        let Some(slot) = self.slot(project, path) else {
            return Default::default();
        };
        let state = lock(&slot.state);
        let read = |v: &Value| -> Vec<char> {
            let list = v["triggerCharacters"].as_array().into_iter().flatten();
            list.filter_map(|c| c.as_str()?.chars().next()).collect()
        };
        (
            read(&state.can["completionProvider"]),
            read(&state.can["signatureHelpProvider"]),
        )
    }

    /// A completion with its documentation and its imports.
    pub fn resolve(
        &self,
        project: &str,
        path: &str,
        completion: &Completion,
    ) -> impl Future<Output = Completion> + Send + use<> + 'static {
        let known = completion.clone();
        let resolves = self
            .slot(project, path)
            .is_some_and(|slot| lock(&slot.state).can["completionProvider"]["resolveProvider"] == true);
        let asked = resolves
            .then(|| {
                self.with_client(project, path, |_, client| {
                    client.request("completionItem/resolve", &completion.raw)
                })
            })
            .flatten();
        async move {
            let Some(asked) = asked else { return known };
            match asked.await.ok().as_ref().and_then(types::completion) {
                // What is written was chosen: only what was missing is taken.
                Some(full) => Completion {
                    detail: if full.detail.is_empty() {
                        known.detail
                    } else {
                        full.detail
                    },
                    documentation: full.documentation,
                    more: full.more,
                    ..known
                },
                None => known,
            }
        }
    }

    /// What is at a place, as Markdown; empty for nothing.
    pub fn hover(
        &self,
        project: &str,
        path: &str,
        at: Place,
    ) -> impl Future<Output = Result<String, Refusal>> + Send + use<> + 'static {
        self.ask(
            (project, path),
            ("textDocument/hover", "hoverProvider"),
            json!({"position": at.json()}),
            |v| types::markdown(&v["contents"]),
        )
    }

    /// The call being written at a place.
    pub fn signature(
        &self,
        project: &str,
        path: &str,
        at: Place,
    ) -> impl Future<Output = Result<Option<Signature>, Refusal>> + Send + use<> + 'static {
        self.ask(
            (project, path),
            ("textDocument/signatureHelp", "signatureHelpProvider"),
            json!({"position": at.json()}),
            types::signature,
        )
    }

    /// Where what is at a place is defined.
    pub fn definition(
        &self,
        project: &str,
        path: &str,
        at: Place,
    ) -> impl Future<Output = Result<Vec<Location>, Refusal>> + Send + use<> + 'static {
        self.ask(
            (project, path),
            ("textDocument/definition", "definitionProvider"),
            json!({"position": at.json()}),
            types::locations,
        )
    }

    /// Where what is at a place is used, its definition included.
    pub fn references(
        &self,
        project: &str,
        path: &str,
        at: Place,
    ) -> impl Future<Output = Result<Vec<Location>, Refusal>> + Send + use<> + 'static {
        self.ask(
            (project, path),
            ("textDocument/references", "referencesProvider"),
            json!({"position": at.json(), "context": {"includeDeclaration": true}}),
            types::locations,
        )
    }

    /// The changes that rename what is at a place.
    pub fn rename(
        &self,
        project: &str,
        path: &str,
        at: Place,
        name: &str,
    ) -> impl Future<Output = Result<Changes, Refusal>> + Send + use<> + 'static {
        self.ask(
            (project, path),
            ("textDocument/rename", "renameProvider"),
            json!({"position": at.json(), "newName": name}),
            types::changes,
        )
    }

    /// The changes that lay a file out.
    pub fn format(
        &self,
        project: &str,
        path: &str,
        tab: usize,
        spaces: bool,
    ) -> impl Future<Output = Result<Vec<types::TextEdit>, Refusal>> + Send + use<> + 'static {
        self.ask(
            (project, path),
            ("textDocument/formatting", "documentFormattingProvider"),
            json!({"options": {"tabSize": tab, "insertSpaces": spaces}}),
            types::text_edits,
        )
    }

    /// The fixes and changes offered for a place, with its problems.
    pub fn actions(
        &self,
        project: &str,
        path: &str,
        range: &Range<Place>,
    ) -> impl Future<Output = Result<Vec<Action>, Refusal>> + Send + use<> + 'static {
        let problems: Vec<Value> = self
            .problems(project, path)
            .into_iter()
            .filter(|p| p.range.start.line <= range.end.line && p.range.end.line >= range.start.line)
            .map(|p| p.raw)
            .collect();
        self.ask(
            (project, path),
            ("textDocument/codeAction", "codeActionProvider"),
            json!({"range": types::range_json(range), "context": {"diagnostics": problems, "triggerKind": 1}}),
            types::actions,
        )
    }

    /// The changes of an action; its command is run by the server.
    ///
    /// # Errors
    ///
    /// What the server refuses.
    pub fn act(
        &self,
        project: &str,
        path: &str,
        action: &Action,
    ) -> impl Future<Output = Result<Changes, Refusal>> + Send + use<> + 'static {
        let this = self.clone();
        let (project, path, action) = (project.to_string(), path.to_string(), action.raw.clone());
        async move {
            let request = |method: &str, params: &Value| {
                this.with_client(&project, &path, |_, client| client.request(method, params))
                    .ok_or_else(Refusal::default)
            };
            let mut action = action;
            // A command alone has its name as `command`.
            let bare = action["command"].is_string();
            if !bare && action["edit"].is_null() && !action["data"].is_null() {
                action = request("codeAction/resolve", &action)?.await?;
            }
            let mut changes = types::changes(&action["edit"]);
            let command = if bare { &action } else { &action["command"] };
            if let Some(name) = command["command"].as_str() {
                let slot = this.slot(&project, &path).ok_or_else(Refusal::default)?;
                lock(&slot.state).applied = Some(Vec::new());
                let ran = request(
                    "workspace/executeCommand",
                    &json!({"command": name, "arguments": command["arguments"]}),
                );
                let answer = match ran {
                    Ok(ran) => ran.await,
                    Err(e) => Err(e),
                };
                let applied = lock(&slot.state).applied.take().unwrap_or_default();
                answer?;
                for edit in &applied {
                    let more = types::changes(edit);
                    changes.incomplete |= more.incomplete;
                    changes.files.extend(more.files);
                }
            }
            Ok(changes)
        }
    }

    /// The types and the names of parameters to tell in some lines.
    pub fn hints(
        &self,
        project: &str,
        path: &str,
        range: &Range<Place>,
    ) -> impl Future<Output = Result<Vec<Hint>, Refusal>> + Send + use<> + 'static {
        self.ask(
            (project, path),
            ("textDocument/inlayHint", "inlayHintProvider"),
            json!({"range": types::range_json(range)}),
            types::hints,
        )
    }

    /// The names of a project that look like `query`, from each server
    /// ready.
    pub fn symbols(
        &self,
        project: &str,
        query: &str,
    ) -> impl Future<Output = Vec<Symbol>> + Send + use<> + 'static {
        let slots = lock(&self.0.slots).clone();
        let asked: Vec<_> = slots
            .iter()
            .filter(|s| s.project == project)
            .filter_map(|slot| {
                let state = lock(&slot.state);
                let can = !matches!(
                    state.can["workspaceSymbolProvider"],
                    Value::Null | Value::Bool(false)
                );
                let client = state
                    .client
                    .as_ref()
                    .filter(|_| can && state.phase == Phase::Ready)?;
                Some(client.request("workspace/symbol", &json!({"query": query})))
            })
            .collect();
        async move {
            let answers = futures::future::join_all(asked).await;
            answers.iter().flatten().flat_map(types::symbols).collect()
        }
    }
}

/// Stops the server of `slot` when no file was opened since `closed`.
fn stop_idle(inner: &Weak<Inner>, slot: &Weak<Slot>, closed: u64) {
    let (Some(inner), Some(slot)) = (inner.upgrade(), slot.upgrade()) else {
        return;
    };
    let mut state = lock(&slot.state);
    if state.closed == closed && state.docs.is_empty() && state.phase != Phase::Off {
        state.stop();
        drop(state);
        Servers(inner).tell(&slot.project, None);
    }
}
