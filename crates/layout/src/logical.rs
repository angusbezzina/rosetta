//! The logical projection: domain districts as an ordered strip treemap
//! (E5.1), vacant lots, local relayout and pins (E5.2).
//!
//! Fresh layout: each district packs its parts (archetype, then ID) into a
//! square-ish block with at least [`VACANCY`] spare; districts are ordered
//! (overlay order, then domain ID, unassigned last) and laid left to right
//! in strips whose blocks share the strip's height.
//!
//! With a lock, every district keeps its rectangle and every part its lot.
//! New parts take the first vacant lot in reading order. A district that
//! cannot fit its parts any more is repacked inside its rectangle; if that
//! fails it moves, alone, to a new strip below the others. Nothing else
//! moves.

use crate::pack::{self, Item, Packed};
use crate::perimeter;
use crate::{
    Entry, Layout, LayoutLock, Options, Placed, Projection, ROAD, Rect, Region, RegionKind,
    SCHEMA_VERSION, Slot, UNASSIGNED, collect, district_id,
};
use rosetta_ir::{EdgeKind, Graph, Id, Kind, Node};
use std::collections::{BTreeMap, BTreeSet};

// Fallback districts for software with multiple entry surfaces. The "~"
// namespace is reserved by layout, outside the grammar for domain slugs.
const AREAS: &[(&str, &str)] = &[
    ("~products", "Products"),
    ("~device", "On device"),
    ("~hosted", "Hosted compute"),
    ("~compute", "Compute"),
    ("~records", "Records"),
    ("~support", "Supporting code"),
    ("~delivery", "Build & distribution"),
];

fn fallback(n: &Node) -> bool {
    n.kind.profile() == "software"
        && (n.domain.is_none()
            || matches!(
                n.attrs.get("domain_from").map(|v| v.as_str()),
                Some("product" | "folder" | "neighbours")
            ))
}

fn area(n: &Node, hosted: bool) -> &'static str {
    let scope = n.attrs.get("scope").map(|v| v.as_str());
    if n.layer.as_deref() == Some("delivery") || scope == Some("build-only") {
        return "~delivery";
    }
    if matches!(scope, Some("lab" | "test" | "fixture" | "benchmark")) {
        return "~support";
    }
    match n.kind {
        Kind::Frontend => "~products",
        Kind::Package => "~support",
        Kind::Datastore | Kind::Queue | Kind::Cache | Kind::ObjectStorage => "~records",
        _ if hosted => "~hosted",
        _ if scope == Some("local") || n.attrs.get("host").is_some_and(|s| s == "device") => {
            "~device"
        }
        _ => "~compute",
    }
}

struct District<'a> {
    id: String,
    label: String,
    entries: Vec<Entry<'a>>,
    items: Vec<Item>,
}

/// A district with its rectangle and each entry's absolute lot.
struct Sited<'a> {
    d: District<'a>,
    rect: Rect,
    at: Vec<Rect>,
    pinned: Vec<bool>,
}

pub(crate) fn layout(graph: &Graph, options: &Options, previous: Option<&LayoutLock>) -> Layout {
    let c = collect(graph, options, previous);
    let pins: BTreeMap<&Id, (i32, i32)> = options.pins.iter().map(|p| (&p.part, p.at)).collect();
    let mut warnings = Vec::new();
    for p in &options.pins {
        if !c.lots.iter().any(|e| e.node.id == p.part) {
            warnings.push(format!(
                "pin on {}: no such part in a district (docks and gates cannot be pinned)",
                p.part
            ));
        }
    }

    // Group into districts, in their stable order.
    // Keep the choice across a lock round-trip, even if one product goes
    // away. A pre-existing domain layout requires an explicit fresh layout.
    let separate = previous.map_or_else(
        || {
            c.lots
                .iter()
                .filter(|e| {
                    e.node.kind == Kind::Frontend
                        && e.node.attrs.contains_key("platforms")
                        && fallback(e.node)
                })
                .nth(1)
                .is_some()
        },
        |lock| {
            lock.districts.keys().any(|id| {
                AREAS
                    .iter()
                    .any(|(key, _)| id.strip_prefix("domain:") == Some(*key))
            })
        },
    );
    let hosted: BTreeSet<_> = graph
        .edges
        .iter()
        .filter(|e| separate && e.kind == EdgeKind::RunsOn && !e.provenance.is_empty())
        .map(|e| &e.from)
        .collect();
    let mut by: BTreeMap<String, Vec<Entry>> = BTreeMap::new();
    for e in c.lots {
        let group = if separate && fallback(e.node) {
            Some(area(e.node, hosted.contains(&e.node.id)))
        } else {
            e.node.domain.as_deref()
        };
        by.entry(district_id(group)).or_default().push(e);
    }
    let rank = |id: &str| -> (usize, bool, usize, String) {
        let slug = id.trim_start_matches("domain:");
        (
            options
                .order
                .iter()
                .position(|o| o == slug)
                .unwrap_or(usize::MAX),
            slug == UNASSIGNED,
            AREAS
                .iter()
                .position(|(key, _)| *key == slug)
                .unwrap_or(usize::MAX),
            id.to_string(),
        )
    };
    let mut districts: Vec<District> = by
        .into_iter()
        .map(|(id, entries)| {
            let slug = id.trim_start_matches("domain:");
            let label = if slug == UNASSIGNED {
                "Unassigned".to_string()
            } else if let Some((_, label)) = AREAS.iter().find(|(key, _)| *key == slug) {
                label.to_string()
            } else {
                slug.to_string()
            };
            let items = entries
                .iter()
                .map(|e| Item {
                    fp: e.fp,
                    pin: pins.get(&e.node.id).copied(),
                })
                .collect();
            District {
                id,
                label,
                entries,
                items,
            }
        })
        .collect();
    districts.sort_by_cached_key(|d| rank(&d.id));

    let (width, sited) = match previous {
        None => fresh(districts),
        Some(lock) => keep(districts, lock),
    };

    let mut regions = Vec::new();
    let mut parts = Vec::new();
    for s in &sited {
        for (i, e) in s.d.entries.iter().enumerate() {
            if s.d.items[i].pin.is_some() && !s.pinned[i] {
                warnings.push(format!(
                    "pin on {} at {:?} not honoured: the lot is taken or outside its district",
                    e.node.id,
                    s.d.items[i].pin.unwrap_or_default()
                ));
            }
            parts.push(e.placed(Slot::Lot, &s.d.id, s.at[i], s.pinned[i]));
        }
        regions.push(Region {
            id: s.d.id.clone(),
            label: s.d.label.clone(),
            kind: RegionKind::District,
            parent: None,
            rect: s.rect,
            used: s.d.items.iter().map(|i| i.fp.area()).sum(),
        });
    }
    let (r, p) = perimeter::place(&c.docks, &c.gates, width);
    regions.extend(r);
    parts.extend(p);
    warnings.sort();
    let mut parts: Vec<Placed> = parts.into_iter().collect();
    c.tree.place(&mut parts);
    Layout {
        schema: SCHEMA_VERSION,
        projection: Projection::Logical,
        width,
        bounds: Rect::default(),
        regions,
        parts,
        warnings,
        unit: None,
    }
    .finish()
}

fn site<'a>(d: District<'a>, rect: Rect, p: &Packed) -> Sited<'a> {
    let at = d
        .items
        .iter()
        .zip(&p.at)
        .map(|(it, (x, y))| Rect::new(rect.x + x, rect.y + y, it.fp.w, it.fp.h))
        .collect();
    Sited {
        rect,
        at,
        pinned: p.pinned.clone(),
        d,
    }
}

fn pack_natural(d: &District) -> Packed {
    let w = pack::natural_width(&d.items);
    pack::pack(&d.items, w, None).expect("an unbounded pack always fits")
}

/// Lay districts out in strips from `y0`; returns them sited.
fn strip_out<'a>(todo: Vec<(District<'a>, Packed)>, width: i32, y0: i32) -> Vec<Sited<'a>> {
    let sizes: Vec<(i32, i32)> = todo.iter().map(|(_, p)| (p.w, p.h)).collect();
    let rects = pack::strips(&sizes, width, ROAD, y0);
    todo.into_iter()
        .zip(rects)
        .map(|((d, p), r)| site(d, r, &p))
        .collect()
}

fn fresh(districts: Vec<District>) -> (i32, Vec<Sited>) {
    let todo: Vec<(District, Packed)> = districts
        .into_iter()
        .map(|d| {
            let p = pack_natural(&d);
            (d, p)
        })
        .collect();
    let sizes: Vec<(i32, i32)> = todo.iter().map(|(_, p)| (p.w, p.h)).collect();
    let width = pack::strip_width(&sizes, ROAD);
    (width, strip_out(todo, width, 0))
}

fn keep<'a>(districts: Vec<District<'a>>, lock: &LayoutLock) -> (i32, Vec<Sited<'a>>) {
    let mut kept: Vec<Sited> = Vec::new();
    let mut moved: Vec<(District, Packed)> = Vec::new();
    for d in districts {
        let rect = lock
            .districts
            .get(&d.id)
            .copied()
            .filter(|r| r.w > 0 && r.h > 0 && !kept.iter().any(|k| k.rect.overlaps(r)));
        let Some(rect) = rect else {
            let p = pack_natural(&d);
            moved.push((d, p));
            continue;
        };
        if let Some(s) = stay(&d, rect, lock) {
            kept.push(site(d, rect, &s));
        } else if let Some(p) = pack::pack(&d.items, rect.w, Some(rect.h)) {
            // Full: relayout inside its own rectangle.
            kept.push(site(d, rect, &p));
        } else {
            let p = pack_natural(&d);
            moved.push((d, p));
        }
    }
    let widest = moved.iter().map(|(_, p)| p.w).max().unwrap_or(0);
    let width = lock.width.max(widest).max(1);
    let y0 = kept
        .iter()
        .map(|s| s.rect.bottom() + ROAD)
        .max()
        .unwrap_or(0);
    kept.extend(strip_out(moved, width, y0));
    (width, kept)
}

/// Keep every part on its locked lot, pins on their pins, and put the rest
/// on vacant lots in reading order. `None` when something does not fit.
fn stay(d: &District, rect: Rect, lock: &LayoutLock) -> Option<Packed> {
    let mut grid = pack::Grid::new(rect.w);
    let n = d.items.len();
    let mut at: Vec<Option<(i32, i32)>> = vec![None; n];
    let mut pinned = vec![false; n];
    for (i, it) in d.items.iter().enumerate() {
        if let Some((x, y)) = it.pin
            && (x + it.fp.w > rect.w || y + it.fp.h > rect.h)
        {
            // A new pin past the district's edge: relay the district out.
            return None;
        }
        if let Some((x, y)) = it.pin
            && grid.free(x, y, it.fp)
        {
            grid.occupy(x, y, it.fp);
            at[i] = Some((x, y));
            pinned[i] = true;
        }
    }
    for (i, (it, e)) in d.items.iter().zip(&d.entries).enumerate() {
        if at[i].is_some() {
            continue;
        }
        let Some(r) = lock.parts.get(e.node.id.as_str()) else {
            continue;
        };
        let (x, y) = (r.x - rect.x, r.y - rect.y);
        if r.w == it.fp.w && r.h == it.fp.h && rect.contains(r) && grid.free(x, y, it.fp) {
            grid.occupy(x, y, it.fp);
            at[i] = Some((x, y));
        }
    }
    for (i, it) in d.items.iter().enumerate() {
        if at[i].is_none() {
            let (x, y) = grid.first_fit(0, it.fp, Some(rect.h))?;
            grid.occupy(x, y, it.fp);
            at[i] = Some((x, y));
        }
    }
    Some(Packed {
        w: rect.w,
        h: rect.h,
        at: at.into_iter().map(|a| a.unwrap_or_default()).collect(),
        pinned,
        used: d.items.iter().map(|i| i.fp.area()).sum(),
    })
}
