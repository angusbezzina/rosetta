use super::*;
use crate::{Bundle, server::Config};
use rpc::Kind;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/governed/repo")
}

fn server() -> Arc<Server> {
    from_root(root())
}

fn from_root(root: PathBuf) -> Arc<Server> {
    Server::new(Config {
        root,
        addr: "127.0.0.1:0".parse().unwrap(),
        by: "test".into(),
        today: "2026-12-20".into(),
        editor: String::new(),
        study: None,
        results: None,
    })
    .unwrap()
}

#[test]
fn journey_references_are_bound_to_shared_steps() {
    let server = from_root(root().join("../../small-product/repo"));
    let b = Bundle::deserialize(&server.live.lock().unwrap().bundle).unwrap();
    let scope = Context {
        tour: Some("checkout".into()),
        step: Some(2),
        ..Context::default()
    };
    let facts = Evidence::from_bundle(b.clone(), &scope).unwrap();
    assert_eq!(
        facts.references("[tour:checkout#2] [tour:checkout#99] [tour:absent]"),
        vec![json!({"kind":"tour","id":"checkout","step":2})]
    );
    assert!(
        Evidence::from_bundle(
            b,
            &Context {
                step: Some(99),
                ..scope
            }
        )
        .is_err()
    );
}

#[test]
fn origin_is_mandatory_and_must_match_exactly() {
    let mut h = HeaderMap::new();
    h.insert(header::HOST, "localhost:4317".parse().unwrap());
    assert!(!local(&h));
    for value in [
        "null",
        "http://localhost:9999",
        "https://example.com",
        "file://localhost:4317",
    ] {
        h.insert(header::ORIGIN, value.parse().unwrap());
        assert!(!local(&h));
    }
    h.insert(header::ORIGIN, "http://localhost:4317".parse().unwrap());
    assert!(local(&h));
    assert!(
        serde_json::from_value::<Request>(
            json!({"type":"connect","provider":"codex","args":["x"]})
        )
        .is_err()
    );
}

#[test]
fn consent_is_field_scoped_and_does_not_include_hidden_content() {
    let server = server();
    let mut b = Bundle::deserialize(&server.live.lock().unwrap().bundle).unwrap();
    b.view.hidden.push("ext:stripe".into());
    let db = b
        .graph
        .nodes
        .iter_mut()
        .find(|n| n.id.as_str() == "store:db")
        .unwrap();
    db.attrs.insert("restricted".into(), true);
    db.attrs.insert("canary".into(), "sensitive");
    let read = |context: Value| {
        Evidence::from_bundle(b.clone(), &serde_json::from_value(context).unwrap())
    };
    let facts = read(json!({"repo":true})).unwrap();
    let prompt = facts.prompt("Which service?").unwrap();
    assert!(prompt.contains("svc:shop-api"));
    for forbidden in [
        "store:db",
        "ext:stripe",
        "sensitive",
        ".rosetta/",
        "manifest",
        "proposed",
        "file://",
    ] {
        assert!(!prompt.contains(forbidden), "{prompt}");
    }
    assert!(read(json!({"sel":"ext:stripe"})).is_err());
    assert!(read(json!({"sel":"store:db"})).is_err());
    assert!(read(json!({"tour":"unknown"})).is_err());
    let empty = read(json!({})).unwrap();
    assert!(!empty.prompt("?").unwrap().contains("shop-api"));
    assert!(empty.references("[part:svc:shop-api]").is_empty());
    let scoped = read(json!({"sel":"svc:shop-api"})).unwrap();
    assert!(!scoped.prompt("?").unwrap().contains("repository\":"));
    assert_eq!(
        scoped
            .references("[part:svc:shop-api] [part:svc:invented] [part:ext:stripe]")
            .len(),
        1
    );
    b.redacted = true;
    assert!(Evidence::from_bundle(b, &Context::default()).is_err());
}

#[tokio::test]
async fn missing_and_project_owned_executables_are_refused() {
    let mut p = Provider {
        id: "acp",
        name: "ACP",
        kind: Kind::Acp,
        path: root().join("missing"),
    };
    assert!(Agent::open(&p, &root()).await.is_err());
    p.path = root().join(".rosetta/atlas.toml");
    assert!(Agent::open(&p, &root()).await.is_err());
}

#[cfg(unix)]
mod session_tests {
    use super::*;
    use axum::{Router, routing::get};
    use hyper_util::{rt::TokioIo, service::TowerToHyperService};
    use tokio_tungstenite::{WebSocketStream, client_async, tungstenite::Message as ClientMessage};

    type Client = WebSocketStream<tokio::io::DuplexStream>;

    async fn open(agent: Kind) -> (Client, Arc<Server>) {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/agent.py");
        let provider = Provider {
            id: "fixture",
            name: "Fixture",
            kind: agent,
            path: fixture,
        };
        let server = server();
        let s = server.clone();
        let (stream, io) = tokio::io::duplex(8192);
        let app = Router::new().route(
            "/",
            get(move |up: WebSocketUpgrade| async move {
                up.on_upgrade(move |socket| session(socket, s, vec![provider]))
            }),
        );
        tokio::spawn(
            hyper::server::conn::http1::Builder::new()
                .serve_connection(TokioIo::new(io), TowerToHyperService::new(app))
                .with_upgrades(),
        );
        let (mut client, _) = client_async("ws://localhost/", stream).await.unwrap();
        let hello = next(&mut client).await;
        assert_eq!(
            hello,
            json!({"type":"hello","rev":1,"providers":[{"id":"fixture","name":"Fixture"}]})
        );
        send_request(&mut client, json!({"type":"connect","provider":"fixture"})).await;
        let ready = next(&mut client).await;
        assert_eq!(ready["type"], "ready", "{ready}");
        (client, server)
    }

    async fn send_request(client: &mut Client, event: Value) {
        client
            .send(ClientMessage::Text(event.to_string().into()))
            .await
            .unwrap();
    }
    async fn ask(client: &mut Client, id: u64, question: &str, context: Value) {
        send_request(
            client,
            json!({"type":"ask","rev":1,"id":id,"question":question,"context":context}),
        )
        .await;
    }
    async fn next(client: &mut Client) -> Value {
        let msg = timeout(Duration::from_secs(10), client.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        serde_json::from_str(msg.to_text().unwrap()).unwrap()
    }

    #[tokio::test]
    async fn stalled_turn_times_out() {
        let (mut c, _s) = open(Kind::Acp).await;
        ask(&mut c, 1, "wait", json!({})).await;
        assert_eq!(next(&mut c).await["type"], "delta");
        tokio::time::pause();
        tokio::time::advance(TURN_TIMEOUT + Duration::from_secs(1)).await;
        tokio::time::resume();
        assert_eq!(next(&mut c).await["message"], TIMED_OUT);
    }

    #[tokio::test]
    async fn both_transports_stream_follow_up_cancel_and_restart_in_isolation() {
        for kind in [Kind::Codex, Kind::OpenCode, Kind::Acp] {
            let (mut c, s) = open(kind).await;
            for id in 1..=2 {
                ask(&mut c, id, "Which part?", json!({"sel":"svc:shop-api"})).await;
                let first = next(&mut c).await;
                assert_eq!(
                    first,
                    json!({"type":"delta","id":id,"text":format!("Turn {id}. ")})
                );
                assert_eq!(next(&mut c).await["type"], "delta");
                assert_eq!(
                    next(&mut c).await,
                    json!({"type":"done","id":id,"refs":[{"kind":"part","id":"svc:shop-api"}]})
                );
            }
            ask(&mut c, 3, "wait", json!({})).await;
            assert_eq!(next(&mut c).await["text"], "Turn 1. ");
            send_request(&mut c, json!({"type":"cancel","id":3})).await;
            assert_eq!(next(&mut c).await, json!({"type":"cancelled","id":3}));
            ask(&mut c, 4, "Which part?", json!({})).await;
            assert_eq!(next(&mut c).await["text"], "Turn 1. ");
            assert!(
                next(&mut c).await["text"]
                    .as_str()
                    .unwrap()
                    .contains("no part shared")
            );
            assert_eq!(next(&mut c).await["refs"], json!([]));
            s.tx.send("changed".into()).unwrap();
            assert_eq!(next(&mut c).await["message"], CHANGED);
        }
    }

    #[tokio::test]
    async fn denied_requests_and_bad_replies_are_terminal_and_sanitized() {
        let (mut c, _s) = open(Kind::OpenCode).await;
        for (i, question) in ["permission", "malformed", "failure"]
            .into_iter()
            .enumerate()
        {
            ask(&mut c, i as u64, question, json!({})).await;
            let error = next(&mut c).await;
            assert_eq!(error["type"], "error");
            assert_eq!(error["id"], i);
            assert!(!error.to_string().contains("sensitive-log"));
        }
        send_request(
            &mut c,
            json!({"type":"ask","rev":99,"id":123,"question":"?","context":{}}),
        )
        .await;
        assert_eq!(next(&mut c).await["message"], CHANGED);
    }
}
