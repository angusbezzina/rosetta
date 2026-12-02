//! Performance budget (E5.4): 100,000 parts laid out in under a second.
//!
//! Timing is only meaningful in an optimised build, so the test is ignored
//! by default; CI runs it with
//! `cargo test --release -p rosetta-layout --test perf -- --ignored`.

use rosetta_ir::{Graph, Id, Kind, Node};
use rosetta_layout::{LayoutLock, Options, logical};
use std::time::{Duration, Instant};

const KINDS: [Kind; 6] = [
    Kind::Service,
    Kind::Worker,
    Kind::Function,
    Kind::Datastore,
    Kind::Queue,
    Kind::Package,
];

fn big(n: usize) -> Graph {
    let mut g = Graph::default();
    for i in 0..n {
        let kind = KINDS[i % KINDS.len()];
        let fam = kind.family().prefix();
        let mut node = Node::new(
            Id::parse(&format!("{fam}:p{i}")).unwrap(),
            kind,
            format!("p{i}"),
        );
        node.domain = Some(format!("d{}", i % 200));
        node.members = (0..(i % 13)).map(|m| m.to_string()).collect();
        g.nodes.push(node);
    }
    for i in 0..(n / 100) {
        let mut e = Node::new(
            Id::parse(&format!("ext:x{i}")).unwrap(),
            Kind::External,
            "x",
        );
        e.attrs
            .insert("category".into(), ["payments", "ai", "email"][i % 3].into());
        g.nodes.push(e);
    }
    g
}

#[test]
#[ignore = "timing; run in release"]
fn hundred_thousand_parts_in_under_a_second() {
    let g = big(100_000);
    let o = Options::default();
    let t = Instant::now();
    let l = logical(&g, &o, None);
    let fresh = t.elapsed();
    let lock = LayoutLock::of(&l);
    let t = Instant::now();
    let again = logical(&g, &o, Some(&lock));
    let locked = t.elapsed();
    assert_eq!(l, again);
    eprintln!("fresh {fresh:?}, from lock {locked:?}");
    assert!(
        fresh < Duration::from_secs(1),
        "fresh layout took {fresh:?}"
    );
    assert!(
        locked < Duration::from_secs(1),
        "locked layout took {locked:?}"
    );
}
