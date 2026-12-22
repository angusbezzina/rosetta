//! E3.1/E3.2 acceptance: extraction plus linking, scored against each
//! fixture's ground truth before any curation.
//!
//! - Identity: every truth part is found, and none twice.
//! - Edges: precision at least 90% and recall at least 70%, delivery layer
//!   included (three-repo: default layer, see rosetta-l31). Every edge the
//!   linker adds is inferred and carries a confidence.

mod common;

use rosetta_check::{eval, truth};
use rosetta_extract::{Record, extract_repo};
use rosetta_ir::{Graph, Source};
use std::collections::BTreeSet;

fn score(truth_path: &std::path::Path, g: &Graph, delivery: bool) -> eval::Score {
    let t = truth::load(truth_path).unwrap_or_else(|e| panic!("{e:?}"));
    let layers: BTreeSet<String> = if delivery {
        ["delivery".to_string()].into()
    } else {
        BTreeSet::new()
    };
    eval::score(g, &t.value, Some(&layers))
}

fn check(name: &str, g: &Graph, s: &eval::Score) {
    g.validate().unwrap_or_else(|e| panic!("{name}: {e:?}"));
    // E3.6: every part lands in a domain without config.
    for n in &g.nodes {
        assert!(n.domain.is_some(), "{name}: {} has no domain", n.id);
    }
    assert!(
        s.missing_nodes.is_empty(),
        "{name}: missing {:?}",
        s.missing_nodes
    );
    assert!(s.disputes.is_empty(), "{name}: {:?}", s.disputes);
    for r in s.platform_recall.values().chain(s.role_recall.values()) {
        assert_eq!(r.hit, r.total, "{name}: {s}");
    }
    assert!(
        s.edge_precision.value() >= 0.9,
        "{name}: precision {s}\nextra: {:?}",
        s.extra_edges
    );
    assert!(
        s.edge_recall.value() >= 0.7,
        "{name}: recall {s}\nmissing: {:?}",
        s.missing_edges
    );
    for e in &g.edges {
        let by_linker = e
            .provenance
            .iter()
            .any(|p| p.by.as_deref() == Some("linker"));
        if by_linker {
            assert!(
                e.provenance
                    .iter()
                    .filter(|p| p.by.as_deref() == Some("linker"))
                    .all(|p| p.source == Source::Inferred && p.confidence.is_some()),
                "{name}: linker edge {} -{}-> {} is not inferred with a confidence",
                e.from,
                e.kind,
                e.to
            );
        }
    }
}

#[test]
fn single_repo_fixtures_link_into_their_truth() {
    for f in [
        "small-product",
        "terraform-heavy",
        "microservices",
        "shipped",
        "multiplatform",
        "robot-arm",
    ] {
        let dir = common::fixtures().join(f);
        let x = extract_repo(&dir.join("repo"), None, &[]).unwrap();
        let s = score(&dir.join("truth.toml"), &x.graph, true);
        if f == "multiplatform" {
            assert_eq!(s.platform_recall.len(), 6);
            assert_eq!(s.role_recall.len(), 3);
            assert_eq!((s.edge_recall.hit, s.edge_recall.total), (5, 5));
            assert_eq!(s.edge_precision.total, 5);
            assert!(!x.to_json().contains("CANARY_DO_NOT_EXPORT"));
            assert!(x.graph.nodes.iter().all(|n| !n.provenance.is_empty()));
        }
        check(f, &x.graph, &s);
    }
}

#[test]
fn three_repo_links_across_repos_after_the_merge() {
    let dir = common::fixtures().join("three-repo");
    let mut graphs = Vec::new();
    let mut records: Vec<Record> = Vec::new();
    for r in ["web", "api", "jobs"] {
        let x = extract_repo(&dir.join("repos").join(r), Some(r.into()), &[]).unwrap();
        graphs.push((r.to_string(), x.graph));
        records.extend(x.records);
    }
    let mut m = rosetta_link::merge(&graphs);
    rosetta_link::link(&mut m.graph, &mut records);
    rosetta_link::assign_domains(&mut m.graph, &records, None, "inkwell");
    // The Backstage system groups the product's services.
    for p in ["svc:api", "svc:send-worker", "store:send-queue"] {
        let n = m.graph.nodes.iter().find(|n| n.id.as_str() == p).unwrap();
        assert_eq!(n.domain.as_deref(), Some("inkwell"), "{p}");
    }
    // Default layer only: the three-repo truth leaves out the Terraform
    // delivery node the other truths draw (rosetta-l31).
    let s = score(&dir.join("truth.toml"), &m.graph, false);
    // The jobs worker consumes a queue the api repo defines.
    assert!(
        !s.missing_edges
            .iter()
            .any(|e| e == "send-worker -consumes-> send-queue"),
        "{s}"
    );
    check("three-repo", &m.graph, &s);

    // Linking again changes nothing.
    let before = m.graph.to_json();
    rosetta_link::link(&mut m.graph, &mut records);
    assert_eq!(before, m.graph.to_json());
}

#[test]
fn deprecated_and_local_only_parts_are_not_drawn() {
    let ms = extract_repo(&common::fixtures().join("microservices/repo"), None, &[]).unwrap();
    for p in ["src/loadgenerator", "src/recommendations"] {
        assert!(
            !ms.graph.nodes.iter().any(|n| n.path.as_deref() == Some(p)),
            "{p} is drawn"
        );
    }
    let tf = extract_repo(&common::fixtures().join("terraform-heavy/repo"), None, &[]).unwrap();
    let ids: Vec<&str> = tf.graph.nodes.iter().map(|n| n.id.as_str()).collect();
    for gone in [
        "store:postgres",
        "store:redis",
        "svc:localstack",
        "svc:parcelbeam-api",
    ] {
        assert!(!ids.contains(&gone), "{gone} in {ids:?}");
    }
    let db = tf
        .graph
        .nodes
        .iter()
        .find(|n| n.id.as_str() == "store:db")
        .unwrap();
    assert_eq!(
        db.aliases.iter().map(|a| a.as_str()).collect::<Vec<_>>(),
        ["store:postgres"]
    );
}

/// rosetta-8be.4.8: without compose to bridge them, the ECS service a CI
/// job deploys still joins the code that job builds (`deploy-build`).
#[test]
fn a_deploy_job_joins_the_service_to_the_code_it_builds() {
    fn copy(from: &std::path::Path, to: &std::path::Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            let p = e.path();
            if p.is_dir() {
                copy(&p, &to.join(e.file_name()));
            } else {
                std::fs::copy(&p, to.join(e.file_name())).unwrap();
            }
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("parcelbeam");
    copy(&common::fixtures().join("terraform-heavy/repo"), &repo);
    std::fs::remove_file(repo.join("docker-compose.yml")).unwrap();
    std::fs::write(
        repo.join("services/api/fly.toml"),
        "app = \"parcelbeam-api\"\n",
    )
    .unwrap();
    let x = rosetta_extract::extract_repo(&repo, None, &[]).unwrap();
    let api = x
        .graph
        .nodes
        .iter()
        .find(|n| n.id.as_str() == "svc:api")
        .unwrap();
    assert!(
        api.aliases
            .iter()
            .any(|a| a.as_str() == "svc:parcelbeam-api"),
        "{:?}",
        api.aliases
    );
    assert_eq!(api.path.as_deref(), Some("services/api"));
    assert!(
        x.records.iter().any(|r| r.name == "deploy-build"),
        "the join is recorded"
    );
}

/// E14: a product nothing hosts still has parts, and says where each is
/// released.
#[test]
fn shipped_parts_name_their_release_channels() {
    let dir = common::fixtures().join("shipped");
    let x = extract_repo(&dir.join("repo"), None, &[]).unwrap();
    let released: Vec<String> = x
        .graph
        .edges
        .iter()
        .filter(|e| e.kind == rosetta_ir::EdgeKind::ShipsTo)
        .map(|e| format!("{} -> {}", e.from, e.to))
        .collect();
    assert_eq!(
        released,
        [
            "pkg:burnish-sdk -> channel:npm",
            "svc:burnish -> channel:crates-io",
            "svc:burnish -> channel:github-releases",
            "svc:burnish-mobile -> channel:app-stores",
        ]
    );
    assert!(x.graph.variants.iter().all(|e| e.is_channel()));
    let served = x
        .graph
        .edges
        .iter()
        .find(|e| e.from.as_str() == "svc:burnish-dashboard" && e.to.as_str() == "svc:burnish")
        .expect("the dashboard is served by the CLI");
    assert_eq!(served.label.as_deref(), Some("served by"));
}
