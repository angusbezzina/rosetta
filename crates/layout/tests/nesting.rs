//! Parts inside parts (E15.3): children sit inside their parent, never
//! overlap, and a change inside one parent moves nothing outside it.

use rosetta_ir::{Graph, Id, Kind, Node, SCHEMA_VERSION};
use rosetta_layout::{Layout, LayoutLock, Options, Slot, deployment, logical};

fn id(s: &str) -> Id {
    Id::parse(s).unwrap()
}

fn part(i: &str, kind: Kind, parent: Option<&str>) -> Node {
    let mut n = Node::new(id(i), kind, i);
    n.domain = Some("core".into());
    n.parent = parent.map(id);
    n
}

fn graph(modules: usize) -> Graph {
    let mut nodes = vec![
        part("svc:api", Kind::Service, None),
        part("svc:web", Kind::Service, None),
        part("store:db", Kind::Datastore, None),
        part("mod:web/ui", Kind::Package, Some("svc:web")),
    ];
    for i in 0..modules {
        nodes.push(part(
            &format!("mod:api/m{i}"),
            Kind::Package,
            Some("svc:api"),
        ));
    }
    // Two levels down.
    nodes.push(part("mod:api/m0/inner", Kind::Package, Some("mod:api/m0")));
    Graph {
        schema: SCHEMA_VERSION,
        nodes,
        edges: vec![],
        variants: vec![],
    }
}

fn check(l: &Layout, g: &Graph) {
    assert_eq!(l.parts.len(), g.nodes.len(), "every part has a place");
    for n in &g.nodes {
        let p = l.part(&n.id).unwrap();
        match &n.parent {
            None => assert_ne!(p.slot, Slot::Inside),
            Some(parent) => {
                assert_eq!(p.slot, Slot::Inside);
                assert_eq!(p.region, parent.as_str());
                let outer = l.part(parent).unwrap().rect;
                assert!(outer.contains(&p.rect), "{} is inside {parent}", n.id);
                assert!(outer.area() > p.rect.area(), "a border is left");
            }
        }
    }
    // Siblings never overlap.
    for a in &l.parts {
        for b in &l.parts {
            if a.id < b.id && a.region == b.region {
                assert!(!a.rect.overlaps(&b.rect), "{} overlaps {}", a.id, b.id);
            }
        }
    }
}

#[test]
fn children_are_placed_inside_their_parent_at_any_depth() {
    let g = graph(5);
    g.validate().unwrap();
    let o = Options::default();
    let l = logical(&g, &o, None);
    check(&l, &g);
    check(&deployment(&g, &o), &g);
    assert_eq!(l, logical(&g, &o, None), "deterministic");
    let inner = l.part(&id("mod:api/m0/inner")).unwrap();
    assert!(l.part(&id("svc:api")).unwrap().rect.contains(&inner.rect));
}

#[test]
fn a_part_without_children_keeps_its_size() {
    let flat = Graph {
        nodes: graph(0)
            .nodes
            .into_iter()
            .filter(|n| n.parent.is_none())
            .collect(),
        ..graph(0)
    };
    let l = logical(&flat, &Options::default(), None);
    let r = l.part(&id("svc:api")).unwrap().rect;
    assert_eq!((r.w, r.h), (2, 2));
}

#[test]
fn a_change_inside_one_parent_leaves_the_other_parents_children_alone() {
    let o = Options::default();
    let (a, b) = (graph(3), graph(4));
    let la = logical(&a, &o, None);
    let lock = LayoutLock::parse(&LayoutLock::of(&la).to_toml()).unwrap();
    let lb = logical(&b, &o, Some(&lock));
    check(&lb, &b);
    assert_eq!(
        logical(&a, &o, Some(&lock)),
        la,
        "the lock reproduces the layout"
    );
    let rel = |l: &Layout, kid: &str, parent: &str| {
        let (k, p) = (
            l.part(&id(kid)).unwrap().rect,
            l.part(&id(parent)).unwrap().rect,
        );
        (k.x - p.x, k.y - p.y, k.w, k.h)
    };
    assert_eq!(
        rel(&la, "mod:web/ui", "svc:web"),
        rel(&lb, "mod:web/ui", "svc:web")
    );
    // Inside the parent that changed, the parts already there stay put.
    for m in ["mod:api/m0", "mod:api/m1", "mod:api/m2"] {
        assert_eq!(rel(&la, m, "svc:api"), rel(&lb, m, "svc:api"), "{m}");
    }
}

#[test]
fn a_hidden_child_gets_no_place() {
    let g = graph(2);
    let o = Options {
        hidden: vec![id("mod:api/m1")],
        ..Options::default()
    };
    let l = logical(&g, &o, None);
    assert!(l.part(&id("mod:api/m1")).is_none());
    assert!(l.part(&id("mod:api/m0")).is_some());
}
