//! End-to-end counterexamples for product discovery. Repository inputs are data only.
use rosetta_extract::extractors::{manifests::Manifests, products::Products};
use rosetta_extract::{Context, Extractor, run};
use rosetta_ir::{Id, Kind, RecordKind};

fn fixture(files: &[(&str, &str)]) -> (tempfile::TempDir, Context) {
    let tmp = tempfile::tempdir().unwrap();
    for (p, s) in files {
        let f = tmp.path().join(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, s).unwrap();
    }
    let cx = Context::scan(tmp.path(), None, &[]).unwrap();
    (tmp, cx)
}

fn id(s: &str) -> Id {
    Id::parse(s).unwrap()
}

#[test]
fn technology_and_executable_stubs_compose_without_promoting_a_library() {
    let orders: [[&dyn Extractor; 2]; 2] = [[&Manifests, &Products], [&Products, &Manifests]];
    for dep in ["tonic = '1'", ""] {
        let (_tmp, cx) = fixture(&[
            (
                "web/package.json",
                r#"{"name":"web","dependencies":{"next":"1"}}"#,
            ),
            (
                "shell/Cargo.toml",
                &format!("[package]\nname='shell'\n[dependencies]\nclap='4'\n{dep}"),
            ),
            (
                "shell/src/main.rs",
                "fn main(){ match cmd {\nCommand::Mcp(args) => run(args),\n} }",
            ),
            (
                "agent/Cargo.toml",
                &format!("[package]\nname='agent'\n[dependencies]\n{dep}"),
            ),
            ("agent/src/main.rs", "fn main(){}"),
            (
                "common/package.json",
                r#"{"name":"common","dependencies":{"stripe":"1"}}"#,
            ),
            ("common/index.ts", "import Stripe from 'stripe';"),
        ]);
        for order in &orders {
            let mut result = run(&cx, order).unwrap();
            for (name, kind) in [("shell", Kind::Entry), ("agent", Kind::Service)] {
                let node = result.graph.node(&id(&format!("svc:{name}"))).unwrap();
                assert_eq!(node.kind, kind);
                assert_eq!(node.path.as_deref(), Some(name));
                if name == "shell" {
                    assert_eq!(node.attrs["platforms"], "mcp");
                }
                assert_eq!(
                    node.attrs.get("technologies").map(|x| x.as_str()),
                    (!dep.is_empty()).then_some("gRPC")
                );
                for expected in if dep.is_empty() {
                    vec!["products"]
                } else {
                    vec!["products", "manifests"]
                } {
                    assert!(
                        node.provenance
                            .iter()
                            .any(|p| p.by.as_deref() == Some(expected)
                                && p.evidence[0].file == format!("{name}/Cargo.toml"))
                    );
                }
            }
            assert!(result.graph.node(&id("svc:common")).is_none());
            assert!(
                result
                    .records
                    .iter()
                    .any(|r| r.kind == RecordKind::Uses && r.part == Some(id("svc:common")))
            );
            let before = result.to_json();
            rosetta_link::link(&mut result.graph, &mut result.records);
            assert_eq!(before, result.to_json());
        }
    }
}

#[test]
fn platform_evidence_distinguishes_mobile_desktop_and_generated_extensions() {
    let (_tmp, cx) = fixture(&[
        (
            "native/package.json",
            r#"{"name":"mobile","dependencies":{"@tauri-apps/api":"2","react-dom":"19","vite":"6"}}"#,
        ),
        (
            "native/src-tauri/tauri.conf.json",
            "{\n\"bundle\": {\n\"iOS\": {\"developmentTeam\":\"secret-canary\"}}}",
        ),
        (
            "native/src-tauri/Cargo.toml",
            "[package]\nname='mobile-host'",
        ),
        ("native/src-tauri/src/main.rs", "fn main(){}"),
        ("desktop/package.json", r#"{"name":"desktop"}"#),
        ("desktop/src-tauri/tauri.conf.json", "{}"),
        (
            "dual/package.json",
            r#"{"name":"dual","scripts":{"phone":"tauri ios build","release":"tauri build"}}"#,
        ),
        ("dual/src-tauri/tauri.conf.json", "{}"),
        (
            "web/package.json",
            r#"{"name":"web","dependencies":{"next":"1"}}"#,
        ),
        (
            "studio/package.json",
            r#"{"name":"studio","devDependencies":{"electron":"1"}}"#,
        ),
        (
            "expo/package.json",
            r#"{"name":"expo","dependencies":{"expo":"1"}}"#,
        ),
        ("classic/package.json", r#"{"name":"classic"}"#),
        ("classic/public/manifest.json", r#"{"manifest_version":2}"#),
        (
            "extend/package.json",
            r#"{"name":"extend","devDependencies":{"wxt":"1"},"scripts":{"build":"wxt build","build:firefox":"wxt build -b firefox","build:safari":"bash scripts/safari.sh"}}"#,
        ),
        (
            "extend/wxt.config.ts",
            "export default defineConfig({ manifestVersion:3 })",
        ),
        (
            "extend/src/entrypoints/background.ts",
            "export default defineBackground(() => {})",
        ),
        (
            "extend/scripts/safari.sh",
            "# Never run this script\nbunx wxt build --browser=safari",
        ),
        (
            "unused/package.json",
            r#"{"name":"unused","devDependencies":{"wxt":"1","@tauri-apps/api":"1"}}"#,
        ),
        (
            "unknown/package.json",
            r#"{"name":"unknown","devDependencies":{"wxt":"1"},"scripts":{"build":"wxt build -b $BROWSER"}}"#,
        ),
        ("unknown/wxt.config.ts", "export default defineConfig({})"),
    ]);
    let result = run(&cx, &[&Products]).unwrap();
    let graph = &result.graph;
    graph.validate().unwrap();
    for (name, ships, targets) in [
        ("mobile", "mobile", "ios"),
        ("dual", "desktop,mobile", "desktop,ios"),
        ("desktop", "desktop", "desktop"),
        ("extend", "extension", "chrome,firefox,safari"),
        ("web", "app", "web"),
        ("classic", "extension", "browser"),
        ("studio", "desktop", "desktop"),
        ("expo", "mobile", "mobile"),
    ] {
        let node = graph.node(&id(&format!("svc:{name}"))).unwrap();
        assert_eq!(node.attrs["ships_as"], ships);
        assert_eq!(node.attrs["platforms"], targets);
        assert_eq!(node.kind, Kind::Frontend);
    }
    let proves = |name: &str, file: &str, line: u32| {
        graph
            .node(&id(name))
            .unwrap()
            .provenance
            .iter()
            .flat_map(|p| &p.evidence)
            .any(|ev| ev.file == file && ev.line == Some(line))
    };
    assert!(proves("svc:mobile", "native/src-tauri/tauri.conf.json", 3));
    assert!(proves("svc:extend", "extend/scripts/safari.sh", 2));
    assert!(graph.node(&id("svc:unused")).is_none());
    assert!(
        !graph
            .node(&id("svc:unknown"))
            .unwrap()
            .attrs
            .contains_key("platforms")
    );
    assert!(graph.nodes.iter().all(|n| n.id != id("svc:mobile-host")));
    assert!(
        graph
            .node(&id("svc:mobile"))
            .unwrap()
            .aliases
            .contains(&id("svc:mobile-host"))
    );
    assert!(!result.to_json().contains("secret-canary"));
}

#[test]
fn one_executable_multiple_launches_keep_their_own_edges() {
    let main = r#"#[derive(Subcommand)]
enum Command { Api, Sync, Notify }
match command {
    Command::Api => api(),
    Command::Sync => sync::run(),
    Command::Notify => notify::run(),
}"#;
    for roles in [
        r#""sync" | "notify""#,
        r#""notify" | "sync""#,
        r#""sync" | "other""#,
    ] {
        let (_tmp, cx) = fixture(&[
            (
                "server/Cargo.toml",
                "[package]\nname='mail'\n[dependencies]\nclap='4'",
            ),
            ("server/src/main.rs", main),
            (
                "server/Dockerfile",
                "FROM scratch\nENTRYPOINT [\"/bin/mail\"]\nCMD [\"api\"]",
            ),
            (
                "server/src/sync/mod.rs",
                "fn run() { reqwest::get(env::var(\"SEARCH_URL\")); }",
            ),
            (
                "server/src/notify/mod.rs",
                "fn run() { reqwest::get(env::var(\"POST_URL\")); }",
            ),
            ("search/Dockerfile", "FROM scratch"),
            ("search/package.json", r#"{"name":"search"}"#),
            ("post/Dockerfile", "FROM scratch"),
            ("post/package.json", r#"{"name":"post"}"#),
            ("infra/Pulumi.yaml", "name: letter\nruntime: nodejs"),
            (
                "infra/launch.ts",
                &format!(
                    "type Role = {roles};\nfunction plan(kind: Role) {{return {{\n  image: IMAGE,\n  args: [kind],\n}}}}"
                ),
            ),
        ]);
        let result = rosetta_extract::extract_repo(&cx.root, None, &[]).unwrap();
        let graph = &result.graph;
        graph.validate().unwrap();
        if roles.contains("other") {
            assert!(
                result
                    .records
                    .iter()
                    .any(|r| r.kind == RecordKind::Triage && r.name.starts_with("launch:"))
            );
            assert!(graph.node(&id("svc:mail-sync")).is_none());
            continue;
        }
        for (name, role) in [
            ("svc:mail", "api"),
            ("svc:mail-sync", "sync"),
            ("svc:mail-notify", "notify"),
        ] {
            let n = graph.node(&id(name)).unwrap();
            assert_eq!(n.attrs["runtime_role"], role);
            assert_eq!(n.attrs["executable"], "svc:mail");
        }
        for (name, target) in [
            ("svc:mail-sync", "svc:search"),
            ("svc:mail-notify", "svc:post"),
        ] {
            let owners: Vec<_> = graph
                .edges
                .iter()
                .filter(|e| e.to == id(target))
                .map(|e| e.from.as_str())
                .collect();
            assert_eq!(owners, [name]);
        }
    }
}

#[test]
fn workflow_scope_and_stages_are_not_runtime_observations() {
    let (_tmp, cx) = fixture(&[
        ("labs/toy/package.json", r#"{"name":"toy","bin":"toy.js"}"#),
        (
            "tests/fake/package.json",
            r#"{"name":"fake","bin":"fake.js"}"#,
        ),
        (
            "device/package.json",
            r#"{"name":"device","dependencies":{"expo":"1"}}"#,
        ),
        ("cli/package.json", r#"{"name":"cli","bin":"cli.js"}"#),
        (
            "utility/package.json",
            r#"{"name":"utility","dependencies":{"vite":"1","react-dom":"1"}}"#,
        ),
        ("build-input/package.json", r#"{"name":"build-input"}"#),
        ("build-input/Dockerfile", "FROM scratch"),
        (
            "edge/wrangler.jsonc",
            r#"{"name":"relay","env":{"staging":{},"shadow":{}}}"#,
        ),
        (
            "site/package.json",
            r#"{"name":"site","dependencies":{"next":"1"}}"#,
        ),
        ("site/next.config.js", "export default {}"),
        (
            ".github/workflows/release.yml",
            "jobs:\n  build:\n    steps:\n      - run: docker build -t local/test build-input\n      - run: gh release create v1\n      - run: wrangler deploy --dry-run\n      - if: false\n        run: wrangler deploy\n",
        ),
    ]);
    let result = rosetta_extract::extract_repo(&cx.root, None, &[]).unwrap();
    let graph = &result.graph;
    graph.validate().unwrap();
    for (name, scope) in [
        ("toy", "lab"),
        ("fake", "test"),
        ("cli", "release"),
        ("utility", "unknown"),
        ("device", "local"),
        ("build-input", "build-only"),
    ] {
        assert_eq!(
            graph.node(&id(&format!("svc:{name}"))).unwrap().attrs["scope"],
            scope
        );
    }
    assert!(graph.edges.iter().any(
        |e| e.from == id("svc:site") && e.attrs.get("status").is_some_and(|s| s == "proposed")
    ));
    assert!(!graph.edges.iter().any(|e| e.to == id("svc:relay")));
    for name in ["staging", "shadow"] {
        assert!(graph.edges.iter().any(|e| e.from == id("svc:relay")
            && e.to == id(&format!("env:cloudflare-{name}"))
            && e.attrs["status"] == "configured"));
    }
    for name in ["toy", "fake", "build-input"] {
        assert!(
            !graph
                .edges
                .iter()
                .any(|e| e.from == id("actor:user") && e.to == id(&format!("svc:{name}")))
        );
        assert!(result.records.iter().any(|r| r.kind == RecordKind::Triage
            && r.name == format!("scope:svc:{name}")
            && !r.evidence.file.is_empty()));
    }
}

#[test]
fn match_local_clients_to_handlers_and_keep_in_process_work_on_the_phone() {
    let (_tmp, cx) = fixture(&[
        (
            "desktop/package.json",
            r#"{"name":"desktop","dependencies":{"electron":"1","@grpc/grpc-js":"1"}}"#,
        ),
        (
            "desktop/main.ts",
            r#"import grpc from '@grpc/grpc-js';
import { BrowserWindow } from 'electron';
function createInboxWindow() { return new BrowserWindow(); }
new MailClient('unix:/do-not-emit-this-path');"#,
        ),
        (
            "agent/Cargo.toml",
            "[package]\nname='agent'\n[dependencies]\ntonic='1'",
        ),
        (
            "agent/src/main.rs",
            r#"router.add_service(MailServer::new(agent));
TcpListener::bind("127.0.0.1:6404");"#,
        ),
        ("addon/package.json", r#"{"name":"addon"}"#),
        ("addon/manifest.json", r#"{"manifest_version":3}"#),
        (
            "addon/main.js",
            "fetch('http://127.0.0.1:6404/private?arg=secret-canary');\nfetch('http://127.0.0.1:6123/missing');",
        ),
        (
            "phone/package.json",
            r#"{"name":"phone","dependencies":{"@tauri-apps/api":"1"}}"#,
        ),
        (
            "phone/main.ts",
            "import {invoke} from '@tauri-apps/api/core';\ninvoke('store');",
        ),
        (
            "phone/src-tauri/tauri.conf.json",
            r#"{"bundle":{"iOS":{}}}"#,
        ),
        (
            "phone/src-tauri/Cargo.toml",
            "[package]\nname='phone-native'\n[dependencies]\ntonic='1'",
        ),
        (
            "phone/src-tauri/src/main.rs",
            "#[tauri::command]\nfn store(){}",
        ),
        (
            "browser/package.json",
            r#"{"name":"browser","dependencies":{"next":"1"}}"#,
        ),
        (
            "browser/main.ts",
            r#"fetch(process.env.ACCOUNT_URL);
new WebSocket(process.env.LIVE_URL);
// A placeholder composer reads a feature setting but sends nothing.
function composer() { const endpoint = process.env.AGENT_URL; return "Coming soon"; }"#,
        ),
        (
            "browser/api/connect.test.ts",
            "fetch(process.env.AGENT_URL);",
        ),
        (
            "account/package.json",
            r#"{"name":"account","dependencies":{"next":"1"}}"#,
        ),
        ("live/wrangler.toml", "name='live'"),
    ]);
    let result = rosetta_extract::extract_repo(&cx.root, None, &[]).unwrap();
    result.graph.validate().unwrap();
    for (from, to, protocol) in [
        ("desktop", "agent", "grpc"),
        ("addon", "agent", "loopback-http"),
        ("browser", "account", "http"),
        ("browser", "live", "websocket"),
    ] {
        let e = result
            .graph
            .edges
            .iter()
            .find(|e| e.from.slug() == from && e.to.slug() == to)
            .unwrap_or_else(|| panic!("{from} -> {to} absent"));
        assert_eq!(e.attrs["protocol"], protocol);
        assert!(!e.provenance[0].evidence.is_empty());
        if to == "agent" {
            assert_eq!(e.provenance[0].evidence.len(), 2);
        }
    }
    let phone = result.graph.node(&id("svc:phone")).unwrap();
    assert!(
        result
            .records
            .iter()
            .any(|r| r.kind == RecordKind::EntryPoint
                && r.part == Some(id("svc:desktop"))
                && r.name == "createInboxWindow")
    );
    assert!(result.records.iter().any(|r| r.kind == RecordKind::Config
        && r.name == "AGENT_URL"
        && r.evidence.file == "browser/main.ts"));
    assert_eq!(phone.attrs["adapter"], "Tauri in-process");
    assert_eq!(phone.path.as_deref(), Some("phone"));
    assert!(!result.graph.edges.iter().any(
        |e| e.from.slug() == "phone" || (e.from.slug() == "browser" && e.to.slug() == "agent")
    ));
    for canary in ["secret-canary", "do-not-emit-this-path"] {
        assert!(!result.to_json().contains(canary));
    }
    assert!(
        result
            .records
            .iter()
            .any(|r| r.kind == RecordKind::Triage && r.name.contains("loopback-http:6123"))
    );
    std::fs::write(
        cx.root.join("account/main.ts"),
        "app.listen(6404,'localhost');",
    )
    .unwrap();
    let ambiguous = rosetta_extract::extract_repo(&cx.root, None, &[]).unwrap();
    assert!(
        ambiguous
            .records
            .iter()
            .any(|r| r.kind == RecordKind::Triage
                && r.name.contains("loopback-http:6404")
                && r.targets.len() == 2)
    );
    assert!(
        !ambiguous
            .graph
            .edges
            .iter()
            .any(|e| e.from.slug() == "addon" && e.to.slug() == "agent")
    );
}

#[test]
fn provider_requests_and_callbacks_have_different_evidence_from_configuration() {
    let (_tmp, cx) = fixture(&[
        (
            "site/package.json",
            r#"{"name":"site","dependencies":{"next":"1","stripe":"1","twilio":"1","@clerk/react":"1"}}"#,
        ),
        (
            "site/index.ts",
            r#"import {Clerk} from '@clerk/react';
import OpenAI from "npm:openai@4";
const optional = process.env.RESEND_API_KEY;
fetch("https://api.clerk.com/v1/users?token=secret-canary");
fetch("https://calendar.googleapis.com/calendar/v3");
fetch("https://api.sandbox.push.apple.com/3/device/secret-canary");"#,
        ),
        (
            "site/api/billing.ts",
            "import Stripe from 'stripe';\nstripe.webhooks.constructEvent(body,signature,secret);",
        ),
        ("site/tests/mock.ts", "fetch('https://api.twilio.com/');"),
        (
            "shared/package.json",
            r#"{"name":"shared","dependencies":{"resend":"1"}}"#,
        ),
        ("shared/main.ts", "import { Resend } from 'resend';"),
    ]);
    let result = rosetta_extract::extract_repo(&cx.root, None, &[]).unwrap();
    result.graph.validate().unwrap();
    let edge = |from: &str, to: &str| {
        result
            .graph
            .edges
            .iter()
            .find(|e| e.from.slug() == from && e.to.slug() == to)
    };
    for (target, purpose, basis) in [
        ("clerk", "auth", "request"),
        ("google-calendar", "calendar", "request"),
        ("apns", "notifications", "request"),
        ("twilio", "messaging", "dependency"),
        ("openai", "ai", "import"),
        ("resend", "email", "configuration"),
    ] {
        let e = edge("site", target).unwrap_or_else(|| panic!("site -> {target} absent"));
        assert_eq!(e.attrs["purpose"], purpose);
        assert_eq!(e.attrs["basis"], basis);
        if basis != "request" {
            assert!(
                !e.provenance
                    .iter()
                    .any(|p| p.by.as_deref() == Some("linker"))
            );
        }
    }
    assert_eq!(edge("stripe", "site").unwrap().attrs["basis"], "webhook");
    assert!(edge("site", "stripe").is_none());
    assert!(edge("shared", "resend").is_none());
    assert!(
        result
            .records
            .iter()
            .any(|r| r.kind == RecordKind::Uses && r.part == Some(id("svc:shared")))
    );
    assert!(!result.to_json().contains("secret-canary"));
}

#[test]
fn private_replica_index_and_shared_databases_never_imply_publication() {
    let (_tmp, cx) = fixture(&[
        (
            "phone/package.json",
            r#"{"name":"phone","dependencies":{"expo":"1"}}"#,
        ),
        (
            "phone/cache.py",
            r#"
import sqlite3
db = sqlite3.connect("secret-canary")
db.execute("INSERT INTO pending_messages VALUES (?)")
db.execute("CREATE VIRTUAL TABLE history USING fts5(body)")
db.execute("SELECT body FROM history")
"#,
        ),
        (
            "desktop/package.json",
            r#"{"name":"desktop","dependencies":{"electron":"1"}}"#,
        ),
        (
            "desktop/cache.py",
            r#"
import sqlite3
db = sqlite3.connect("secret-canary")
db.execute("SELECT body FROM pending_messages")
"#,
        ),
        ("api/package.json", r#"{"name":"api"}"#),
        ("api/Dockerfile", "FROM scratch"),
        (
            "api/main.py",
            r#"
import google.cloud.tasks as cloud_tasks
conn.execute("INSERT INTO outbox VALUES (?)")
cloud_tasks.create_task(request)
s3.put_object(Bucket=UPLOADS_BUCKET, Body=attachment)
"#,
        ),
        (
            "ambiguous/package.json",
            r#"{"name":"ambiguous","bin":"main.py"}"#,
        ),
        ("ambiguous/Dockerfile", "FROM scratch"),
        (
            "ambiguous/main.py",
            r#"conn.execute("SELECT * FROM users")"#,
        ),
        ("edge/wrangler.toml", "name='edge'"),
        ("infra/Pulumi.yaml", "name: synthetic\nruntime: nodejs"),
        (
            "infra/index.ts",
            r#"import * as gcp from "@pulumi/gcp";
import * as docker from "@pulumi/docker";
const instance = new gcp.sql.DatabaseInstance("shared", {databaseVersion:"POSTGRES_16"});
const records = new gcp.sql.Database("records",{instance:instance.name});
const control = new gcp.sql.Database("control",{instance:instance.name});
const queue = new gcp.cloudtasks.Queue("wake",{});
const bucket = new gcp.storage.Bucket("uploads",{});
const image = new docker.Image("api-image",{build:{context:"../api"}});
const api = new gcp.cloudrunv2.Service("api",{template:{containers:[{image:image.imageName,database:records.name,queue:queue.name,bucket:bucket.name}]}});
"#,
        ),
    ]);
    let result = rosetta_extract::extract_repo(&cx.root, None, &[]).unwrap();
    let g = &result.graph;
    g.validate().unwrap();
    let access = |from: &str, kind: &str, to: &str| {
        g.edges
            .iter()
            .find(|e| e.from.slug() == from && e.kind.as_str() == kind && e.to.slug() == to)
    };
    for name in ["records", "control"] {
        let n = g.node(&id(&format!("store:{name}"))).unwrap();
        assert_eq!(n.attrs["backing"], "store:shared");
        assert_eq!(n.attrs["technology"], "postgres");
    }
    assert_eq!(
        access("phone", "writes", "phone-sqlite")
            .unwrap()
            .label
            .as_deref(),
        Some("pending")
    );
    assert!(access("desktop", "reads", "desktop-sqlite").is_some());
    assert!(access("phone", "reads", "phone-sqlite-index").is_some());
    assert_eq!(
        access("api", "writes", "records").unwrap().label.as_deref(),
        Some("outbox")
    );
    assert!(access("api", "writes", "uploads").is_some());
    assert!(access("api", "publishes", "wake").is_some());
    assert!(
        g.edges.iter().all(|e| e.to.slug() != "edge"
            && !(e.from.slug() == "ambiguous" && e.kind.as_str() == "reads"))
    );
    assert!(result.records.iter().any(|r| r.kind == RecordKind::Triage
        && r.part == Some(id("svc:ambiguous"))
        && r.targets.len() == 2));
    assert!(!result.to_json().contains("secret-canary"));
}
