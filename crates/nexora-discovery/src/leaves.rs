//! The folders a later scan need not list again.
//!
//! Creating a file or a folder, `.git` included, changes the modification
//! time of the folder it is created in, and of no other. An unchanged time
//! therefore says nothing of what is deeper: only a *leaf*, a folder with no
//! subfolder to walk, may be left out, when it held no result either.
//!
//! The time is asked for each folder: the one Windows gives while listing
//! the parent is a copy that it does not keep up to date.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use nexora_core::clock::unix_millis;
use nexora_core::pathguard;

/// Everything is listed again this often: a tool may copy a repository into
/// a folder and give it back its old time.
const FULL_EVERY: Duration = Duration::from_hours(7 * 24);
/// A folder changed this shortly before the scan may change again within
/// the same instant: it is not kept.
const SETTLED: Duration = Duration::from_secs(2);
/// Files not written for this long belong to folders no longer scanned.
const FORGET_AFTER: Duration = Duration::from_hours(60 * 24);
/// Leaves kept for one root (32 MiB).
const MAX_LEAVES: usize = 4 << 20;
/// First bytes of a file, with its version.
const MAGIC: &[u8; 8] = b"NXLEAF01";
const HEADER: usize = 24;
const EXTENSION: &str = "leaves";

fn hash_of(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// Whether the times of the folders of a file system can be trusted (FAT
/// does not change them).
pub(crate) fn keeps_times(file_system: &str) -> bool {
    !cfg!(windows) || ["ntfs", "refs"].contains(&file_system.to_ascii_lowercase().as_str())
}

/// The leaves of one root.
#[derive(Debug)]
pub(crate) struct Leaves {
    file: PathBuf,
    /// What the leaves depend on: root, options, exclusions.
    fingerprint: u64,
    /// Sorted; empty when every folder is listed.
    known: Vec<u64>,
    /// When everything was last listed, Unix milliseconds.
    listed_at: i64,
    started: SystemTime,
    found: Mutex<Vec<u64>>,
}

impl Leaves {
    /// The leaves of the root at `root`, kept in the folder `cache`;
    /// `reuse`: the ones of the last scan are left out of this one.
    pub fn open(cache: &Path, root: &str, depends_on: &str, reuse: bool, now: SystemTime) -> Self {
        let key = hash_of(pathguard::key(Path::new(root)));
        let fingerprint = hash_of((root, depends_on));
        let mut leaves = Self {
            file: cache.join(format!("{key:016x}.{EXTENSION}")),
            fingerprint,
            known: Vec::new(),
            listed_at: unix_millis(now),
            started: now,
            found: Mutex::new(Vec::new()),
        };
        if reuse
            && let Some((listed_at, known)) = std::fs::read(&leaves.file)
                .ok()
                .and_then(|bytes| parse(&bytes, fingerprint))
        {
            let age = leaves.listed_at - listed_at;
            if (0..i64::try_from(FULL_EVERY.as_millis()).unwrap_or(i64::MAX)).contains(&age) {
                (leaves.known, leaves.listed_at) = (known, listed_at);
            }
        }
        leaves
    }

    fn mark(&self, path: &Path, repos_only: bool) -> Option<u64> {
        let modified = std::fs::symlink_metadata(path).ok()?.modified().ok()?;
        (modified + SETTLED < self.started).then(|| hash_of((path, repos_only, modified)))
    }

    /// Whether the folder is a leaf unchanged since the last scan.
    pub fn is_unchanged(&self, path: &Path, repos_only: bool) -> bool {
        if self.known.is_empty() {
            return false;
        }
        let Some(mark) = self.mark(path, repos_only) else {
            return false;
        };
        let unchanged = self.known.binary_search(&mark).is_ok();
        if unchanged {
            self.keep(mark);
        }
        unchanged
    }

    /// Keeps a folder just listed: no subfolder to walk, no result.
    pub fn add(&self, path: &Path, repos_only: bool) {
        // Read after the listing: a change made meanwhile is more recent
        // than the start of the scan, and the folder is not kept.
        if let Some(mark) = self.mark(path, repos_only) {
            self.keep(mark);
        }
    }

    fn keep(&self, mark: u64) {
        let mut found = self.found.lock().unwrap_or_else(PoisonError::into_inner);
        if found.len() < MAX_LEAVES {
            found.push(mark);
        }
    }

    /// Writes the leaves of a finished scan for the next one.
    pub fn save(self) -> std::io::Result<()> {
        let mut found = self.found.into_inner().unwrap_or_else(PoisonError::into_inner);
        found.sort_unstable();
        found.dedup();
        let mut bytes = Vec::with_capacity(HEADER + found.len() * 8);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&self.fingerprint.to_le_bytes());
        bytes.extend_from_slice(&self.listed_at.to_le_bytes());
        for mark in found {
            bytes.extend_from_slice(&mark.to_le_bytes());
        }
        let folder = self.file.parent().unwrap_or(Path::new(""));
        std::fs::create_dir_all(folder)?;
        let draft = self.file.with_extension("new");
        std::fs::write(&draft, bytes)?;
        std::fs::rename(&draft, &self.file)?;
        forget_old(folder, self.started);
        Ok(())
    }
}

/// The time and the leaves of a file written with the same `fingerprint`.
fn parse(bytes: &[u8], fingerprint: u64) -> Option<(i64, Vec<u64>)> {
    let (header, marks) = bytes.split_at_checked(HEADER)?;
    let (marks, rest) = marks.as_chunks::<8>();
    let number = |at: usize| Some(u64::from_le_bytes(header.get(at..at + 8)?.try_into().ok()?));
    if &header[..8] != MAGIC || number(8)? != fingerprint || !rest.is_empty() {
        return None;
    }
    let marks: Vec<u64> = marks.iter().map(|m| u64::from_le_bytes(*m)).collect();
    marks.is_sorted().then_some((number(16)?.cast_signed(), marks))
}

fn forget_old(folder: &Path, now: SystemTime) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        let ours = path.extension().is_some_and(|e| e == EXTENSION);
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|at| now.duration_since(at).is_ok_and(|age| age > FORGET_AFTER));
        if ours && old {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scan that starts well after the folders of the test were made.
    fn later() -> SystemTime {
        SystemTime::now() + Duration::from_mins(1)
    }

    #[test]
    fn a_leaf_is_known_until_it_changes() {
        let dir = tempfile::tempdir().unwrap();
        let (cache, leaf) = (dir.path().join("cache"), dir.path().join("leaf"));
        std::fs::create_dir(&leaf).unwrap();
        let open = |depends_on, reuse, now| Leaves::open(&cache, "root", depends_on, reuse, now);
        let first = open("a", true, later());
        assert!(!first.is_unchanged(&leaf, false));
        first.add(&leaf, false);
        first.save().unwrap();

        assert!(open("a", true, later()).is_unchanged(&leaf, false));
        assert!(
            !open("a", true, later()).is_unchanged(&leaf, true),
            "in a project"
        );
        assert!(
            !open("b", true, later()).is_unchanged(&leaf, false),
            "other rules"
        );
        assert!(
            !open("a", false, later()).is_unchanged(&leaf, false),
            "asked in full"
        );
        let week = later() + FULL_EVERY;
        assert!(!open("a", true, week).is_unchanged(&leaf, false), "too old");

        std::thread::sleep(Duration::from_millis(20));
        std::fs::create_dir(leaf.join(".git")).unwrap();
        assert!(!open("a", true, later()).is_unchanged(&leaf, false));
    }

    #[test]
    fn a_folder_that_just_changed_is_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let leaves = Leaves::open(dir.path(), "root", "", true, SystemTime::now());
        leaves.add(dir.path(), false);
        assert!(leaves.found.lock().unwrap().is_empty());
    }

    #[test]
    fn a_damaged_file_is_not_read() {
        let mut bytes = MAGIC.to_vec();
        for n in [7_u64, 5, 1, 2] {
            bytes.extend_from_slice(&n.to_le_bytes());
        }
        assert_eq!(parse(&bytes, 7), Some((5, vec![1, 2])));
        assert_eq!(parse(&bytes, 8), None);
        assert_eq!(parse(&bytes[..30], 7), None);
        assert_eq!(parse(b"", 7), None);
    }
}
