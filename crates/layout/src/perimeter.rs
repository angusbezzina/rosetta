//! Docks and gates around the edge of the map (E5.3).
//!
//! External services are **docks** on the east edge, grouped by category in
//! a fixed order, then by ID. Actors and entry points are **gates** on the
//! west edge: actors first, then entry points. Positions depend only on the
//! docks and gates themselves and on the plane width, which the lock keeps,
//! so adding a part inside a district never moves them.

use crate::{Entry, Placed, ROAD, Rect, Region, RegionKind, Slot};
use rosetta_ir::Kind;

/// Dock categories in the order they line the east edge, so related
/// services sit together and the order never depends on what is present.
/// Unlisted categories follow alphabetically, then `other`.
pub const DOCK_ORDER: &[&str] = &[
    "payments",
    "commerce",
    "auth",
    "email",
    "messaging",
    "customer-messaging",
    "notifications",
    "push-notifications",
    "realtime",
    "ai",
    "vector-database",
    "database",
    "backend-platform",
    "cache",
    "queue",
    "workflow",
    "storage",
    "media",
    "cdn",
    "hosting",
    "search",
    "maps",
    "shipping",
    "crm",
    "cms",
    "analytics",
    "feature-flags",
    "observability",
    "incident-management",
    "cloud-sdk",
    "orm",
    "rpc",
    "ci",
    "iac",
    "devtools",
];

fn category_rank(c: &str) -> (usize, &str) {
    match DOCK_ORDER.iter().position(|x| *x == c) {
        Some(i) => (i, ""),
        None if c == "other" => (DOCK_ORDER.len() + 1, ""),
        None => (DOCK_ORDER.len(), c),
    }
}

/// Docks and gates for a plane `width` lots wide whose top edge is y = 0.
pub(crate) fn place(docks: &[Entry], gates: &[Entry], width: i32) -> (Vec<Region>, Vec<Placed>) {
    // A file wraps into a new column at this depth; it depends on the plane
    // width only, never on how tall the districts are.
    let depth = width.max(12);
    let mut regions = Vec::new();
    let mut parts = Vec::new();

    let mut groups: Vec<(String, Vec<&Entry>)> = Vec::new();
    for e in docks {
        let cat = e
            .node
            .attrs
            .get("category")
            .map(|v| v.as_str())
            .unwrap_or("other");
        match groups.iter_mut().find(|(c, _)| c == cat) {
            Some((_, v)) => v.push(e),
            None => groups.push((cat.to_string(), vec![e])),
        }
    }
    groups.sort_by(|a, b| category_rank(&a.0).cmp(&category_rank(&b.0)));
    let x0 = width + 2 * ROAD;
    file(
        &mut regions,
        &mut parts,
        groups,
        x0,
        depth,
        1,
        RegionKind::Docks,
        Slot::Dock,
    );

    let gate_groups: Vec<(String, Vec<&Entry>)> = [("actor", Kind::Actor), ("entry", Kind::Entry)]
        .into_iter()
        .map(|(name, k)| {
            (
                name.to_string(),
                gates
                    .iter()
                    .filter(|e| e.node.kind == k)
                    .collect::<Vec<_>>(),
            )
        })
        .filter(|(_, v)| !v.is_empty())
        .collect();
    let gate_w = gates.iter().map(|e| e.fp.w).max().unwrap_or(3);
    file(
        &mut regions,
        &mut parts,
        gate_groups,
        -2 * ROAD - gate_w,
        depth,
        -1,
        RegionKind::Gates,
        Slot::Gate,
    );
    (regions, parts)
}

/// Stack groups in a single file starting at `(x0, 0)`, wrapping into a new
/// column (eastwards for `dir = 1`, westwards for `-1`) past `depth`.
#[allow(clippy::too_many_arguments)]
fn file(
    regions: &mut Vec<Region>,
    parts: &mut Vec<Placed>,
    groups: Vec<(String, Vec<&Entry>)>,
    x0: i32,
    depth: i32,
    dir: i32,
    kind: RegionKind,
    slot: Slot,
) {
    let prefix = match kind {
        RegionKind::Docks => "docks",
        _ => "gates",
    };
    let col_w = groups
        .iter()
        .flat_map(|(_, v)| v.iter().map(|e| e.fp.w))
        .max()
        .unwrap_or(3);
    let mut x = x0;
    let mut y = 0;
    for (name, entries) in groups {
        let id = format!("{prefix}:{name}");
        let mut area: Option<Rect> = None;
        let mut used = 0;
        // A group starts a new column rather than split, so each group's
        // area is one rectangle that overlaps no other.
        let height: i32 = entries.iter().map(|e| e.fp.h).sum();
        if y > 0 && y + height > depth {
            x += dir * (col_w + ROAD);
            y = 0;
        }
        let start_x = x;
        for e in entries {
            if y > 0 && y + e.fp.h > depth {
                x += dir * (col_w + ROAD);
                y = 0;
            }
            let r = Rect::new(x, y, e.fp.w, e.fp.h);
            area = Some(area.map_or(r, |a| a.union(&r)));
            used += e.fp.area();
            parts.push(e.placed(slot, &id, r, false));
            y += e.fp.h;
        }
        regions.push(Region {
            id,
            label: name,
            kind,
            parent: None,
            rect: area.unwrap_or_default(),
            used,
        });
        // Room for the next group's label.
        y += 2 * ROAD;
        if x != start_x {
            // It spilled over several columns: the next group starts afresh.
            x += dir * (col_w + ROAD);
            y = 0;
        }
    }
}
