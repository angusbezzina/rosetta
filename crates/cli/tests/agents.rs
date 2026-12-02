//! Agent access (E11.3, E11.4): the five evaluation questions answered by
//! `rosetta atlas query`, and by an agent over MCP alone; MCP writes are
//! proposals only.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let p = e.path();
        let dest = to.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &dest);
        } else {
            std::fs::copy(&p, &dest).unwrap();
        }
    }
}

/// Mealplot with an owner: the web domain belongs to @mealplot/web.
fn mealplot() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("mealplot");
    copy_dir(&fixtures().join("small-product/repo"), &root);
    std::fs::create_dir_all(root.join(".rosetta/domains")).unwrap();
    std::fs::write(
        root.join(".rosetta/domains/web.toml"),
        "id = \"web\"\nname = \"Web\"\nmembers = [\"svc:mealplot\", \"store:supabase-db\"]\n\n[[hosting]]\ntarget = \"svc:mealplot\"\nhost = \"vercel\"\nreason = \"Next.js previews per pull request come free on Vercel.\"\nby = \"owner\"\ndate = 2026-12-01\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join(".github")).unwrap();
    std::fs::write(
        root.join(".github/CODEOWNERS"),
        "/.rosetta/domains/web.toml @mealplot/web\n",
    )
    .unwrap();
    std::fs::create_dir(root.join(".git")).unwrap();
    (tmp, root)
}

fn query(root: &Path, args: &[&str]) -> Value {
    let o = Command::new(env!("CARGO_BIN_EXE_rosetta"))
        .args(["atlas", "query"])
        .args(args)
        .args(["--root", root.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    serde_json::from_slice(&o.stdout).unwrap()
}

fn ids(v: &Value, list: &str) -> Vec<String> {
    v[list]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["id"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn the_five_questions_by_query() {
    let (_t, root) = mealplot();
    // 1. Where is X hosted, and why?
    let v = query(&root, &["hosting", "mealplot"]);
    assert_eq!(v["summary"], "mealplot runs on Vercel.");
    assert!(
        v["hosting_reasons"][0]["text"]
            .as_str()
            .unwrap()
            .contains("previews")
    );
    // 2. What happens at checkout?
    let v = query(&root, &["flow", "checkout"]);
    assert_eq!(v["tour"], "checkout");
    assert_eq!(v["steps"].as_array().unwrap().len(), 6);
    // 3. What breaks if the cache fails?
    let v = query(&fixtures().join("microservices/repo"), &["blast", "redis"]);
    assert!(ids(&v, "affected").contains(&"svc:cart".to_string()), "{v}");
    // 4. Which externals receive customer data?
    let v = query(&root, &["externals", "--data"]);
    let x = ids(&v, "externals");
    assert!(
        x.contains(&"ext:stripe".to_string()) && x.contains(&"ext:resend".to_string()),
        "{x:?}"
    );
    // 5. What does team Y own?
    // (Parts connected to the web domain's members join it: the
    // neighbours rule of domain assignment.)
    let v = query(&root, &["owns", "@mealplot/web"]);
    let owned = ids(&v, "parts");
    assert!(
        owned.contains(&"svc:mealplot".to_string())
            && owned.contains(&"store:supabase-db".to_string()),
        "{owned:?}"
    );
    assert_eq!(v["domains"][0]["id"], "web");
    assert!(
        query(&root, &["owns", "@someone-else"])["parts"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    // An ambiguous or unknown name says so.
    let o = Command::new(env!("CARGO_BIN_EXE_rosetta"))
        .args([
            "atlas",
            "query",
            "hosting",
            "nothing-like-it",
            "--root",
            root.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("no part matches"));
}

struct Session {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    id: u64,
}

impl Session {
    fn start(root: &Path) -> Session {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rosetta"))
            .args(["mcp", root.to_str().unwrap()])
            .env("ROSETTA_AGENT", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut s = Session {
            child,
            stdin,
            stdout,
            id: 0,
        };
        let init = s.request("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}));
        assert_eq!(init["result"]["serverInfo"]["name"], "rosetta");
        writeln!(
            s.stdin,
            "{}",
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"})
        )
        .unwrap();
        s
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        writeln!(
            self.stdin,
            "{}",
            json!({"jsonrpc": "2.0", "id": self.id, "method": method, "params": params})
        )
        .unwrap();
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["id"], self.id, "{v}");
        v
    }

    fn tool(&mut self, name: &str, args: Value) -> Value {
        let v = self.request("tools/call", json!({"name": name, "arguments": args}));
        assert!(v["result"]["isError"].is_null(), "{name}: {v}");
        v["result"]["structuredContent"].clone()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

#[test]
fn an_agent_answers_the_five_questions_over_mcp_alone() {
    let (_t, root) = mealplot();
    let mut s = Session::start(&root);
    let tools = s.request("tools/list", json!({}));
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for t in [
        "atlas_hosting",
        "atlas_flow",
        "atlas_blast",
        "atlas_externals",
        "atlas_owns",
        "propose_why",
    ] {
        assert!(names.contains(&t), "{names:?}");
    }
    let v = s.tool("atlas_hosting", json!({"part": "mealplot"}));
    assert_eq!(v["runs_on"][0]["provider"], "vercel");
    let v = s.tool("atlas_flow", json!({"subject": "checkout"}));
    assert_eq!(v["steps"][2]["id"], "ext:stripe");
    let v = s.tool("atlas_externals", json!({"data": true}));
    assert!(ids(&v, "externals").contains(&"ext:stripe".to_string()));
    let v = s.tool("atlas_owns", json!({"team": "@mealplot/web"}));
    assert!(ids(&v, "parts").contains(&"svc:mealplot".to_string()));
    // The cache question, on the product that has one.
    let mut m = Session::start(&fixtures().join("microservices/repo"));
    let v = m.tool("atlas_blast", json!({"part": "store:redis"}));
    assert!(
        v["summary"].as_str().unwrap().starts_with("If redis fails"),
        "{v}"
    );
    // Unknown tools and bad arguments are errors, not crashes.
    let v = s.request(
        "tools/call",
        json!({"name": "atlas_hosting", "arguments": {}}),
    );
    assert_eq!(v["result"]["isError"], true);

    // Writes are proposals.
    let v = s.tool(
        "propose_why",
        json!({"part": "svc:weekly-digest", "text": "Runs next to the data it reads."}),
    );
    assert_eq!(v["status"], "proposed");
    // The weekly digest belongs to the fixture's `digest` domain.
    let domain = std::fs::read_to_string(root.join(".rosetta/domains/digest.toml")).unwrap();
    assert!(
        domain.contains("status = \"proposed\"") && domain.contains("author = \"agent\""),
        "{domain}"
    );
    let v = s.tool("propose_term", json!({"term": "digest", "definition": "The weekly email of a subscriber's plan.", "refs": ["svc:weekly-digest"]}));
    assert_eq!(v["status"], "proposed");
    let g = std::fs::read_to_string(root.join(".rosetta/glossary.toml")).unwrap();
    assert!(g.contains("status = \"proposed\""));
    assert!(
        !names.iter().any(|n| n.starts_with("accept")),
        "no tool accepts"
    );
}

#[test]
fn atlas_md_is_deterministic_and_leaves_out_proposals() {
    let gov = fixtures().join("governed/repo");
    let md = std::fs::read_to_string(gov.join("ATLAS.md")).unwrap();
    // The governed fixture's whys are agent proposals: not in ATLAS.md yet.
    assert!(
        !md.contains("Card payments; the team already knew its API."),
        "{md}"
    );
    assert!(md.contains("```mermaid\nflowchart LR") && md.contains("## Containers and hosting"));
    for f in ["governed/repo", "small-product/repo", "glossary/repos/pass"] {
        let o = Command::new(env!("CARGO_BIN_EXE_rosetta"))
            .args([
                "atlas",
                "build",
                fixtures().join(f).to_str().unwrap(),
                "--check",
            ])
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "{f}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
    }
    let doc = |p: &Path| {
        Command::new(env!("CARGO_BIN_EXE_rosetta"))
            .args(["atlas", "doc", p.to_str().unwrap()])
            .output()
            .unwrap()
            .stdout
    };
    let sp = fixtures().join("small-product/repo");
    assert_eq!(doc(&sp), doc(&sp));
    let text = String::from_utf8(doc(&sp)).unwrap();
    assert!(
        text.contains("## Tours") && text.contains("sequenceDiagram"),
        "the checkout tour is in ATLAS.md"
    );
}
