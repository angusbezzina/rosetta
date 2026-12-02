//! E1.3 acceptance: IDs are identical across reruns and file moves.
//!
//! Every manifest in every fixture is identified twice in place, then again
//! after the fixture is copied with every directory relocated and renamed.
//! The sets of IDs must not change.

use rosetta_extract::identity::{MANIFESTS, identify};
use rosetta_ir::Family;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn manifests(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if p.is_dir() {
                if !matches!(name.as_str(), "node_modules" | "target" | ".git") {
                    stack.push(p);
                }
            } else if MANIFESTS.contains(&name.as_str()) {
                out.push(p);
            }
        }
    }
    out
}

fn ids(root: &Path) -> BTreeSet<String> {
    manifests(root)
        .iter()
        .map(|m| identify(Family::Svc, m).unwrap().id.to_string())
        .collect()
}

/// Copy `from` into `to`, moving every file one level deeper under a
/// renamed directory: `services/api/Dockerfile` becomes
/// `moved/x-services/api/Dockerfile`.
fn copy_relocated(from: &Path, to: &Path) {
    for m in walk(from) {
        let rel = m.strip_prefix(from).unwrap();
        let mut comps = rel.components();
        let first = comps
            .next()
            .unwrap()
            .as_os_str()
            .to_string_lossy()
            .to_string();
        let rest = comps.as_path();
        let mut dest = to.join("moved").join(format!("x-{first}"));
        if !rest.as_os_str().is_empty() {
            dest = dest.join(rest);
        }
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::copy(&m, &dest).unwrap();
    }
}

fn walk(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p)
            } else {
                out.push(p)
            }
        }
    }
    out
}

#[test]
fn ids_survive_reruns_and_moves_in_every_fixture() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut checked = 0;
    for e in std::fs::read_dir(&fixtures).unwrap() {
        let dir = e.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        let first = ids(&dir);
        assert_eq!(first, ids(&dir), "rerun changed IDs in {}", dir.display());
        let tmp = tempfile::tempdir().unwrap();
        copy_relocated(&dir, tmp.path());
        assert_eq!(
            first,
            ids(tmp.path()),
            "moving files changed IDs in {}",
            dir.display()
        );
        checked += first.len();
    }
    assert!(
        checked >= 10,
        "expected manifests in the fixtures, found {checked}"
    );
}

#[test]
fn content_hash_ids_survive_moves_too() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("one/Dockerfile");
    let b = tmp.path().join("deep/er/two/Dockerfile");
    std::fs::create_dir_all(a.parent().unwrap()).unwrap();
    std::fs::create_dir_all(b.parent().unwrap()).unwrap();
    std::fs::write(&a, "FROM node:22\nRUN npm ci\n").unwrap();
    std::fs::write(&b, "# moved\nFROM node:22\n\nRUN npm ci\n").unwrap();
    let ia = identify(Family::Svc, &a).unwrap();
    let ib = identify(Family::Svc, &b).unwrap();
    assert!(ia.id.is_content_hash());
    assert_eq!(ia.id, ib.id);
}
