//! The deployment projection (E5.5, D6): parts grouped by where they run,
//! provider › account › region, each level an ordered strip treemap.
//!
//! A part's place comes from its `runs_on` edges. A part on several
//! variants sits in the first by (provider, account, region, ID); one
//! with none sits under `(unhosted)`. Footprints, archetypes and IDs are the
//! logical projection's, so a viewer can morph one into the other; docks
//! and gates line the edges the same way.

use crate::pack::{self, Item};
use crate::perimeter;
use crate::{
    Entry, Layout, Options, Projection, ROAD, Rect, Region, RegionKind, SCHEMA_VERSION, Slot,
    collect,
};
use rosetta_ir::{EdgeKind, Graph, Id, Variant};
use std::collections::BTreeMap;

/// Space between a region's edge and what it holds.
const PAD: i32 = 1;
const UNHOSTED: &str = "~unhosted";
const ANY: &str = "~any";

fn label(key: &str, fallback: &str) -> String {
    if key.starts_with('~') {
        fallback.to_string()
    } else {
        key.to_string()
    }
}

/// A group at one level, sized bottom-up and placed top-down.
struct Group<'a> {
    id: String,
    label: String,
    kind: RegionKind,
    parent: Option<String>,
    children: Vec<Group<'a>>,
    entries: Vec<Entry<'a>>,
    /// Size, and each child's (or entry's) offset from the north-west corner.
    w: i32,
    h: i32,
    offsets: Vec<(i32, i32)>,
}

impl<'a> Group<'a> {
    fn new(id: String, label: String, kind: RegionKind, parent: Option<String>) -> Group<'a> {
        Group {
            id,
            label,
            kind,
            parent,
            children: Vec::new(),
            entries: Vec::new(),
            w: 0,
            h: 0,
            offsets: Vec::new(),
        }
    }

    fn size(&mut self) {
        if self.kind == RegionKind::Region {
            let items: Vec<Item> = self
                .entries
                .iter()
                .map(|e| Item {
                    fp: e.fp,
                    pin: None,
                })
                .collect();
            let p = pack::pack(&items, pack::natural_width(&items), None)
                .expect("an unbounded pack always fits");
            self.offsets = p.at.iter().map(|(x, y)| (x + PAD, y + PAD)).collect();
            self.w = p.w + 2 * PAD;
            self.h = p.h + 2 * PAD;
            return;
        }
        for c in &mut self.children {
            c.size();
        }
        let sizes: Vec<(i32, i32)> = self.children.iter().map(|c| (c.w, c.h)).collect();
        let width = pack::strip_width(&sizes, ROAD);
        let rects = pack::strips(&sizes, width, ROAD, 0);
        // Children keep their own size; the strip height only spaces rows.
        self.offsets = rects.iter().map(|r| (r.x + PAD, r.y + PAD)).collect();
        let (w, h) = rects.iter().zip(&sizes).fold((0, 0), |(w, h), (r, s)| {
            (w.max(r.x + s.0), h.max(r.y + s.1))
        });
        self.w = w + 2 * PAD;
        self.h = h + 2 * PAD;
    }

    fn place(&self, x: i32, y: i32, regions: &mut Vec<Region>, parts: &mut Vec<crate::Placed>) {
        let rect = Rect::new(x, y, self.w, self.h);
        let mut used = 0;
        if self.kind == RegionKind::Region {
            for (e, (dx, dy)) in self.entries.iter().zip(&self.offsets) {
                let r = Rect::new(x + dx, y + dy, e.fp.w, e.fp.h);
                used += e.fp.area();
                parts.push(e.placed(Slot::Lot, &self.id, r, false));
            }
        } else {
            for (c, (dx, dy)) in self.children.iter().zip(&self.offsets) {
                c.place(x + dx, y + dy, regions, parts);
            }
        }
        regions.push(Region {
            id: self.id.clone(),
            label: self.label.clone(),
            kind: self.kind,
            parent: self.parent.clone(),
            rect,
            used,
        });
    }
}

/// Where a part runs: (provider, account, region) keys.
fn home(env: Option<&Variant>) -> (String, String, String) {
    match env {
        None => (UNHOSTED.into(), ANY.into(), ANY.into()),
        Some(e) => (
            e.provider()
                .map(str::to_string)
                .unwrap_or_else(|| e.id.slug().to_string()),
            e.account()
                .map(str::to_string)
                .unwrap_or_else(|| ANY.into()),
            e.region().map(str::to_string).unwrap_or_else(|| ANY.into()),
        ),
    }
}

pub(crate) fn layout(graph: &Graph, options: &Options) -> Layout {
    let c = collect(graph, options, None);
    let nested = c.tree;
    let envs: BTreeMap<&Id, &Variant> = graph.variants.iter().map(|e| (&e.id, e)).collect();
    let mut hosts: BTreeMap<&Id, Vec<&Variant>> = BTreeMap::new();
    for e in &graph.edges {
        if e.kind == EdgeKind::RunsOn
            && let Some(env) = envs.get(&e.to)
        {
            hosts.entry(&e.from).or_default().push(env);
        }
    }
    // A part nothing hosts stands where it is released.
    for e in &graph.edges {
        if e.kind == EdgeKind::ShipsTo
            && let Some(env) = envs.get(&e.to)
            && hosts
                .get(&e.from)
                .is_none_or(|h| h.iter().all(|v| v.is_channel()))
        {
            hosts.entry(&e.from).or_default().push(env);
        }
    }

    // provider › account › region › entries, all ordered by key.
    type Tree<'a> = BTreeMap<String, BTreeMap<String, BTreeMap<String, Vec<Entry<'a>>>>>;
    let mut tree: Tree = BTreeMap::new();
    for e in c.lots {
        let env = hosts.get(&e.node.id).and_then(|v| {
            v.iter()
                .min_by_key(|env| (home(Some(env)), &env.id))
                .copied()
        });
        let (p, a, r) = home(env);
        tree.entry(p)
            .or_default()
            .entry(a)
            .or_default()
            .entry(r)
            .or_default()
            .push(e);
    }

    let mut root = Group::new(String::new(), String::new(), RegionKind::Provider, None);
    for (p, accounts) in tree {
        let pid = format!("provider:{p}");
        let mut pg = Group::new(
            pid.clone(),
            label(&p, "(unhosted)"),
            RegionKind::Provider,
            None,
        );
        for (a, regions) in accounts {
            let aid = format!("account:{p}/{a}");
            let mut ag = Group::new(
                aid.clone(),
                label(&a, "(any account)"),
                RegionKind::Account,
                Some(pid.clone()),
            );
            for (r, entries) in regions {
                let mut rg = Group::new(
                    format!("region:{p}/{a}/{r}"),
                    label(&r, "(any region)"),
                    RegionKind::Region,
                    Some(aid.clone()),
                );
                rg.entries = entries;
                ag.children.push(rg);
            }
            pg.children.push(ag);
        }
        root.children.push(pg);
    }

    let mut regions = Vec::new();
    let mut parts = Vec::new();
    let width = if root.children.is_empty() {
        12
    } else {
        root.size();
        for (c, (dx, dy)) in root.children.iter().zip(&root.offsets) {
            c.place(dx - PAD, dy - PAD, &mut regions, &mut parts);
        }
        root.w - 2 * PAD
    };
    let (r, p) = perimeter::place(&c.docks, &c.gates, width);
    regions.extend(r);
    parts.extend(p);
    nested.place(&mut parts);
    Layout {
        schema: SCHEMA_VERSION,
        projection: Projection::Deployment,
        width,
        bounds: Rect::default(),
        regions,
        parts,
        warnings: Vec::new(),
        unit: None,
    }
    .finish()
}
