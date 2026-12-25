//! The files of a space: one for each computer, that only it writes.

use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use nexora_core::{AppError, ErrorCode, Id};
use serde::{Deserialize, Serialize};

use crate::key::Key;
use crate::merge::Record;

/// The folder NEXORA makes in the one chosen.
const FOLDER: &str = "NEXORA";
const EXTENSION: &str = "nxsync";
/// Bytes of a file at most.
const MAX_FILE: u64 = 64 << 20;
/// Computers of a space at most.
const MAX_DEVICES: usize = 100;
/// Characters of the name of a computer at most.
const MAX_NAME: usize = 100;

/// A computer of a space.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Its identifier in the space.
    pub id: String,
    /// Its name.
    pub name: String,
    /// When it last wrote something, Unix milliseconds.
    pub at: i64,
}

#[derive(Deserialize, Serialize)]
struct Content<R> {
    name: String,
    at: i64,
    records: Vec<R>,
}

/// What the others wrote.
#[derive(Debug, Default)]
pub(crate) struct Others {
    pub devices: Vec<Device>,
    pub records: Vec<Record>,
    /// Files that cannot be read with this key.
    pub closed: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Folder(PathBuf);

fn failed(e: &std::io::Error) -> AppError {
    AppError::new(ErrorCode::SyncFolder).with_cause(e.kind().to_string())
}

fn file_name(device: &str) -> String {
    format!("{device}.{EXTENSION}")
}

/// The computer a file is of. Those a sync service adds beside
/// (`… (conflict).nxsync`) are nobody's.
fn device_of(path: &Path) -> Option<String> {
    let id = path
        .file_name()?
        .to_str()?
        .strip_suffix(EXTENSION)?
        .strip_suffix('.')?;
    Id::parse(id).ok().filter(|parsed| parsed.as_str() == id)?;
    Some(id.to_string())
}

impl Folder {
    pub(crate) fn new(chosen: &str) -> Self {
        Self(Path::new(chosen).join(FOLDER))
    }

    /// The files, by computer.
    fn files(&self) -> Result<Vec<(String, PathBuf)>, AppError> {
        let entries = match fs::read_dir(&self.0) {
            Ok(entries) => entries,
            // Nobody wrote yet; the folder that holds it must be there.
            Err(e) if e.kind() == ErrorKind::NotFound && self.0.parent().is_some_and(Path::is_dir) => {
                return Ok(Vec::new());
            }
            Err(e) => return Err(failed(&e)),
        };
        let mut files = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| failed(&e))?;
            // A link could lead anywhere.
            if entry.file_type().is_ok_and(|t| t.is_file())
                && let Some(device) = device_of(&entry.path())
            {
                files.push((device, entry.path()));
            }
        }
        files.sort();
        files.truncate(MAX_DEVICES);
        Ok(files)
    }

    /// What the computers other than `me` wrote.
    pub(crate) fn read(&self, key: &Key, me: &str) -> Result<Others, AppError> {
        let mut others = Others::default();
        for (device, path) in self.files()?.into_iter().filter(|(d, _)| d != me) {
            let mut bytes = Vec::new();
            let read = fs::File::open(&path).and_then(|f| f.take(MAX_FILE + 1).read_to_end(&mut bytes));
            match read {
                Ok(size) if size as u64 <= MAX_FILE => {}
                Ok(_) => {
                    others.closed += 1;
                    continue;
                }
                // Being replaced: read the next time.
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Err(e) => return Err(failed(&e)),
            }
            let content = key
                .open(&file_name(&device), &bytes)
                .and_then(|plain| serde_json::from_slice::<Content<Record>>(&plain).ok());
            let Some(content) = content else {
                others.closed += 1;
                continue;
            };
            others.devices.push(Device {
                id: device,
                name: content
                    .name
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(MAX_NAME)
                    .collect(),
                at: content.at,
            });
            others.records.extend(content.records);
        }
        Ok(others)
    }

    /// Writes what this computer knows, in place of what it wrote before.
    pub(crate) fn write(&self, key: &Key, me: &Device, records: &[&Record]) -> Result<(), AppError> {
        let content = Content {
            name: me.name.clone(),
            at: me.at,
            records: records.to_vec(),
        };
        let plain = serde_json::to_vec(&content).map_err(AppError::internal)?;
        let name = file_name(&me.id);
        let sealed = key.seal(&name, &plain)?;
        if sealed.len() as u64 > MAX_FILE {
            return Err(AppError::new(ErrorCode::SyncTooLarge));
        }
        fs::create_dir_all(&self.0).map_err(|e| failed(&e))?;
        // Never seen half written, by the others or by what carries it.
        let part = self.0.join(format!("{}.part", me.id));
        let written = fs::File::create(&part)
            .and_then(|mut f| f.write_all(&sealed).and_then(|()| f.sync_all()))
            .and_then(|()| fs::rename(&part, self.0.join(&name)));
        written.map_err(|e| {
            let _ = fs::remove_file(&part);
            failed(&e)
        })
    }

    /// Whether the file of a computer is there.
    pub(crate) fn has(&self, device: &str) -> bool {
        self.0.join(file_name(device)).is_file()
    }

    /// Removes the file of a computer.
    pub(crate) fn forget(&self, device: &str) -> Result<(), AppError> {
        let id = Id::parse(device)?;
        match fs::remove_file(self.0.join(file_name(id.as_str()))) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(failed(&e)),
            _ => Ok(()),
        }
    }
}
