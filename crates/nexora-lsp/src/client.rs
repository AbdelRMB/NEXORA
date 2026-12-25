//! JSON-RPC over the input and the output of a server.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use futures::channel::oneshot;
use nexora_core::AppError;
use nexora_process::{Cmd, Runner, Session};
use serde_json::{Value, json};

/// Largest message read.
const MAX_MESSAGE: usize = 64 << 20;
/// Longest line of a header.
const MAX_HEADER: u64 = 4096;

/// What the server refused to do, in its words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Refusal(pub String);

type Answer = Result<Value, Refusal>;
type Pending = Arc<Mutex<HashMap<i64, oneshot::Sender<Answer>>>>;

/// What the server says by itself.
#[derive(Debug)]
pub(crate) enum Told {
    /// A notification: its method and its parameters.
    Notice(String, Value),
    /// It asks to change files.
    Apply(Value),
    /// A line of its errors.
    Log(String),
    /// It ended.
    Ended,
}

pub(crate) type Listener = Arc<dyn Fn(Told) + Send + Sync>;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Writes `message` with its header.
pub(crate) fn frame(message: &Value) -> Vec<u8> {
    let body = message.to_string();
    let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(body.as_bytes());
    out
}

/// Reads the next message; `None` at the end. Lines that are not part of a
/// message are skipped.
pub(crate) fn next_message(from: &mut impl BufRead) -> Option<Value> {
    loop {
        let mut length = None;
        loop {
            let mut line = Vec::new();
            if from.by_ref().take(MAX_HEADER).read_until(b'\n', &mut line).ok()? == 0 {
                return None;
            }
            let line = String::from_utf8_lossy(&line);
            let line = line.trim_end();
            if let Some((_, n)) = line.split_once("Content-Length:") {
                length = n.trim().parse::<usize>().ok();
            }
            if line.is_empty() && length.is_some() {
                break;
            }
        }
        let length = length.filter(|n| *n <= MAX_MESSAGE)?;
        let mut body = vec![0; length];
        from.read_exact(&mut body).ok()?;
        match serde_json::from_slice(&body) {
            Ok(message) => return Some(message),
            Err(e) => tracing::warn!(error = %e, "message of a language server not read"),
        }
    }
}

/// A server running.
pub(crate) struct Client {
    out: Sender<Vec<u8>>,
    pending: Pending,
    next: AtomicI64,
    session: Arc<Session>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client").finish_non_exhaustive()
    }
}

/// Tells the server that nobody waits for its answer any more.
struct Waiting {
    id: i64,
    out: Sender<Vec<u8>>,
    pending: Pending,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if lock(&self.pending).remove(&self.id).is_some() {
            let cancel = json!({"jsonrpc": "2.0", "method": "$/cancelRequest", "params": {"id": self.id}});
            let _ = self.out.send(frame(&cancel));
        }
    }
}

/// What is answered to a request of the server.
fn answer(method: &str, params: &Value, listener: &Listener) -> Result<Value, Value> {
    match method {
        "workspace/configuration" => {
            let items = params["items"].as_array().map_or(0, Vec::len);
            Ok(Value::Array(vec![Value::Null; items]))
        }
        "client/registerCapability"
        | "client/unregisterCapability"
        | "window/workDoneProgress/create"
        | "window/showMessageRequest"
        | "workspace/workspaceFolders" => Ok(Value::Null),
        "workspace/applyEdit" => {
            listener(Told::Apply(params["edit"].clone()));
            Ok(json!({ "applied": true }))
        }
        _ => Err(json!({"code": -32601, "message": "not supported"})),
    }
}

impl Client {
    /// Starts the server of `cmd`; `listener` gets what it says.
    pub(crate) fn start(runner: &Runner, cmd: Cmd, listener: &Listener) -> Result<Self, AppError> {
        let (out, to_write) = channel::<Vec<u8>>();
        let pending: Pending = Arc::default();
        let (told, waiting, back) = (listener.clone(), pending.clone(), out.clone());
        let read = move |pipe: Box<dyn Read + Send>| {
            let mut pipe = BufReader::new(pipe);
            while let Some(message) = next_message(&mut pipe) {
                receive(&message, &waiting, &back, &told);
            }
            // Nobody will answer what is still asked.
            lock(&waiting).clear();
            told(Told::Ended);
        };
        let log = listener.clone();
        let cmd = cmd.on_line(move |_, line| log(Told::Log(line.to_string())));
        let session = Arc::new(runner.talk(cmd, Box::new(read))?);
        // The pipe may be full: writing never waits in the caller.
        let server = Arc::downgrade(&session);
        std::thread::spawn(move || {
            while let Ok(message) = to_write.recv() {
                let Some(session) = server.upgrade() else { return };
                if session.write(&message).is_err() {
                    return;
                }
            }
        });
        Ok(Self {
            out,
            pending,
            next: AtomicI64::new(1),
            session,
        })
    }

    /// Tells something to the server.
    pub(crate) fn notify(&self, method: &str, params: &Value) {
        let _ = self.out.send(frame(
            &json!({"jsonrpc": "2.0", "method": method, "params": params}),
        ));
    }

    /// Asks something; dropping the answer cancels the request.
    pub(crate) fn request(
        &self,
        method: &str,
        params: &Value,
    ) -> impl Future<Output = Answer> + Send + use<> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        lock(&self.pending).insert(id, tx);
        let message = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let sent = self.out.send(frame(&message)).is_ok();
        let waiting = Waiting {
            id,
            out: self.out.clone(),
            pending: self.pending.clone(),
        };
        async move {
            let _waiting = waiting;
            if !sent {
                return Err(Refusal::default());
            }
            rx.await.unwrap_or_else(|_| Err(Refusal::default()))
        }
    }

    pub(crate) fn kill(&self) {
        self.session.kill();
    }
}

fn receive(message: &Value, waiting: &Pending, out: &Sender<Vec<u8>>, listener: &Listener) {
    static NOTHING: OnceLock<Value> = OnceLock::new();
    let nothing = NOTHING.get_or_init(|| Value::Null);
    match (message["method"].as_str(), message.get("id")) {
        (Some(method), Some(id)) => {
            let reply = match answer(method, message.get("params").unwrap_or(nothing), listener) {
                Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                Err(error) => json!({"jsonrpc": "2.0", "id": id, "error": error}),
            };
            let _ = out.send(frame(&reply));
        }
        (Some(method), None) => {
            listener(Told::Notice(
                method.to_string(),
                message.get("params").unwrap_or(nothing).clone(),
            ));
        }
        (None, Some(id)) => {
            let Some(tx) = id.as_i64().and_then(|id| lock(waiting).remove(&id)) else {
                return;
            };
            let _ = tx.send(match message.get("error") {
                Some(e) => Err(Refusal(e["message"].as_str().unwrap_or_default().to_string())),
                None => Ok(message.get("result").unwrap_or(nothing).clone()),
            });
        }
        (None, None) => {}
    }
}
