//! Starter journeys are a view over local source. The graph stays untouched.
use rosetta_ir::{Edge, EdgeKind, Evidence, Graph, Id, Kind, Node, Provenance, Source};
use rosetta_serve::{
    Bundle,
    assemble::{Options, assemble},
    evidence::Resolution,
    query::{Ask, Atlas},
    redact,
};
use std::{fs, path::Path};

fn write(root: &Path, file: &str, src: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, src).unwrap();
}

fn node(name: &str, kind: Kind, ships: &str) -> Node {
    let mut node = Node::new(Id::parse(&format!("svc:{name}")).unwrap(), kind, name);
    node.path = Some(format!("tools/{name}"));
    node.attrs.insert("ships_as".into(), ships);
    node
}

fn bundle(root: &Path, g: &Graph, redact: bool, live: bool) -> Bundle {
    assemble(
        root,
        g.clone(),
        &Options {
            today: "2026-12-18",
            redact,
            source: live.then_some("editor"),
        },
    )
    .unwrap()
}

fn sample(root: &Path) -> Graph {
    let mut handheld = node("handheld", Kind::Frontend, "mobile");
    handheld.attrs.insert("platforms".into(), "ios");
    let mut worker = node("background", Kind::Worker, "binary");
    worker.path = Some("tools/suite/src/jobs".into());
    worker.attrs.insert("runtime_role".into(), "jobs");
    let nodes = vec![
        node("window", Kind::Frontend, "desktop"),
        handheld,
        node("webtools", Kind::Frontend, "extension"),
        node("finder", Kind::Entry, "cli"),
        node("browser", Kind::Frontend, "app"),
        node("accounts", Kind::Frontend, "app"),
        node("suite", Kind::Service, "binary"),
        worker,
    ];
    for (path, text) in [
        (
            "common/package.json",
            r#"{"name":"@example/controls","exports":{"./editor":"./components.ts"}}"#,
        ),
        (
            "common/components.ts",
            "export * from './NoteComposer.tsx';",
        ),
        (
            "common/NoteComposer.tsx",
            "export function NoteComposer() {\n  const submit = () => thread.sendMessage('CANARY');\n}",
        ),
        (
            "tools/window/main.tsx",
            "import { NoteComposer } from '@example/controls/editor';\nrender(<NoteComposer />);",
        ),
        (
            "tools/handheld/start.tsx",
            "import { NoteComposer } from '@example/controls/editor';\nrender(<NoteComposer />);",
        ),
        (
            "tools/handheld/notify.ts",
            "registerForRemoteNotifications(pushToken);",
        ),
        (
            "tools/webtools/capture.ts",
            "const selection = captureSelection();\nawait browser.saveClip(selection);",
        ),
        (
            "tools/finder/main.rs",
            "let request = Search(Params { scope: group });\nclient.query(QueryRequest { request });",
        ),
        (
            "tools/browser/arrival.ts",
            "const invite = await session.acceptInvite(token);",
        ),
        (
            "tools/accounts/api.ts",
            "await acceptGuestInvitation(request);\nawait connectCalendar(request);",
        ),
        (
            "tools/suite/src/jobs/event.rs",
            "dispatch_push(event);\nlet apns = client.send().await;\nsync_calendar(id);",
        ),
    ] {
        write(root, path, text)
    }
    Graph {
        nodes,
        ..Graph::default()
    }
}

#[test]
fn seven_starters_include_exact_source_without_an_execution_claim() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let g = sample(root);
    let b = bundle(root, &g, false, true);
    assert_eq!(b.graph, g);
    assert_eq!(b.tours.len(), 7);
    assert_eq!(
        b.tours.iter().map(|t| t.steps.len()).collect::<Vec<_>>(),
        [2, 2, 2, 2, 2, 3, 2]
    );
    let locations = &b.source.as_ref().unwrap().locations;
    for t in &b.tours {
        assert!(t.suggested);
        assert!(t.steps.last().unwrap().gap.is_some());
        for s in &t.steps {
            assert!(s.via.is_none() && s.outcome.is_none());
            let ev = s.evidence.as_ref().unwrap();
            assert!(ev.excerpt.is_none() && ev.anchor.is_none());
            assert!(locations.iter().any(|l| l.file == ev.file
                && l.actual == ev.line
                && l.status == Resolution::RangeOnly));
        }
    }
    for (idx, target) in [(0, "svc:window"), (1, "svc:handheld")] {
        let steps = &b.tours[idx].steps;
        assert!(steps.iter().all(|s| s.target == target));
        let ev = steps[1].evidence.as_ref().unwrap();
        assert_eq!(
            (ev.file.as_str(), ev.line),
            ("common/NoteComposer.tsx", Some(2))
        );
    }
    assert!(b.tours[1].title.contains("iOS"));
    assert_eq!(b.tours[5].steps[1].target, "svc:background");
    assert_eq!(b.tours[6].steps[1].target, "svc:background");
    assert!(!b.to_json().contains("CANARY"));
    let flow = Atlas::new(&b)
        .answer(&Ask::Flow(b.tours[0].id.clone()))
        .unwrap();
    assert_eq!(flow["suggested"], true);
    assert_eq!(flow["steps"][1]["evidence"]["line"], 2);
    assert_eq!(flow["steps"][1]["order"], "suggested");

    let offline = bundle(root, &g, false, false);
    assert_eq!(b.tours, offline.tours);
    assert!(offline.source.is_none());
    assert!(bundle(root, &g, true, true).tours.is_empty());
    let mut copy: Bundle = serde_json::from_str(&b.to_json()).unwrap();
    let r = redact::graph(&mut copy.graph);
    redact::bundle(&mut copy, &r);
    assert!(copy.tours.is_empty());
    assert!(!copy.to_json().contains("NoteComposer"));
}

#[test]
fn a_transition_needs_the_correct_direction_and_the_actual_call_site() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut g = sample(root);
    let mut edge = Edge::new(
        Id::parse("svc:browser").unwrap(),
        EdgeKind::Calls,
        Id::parse("svc:accounts").unwrap(),
    );
    edge.provenance.push(Provenance {
        source: Source::Inferred,
        by: Some("linker".into()),
        confidence: Some(85),
        evidence: vec![Evidence {
            repo: None,
            file: "tools/browser/arrival.ts".into(),
            line: Some(1),
            end_line: None,
            anchor: None,
            excerpt: None,
        }],
    });
    let mut linked = |e: &Edge| {
        g.edges = vec![e.clone()];
        let b = bundle(root, &g, false, false);
        let landing = &b.tours[4].steps[1];
        landing.edge(&b.graph).is_some()
    };
    assert!(linked(&edge));
    std::mem::swap(&mut edge.from, &mut edge.to);
    assert!(!linked(&edge));
    std::mem::swap(&mut edge.from, &mut edge.to);
    edge.provenance[0].evidence[0].line = Some(2);
    assert!(!linked(&edge));
    edge.provenance[0].evidence[0].line = Some(1);
    edge.attrs.insert("basis".into(), "configuration");
    assert!(!linked(&edge));
}

#[test]
fn hidden_parts_remain_hidden_with_an_unrelated_authored_tour() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut g = sample(root);
    write(
        root,
        ".rosetta/atlas.toml",
        "[product]\nname='Sample'\n[view]\nhidden=['svc:window','svc:accounts']",
    );
    g.nodes[1].attrs.insert("restricted".into(), true);
    let b = bundle(root, &g, false, true);
    assert_eq!(b.tours.len(), 5);
    assert!(b.tours.iter().flat_map(|t| &t.steps).all(|s| !matches!(
        s.target.as_str(),
        "svc:window" | "svc:handheld" | "svc:accounts"
    )));
    write(
        root,
        ".rosetta/tours/reviewed.toml",
        "id='reviewed'\ntitle='Review this'\n[[step]]\ntarget='svc:browser'\ntext='Visit the browser.'",
    );
    let authored = bundle(root, &g, false, true);
    assert_eq!(authored.tours.len(), 6);
    assert_eq!(authored.tours[1..], b.tours);
    assert_eq!(authored.tours[0].id, "reviewed");
    assert!(!authored.tours[0].suggested);
    assert!(authored.tours[0].steps[0].evidence.is_none());
}

#[test]
fn comments_fixtures_ignored_files_and_placeholders_never_supply_actions() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let g = Graph {
        nodes: vec![node("desk", Kind::Frontend, "desktop")],
        ..Graph::default()
    };
    write(root, ".gitignore", "tools/desk/ignored.ts");
    for file in [
        "ignored.ts",
        "private.test.ts",
        "fixtures/main.ts",
        "mocks/main.ts",
        "chat.cases.tsx",
        "scripts/run.ts",
        "secrets.ts",
        "restricted/hidden.ts",
    ] {
        write(
            root,
            &format!("tools/desk/{file}"),
            "client.sendMessage(text);",
        );
    }
    write(
        root,
        "tools/desk/start.ts",
        r#"// client.sendMessage(example);
const template = "client.sendMessage(value)";
/* await client.sendMessage(tokens); */
function sendMessage(value) { return null; }"#,
    );
    write(
        root,
        "tools/desk/huge.ts",
        &format!("client.sendMessage(text);{}", " ".repeat(513 * 1024)),
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        root.join("tools/desk/ignored.ts"),
        root.join("tools/desk/symlink.ts"),
    )
    .unwrap();
    assert!(bundle(root, &g, false, true).tours.is_empty());
}

#[test]
fn authored_coverage_is_specific_to_an_action_and_product() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut g = sample(root);
    g.nodes.push(node("laptop", Kind::Frontend, "desktop"));
    write(root, "tools/laptop/window.ts", "sender.sendMessage(item);");
    write(root, ".rosetta/atlas.toml", "[product]\nname='Sample'");
    let both = bundle(root, &g, false, false);
    assert_eq!(both.tours.len(), 8);
    assert!(both.tours[0].title.ends_with("(laptop)"));
    assert!(both.tours[1].title.ends_with("(window)"));
    write(
        root,
        ".rosetta/tours/desktop.toml",
        "id='desktop'\ntitle='Send from desktop'\n[[step]]\ntarget='svc:window'\ntext='Write a message.'",
    );
    let partial = bundle(root, &g, false, true);
    assert_eq!(partial.tours.len(), 8);
    assert_eq!(partial.tours[0].id, "desktop");
    assert_eq!(partial.tours[1].id, "suggested-send-desktop-laptop");
    assert_eq!(partial.tours[2].id, "suggested-send-mobile-handheld");
    assert_eq!(partial.tours[7].id, "suggested-calendar-background");
    assert!(partial.tours[1..].iter().all(|t| t.suggested));
    assert_eq!(bundle(root, &g, true, false).tours.len(), 1);
    assert_eq!(bundle(root, &Graph::default(), false, false).tours.len(), 1);
    g.nodes.reverse();
    assert_eq!(bundle(root, &g, false, false).tours, partial.tours);
    let legacy: rosetta_serve::bundle::TourInfo =
        serde_json::from_str(r#"{"id":"desktop","title":"Send from desktop","steps":[{"target":"svc:window","text":"Compose"}]}"#).unwrap();
    assert!(!legacy.suggested);
    // An author can also replace a suggestion explicitly, keeping its deep link.
    write(
        root,
        ".rosetta/tours/suggested-send-mobile-handheld.toml",
        "id='suggested-send-mobile-handheld'\ntitle='Write a note'\n[[step]]\ntarget='svc:handheld'\ntext='Try this.'",
    );
    let replaced = bundle(root, &g, false, false);
    assert_eq!(replaced.tours.len(), 8);
    assert!(!replaced.tours[1].suggested);
    assert_eq!(replaced.tours[1].title, "Write a note");
}

#[test]
fn shared_outbox_requires_an_instantiated_and_exported_send_implementation() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let g = sample(root);
    write(
        root,
        "common/components.ts",
        "export * from './NoteComposer.tsx';\nexport * from './local-repository.ts';",
    );
    write(
        root,
        "common/local-repository.ts",
        r#"export class LocalMessageRepository {
 async send(request: Request) {
   this.outbox.set(request.id, request);
   this.transmit(request.id);
 }
}"#,
    );
    write(
        root,
        "tools/window/client.ts",
        r#"import { LocalMessageRepository } from '@example/controls/editor';
const messages = new LocalMessageRepository();"#,
    );
    let b = bundle(root, &g, false, true);
    let steps = &b.tours[0].steps;
    assert_eq!(steps.len(), 4);
    assert_eq!(steps[2].evidence.as_ref().unwrap().line, Some(3));
    assert_eq!(steps[3].evidence.as_ref().unwrap().line, Some(4));
    assert!(steps[3].gap.is_some());
    assert!(steps.iter().all(|s| s.via.is_none()));
    assert_eq!(b.tours[1].steps.len(), 2);
    write(
        root,
        "common/local-repository.ts",
        r#"export class LocalMessageRepository {
 async send(request: Request) { /* this.outbox.set(id, request) */ }
 async receive(request: Request) { this.outbox.set(id, request); }
}"#,
    );
    assert_eq!(bundle(root, &g, false, true).tours[0].steps.len(), 2);
}

fn sourced(from: &str, kind: EdgeKind, to: &str, file: &str, line: u32) -> Edge {
    let mut e = Edge::new(Id::parse(from).unwrap(), kind, Id::parse(to).unwrap());
    e.provenance.push(Provenance {
        source: Source::Inferred,
        by: Some("linker".into()),
        confidence: Some(85),
        evidence: vec![Evidence {
            file: file.into(),
            line: Some(line),
            repo: None,
            end_line: None,
            anchor: None,
            excerpt: None,
        }],
    });
    e
}

#[test]
fn exact_sites_can_link_storage_and_events_but_ambiguous_or_hidden_targets_leave_gaps() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut g = sample(root);
    g.nodes.push(Node::new(
        Id::parse("store:notes").unwrap(),
        Kind::Datastore,
        "Notes",
    ));
    g.nodes.push(Node::new(
        Id::parse("store:updates").unwrap(),
        Kind::Queue,
        "Updates",
    ));
    let submit = sourced(
        "svc:window",
        EdgeKind::Publishes,
        "store:updates",
        "common/NoteComposer.tsx",
        2,
    );
    let read = sourced(
        "svc:finder",
        EdgeKind::Reads,
        "store:notes",
        "tools/finder/main.rs",
        2,
    );
    let save = sourced(
        "svc:webtools",
        EdgeKind::Writes,
        "store:notes",
        "tools/webtools/capture.ts",
        2,
    );
    g.edges = vec![submit.clone(), read.clone(), save.clone()];
    let b = bundle(root, &g, false, false);
    let handoffs = b
        .tours
        .iter()
        .flat_map(|t| &t.steps)
        .filter_map(|s| s.edge(&b.graph))
        .collect::<Vec<_>>();
    assert_eq!(handoffs, [&submit, &save, &read]);
    assert!(
        b.tours[1].steps.iter().all(|s| s.via.is_none()),
        "shared code cannot identify the mobile transport"
    );
    g.edges.push(sourced(
        "svc:window",
        EdgeKind::Writes,
        "store:notes",
        "common/NoteComposer.tsx",
        2,
    ));
    assert!(
        bundle(root, &g, false, false).tours[0]
            .steps
            .iter()
            .all(|s| s.via.is_none())
    );
    g.nodes
        .last_mut()
        .unwrap()
        .attrs
        .insert("restricted".into(), true);
    g.edges.pop();
    g.edges[1].provenance[0].source = Source::Agent;
    g.edges[2].attrs.insert("basis".into(), "import");
    let unresolved = bundle(root, &g, false, false);
    assert!(
        unresolved
            .tours
            .iter()
            .all(|t| t.steps.last().unwrap().gap.is_some()
                && t.steps.iter().all(|s| s.via.is_none()))
    );
    let sparse = bundle(
        tempfile::tempdir().unwrap().path(),
        &Graph {
            nodes: g.nodes[6..].to_vec(),
            edges: vec![sourced(
                "svc:suite",
                EdgeKind::Reads,
                "store:notes",
                "db.ts",
                1,
            )],
            ..Graph::default()
        },
        false,
        false,
    );
    assert_eq!(sparse.graph.edges.len(), 1);
    assert!(sparse.tours.is_empty());
}

fn extracted(root: &Path) -> Bundle {
    let scan = rosetta_extract::extract_repo(root, None, &[]).unwrap();
    bundle(root, &scan.graph, false, true)
}

#[test]
fn next_post_requires_an_unambiguous_method_path_and_explicitly_imported_client() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let app = |name: &str| {
        write(
            root,
            &format!("{name}/package.json"),
            &format!(r#"{{"name":"{name}","dependencies":{{"next":"1"}}}}"#),
        );
        write(
            root,
            &format!("{name}/src/app/page.tsx"),
            "export default function Page() {}",
        );
    };
    app("browser");
    app("portal");
    write(
        root,
        "browser/src/main.ts",
        r#"import { Auth } from "./client.ts";
const joined = session.acceptInvite(token);"#,
    );
    write(
        root,
        "browser/src/client.ts",
        r#"const JOIN_PATH = "/api/guest/redeem";
class Auth {
  async redeem(code) { return this.send(JOIN_PATH, code); }
  async send(path: string, input: unknown) {
    return this.fetch(`${this.base}${path}`, {method: "POST", body: input});
  }
}"#,
    );
    let handler = "export async function POST(request) { return redeemGuestSeat(request); }";
    write(root, "portal/src/app/api/guest/redeem/route.ts", handler);
    let b = extracted(root);
    let [t] = b.tours.as_slice() else {
        panic!("expected guest route")
    };
    let arrival = t.steps.last().unwrap();
    let handoff = arrival.edge(&b.graph).unwrap();
    assert!(handoff.is_inferred() && arrival.gap.is_some());
    assert_eq!(handoff.from.as_str(), "svc:browser");
    assert_eq!(handoff.to.as_str(), "svc:portal");
    let ev = &handoff.provenance[0].evidence;
    assert_eq!(ev.len(), 2);
    assert_eq!(ev[0].file, "browser/src/client.ts");
    assert_eq!(ev[0].line, Some(3));
    assert_eq!(ev[1].file, "portal/src/app/api/guest/redeem/route.ts");
    app("other");
    write(root, "other/src/app/api/guest/redeem/route.ts", handler);
    let ambiguous = extracted(root);
    assert!(ambiguous.tours[0].steps.iter().all(|s| s.via.is_none()));
    assert!(
        ambiguous
            .graph
            .edges
            .iter()
            .all(|e| e.from.as_str() != "svc:browser")
    );
    write(
        root,
        "other/src/app/api/guest/redeem/route.ts",
        "// export async function POST(request) {}",
    );
    write(
        root,
        "portal/src/app/api/guest/redeem/route.ts",
        "export async function GET(request) { return redeemGuestSeat(request); }",
    );
    assert!(
        extracted(root).tours[0]
            .steps
            .iter()
            .all(|s| s.via.is_none())
    );
}

#[test]
fn clip_transport_requires_a_matching_loopback_contract_and_a_mounted_router() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(
        root,
        "capture/package.json",
        r#"{"name":"capture","dependencies":{"wxt":"1"}}"#,
    );
    write(
        root,
        "capture/manifest.json",
        r#"{"manifest_version":3,"name":"capture"}"#,
    );
    write(
        root,
        "capture/main.ts",
        r#"const content = captureSelection();
client.saveClip(content);
class Client {
    async saveClip(payload) { return this.call(port, "POST", "clips", payload); }
    call(port, method, path, body) { return this.request(port, method, path, body); }
    request(port, method, path, body) {
        const url = `http://127.0.0.1:${port}/api/pages/${path}`;
        return fetch(url,{method, body});
    }
}"#,
    );
    for name in ["native", "handlers"] {
        write(
            root,
            &format!("{name}/Cargo.toml"),
            &format!("[package]\nname='{name}'\nversion='0.1.0'"),
        );
    }
    write(
        root,
        "handlers/src/pages.rs",
        r#"use axum::Router;
fn routes() -> Vec<(&'static str, MethodRouter)> {
    vec![("/api/pages/clips",post(receive))]
}
pub fn router() -> Router {
    routes().into_iter().fold(Router::new(), |r, (path, method)| r.route(path,method))
}"#,
    );
    write(
        root,
        "native/src/main.rs",
        "fn main() { service.merge(handlers::pages::router()); }",
    );
    let b = extracted(root);
    let [tour] = b.tours.as_slice() else {
        panic!("expected clip route")
    };
    let edge = tour.steps.last().unwrap().edge(&b.graph).unwrap();
    assert_eq!(edge.from.as_str(), "svc:capture");
    assert_eq!(edge.to.as_str(), "svc:native");
    assert!(edge.is_inferred());
    assert_eq!(edge.provenance[0].evidence.len(), 3);
    assert!(!b.to_json().contains("/api/pages/clips"));
    write(
        root,
        "native/src/main.rs",
        "fn main() {} // service.merge(handlers::pages::router());",
    );
    assert!(
        extracted(root).tours[0]
            .steps
            .iter()
            .all(|s| s.via.is_none())
    );
}
