//! The glossary end to end (E10): candidates with their sources, no
//! generic or vendor words at the top, publishing rules, enforcement.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn rosetta(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rosetta"))
        .args(args)
        .env("ROSETTA_AGENT", "1")
        .output()
        .unwrap()
}

fn repos() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(fixtures()).unwrap() {
        let d = e.unwrap().path();
        if d.join("repo").is_dir() {
            out.push(d.join("repo"));
        }
        if let Ok(rd) = std::fs::read_dir(d.join("repos")) {
            out.extend(rd.map(|e| e.unwrap().path()));
        }
    }
    out.sort();
    out
}

/// Words no product owns: software, business and vendor vocabulary.
const GENERIC: &[&str] = &[
    "api",
    "app",
    "service",
    "server",
    "client",
    "web",
    "frontend",
    "backend",
    "database",
    "db",
    "user",
    "order",
    "payment",
    "config",
    "error",
    "handler",
    "request",
    "response",
    "data",
    "worker",
    "queue",
    "cache",
    "bucket",
    "function",
    "lambda",
    "docker",
    "compose",
    "kubernetes",
    "terraform",
    "yaml",
    "json",
    "page",
    "route",
    "middleware",
    "component",
    "test",
    "build",
    "deploy",
    "overview",
    "architecture",
    "decision",
    "context",
    "status",
    "readme",
    "install",
    "usage",
    "setup",
    "stripe",
    "postgres",
    "redis",
    "vercel",
    "supabase",
    "sentry",
    "aws",
    "twilio",
    "datadog",
    "github",
    "resend",
    "nats",
    "next",
    "react",
    "express",
    "fly",
    "ecs",
    "rds",
    "s3",
    "sqs",
    "cloudfront",
    "subscription",
    "checkout",
    "webhook",
];

#[test]
fn candidates_come_with_sources() {
    let o = rosetta(&[
        "glossary",
        "candidates",
        fixtures().join("microservices/repo").to_str().unwrap(),
        "--json",
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let list: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let larder = list
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["term"] == "larder")
        .expect("the product's own name is a candidate");
    assert!(larder["sources"].as_array().unwrap().len() >= 3, "{larder}");
    assert!(
        larder["seen_in"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k == "definition"),
        "{larder}"
    );
    assert!(
        larder["definition"].as_str().unwrap().contains("grocery"),
        "{larder}"
    );
    // Text output names where each was found.
    let o = rosetta(&[
        "glossary",
        "candidates",
        fixtures().join("microservices/repo").to_str().unwrap(),
    ]);
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(
        text.contains("1. larder") && text.contains("README.md:1"),
        "{text}"
    );
}

#[test]
fn no_generic_or_vendor_words_in_the_top_fifty() {
    let mut seen = 0;
    for repo in repos() {
        let o = rosetta(&[
            "glossary",
            "candidates",
            repo.to_str().unwrap(),
            "--json",
            "--limit",
            "50",
        ]);
        assert!(
            o.status.success(),
            "{}: {}",
            repo.display(),
            String::from_utf8_lossy(&o.stderr)
        );
        let list: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
        for c in list.as_array().unwrap() {
            let t = c["term"].as_str().unwrap();
            for w in t.split(' ') {
                assert!(
                    !GENERIC.contains(&w)
                        || t.contains(' ') && !t.split(' ').all(|x| GENERIC.contains(&x)),
                    "{}: generic `{t}` among the top fifty",
                    repo.display()
                );
            }
            seen += 1;
        }
    }
    assert!(seen > 10, "fixtures yield candidates ({seen})");
}

#[test]
fn unanchored_terms_never_reach_glossary_md() {
    let md = std::fs::read_to_string(fixtures().join("glossary/repos/pass/GLOSSARY.md")).unwrap();
    assert!(md.contains("## tally") && md.contains("## ledger"));
    assert!(
        !md.contains("close"),
        "an unanchored term was published:\n{md}"
    );
    let o = rosetta(&[
        "atlas",
        "build",
        fixtures().join("glossary/repos/pass").to_str().unwrap(),
        "--check",
    ]);
    assert!(
        o.status.success(),
        "GLOSSARY.md is generated and current: {}",
        String::from_utf8_lossy(&o.stderr)
    );
}

#[test]
fn enforcement_passes_and_fails_on_its_fixtures() {
    let pass = rosetta(&[
        "check",
        fixtures().join("glossary/repos/pass").to_str().unwrap(),
    ]);
    let err = String::from_utf8_lossy(&pass.stderr);
    assert!(pass.status.success(), "{err}");
    assert!(err.contains("warning[unanchored]: `close`"), "{err}");
    let fail = rosetta(&[
        "check",
        fixtures().join("glossary/repos/fail").to_str().unwrap(),
    ]);
    let err = String::from_utf8_lossy(&fail.stderr);
    assert!(!fail.status.success(), "{err}");
    assert!(
        err.contains("error[glossary]: copy says `journal`; the glossary says `ledger`"),
        "{err}"
    );
    assert!(
        err.contains("error[glossary]: agent-written copy says `counter`"),
        "{err}"
    );
    assert!(
        err.contains("error[dangling]: `svc:ledger-writer`"),
        "{err}"
    );
}
