//! Shared helpers for extractor integration tests.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

/// Every fixture repo: `fixtures/<name>/repo` and `fixtures/<name>/repos/<repo>`,
/// with a display name.
pub fn fixture_repos() -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(fixtures())
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    dirs.sort();
    for d in dirs {
        let name = d.file_name().unwrap().to_string_lossy().to_string();
        if d.join("repo").is_dir() {
            out.push((name.clone(), d.join("repo")));
        }
        if let Ok(rd) = std::fs::read_dir(d.join("repos")) {
            let mut repos: Vec<PathBuf> = rd.map(|e| e.unwrap().path()).collect();
            repos.sort();
            for r in repos {
                out.push((
                    format!("{name}/{}", r.file_name().unwrap().to_string_lossy()),
                    r,
                ));
            }
        }
    }
    out
}
