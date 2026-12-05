//! The product graph: parts, typed edges, variants and provenance.

use crate::id::{Fingerprint, Id};
use crate::kind::{EdgeKind, Family, Kind};
use crate::value::Attrs;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Version of the IR this crate reads and writes.
pub const SCHEMA_VERSION: u32 = 3;

/// Where a claim about a part or edge came from.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Stated outright in config: a manifest, IaC, a deploy file.
    Declared,
    /// Derived from code: an SDK import, a URL, an env var read.
    Inferred,
    /// Seen at runtime: traces, logs, cloud inventory.
    Observed,
    /// Written by a person in the overlay and approved in a PR.
    Curated,
    /// Proposed by an agent; never accepted without human approval.
    Agent,
}

/// A pointer to the evidence for a claim.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub struct Evidence {
    /// Path relative to the repo root, `/`-separated.
    pub file: String,
    /// Repo name, when the graph spans several repos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// First line, 1-based.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// Last line, 1-based, inclusive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_line: Option<u32>,
    /// A short excerpt. Never a secret value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
    /// Where in the source, in the source's own terms. A text file's
    /// evidence still gives a line; the anchor is what survives an edit
    /// that shifts lines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Anchor>,
}

/// A position that means something in the source's own terms.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub struct Anchor {
    /// An element in a structured file (XML, JSON, YAML), as a path such
    /// as `robot/joint[@name='elbow_joint']/limit`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// A section of a document, by its heading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    /// An element with an ID of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// A page of a paged file, from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
}

impl Anchor {
    pub fn path(p: impl Into<String>) -> Anchor {
        Anchor {
            path: Some(p.into()),
            ..Anchor::default()
        }
    }

    /// The anchor as a person reads it.
    pub fn text(&self) -> String {
        let mut out: Vec<String> = Vec::new();
        out.extend(self.path.clone());
        out.extend(self.heading.iter().map(|h| format!("§ {h}")));
        out.extend(self.id.iter().map(|i| format!("#{i}")));
        out.extend(self.page.iter().map(|p| format!("page {p}")));
        out.join(", ")
    }
}

/// One source's claim, with its evidence.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub struct Provenance {
    pub source: Source,
    /// The extractor, curator or agent that made the claim, such as `npm` or `terraform`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<Evidence>,
    /// How sure the claim is, as a percentage. Absent means stated outright;
    /// the linker sets it on every identity join and inferred edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<u8>,
}

/// A part's real shape, in the unit its profile names (metres for a
/// robot), with where it sits in the part's own frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Shape {
    #[serde(flatten)]
    pub form: Form,
    /// Offset of the shape's centre from the part's frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xyz: Option<[f64; 3]>,
    /// Its rotation in that frame: roll, pitch and yaw, in radians.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rpy: Option<[f64; 3]>,
}

/// The form of a [`Shape`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    /// A box, by its size along x, y and z.
    Box {
        size: [f64; 3],
    },
    /// A cylinder along z, by radius and length.
    Cylinder {
        r: f64,
        l: f64,
    },
    Sphere {
        r: f64,
    },
    /// A mesh file in the repo. Rosetta never opens it; a viewer may.
    Mesh {
        file: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scale: Option<[f64; 3]>,
    },
}

impl Shape {
    pub fn of(form: Form) -> Shape {
        Shape {
            form,
            xyz: None,
            rpy: None,
        }
    }

    /// Half the shape's extent along its own x, y and z; `None` for a
    /// mesh, whose size is not known without opening it.
    pub fn half_extent(&self) -> Option<[f64; 3]> {
        match &self.form {
            Form::Box { size } => Some([size[0] / 2.0, size[1] / 2.0, size[2] / 2.0]),
            Form::Cylinder { r, l } => Some([*r, *r, l / 2.0]),
            Form::Sphere { r } => Some([*r, *r, *r]),
            Form::Mesh { .. } => None,
        }
    }
}

/// A system-level part of the product.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Node {
    pub id: Id,
    pub kind: Kind,
    /// Display name.
    pub name: String,
    /// Other IDs sources gave this part, joined into it by the linker. The
    /// overlay may name a part by any of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Repo that defines the part, in a multi-repo product.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// Main source directory, relative to the repo root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Layer this part belongs to; absent means the default layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    /// The domain (a slug) the part is grouped under in the logical view.
    /// The overlay decides when it names the part; otherwise the linker
    /// assigns one (see `rosetta_link::domains`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    /// The part this one is inside, when it is nested. The ID does not
    /// encode the parent, so moving a part keeps its ID. A nested part
    /// belongs to its root's domain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<Id>,
    /// The part's real shape, when its source gives one. Extractors set
    /// it; nobody writes it by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
    /// Grouped resources folded into this part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    /// True when this repo only references the part; another repo defines it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stub: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<Fingerprint>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub provenance: Vec<Provenance>,
    /// Named facts about the part, such as a runtime, an image name or a
    /// mass. Values are typed; see [`crate::Value`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attrs: Attrs,
}

impl Node {
    pub fn new(id: Id, kind: Kind, name: impl Into<String>) -> Node {
        Node {
            id,
            kind,
            name: name.into(),
            aliases: Vec::new(),
            description: None,
            repo: None,
            path: None,
            layer: None,
            domain: None,
            parent: None,
            shape: None,
            members: Vec::new(),
            stub: false,
            fingerprint: None,
            provenance: Vec::new(),
            attrs: Attrs::default(),
        }
    }
}

/// A typed connection between two parts, or from a part to an environment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Edge {
    pub from: Id,
    pub to: Id,
    pub kind: EdgeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    /// Named facts about the connection, such as a protocol, a port or a
    /// joint's limits. They never make a second connection: a connection
    /// is still identified by `(from, kind, to)`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attrs: Attrs,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub provenance: Vec<Provenance>,
}

impl Edge {
    pub fn new(from: Id, kind: EdgeKind, to: Id) -> Edge {
        Edge {
            from,
            to,
            kind,
            label: None,
            layer: None,
            attrs: Attrs::default(),
            provenance: Vec::new(),
        }
    }

    /// Edges are identified by `(from, kind, to)`.
    pub fn key(&self) -> (&Id, EdgeKind, &Id) {
        (&self.from, self.kind, &self.to)
    }

    /// True when no claim states the edge outright: every source is
    /// `inferred` or `agent`. Renderers and exports must show such edges
    /// as inferred, never as declared.
    pub fn is_inferred(&self) -> bool {
        !self.provenance.is_empty()
            && self
                .provenance
                .iter()
                .all(|p| matches!(p.source, Source::Inferred | Source::Agent))
    }

    /// The highest confidence among the edge's claims; `None` when a claim
    /// states it outright or none carries a confidence.
    pub fn confidence(&self) -> Option<u8> {
        if !self.is_inferred() {
            return None;
        }
        self.provenance.iter().filter_map(|p| p.confidence).max()
    }
}

/// An alternative state of the same product, on one axis: a hosting stage
/// (`env:gcp-prod`), a release channel (`channel:npm`), a pose.
///
/// Variants differ in two ways. **Membership**: a part points at a variant
/// with a connection whose kind names the axis (`runs_on`, `ships_to`).
/// **Overrides**: a variant gives parts new attribute values (`set`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Variant {
    /// An ID in the axis's family, such as `env:gcp-staging`.
    pub id: Id,
    /// The axis this variant is on, as a profile declares it.
    pub axis: String,
    pub name: String,
    /// Facts about the variant. A hosting stage has `provider`, `account`,
    /// `region` and `stage`; a release channel has `provider`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attrs: BTreeMap<String, String>,
    /// Attribute values parts take in this variant, by part ID.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub set: BTreeMap<Id, BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub provenance: Vec<Provenance>,
}

impl Variant {
    /// The axis of hosting stages.
    pub const STAGE: &'static str = "stage";
    /// The axis of release channels.
    pub const CHANNEL: &'static str = "channel";

    /// A variant on the axis its ID's family belongs to (`stage` when the
    /// family names none).
    pub fn new(id: Id, name: &str) -> Variant {
        let axis = id.family().axis().unwrap_or(Self::STAGE).to_string();
        Variant {
            id,
            axis,
            name: name.to_string(),
            attrs: BTreeMap::new(),
            set: BTreeMap::new(),
            provenance: Vec::new(),
        }
    }

    /// The same variant with an attribute set; `None` leaves it out.
    pub fn with(mut self, key: &str, value: Option<&str>) -> Variant {
        self.put(key, value);
        self
    }

    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.get(key).map(String::as_str)
    }

    /// Set an attribute; `None` leaves it as it is.
    pub fn put(&mut self, key: &str, value: Option<impl Into<String>>) {
        if let Some(v) = value {
            self.attrs.insert(key.to_string(), v.into());
        }
    }

    /// Provider, such as `gcp`, `aws`, `cloudflare`, `vercel`, `device`.
    pub fn provider(&self) -> Option<&str> {
        self.attr("provider")
    }

    /// Account, project or subscription within the provider.
    pub fn account(&self) -> Option<&str> {
        self.attr("account")
    }

    pub fn region(&self) -> Option<&str> {
        self.attr("region")
    }

    /// Stage, such as `staging` or `prod`.
    pub fn stage(&self) -> Option<&str> {
        self.attr("stage")
    }

    /// Whether parts are released here rather than run here.
    pub fn is_channel(&self) -> bool {
        self.axis == Self::CHANNEL
    }
}

/// The whole product graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Graph {
    /// IR version; always 2 for this crate.
    pub schema: u32,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<Variant>,
}

impl Default for Graph {
    fn default() -> Self {
        Graph {
            schema: SCHEMA_VERSION,
            nodes: Vec::new(),
            edges: Vec::new(),
            variants: Vec::new(),
        }
    }
}

/// A structural problem in a graph.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GraphError {
    #[error(
        "{id} is a {kind}, a kind of the `{profile}` profile, which this product does not select (`[product] profiles` in atlas.toml)"
    )]
    Profile {
        id: Id,
        kind: Kind,
        profile: &'static str,
    },
    #[error("unsupported IR schema version {0} (expected {SCHEMA_VERSION})")]
    Version(u32),
    #[error("duplicate ID `{0}`")]
    DuplicateId(Id),
    #[error("node `{id}` has kind `{kind}`, which belongs to the `{expected}` family")]
    FamilyMismatch {
        id: Id,
        kind: Kind,
        expected: Family,
    },
    #[error("variant `{id}` is on the `{axis}` axis, whose IDs use the `{expected}` family")]
    VariantFamily {
        id: Id,
        axis: String,
        expected: String,
    },
    #[error("variant `{id}` is on `{axis}`, which no profile declares as an axis")]
    UnknownAxis { id: Id, axis: String },
    #[error("edge {from} -{kind}-> {to}: unknown endpoint `{missing}`")]
    DanglingEdge {
        from: Id,
        kind: EdgeKind,
        to: Id,
        missing: Id,
    },
    #[error(
        "edge {from} -{kind}-> {to}: only a connection kind that names an axis may point at a variant, and it must point at a variant on that axis"
    )]
    VariantEdge { from: Id, kind: EdgeKind, to: Id },
    #[error("`{id}` is inside `{parent}`, which is not a part")]
    UnknownParent { id: Id, parent: Id },
    #[error("`{0}` is inside itself (its parents form a cycle)")]
    ParentCycle(Id),
    #[error("duplicate edge {from} -{kind}-> {to}")]
    DuplicateEdge { from: Id, kind: EdgeKind, to: Id },
}

impl Graph {
    pub fn node(&self, id: &Id) -> Option<&Node> {
        self.nodes.iter().find(|n| &n.id == id)
    }

    /// The parts directly inside `id`, in graph order.
    pub fn children<'a>(&'a self, id: &'a Id) -> impl Iterator<Item = &'a Node> {
        self.nodes
            .iter()
            .filter(move |n| n.parent.as_ref() == Some(id))
    }

    /// The outermost part `id` is inside; `id` itself when it is not
    /// nested. Stops at a missing parent or a cycle.
    pub fn root_of<'a>(&'a self, id: &'a Id) -> &'a Id {
        let parents: BTreeMap<&Id, &Id> = self
            .nodes
            .iter()
            .filter_map(|n| Some((&n.id, n.parent.as_ref()?)))
            .collect();
        let mut at = id;
        for _ in 0..self.nodes.len() {
            match parents.get(at) {
                Some(p) => at = p,
                None => break,
            }
        }
        at
    }

    /// How deep `id` is nested: 1 for a part with no parent.
    pub fn depth_of(&self, id: &Id) -> usize {
        let mut depth = 1;
        let mut at = id;
        while let Some(p) = self.node(at).and_then(|n| n.parent.as_ref()) {
            depth += 1;
            at = p;
            if depth > self.nodes.len() {
                break;
            }
        }
        depth
    }

    /// Parts whose kind none of the selected profiles declares.
    pub fn outside_profiles(&self, profiles: &[String]) -> Vec<GraphError> {
        self.nodes
            .iter()
            .filter(|n| !profiles.iter().any(|p| p == n.kind.profile()))
            .map(|n| GraphError::Profile {
                id: n.id.clone(),
                kind: n.kind,
                profile: n.kind.profile(),
            })
            .collect()
    }

    /// Check the graph's structure. Returns every problem found.
    pub fn validate(&self) -> Result<(), Vec<GraphError>> {
        let mut errs = Vec::new();
        if self.schema != SCHEMA_VERSION {
            errs.push(GraphError::Version(self.schema));
        }
        let mut seen = BTreeSet::new();
        for n in &self.nodes {
            if !seen.insert(&n.id) {
                errs.push(GraphError::DuplicateId(n.id.clone()));
            }
            let expected = n.kind.family();
            let fam = n.id.family();
            // Packages may use `pkg:` or `mod:`.
            let ok = fam == expected || (n.kind == Kind::Package && fam == Family::Mod);
            if !ok {
                errs.push(GraphError::FamilyMismatch {
                    id: n.id.clone(),
                    kind: n.kind,
                    expected,
                });
            }
        }
        let parents: BTreeMap<&Id, &Id> = self
            .nodes
            .iter()
            .filter_map(|n| Some((&n.id, n.parent.as_ref()?)))
            .collect();
        for (id, parent) in &parents {
            if !seen.contains(parent) {
                errs.push(GraphError::UnknownParent {
                    id: (*id).clone(),
                    parent: (*parent).clone(),
                });
                continue;
            }
            // Walk up; meeting this part again is a cycle.
            let mut at = *parent;
            for _ in 0..self.nodes.len() {
                if at == *id {
                    errs.push(GraphError::ParentCycle((*id).clone()));
                    break;
                }
                match parents.get(at) {
                    Some(p) => at = p,
                    None => break,
                }
            }
        }
        let mut variants: BTreeMap<&Id, &str> = BTreeMap::new();
        for v in &self.variants {
            if !seen.insert(&v.id) {
                errs.push(GraphError::DuplicateId(v.id.clone()));
            }
            match rosetta_profile::axis(&v.axis) {
                None => errs.push(GraphError::UnknownAxis {
                    id: v.id.clone(),
                    axis: v.axis.clone(),
                }),
                Some(a) if a.family != v.id.family().prefix() => {
                    errs.push(GraphError::VariantFamily {
                        id: v.id.clone(),
                        axis: v.axis.clone(),
                        expected: a.family.clone(),
                    });
                }
                Some(_) => {}
            }
            variants.insert(&v.id, v.axis.as_str());
        }
        let nodes: BTreeSet<&Id> = self.nodes.iter().map(|n| &n.id).collect();
        let mut edge_keys = BTreeSet::new();
        for e in &self.edges {
            if !nodes.contains(&e.from) {
                errs.push(dangling(e, &e.from));
            }
            let to_axis = variants.get(&e.to).copied();
            if to_axis.is_none() && !nodes.contains(&e.to) && e.kind.to_axis().is_none() {
                errs.push(dangling(e, &e.to));
            } else if to_axis != e.kind.to_axis() {
                errs.push(GraphError::VariantEdge {
                    from: e.from.clone(),
                    kind: e.kind,
                    to: e.to.clone(),
                });
            }
            if !edge_keys.insert(e.key()) {
                errs.push(GraphError::DuplicateEdge {
                    from: e.from.clone(),
                    kind: e.kind,
                    to: e.to.clone(),
                });
            }
        }
        if errs.is_empty() { Ok(()) } else { Err(errs) }
    }

    /// Sort everything into a canonical order so that equal graphs serialise
    /// to identical bytes: nodes and environments by ID, edges by
    /// `(from, kind, to)`, provenance and evidence sorted and deduplicated.
    pub fn canonicalize(&mut self) {
        for n in &mut self.nodes {
            canon_prov(&mut n.provenance);
            n.aliases.sort();
            n.aliases.dedup();
            n.members.sort();
            n.members.dedup();
        }
        for e in &mut self.edges {
            canon_prov(&mut e.provenance);
        }
        for e in &mut self.variants {
            canon_prov(&mut e.provenance);
        }
        self.nodes.sort_by(|a, b| a.id.cmp(&b.id));
        self.variants.sort_by(|a, b| a.id.cmp(&b.id));
        self.edges.sort_by(|a, b| a.key().cmp(&b.key()));
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("graph serialises") + "\n"
    }

    pub fn from_json(s: &str) -> Result<Graph, serde_json::Error> {
        serde_json::from_str(s)
    }
}

fn dangling(e: &Edge, missing: &Id) -> GraphError {
    GraphError::DanglingEdge {
        from: e.from.clone(),
        kind: e.kind,
        to: e.to.clone(),
        missing: missing.clone(),
    }
}

fn canon_prov(p: &mut Vec<Provenance>) {
    for x in p.iter_mut() {
        x.evidence.sort();
        x.evidence.dedup();
    }
    p.sort();
    p.dedup();
}
