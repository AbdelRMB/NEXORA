//! Small tools for a text: JSON, Base64, URL. Nothing leaves the computer.

use std::collections::BTreeMap;

use nexora_extension::{Extension, Nexora, Reply, Value, export, json};

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

struct Toolbox;

fn base64(bytes: &[u8]) -> String {
    let mut out = String::new();
    for part in bytes.chunks(3) {
        let byte = |i: usize| u32::from(part.get(i).copied().unwrap_or_default());
        let all = byte(0) << 16 | byte(1) << 8 | byte(2);
        for i in 0..4 {
            let six = (all >> (18 - 6 * i)) & 63;
            out.push(if i <= part.len() {
                char::from(ALPHABET[six as usize])
            } else {
                '='
            });
        }
    }
    out
}

/// Reads both alphabets, with or without the `=` of the end.
fn from_base64(text: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let (mut held, mut bits) = (0_u32, 0);
    let digits = text.trim().trim_end_matches('=').bytes();
    for b in digits.filter(|b| !b.is_ascii_whitespace()) {
        let b = match b {
            b'-' => b'+',
            b'_' => b'/',
            b => b,
        };
        let six = ALPHABET.iter().position(|a| *a == b)?;
        held = held << 6 | u32::try_from(six).ok()?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push(u8::try_from(held >> bits & 255).ok()?);
        }
    }
    String::from_utf8(bytes).ok()
}

fn url_encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => char::from(b).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}

fn url_decode(text: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = text.trim().bytes();
    while let Some(b) = rest.next() {
        bytes.push(match b {
            b'%' => {
                let digit = |b: Option<u8>| char::from(b?).to_digit(16);
                let (high, low) = (digit(rest.next())?, digit(rest.next())?);
                u8::try_from(high * 16 + low).ok()?
            }
            b'+' => b' ',
            b => b,
        });
    }
    String::from_utf8(bytes).ok()
}

/// What a tool makes of `text`; nothing: it cannot be read.
fn run(tool: &str, text: &str) -> Option<String> {
    let read = || text.parse::<Value>().ok();
    match tool {
        "json" => Some(format!("{:#}", read()?)),
        "json-line" => Some(read()?.to_string()),
        "base64" => Some(base64(text.as_bytes())),
        "from-base64" => from_base64(text),
        "url" => Some(url_encode(text)),
        "from-url" => url_decode(text),
        _ => None,
    }
}

fn page(nexora: &Nexora, text: &str, result: Option<&str>) -> Reply {
    let mut page = Reply::page().input("text", nexora.text("Text", "Texte"), text);
    for (tool, english, french) in [
        ("json", "Format JSON", "Mettre en forme le JSON"),
        ("json-line", "JSON on one line", "JSON sur une ligne"),
        ("base64", "To Base64", "Vers Base64"),
        ("from-base64", "From Base64", "Depuis Base64"),
        ("url", "To a URL", "Vers une URL"),
        ("from-url", "From a URL", "Depuis une URL"),
    ] {
        page = page.button(tool, nexora.text(english, french));
    }
    match result {
        Some(result) => page
            .heading(nexora.text("Result", "Résultat"))
            .block(json!({ "type": "code", "text": result })),
        None => page,
    }
}

impl Extension for Toolbox {
    fn command(_: &Nexora, _: &str) -> Reply {
        Reply::default()
    }

    fn view(nexora: &Nexora, _: &str) -> Reply {
        page(nexora, "", None)
    }

    fn action(nexora: &Nexora, _: &str, id: &str, values: &BTreeMap<String, String>) -> Reply {
        let text = values.get("text").map_or("", String::as_str);
        match run(id, text) {
            Some(result) => page(nexora, text, Some(&result)),
            None => Reply::message(nexora.text(
                "This text cannot be read this way.",
                "Ce texte ne peut pas être lu de cette façon.",
            )),
        }
    }
}

export!(Toolbox);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_goes_and_comes_back() {
        for (text, encoded) in [
            ("", ""),
            ("a", "YQ=="),
            ("ab", "YWI="),
            ("abc", "YWJj"),
            ("é ?", "w6kgPw=="),
        ] {
            assert_eq!(base64(text.as_bytes()), encoded);
            assert_eq!(from_base64(encoded).as_deref(), Some(text));
            assert_eq!(url_decode(&url_encode(text)).as_deref(), Some(text));
        }
        assert_eq!(url_encode("a b/é"), "a%20b%2F%C3%A9");
        for bad in ["%", "%4", "%zz", "%FF"] {
            assert_eq!(url_decode(bad), None, "{bad}");
        }
        assert_eq!(from_base64("a*b"), None);
        assert_eq!(
            run("json-line", "{ \"a\": [1, 2] }").as_deref(),
            Some("{\"a\":[1,2]}")
        );
        assert_eq!(run("json", "{"), None);
    }
}
