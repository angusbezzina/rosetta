//! PR image budget (E4.4): a large map renders to PNG in under 2 seconds,
//! once the process has loaded its fonts.
//! Ignored by default; CI runs it in release with
//! `cargo test --release -p rosetta-render --test perf -- --ignored`.

use rosetta_ir::{Graph, Id, Kind, Node};
use rosetta_render::svg::{Mark, Options, map_svg, to_png};
use std::time::{Duration, Instant};

#[test]
#[ignore = "timing; run in release"]
fn large_map_image_in_under_two_seconds() {
    let kinds = [
        Kind::Service,
        Kind::Worker,
        Kind::Datastore,
        Kind::Queue,
        Kind::Function,
    ];
    let mut g = Graph::default();
    for i in 0..1500 {
        let k = kinds[i % kinds.len()];
        let mut n = Node::new(
            Id::parse(&format!("{}:part-{i}", k.family().prefix())).unwrap(),
            k,
            format!("part-{i}-service"),
        );
        n.domain = Some(format!("domain-{}", i % 25));
        g.nodes.push(n);
    }
    let l = rosetta_layout::logical(&g, &Default::default(), None);
    let mut o = Options {
        title: Some("Large".into()),
        ..Default::default()
    };
    for i in (0..1500).step_by(50) {
        o.marks.insert(format!("svc:part-{i}"), Mark::Added);
    }
    // Loading the system's fonts happens once per process and depends on
    // the machine's disk; on a cold CI runner it alone can take seconds.
    // Warm it first, so the budget measures rendering.
    let warm = Instant::now();
    to_png(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><text y="5">x</text></svg>"#).unwrap();
    let fonts = warm.elapsed();
    eprintln!("fonts loaded in {fonts:?}");
    assert!(
        fonts < Duration::from_secs(10),
        "font loading took {fonts:?}"
    );
    let t = Instant::now();
    let png = to_png(&map_svg(&l, &g, &o)).unwrap();
    let took = t.elapsed();
    eprintln!(
        "{} parts, {} KB PNG in {took:?}",
        g.nodes.len(),
        png.len() / 1024
    );
    assert!(took < Duration::from_secs(2), "took {took:?}");
}
