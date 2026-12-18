#![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests")]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use nexora_core::ErrorCode;

use crate::install::{Pending, Scope, clean, scope_of};
use crate::is_newer;
use crate::manifest::{self, Channel, Installer, Installers, Notes, PublicKey, Release, SecretKey};
use crate::server::{self, Server, valid_url};

fn key() -> SecretKey {
    SecretKey::from_bytes(&[7; 32])
}

fn installer(file: &str, data: &[u8]) -> Installer {
    use sha2::{Digest, Sha256};
    Installer {
        file: file.into(),
        size: data.len() as u64,
        sha256: hex::encode(Sha256::digest(data)),
    }
}

fn release(data: &[u8]) -> Release {
    Release {
        version: "1.2.0".into(),
        channel: Channel::Stable,
        date: "2026-12-18".into(),
        notes: Notes {
            en: "Faster".into(),
            fr: "Plus rapide".into(),
        },
        installers: Installers {
            machine: installer("nexora-1.2.0-x64-setup.exe", data),
            user: installer("nexora-1.2.0-x64-user-setup.exe", data),
        },
    }
}

#[test]
fn a_signed_manifest_opens_with_its_key() {
    let text = manifest::sign(&release(b"x"), &key()).unwrap();
    let opened = manifest::open(text.as_bytes(), &key().public_key()).unwrap();
    assert_eq!(opened, release(b"x"));
    assert_eq!(opened.notes.get("fr-FR"), "Plus rapide");
    assert_eq!(opened.notes.get("de"), "Faster");
}

#[test]
fn a_changed_payload_is_refused() {
    let text = manifest::sign(&release(b"x"), &key()).unwrap();
    let forged = text.replace("1.2.0", "9.9.9");
    let err = manifest::open(forged.as_bytes(), &key().public_key()).unwrap_err();
    assert_eq!(err.code(), ErrorCode::UpdateInvalid);
    assert_eq!(err.params().get("reason").map(String::as_str), Some("signature"));
}

#[test]
fn another_key_is_refused() {
    let text = manifest::sign(&release(b"x"), &SecretKey::from_bytes(&[9; 32])).unwrap();
    let err = manifest::open(text.as_bytes(), &key().public_key()).unwrap_err();
    assert_eq!(err.code(), ErrorCode::UpdateInvalid);
}

#[test]
fn keys_round_trip_through_hex() {
    let public = key().public_key();
    assert_eq!(PublicKey::from_hex(&public.to_hex()).unwrap(), public);
    assert_eq!(SecretKey::from_hex(&key().to_hex()).unwrap().public_key(), public);
    assert!(PublicKey::from_hex("zz").is_err());
}

#[test]
fn a_manifest_pointing_elsewhere_is_refused() {
    for file in [
        "../nexora.exe",
        "C:\\nexora.exe",
        "https://evil/x.exe",
        "a/b.exe",
        "nexora.msi",
        ".exe",
        "..x.exe",
    ] {
        let mut r = release(b"x");
        r.installers.user.file = file.into();
        assert!(manifest::sign(&r, &key()).is_err(), "{file}");
    }
    assert!(manifest::valid_file_name("nexora-1.2.0-beta.1-x64-setup.exe"));
}

#[test]
fn versions_compare_semantically() {
    assert!(is_newer("0.10.0", "0.9.0"));
    assert!(is_newer("1.0.0", "1.0.0-beta.2"));
    assert!(!is_newer("1.0.0-beta.2", "1.0.0"));
    assert!(!is_newer("1.0.0", "1.0.0"));
    assert!(!is_newer("garbage", "1.0.0"));
}

#[test]
fn only_https_or_localhost_is_a_server() {
    assert!(valid_url("https://updates.example.com"));
    assert!(valid_url("https://updates.example.com/nexora/"));
    assert!(valid_url("http://127.0.0.1:8080"));
    assert!(valid_url("http://localhost/x"));
    assert!(!valid_url("http://updates.example.com"));
    assert!(!valid_url("http://localhost.evil.com"));
    assert!(!valid_url("https://user:pass@example.com"));
    assert!(!valid_url("file:///C:/x"));
    assert!(Server::new("http://example.com").is_err());
}

#[test]
fn only_an_installed_copy_updates_itself() {
    let tmp = tempfile::tempdir().unwrap();
    let local = tmp.path().join("Local");
    let user_dir = local.join("Programs").join("NEXORA");
    let machine_dir = tmp.path().join("Program Files").join("NEXORA");
    let dev_dir = tmp.path().join("target");
    for dir in [&user_dir, &machine_dir, &dev_dir] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(user_dir.join("uninstall.exe"), b"").unwrap();
    std::fs::write(machine_dir.join("uninstall.exe"), b"").unwrap();
    let exe = |d: &std::path::Path| d.join("nexora.exe");
    assert_eq!(scope_of(&exe(&user_dir), Some(&local)), Some(Scope::User));
    assert_eq!(scope_of(&exe(&machine_dir), Some(&local)), Some(Scope::Machine));
    assert_eq!(scope_of(&exe(&dev_dir), Some(&local)), None);
}

#[test]
fn the_pending_update_is_read_once() {
    let tmp = tempfile::tempdir().unwrap();
    let pending = Pending {
        version: "1.2.0".into(),
        from: "1.1.0".into(),
    };
    pending.save(tmp.path()).unwrap();
    assert_eq!(Pending::take(tmp.path()), Some(pending));
    assert_eq!(Pending::take(tmp.path()), None);
}

/// A small HTTP server of fixed files that honours `Range`. `cut` stops
/// the first answer after this many bytes, as a lost connection would.
fn serve(files: HashMap<String, Vec<u8>>, cut: Option<usize>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let log = Arc::new(Mutex::new(Vec::new()));
    let seen = log.clone();
    std::thread::spawn(move || {
        let mut cut = cut;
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
            let mut range = 0usize;
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).unwrap_or(0) == 0 || header.trim().is_empty() {
                    break;
                }
                if let Some(v) = header.to_ascii_lowercase().strip_prefix("range: bytes=") {
                    range = v.trim().trim_end_matches('-').parse().unwrap_or(0);
                }
            }
            seen.lock().unwrap().push(format!("{path} {range}"));
            let Some(body) = files.get(&path) else {
                let _ = stream
                    .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                continue;
            };
            let part = &body[range.min(body.len())..];
            let status = if range > 0 {
                "206 Partial Content"
            } else {
                "200 OK"
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                part.len()
            );
            let _ = stream.write_all(head.as_bytes());
            match cut.take() {
                Some(n) => {
                    let _ = stream.write_all(&part[..n.min(part.len())]);
                    let _ = stream.shutdown(std::net::Shutdown::Both);
                }
                None => {
                    let _ = stream.write_all(part);
                }
            }
        }
    });
    (url, log)
}

#[test]
fn an_update_is_found_downloaded_and_checked() {
    let data: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    let rel = release(&data);
    let files = HashMap::from([
        (
            "latest.json".to_string(),
            manifest::sign(&rel, &key()).unwrap().into_bytes(),
        ),
        (rel.installers.user.file.clone(), data.clone()),
    ]);
    let (url, _) = serve(files, None);
    let server = Server::new(&url).unwrap();
    let opened = manifest::open(
        &server.manifest(Channel::Stable).unwrap().unwrap(),
        &key().public_key(),
    )
    .unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let mut last = 0;
    let path = server
        .download(
            &opened.installers.user,
            tmp.path(),
            &mut |done, _| last = done,
            &|| false,
        )
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), data);
    assert_eq!(last, data.len() as u64);
    // Nothing published on this channel: no update, not an error.
    assert_eq!(server.manifest(Channel::Beta).unwrap(), None);
}

#[test]
fn an_interrupted_download_resumes() {
    let data: Vec<u8> = (0..200_000u32).map(|i| (i % 97) as u8).collect();
    let inst = installer("nexora-2.0.0-x64-setup.exe", &data);
    let (url, log) = serve(HashMap::from([(inst.file.clone(), data.clone())]), Some(70_000));
    let server = Server::new(&url).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let first = server.download(&inst, tmp.path(), &mut |_, _| {}, &|| false);
    assert!(first.is_err());
    let path = server
        .download(&inst, tmp.path(), &mut |_, _| {}, &|| false)
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), data);
    let log = log.lock().unwrap();
    assert!(log.iter().any(|l| l.ends_with(" 70000")), "{log:?}");
}

#[test]
fn a_tampered_installer_is_deleted() {
    let data = b"genuine installer".to_vec();
    let inst = installer("nexora-2.0.0-x64-setup.exe", &data);
    let (url, _) = serve(
        HashMap::from([(inst.file.clone(), b"evil installer!!!".to_vec())]),
        None,
    );
    let server = Server::new(&url).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let err = server
        .download(&inst, tmp.path(), &mut |_, _| {}, &|| false)
        .unwrap_err();
    assert_eq!(err.code(), ErrorCode::UpdateInvalid);
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
}

#[test]
fn a_larger_file_than_announced_is_refused() {
    let inst = installer("nexora-2.0.0-x64-setup.exe", b"short");
    let (url, _) = serve(HashMap::from([(inst.file.clone(), vec![1; 10_000])]), None);
    let tmp = tempfile::tempdir().unwrap();
    let err = Server::new(&url)
        .unwrap()
        .download(&inst, tmp.path(), &mut |_, _| {}, &|| false)
        .unwrap_err();
    assert_eq!(err.code(), ErrorCode::UpdateInvalid);
}

#[test]
fn a_cancelled_download_stops() {
    let data = vec![3; 500_000];
    let inst = installer("nexora-2.0.0-x64-setup.exe", &data);
    let (url, _) = serve(HashMap::from([(inst.file.clone(), data)]), None);
    let tmp = tempfile::tempdir().unwrap();
    let err = Server::new(&url)
        .unwrap()
        .download(&inst, tmp.path(), &mut |_, _| {}, &|| true)
        .unwrap_err();
    assert_eq!(err.code(), ErrorCode::Cancelled);
}

#[test]
fn old_installers_are_cleaned() {
    let tmp = tempfile::tempdir().unwrap();
    for name in ["a.exe", "b.exe.part", "pending.json"] {
        std::fs::write(tmp.path().join(name), b"x").unwrap();
    }
    let keep = tmp.path().join("a.exe");
    clean(tmp.path(), Some(&keep));
    let mut left: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["a.exe", "pending.json"]);
    assert!(server::sha256_file(&keep).is_ok());
}
