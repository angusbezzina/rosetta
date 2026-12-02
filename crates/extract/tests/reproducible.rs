//! Reproducible builds (E4.1): the same inputs give byte-identical output,
//! however often and wherever they are extracted. File discovery order,
//! thread scheduling and the checkout's location must not leak into the
//! graph.

mod common;

use std::path::Path;

/// Copy a tree, creating files in reverse name order so directory listing
/// order differs from the original's on file systems that keep insertion
/// order.
fn copy_reversed(from: &Path, to: &Path) {
    let mut entries: Vec<_> = std::fs::read_dir(from)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    entries.reverse();
    std::fs::create_dir_all(to).unwrap();
    for p in entries {
        let dest = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy_reversed(&p, &dest);
        } else {
            std::fs::copy(&p, &dest).unwrap();
        }
    }
}

#[test]
fn every_fixture_extracts_byte_identically() {
    let mut checked = 0;
    for (name, repo) in common::fixture_repos() {
        let first = rosetta_extract::extract_repo(&repo, None, &[])
            .unwrap()
            .to_json();
        for _ in 0..3 {
            let again = rosetta_extract::extract_repo(&repo, None, &[])
                .unwrap()
                .to_json();
            assert!(first == again, "{name}: a rerun changed the output");
        }
        // Elsewhere on disk, under the same directory name.
        let tmp = tempfile::tempdir().unwrap();
        let copy = tmp.path().join("elsewhere").join(repo.file_name().unwrap());
        copy_reversed(&repo, &copy);
        let moved = rosetta_extract::extract_repo(&copy, None, &[])
            .unwrap()
            .to_json();
        assert!(
            first == moved,
            "{name}: another checkout changed the output"
        );
        checked += 1;
    }
    assert!(checked >= 5, "expected fixture repos, found {checked}");
}
