//! `pathguard` against junctions: tested here because creating a junction
//! needs the Windows API, allowed only in this crate.

use nexora_core::ErrorCode;
use nexora_core::pathguard::Guard;

use crate::junction;

#[test]
fn guard_refuses_a_junction_escape() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.txt"), "x").unwrap();
    junction::create(&outside, &root.join("escape")).unwrap();

    let guard = Guard::new(&[root.to_string_lossy()]).unwrap();
    let through = root.join("escape").join("secret.txt");
    assert_eq!(
        guard.resolve(&through.to_string_lossy()).unwrap_err().code(),
        ErrorCode::PathOutsideRoot
    );
    assert_eq!(
        guard.join(&root, "escape/secret.txt").unwrap_err().code(),
        ErrorCode::PathOutsideRoot
    );
    assert_eq!(
        guard
            .resolve_new(&root.join("escape").join("new.txt").to_string_lossy())
            .unwrap_err()
            .code(),
        ErrorCode::PathOutsideRoot
    );
}

#[test]
fn guard_accepts_a_junction_inside_the_root() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    std::fs::create_dir_all(root.join("real")).unwrap();
    std::fs::write(root.join("real").join("a.txt"), "x").unwrap();
    junction::create(&root.join("real"), &root.join("alias")).unwrap();
    let guard = Guard::new(&[root.to_string_lossy()]).unwrap();
    let resolved = guard
        .resolve(&root.join("alias").join("a.txt").to_string_lossy())
        .unwrap();
    assert!(resolved.ends_with("real\\a.txt"), "{resolved:?}");
}
