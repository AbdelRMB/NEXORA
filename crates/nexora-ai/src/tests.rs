use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::thread;

use nexora_core::ErrorCode;

use super::*;

/// Answers one request with `status` and `body`, and returns its address
/// and the request body received.
fn serve_once(status: u16, body: &'static str) -> (String, thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut length = 0;
        let mut first = String::new();
        reader.read_line(&mut first).unwrap();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line.trim().is_empty() {
                break;
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                length = value.trim().parse().unwrap();
            }
        }
        let mut request = vec![0; length];
        reader.read_exact(&mut request).unwrap();
        let mut stream = stream;
        write!(
            stream,
            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        format!("{}{}", first, String::from_utf8(request).unwrap())
    });
    (url, handle)
}

#[test]
fn a_plain_answer_gives_its_title_and_body() {
    let m = parse_message("feat(git): add the sparkle button\n\nWrites the message.\nTwo lines.").unwrap();
    assert_eq!(m.title, "feat(git): add the sparkle button");
    assert_eq!(m.body, "Writes the message.\nTwo lines.");
}

#[test]
fn what_models_add_around_the_message_is_removed() {
    let answer = "<think>\nThe diff adds a test.\n</think>\n\n```text\nCommit message: \"test(core): cover the parser\"\n```\n";
    let m = parse_message(answer).unwrap();
    assert_eq!(m.title, "test(core): cover the parser");
    assert_eq!(m.body, "");
}

#[test]
fn an_empty_answer_gives_nothing() {
    assert_eq!(parse_message(""), None);
    assert_eq!(parse_message("```\n\n```"), None);
    assert_eq!(parse_message("<think>hmm</think>   \n"), None);
}

#[test]
fn a_long_title_is_cut() {
    let m = parse_message(&"a".repeat(500)).unwrap();
    assert_eq!(m.title.chars().count(), MAX_TITLE);
}

#[test]
fn a_large_patch_is_cut_on_a_line() {
    let line = "+é line of the patch\n";
    let patch = line.repeat(MAX_PATCH / line.len() + 50);
    let sent = trim_patch(&patch);
    assert!(sent.len() < MAX_PATCH + 64);
    assert!(sent.ends_with("[... the rest of the diff is left out ...]\n"));
    assert!(sent.lines().rev().nth(1).unwrap().starts_with('+'));
    assert_eq!(trim_patch("+small\n"), "+small\n");
}

#[test]
fn the_prompt_carries_the_patch_and_the_language() {
    let p = prompt("+new line\n", "French");
    assert!(p.contains("+new line"));
    assert!(p.contains("in French"));
}

#[test]
fn only_https_or_a_local_address_is_accepted() {
    assert!(valid_url("https://ai.example.com"));
    assert!(valid_url("http://localhost:11434"));
    assert!(!valid_url("http://ai.example.com"));
    assert!(!valid_url("https://user:pass@ai.example.com"));
    assert!(!valid_url("ftp://ai.example.com"));
    assert!(Assistant::new("http://ai.example.com", "m").is_err());
    assert!(Assistant::new("https://ai.example.com", " ").is_err());
}

#[test]
fn the_server_writes_the_message() {
    let (url, request) = serve_once(
        200,
        r#"{"model":"m","response":"fix(ui): keep the focus\n\nThe dialog no longer loses it.","done":true}"#,
    );
    let assistant = Assistant::new(&url, "m").unwrap();
    let m = assistant.commit_message("+fix\n", "English").unwrap();
    assert_eq!(m.title, "fix(ui): keep the focus");
    assert_eq!(m.body, "The dialog no longer loses it.");
    let request = request.join().unwrap();
    assert!(request.starts_with("POST /api/generate "));
    assert!(request.contains(r#""model":"m""#));
    assert!(request.contains(r#""stream":false"#));
}

#[test]
fn a_server_error_or_an_empty_answer_is_unavailable() {
    let (url, _) = serve_once(500, "{}");
    let e = Assistant::new(&url, "m")
        .unwrap()
        .commit_message("+x\n", "English")
        .unwrap_err();
    assert_eq!(e.code(), ErrorCode::AiUnavailable);
    let (url, _) = serve_once(200, r#"{"response":"   "}"#);
    let e = Assistant::new(&url, "m")
        .unwrap()
        .commit_message("+x\n", "English")
        .unwrap_err();
    assert_eq!(e.code(), ErrorCode::AiUnavailable);
}

#[test]
fn an_unreachable_server_is_unavailable() {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let assistant = Assistant::new(&format!("http://127.0.0.1:{port}"), "m").unwrap();
    let e = assistant.commit_message("+x\n", "English").unwrap_err();
    assert_eq!(e.code(), ErrorCode::AiUnavailable);
}

#[test]
fn an_empty_patch_is_refused() {
    let assistant = Assistant::new("http://localhost:1", "m").unwrap();
    let e = assistant.commit_message("  \n", "English").unwrap_err();
    assert_eq!(e.code(), ErrorCode::InvalidArgument);
}
