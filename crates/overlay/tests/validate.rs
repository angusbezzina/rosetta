//! E1.4 acceptance: valid overlays load; invalid ones fail with
//! `file:line:column` messages.

use rosetta_ir::{Edge, EdgeKind, Graph, Id, Kind, Node};
use std::path::{Path, PathBuf};

fn valid_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/valid")
}

/// Copy the valid overlay to a temp dir, apply `edit` to one file, and return
/// the error messages with the temp prefix stripped.
fn errors_after(file: &str, edit: impl FnOnce(String) -> String) -> Vec<String> {
    let tmp = tempfile::tempdir().unwrap();
    copy_dir(&valid_dir(), tmp.path());
    let p = tmp.path().join(file);
    let src = std::fs::read_to_string(&p).unwrap_or_default();
    std::fs::write(&p, edit(src)).unwrap();
    let errs = rosetta_overlay::load(tmp.path()).expect_err("overlay should be invalid");
    let prefix = format!("{}/", tmp.path().display());
    errs.iter()
        .map(|d| d.to_string().replace(&prefix, ""))
        .collect()
}

fn copy_dir(from: &Path, to: &Path) {
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.path().is_dir() {
            std::fs::create_dir_all(&dest).unwrap();
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

#[test]
fn valid_overlay_loads() {
    let o = rosetta_overlay::load(&valid_dir()).unwrap_or_else(|e| {
        panic!(
            "{}",
            e.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        )
    });
    assert_eq!(o.atlas.value.product.name, "Acme");
    assert_eq!(o.domains.len(), 1);
    assert_eq!(o.domains[0].value.whys.len(), 2);
    assert_eq!(o.tours[0].value.steps.len(), 3);
    assert_eq!(o.glossary.as_ref().unwrap().value.terms.len(), 2);
    assert_eq!(o.domain_of().get("ext:stripe"), Some(&"billing"));
}

#[test]
fn syntax_errors_have_lines() {
    let errs = errors_after("domains/billing.toml", |s| {
        s.replace("name = \"Billing\"", "name = Billing")
    });
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].starts_with("domains/billing.toml:2:"), "{errs:?}");
}

#[test]
fn unknown_fields_are_rejected_with_lines() {
    let errs = errors_after("tours/first-payment.toml", |s| {
        s.replace("title = \"Checkout\"", "titel = \"Checkout\"")
    });
    assert!(
        errs[0].starts_with("tours/first-payment.toml:10:"),
        "{errs:?}"
    );
    assert!(errs[0].contains("unknown field `titel`"), "{errs:?}");
}

#[test]
fn bad_ids_point_at_the_value() {
    let errs = errors_after("domains/billing.toml", |s| {
        s.replace("\"store:portal-db\"]", "\"portal-db\"]")
    });
    assert!(
        errs.iter()
            .any(|e| e.starts_with("domains/billing.toml:4:") && e.contains("no `family:` prefix")),
        "{errs:?}"
    );
}

#[test]
fn whys_must_target_members() {
    let errs = errors_after("domains/billing.toml", |s| {
        s.replacen("target = \"ext:stripe\"", "target = \"ext:resend\"", 1)
    });
    assert_eq!(
        errs,
        vec![
            "domains/billing.toml:7:10: why target `ext:resend` is not a member of domain `billing`"
        ]
    );
}

#[test]
fn a_part_belongs_to_one_domain() {
    let errs = errors_after("domains/support.toml", |_| {
        "id = \"support\"\nname = \"Support\"\nmembers = [\"ext:stripe\"]\n".into()
    });
    assert_eq!(
        errs,
        vec![
            "domains/support.toml:3:12: `ext:stripe` already belongs to domain `billing`; a part belongs to one domain"
        ]
    );
}

#[test]
fn file_name_must_match_id() {
    let errs = errors_after("tours/first-payment.toml", |s| {
        s.replace("id = \"first-payment\"", "id = \"first-pay\"")
    });
    assert_eq!(
        errs,
        vec![
            "tours/first-payment.toml:1:6: id `first-pay` must match the file name `first-payment.toml`"
        ]
    );
}

#[test]
fn glossary_duplicates_are_caught() {
    let errs = errors_after("glossary.toml", |s| {
        s + "\n[[term]]\nterm = \"tenant cell\"\ndefinition = \"dup\"\n"
    });
    assert_eq!(
        errs,
        vec!["glossary.toml:13:8: `tenant cell` is already defined by term `Cell`"]
    );
}

#[test]
fn missing_atlas_is_reported() {
    let errs = errors_after("atlas.toml", |_| String::new());
    assert!(errs[0].starts_with("atlas.toml:"), "{errs:?}");
    assert!(errs[0].contains("missing field `product`"), "{errs:?}");
}

#[test]
fn references_are_checked_against_the_graph() {
    let o = rosetta_overlay::load(&valid_dir()).unwrap();
    let mut g = Graph::default();
    for (id, kind) in [
        ("svc:portal", Kind::Service),
        ("ext:stripe", Kind::External),
        ("actor:member", Kind::Actor),
        ("svc:legacy-admin", Kind::Service),
    ] {
        g.nodes.push(Node::new(Id::parse(id).unwrap(), kind, id));
    }
    g.edges.push(Edge::new(
        Id::parse("ext:stripe").unwrap(),
        EdgeKind::Calls,
        Id::parse("svc:portal").unwrap(),
    ));
    let errs: Vec<String> = o
        .check_against(&g)
        .iter()
        .map(|d| {
            d.to_string()
                .replace(&format!("{}/", valid_dir().display()), "")
        })
        .collect();
    assert_eq!(
        errs,
        vec![
            "domains/billing.toml:4:40: `store:portal-db` is not a part of the current graph (renamed or removed?)"
        ]
    );
}

#[test]
fn tours_require_earlier_sources_and_flow_kinds() {
    let errors = errors_after("tours/first-payment.toml", |mut s| {
        s.push_str("via = { from = \"svc:future\", kind = \"runs_on\" }\ncondition = \" \"\n");
        s
    });
    for expected in ["earlier stop", "flow connection", "cannot be empty"] {
        assert!(errors.iter().any(|e| e.contains(expected)), "{errors:?}");
    }
}

#[test]
fn tour_handoffs_require_unique_sourced_flows() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/journeys");
    let overlay = rosetta_overlay::load(&dir.join(".rosetta")).unwrap();
    let mut graph: Graph =
        serde_json::from_slice(&std::fs::read(dir.join("graph.json")).unwrap()).unwrap();
    assert!(overlay.check_against(&graph).is_empty());
    let i = graph
        .edges
        .iter()
        .position(|e| e.from.as_str() == "svc:desktop" && e.kind == EdgeKind::Calls)
        .unwrap();
    let direct = graph.edges[i].clone();
    let missing = |g: &Graph| {
        assert!(
            overlay
                .check_against(g)
                .iter()
                .any(|e| e.to_string().contains("svc:desktop calls svc:daemon"))
        );
    };
    graph.edges.push(direct.clone());
    missing(&graph);
    graph.edges.pop();
    graph.edges[i].from = direct.to.clone();
    graph.edges[i].to = direct.from.clone();
    missing(&graph);
    for basis in ["dependency", "import", "configuration"] {
        graph.edges[i] = direct.clone();
        graph.edges[i].attrs.insert("basis".into(), basis);
        graph.edges[i].provenance[0].by = Some("access".into());
        missing(&graph);
    }
    graph.edges[i] = direct;
    for by in ["manifests", "env"] {
        graph.edges[i].provenance[0].by = Some(by.into());
        missing(&graph);
    }
    graph.edges[i].provenance[0].by = None;
    graph.edges[i].provenance[0].source = rosetta_ir::Source::Agent;
    missing(&graph);
    graph.edges[i].provenance.clear();
    missing(&graph);
}
