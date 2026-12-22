//! Stable layout shared by the 2D Map, the 3D World and PR images (D4): every
//! view draws the same coordinates, so switching views never loses your
//! place. Position belongs to the layout; layers and skins never move
//! anything.
//!
//! The plane is a grid of **lots** (one unit each). There are two projections:
//!
//! - **Logical** (the default): one **district** per domain, laid out as an
//!   ordered strip treemap; parts sit on lots inside their district, with at
//!   least [`VACANCY`] of each district left as vacant lots so new parts
//!   have somewhere to go. External services are **docks** on the east edge,
//!   grouped by category in a fixed order; actors and entry points are
//!   **gates** on the west edge. A committed [`LayoutLock`] keeps every part
//!   where it was: adding a part moves nothing outside its district.
//! - **Deployment** (D6): regions nested provider › account › region. Parts
//!   keep their ID, footprint and archetype, so a viewer can morph between
//!   the two.
//!
//! See `docs/layout.md`.

mod deployment;
pub mod footprint;
mod given;
mod lock;
mod logical;
mod nest;
pub mod pack;
mod perimeter;

pub use footprint::{Archetype, Footprint};
pub use lock::LayoutLock;

use rosetta_ir::{Graph, Id, Kind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Version of the layout document.
pub const SCHEMA_VERSION: u32 = 1;
/// Lots between neighbouring districts (a road).
pub const ROAD: i32 = 1;
/// The share of every freshly laid-out district kept as vacant lots.
pub const VACANCY: f64 = 0.125;

/// An axis-aligned rectangle on the lot grid. `y` grows southwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn area(&self) -> i64 {
        i64::from(self.w) * i64::from(self.h)
    }
    pub fn contains(&self, o: &Rect) -> bool {
        o.x >= self.x && o.y >= self.y && o.right() <= self.right() && o.bottom() <= self.bottom()
    }
    pub fn overlaps(&self, o: &Rect) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }
    /// The smallest rectangle holding both.
    pub fn union(&self, o: &Rect) -> Rect {
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect::new(
            x,
            y,
            self.right().max(o.right()) - x,
            self.bottom().max(o.bottom()) - y,
        )
    }
}

/// Which grouping the layout shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Projection {
    /// Districts by domain.
    #[default]
    Logical,
    /// Provider › account › region.
    Deployment,
    /// The thing in its real shape: positions given by the source, not
    /// assigned by Rosetta.
    Body,
}

/// What a region is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RegionKind {
    /// A domain's district (logical projection).
    District,
    /// A category of external services on the east edge.
    Docks,
    /// Actors or entry points on the west edge.
    Gates,
    /// Deployment projection: a hosting provider.
    Provider,
    /// Deployment projection: an account or project within a provider.
    Account,
    /// Deployment projection: a region within an account.
    Region,
}

/// A labelled area of the map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Region {
    /// `domain:<slug>`, `docks:<category>`, `gates:<actor|entry>`,
    /// `provider:<p>`, `account:<p>/<a>` or `region:<p>/<a>/<r>`.
    pub id: String,
    pub label: String,
    pub kind: RegionKind,
    /// The enclosing region, in the deployment projection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub rect: Rect,
    /// Lots covered by parts.
    pub used: i64,
}

/// Where a part sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    /// On lots inside a district or deployment region.
    Lot,
    /// An external service, on the east edge.
    Dock,
    /// An actor or entry point, on the west edge.
    Gate,
    /// Inside another part; `region` is that part's ID.
    Inside,
}

/// A part's place on the map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Placed {
    pub id: Id,
    pub kind: Kind,
    pub archetype: Archetype,
    pub slot: Slot,
    /// The region it sits in.
    pub region: String,
    pub rect: Rect,
    /// Placed where the overlay pins it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// In a given layout: where the part is in three dimensions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose: Option<Pose>,
    /// In a given layout: the part's outline in the plane the Map draws,
    /// as a convex polygon. `rect` is its bounding rectangle.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outline: Vec<[i32; 2]>,
    /// In a given layout, for a part whose source gives no shape Rosetta
    /// can draw (none, or a mesh): the points its bone runs to from
    /// `pose.at`, in the layout's unit. A bone is a bar between the part's
    /// joints: a schematic of where it reaches, not its outline.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bones: Vec<[i32; 3]>,
}

/// A position and a rotation in a given layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Pose {
    /// The part's origin, in whole units of the layout's `unit`.
    pub at: [i32; 3],
    /// Its rotation, a unit quaternion `[w, x, y, z]`.
    pub rot: [f64; 4],
}

/// One projection of the map: the document the viewer draws.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Layout {
    /// Layout document version; always 1.
    pub schema: u32,
    pub projection: Projection,
    /// Width of the plane that holds districts or deployment regions; docks
    /// sit east of it, gates west of it.
    pub width: i32,
    /// Everything drawn, in lots.
    pub bounds: Rect,
    /// Sorted by ID.
    pub regions: Vec<Region>,
    /// Sorted by ID.
    pub parts: Vec<Placed>,
    /// Pins that could not be honoured, and similar notes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// Present in a given layout: the real unit its coordinates are whole
    /// numbers of (`mm`). Absent when coordinates are lots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

impl Layout {
    pub fn part(&self, id: &Id) -> Option<&Placed> {
        self.parts
            .binary_search_by(|p| p.id.cmp(id))
            .ok()
            .map(|i| &self.parts[i])
    }
    pub fn region(&self, id: &str) -> Option<&Region> {
        self.regions
            .binary_search_by(|r| r.id.as_str().cmp(id))
            .ok()
            .map(|i| &self.regions[i])
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("layout serialises")
    }

    fn finish(mut self) -> Layout {
        self.regions.sort_by(|a, b| a.id.cmp(&b.id));
        self.parts.sort_by(|a, b| a.id.cmp(&b.id));
        let mut bounds: Option<Rect> = None;
        for r in self
            .regions
            .iter()
            .map(|r| r.rect)
            .chain(self.parts.iter().map(|p| p.rect))
        {
            bounds = Some(bounds.map_or(r, |b| b.union(&r)));
        }
        self.bounds = bounds.unwrap_or_default();
        self
    }
}

/// A part pinned to a lot in its district, from the overlay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub part: Id,
    /// Column and row within the district, from its north-west corner.
    pub at: (i32, i32),
}

/// What the overlay says about layout.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// District order for a fresh layout; unlisted domains follow by ID.
    pub order: Vec<String>,
    pub pins: Vec<Pin>,
    /// Parts hidden from every view; they get no place.
    pub hidden: Vec<Id>,
    /// For a given layout: the position of each joint that is not at
    /// zero, in radians or metres.
    pub pose: std::collections::BTreeMap<Id, f64>,
}

/// Region ID of a domain's district. Parts without a domain share
/// `domain:~unassigned`, which sorts last.
pub fn district_id(domain: Option<&str>) -> String {
    format!("domain:{}", domain.unwrap_or(UNASSIGNED))
}

const UNASSIGNED: &str = "~unassigned";

/// Lay out the logical projection. With `previous` (the committed lock),
/// parts and districts stay where they were; without it the layout is
/// fresh. Either way the result depends only on the inputs.
pub fn logical(graph: &Graph, options: &Options, previous: Option<&LayoutLock>) -> Layout {
    logical::layout(graph, options, previous)
}

/// Lay out the body projection: the product in its real shape, from
/// positions its source gives. `None` when no selected profile gives any.
pub fn body(graph: &Graph, options: &Options) -> Option<Layout> {
    given::applies(graph).then(|| given::body(graph, options))
}

/// The body in each named pose (a variant on the `pose` axis that sets
/// joint positions), by variant ID. Empty when there is no body.
pub fn poses(graph: &Graph, options: &Options) -> std::collections::BTreeMap<String, Layout> {
    if !given::applies(graph) {
        return Default::default();
    }
    graph
        .variants
        .iter()
        .filter(|v| v.axis == "pose")
        .map(|v| {
            let mut o = options.clone();
            o.pose = joint_positions(v);
            (v.id.to_string(), given::body(graph, &o))
        })
        .collect()
}

/// The joint positions a pose sets, in radians or metres.
pub fn joint_positions(pose: &rosetta_ir::Variant) -> std::collections::BTreeMap<Id, f64> {
    pose.set
        .iter()
        .filter_map(|(joint, values)| {
            let q = rosetta_ir::Quantity::parse(values.get("position")?)?;
            Some((joint.clone(), q.base))
        })
        .collect()
}

/// Lay out the deployment projection (provider › account › region).
pub fn deployment(graph: &Graph, options: &Options) -> Layout {
    deployment::layout(graph, options)
}

/// A part to place, with its ground.
pub(crate) struct Entry<'a> {
    pub node: &'a rosetta_ir::Node,
    pub fp: Footprint,
    pub arch: Archetype,
}

impl Entry<'_> {
    pub fn placed(&self, slot: Slot, region: &str, rect: Rect, pinned: bool) -> Placed {
        Placed {
            id: self.node.id.clone(),
            kind: self.node.kind,
            archetype: self.arch,
            slot,
            region: region.to_string(),
            rect,
            pinned,
            pose: None,
            outline: Vec::new(),
            bones: Vec::new(),
        }
    }
}

/// The parts to place, split by slot, each list in its stable order:
/// archetype, then ID.
pub(crate) struct Collected<'a> {
    pub tree: nest::Tree<'a>,
    pub lots: Vec<Entry<'a>>,
    pub docks: Vec<Entry<'a>>,
    pub gates: Vec<Entry<'a>>,
}

pub(crate) fn collect<'a>(
    graph: &'a Graph,
    options: &Options,
    previous: Option<&LayoutLock>,
) -> Collected<'a> {
    let hidden: std::collections::BTreeSet<&Id> = options.hidden.iter().collect();
    let tree = nest::Tree::of(graph, &hidden, previous);
    let known: std::collections::BTreeSet<&Id> = graph.nodes.iter().map(|n| &n.id).collect();
    let mut c = Collected {
        lots: Vec::new(),
        docks: Vec::new(),
        gates: Vec::new(),
        tree,
    };
    for node in &graph.nodes {
        // A nested part is placed inside its parent, not on a lot of its own.
        let nested = node.parent.as_ref().is_some_and(|p| known.contains(p));
        if hidden.contains(&node.id) || nested {
            continue;
        }
        let arch = node.kind.archetype();
        let e = Entry {
            node,
            fp: c.tree.footprint(node),
            arch,
        };
        match arch {
            Archetype::External => c.docks.push(e),
            Archetype::Gate => c.gates.push(e),
            _ => c.lots.push(e),
        }
    }
    for v in [&mut c.lots, &mut c.docks, &mut c.gates] {
        v.sort_by(|a, b| (a.arch, &a.node.id).cmp(&(b.arch, &b.node.id)));
        v.dedup_by(|a, b| a.node.id == b.node.id);
    }
    c
}

/// Both projections, as the viewer loads them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Layouts {
    pub logical: Layout,
    pub deployment: Layout,
    /// The product in its real shape, when a profile gives positions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Layout>,
    /// The body in each named pose, by the pose's variant ID.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub poses: std::collections::BTreeMap<String, Layout>,
}

/// JSON Schema of [`Layouts`], for the viewer's generated types.
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(Layouts);
    let mut s = serde_json::to_string_pretty(&schema).expect("schema serialises");
    s.push('\n');
    s
}
