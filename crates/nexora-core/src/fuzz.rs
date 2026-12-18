//! Inputs of the `fuzz_*` property tests: samples of a versioned corpus,
//! mutated byte by byte, mixed with arbitrary bytes.
//!
//! Each target keeps its corpus in `fuzz/corpus/<target>/` of its crate, one
//! input per file: real outputs and the inputs that once broke a parser.
//! `cargo xtask test` runs a few hundred cases of each target; the nightly
//! workflow runs 200 000 (`PROPTEST_CASES`).

use std::path::Path;

use proptest::prelude::*;

/// Bytes that separate fields in the formats parsed (NUL, new line, unit
/// separator, tab, `=`, `:`, quotes, brackets…): inserting them reaches more
/// branches than random bytes.
const SEPARATORS: &[u8] = b"\0\n\r\x1f\t =:\"'[]{}#;\\/,.@-";

/// The files of `dir`, sorted by name; none when it does not exist.
#[must_use]
pub fn corpus(dir: &Path) -> Vec<Vec<u8>> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    files.into_iter().filter_map(|p| std::fs::read(p).ok()).collect()
}

/// The corpus of `target` in the `fuzz/corpus` folder of the crate at
/// `manifest_dir` (`env!("CARGO_MANIFEST_DIR")`).
#[must_use]
pub fn crate_corpus(manifest_dir: &str, target: &str) -> Vec<Vec<u8>> {
    corpus(&Path::new(manifest_dir).join("fuzz").join("corpus").join(target))
}

/// A change made to a sample.
#[derive(Clone, Copy, Debug)]
enum Edit {
    Replace(usize, u8),
    Insert(usize, u8),
    Separator(usize, usize),
    Delete(usize),
    Repeat(usize, usize),
    Truncate(usize),
}

fn edit() -> impl Strategy<Value = Edit> {
    prop_oneof![
        (any::<usize>(), any::<u8>()).prop_map(|(at, b)| Edit::Replace(at, b)),
        (any::<usize>(), any::<u8>()).prop_map(|(at, b)| Edit::Insert(at, b)),
        (any::<usize>(), any::<usize>()).prop_map(|(at, s)| Edit::Separator(at, s)),
        any::<usize>().prop_map(Edit::Delete),
        (any::<usize>(), 1usize..64).prop_map(|(at, len)| Edit::Repeat(at, len)),
        any::<usize>().prop_map(Edit::Truncate),
    ]
}

fn apply(mut data: Vec<u8>, edits: &[Edit], max_len: usize) -> Vec<u8> {
    for e in edits {
        let len = data.len();
        match *e {
            Edit::Replace(at, b) if len > 0 => data[at % len] = b,
            Edit::Insert(at, b) => data.insert(at % (len + 1), b),
            Edit::Separator(at, s) => data.insert(at % (len + 1), SEPARATORS[s % SEPARATORS.len()]),
            Edit::Delete(at) if len > 0 => {
                data.remove(at % len);
            }
            Edit::Repeat(at, n) if len > 0 => {
                let start = at % len;
                let chunk: Vec<u8> = data[start..(start + n).min(len)].to_vec();
                let end = (start + n).min(len);
                data.splice(end..end, chunk);
            }
            Edit::Truncate(at) => data.truncate(at % (len + 1)),
            _ => {}
        }
    }
    data.truncate(max_len);
    data
}

/// Inputs of at most `max_len` bytes: a sample of `seeds` with up to 8
/// edits, or arbitrary bytes.
pub fn inputs(seeds: Vec<Vec<u8>>, max_len: usize) -> BoxedStrategy<Vec<u8>> {
    let random = proptest::collection::vec(any::<u8>(), 0..=max_len);
    if seeds.is_empty() {
        return random.boxed();
    }
    let count = seeds.len();
    let mutated = (0..count, proptest::collection::vec(edit(), 0..8))
        .prop_map(move |(i, edits)| apply(seeds[i].clone(), &edits, max_len));
    prop_oneof![4 => mutated, 1 => random].boxed()
}

/// [`inputs`] read as text (invalid UTF-8 replaced).
pub fn text_inputs(seeds: Vec<Vec<u8>>, max_len: usize) -> BoxedStrategy<String> {
    inputs(seeds, max_len)
        .prop_map(|b| String::from_utf8_lossy(&b).into_owned())
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_stay_in_bounds() {
        let edits = [
            Edit::Replace(99, b'x'),
            Edit::Insert(99, b'y'),
            Edit::Separator(3, 1000),
            Edit::Delete(7),
            Edit::Repeat(1, 50),
            Edit::Truncate(1000),
        ];
        let out = apply(b"abc".to_vec(), &edits, 16);
        assert!(out.len() <= 16);
        assert!(apply(Vec::new(), &edits, 16).len() <= 16);
        assert_eq!(apply(b"abcdef".to_vec(), &[Edit::Truncate(2)], 16), b"ab");
    }
}
