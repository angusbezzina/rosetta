//! Every fixture lays out validly and deterministically, with every
//! external on a dock and every actor and entry point on a gate (E5.3).

use rosetta_ir::Kind;
use rosetta_layout::{LayoutLock, Options, Slot, deployment, logical};
use std::path::{Path, PathBuf};

fn fixture_repos() -> Vec<(String, PathBuf)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut out = Vec::new();
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&root)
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
                let n = format!("{name}/{}", r.file_name().unwrap().to_string_lossy());
                out.push((n, r));
            }
        }
        if d.join(".rosetta").is_dir() {
            out.push((name, d));
        }
    }
    out
}

#[test]
fn fixtures_lay_out_deterministically() {
    let mut checked = 0;
    for (name, repo) in fixture_repos() {
        let g = rosetta_extract::extract_repo(&repo, None, &[])
            .unwrap()
            .graph;
        let o = Options::default();
        let l = logical(&g, &o, None);
        assert_eq!(l, logical(&g, &o, None), "{name}");
        let lock = LayoutLock::parse(&LayoutLock::of(&l).to_toml()).unwrap();
        assert_eq!(l, logical(&g, &o, Some(&lock)), "{name}");
        assert_eq!(l.parts.len(), g.nodes.len(), "{name}");
        for n in &g.nodes {
            let p = l.part(&n.id).unwrap();
            let want = match n.kind {
                _ if n.parent.is_some() => Slot::Inside,
                Kind::External => Slot::Dock,
                Kind::Actor | Kind::Entry => Slot::Gate,
                _ => Slot::Lot,
            };
            assert_eq!(p.slot, want, "{name}: {}", n.id);
        }
        let d = deployment(&g, &o);
        assert_eq!(d, deployment(&g, &o), "{name}");
        checked += 1;
    }
    assert!(checked >= 5, "found {checked} fixtures");
}
