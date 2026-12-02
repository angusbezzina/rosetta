//! E2.13: canary secrets planted in the fixtures (see fixtures/CANARIES.md)
//! never appear in any output. Fails on any leak.

mod common;

const CANARY: &str = "ROSETTA-CANARY";

#[test]
fn canaries_are_planted() {
    // Guard against the suite passing because the canaries were removed.
    let planted = [
        "small-product/repo/.env.local",
        "terraform-heavy/repo/infra/envs/staging/terraform.tfstate",
        "microservices/repo/k8s/secrets.yaml",
        "hygiene/repo/charts/notes/values.yaml",
        "hygiene/repo/openapi.yaml",
        "hygiene/repo/.github/workflows/deploy.yml",
    ];
    for p in planted {
        let s = std::fs::read_to_string(common::fixtures().join(p)).unwrap();
        assert!(s.contains(CANARY), "{p} lost its canary");
    }
}

#[test]
fn no_canary_in_any_extraction_output() {
    for (name, root) in common::fixture_repos() {
        let x = rosetta_extract::extract_repo(&root, Some(name.clone()), &[]).unwrap();
        // Serialised output and debug output (which includes everything held in memory).
        for (what, text) in [("json", x.to_json()), ("debug", format!("{x:?}"))] {
            if let Some(at) = text.find(CANARY) {
                let start = at.saturating_sub(120);
                panic!(
                    "{name}: canary leaked into {what} output: …{}…",
                    &text[start..(at + 40).min(text.len())]
                );
            }
        }
    }
}

#[test]
fn secret_files_are_refused() {
    for (_, root) in common::fixture_repos() {
        let files = rosetta_extract::RepoFiles::scan(&root, &[]).unwrap();
        for p in files.all() {
            if rosetta_extract::files::is_secret_path(p) {
                assert!(files.read(p).is_err(), "{p} was readable");
            }
        }
    }
}
