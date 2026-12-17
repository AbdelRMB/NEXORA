//! Tests of the status and log parsers, on outputs recorded from real
//! repositories (`testdata/status`, shared with the Go version).

use proptest::prelude::*;
use serde_json::{Value, json};

use crate::{EntryKind, Status, parse_log, parse_status};

/// The JSON of the Go golden files.
fn to_json(s: &Status) -> Value {
    let c = s.counts();
    let entries: Vec<Value> = s
        .entries
        .iter()
        .map(|e| {
            let mut j = json!({
                "kind": e.kind.as_str(),
                "path": e.path,
                "xy": String::from_utf8_lossy(&[e.index, e.worktree]),
                "staged": e.staged(),
                "unstaged": e.unstaged(),
            });
            if !e.orig_path.is_empty() {
                j["origPath"] = json!(e.orig_path);
            }
            if e.score != 0 {
                j["score"] = json!(e.score);
            }
            if let Some(sub) = e.submodule {
                j["submodule"] = json!({
                    "IsSubmodule": true,
                    "CommitChanged": sub.commit_changed,
                    "Modified": sub.modified,
                    "Untracked": sub.untracked,
                });
            }
            j
        })
        .collect();
    let ab = s.ahead_behind.unwrap_or_default();
    let mut out = json!({
        "head": {
            "Branch": s.head.branch,
            "Commit": s.head.commit,
            "Detached": s.head.detached,
            "Unborn": s.head.unborn,
        },
        "hasAheadBehind": s.ahead_behind.is_some(),
        "ahead": ab.ahead,
        "behind": ab.behind,
        "entries": entries,
        "counts": {
            "Staged": c.staged,
            "Unstaged": c.unstaged,
            "Untracked": c.untracked,
            "Conflicts": c.conflicts,
            "Ignored": c.ignored,
        },
        "clean": s.is_clean(),
    });
    if !s.upstream.is_empty() {
        out["upstream"] = json!(s.upstream);
    }
    out
}

#[test]
fn recorded_statuses_match_the_go_golden_files() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/status");
    let mut seen = 0;
    for file in std::fs::read_dir(&dir).unwrap() {
        let input = file.unwrap().path();
        if input.extension().is_none_or(|e| e != "z") {
            continue;
        }
        let status = parse_status(&std::fs::read(&input).unwrap()).unwrap();
        let golden: Value =
            serde_json::from_str(&std::fs::read_to_string(input.with_extension("json")).unwrap()).unwrap();
        assert_eq!(to_json(&status), golden, "{}", input.display());
        seen += 1;
    }
    assert_eq!(seen, 8);
}

#[test]
fn headers_copies_ignored_and_type_changes_are_read() {
    let data = "# branch.oid 1234567890123456789012345678901234567890\0# branch.head feat/x\0\
                # stash 2\0\
                ! build/out.bin\0\
                2 .C N... 100644 100644 100644 aaaa bbbb C75 copy.txt\0orig.txt\0\
                1 T. N... 120000 100644 100644 aaaa bbbb link\0";
    let s = parse_status(data.as_bytes()).unwrap();
    assert_eq!(s.head.branch, "feat/x");
    assert!(!s.head.detached && !s.head.unborn && s.ahead_behind.is_none());
    assert_eq!(s.entries.len(), 3);
    assert_eq!(s.entries[0].kind, EntryKind::Ignored);
    assert_eq!(s.entries[0].path, "build/out.bin");
    let copy = &s.entries[1];
    assert_eq!(copy.kind, EntryKind::Copied);
    assert_eq!((copy.orig_path.as_str(), copy.score), ("orig.txt", 75));
    assert!(!copy.staged() && copy.unstaged());
    let c = s.counts();
    assert_eq!((c.ignored, c.staged, c.unstaged), (1, 1, 1));
    assert!(!s.is_clean());
}

#[test]
fn malformed_outputs_are_refused() {
    for data in [
        "x unknown\0",
        "1 M N... 100644 100644 100644 a b path\0",
        "1 .M N... 100644\0",
        "2 R. N... 100644 100644 100644 a b R100 new\0",
        "2 R. N... 100644 100644 100644 a b Rxx new\0old\0",
        "u UU Q... 1 2 3 4 a b c path\0",
        "? \0",
        "# branch.ab +x -1\0",
    ] {
        assert!(parse_status(data.as_bytes()).is_err(), "{data:?} accepted");
    }
}

#[test]
fn log_records_are_read() {
    let out = "abc\u{1f}p1 p2\u{1f}Ana\u{1f}ana@example.com\u{1f}1700000000\u{1f}HEAD -> main, tag: v1\u{1f}Subject\n\0\
               \ndef\u{1f}\u{1f}Bob\u{1f}b@example.com\u{1f}1\u{1f}\u{1f}Root\0";
    let commits = parse_log(out).unwrap();
    assert_eq!(commits.len(), 2);
    assert_eq!(commits[0].parents, ["p1", "p2"]);
    assert_eq!(commits[0].refs, ["HEAD -> main", "tag: v1"]);
    assert_eq!(commits[0].subject, "Subject");
    assert_eq!(commits[0].author_time, 1_700_000_000);
    assert!(commits[1].parents.is_empty() && commits[1].refs.is_empty());
    assert!(parse_log("a\u{1f}b\0").is_err());
    assert!(parse_log("a\u{1f}\u{1f}n\u{1f}e\u{1f}soon\u{1f}\u{1f}s\0").is_err());
}

fn recorded() -> Vec<Vec<u8>> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/status");
    std::fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "z"))
        .map(|p| std::fs::read(p).unwrap())
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// Fuzzing of the parser: any input is refused or gives a consistent
    /// status, never a panic.
    #[test]
    fn any_status_output_is_parsed_safely(data in prop::collection::vec(any::<u8>(), 0..400)) {
        if let Ok(s) = parse_status(&data) {
            let c = s.counts();
            prop_assert!(c.staged <= s.entries.len() && c.unstaged <= s.entries.len());
        }
    }

    /// Recorded outputs, mutated.
    #[test]
    fn mutated_recordings_are_parsed_safely(
        pick in any::<prop::sample::Index>(),
        at in any::<prop::sample::Index>(),
        bytes in prop::collection::vec(any::<u8>(), 1..8),
        cut in any::<bool>(),
    ) {
        let samples = recorded();
        let mut data = pick.get(&samples).clone();
        let i = at.index(data.len() + 1);
        if cut {
            data.truncate(i);
        } else {
            data.splice(i..i, bytes);
        }
        let _ = parse_status(&data);
    }

    #[test]
    fn any_log_output_is_parsed_safely(data in "\\PC{0,200}") {
        let _ = parse_log(&data);
    }
}
