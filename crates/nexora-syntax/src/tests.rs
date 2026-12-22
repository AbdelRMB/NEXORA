//! Tests of the colouring.

use super::*;

fn kinds_of(line: &str, tokens: &[Token]) -> Vec<(String, Kind)> {
    tokens
        .iter()
        .map(|(r, k)| (line[r.clone()].to_string(), *k))
        .collect()
}

#[test]
fn every_embedded_language_loads() {
    for name in NAMES {
        assert!(language(name).is_some(), "{name}");
    }
    assert_eq!(name_of("RS"), Some("rust"));
    assert_eq!(name_of(".ps1"), Some("powershell"));
    assert_eq!(name_of("cobol"), None);
}

#[test]
fn rust_is_coloured_by_its_tree() {
    let code = "// note\nfn main() {\n    let s = \"hé\";\n}";
    let lines = highlight(code, "rs").unwrap();
    assert_eq!(lines.len(), 4);
    assert_eq!(
        kinds_of("// note", &lines[0]),
        [("// note".to_string(), Kind::Comment)]
    );
    let second = kinds_of("fn main() {", &lines[1]);
    assert!(second.contains(&("fn".to_string(), Kind::Keyword)), "{second:?}");
    assert!(
        second.contains(&("main".to_string(), Kind::Function)),
        "{second:?}"
    );
    let third = kinds_of("    let s = \"hé\";", &lines[2]);
    assert!(third.contains(&("\"hé\"".to_string(), Kind::String)), "{third:?}");
}

#[test]
fn a_change_is_parsed_from_the_previous_tree() {
    let mut h = Highlighter::new("py").unwrap();
    let first = h.highlight("x = 1\r\ndef f():\r\n    pass\r\n").unwrap();
    assert_eq!(first.len(), 4);
    assert!(first[1].iter().any(|(_, k)| *k == Kind::Keyword));
    // A comment typed on the first line.
    let next = h.highlight("x = 1  # one\r\ndef f():\r\n    pass\r\n").unwrap();
    assert_eq!(
        kinds_of("x = 1  # one", &next[0]).last().unwrap().1,
        Kind::Comment
    );
    assert!(next[1].iter().any(|(_, k)| *k == Kind::Keyword));
    assert_eq!(
        edit_between("abc\ndef", "abXc\ndef").map(|e| (e.start_byte, e.old_end_byte, e.new_end_byte)),
        Some((2, 2, 3))
    );
    assert_eq!(edit_between("same", "same"), None);
}

#[test]
fn captures_name_kinds() {
    assert_eq!(kind_of_capture("function.method"), Some(Kind::Function));
    assert_eq!(kind_of_capture("string.special.key"), Some(Kind::Attribute));
    assert_eq!(kind_of_capture("punctuation.bracket"), None);
    assert_eq!(kind_of_capture("markup.heading.1"), Some(Kind::Heading));
}
