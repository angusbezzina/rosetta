//! Parts inside parts (schema v3, section 4).
//!
//! A part with children is a small district of its own: it takes the
//! ground its children need, plus a border, and the children are packed
//! inside it in the stable order (archetype, then ID) with the same vacancy
//! rule as a district. Its size depends only on what is inside it, so the
//! stability rules of `docs/layout.md` hold at every level.

use crate::pack::{self, Item};
use crate::{Archetype, Footprint, LayoutLock, Placed, Rect, Slot, VACANCY};
use rosetta_ir::{Graph, Id, Node};
use std::collections::{BTreeMap, BTreeSet};

/// Lots between a parent's edge and its children.
const BORDER: i32 = 1;

/// The tree, read once: each parent's visible children in stable order.
pub(crate) struct Tree<'a> {
    nodes: BTreeMap<&'a Id, &'a Node>,
    children: BTreeMap<&'a Id, Vec<&'a Node>>,
    /// From the layout lock: where each child sat inside its parent, and
    /// how wide the inside of each parent was.
    prior: BTreeMap<&'a Id, (i32, i32)>,
    prior_width: BTreeMap<&'a Id, i32>,
}

impl<'a> Tree<'a> {
    pub fn of(graph: &'a Graph, hidden: &BTreeSet<&Id>, previous: Option<&LayoutLock>) -> Tree<'a> {
        let nodes: BTreeMap<&Id, &Node> = graph.nodes.iter().map(|n| (&n.id, n)).collect();
        let mut children: BTreeMap<&Id, Vec<&Node>> = BTreeMap::new();
        for n in &graph.nodes {
            if let Some(p) = &n.parent
                && nodes.contains_key(p)
                && !hidden.contains(&n.id)
            {
                children.entry(p).or_default().push(n);
            }
        }
        for v in children.values_mut() {
            v.sort_by(|a, b| (a.kind.archetype(), &a.id).cmp(&(b.kind.archetype(), &b.id)));
            v.dedup_by(|a, b| a.id == b.id);
        }
        let (mut prior, mut prior_width) = (BTreeMap::new(), BTreeMap::new());
        if let Some(lock) = previous {
            for (parent, kids) in &children {
                let Some(outer) = lock.parts.get(parent.as_str()) else {
                    continue;
                };
                prior_width.insert(*parent, outer.w - 2 * BORDER);
                for k in kids {
                    if let Some(r) = lock.parts.get(k.id.as_str()) {
                        let at = (r.x - outer.x - BORDER, r.y - outer.y - BORDER);
                        if at.0 >= 0 && at.1 >= 0 {
                            prior.insert(&k.id, at);
                        }
                    }
                }
            }
        }
        Tree {
            nodes,
            children,
            prior,
            prior_width,
        }
    }

    fn kids(&self, id: &Id) -> &[&'a Node] {
        self.children.get(id).map_or(&[], Vec::as_slice)
    }

    /// The children's footprints packed, with each one's offset from the
    /// parent's inner corner. `depth` guards against a cycle.
    fn packed(&self, node: &Node, depth: usize) -> Option<(pack::Packed, Vec<Footprint>)> {
        let kids = self.kids(&node.id);
        // Docks and gates stand in single file and do not open.
        let opens = !matches!(node.kind.archetype(), Archetype::External | Archetype::Gate);
        if kids.is_empty() || !opens || depth > 32 {
            return None;
        }
        // Inside a part, a child is at least three lots wide: room for its name.
        let fps: Vec<Footprint> = kids
            .iter()
            .map(|k| {
                let fp = self.fp(k, depth + 1);
                Footprint {
                    w: fp.w.max(3),
                    ..fp
                }
            })
            .collect();
        // A child stays where the lock has it; new ones fill the gaps.
        let items: Vec<Item> = kids
            .iter()
            .zip(&fps)
            .map(|(k, fp)| Item {
                fp: *fp,
                pin: self.prior.get(&k.id).copied(),
            })
            .collect();
        let area: i64 = fps.iter().map(|f| f.area()).sum();
        let side = ((area as f64) / (1.0 - VACANCY)).sqrt().ceil() as i32;
        let w = items
            .iter()
            .map(|i| i.fp.w + i.pin.map_or(0, |(x, _)| x))
            .fold(side.max(1), i32::max)
            .max(self.prior_width.get(&node.id).copied().unwrap_or(0));
        let mut p = pack::pack(&items, w, None).expect("an unbounded pack always fits");
        // The width keeps the spare room; the height is what is used, so a
        // part is no taller than what is inside it.
        p.h =
            p.at.iter()
                .zip(&fps)
                .map(|((_, y), fp)| y + fp.h)
                .max()
                .unwrap_or(0);
        Some((p, fps))
    }

    fn fp(&self, node: &Node, depth: usize) -> Footprint {
        let own = Footprint::of(node);
        match self.packed(node, depth) {
            None => own,
            Some((p, _)) => Footprint {
                w: own.w.max(p.w + 2 * BORDER),
                h: own.h.max(p.h + 2 * BORDER),
            },
        }
    }

    /// The ground a part takes: its own, or what its children need.
    pub fn footprint(&self, node: &Node) -> Footprint {
        self.fp(node, 0)
    }

    /// Place everything inside the parts already placed, level by level.
    pub fn place(&self, parts: &mut Vec<Placed>) {
        let mut at = 0;
        while at < parts.len() {
            let (id, rect) = (parts[at].id.clone(), parts[at].rect);
            at += 1;
            let Some((p, fps)) = self.nodes.get(&id).and_then(|n| self.packed(n, 0)) else {
                continue;
            };
            for ((kid, fp), (x, y)) in self.kids(&id).iter().zip(&fps).zip(&p.at) {
                parts.push(Placed {
                    id: kid.id.clone(),
                    kind: kid.kind,
                    archetype: kid.kind.archetype(),
                    slot: Slot::Inside,
                    region: id.to_string(),
                    rect: Rect::new(rect.x + BORDER + x, rect.y + BORDER + y, fp.w, fp.h),
                    pinned: false,
                    pose: None,
                    outline: Vec::new(),
                    bones: Vec::new(),
                });
            }
        }
    }
}
