//! Every checked-in ground truth is valid, converts to a valid graph, and
//! scores itself perfectly. The private Virgil truth is checked too when
//! `ROSETTA_PRIVATE_TRUTH` points at it.

use rosetta_check::{eval, truth};
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn truth_files() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(fixtures()).unwrap() {
        let dir = e.unwrap().path();
        if dir.join("truth.toml").exists() {
            out.push(dir.join("truth.toml"));
        }
        if let Ok(rd) = std::fs::read_dir(dir.join("truths")) {
            out.extend(rd.map(|e| e.unwrap().path()));
        }
    }
    out.sort();
    out
}

fn check_one(path: &Path) {
    let t = truth::load(path).unwrap_or_else(|e| {
        panic!(
            "{}",
            e.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        )
    });
    let g = truth::to_graph(&t.value, Some(&t.value.meta.repo));
    if let Err(errs) = g.validate() {
        panic!("{}: {errs:?}", path.display());
    }
    if t.value.meta.workspace.is_some() {
        return; // per-repo truths with stubs are scored after merging
    }
    let s = eval::score(&g, &t.value, None);
    assert_eq!(s.edge_precision.value(), 1.0, "{}: {s}", path.display());
    assert_eq!(s.edge_recall.value(), 1.0, "{}: {s}", path.display());
    assert!(s.missing_nodes.is_empty(), "{}: {s}", path.display());
    let empty = eval::score(&rosetta_ir::Graph::default(), &t.value, None);
    assert_eq!(empty.edge_recall.hit, 0);
}

#[test]
fn public_fixture_truths_are_valid_and_self_consistent() {
    let files = truth_files();
    assert!(
        files.len() >= 4,
        "expected the public fixtures, found {files:?}"
    );
    for f in files {
        check_one(&f);
    }
}

#[test]
fn private_truth_when_available() {
    if let Ok(p) = std::env::var("ROSETTA_PRIVATE_TRUTH") {
        check_one(Path::new(&p));
    }
}

#[test]
fn walkthrough_markers_fail_validation() {
    let src =
        "[meta]\nrepo = \"x\"\n\n[[node]]\nid = \"a\"\nkind = \"service\"\nconf = \"check\"\n";
    let t = rosetta_overlay::parse_str::<truth::Truth>(Path::new("t.toml"), src.into()).unwrap();
    let errs: Vec<String> = truth::validate(&t)
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        errs,
        vec!["t.toml:5:6: node `a` is still marked conf = \"check\""]
    );
}

#[test]
fn layers_can_be_scored_separately() {
    let src = r#"
[meta]
repo = "x"
layers = { delivery = "CI" }

[[node]]
id = "api"
kind = "service"

[[node]]
id = "ci"
kind = "external"
layer = "delivery"

[[edge]]
from = "ci"
to = "api"
kind = "deploys_to"
layer = "delivery"
"#;
    let t = rosetta_overlay::parse_str::<truth::Truth>(Path::new("t.toml"), src.into()).unwrap();
    let g = truth::to_graph(&t.value, None);
    let default_only = std::collections::BTreeSet::new();
    let s = eval::score(&g, &t.value, Some(&default_only));
    assert_eq!(s.edge_recall.total, 0);
    assert_eq!(s.node_recall.values().map(|r| r.total).sum::<usize>(), 1);
}

#[test]
fn a_shared_binary_needs_role_evidence_and_a_phone_needs_the_right_target() {
    use rosetta_ir::{Edge, EdgeKind, Graph, Id, Kind, Node};
    let src = r#"
[meta]
repo = "sample"
[[node]]
id = "worker"
path = "service"
kind = "worker"
runtime_role = "worker"
[[node]]
id = "api"
path = "service"
kind = "service"
runtime_role = "api"
[[node]]
id = "phone"
kind = "frontend"
aliases = ["handheld"]
platforms = ["ios"]
[[edge]]
from = "phone"
kind = "calls"
to = "api"
[[edge]]
from = "worker"
kind = "calls"
to = "api"
"#;
    let mut t = rosetta_overlay::parse_str::<truth::Truth>(Path::new("t.toml"), src.into())
        .unwrap()
        .value;
    let id = |s: &str| Id::parse(s).unwrap();
    let mut g = Graph::default();
    let mut svc = Node::new(id("svc:server"), Kind::Service, "server");
    svc.path = Some("service".into());
    let mut phone = Node::new(id("svc:handheld"), Kind::Frontend, "handheld");
    phone.attrs.insert("platforms".into(), "desktop");
    g.nodes.extend([svc, phone]);
    g.edges.push(Edge::new(
        id("svc:server"),
        EdgeKind::Calls,
        id("svc:handheld"),
    ));
    let score = eval::score(&g, &t, None);
    assert_eq!(score.identities["svc:server"], "ambiguous");
    assert_eq!(score.identities["svc:handheld"], "phone by alias");
    assert_eq!(score.platform_recall["ios"].hit, 0);
    assert!(
        score
            .disputes
            .contains("phone unexpected platforms=desktop")
    );
    assert_eq!(score.missing_endpoints.len(), 2);
    t.nodes.reverse();
    g.nodes[0].attrs.insert("runtime_role".into(), "api");
    g.nodes[1].attrs.insert("platforms".into(), "ios");
    let score = eval::score(&g, &t, None);
    assert_eq!(score.role_recall["worker"].hit, 0);
    assert_eq!(score.role_recall["api"].hit, 1);
    assert_eq!(score.platform_recall["ios"].hit, 1);
    assert_eq!(score.missing_endpoints.len(), 1);
    assert!(score.reversed_edges.contains("api -calls-> phone"));
    assert_eq!(score.edge_precision.hit, 0);
    let curated = truth::to_graph(&t, None);
    let score = eval::score(&curated, &t, None);
    assert!(score.disputes.is_empty());
    assert_eq!(score.edge_recall.hit, 2);
}
