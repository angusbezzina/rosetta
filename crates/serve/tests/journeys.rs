//! The flow query and offline viewer consume the same step and relation IDs.
use rosetta_serve::{
    Bundle,
    assemble::{Options, assemble},
    query::{Ask, Atlas},
    redact,
};
use std::path::Path;

fn snapshot() -> Bundle {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/journeys");
    let g = serde_json::from_slice(&std::fs::read(root.join("graph.json")).unwrap()).unwrap();
    assemble(
        &root,
        g,
        &Options {
            today: "2026-12-18",
            redact: false,
            source: None,
        },
    )
    .unwrap()
}

#[test]
fn claims_round_trip_without_guessing_a_reverse_or_reporting_a_stale_success() {
    let b = snapshot();
    let mut copy: Bundle = serde_json::from_str(&b.to_json()).unwrap();
    assert_eq!(copy, b);
    let flow = |bundle: &Bundle| {
        Atlas::new(bundle)
            .answer(&Ask::Flow("clip".into()))
            .unwrap()
    };
    let steps = &flow(&copy)["steps"];
    assert_eq!(steps[1]["order"], "suggested");
    assert_eq!(steps[2]["connection"][0], "svc:clip calls svc:daemon");
    assert_eq!(steps[2]["provenance"][0]["evidence"][0]["file"], "spec.md");
    assert_eq!(steps[2]["condition"], "Paired and running");
    assert_eq!(steps[2]["outcome"], "Validated");
    copy.graph.edges.retain(|e| e.from.as_str() != "svc:clip");
    let step = &flow(&copy)["steps"][2];
    assert!(step["unresolved"].is_string());
    assert!(step["connection"].is_null() && step["outcome"].is_null() && step["text"].is_null());
}

#[test]
fn shared_captions_redact_every_branch_field() {
    let mut b = snapshot();
    let t = &mut b.tours[0];
    let canary = "https://fixture.internal/test";
    t.title = canary.into();
    t.steps[1].gap = Some(canary.into());
    t.steps[1].condition = Some(canary.into());
    t.steps[1].outcome = Some(canary.into());
    let r = redact::graph(&mut b.graph);
    redact::bundle(&mut b, &r);
    assert!(!b.to_json().contains("fixture.internal"));
    let flow = Atlas::new(&b)
        .answer(&Ask::Flow("calendar".into()))
        .unwrap();
    assert!(flow["steps"][1]["unresolved"].is_string());
}
