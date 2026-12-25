//! The service with a server that runs in the test program itself.

use std::io::{BufReader, Write};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use futures::executor::block_on;
use nexora_process::Runner;
use serde_json::{Value, json};

use crate::client::{frame, next_message};
use crate::{Changed, Custom, Phase, Place, Servers, Severity};

/// The server: started by the tests below, silent in a normal run.
#[test]
#[ignore = "the server of the other tests"]
fn fake_server() {
    let mut input = BufReader::new(std::io::stdin());
    let send = |message: Value| {
        let mut out = std::io::stdout().lock();
        out.write_all(&frame(&message)).unwrap();
        out.flush().unwrap();
    };
    while let Some(message) = next_message(&mut input) {
        let params = &message["params"];
        let uri = params["textDocument"]["uri"].clone();
        let place = json!({"start": {"line": 0, "character": 3}, "end": {"line": 0, "character": 7}});
        let result = match message["method"].as_str().unwrap_or_default() {
            "initialize" => json!({"capabilities": {
                "hoverProvider": true, "definitionProvider": {}, "renameProvider": true, "codeActionProvider": true,
                "completionProvider": {"triggerCharacters": ["."]}, "referencesProvider": false
            }}),
            "textDocument/didOpen" | "textDocument/didChange" => {
                let text = match &params["contentChanges"][0]["text"] {
                    Value::Null => &params["textDocument"]["text"],
                    text => text,
                };
                let text = text.as_str().unwrap();
                if text.contains("crash") {
                    std::process::exit(3);
                }
                let wrong = text.contains("wrong");
                let found = json!([{"range": place, "severity": 1, "message": "No"}]);
                send(
                    json!({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
                    "params": {"uri": uri, "diagnostics": if wrong { found } else { json!([]) }}}),
                );
                continue;
            }
            "textDocument/hover" => json!({"contents": {"kind": "markdown", "value": "**main**"}}),
            "textDocument/definition" => json!({"uri": uri, "range": place}),
            "textDocument/rename" if params["newName"] == "1" => {
                send(
                    json!({"jsonrpc": "2.0", "id": message["id"], "error": {"code": 1, "message": "Not a name"}}),
                );
                continue;
            }
            "textDocument/codeAction" => json!([{"title": "Fix", "command": "fix", "arguments": [uri]}]),
            "workspace/executeCommand" => {
                let address = params["arguments"][0].as_str().unwrap();
                let edit = json!({"changes": {address: [{"range": place, "newText": "ok"}]}});
                send(
                    json!({"jsonrpc": "2.0", "id": 900, "method": "workspace/applyEdit", "params": {"edit": edit}}),
                );
                assert_eq!(next_message(&mut input).unwrap()["result"]["applied"], true);
                Value::Null
            }
            "exit" => return,
            _ => Value::Null,
        };
        if !message["id"].is_null() && !message["method"].is_null() {
            send(json!({"jsonrpc": "2.0", "id": message["id"], "result": result}));
        }
    }
}

fn start() -> (tempfile::TempDir, Servers, Receiver<Changed>) {
    let dir = tempfile::tempdir().unwrap();
    let (tx, rx) = channel();
    let servers = Servers::new(Arc::new(Runner::new()), move |c| {
        let _ = tx.send(c);
    });
    servers.set_custom(vec![Custom {
        extensions: vec!["rs".into()],
        program: std::env::current_exe().unwrap().to_string_lossy().into_owned(),
        args: ["tests::fake_server", "--exact", "--ignored", "--nocapture"]
            .map(String::from)
            .into(),
    }]);
    (dir, servers, rx)
}

/// Waits until `done`, told of a change each time.
fn until(rx: &Receiver<Changed>, mut done: impl FnMut() -> bool) {
    while !done() {
        rx.recv_timeout(Duration::from_secs(20)).expect("a change");
    }
}

#[test]
fn a_file_is_checked_as_it_is_written() {
    let (dir, servers, rx) = start();
    servers.open("p", dir.path(), "src/a.rs", "fn wrong() {}");
    let phase = || servers.status("p", "src/a.rs").unwrap().phase;
    until(&rx, || phase() == Phase::Ready);
    until(&rx, || !servers.problems("p", "src/a.rs").is_empty());
    let problem = &servers.problems("p", "src/a.rs")[0];
    assert_eq!(
        (problem.message.as_str(), problem.severity),
        ("No", Severity::Error)
    );
    assert_eq!(servers.all_problems("p").len(), 1);
    servers.change("p", "src/a.rs", "fn right() {}");
    until(&rx, || servers.problems("p", "src/a.rs").is_empty());

    let at = Place { line: 0, unit: 4 };
    assert_eq!(block_on(servers.hover("p", "src/a.rs", at)).unwrap(), "**main**");
    let found = block_on(servers.definition("p", "src/a.rs", at)).unwrap();
    assert_eq!(
        crate::inside(dir.path(), &found[0].path).as_deref(),
        Some("src/a.rs")
    );
    // What the server cannot do is not asked.
    assert_eq!(block_on(servers.references("p", "src/a.rs", at)).unwrap(), []);
    assert_eq!(servers.triggers("p", "src/a.rs"), (vec!['.'], vec![]));
    let refused = block_on(servers.rename("p", "src/a.rs", at, "1")).unwrap_err();
    assert_eq!(refused.0, "Not a name");
    let actions = block_on(servers.actions("p", "src/a.rs", &(at..at))).unwrap();
    let changes = block_on(servers.act("p", "src/a.rs", &actions[0])).unwrap();
    assert_eq!(changes.files[0].1[0].text, "ok");

    servers.stop(Some("p"));
    assert_eq!(servers.status("p", "src/a.rs"), None);
    assert_eq!(block_on(servers.hover("p", "src/a.rs", at)).unwrap(), "");
}

#[test]
fn a_server_that_keeps_crashing_is_given_up() {
    let (dir, servers, rx) = start();
    servers.open("p", dir.path(), "a.rs", "crash");
    let failed = || matches!(servers.status("p", "a.rs").unwrap().phase, Phase::Failed(_));
    until(&rx, failed);
    // Without what makes it fail, it works again.
    servers.change("p", "a.rs", "fn a() {}");
    servers.restart("p", "a.rs");
    until(&rx, || servers.status("p", "a.rs").unwrap().phase == Phase::Ready);
}

#[test]
fn a_program_that_is_not_there_is_told() {
    let (dir, servers, rx) = start();
    servers.set_custom(vec![Custom {
        extensions: vec!["rs".into()],
        program: "nexora-no-such-server".into(),
        args: Vec::new(),
    }]);
    servers.open("p", dir.path(), "a.rs", "");
    until(&rx, || {
        servers.status("p", "a.rs").unwrap().phase == Phase::Missing
    });
    // A file without a server is left alone.
    servers.open("p", dir.path(), "a.txt", "");
    assert_eq!(servers.status("p", "a.txt"), None);
    servers.close("p", "a.rs");
}
