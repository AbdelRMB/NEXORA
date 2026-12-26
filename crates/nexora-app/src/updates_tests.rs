//! Tests of the update service against a local server.

#![allow(clippy::unwrap_used, reason = "tests")]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;

use nexora_platform::paths::AppPaths;
use nexora_updates::manifest::{Installer, Installers, Notes, SecretKey};

use super::*;

fn key() -> SecretKey {
    SecretKey::from_bytes(&[5; 32])
}

/// Serves fixed files over plain HTTP on the loopback.
fn serve(files: HashMap<String, Vec<u8>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let path = line
                .split_whitespace()
                .nth(1)
                .unwrap_or("/")
                .trim_start_matches('/')
                .to_string();
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).unwrap_or(0) == 0 || header.trim().is_empty() {
                    break;
                }
            }
            let (status, body) = match files.get(&path) {
                Some(body) => ("200 OK", body.as_slice()),
                None => ("404 Not Found", &[][..]),
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body);
        }
    });
    url
}

fn installer(file: &str, data: &[u8]) -> Installer {
    Installer {
        file: file.into(),
        size: data.len() as u64,
        sha256: {
            let tmp = tempfile::NamedTempFile::new().unwrap();
            std::fs::write(tmp.path(), data).unwrap();
            server::sha256_file(tmp.path()).unwrap()
        },
    }
}

fn manifest_of(version: &str, data: &[u8]) -> Vec<u8> {
    let release = Release {
        version: version.into(),
        channel: Channel::Stable,
        date: "2026-12-18".into(),
        notes: Notes::default(),
        installers: Installers {
            machine: installer(&format!("nexora-{version}-x64-setup.exe"), data),
            user: installer(&format!("nexora-{version}-x64-user-setup.exe"), data),
        },
    };
    manifest::sign(&release, &key()).unwrap().into_bytes()
}

struct Env {
    _root: tempfile::TempDir,
    services: crate::startup::Services,
}

fn env() -> Env {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().to_string_lossy().into_owned();
    let paths = AppPaths::resolve(|k| (k == "NEXORA_DATA_DIR").then(|| dir.clone())).unwrap();
    let services = crate::startup::start(paths).unwrap();
    Env {
        _root: root,
        services,
    }
}

fn service(env: &Env, url: Option<&str>, scope: Option<Scope>) -> UpdateService {
    let s = &env.services;
    UpdateService::new(Deps {
        bus: s.bus.clone(),
        settings: s.settings.clone(),
        jobs: s.jobs.clone(),
        backups: s.backups(),
        dir: s.paths.cache.join("updates"),
        url: url.map(str::to_string),
        key: Some(key().public_key()),
        scope,
        store: false,
    })
}

#[test]
fn the_store_updates_its_own_copy() {
    let env = env();
    let s = &env.services;
    let updates = UpdateService::new(Deps {
        bus: s.bus.clone(),
        settings: s.settings.clone(),
        jobs: s.jobs.clone(),
        backups: s.backups(),
        dir: s.paths.cache.join("updates"),
        url: Some("https://updates.example.com".into()),
        key: Some(key().public_key()),
        scope: None,
        store: true,
    });
    assert_eq!(updates.status().state, UpdateState::Off(Off::Store));
    assert_eq!(
        updates.check().unwrap_err().code(),
        ErrorCode::UnsupportedPlatform
    );
}

#[test]
fn updates_are_off_without_server_or_installation() {
    let env = env();
    assert_eq!(
        service(&env, None, Some(Scope::User)).status().state,
        UpdateState::Off(Off::NotConfigured)
    );
    assert_eq!(
        service(&env, Some("http://example.com"), Some(Scope::User))
            .status()
            .state,
        UpdateState::Off(Off::NotConfigured)
    );
    let off = service(&env, Some("https://updates.example.com"), None);
    assert_eq!(off.status().state, UpdateState::Off(Off::NotInstalled));
    assert_eq!(off.check().unwrap_err().code(), ErrorCode::UnsupportedPlatform);
}

#[test]
fn a_newer_version_is_downloaded_and_ready() {
    let data = vec![42u8; 50_000];
    let manifest = manifest_of("99.0.0", &data);
    let url = serve(HashMap::from([
        ("latest.json".to_string(), manifest),
        ("nexora-99.0.0-x64-user-setup.exe".to_string(), data.clone()),
    ]));
    let env = env();
    let updates = service(&env, Some(&url), Some(Scope::User));
    updates.run_check(&|_, _| {}, &|| false).unwrap();
    let status = updates.status();
    assert_eq!(status.release().map(|r| r.version.as_str()), Some("99.0.0"));
    let UpdateState::Ready { installer, .. } = status.state else {
        panic!("not ready: {status:?}");
    };
    assert_eq!(std::fs::read(installer).unwrap(), data);
    assert!(status.checked_at.is_some());
}

#[test]
fn the_same_version_is_up_to_date() {
    let url = serve(HashMap::from([(
        "latest.json".to_string(),
        manifest_of(CURRENT, b"x"),
    )]));
    let env = env();
    let updates = service(&env, Some(&url), Some(Scope::Machine));
    updates.run_check(&|_, _| {}, &|| false).unwrap();
    assert_eq!(updates.status().state, UpdateState::UpToDate);
}

#[test]
fn a_forged_manifest_installs_nothing() {
    let forged = String::from_utf8(manifest_of("99.0.0", b"x"))
        .unwrap()
        .replace("99.0.0", "98.0.0");
    let url = serve(HashMap::from([("latest.json".to_string(), forged.into_bytes())]));
    let env = env();
    let updates = service(&env, Some(&url), Some(Scope::User));
    let err = updates.run_check(&|_, _| {}, &|| false).unwrap_err();
    assert_eq!(err.code(), ErrorCode::UpdateInvalid);
    assert!(updates.status().release().is_none());
}

#[test]
fn an_installer_changed_after_download_is_refused() {
    let data = vec![1u8; 10_000];
    let url = serve(HashMap::from([
        ("latest.json".to_string(), manifest_of("99.0.0", &data)),
        ("nexora-99.0.0-x64-user-setup.exe".to_string(), data),
    ]));
    let env = env();
    let updates = service(&env, Some(&url), Some(Scope::User));
    assert_eq!(updates.install().unwrap_err().code(), ErrorCode::Conflict);
    updates.run_check(&|_, _| {}, &|| false).unwrap();
    let UpdateState::Ready { installer, .. } = updates.status().state else {
        panic!("not ready");
    };
    std::fs::write(&installer, vec![2u8; 10_000]).unwrap();
    assert_eq!(updates.install().unwrap_err().code(), ErrorCode::UpdateInvalid);
    assert!(!installer.exists());
    assert!(Pending::take(updates.dir()).is_none());
}

#[test]
fn the_outcome_of_an_update_is_known_at_the_next_start() {
    let pending = |version: &str| Pending {
        version: version.into(),
        from: "0.1.0".into(),
    };
    assert_eq!(outcome(&pending("0.2.0"), "0.2.0").unwrap(), "0.2.0");
    let err = outcome(&pending("0.2.0"), "0.1.0").unwrap_err();
    assert_eq!(err.code(), ErrorCode::UpdateInstallFailed);
    let env = env();
    let updates = service(&env, None, None);
    assert!(updates.finished_update().is_none());
    pending(CURRENT).save(updates.dir()).unwrap();
    assert_eq!(updates.finished_update().unwrap().unwrap(), CURRENT);
    assert!(updates.finished_update().is_none());
}
