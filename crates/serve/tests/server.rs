//! `rosetta atlas serve` end to end (E8): the viewer and bundle on
//! localhost only, live patches as files change, write-back as clean
//! diffs, and the review queue emptying on a rename.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use rosetta_serve::patch::{Op, Patch};
use rosetta_serve::server::{Config, Server};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tower::ServiceExt;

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

/// A copy of the governed fixture (it has an atlas), served on port 4317.
fn governed() -> (tempfile::TempDir, PathBuf, Arc<Server>) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("shop");
    copy_dir(&fixtures().join("governed/repo"), &root);
    let s = server(&root);
    (tmp, root, s)
}

fn server(root: &Path) -> Arc<Server> {
    Server::new(Config {
        root: root.to_path_buf(),
        addr: "127.0.0.1:4317".parse().unwrap(),
        by: "tester".into(),
        today: "2026-12-01".into(),
        editor: "vscode://file/{path}:{line}".into(),
        study: None,
        results: None,
    })
    .unwrap()
}

async fn call(s: &Arc<Server>, req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let r = s.router().oneshot(req).await.unwrap();
    let status = r.status();
    let headers = r.headers().clone();
    let body = r.into_body().collect().await.unwrap().to_bytes().to_vec();
    (status, headers, body)
}

fn get(path: &str, host: &str) -> Request<Body> {
    Request::builder()
        .uri(path)
        .header("host", host)
        .body(Body::empty())
        .unwrap()
}

fn post(path: &str, body: Value, origin: Option<&str>) -> Request<Body> {
    let mut b = Request::builder()
        .method("POST")
        .uri(path)
        .header("host", "localhost:4317")
        .header("content-type", "application/json");
    if let Some(o) = origin {
        b = b.header("origin", o);
    }
    b.body(Body::from(body.to_string())).unwrap()
}

#[tokio::test]
async fn serves_the_viewer_and_bundle_to_localhost_only() {
    let (_t, _root, s) = governed();
    let (st, h, body) = call(&s, get("/", "localhost:4317")).await;
    assert_eq!(st, StatusCode::OK);
    assert!(h["content-type"].to_str().unwrap().starts_with("text/html"));
    assert!(String::from_utf8_lossy(&body).contains(r#"<script type="module" src="app.js">"#));
    let (st, h, _) = call(&s, get("/app.js", "127.0.0.1:4317")).await;
    assert_eq!(st, StatusCode::OK);
    assert!(
        h["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/javascript")
    );
    let (st, h, body) = call(&s, get("/api/bundle", "localhost:4317")).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(h["x-rosetta-rev"], "1");
    let b: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(b["product"]["name"], "Shop");
    assert!(
        b["source"]["root"].as_str().unwrap().ends_with("shop"),
        "open-in-editor root"
    );
    // DNS rebinding: another host name is refused.
    let (st, _, _) = call(&s, get("/api/bundle", "evil.example:4317")).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _, _) = call(&s, get("/nope.js", "localhost:4317")).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn edits_need_the_same_origin_and_show_as_clean_diffs() {
    let (_t, root, s) = governed();
    let edit = json!({"op": "why", "part": "svc:shop-api", "text": "It is the only way in."});
    for origin in [None, Some("http://evil.example")] {
        let (st, _, _) = call(&s, post("/api/edit", edit.clone(), origin)).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{origin:?}");
    }
    let domain = root.join(".rosetta/domains/shop.toml");
    let before = std::fs::read_to_string(&domain).unwrap();
    let (st, _, body) = call(&s, post("/api/edit", edit, Some("http://localhost:4317"))).await;
    assert_eq!(st, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let r: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(r["files"], json!([".rosetta/domains/shop.toml"]));
    assert_eq!(r["rev"], 2, "the edit is live at once");
    let after = std::fs::read_to_string(&domain).unwrap();
    // Clean diff: the file only grew, at the end.
    assert!(after.starts_with(&before), "{after}");
    let added = &after[before.len()..];
    assert!(added.contains("target = \"svc:shop-api\""), "{added}");
    assert!(added.contains("status = \"proposed\""), "{added}");
    assert!(added.contains("by = \"tester\""), "{added}");
    // The bundle now has the note.
    let (_, _, body) = call(&s, get("/api/bundle", "localhost:4317")).await;
    let b: Value = serde_json::from_slice(&body).unwrap();
    assert!(
        b["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["text"] == "It is the only way in.")
    );

    // Every other edit kind.
    for e in [
        json!({"op": "decision", "parts": ["svc:shop-api"], "title": "Stay on Fly", "text": "One region is enough."}),
        json!({"op": "domain_name", "domain": "shop", "name": "Storefront"}),
        json!({"op": "boundary", "id": "db-guard", "text": "Only the API.", "from": "*", "to": "store:db", "except": ["svc:shop-api"]}),
        json!({"op": "domain", "part": "ext:stripe", "domain": "payments"}),
    ] {
        let (st, _, body) = call(
            &s,
            post("/api/edit", e.clone(), Some("http://localhost:4317")),
        )
        .await;
        assert_eq!(
            st,
            StatusCode::OK,
            "{e}: {}",
            String::from_utf8_lossy(&body)
        );
    }
    // A tour recorded in the viewer.
    let tour = json!({"op": "tour", "id": "Order flow", "title": "Order flow", "steps": [
        {"target": "svc:shop-api", "text": "Orders come in."},
        {"target": "store:db", "title": "Stored", "text": "Orders are kept."}
    ]});
    let (st, _, body) = call(&s, post("/api/edit", tour, Some("http://localhost:4317"))).await;
    assert_eq!(st, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let t = std::fs::read_to_string(root.join(".rosetta/tours/order-flow.toml")).unwrap();
    assert!(
        t.contains("id = \"order-flow\"")
            && t.contains("[[step]]")
            && t.contains("title = \"Stored\""),
        "{t}"
    );
    let atlas = std::fs::read_to_string(root.join(".rosetta/atlas.toml")).unwrap();
    assert!(atlas.contains("id = \"db-guard\""), "{atlas}");
    let pay = std::fs::read_to_string(root.join(".rosetta/domains/payments.toml")).unwrap();
    assert!(pay.contains("ext:stripe"), "{pay}");
    let shop = std::fs::read_to_string(&domain).unwrap();
    assert!(shop.contains("name = \"Storefront\""));
    assert!(
        !shop.contains("\"ext:stripe\", "),
        "moved out of shop: {shop}"
    );
    rosetta_overlay::load(&root.join(".rosetta")).expect("the overlay still validates");
    // A bad edit writes nothing.
    let (st, _, _) = call(
        &s,
        post(
            "/api/edit",
            json!({"op": "why", "part": "svc:ghost", "text": "x"}),
            Some("http://localhost:4317"),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn a_change_becomes_one_patch() {
    let (_t, root, s) = governed();
    let mut rx_rev = s.rev();
    std::fs::write(
        root.join("docker-compose.yml"),
        "services:\n  db:\n    image: postgres:16\n  cache:\n    image: redis:7\n",
    )
    .unwrap();
    let rev = s
        .rebuild(Some(&["docker-compose.yml".to_string()]))
        .unwrap();
    assert_eq!(rev, rx_rev + 1);
    rx_rev = rev;
    let (took, ran) = s.last_rebuild();
    assert!(ran.contains(&"compose"), "{ran:?}");
    assert!(
        !ran.contains(&"terraform"),
        "only affected extractors run: {ran:?}"
    );
    eprintln!("rebuilt in {took:?}");
    // No change, no patch.
    assert_eq!(s.rebuild(Some(&["README.md".to_string()])).unwrap(), rx_rev);
}

#[test]
fn patches_carry_only_what_changed() {
    let a = json!({"graph": {"nodes": [{"id": "svc:a"}], "edges": []}, "layouts": {"logical": {"parts": [{"id": "svc:a", "rect": {"x": 0}}]}}});
    let b = json!({"graph": {"nodes": [{"id": "svc:a"}, {"id": "svc:b"}], "edges": []}, "layouts": {"logical": {"parts": [{"id": "svc:a", "rect": {"x": 0}}, {"id": "svc:b", "rect": {"x": 3}}]}}});
    let ops = rosetta_serve::patch::diff(&a, &b);
    assert_eq!(ops.len(), 2);
    assert!(
        ops.iter()
            .all(|o| matches!(o, Op::Upsert { items, .. } if items.len() == 1))
    );
    let p = Patch {
        base: 1,
        rev: 2,
        ops,
    };
    let text = serde_json::to_string(&p).unwrap();
    assert!(text.contains("\"op\":\"upsert\""), "{text}");
}

#[test]
fn save_to_screen_is_under_half_a_second() {
    let (_t, root, s) = governed();
    let _w = s.watch().unwrap();
    let mut times = Vec::new();
    for i in 0..12 {
        let before = s.rev();
        let t = Instant::now();
        std::fs::write(
            root.join("docker-compose.yml"),
            format!(
                "services:\n  db:\n    image: postgres:{}\n  cache{i}:\n    image: redis:7\n",
                16 + i
            ),
        )
        .unwrap();
        while s.rev() == before {
            assert!(
                t.elapsed() < Duration::from_secs(5),
                "no patch after a save"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        times.push(t.elapsed());
    }
    times.sort();
    let p95 = times[times.len() * 95 / 100 - 1];
    eprintln!(
        "save to patch: p50 {:?}, p95 {:?}",
        times[times.len() / 2],
        p95
    );
    assert!(p95 < Duration::from_millis(500), "p95 {p95:?}");
}

#[tokio::test]
async fn the_review_queue_empties_on_the_rename_fixture() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("mealplot");
    copy_dir(&fixtures().join("small-product/repo"), &root);
    let overlay = root.join(".rosetta");
    // Start from an overlay of our own, not the fixture's.
    let _ = std::fs::remove_dir_all(&overlay);
    std::fs::create_dir_all(overlay.join("domains")).unwrap();
    std::fs::write(
        overlay.join("atlas.toml"),
        "[product]\nname = \"Mealplot\"\n",
    )
    .unwrap();
    std::fs::write(
        overlay.join("domains/planning.toml"),
        "id = \"planning\"\nname = \"Planning\"\nmembers = [\"svc:mealplot\"]\n\n[[why]]\ntarget = \"svc:mealplot\"\ntext = \"One app keeps the team small.\"\nby = \"owner\"\ndate = 2026-12-01\n",
    )
    .unwrap();
    // Rename the app and change it beyond recognition: no automatic relink.
    std::fs::write(
        root.join("package.json"),
        r#"{"name":"kitchen","version":"9.0.0","dependencies":{"left-pad":"1"}}"#,
    )
    .unwrap();
    let s = server(&root);
    let (_, _, body) = call(&s, get("/api/queue", "localhost:4317")).await;
    let q: Value = serde_json::from_slice(&body).unwrap();
    let items = q.as_array().unwrap();
    let orphan = items
        .iter()
        .find(|i| i["key"] == "orphan:svc:mealplot")
        .unwrap_or_else(|| panic!("{q}"));
    let target = orphan["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|c| c.starts_with("svc:"))
        .unwrap()
        .to_string();
    for item in items {
        let key = item["key"].as_str().unwrap();
        let e = if key == "orphan:svc:mealplot" {
            json!({"op": "resolve", "key": key, "answer": "accept", "value": target})
        } else {
            json!({"op": "resolve", "key": key, "answer": "ignore"})
        };
        let (st, _, body) = call(&s, post("/api/edit", e, Some("http://localhost:4317"))).await;
        assert_eq!(st, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    }
    let (_, _, body) = call(&s, get("/api/queue", "localhost:4317")).await;
    let q: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(q, json!([]), "queue empties");
    let planning = std::fs::read_to_string(overlay.join("domains/planning.toml")).unwrap();
    assert!(
        planning.contains(&format!("\"{target}\"")),
        "the why follows: {planning}"
    );
}

#[tokio::test]
async fn a_study_session_serves_its_plan_and_saves_answers() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("shop");
    copy_dir(&fixtures().join("governed/repo"), &root);
    let results = tmp.path().join("results");
    let s = Server::new(Config {
        root: root.clone(),
        addr: "127.0.0.1:4317".parse().unwrap(),
        by: "tester".into(),
        today: "2026-12-01".into(),
        editor: "x".into(),
        study: Some(r#"{"fixture":"governed","participant":1,"tasks":[{"id":"hosting","question":"Where?","view":"map"}]}"#.into()),
        results: Some(results.clone()),
    })
    .unwrap();
    let (_, _, body) = call(&s, get("/", "localhost:4317")).await;
    let page = String::from_utf8_lossy(&body);
    assert!(
        page.contains(
            r#"<script type="application/json" id="rosetta-study">{"fixture":"governed""#
        ),
        "{page}"
    );
    let answer = json!({"participant": 1, "fixture": "governed", "task": "hosting", "view": "map", "seconds": 12.5, "answer": "Fly", "strayed": []});
    let (st, _, _) = call(
        &s,
        post("/api/study", answer, Some("http://localhost:4317")),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let saved = std::fs::read_to_string(results.join("governed-p1.jsonl")).unwrap();
    assert!(saved.contains("\"answer\":\"Fly\""), "{saved}");
}

#[tokio::test]
async fn stale_proposal_does_not_write_to_a_new_revision() {
    let (_t, root, s) = governed();
    let file = root.join(".rosetta/domains/shop.toml");
    let before = std::fs::read(&file).unwrap();
    let mut request = post(
        "/api/edit",
        json!({"op": "why", "part": "svc:shop-api", "text": "Outdated."}),
        Some("http://localhost:4317"),
    );
    request
        .headers_mut()
        .insert("x-rosetta-rev", "0".parse().unwrap());
    let (status, _, body) = call(&s, request).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(String::from_utf8_lossy(&body).contains("latest revision"));
    assert_eq!(before, std::fs::read(&file).unwrap());
    assert_eq!(s.rev(), 1);
}
