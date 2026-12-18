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
fn hiding_a_part_withholds_its_steps_and_authored_tours_take_priority() {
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
    assert_eq!(authored.tours.len(), 1);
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
