//! Who last changed each line of a file.

use std::collections::HashMap;

use nexora_core::{AppError, CancelToken};

use crate::exec::{Command, Git, OpKind};
use crate::status::MalformedOutput;

/// Lines that follow each other, last changed by the same commit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlameRange {
    /// First line, from 1.
    pub start: u32,
    /// Number of lines.
    pub lines: u32,
    /// The commit; empty for lines not committed yet.
    pub hash: String,
    /// First line of its message.
    pub subject: String,
    /// Its author.
    pub author: String,
    /// When it was written, in seconds since the Unix epoch.
    pub author_time: i64,
}

/// What git says once of each commit.
#[derive(Clone, Default)]
struct About {
    subject: String,
    author: String,
    time: i64,
}

/// Reads the output of `git blame --porcelain`.
///
/// # Errors
///
/// [`MalformedOutput`] for a line before any commit.
pub fn parse_blame(out: &str) -> Result<Vec<BlameRange>, MalformedOutput> {
    let mut known: HashMap<&str, About> = HashMap::new();
    let mut ranges: Vec<BlameRange> = Vec::new();
    let mut hash = "";
    for line in out.split('\n') {
        // The text of the line, after what describes it.
        if line.starts_with('\t') || line.is_empty() {
            continue;
        }
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        if key.len() >= 40 && key.bytes().all(|b| b.is_ascii_hexdigit()) {
            hash = key;
            known.entry(hash).or_default();
            // "line before, line now, lines of the group" at its first line.
            let numbers: Vec<u32> = value.split(' ').filter_map(|n| n.parse().ok()).collect();
            if let [_, start, lines] = numbers[..] {
                ranges.push(BlameRange {
                    start,
                    lines,
                    hash: hash.to_string(),
                    ..BlameRange::default()
                });
            }
            continue;
        }
        let about = known
            .get_mut(hash)
            .ok_or_else(|| MalformedOutput::new(format!("blame line {line:?}")))?;
        match key {
            "author" => about.author = value.to_string(),
            "author-time" => about.time = value.parse().unwrap_or_default(),
            "summary" => about.subject = value.to_string(),
            _ => {}
        }
    }
    for range in &mut ranges {
        let about = known.get(range.hash.as_str()).cloned().unwrap_or_default();
        if range.hash.bytes().all(|b| b == b'0') {
            // Not committed: what git says of it is made up.
            range.hash.clear();
            continue;
        }
        range.subject = about.subject;
        range.author = about.author;
        range.author_time = about.time;
    }
    ranges.sort_by_key(|r| r.start);
    Ok(ranges)
}

impl Git {
    /// Who last changed each line of a file, as it is on the disk.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID`, and the `GIT_*` codes (a file git does not follow is
    /// refused).
    pub fn blame(&self, dir: &str, path: &str, cancel: &CancelToken) -> Result<Vec<BlameRange>, AppError> {
        crate::paths::check_relative(path)?;
        let c = Command::new(OpKind::Read, Some(dir), &["blame", "--porcelain"])
            .max_output(64 << 20)
            .paths(&[path]);
        parse_blame(&self.run(&c, cancel)?.stdout_text()).map_err(AppError::internal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_commit_is_described_once() {
        let (a, zero) = ("a".repeat(40), "0".repeat(40));
        let out = format!(
            "{a} 1 1 2\nauthor Ana Doe\nauthor-mail <ana@example.com>\nauthor-time 1700000000\n\
             summary Start\nfilename f.txt\n\tauthor of nothing\n{a} 2 2\n\t\n\
             {zero} 3 3 1\nauthor Not Committed Yet\nauthor-time 1800000000\nsummary Version of f.txt\nfilename f.txt\n\tnew\n\
             {a} 3 4 1\nfilename f.txt\n\tend\n"
        );
        let ranges = parse_blame(&out).unwrap();
        let shown: Vec<_> = ranges
            .iter()
            .map(|r| (r.start, r.lines, r.author.as_str(), r.subject.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                (1, 2, "Ana Doe", "Start"),
                (3, 1, "", ""),
                (4, 1, "Ana Doe", "Start")
            ]
        );
        assert_eq!((ranges[1].hash.as_str(), ranges[1].author_time), ("", 0));
        assert_eq!(ranges[2].author_time, 1_700_000_000);
        assert!(parse_blame("author x\n").is_err());
        assert_eq!(parse_blame("").unwrap(), []);
    }
}
