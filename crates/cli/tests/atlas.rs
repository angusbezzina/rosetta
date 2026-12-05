//! Change control end to end (E4): `rosetta init`, `atlas build`, `atlas
//! diff`, `check`. Each check rule has a failing case here.

use std::path::Path;
use std::process::{Command, Output};

fn rosetta(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rosetta"))
        .args(args)
        .current_dir(dir)
        // Behave the same under an agent and in CI: agent-ness is asked
        // for explicitly where a test needs it.
        .env("ROSETTA_AGENT", "1")
        .output()
        .unwrap()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

fn git(dir: &Path, args: &[&str]) {
    let o = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args([
            "-c",
            "init.defaultBranch=main",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(o.status.success(), "git {args:?}: {}", stderr(&o));
}

fn write(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn append(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    let old = std::fs::read_to_string(&p).unwrap_or_default();
    std::fs::write(p, old + text).unwrap();
}

/// A one-service product on Fly with an atlas, committed on `main`.
fn product() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path().join("shop");
    std::fs::create_dir(&d).unwrap();
    write(
        &d,
        "api/package.json",
        r#"{"name":"shop-api","version":"1.0.0","dependencies":{"express":"4.19.0","pg":"8.12.0"}}"#,
    );
    write(
        &d,
        "api/index.js",
        "const express = require(\"express\");\nconst { Pool } = require(\"pg\");\nconst db = new Pool({ connectionString: process.env.DATABASE_URL });\ndb.query(\"SELECT id FROM orders\");\n",
    );
    write(
        &d,
        "api/Dockerfile",
        "FROM node:22\nCMD [\"node\", \"index.js\"]\n",
    );
    write(
        &d,
        "api/fly.toml",
        "app = \"shop-api\"\nprimary_region = \"iad\"\n",
    );
    git(&d, &["init", "-q"]);
    let o = rosetta(&d, &["init", "--no-github", "--product", "Shop"]);
    assert!(o.status.success(), "{}", stderr(&o));
    git(&d, &["add", "-A"]);
    git(&d, &["commit", "-qm", "atlas"]);
    tmp
}

fn dir(t: &tempfile::TempDir) -> std::path::PathBuf {
    t.path().join("shop")
}

fn check(d: &Path, extra: &[&str]) -> (bool, String) {
    let mut args = vec!["check"];
    args.extend(extra);
    let o = rosetta(d, &args);
    assert!(o.status.code().is_some_and(|c| c <= 1), "{}", stderr(&o));
    (o.status.success(), stderr(&o))
}

#[test]
fn init_builds_a_clean_reproducible_atlas() {
    let t = product();
    let d = dir(&t);
    for f in [
        "atlas.toml",
        "atlas.lock",
        "GOVERNANCE.md",
        "domains/shop.toml",
    ] {
        assert!(d.join(".rosetta").join(f).is_file(), "{f}");
    }
    let lock = std::fs::read_to_string(d.join(".rosetta/atlas.lock")).unwrap();
    assert!(
        lock.contains("\"svc:shop-api runs_on env:fly\" = {}"),
        "{lock}"
    );
    let (ok, err) = check(&d, &[]);
    assert!(ok && err.contains("0 error(s), 0 warning(s)"), "{err}");

    // Same inputs, same bytes: from another checkout, in another place.
    let o = rosetta(&d, &["atlas", "build", "--check"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let digest = stdout(&o);
    assert!(lock.contains(digest.trim()), "{digest}");
    let other = tempfile::tempdir().unwrap();
    let copy = other.path().join("elsewhere");
    git(
        other.path(),
        &["clone", "-q", d.to_str().unwrap(), "elsewhere"],
    );
    let o = rosetta(&copy, &["atlas", "build", "--check"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(stdout(&o), digest);
}

#[test]
fn schema_rule() {
    let t = product();
    let d = dir(&t);
    append(
        &d,
        ".rosetta/atlas.toml",
        "\n[check.severity]\nshap = \"error\"\n",
    );
    let (ok, err) = check(&d, &[]);
    assert!(!ok);
    assert!(
        err.contains("atlas.toml:5:1: error[schema]: `shap` is not a check rule"),
        "{err}"
    );
    let empty = tempfile::tempdir().unwrap();
    let (ok, err) = check(empty.path(), &[]);
    assert!(
        !ok && err.contains("no atlas here; run `rosetta init`"),
        "{err}"
    );
}

#[test]
fn dangling_rule() {
    let t = product();
    let d = dir(&t);
    append(
        &d,
        ".rosetta/atlas.toml",
        "\n[[boundary]]\nid = \"x\"\ntext = \"t\"\nfrom = \"svc:gone\"\nto = \"nowhere\"\n",
    );
    let (ok, err) = check(&d, &[]);
    assert!(!ok);
    assert!(
        err.contains("error[dangling]: `svc:gone` is not a part of the current graph"),
        "{err}"
    );
    assert!(
        err.contains("error[dangling]: boundary `x`: no domain `nowhere`"),
        "{err}"
    );
}

#[test]
fn generated_rule() {
    let t = product();
    let d = dir(&t);
    append(
        &d,
        ".rosetta/atlas.toml",
        "\n[outputs]\nmermaid = \"docs/atlas.mmd\"\n",
    );
    let (ok, err) = check(&d, &[]);
    assert!(!ok);
    assert!(
        err.contains(
            "docs/atlas.mmd: error[generated]: differs from what `rosetta atlas build` generates"
        ),
        "{err}"
    );
    std::fs::remove_file(d.join(".rosetta/atlas.lock")).unwrap();
    let (_, err) = check(&d, &[]);
    assert!(
        err.contains(".rosetta/atlas.lock: error[generated]: missing; run `rosetta atlas build`"),
        "{err}"
    );
    let o = rosetta(&d, &["atlas", "build"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let (ok, err) = check(&d, &[]);
    assert!(ok, "{err}");
    assert!(
        std::fs::read_to_string(d.join("docs/atlas.mmd"))
            .unwrap()
            .starts_with("flowchart LR")
    );

    // A hand-edited lock is caught.
    let lock = d.join(".rosetta/atlas.lock");
    let text = std::fs::read_to_string(&lock)
        .unwrap()
        .replace("iad", "ord");
    std::fs::write(&lock, text).unwrap();
    let (ok, err) = check(&d, &[]);
    assert!(!ok && err.contains("edited by hand"), "{err}");
}

#[test]
fn unmapped_and_shape_rules() {
    let t = product();
    let d = dir(&t);
    write(
        &d,
        "docker-compose.yml",
        "services:\n  worker:\n    image: shop/worker:1\n    environment:\n      DATABASE_URL: postgres://db/shop\n",
    );
    let (ok, err) = check(&d, &[]);
    assert!(!ok);
    assert!(
        err.contains("docker-compose.yml:2: error[unmapped]: `svc:worker` is deployed (compose) but is not in the atlas"),
        "{err}"
    );
    assert!(
        err.contains("warning[shape]: out of date: the map changed"),
        "{err}"
    );
    rosetta(&d, &["atlas", "build"]);
    let (ok, err) = check(&d, &[]);
    assert!(ok && !err.contains("[shape]"), "{err}");
}

#[test]
fn new_external_rule_and_proposed_why() {
    let t = product();
    let d = dir(&t);
    git(&d, &["checkout", "-qb", "pay"]);
    write(
        &d,
        "api/package.json",
        r#"{"name":"shop-api","version":"1.0.0","dependencies":{"express":"4.19.0","pg":"8.12.0","stripe":"17.0.0"}}"#,
    );
    append(&d, "api/index.js", "const Stripe = require(\"stripe\");\n");
    rosetta(&d, &["atlas", "build"]);
    git(&d, &["commit", "-qam", "pay"]);
    // The lock was rebuilt, but against the PR's base Stripe is new.
    let (ok, err) = check(&d, &["--base", "main"]);
    assert!(!ok);
    assert!(
        err.contains("error[new-external]: new external service `ext:stripe` needs a why"),
        "{err}"
    );
    let o = rosetta(&d, &["atlas", "why", "ext:stripe", "Card payments."]);
    assert!(o.status.success(), "{}", stderr(&o));
    let (ok, err) = check(&d, &["--base", "main"]);
    assert!(ok, "{err}");
    assert!(
        err.contains("warning[proposed]: proposed why about ext:stripe awaits review"),
        "{err}"
    );
    let domain = std::fs::read_to_string(d.join(".rosetta/domains/shop.toml")).unwrap();
    assert!(
        domain.contains("status = \"proposed\"\nauthor = \"agent\""),
        "{domain}"
    );

    // Agents cannot accept it.
    let o = rosetta(&d, &["atlas", "accept", "--all"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(
        stderr(&o).contains("agents cannot accept"),
        "{}",
        stderr(&o)
    );

    // The diff shows the new part, its edge and the proposed why.
    let o = rosetta(&d, &["atlas", "diff", "main.."]);
    let text = stdout(&o);
    assert!(text.contains("+ ext:stripe: external \"Stripe\""), "{text}");
    assert!(text.contains("+ svc:shop-api calls ext:stripe"), "{text}");
    assert!(
        text.contains("+ ext:stripe: why on ext:stripe: \"Card payments.\" (proposed)"),
        "{text}"
    );
}

#[test]
fn agent_approved_rule() {
    let t = product();
    let d = dir(&t);
    append(
        &d,
        ".rosetta/domains/shop.toml",
        "\n[[why]]\ntarget = \"svc:shop-api\"\ntext = \"The shop.\"\nby = \"bot\"\ndate = 2026-11-30\nauthor = \"agent\"\n",
    );
    let (ok, err) = check(&d, &[]);
    assert!(!ok);
    assert!(
        err.contains("error[agent-approved]: agent-written why is accepted without `approved_by`"),
        "{err}"
    );
    append(
        &d,
        ".rosetta/domains/shop.toml",
        "approved_by = \"angus\"\n",
    );
    let (ok, err) = check(&d, &[]);
    assert!(ok, "{err}");
}

#[test]
fn hosting_moved_rule() {
    let t = product();
    let d = dir(&t);
    git(&d, &["checkout", "-qb", "move"]);
    std::fs::remove_file(d.join("api/fly.toml")).unwrap();
    write(
        &d,
        "render.yaml",
        "services:\n  - type: web\n    name: shop-api\n    rootDir: api\n",
    );
    rosetta(&d, &["atlas", "build"]);
    let (ok, err) = check(&d, &["--base", "main"]);
    assert!(!ok);
    assert!(
        err.contains("error[hosting-moved]: `svc:shop-api` moved (env:fly -> env:render) without a reason: add a [[hosting]] with host = \"render\""),
        "{err}"
    );
    append(
        &d,
        ".rosetta/domains/shop.toml",
        "\n[[hosting]]\ntarget = \"svc:shop-api\"\nhost = \"render\"\nreason = \"Cheaper.\"\nby = \"angus\"\ndate = 2026-11-30\n",
    );
    let (ok, err) = check(&d, &["--base", "main"]);
    assert!(ok, "{err}");
    let o = rosetta(&d, &["atlas", "diff", "main..", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["hosting"][0]["op"], "moved");
}

#[test]
fn boundary_rule() {
    let t = product();
    let d = dir(&t);
    write(
        &d,
        "docker-compose.yml",
        "services:\n  db:\n    image: postgres:16\n",
    );
    rosetta(&d, &["atlas", "build"]);
    append(
        &d,
        ".rosetta/atlas.toml",
        "\n[[boundary]]\nid = \"db-private\"\ntext = \"Only the ledger touches the database.\"\nfrom = \"*\"\nto = \"store:db\"\n",
    );
    let lock = std::fs::read_to_string(d.join(".rosetta/atlas.lock")).unwrap();
    assert!(lock.contains("\"svc:shop-api reads store:db\""), "{lock}");
    let (ok, err) = check(&d, &[]);
    assert!(!ok);
    assert!(
        err.contains("api/index.js:4: error[boundary]: svc:shop-api reads store:db crosses boundary `db-private`: Only the ledger touches the database."),
        "{err}"
    );
    append(&d, ".rosetta/atlas.toml", "except = [\"svc:shop-api\"]\n");
    let (ok, err) = check(&d, &[]);
    assert!(ok, "{err}");
}

#[test]
fn limit_rule() {
    let t = product();
    let d = dir(&t);
    append(&d, "api/Dockerfile", "EXPOSE 8080\n");
    rosetta(&d, &["atlas", "build"]);
    let limit = |max: &str| {
        format!(
            "\n[[limit]]\nid = \"low-ports\"\ntext = \"The proxy only forwards ports below 1024.\"\nselect = {{ kind = \"service\" }}\nattr = \"ports\"\nmax = {max}\n"
        )
    };
    let atlas = std::fs::read_to_string(d.join(".rosetta/atlas.toml")).unwrap();
    write(&d, ".rosetta/atlas.toml", &(atlas.clone() + &limit("1023")));
    let (ok, err) = check(&d, &[]);
    assert!(!ok);
    assert!(
        err.contains("error[limit]: svc:shop-api: `ports` is 8080, over the limit of 1023 (`low-ports`): The proxy only forwards ports below 1024."),
        "{err}"
    );
    // Within the limit.
    write(&d, ".rosetta/atlas.toml", &(atlas.clone() + &limit("9000")));
    let (ok, err) = check(&d, &[]);
    assert!(ok, "{err}");
    // A count cannot be compared with a length.
    write(
        &d,
        ".rosetta/atlas.toml",
        &(atlas.clone() + &limit("\"3 m\"")),
    );
    let (ok, err) = check(&d, &[]);
    assert!(!ok);
    assert!(err.contains("which cannot be compared with 3 m"), "{err}");
    // A unit outside the table is an error in the file.
    write(
        &d,
        ".rosetta/atlas.toml",
        &(atlas + &limit("\"3 parsecs\"")),
    );
    let (ok, err) = check(&d, &[]);
    assert!(!ok);
    assert!(
        err.contains("is not a number or a quantity with a known unit"),
        "{err}"
    );
}

#[test]
fn a_pose_outside_a_joints_limits_is_a_limit_finding() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path().join("arm");
    std::fs::create_dir(&d).unwrap();
    write(
        &d,
        "arm.urdf",
        r#"<robot name="arm"><link name="a"/><link name="b"/>
<joint name="elbow" type="revolute"><parent link="a"/><child link="b"/>
<limit lower="-1" upper="1" effort="10" velocity="1"/></joint></robot>"#,
    );
    let srdf = |v: &str| {
        format!(
            r#"<robot name="arm"><group_state name="up" group="g"><joint name="elbow" value="{v}"/></group_state></robot>"#
        )
    };
    write(&d, "arm.srdf", &srdf("0.5"));
    git(&d, &["init", "-q"]);
    let o = rosetta(&d, &["init", "--no-github"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let atlas = std::fs::read_to_string(d.join(".rosetta/atlas.toml")).unwrap();
    assert!(atlas.contains(r#"profiles = ["robot"]"#), "{atlas}");
    let (ok, err) = check(&d, &[]);
    assert!(ok, "{err}");
    write(&d, "arm.srdf", &srdf("1.5"));
    let (ok, err) = check(&d, &[]);
    assert!(!ok);
    assert!(
        err.contains("arm.srdf:1: error[limit]: pose `up` sets joint:arm/elbow to 1.5 rad, over its upper limit of 1 rad"),
        "{err}"
    );
}

#[test]
fn missing_why_rule() {
    let t = product();
    let d = dir(&t);
    let atlas = std::fs::read_to_string(d.join(".rosetta/atlas.toml")).unwrap();
    std::fs::write(
        d.join(".rosetta/atlas.toml"),
        atlas + "\n[check]\nwhy_required = [\"svc\"]\n",
    )
    .unwrap();
    let (ok, err) = check(&d, &[]);
    assert!(!ok);
    assert!(
        err.contains(
            "error[missing-why]: `svc:shop-api` has no why (policy: every `svc` part needs one)"
        ),
        "{err}"
    );
}

#[test]
fn stale_rule_by_age_and_by_change() {
    let t = product();
    let d = dir(&t);
    append(
        &d,
        ".rosetta/domains/shop.toml",
        "\n[[why]]\ntarget = \"svc:shop-api\"\ntext = \"The shop.\"\nby = \"angus\"\ndate = 2020-01-01\n",
    );
    let (ok, err) = check(&d, &[]);
    assert!(ok, "{err}");
    assert!(
        err.contains(
            "warning[stale]: why about svc:shop-api was last reviewed 2020-01-01, over 365 days ago"
        ),
        "{err}"
    );
    let o = rosetta(&d, &["atlas", "reviewed", "svc:shop-api"]);
    assert!(o.status.success(), "{}", stderr(&o));
    // Recording what the part looks like now.
    rosetta(&d, &["atlas", "build"]);
    let (_, err) = check(&d, &[]);
    assert!(!err.contains("[stale]"), "{err}");

    // Now the part moves: the reason no longer describes it.
    std::fs::remove_file(d.join("api/fly.toml")).unwrap();
    write(
        &d,
        "render.yaml",
        "services:\n  - type: web\n    name: shop-api\n    rootDir: api\n",
    );
    let (_, err) = check(&d, &[]);
    assert!(
        err.contains("warning[stale]: `svc:shop-api` changed since this why was reviewed (hosting env:fly -> env:render)"),
        "{err}"
    );
}

#[test]
fn severities_are_configurable_and_strict_fails_on_warnings() {
    let t = product();
    let d = dir(&t);
    write(
        &d,
        "docker-compose.yml",
        "services:\n  worker:\n    image: shop/worker:1\n",
    );
    append(
        &d,
        ".rosetta/atlas.toml",
        "\n[check.severity]\nunmapped = \"warn\"\nshape = \"off\"\n",
    );
    let (ok, err) = check(&d, &[]);
    assert!(ok, "{err}");
    assert!(
        err.contains("warning[unmapped]") && !err.contains("[shape]"),
        "{err}"
    );
    let (ok, _) = check(&d, &["--strict"]);
    assert!(!ok);
    let o = rosetta(&d, &["check", "--format", "markdown"]);
    let md = stdout(&o);
    assert!(
        md.starts_with("**⚠️ `rosetta check` passed with 1 warning(s).**"),
        "{md}"
    );
    assert!(
        md.contains("| ⚠️ | `unmapped` | `docker-compose.yml:2` |"),
        "{md}"
    );
}

#[test]
fn diff_follows_renames() {
    let t = product();
    let d = dir(&t);
    write(
        &d,
        "api/package.json",
        r#"{"name":"storefront-api","version":"1.0.0","dependencies":{"express":"4.19.0","pg":"8.12.0"}}"#,
    );
    write(
        &d,
        "api/fly.toml",
        "app = \"storefront-api\"\nprimary_region = \"iad\"\n",
    );
    let o = rosetta(&d, &["atlas", "diff"]);
    let text = stdout(&o);
    assert!(
        text.contains("> svc:shop-api: now svc:storefront-api"),
        "{text}"
    );
    assert!(!text.contains("Edges"), "{text}");
}

#[test]
fn codeowners_and_workflows() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path().join("shop");
    write(&d, "api/package.json", r#"{"name":"shop-api"}"#);
    write(&d, "api/fly.toml", "app = \"shop-api\"\n");
    git(&d, &["init", "-q"]);
    git(
        &d,
        &["remote", "add", "origin", "git@github.com:acme/shop.git"],
    );
    let o = rosetta(&d, &["init"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let co = std::fs::read_to_string(d.join(".github/CODEOWNERS")).unwrap();
    assert!(
        co.contains("/.rosetta/ @acme\n/.rosetta/domains/shop.toml @acme\n"),
        "{co}"
    );
    let wf = std::fs::read_to_string(d.join(".github/workflows/rosetta.yml")).unwrap();
    assert!(wf.contains("root: .\n"), "{wf}");
    assert!(d.join(".github/workflows/rosetta-drift.yml").is_file());
    // Running it again changes nothing.
    let before = std::fs::read_to_string(d.join(".github/CODEOWNERS")).unwrap();
    let o = rosetta(&d, &["init"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(
        std::fs::read_to_string(d.join(".github/CODEOWNERS")).unwrap(),
        before
    );
}

/// The action's comment and drift-issue script, against a fake `gh` that
/// logs its calls and answers lookups from `FAKE_FOUND`.
#[test]
fn action_keeps_one_comment_and_one_drift_issue() {
    let tmp = tempfile::tempdir().unwrap();
    let bin = tmp.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let log = tmp.path().join("gh.log");
    write(
        &bin,
        "gh",
        "#!/usr/bin/env bash\necho \"$*\" >> \"$FAKE_LOG\"\ncase \"$*\" in\n  *--jq*) echo \"$FAKE_FOUND\" ;;\nesac\n",
    );
    let gh = bin.join("gh");
    let mut perm = std::fs::metadata(&gh).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut perm, 0o755);
    std::fs::set_permissions(&gh, perm).unwrap();
    let report = tmp.path().join("report.md");
    std::fs::write(&report, "<!-- rosetta-atlas -->\nreport\n").unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../action/sticky.sh");
    let run = |args: &[&str], found: &str| -> String {
        let _ = std::fs::remove_file(&log);
        let o = Command::new("bash")
            .arg(&script)
            .args(args)
            .env(
                "PATH",
                format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()),
            )
            .env("GITHUB_REPOSITORY", "acme/shop")
            .env("FAKE_LOG", &log)
            .env("FAKE_FOUND", found)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", stderr(&o));
        std::fs::read_to_string(&log).unwrap_or_default()
    };
    let r = report.to_str().unwrap();

    let calls = run(&["comment", "5", r], "");
    assert!(
        calls.contains("api -X POST repos/acme/shop/issues/5/comments"),
        "{calls}"
    );
    let calls = run(&["comment", "5", r], "99");
    assert!(
        calls.contains("api -X PATCH repos/acme/shop/issues/comments/99"),
        "{calls}"
    );

    // Drift on a fixture: the issue is created, then updated, then closed.
    let calls = run(&["issue", "1", r], "");
    assert!(
        calls.contains("issue create --repo acme/shop --title Rosetta: the atlas has drifted from the code --label rosetta-drift"),
        "{calls}"
    );
    let calls = run(&["issue", "1", r], "7");
    assert!(
        calls.contains("issue edit 7 --repo acme/shop --body-file"),
        "{calls}"
    );
    assert!(!calls.contains("issue create"), "{calls}");
    let calls = run(&["issue", "0", r], "7");
    assert!(calls.contains("issue close 7"), "{calls}");

    // Map images go to the images branch and into the report.
    let imgs = tmp.path().join("imgs");
    std::fs::create_dir(&imgs).unwrap();
    for n in ["before", "after"] {
        std::fs::write(imgs.join(format!("{n}.png")), b"\x89PNG").unwrap();
    }
    let calls = run(
        &["images", "5", "0123456789abcdef", imgs.to_str().unwrap(), r],
        "x",
    );
    assert!(
        calls.contains("api -X PUT repos/acme/shop/contents/pr-5/0123456789ab/after.png"),
        "{calls}"
    );
    let body = std::fs::read_to_string(&report).unwrap();
    assert!(
        body.contains("![after](https://github.com/acme/shop/blob/rosetta-images/pr-5/0123456789ab/after.png?raw=true)"),
        "{body}"
    );
    let calls = run(&["issue", "0", r], "");
    assert!(
        !calls.contains("issue close") && !calls.contains("issue create"),
        "{calls}"
    );
}

/// The drift audit's input: a drifted fixture fails `check --strict` and
/// its Markdown report names the drift.
#[test]
fn drifted_fixture_reports_drift() {
    let t = product();
    let d = dir(&t);
    write(
        &d,
        "docker-compose.yml",
        "services:\n  worker:\n    image: shop/worker:1\n",
    );
    let o = rosetta(&d, &["check", "--strict", "--format", "markdown"]);
    assert_eq!(o.status.code(), Some(1));
    let md = stdout(&o);
    assert!(md.contains("`unmapped`") && md.contains("`shape`"), "{md}");
}

// ── Layout (E5) ─────────────────────────────────────────────────────────────

#[test]
fn layout_lock_keeps_parts_in_place_and_is_checked() {
    let t = product();
    let d = dir(&t);
    let lock = std::fs::read_to_string(d.join(".rosetta/layout.lock")).unwrap();
    assert!(lock.contains("\"svc:shop-api\" = ["), "{lock}");

    // A new service: every existing line of the lock stays as it was.
    write(
        &d,
        "docker-compose.yml",
        "services:\n  worker:\n    image: shop/worker:1\n",
    );
    let o = rosetta(&d, &["atlas", "build"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let after = std::fs::read_to_string(d.join(".rosetta/layout.lock")).unwrap();
    assert!(after.contains("\"svc:worker\" = ["), "{after}");
    for line in lock.lines().filter(|l| l.starts_with("\"svc:shop-api\"")) {
        assert!(after.contains(line), "{line} moved:\n{after}");
    }
    let (ok, err) = check(&d, &[]);
    assert!(ok, "{err}");

    // A hand edit is caught.
    let edited = after.replacen("\"svc:shop-api\" = [", "\"svc:shop-api\" = [9", 1);
    std::fs::write(d.join(".rosetta/layout.lock"), edited).unwrap();
    let (ok, err) = check(&d, &[]);
    assert!(
        !ok && err.contains("layout.lock: error[generated]"),
        "{err}"
    );

    // Pins come from atlas.toml.
    std::fs::write(d.join(".rosetta/layout.lock"), &after).unwrap();
    append(
        &d,
        ".rosetta/atlas.toml",
        "\n[[layout.pin]]\npart = \"svc:shop-api\"\nat = [0, 2]\n",
    );
    let o = rosetta(&d, &["atlas", "layout", "--projection", "logical"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let l: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    let api = l["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "svc:shop-api")
        .unwrap();
    assert_eq!(api["pinned"], true, "{api}");
    let district = l["regions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == api["region"])
        .unwrap();
    assert_eq!(
        api["rect"]["y"].as_i64().unwrap() - district["rect"]["y"].as_i64().unwrap(),
        2
    );
}

#[test]
fn layout_command_prints_both_projections() {
    let t = product();
    let d = dir(&t);
    let o = rosetta(&d, &["atlas", "layout"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let l: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(l["logical"]["projection"], "logical");
    assert_eq!(l["deployment"]["projection"], "deployment");
    let regions = l["deployment"]["regions"].as_array().unwrap();
    assert!(
        regions.iter().any(|r| r["id"] == "region:fly/~any/iad"),
        "{regions:?}"
    );
}

// ── Exports (E6.5, E4.4, E4.10) ─────────────────────────────────────────────

#[test]
fn html_export_is_one_offline_file() {
    let t = product();
    let d = dir(&t);
    let o = rosetta(&d, &["atlas", "export", "-o", "out/atlas.html"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let html = std::fs::read_to_string(d.join("out/atlas.html")).unwrap();
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains(r#"<script type="application/json" id="rosetta-bundle">"#));
    assert!(html.contains("<title>Shop · atlas</title>"));
    // Nothing is fetched: no external scripts, styles or images.
    for bad in ["<script src", "<link", "<img", "@import"] {
        assert!(!html.contains(bad), "{bad}");
    }
    // PNG and SVG come from Rust.
    let o = rosetta(&d, &["atlas", "export", "--format", "png", "-o", "map.png"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(&std::fs::read(d.join("map.png")).unwrap()[1..4], b"PNG");
    let o = rosetta(&d, &["atlas", "export", "--format", "svg", "-o", "-"]);
    assert!(stdout(&o).starts_with("<svg"), "{}", stderr(&o));
}

/// The bundle JSON inside an exported page.
fn embedded(html: &str) -> &str {
    let start = html.find(r#"id="rosetta-bundle">"#).unwrap() + r#"id="rosetta-bundle">"#.len();
    let end = start + html[start..].find("</script>").unwrap();
    &html[start..end]
}

#[test]
fn redacted_exports_hide_every_fixture_identifier() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let host =
        regex::Regex::new(r"\b(?:[a-z0-9-]+\.)+(?:com|io|net|org|dev|app|internal)\b").unwrap();
    let mut checked = 0;
    for name in [
        "small-product",
        "microservices",
        "terraform-heavy",
        "governed",
        "hygiene",
    ] {
        let repo = fixtures.join(name).join("repo");
        let o = rosetta(&repo, &["atlas", "bundle"]);
        assert!(o.status.success(), "{name}: {}", stderr(&o));
        let plain = stdout(&o);
        let b: serde_json::Value = serde_json::from_str(&plain).unwrap();
        let mut secrets: Vec<String> = Vec::new();
        for e in b["graph"]["variants"].as_array().into_iter().flatten() {
            for k in ["region", "account"] {
                if let Some(v) = e[k].as_str() {
                    secrets.push(v.to_string());
                }
            }
        }
        secrets.extend(host.find_iter(&plain).map(|m| m.as_str().to_string()));
        secrets.sort();
        secrets.dedup();
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("r.html");
        let o = rosetta(
            &repo,
            &["atlas", "export", "--redact", "-o", out.to_str().unwrap()],
        );
        assert!(o.status.success(), "{name}: {}", stderr(&o));
        let html = std::fs::read_to_string(&out).unwrap();
        let json = embedded(&html);
        for s in &secrets {
            let word = regex::Regex::new(&format!(r"\b{}\b", regex::escape(s))).unwrap();
            assert!(!word.is_match(json), "{name}: `{s}` survives redaction");
        }
        checked += secrets.len();
    }
    assert!(checked > 0, "the fixtures have identifiers to hide");
}

#[test]
fn diff_images_mark_what_changed() {
    let t = product();
    let d = dir(&t);
    write(
        &d,
        "docker-compose.yml",
        "services:\n  worker:\n    image: shop/worker:1\n",
    );
    let o = rosetta(&d, &["atlas", "diff", "HEAD", "--images", "imgs"]);
    assert!(o.status.success(), "{}", stderr(&o));
    for f in ["before.png", "after.png", "before.svg", "after.svg"] {
        assert!(d.join("imgs").join(f).is_file(), "{f}");
    }
    let after = std::fs::read_to_string(d.join("imgs/after.svg")).unwrap();
    assert!(after.contains("#1a7f37"), "added part marked");
    // No shape change, no images.
    let o = rosetta(&d, &["atlas", "diff", "HEAD..HEAD", "--images", "none"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(!d.join("none").exists());
}

// ── Tours (E9.5) ────────────────────────────────────────────────────────────

#[test]
fn tour_documents_regenerate_deterministically() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path().join("mealplot");
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/small-product/repo"),
        &d,
    );
    let doc = d.join("docs/tours/checkout.md");
    let committed = std::fs::read_to_string(&doc).unwrap();
    assert!(committed.contains("1. **A visitor picks a plan** (`actor:user`)"));
    assert!(committed.contains("```mermaid\nsequenceDiagram"));
    let o = rosetta(&d, &["atlas", "build", "--check"]);
    assert!(o.status.success(), "{}", stderr(&o));
    // Change the tour: the document is stale until rebuilt, then identical
    // on every build.
    let t = d.join(".rosetta/tours/checkout.toml");
    let src = std::fs::read_to_string(&t).unwrap();
    std::fs::write(
        &t,
        src.replace("A visitor picks a plan", "Someone picks a plan"),
    )
    .unwrap();
    let o = rosetta(&d, &["atlas", "build", "--check"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("checkout.md"), "{}", stderr(&o));
    assert!(rosetta(&d, &["atlas", "build"]).status.success());
    let once = std::fs::read_to_string(&doc).unwrap();
    assert!(once.contains("Someone picks a plan"));
    assert!(rosetta(&d, &["atlas", "build"]).status.success());
    assert_eq!(std::fs::read_to_string(&doc).unwrap(), once);
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let p = e.path();
        let dest = to.join(e.file_name());
        if p.is_dir() {
            copy_tree(&p, &dest);
        } else {
            std::fs::copy(&p, &dest).unwrap();
        }
    }
}
