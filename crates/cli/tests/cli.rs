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
