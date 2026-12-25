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
            if line.to_ascii_lowercase().starts_with("x-goog-api-key:") {
                first.push_str(&line);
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
    assert!(Gemini::new("http://ai.example.com", "k").is_err());
}

const ANSWER: &str = r#"{"candidates":[{"content":{"role":"model","parts":[{"text":"hmm","thought":true},{"text":"fix(ui): keep the focus\n\nThe dialog no longer loses it."}]},"finishReason":"STOP"}]}"#;

#[test]
fn gemini_writes_the_message() {
    let (url, request) = serve_once(200, ANSWER);
    let m = Gemini::new(&url, " the-key\n")
        .unwrap()
        .commit_message("+fix\n", "English")
        .unwrap();
    assert_eq!(m.title, "fix(ui): keep the focus");
    assert_eq!(m.body, "The dialog no longer loses it.");
    let request = request.join().unwrap();
    let first = request.lines().next().unwrap();
    assert!(first.starts_with(&format!("POST /v1beta/models/{MODEL}:generateContent ")));
    assert!(!first.contains("the-key"), "the key is not in the address");
    assert!(request.lines().nth(1).unwrap().ends_with(": the-key"));
    assert!(request.contains(r#""contents":[{"role":"user","parts":[{"text":""#));
}

#[test]
fn a_test_needs_a_real_answer() {
    let (url, _) = serve_once(200, ANSWER);
    assert!(Gemini::new(&url, "k").unwrap().test().is_ok());
    let (url, _) = serve_once(200, r#"{"candidates":[]}"#);
    let e = Gemini::new(&url, "k").unwrap().test().unwrap_err();
    assert_eq!(e.code(), ErrorCode::AiUnavailable);
}

#[test]
fn refusals_have_their_own_code() {
    let invalid =
        r#"{"error":{"code":400,"status":"INVALID_ARGUMENT","details":[{"reason":"API_KEY_INVALID"}]}}"#;
    for (status, body, code) in [
        (400, invalid, ErrorCode::AiKeyInvalid),
        (400, "{}", ErrorCode::AiUnavailable),
        (401, "{}", ErrorCode::AiKeyInvalid),
        (403, "{}", ErrorCode::AiKeyInvalid),
        (429, "{}", ErrorCode::AiQuota),
        (500, "{}", ErrorCode::AiUnavailable),
    ] {
        let (url, _) = serve_once(status, body);
        let e = Gemini::new(&url, "secret-key").unwrap().test().unwrap_err();
        assert_eq!(e.code(), code, "{status}");
        assert!(!format!("{e:?}").contains("secret-key"));
    }
}

#[test]
fn an_unreachable_server_is_unavailable() {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let gemini = Gemini::new(&format!("http://127.0.0.1:{port}"), "k").unwrap();
    assert_eq!(gemini.test().unwrap_err().code(), ErrorCode::AiUnavailable);
}

#[test]
fn a_malformed_key_or_an_empty_patch_is_refused_before_any_request() {
    for key in ["", "  ", "two words", "line\r\nX-Other: 1", "clé"] {
        let e = Gemini::new(SERVER, key).unwrap_err();
        assert_eq!(e.code(), ErrorCode::AiKeyInvalid);
    }
    let gemini = Gemini::new("http://localhost:1", "k").unwrap();
    let e = gemini.commit_message("  \n", "English").unwrap_err();
    assert_eq!(e.code(), ErrorCode::InvalidArgument);
    assert!(!format!("{:?}", Gemini::new(SERVER, "secret-key").unwrap()).contains("secret-key"));
}

#[test]
fn a_long_output_keeps_its_end() {
    let text = format!("{}error: the end\n", "é line\n".repeat(MAX_PATCH / 4));
    let sent = trim_text(Topic::Output, &text);
    assert!(sent.len() < MAX_PATCH + 64);
    assert!(sent.starts_with("[... the start of the output is left out ...]\né line\n"));
    assert!(sent.ends_with("error: the end\n"));
    assert!(trim_text(Topic::Diff, &text).starts_with("é line"));
}

#[test]
fn an_explanation_is_asked_in_the_language_of_the_user() {
    let (url, request) = serve_once(200, ANSWER);
    let gemini = Gemini::new(&url, "k").unwrap();
    let said = gemini
        .explain(Topic::Output, "error: no such file", "French")
        .unwrap();
    assert!(said.starts_with("fix(ui)"));
    let request = request.join().unwrap();
    assert!(request.contains("in French") && request.contains("error: no such file"));
    let e = gemini.explain(Topic::Diff, " \n", "French").unwrap_err();
    assert_eq!(e.code(), ErrorCode::InvalidArgument);
}
