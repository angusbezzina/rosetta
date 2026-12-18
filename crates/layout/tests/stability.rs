//! Property tests for the layout (E5.4): over many generated products, the
//! layout is valid, deterministic, idempotent through its lock, and stable:
//! adding a part moves nothing outside its district; removing one moves
//! nothing else on a lot.

use rosetta_ir::{Edge, EdgeKind, Graph, Id, Kind, Node, Variant};
use rosetta_layout::{
    Layout, LayoutLock, Options, Pin, Rect, RegionKind, Slot, VACANCY, deployment, logical,
};
use std::collections::{BTreeMap, HashSet};

/// A small deterministic PRNG (xorshift64*), so failures reproduce by seed.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

const KINDS: [Kind; 10] = [
    Kind::Frontend,
    Kind::Service,
    Kind::Service,
    Kind::Worker,
    Kind::Function,
    Kind::Datastore,
    Kind::Cache,
    Kind::Queue,
    Kind::ObjectStorage,
    Kind::Package,
];
const CATEGORIES: [&str; 6] = [
    "payments",
    "email",
    "ai",
    "observability",
    "zzz-new",
    "auth",
];

fn id(s: &str) -> Id {
    Id::parse(s).unwrap()
}

fn part(rng: &mut Rng, i: usize, domains: usize) -> Node {
    let kind = KINDS[rng.below(KINDS.len())];
    let family = kind.family().prefix();
    let mut n = Node::new(id(&format!("{family}:p{i}")), kind, format!("p{i}"));
    // Some parts have no domain.
    let d = rng.below(domains + 1);
    if d < domains {
        n.domain = Some(format!("d{d}"));
    }
    let members = [0, 0, 0, 1, 4, 11][rng.below(6)];
    n.members = (0..members).map(|m| format!("m{m}")).collect();
    n
}

fn product(seed: u64, parts: usize) -> Graph {
    let mut rng = Rng::new(seed);
    let domains = 1 + rng.below(8);
    let mut g = Graph::default();
    for i in 0..parts {
        g.nodes.push(part(&mut rng, i, domains));
    }
    for i in 0..rng.below(10) {
        let mut n = Node::new(id(&format!("ext:x{i}")), Kind::External, format!("x{i}"));
        if rng.below(4) > 0 {
            n.attrs
                .insert("category".into(), CATEGORIES[rng.below(CATEGORIES.len())]);
        }
        g.nodes.push(n);
    }
    for i in 0..rng.below(4) {
        let k = if i % 2 == 0 { Kind::Actor } else { Kind::Entry };
        let prefix = k.family().prefix();
        g.nodes
            .push(Node::new(id(&format!("{prefix}:g{i}")), k, format!("g{i}")));
    }
    for (i, (p, r)) in [
        ("aws", "us-east-1"),
        ("gcp", "europe-west1"),
        ("vercel", ""),
    ]
    .iter()
    .enumerate()
    {
        g.variants.push(
            Variant::new(id(&format!("env:e{i}")), &format!("e{i}"))
                .with("provider", Some(p))
                .with("account", (i == 0).then_some("123"))
                .with("region", (!r.is_empty()).then_some(r)),
        );
    }
    let n = g.nodes.len();
    for _ in 0..parts {
        let a = g.nodes[rng.below(n)].id.clone();
        let b = g.nodes[rng.below(n)].id.clone();
        g.edges.push(Edge::new(a, EdgeKind::Calls, b));
    }
    for i in 0..parts {
        if rng.below(3) > 0 {
            let p = g.nodes[i].id.clone();
            g.edges.push(Edge::new(
                p,
                EdgeKind::RunsOn,
                id(&format!("env:e{}", rng.below(3))),
            ));
        }
    }
    g
}

/// Every part is inside its region; nothing overlaps; fresh districts keep
/// room to spare.
fn assert_valid(l: &Layout, fresh: bool, ctx: &str) {
    let mut cells: HashSet<(i32, i32)> = HashSet::new();
    for p in &l.parts {
        let r = l
            .region(&p.region)
            .unwrap_or_else(|| panic!("{ctx}: {} names no region", p.id));
        assert!(
            r.rect.contains(&p.rect),
            "{ctx}: {} lies outside {}",
            p.id,
            r.id
        );
        for y in p.rect.y..p.rect.bottom() {
            for x in p.rect.x..p.rect.right() {
                assert!(
                    cells.insert((x, y)),
                    "{ctx}: {} overlaps another part",
                    p.id
                );
            }
        }
    }
    let top: Vec<&Rect> = l
        .regions
        .iter()
        .filter(|r| r.parent.is_none())
        .map(|r| &r.rect)
        .collect();
    for (i, a) in top.iter().enumerate() {
        for b in &top[i + 1..] {
            assert!(!a.overlaps(b), "{ctx}: regions overlap: {a:?} {b:?}");
        }
    }
    if fresh {
        for r in l.regions.iter().filter(|r| r.kind == RegionKind::District) {
            let spare = (r.rect.area() - r.used) as f64 / r.rect.area() as f64;
            assert!(
                spare >= VACANCY - 1e-9,
                "{ctx}: {} has {spare:.2} spare",
                r.id
            );
        }
    }
}

fn relock(l: &Layout) -> LayoutLock {
    LayoutLock::parse(&LayoutLock::of(l).to_toml()).unwrap()
}

fn rects(l: &Layout) -> BTreeMap<String, Rect> {
    l.parts
        .iter()
        .map(|p| (p.id.to_string(), p.rect))
        .chain(l.regions.iter().map(|r| (r.id.clone(), r.rect)))
        .collect()
}

const SEEDS: u64 = 200;

#[test]
fn layouts_are_valid_and_deterministic() {
    for seed in 0..SEEDS {
        let g = product(seed, 1 + (seed as usize % 60));
        let ctx = format!("seed {seed}");
        let l = logical(&g, &Options::default(), None);
        assert_valid(&l, true, &ctx);
        assert_eq!(l, logical(&g, &Options::default(), None), "{ctx}");
        // Input order does not matter.
        let mut shuffled = g.clone();
        shuffled.nodes.reverse();
        shuffled.edges.reverse();
        assert_eq!(l, logical(&shuffled, &Options::default(), None), "{ctx}");
        // Every part is placed once.
        assert_eq!(l.parts.len(), g.nodes.len(), "{ctx}");
    }
}

#[test]
fn the_lock_reproduces_the_layout() {
    for seed in 0..SEEDS {
        let g = product(seed, 1 + (seed as usize % 60));
        let l = logical(&g, &Options::default(), None);
        let again = logical(&g, &Options::default(), Some(&relock(&l)));
        assert_eq!(l, again, "seed {seed}");
    }
}

#[test]
fn adding_a_part_moves_nothing_outside_its_district() {
    for seed in 0..SEEDS {
        let g = product(seed, 1 + (seed as usize % 60));
        let before = logical(&g, &Options::default(), None);
        let lock = relock(&before);
        let mut rng = Rng::new(seed ^ 0xABCD);
        // Add several parts, one build at a time, each with a connection
        // to an existing part.
        let mut g2 = g.clone();
        let mut lock2 = lock;
        let mut prev = before.clone();
        for k in 0..6 {
            let mut n = Node::new(id(&format!("svc:new{k}")), Kind::Service, format!("new{k}"));
            let d = rng.below(10);
            n.domain = Some(format!("d{d}"));
            let district = format!("domain:d{d}");
            let to = g2.nodes[rng.below(g2.nodes.len())].id.clone();
            g2.edges.push(Edge::new(n.id.clone(), EdgeKind::Calls, to));
            g2.nodes.push(n);
            let after = logical(&g2, &Options::default(), Some(&lock2));
            let ctx = format!("seed {seed} step {k}");
            assert_valid(&after, false, &ctx);
            for p in &prev.parts {
                if p.region == district {
                    continue;
                }
                assert_eq!(
                    after.part(&p.id).map(|q| q.rect),
                    Some(p.rect),
                    "{ctx}: {} moved",
                    p.id
                );
            }
            for r in &prev.regions {
                if r.id == district {
                    continue;
                }
                assert_eq!(
                    after.region(&r.id).map(|q| q.rect),
                    Some(r.rect),
                    "{ctx}: {} moved",
                    r.id
                );
            }
            lock2 = relock(&after);
            prev = after;
        }
    }
}

#[test]
fn removing_a_part_moves_nothing_else() {
    for seed in 0..SEEDS {
        let g = product(seed, 2 + (seed as usize % 60));
        let before = logical(&g, &Options::default(), None);
        let mut rng = Rng::new(seed);
        let mut g2 = g.clone();
        let gone = g2.nodes.remove(rng.below(g2.nodes.len())).id;
        g2.edges.retain(|e| e.from != gone && e.to != gone);
        let after = logical(&g2, &Options::default(), Some(&relock(&before)));
        let a = rects(&after);
        let lined: HashSet<String> = before
            .parts
            .iter()
            .filter(|p| p.slot != Slot::Lot)
            .map(|p| p.id.to_string())
            .collect();
        for (k, r) in rects(&before) {
            // Docks and gates stand in single file and close up when one
            // leaves; lots never do.
            if k == gone.as_str()
                || lined.contains(&k)
                || k.starts_with("docks:")
                || k.starts_with("gates:")
            {
                continue;
            }
            if let Some(now) = a.get(&k) {
                assert_eq!(*now, r, "seed {seed}: {k} moved");
            }
        }
    }
}

#[test]
fn pins_hold_and_survive_the_lock() {
    for seed in 0..50 {
        let g = product(seed, 20);
        let target = g
            .nodes
            .iter()
            .find(|n| {
                n.domain.is_some() && !matches!(n.kind, Kind::External | Kind::Actor | Kind::Entry)
            })
            .unwrap();
        let o = Options {
            pins: vec![Pin {
                part: target.id.clone(),
                at: (0, 0),
            }],
            ..Default::default()
        };
        let l = logical(&g, &o, None);
        let d = l
            .region(&format!("domain:{}", target.domain.as_deref().unwrap()))
            .unwrap();
        let p = l.part(&target.id).unwrap();
        assert!(p.pinned, "seed {seed}");
        assert_eq!((p.rect.x, p.rect.y), (d.rect.x, d.rect.y), "seed {seed}");
        assert!(l.warnings.is_empty(), "seed {seed}: {:?}", l.warnings);
        assert_eq!(l, logical(&g, &o, Some(&relock(&l))), "seed {seed}");
    }
}

#[test]
fn district_order_follows_the_overlay() {
    let g = product(7, 40);
    let o = Options {
        order: vec!["d1".into()],
        ..Default::default()
    };
    let l = logical(&g, &o, None);
    if let Some(d1) = l.region("domain:d1") {
        assert_eq!((d1.rect.x, d1.rect.y), (0, 0));
    }
}

#[test]
fn deployment_projection_is_stable_and_shares_identity() {
    for seed in 0..SEEDS {
        let g = product(seed, 1 + (seed as usize % 60));
        let ctx = format!("seed {seed}");
        let d = deployment(&g, &Options::default());
        assert_valid(&d, false, &ctx);
        let mut shuffled = g.clone();
        shuffled.nodes.reverse();
        shuffled.edges.reverse();
        assert_eq!(d, deployment(&shuffled, &Options::default()), "{ctx}");
        // Same parts, same shapes, same archetypes: the morph keeps identity.
        let l = logical(&g, &Options::default(), None);
        assert_eq!(l.parts.len(), d.parts.len(), "{ctx}");
        for (a, b) in l.parts.iter().zip(&d.parts) {
            assert_eq!(a.id, b.id, "{ctx}");
            assert_eq!(
                (a.rect.w, a.rect.h, a.archetype),
                (b.rect.w, b.rect.h, b.archetype)
            );
        }
        // Lot parts sit in a region, which sits in an account, in a provider.
        for p in d.parts.iter().filter(|p| p.slot == Slot::Lot) {
            let r = d.region(&p.region).unwrap();
            assert_eq!(r.kind, RegionKind::Region, "{ctx}");
            let a = d.region(r.parent.as_deref().unwrap()).unwrap();
            assert!(a.rect.contains(&r.rect), "{ctx}");
            let pr = d.region(a.parent.as_deref().unwrap()).unwrap();
            assert!(pr.rect.contains(&a.rect), "{ctx}");
        }
    }
}

#[test]
fn docks_group_by_category_in_a_fixed_order() {
    let mut g = Graph::default();
    for (name, cat) in [
        ("zeta", "email"),
        ("alpha", "payments"),
        ("beta", "email"),
        ("gamma", ""),
    ] {
        let mut n = Node::new(id(&format!("ext:{name}")), Kind::External, name);
        if !cat.is_empty() {
            n.attrs.insert("category".into(), cat);
        }
        g.nodes.push(n);
    }
    let l = logical(&g, &Options::default(), None);
    let y = |s: &str| l.part(&id(s)).unwrap().rect.y;
    // payments before email; within email by ID; no category last.
    assert!(y("ext:alpha") < y("ext:beta"));
    assert!(y("ext:beta") < y("ext:zeta"));
    assert!(y("ext:zeta") < y("ext:gamma"));
    assert_eq!(l.part(&id("ext:alpha")).unwrap().region, "docks:payments");
    assert_eq!(l.part(&id("ext:gamma")).unwrap().region, "docks:other");
}

#[test]
fn product_districts_preserve_authored_domains_and_lock_after_an_edit() {
    let mut g = Graph::default();
    for (name, target) in [("desktop", "desktop"), ("phone", "ios"), ("guest", "web")] {
        let mut n = Node::new(id(&format!("svc:{name}")), Kind::Frontend, name);
        n.attrs.insert("platforms".into(), target);
        if name == "guest" {
            n.domain = Some("authored".into());
        }
        g.nodes.push(n);
    }
    let mut daemon = Node::new(id("svc:daemon"), Kind::Service, "daemon");
    daemon.attrs.insert("scope".into(), "local");
    g.nodes.push(daemon);
    g.nodes
        .push(Node::new(id("store:db"), Kind::Datastore, "db"));
    g.nodes.push(Node::new(id("pkg:ui"), Kind::Package, "ui"));
    let opts = Options::default();
    let layout = logical(&g, &opts, None);
    assert_valid(&layout, true, "software districts");
    for (name, district) in [
        ("svc:desktop", "~products"),
        ("svc:phone", "~products"),
        ("svc:guest", "authored"),
        ("svc:daemon", "~device"),
        ("store:db", "~records"),
        ("pkg:ui", "~support"),
    ] {
        assert_eq!(
            layout.part(&id(name)).unwrap().region,
            format!("domain:{district}")
        );
    }
    g.nodes.reverse();
    assert_eq!(layout, logical(&g, &opts, None));
    let lock = LayoutLock::parse(&LayoutLock::of(&layout).to_toml()).unwrap();
    g.nodes.retain(|n| n.id != id("svc:phone"));
    let edited = logical(&g, &opts, Some(&lock));
    for n in &g.nodes {
        assert_eq!(edited.part(&n.id), layout.part(&n.id));
    }
}
