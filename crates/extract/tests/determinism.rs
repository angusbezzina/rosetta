//! E2.1 acceptance: two runs on the same input produce byte-identical
//! output, and every finding carries provenance and file evidence.

mod common;

#[test]
fn two_runs_are_byte_identical_and_valid() {
    let repos = common::fixture_repos();
    assert!(repos.len() >= 6, "{repos:?}");
    for (name, root) in repos {
        let a = rosetta_extract::extract_repo(&root, Some(name.clone()), &[]).unwrap();
        let b = rosetta_extract::extract_repo(&root, Some(name.clone()), &[]).unwrap();
        assert_eq!(
            a.to_json(),
            b.to_json(),
            "{name}: output differs between runs"
        );
        if let Err(errs) = a.graph.validate() {
            panic!("{name}: invalid graph: {errs:?}");
        }
        for n in &a.graph.nodes {
            assert!(
                !n.provenance.is_empty(),
                "{name}: {} has no provenance",
                n.id
            );
            for p in &n.provenance {
                assert!(
                    p.by.is_some(),
                    "{name}: {} provenance without extractor",
                    n.id
                );
                assert!(!p.evidence.is_empty(), "{name}: {} has no evidence", n.id);
            }
        }
        for e in &a.graph.edges {
            assert!(
                e.provenance.iter().all(|p| !p.evidence.is_empty()),
                "{name}: edge {} -{}-> {} has no evidence",
                e.from,
                e.kind,
                e.to
            );
        }
    }
}
