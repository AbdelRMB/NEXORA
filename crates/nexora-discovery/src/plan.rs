//! The folders a scan walks, in order.

use std::fmt::Write as _;
use std::path::Path;

use nexora_core::{AppError, ErrorCode, pathguard};
use nexora_platform::system::{Volume, VolumeKind};

use crate::exclusions::{Matcher, Rule, RuleSource};
use crate::types::{Mode, Options};

/// A volume known to discovery: what the system reports now, merged with
/// what the database remembers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VolumeState {
    /// Identifier (database).
    pub id: String,
    /// What the system reports.
    pub volume: Volume,
    /// `None` when unknown.
    pub ssd: Option<bool>,
    /// Scanned by a full-computer scan.
    pub included: bool,
    /// Mounted and readable now.
    pub present: bool,
    /// When a scan last walked the whole volume (Unix milliseconds, 0 if
    /// never).
    pub last_scanned_at: i64,
}

/// One folder of a scan plan.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Root {
    /// Folder.
    pub path: String,
    /// Empty for a folder outside every known volume.
    pub volume_id: String,
    /// Path keys of folders scanned as their own root in the same run (the
    /// user profile on the system volume), and of the volumes mounted in a
    /// folder of this one.
    pub skip: Vec<String>,
    /// Workers.
    pub concurrency: usize,
    /// On a network drive: each folder read has a timeout.
    pub network: bool,
    /// The times of its folders tell whether they changed.
    pub times: bool,
}

/// The ordered folders a scan walks. Roots sharing a volume are walked one
/// after the other, volumes in parallel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// What the scan covers.
    pub mode: Mode,
    /// The roots.
    pub roots: Vec<Root>,
}

impl Plan {
    /// Identifies the plan and the exclusions it was built with (16 hex
    /// digits, FNV-1a: stable across versions and runs).
    #[must_use]
    pub fn hash(&self, rules: &[Rule]) -> String {
        let mut text = String::new();
        let _ = writeln!(text, "{}", self.mode.as_str());
        for r in &self.roots {
            let _ = writeln!(text, "{} {:?}", r.path, r.skip);
        }
        for r in rules {
            let _ = writeln!(text, "{} {}", r.kind.as_str(), r.pattern);
        }
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in text.bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        format!("{h:016x}")
    }
}

/// What a plan is built from.
#[derive(Debug)]
pub struct PlanInput<'a> {
    /// Settings.
    pub options: &'a Options,
    /// Known volumes.
    pub volumes: &'a [VolumeState],
    /// Chosen folders, for [`Mode::SelectedRoots`] (and the targets of
    /// [`Mode::Targeted`]).
    pub selected: &'a [String],
    /// Home folder of the user, scanned first.
    pub profile: &'a str,
    /// Exclusions.
    pub matcher: &'a Matcher,
}

/// The folders to walk.
///
/// Full computer: every present and included volume; the user profile is
/// scanned first, as its own root, because it holds most projects.
/// Selected folders: the chosen folders, without the ones inside another
/// chosen folder, a system folder or an exclusion added by the user.
///
/// # Errors
///
/// `DISCOVERY_NO_ROOTS` when nothing is left to scan.
pub fn build_plan(input: &PlanInput<'_>) -> Result<Plan, AppError> {
    let mut roots = match input.options.mode {
        Mode::FullComputer => full_computer_roots(input),
        Mode::SelectedRoots | Mode::Targeted => selected_roots(input),
    };
    if roots.is_empty() {
        return Err(AppError::new(ErrorCode::DiscoveryNoRoots));
    }
    for root in &mut roots {
        let volume = input.volumes.iter().find(|v| v.id == root.volume_id);
        root.concurrency = concurrency_for(input.options.concurrency, volume);
        root.network = volume.is_some_and(|v| v.volume.kind == VolumeKind::Network);
        root.times =
            !root.network && volume.is_some_and(|v| crate::leaves::keeps_times(&v.volume.file_system));
    }
    Ok(Plan {
        mode: input.options.mode,
        roots,
    })
}

fn full_computer_roots(input: &PlanInput<'_>) -> Vec<Root> {
    let profile = pathguard::clean(input.profile).ok();
    let profile_key = profile.as_deref().map(pathguard::key);
    let mut profile_root = None;
    let (mut system, mut others) = (Vec::new(), Vec::new());
    for v in input.volumes.iter().filter(|v| v.present && v.included) {
        let mut root = Root {
            path: v.volume.root.display().to_string(),
            volume_id: v.id.clone(),
            ..Root::default()
        };
        if let (Some(profile), Some(key)) = (&profile, &profile_key)
            && pathguard::within(&v.volume.root, profile)
        {
            if input.matcher.explain(&profile.display().to_string()).is_none() {
                profile_root = Some(Root {
                    path: profile.display().to_string(),
                    volume_id: v.id.clone(),
                    ..Root::default()
                });
                root.skip = vec![key.clone()];
            }
            system.push(root);
            continue;
        }
        others.push(root);
    }
    let mut roots: Vec<Root> = profile_root.into_iter().chain(others).chain(system).collect();
    // A volume mounted in a folder is never walked as a part of another.
    for v in input.volumes {
        let key = pathguard::key(&v.volume.root);
        for root in &mut roots {
            let own = pathguard::key(Path::new(&root.path));
            if own != key && pathguard::within(Path::new(&own), Path::new(&key)) {
                root.skip.push(key.clone());
            }
        }
    }
    roots
}

fn selected_roots(input: &PlanInput<'_>) -> Vec<Root> {
    let mut entries: Vec<(String, String)> = input
        .selected
        .iter()
        .filter_map(|p| pathguard::clean(p).ok())
        // A folder chosen by the user is scanned even inside a default
        // exclusion (caches); system folders and the user's own exclusions
        // still win.
        .filter(|clean| {
            input
                .matcher
                .explain(&clean.display().to_string())
                .is_none_or(|rule| rule.source == RuleSource::Default)
        })
        .map(|clean| (clean.display().to_string(), pathguard::key(&clean)))
        .collect();
    // Shortest first, so that a parent comes before its children.
    entries.sort_by_key(|(_, key)| key.len());
    let mut kept: Vec<(String, String)> = Vec::new();
    for entry in entries {
        if !kept
            .iter()
            .any(|(_, k)| pathguard::within(Path::new(k), Path::new(&entry.1)))
        {
            kept.push(entry);
        }
    }
    let mut roots: Vec<Root> = kept
        .into_iter()
        .map(|(path, key)| Root {
            path,
            volume_id: volume_id_for(input.volumes, &key),
            ..Root::default()
        })
        .collect();
    roots.sort_by(|a, b| a.volume_id.cmp(&b.volume_id));
    roots
}

/// The volume holding the folder with `key`, preferring the deepest mount
/// point.
pub(crate) fn volume_id_for(volumes: &[VolumeState], key: &str) -> String {
    volumes
        .iter()
        .map(|v| (v, pathguard::key(&v.volume.root)))
        .filter(|(_, vk)| pathguard::within(Path::new(vk), Path::new(key)))
        .max_by_key(|(_, vk)| vk.len())
        .map_or_else(String::new, |(v, _)| v.id.clone())
}

/// Workers of a volume: several on an SSD, one on a hard disk (parallel
/// reads make it seek), two otherwise.
fn concurrency_for(setting: usize, volume: Option<&VolumeState>) -> usize {
    if setting > 0 {
        return setting;
    }
    match volume.and_then(|v| v.ssd) {
        Some(false) => 1,
        Some(true) => {
            let cpus = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
            (cpus / 2).clamp(2, 4)
        }
        None => 2,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::exclusions::RuleKind;

    fn volume(id: &str, root: &str, ssd: Option<bool>) -> VolumeState {
        VolumeState {
            id: id.into(),
            volume: Volume {
                root: PathBuf::from(root),
                kind: VolumeKind::Fixed,
                file_system: "NTFS".into(),
                label: String::new(),
                serial: 1,
                total: 0,
                free: 0,
                ready: true,
            },
            ssd,
            included: true,
            present: true,
            last_scanned_at: 0,
        }
    }

    fn root(p: &str) -> String {
        if cfg!(windows) {
            format!("C:{}", p.replace('/', "\\"))
        } else {
            p.to_string()
        }
    }

    #[test]
    fn the_profile_is_scanned_first_and_skipped_on_its_volume() {
        let sys = if cfg!(windows) { "C:\\" } else { "/" };
        let other = if cfg!(windows) { "D:\\" } else { "/mnt/d" };
        let volumes = [volume("c", sys, Some(true)), volume("d", other, Some(false))];
        let options = Options::default();
        let matcher = Matcher::new(&[]);
        let profile = root("/Users/me");
        let plan = build_plan(&PlanInput {
            options: &options,
            volumes: &volumes,
            selected: &[],
            profile: &profile,
            matcher: &matcher,
        })
        .unwrap();
        let paths: Vec<_> = plan.roots.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, [profile.as_str(), other, sys]);
        assert_eq!(plan.roots[2].skip, [pathguard::key(Path::new(&profile))]);
        assert_eq!(plan.roots[1].concurrency, 1);
        assert!(plan.roots[0].concurrency >= 2);
    }

    #[test]
    fn a_volume_mounted_in_a_folder_is_walked_once() {
        let (sys, data) = if cfg!(windows) {
            ("C:\\", "C:\\mnt\\data\\")
        } else {
            ("/", "/mnt/data")
        };
        let volumes = [volume("c", sys, Some(true)), volume("d", data, None)];
        let options = Options::default();
        let matcher = Matcher::new(&[]);
        let plan = build_plan(&PlanInput {
            options: &options,
            volumes: &volumes,
            selected: &[],
            profile: "",
            matcher: &matcher,
        })
        .unwrap();
        assert_eq!(plan.roots.len(), 2);
        let of = |id: &str| plan.roots.iter().find(|r| r.volume_id == id).unwrap();
        assert_eq!(of("c").skip, [pathguard::key(Path::new(data))]);
        assert_eq!(of("d").skip, Vec::<String>::new());
        let inside = pathguard::key(&Path::new(data).join("app"));
        assert_eq!(volume_id_for(&volumes, &inside), "d");
    }

    #[test]
    fn selected_folders_drop_children_and_user_exclusions() {
        let options = Options {
            mode: Mode::SelectedRoots,
            ..Options::default()
        };
        let excluded = Rule::new(RuleKind::Path, root("/secret"), RuleSource::User);
        let matcher = Matcher::new(&[excluded]);
        let selected = [
            root("/code/app"),
            root("/code"),
            root("/secret/x"),
            root("/node_modules"),
        ];
        let plan = build_plan(&PlanInput {
            options: &options,
            volumes: &[],
            selected: &selected,
            profile: "",
            matcher: &matcher,
        })
        .unwrap();
        let paths: Vec<_> = plan.roots.iter().map(|r| r.path.clone()).collect();
        assert_eq!(paths, [root("/code"), root("/node_modules")]);
        let empty = build_plan(&PlanInput {
            options: &options,
            volumes: &[],
            selected: &[],
            profile: "",
            matcher: &matcher,
        });
        assert_eq!(empty.unwrap_err().code(), ErrorCode::DiscoveryNoRoots);
    }

    #[test]
    fn the_hash_follows_the_plan_and_the_rules() {
        let plan = Plan {
            mode: Mode::FullComputer,
            roots: vec![Root {
                path: "C:\\".into(),
                ..Root::default()
            }],
        };
        let a = plan.hash(&[]);
        assert_eq!(a.len(), 16);
        assert_eq!(a, plan.hash(&[]));
        assert_ne!(a, plan.hash(&[Rule::new(RuleKind::Name, "x", RuleSource::User)]));
    }
}
