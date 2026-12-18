//! Fuzzing of the parsers of git outputs and files, from the corpus of
//! `fuzz/corpus` and the recorded statuses of `testdata/status`.

use nexora_core::fuzz::{corpus, crate_corpus, inputs, text_inputs};
use proptest::prelude::*;

use crate::branch::parse_branches;
use crate::config;
use crate::log::parse_log;
use crate::patch::parse_patch;
use crate::repo::parse_remotes;
use crate::stash::parse_stashes;
use crate::status::parse_status;

const DIR: &str = env!("CARGO_MANIFEST_DIR");

fn statuses() -> Vec<Vec<u8>> {
    let dir = std::path::Path::new(DIR).join("testdata").join("status");
    let mut seeds: Vec<Vec<u8>> = corpus(&dir);
    // `.json` files are the expected results, not git outputs.
    seeds.retain(|s| s.first() != Some(&b'{'));
    seeds.extend(crate_corpus(DIR, "status"));
    seeds
}

#[test]
fn every_corpus_has_samples() {
    assert!(statuses().len() >= 8);
    for target in ["patch", "log", "config", "head", "listing"] {
        assert!(!crate_corpus(DIR, target).is_empty(), "{target}");
    }
}

proptest! {
    #[test]
    fn fuzz_any_status_output_is_parsed_or_refused(data in inputs(statuses(), 4096)) {
        if let Ok(status) = parse_status(&data) {
            prop_assert!(status.entries.iter().all(|e| !e.path.is_empty()));
        }
    }

    #[test]
    fn fuzz_any_patch_is_parsed_safely(text in text_inputs(crate_corpus(DIR, "patch"), 4096)) {
        for file in parse_patch(&text) {
            for hunk in &file.hunks {
                prop_assert!(hunk.lines.iter().all(|l| !l.text.contains('\n')));
            }
        }
    }

    #[test]
    fn fuzz_any_log_output_is_parsed_or_refused(text in text_inputs(crate_corpus(DIR, "log"), 2048)) {
        if let Ok(commits) = parse_log(&text) {
            for c in commits {
                let clean = !c.hash.contains(['\0', '\u{1f}']);
                prop_assert!(clean);
            }
        }
    }

    #[test]
    fn fuzz_any_git_config_is_parsed_or_refused(data in inputs(crate_corpus(DIR, "config"), 2048)) {
        if let Ok(c) = config::parse(&data) {
            prop_assert!(c.entries.iter().all(|e| !e.section.is_empty() && !e.key.is_empty()));
            let _ = c.remotes();
            let _ = c.branches();
        }
    }

    #[test]
    fn fuzz_any_head_or_git_file_is_read_safely(data in inputs(crate_corpus(DIR, "head"), 512)) {
        let _ = config::parse_head(&data);
        if let Some(dir) = config::parse_git_file(&data) {
            prop_assert!(!dir.is_empty());
        }
    }

    #[test]
    fn fuzz_any_listing_is_parsed_safely(text in text_inputs(crate_corpus(DIR, "listing"), 2048)) {
        let _ = parse_branches(&text);
        let _ = parse_stashes(&text);
        let _ = parse_remotes(&text);
    }
}
