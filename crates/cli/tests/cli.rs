//! End-to-end checks of the `rosetta` binary.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn rosetta(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rosetta"))
        .args(args)
        .current_dir(root())
        .output()
        .unwrap()
}

#[test]
fn truth_check_and_self_eval() {
    let out = rosetta(&["truth", "check", "fixtures/small-product/truth.toml"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let tmp = tempfile::tempdir().unwrap();
    let g = tmp.path().join("g.json");
    let out = rosetta(&["truth", "graph", "fixtures/microservices/truth.toml"]);
    assert!(out.status.success());
    std::fs::write(&g, &out.stdout).unwrap();
    let out = rosetta(&[
        "eval",
        "--truth",
        "fixtures/microservices/truth.toml",
        "--graph",
        g.to_str().unwrap(),
        "--all-layers",
    ]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("edge recall               100.0%"), "{text}");

    let out = rosetta(&["mermaid", g.to_str().unwrap()]);
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("flowchart LR"));
}

#[test]
fn eval_baseline_is_zero() {
    let out = rosetta(&[
        "eval",
        "--truth",
        "fixtures/terraform-heavy/truth.toml",
        "--json",
    ]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["edge_recall"]["hit"], 0);
}

#[test]
fn overlay_errors_exit_1_with_locations() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(
        tmp.path().join("atlas.toml"),
        "[product]\nname = \"x\"\n[view]\ndefault = \"globe\"\n",
    )
    .unwrap();
    let out = rosetta(&["overlay", tmp.path().to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("atlas.toml:4:11: unknown variant `globe`"),
        "{err}"
    );
}

#[test]
fn workspace_and_merge() {
    let out = rosetta(&["workspace", "fixtures/three-repo/rosetta.workspace.toml"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("inkwell\n"));

    let tmp = tempfile::tempdir().unwrap();
    let mut paths = Vec::new();
    for repo in ["web", "api", "jobs"] {
        let out = rosetta(&[
            "truth",
            "graph",
            &format!("fixtures/three-repo/truths/{repo}.toml"),
        ]);
        let p = tmp.path().join(format!("{repo}.json"));
        std::fs::write(&p, &out.stdout).unwrap();
        paths.push(p.to_string_lossy().to_string());
    }
    let mut args = vec!["merge"];
    args.extend(paths.iter().map(String::as_str));
    let out = rosetta(&args);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let g: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(g["nodes"].as_array().unwrap().len(), 8);
}

#[test]
fn schemas_print() {
    for which in ["ir", "truth", "atlas", "domain", "tour", "glossary"] {
        let out = rosetta(&["schema", which]);
        assert!(out.status.success());
        let _: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    }
}

/// E2.13: no canary secret reaches stdout or stderr of any command that reads repos.
#[test]
fn no_canary_in_cli_output() {
    let repos = [
        "fixtures/small-product/repo",
        "fixtures/terraform-heavy/repo",
        "fixtures/microservices/repo",
        "fixtures/three-repo/repos/api",
        "fixtures/three-repo/repos/web",
        "fixtures/three-repo/repos/jobs",
    ];
    for r in repos {
        for args in [vec!["extract", r], vec!["extract", r, "--graph-only"]] {
            let out = rosetta(&args);
            assert!(
                out.status.success(),
                "{args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            for stream in [&out.stdout, &out.stderr] {
                assert!(
                    !String::from_utf8_lossy(stream).contains("ROSETTA-CANARY"),
                    "canary leaked from {args:?}"
                );
            }
        }
    }
    for t in ["small-product", "terraform-heavy", "microservices"] {
        let truth = format!("fixtures/{t}/truth.toml");
        let repo = format!("fixtures/{t}/repo");
        let out = rosetta(&["eval", "--truth", &truth, "--repo", &repo, "--json"]);
        assert!(out.status.success());
        assert!(!String::from_utf8_lossy(&out.stdout).contains("ROSETTA-CANARY"));
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.path().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), &dest).unwrap();
        }
    }
}

fn keys(repo: &Path) -> Vec<String> {
    let out = rosetta(&["triage", "list", repo.to_str().unwrap(), "--json"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    v.as_array()
        .unwrap()
        .iter()
        .map(|q| q["key"].as_str().unwrap().to_string())
        .collect()
}

fn answer(repo: &Path, args: &[&str]) -> Output {
    let mut a = vec!["triage", "answer"];
    a.extend_from_slice(args);
    a.extend_from_slice(&[
        "--repo",
        repo.to_str().unwrap(),
        "--by",
        "tester",
        "--date",
        "2026-12-01",
    ]);
    rosetta(&a)
}

/// E3.5 acceptance: decisions persist and never resurface.
#[test]
fn triage_answers_persist_and_never_resurface() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("parcelbeam");
    copy_dir(&root().join("fixtures/terraform-heavy/repo"), &repo);

    let before = keys(&repo);
    for k in [
        "link:store:db:store:postgres",
        "term:shipment",
        "term:parcelbeam",
    ] {
        assert!(before.contains(&k.to_string()), "{k} not in {before:?}");
    }

    // A bad answer writes nothing.
    let out = answer(&repo, &["term:shipment", "accept"]);
    assert!(!out.status.success());
    assert!(!repo.join(".rosetta/glossary.toml").exists());

    // Reject a join, accept a term, ignore a word that is not a term.
    for args in [
        &["link:store:db:store:postgres", "ignore"][..],
        &[
            "term:shipment",
            "accept",
            "One parcel's journey, from label to doorstep.",
        ],
        &["term:parcelbeam", "ignore"],
    ] {
        let out = answer(&repo, args);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let after = keys(&repo);
    for k in [
        "link:store:db:store:postgres",
        "term:shipment",
        "term:parcelbeam",
    ] {
        assert!(!after.contains(&k.to_string()), "{k} came back");
    }
    assert!(after.contains(&"link:store:cache:store:redis".to_string()));

    // The overlay holds the answers and validates.
    let out = rosetta(&["overlay", repo.join(".rosetta").to_str().unwrap()]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let glossary = std::fs::read_to_string(repo.join(".rosetta/glossary.toml")).unwrap();
    assert!(glossary.contains("term = \"shipment\""), "{glossary}");
    let triage = std::fs::read_to_string(repo.join(".rosetta/triage.toml")).unwrap();
    assert!(triage.contains("key = \"link:store:db:store:postgres\"\nanswer = \"ignore\""));

    // The rejected join stays undone: the local Postgres is no longer an
    // alias of the deployed database.
    let out = rosetta(&["extract", "--graph-only", repo.to_str().unwrap()]);
    let g: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let db = g["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == "store:db")
        .unwrap();
    assert!(db.get("aliases").is_none(), "{db}");
}

#[test]
fn aggregate_comparison_keeps_the_denominators_and_omits_names() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("reviewed.json");
    // A reviewer rejected this edge. Both runs still owe it to the same key.
    let raw = rosetta(&["extract", "--graph-only", "fixtures/multiplatform/repo"]);
    assert!(raw.status.success());
    let mut graph: serde_json::Value = serde_json::from_slice(&raw.stdout).unwrap();
    graph["edges"]
        .as_array_mut()
        .unwrap()
        .retain(|e| e["from"] != "svc:web");
    std::fs::write(&path, graph.to_string()).unwrap();
    let result = rosetta(&[
        "eval",
        "--truth",
        "fixtures/multiplatform/truth.toml",
        "--repo",
        "fixtures/multiplatform/repo",
        "--curated",
        path.to_str().unwrap(),
        "--aggregate",
        "--json",
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let summary: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    for stage in ["extracted", "curated"] {
        assert_eq!(summary[stage]["edge_recall"]["total"], 5);
        assert_eq!(summary[stage]["platform_recall"]["hit"], 6);
        assert_eq!(summary[stage]["role_recall"]["hit"], 3);
    }
    assert_eq!(summary["extracted"]["edge_recall"]["hit"], 5);
    assert_eq!(summary["curated"]["edge_recall"]["hit"], 4);
    let text = summary.to_string();
    for private in [
        "handset", "outbox", "CANARY", "svc:", "chrome", "ios", "apps/",
    ] {
        assert!(!text.contains(private));
    }
}
