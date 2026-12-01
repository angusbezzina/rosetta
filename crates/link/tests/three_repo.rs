//! E1.5 acceptance: the three-repo fixture merges into one product graph.
//!
//! Each repo's graph comes from its ground truth (extractors arrive in E2);
//! merging them by global ID must give exactly the product's merged truth.

use rosetta_check::truth;
use rosetta_link::{merge, workspace};
use std::path::Path;

#[test]
fn three_repo_fixture_merges_into_the_product_graph() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/three-repo");
    let (ws, repos) =
        workspace::load(&dir.join(workspace::FILE_NAME)).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(repos.len(), 3);

    let graphs: Vec<(String, rosetta_ir::Graph)> = repos
        .iter()
        .map(|r| {
            let t = truth::load(&dir.join("truths").join(format!("{}.toml", r.name)))
                .unwrap_or_else(|e| panic!("{e:?}"));
            assert_eq!(
                t.value.meta.workspace.as_deref(),
                Some(ws.value.product.name.as_str())
            );
            (r.name.clone(), truth::to_graph(&t.value, Some(&r.name)))
        })
        .collect();
    let merged = merge(&graphs);
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    assert!(
        merged.unresolved_stubs.is_empty(),
        "{:?}",
        merged.unresolved_stubs
    );
    merged.graph.validate().unwrap();

    let expected = truth::load(&dir.join("truth.toml")).unwrap_or_else(|e| panic!("{e:?}"));
    let expected = truth::to_graph(&expected.value, None);
    let shape = |g: &rosetta_ir::Graph| {
        (
            g.nodes
                .iter()
                .map(|n| (n.id.to_string(), n.kind))
                .collect::<Vec<_>>(),
            g.edges
                .iter()
                .map(|e| (e.from.to_string(), e.kind, e.to.to_string()))
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(shape(&merged.graph), shape(&expected));
    // Every part knows its home repo.
    assert!(merged.graph.nodes.iter().all(|n| n.repo.is_some()));
}

#[test]
fn bad_workspace_files_fail_with_lines() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("a")).unwrap();
    let p = tmp.path().join(workspace::FILE_NAME);
    std::fs::write(&p, "[product]\nname = \"x\"\n\n[[repo]]\nname = \"a\"\npath = \"a\"\n\n[[repo]]\nname = \"a\"\npath = \"missing\"\n").unwrap();
    let errs: Vec<String> = workspace::load(&p)
        .unwrap_err()
        .iter()
        .map(|d| {
            d.to_string()
                .replace(&format!("{}/", tmp.path().display()), "")
        })
        .collect();
    assert_eq!(
        errs,
        vec![
            "rosetta.workspace.toml:9:8: repo `a` is listed twice",
            "rosetta.workspace.toml:10:8: repo path `missing` is not a directory",
        ]
    );
}
