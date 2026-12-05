//! E1.2 acceptance: the IR round-trips through JSON, canonical form is
//! stable, validation catches structural errors, and the published JSON
//! Schema accepts what serde writes and rejects what serde rejects.

use rosetta_ir::*;

fn id(s: &str) -> Id {
    Id::parse(s).unwrap()
}

fn sample() -> Graph {
    let ev = |file: &str, line| Evidence {
        file: file.into(),
        repo: None,
        line: Some(line),
        end_line: None,
        excerpt: None,
        anchor: None,
    };
    let prov = |source, by: &str, file: &str, line| Provenance {
        source,
        by: Some(by.into()),
        evidence: vec![ev(file, line)],
        confidence: None,
    };

    let mut portal = Node::new(id("svc:portal"), Kind::Service, "Portal");
    portal.path = Some("apps/portal".into());
    portal.provenance = vec![prov(Source::Declared, "pulumi", "infra/src/portal.ts", 12)];
    portal.fingerprint = Some(Fingerprint::of("name = portal\n"));
    portal.attrs.insert("runtime".into(), "nextjs");

    let mut db = Node::new(id("store:portal-db"), Kind::Datastore, "Portal DB");
    db.members = vec!["portal".into(), "portal-shadow".into()];
    db.provenance = vec![prov(Source::Declared, "pulumi", "infra/src/sql.ts", 40)];

    let mut stripe = Node::new(id("ext:stripe"), Kind::External, "Stripe");
    stripe.provenance = vec![
        prov(Source::Inferred, "npm", "apps/portal/package.json", 18),
        Provenance {
            source: Source::Curated,
            by: Some("owner".into()),
            evidence: vec![],
            confidence: None,
        },
    ];

    let mut member = Node::new(id("actor:member"), Kind::Actor, "Member");
    member.description = Some("A paying user".into());

    let mut sdk = Node::new(id("pkg:acme/sdk"), Kind::Package, "SDK");
    sdk.layer = Some("delivery".into());

    let mut writes = Edge::new(id("svc:portal"), EdgeKind::Writes, id("store:portal-db"));
    writes.provenance = vec![prov(Source::Observed, "otel", "traces/portal.json", 1)];
    let mut hook = Edge::new(id("ext:stripe"), EdgeKind::Calls, id("svc:portal"));
    hook.label = Some("webhook".into());
    hook.attrs.insert("protocol".into(), "https");
    hook.attrs.insert("port".into(), 8443u32);
    hook.attrs.insert("signed".into(), true);
    hook.attrs.insert("timeout".into(), "30 s");
    hook.provenance = vec![Provenance {
        source: Source::Declared,
        by: Some("openapi".into()),
        evidence: vec![Evidence {
            file: "api/openapi.yaml".into(),
            repo: None,
            line: Some(88),
            end_line: None,
            excerpt: None,
            anchor: Some(Anchor::path("paths//webhooks/stripe/post")),
        }],
        confidence: None,
    }];

    Graph {
        schema: SCHEMA_VERSION,
        nodes: vec![portal, db, stripe, member, sdk],
        edges: vec![
            writes,
            hook,
            Edge::new(id("actor:member"), EdgeKind::Calls, id("svc:portal")),
            Edge::new(id("svc:portal"), EdgeKind::RunsOn, id("env:gcp-staging")),
        ],
        variants: vec![
            Variant::new(id("env:gcp-staging"), "GCP staging")
                .with("provider", Some("gcp"))
                .with("account", Some("acme-staging"))
                .with("region", Some("europe-west1"))
                .with("stage", Some("staging")),
        ],
    }
}

#[test]
fn json_round_trip_is_lossless() {
    let g = sample();
    g.validate().unwrap();
    let json = g.to_json();
    let back = Graph::from_json(&json).unwrap();
    assert_eq!(back, g);
    assert_eq!(back.to_json(), json);
    assert!(json.contains(r#""port": 8443"#), "numbers stay numbers");
    assert!(json.contains(r#""signed": true"#));
    assert!(json.contains(r#""path": "paths//webhooks/stripe/post""#));
    let hook = back.edges.iter().find(|e| e.label.is_some()).unwrap();
    assert_eq!(hook.attrs["timeout"].quantity().unwrap().base, 30.0);
}

#[test]
fn canonical_form_is_order_independent() {
    let mut a = sample();
    let mut b = sample();
    b.nodes.reverse();
    b.edges.reverse();
    b.nodes[0].provenance.reverse();
    a.canonicalize();
    b.canonicalize();
    assert_eq!(a.to_json(), b.to_json());
    let once = a.to_json();
    a.canonicalize();
    assert_eq!(a.to_json(), once, "canonicalize is idempotent");
}

#[test]
fn every_kind_and_edge_kind_round_trips() {
    for k in Kind::all() {
        let s = serde_json::to_string(&k).unwrap();
        assert_eq!(s, format!("\"{}\"", k.as_str()));
        assert_eq!(serde_json::from_str::<Kind>(&s).unwrap(), k);
    }
    for k in EdgeKind::all() {
        let s = serde_json::to_string(&k).unwrap();
        assert_eq!(serde_json::from_str::<EdgeKind>(&s).unwrap(), k);
    }
    assert_eq!(
        serde_json::from_str::<Kind>("\"object-storage\"").unwrap(),
        Kind::ObjectStorage
    );
    assert_eq!(
        Kind::all().filter(|k| k.profile() == "software").count(),
        12
    );
    assert_eq!(Kind::parse("joint").map(|k| k.profile()), Some("robot"));
}

#[test]
fn validation_reports_structural_errors() {
    let mut g = sample();
    g.nodes
        .push(Node::new(id("svc:portal"), Kind::Service, "dup"));
    g.nodes
        .push(Node::new(id("svc:db"), Kind::Datastore, "wrong family"));
    g.edges.push(Edge::new(
        id("svc:portal"),
        EdgeKind::Calls,
        id("ext:nowhere"),
    ));
    g.edges.push(Edge::new(
        id("svc:portal"),
        EdgeKind::Calls,
        id("env:gcp-staging"),
    ));
    g.edges.push(Edge::new(
        id("actor:member"),
        EdgeKind::Calls,
        id("svc:portal"),
    ));
    let errs = g.validate().unwrap_err();
    let text: Vec<String> = errs.iter().map(ToString::to_string).collect();
    assert!(
        text.iter().any(|e| e.contains("duplicate ID `svc:portal`")),
        "{text:?}"
    );
    assert!(
        text.iter().any(|e| e.contains("`store` family")),
        "{text:?}"
    );
    assert!(
        text.iter()
            .any(|e| e.contains("unknown endpoint `ext:nowhere`")),
        "{text:?}"
    );
    assert!(
        text.iter().any(|e| e.contains("may point at a variant")),
        "{text:?}"
    );
    assert!(
        text.iter().any(|e| e.contains("duplicate edge")),
        "{text:?}"
    );
}

#[test]
fn serde_rejects_bad_ids() {
    let json = sample()
        .to_json()
        .replace("\"store:portal-db\"", "\"Portal DB\"");
    assert!(Graph::from_json(&json).is_err());
}

#[test]
fn json_schema_agrees_with_serde() {
    let schema: serde_json::Value = serde_json::from_str(&json_schema()).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let good: serde_json::Value = serde_json::from_str(&sample().to_json()).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(&good)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:?}");

    let mut bad_id = good.clone();
    bad_id["nodes"][0]["id"] = "Portal".into();
    assert!(!validator.is_valid(&bad_id));
    let mut bad_kind = good.clone();
    bad_kind["nodes"][0]["kind"] = "microservice".into();
    assert!(!validator.is_valid(&bad_kind));
    let mut bad_source = good;
    bad_source["nodes"][0]["provenance"][0]["source"] = "guessed".into();
    assert!(!validator.is_valid(&bad_source));
}

#[test]
fn parts_nest_and_the_tree_is_checked() {
    let mut g = sample();
    let mut auth = Node::new(id("mod:portal/auth"), Kind::Package, "auth");
    auth.parent = Some(id("svc:portal"));
    let mut tokens = Node::new(id("mod:portal/auth/tokens"), Kind::Package, "tokens");
    tokens.parent = Some(id("mod:portal/auth"));
    g.nodes.extend([auth, tokens]);
    g.validate().unwrap();
    let back = Graph::from_json(&g.to_json()).unwrap();
    assert_eq!(back, g);
    let leaf = id("mod:portal/auth/tokens");
    assert_eq!(g.root_of(&leaf), &id("svc:portal"));
    assert_eq!(g.depth_of(&leaf), 3);
    assert_eq!(g.depth_of(&id("svc:portal")), 1);
    let portal = id("svc:portal");
    let kids: Vec<&str> = g.children(&portal).map(|n| n.id.as_str()).collect();
    assert_eq!(kids, ["mod:portal/auth"]);

    let mut cyc = g.clone();
    cyc.nodes
        .iter_mut()
        .find(|n| n.id == id("svc:portal"))
        .unwrap()
        .parent = Some(leaf.clone());
    let errs: Vec<String> = cyc
        .validate()
        .unwrap_err()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(
        errs.iter().any(|e| e.contains("is inside itself")),
        "{errs:?}"
    );

    let mut lost = g;
    lost.nodes.last_mut().unwrap().parent = Some(id("svc:gone"));
    let errs: Vec<String> = lost
        .validate()
        .unwrap_err()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(
        errs.iter()
            .any(|e| e.contains("`svc:gone`, which is not a part")),
        "{errs:?}"
    );
}
