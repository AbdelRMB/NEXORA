//! What a folder is: a repository (and its submodules), a bare repository,
//! or a project recognised by its marker files. Only small files are read,
//! never a cloud placeholder (reading it would download it).

use std::fs::{DirEntry, FileType};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use nexora_core::pathguard;
use nexora_git::config;
use nexora_git::remote_url::{self, Provider, Remote};
use nexora_platform::files::{self, FileAttributes};
use nexora_projects::Workspace;
use nexora_projects::markers::{self, Detection, Strength};
use nexora_projects::workspace::detect_workspace;
use sha2::{Digest, Sha256};

use crate::types::{Candidate, GitInfo, Kind, RemoteInfo};

const MAX_HEAD_SIZE: u64 = 4 << 10;
const MAX_GIT_FILE_SIZE: u64 = 4 << 10;
/// Bytes read from the reflog to find its first line.
const MAX_REFLOG_LINE: u64 = 4 << 10;
/// Submodules read from one `.gitmodules`.
const MAX_SUBMODULES: usize = 256;

/// A small file, unless its content is not stored locally. `None` when it
/// cannot be read or is longer than `limit`.
pub(crate) fn read_small(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let attributes = files::attributes(path).ok()?;
    if attributes.is_placeholder() {
        return None;
    }
    let mut data = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut data)
        .ok()?;
    (data.len() as u64 <= limit).then_some(data)
}

fn is_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

pub(crate) fn is_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// A path read from a Git file, relative to `base`, cleaned.
fn resolve_git_path(base: &Path, p: &str) -> PathBuf {
    let p = PathBuf::from(p.trim().replace('/', std::path::MAIN_SEPARATOR_STR));
    let joined = if p.is_absolute() { p } else { base.join(p) };
    pathguard::clean(&joined.display().to_string()).unwrap_or(joined)
}

/// The repository of `dir` from its `.git` entry (a folder, or a file
/// pointing to the Git folder).
pub(crate) fn detect_repository(dir: &Path, dot_git: FileType) -> Option<(GitInfo, Kind)> {
    let git_path = dir.join(".git");
    let mut info = GitInfo::default();
    let mut kind = Kind::Repository;
    if dot_git.is_dir() {
        let has_objects = is_dir(&git_path.join("objects")) || is_file(&git_path.join("commondir"));
        if !is_file(&git_path.join("HEAD")) || !has_objects {
            return None;
        }
        info.git_dir = git_path.display().to_string();
    } else if dot_git.is_file() {
        let data = read_small(&git_path, MAX_GIT_FILE_SIZE)?;
        let target = config::parse_git_file(&data)?;
        let git_dir = resolve_git_path(dir, &target);
        if !is_file(&git_dir.join("HEAD")) {
            return None;
        }
        kind = Kind::Submodule;
        if let Some(common) = read_small(&git_dir.join("commondir"), MAX_GIT_FILE_SIZE) {
            info.common_dir = resolve_git_path(&git_dir, &String::from_utf8_lossy(&common))
                .display()
                .to_string();
            kind = Kind::Worktree;
        }
        info.git_dir = git_dir.display().to_string();
    } else {
        return None;
    }
    read_git_metadata(&mut info);
    Some((info, kind))
}

/// A bare repository: `dir` holds `HEAD`, `objects/`, `refs/` and a
/// configuration with `core.bare = true`.
pub(crate) fn detect_bare(dir: &Path, entries: &[DirEntry]) -> Option<GitInfo> {
    let kind_of = |name: &str| {
        entries
            .iter()
            .find(|e| e.file_name() == name)
            .and_then(|e| e.file_type().ok())
    };
    let (head, objects, refs, cfg) = (
        kind_of("HEAD")?,
        kind_of("objects")?,
        kind_of("refs")?,
        kind_of("config")?,
    );
    if !head.is_file() || !objects.is_dir() || !refs.is_dir() || !cfg.is_file() {
        return None;
    }
    let data = read_small(&dir.join("config"), config::MAX_SIZE as u64)?;
    if !config::parse(&data).ok()?.is_bare() {
        return None;
    }
    let mut info = GitInfo {
        git_dir: dir.display().to_string(),
        ..GitInfo::default()
    };
    read_git_metadata(&mut info);
    Some(info)
}

fn common_dir(info: &GitInfo) -> &str {
    if info.common_dir.is_empty() {
        &info.git_dir
    } else {
        &info.common_dir
    }
}

/// The hash of the first line of the reflog of `HEAD`: the first commit or
/// the clone, with its date and author. Only the hash is kept, as the line
/// holds an email address.
fn origin_hash(git_dir: &Path) -> Option<String> {
    use std::fmt::Write;
    let path = git_dir.join("logs").join("HEAD");
    if files::attributes(&path).ok()?.is_placeholder() {
        return None;
    }
    let mut data = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_REFLOG_LINE)
        .read_to_end(&mut data)
        .ok()?;
    let line = data.split(|b| *b == b'\n').next().filter(|l| !l.is_empty())?;
    let hash = Sha256::digest(line);
    Some(hash.iter().fold(String::with_capacity(64), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    }))
}

/// Reads `HEAD` and the remotes. A missing or invalid file leaves the
/// fields empty: the repository is still listed.
fn read_git_metadata(info: &mut GitInfo) {
    if let Some(data) = read_small(&Path::new(&info.git_dir).join("HEAD"), MAX_HEAD_SIZE) {
        info.head = config::parse_head(&data).unwrap_or_default();
    }
    info.origin_hash = origin_hash(Path::new(&info.git_dir)).unwrap_or_default();
    let Some(data) = read_small(
        &Path::new(common_dir(info)).join("config"),
        config::MAX_SIZE as u64,
    ) else {
        return;
    };
    let Ok(c) = config::parse(&data) else {
        return;
    };
    info.includes = c.has_includes();
    let remotes = c.remotes();
    let primary = remotes.iter().position(|r| r.name == "origin").unwrap_or(0);
    info.remotes = remotes
        .iter()
        .enumerate()
        .map(|(i, r)| {
            remote_info(
                &r.name,
                &r.urls[0],
                r.push_urls.first().map(String::as_str),
                i == primary,
            )
        })
        .collect();
}

/// A remote with its URLs stripped of credentials.
pub(crate) fn remote_info(name: &str, fetch: &str, push: Option<&str>, primary: bool) -> RemoteInfo {
    let mut info = RemoteInfo {
        name: name.to_string(),
        primary,
        ..RemoteInfo::default()
    };
    match remote_url::parse(fetch) {
        Ok(parsed) => {
            info.fetch_url.clone_from(&parsed.sanitized);
            info.parsed = parsed;
        }
        Err(_) => {
            info.parsed = Remote {
                provider: Provider::Other,
                ..Remote::default()
            };
        }
    }
    if let Some(Ok(parsed)) = push.filter(|p| !p.is_empty()).map(remote_url::parse) {
        info.push_url = parsed.sanitized;
    }
    info
}

/// The latest modification of the files Git updates on every operation.
pub(crate) fn last_activity(info: &GitInfo) -> Option<SystemTime> {
    let git = Path::new(&info.git_dir);
    [
        git.join("HEAD"),
        git.join("index"),
        git.join("logs").join("HEAD"),
        Path::new(common_dir(info)).join("FETCH_HEAD"),
    ]
    .iter()
    .filter_map(|p| std::fs::symlink_metadata(p).and_then(|m| m.modified()).ok())
    .max()
}

/// Files that may declare a monorepo.
const WORKSPACE_FILES: &[&str] = &[
    "pnpm-workspace.yaml",
    "package.json",
    "go.work",
    "cargo.toml",
    "settings.gradle",
    "settings.gradle.kts",
];

/// The monorepo layout of `dir`, only when one of its files may declare
/// it.
pub(crate) fn workspace_of(dir: &Path, file_names: &[String]) -> Workspace {
    if file_names
        .iter()
        .any(|n| WORKSPACE_FILES.contains(&n.to_lowercase().as_str()))
    {
        detect_workspace(dir)
    } else {
        Workspace::default()
    }
}

/// The technologies of a folder from its file names, and the frameworks
/// listed in its `package.json`.
pub(crate) fn technologies(dir: &Path, files: &[&DirEntry]) -> Vec<Detection> {
    let names: Vec<String> = files
        .iter()
        .map(|f| f.file_name().to_string_lossy().into_owned())
        .collect();
    let mut detections = markers::detect(&names);
    let Some(manifest) = files.iter().find(|f| {
        f.file_name()
            .to_string_lossy()
            .eq_ignore_ascii_case("package.json")
    }) else {
        return detections;
    };
    let placeholder = manifest
        .metadata()
        .is_ok_and(|m| FileAttributes::from_metadata(&m).is_placeholder());
    if placeholder {
        return detections;
    }
    let file = manifest.file_name().to_string_lossy().into_owned();
    let Some(data) = read_small(&dir.join(&file), markers::MAX_MANIFEST_SIZE as u64) else {
        return detections;
    };
    for framework in markers::frameworks_from_package_json(&data) {
        if detections.iter().any(|d| d.technology == framework) {
            continue;
        }
        if let Some(technology) = known_framework(&framework) {
            detections.push(Detection {
                technology,
                file: file.clone(),
                strength: Strength::Weak,
            });
        }
    }
    detections
}

/// The static name of a framework of `package.json`.
fn known_framework(name: &str) -> Option<&'static str> {
    const FRAMEWORKS: &[&str] = &[
        "react",
        "vue",
        "svelte",
        "sveltekit",
        "angular",
        "nextjs",
        "nuxt",
        "vite",
        "electron",
        "tauri",
        "wails",
        "astro",
        "remix",
        "solid",
        "express",
        "nestjs",
    ];
    FRAMEWORKS.iter().copied().find(|f| *f == name)
}

/// The name shown for a folder: its last component, or the whole path for
/// a drive root.
pub(crate) fn folder_name(path: &Path) -> String {
    match path.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => path.display().to_string(),
    }
}

/// The checked-out submodules of the repository at `dir`, read from its
/// `.gitmodules` (a submodule never initialised has no `.git` and is
/// skipped). Paths leaving the repository are ignored.
pub(crate) fn submodules(dir: &Path) -> Vec<Candidate> {
    let Some(data) = read_small(&dir.join(".gitmodules"), config::MAX_SIZE as u64) else {
        return Vec::new();
    };
    let Ok(cfg) = config::parse(&data) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for name in cfg.subsections("submodule") {
        if out.len() >= MAX_SUBMODULES {
            break;
        }
        let Some(rel) = cfg.get("submodule", &name, "path").filter(|r| !r.is_empty()) else {
            continue;
        };
        if Path::new(rel).is_absolute() || rel.replace('\\', "/").contains("..") {
            continue;
        }
        let path = dir.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        let Ok(clean) = pathguard::clean(&path.display().to_string()) else {
            continue;
        };
        if !pathguard::within(dir, &clean) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&clean) else {
            continue;
        };
        let entries: Vec<DirEntry> = entries.flatten().collect();
        let Some(dot_git) = entries
            .iter()
            .find(|e| e.file_name() == ".git")
            .and_then(|e| e.file_type().ok())
        else {
            continue;
        };
        let Some((info, kind)) = detect_repository(&clean, dot_git) else {
            continue;
        };
        let files: Vec<&DirEntry> = entries
            .iter()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .collect();
        let names: Vec<String> = files
            .iter()
            .map(|f| f.file_name().to_string_lossy().into_owned())
            .collect();
        out.push(Candidate {
            name: folder_name(&clean),
            kind,
            last_activity: last_activity(&info),
            technologies: technologies(&clean, &files),
            workspace: workspace_of(&clean, &names),
            git: Some(info),
            path: clean.display().to_string(),
            volume_id: String::new(),
            parent: String::new(),
        });
    }
    out
}
