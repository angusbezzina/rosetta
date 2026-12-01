//! E2.2 acceptance: every compose service in the fixtures is found, and
//! services built from repo code carry their code root.

mod common;

use rosetta_extract::extractors::{compose::Compose, dockerfile::Dockerfile};
use rosetta_extract::{Context, Extractor};

#[test]
fn all_compose_services_found_with_code_roots() {
    let mut checked = 0;
    for (name, root) in common::fixture_repos() {
        let cx = Context::scan(&root, None, &[]).unwrap();
        let f = Compose.extract(&cx).unwrap();
        for rel in cx
            .files
            .all()
            .iter()
            .filter(|p| rosetta_extract::extractors::compose::is_compose_file(p))
        {
            let doc: serde_yaml_ng::Value =
                serde_yaml_ng::from_str(&cx.files.read(rel).unwrap()).unwrap();
            for (svc, def) in doc["services"].as_mapping().unwrap() {
                let svc = svc.as_str().unwrap();
                let node = f
                    .graph
                    .nodes
                    .iter()
                    .find(|n| n.name == svc)
                    .unwrap_or_else(|| panic!("{name}: compose service `{svc}` not found"));
                if def.get("build").is_some() {
                    let path = node
                        .path
                        .as_deref()
                        .unwrap_or_else(|| panic!("{name}: `{svc}` has no code root"));
                    assert!(
                        root.join(path).join("Dockerfile").exists(),
                        "{name}: `{svc}` code root {path} has no Dockerfile"
                    );
                }
                checked += 1;
            }
        }
    }
    assert!(checked >= 5, "only {checked} compose services in fixtures");
}

#[test]
fn every_fixture_dockerfile_is_a_container() {
    for (name, root) in common::fixture_repos() {
        let cx = Context::scan(&root, None, &[]).unwrap();
        let f = Dockerfile.extract(&cx).unwrap();
        let dockerfiles = cx
            .files
            .all()
            .iter()
            .filter(|p| p.ends_with("Dockerfile"))
            .count();
        assert_eq!(f.graph.nodes.len(), dockerfiles, "{name}");
        assert!(f.graph.nodes.iter().all(|n| n.path.is_some()));
    }
}

#[test]
fn terraform_heavy_api_links_to_its_code() {
    let root = common::fixtures().join("terraform-heavy/repo");
    let cx = Context::scan(&root, None, &[]).unwrap();
    let f = Compose.extract(&cx).unwrap();
    let api = f.graph.nodes.iter().find(|n| n.name == "api").unwrap();
    assert_eq!(api.path.as_deref(), Some("services/api"));
    assert_eq!(api.attrs["scope"], "local");
}
