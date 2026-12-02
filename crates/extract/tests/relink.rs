//! E3.4 acceptance: renaming a fixture service keeps its why attached.

mod common;

use rosetta_extract::extract_repo;
use rosetta_overlay::relink::relink;
use std::path::Path;

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let p = e.path();
        let dest = to.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &dest);
        } else {
            std::fs::copy(&p, &dest).unwrap();
        }
    }
}

#[test]
fn a_renamed_service_keeps_its_why() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("mealplot");
    copy_dir(&common::fixtures().join("small-product/repo"), &repo);
    let overlay = repo.join(".rosetta");
    // Start from an overlay of our own, not the fixture's.
    let _ = std::fs::remove_dir_all(&overlay);
    std::fs::create_dir_all(overlay.join("domains")).unwrap();
    std::fs::write(
        overlay.join("atlas.toml"),
        "[product]\nname = \"Mealplot\"\n",
    )
    .unwrap();
    std::fs::write(
        overlay.join("domains/planning.toml"),
        r#"id = "planning"
name = "Planning"
members = ["svc:mealplot", "ext:stripe"]

[[why]]
target = "svc:mealplot"  # the app people use
text = "One Next.js app keeps the team small."
by = "owner"
date = 2026-12-01
"#,
    )
    .unwrap();

    // First run: nothing to relink; the lock records the fingerprints.
    let g = extract_repo(&repo, None, &[]).unwrap().graph;
    let o = rosetta_overlay::load(&overlay).unwrap();
    let r = relink(&overlay, &o, &g, true).unwrap();
    assert!(r.relinked.is_empty() && r.orphans.is_empty(), "{r:?}");
    assert!(overlay.join("parts.lock.toml").is_file());
    // The overlay's domain wins over the derived one.
    let app = g
        .nodes
        .iter()
        .find(|n| n.id.as_str() == "svc:mealplot")
        .unwrap();
    assert_eq!(app.domain.as_deref(), Some("planning"));

    // Rename the app.
    let pkg = repo.join("package.json");
    let src = std::fs::read_to_string(&pkg).unwrap();
    std::fs::write(
        &pkg,
        src.replace("\"name\": \"mealplot\"", "\"name\": \"mealplot-app\""),
    )
    .unwrap();
    let g = extract_repo(&repo, None, &[]).unwrap().graph;
    assert!(g.nodes.iter().any(|n| n.id.as_str() == "svc:mealplot-app"));
    let o = rosetta_overlay::load(&overlay).unwrap();
    assert_eq!(o.check_against(&g).len(), 1, "the member is orphaned");

    let r = relink(&overlay, &o, &g, true).unwrap();
    assert_eq!(r.relinked.len(), 1, "{r:?}");
    assert_eq!(r.relinked[0].to, "svc:mealplot-app");
    assert!(r.orphans.is_empty());
    let o = rosetta_overlay::load(&overlay).unwrap();
    assert!(o.check_against(&g).is_empty());
    let why = &o.domains[0].value.whys[0];
    assert_eq!(why.target.get_ref(), "svc:mealplot-app");
    let text = std::fs::read_to_string(overlay.join("domains/planning.toml")).unwrap();
    assert!(text.contains("target = \"svc:mealplot-app\"  # the app people use"));
}

#[test]
fn a_removed_service_is_an_orphan() {
    let tmp = tempfile::tempdir().unwrap();
    let overlay = tmp.path().join(".rosetta");
    std::fs::create_dir_all(overlay.join("tours")).unwrap();
    std::fs::write(overlay.join("atlas.toml"), "[product]\nname = \"X\"\n").unwrap();
    std::fs::write(
        overlay.join("tours/intro.toml"),
        "id = \"intro\"\ntitle = \"Intro\"\n\n[[step]]\ntarget = \"svc:gone\"\ntext = \"Was here.\"\n",
    )
    .unwrap();
    let o = rosetta_overlay::load(&overlay).unwrap();
    let r = relink(&overlay, &o, &rosetta_ir::Graph::default(), false).unwrap();
    assert_eq!(r.orphans.len(), 1);
    assert_eq!(r.orphans[0].id, "svc:gone");
    assert!(
        r.orphans[0].at.to_string().contains("intro.toml:5:"),
        "{}",
        r.orphans[0].at
    );
}
