//! Ground-truth files (`truth.toml`, see `docs/truth-format.md`).

use rosetta_ir::{Diagnostic, Edge, EdgeKind, Graph, Id, Kind, Node, Provenance, Source};
use rosetta_overlay::{Loaded, parse_file};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_spanned::Spanned;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Truth {
    pub meta: Meta,
    #[serde(default, rename = "node")]
    pub nodes: Vec<TruthNode>,
    #[serde(default, rename = "edge")]
    pub edges: Vec<TruthEdge>,
    #[serde(default, rename = "trap")]
    pub traps: Vec<Trap>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    pub repo: String,
    #[serde(default)]
    pub commit: Option<String>,
    #[serde(default)]
    pub scored_env: Option<String>,
    #[serde(default)]
    pub ignore: Vec<String>,
    #[serde(default)]
    pub grouping: Option<String>,
    #[serde(default)]
    pub layers: BTreeMap<String, String>,
    #[serde(default)]
    pub workspace: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Conf {
    #[default]
    Seen,
    Guess,
    /// Left by a walk-through for the owner to settle. Fails validation.
    Check,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TruthNode {
    #[schemars(with = "String")]
    pub id: Spanned<String>,
    pub kind: Kind,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub layer: Option<Spanned<String>>,
    #[serde(default)]
    pub host: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub members: Vec<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    /// Expected explicit platform targets. Empty leaves targets unscored.
    #[serde(default)]
    pub platforms: Vec<String>,
    /// Expected launch role, scored independently of package identity.
    #[serde(default)]
    pub runtime_role: Option<String>,
    #[serde(default)]
    pub stub: bool,
    #[serde(default)]
    pub conf: Conf,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub why: Option<String>,
    #[serde(default)]
    pub why_by: Option<String>,
    #[serde(default)]
    /// A TOML date or a `YYYY-MM-DD` string.
    #[schemars(with = "Option<String>")]
    pub why_date: Option<toml::Value>,
}

impl TruthNode {
    /// The node's global ID: `<family of kind>:<id>`.
    pub fn global_id(&self) -> Option<Id> {
        Id::parse(&format!(
            "{}:{}",
            self.kind.family().prefix(),
            self.id.get_ref()
        ))
        .ok()
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TruthEdge {
    #[schemars(with = "String")]
    pub from: Spanned<String>,
    #[schemars(with = "String")]
    pub to: Spanned<String>,
    pub kind: EdgeKind,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub layer: Option<Spanned<String>>,
    #[serde(default)]
    pub conf: Conf,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Trap {
    pub what: String,
    pub expect: String,
    #[serde(default)]
    pub conf: Conf,
}

/// Load and validate a truth file.
pub fn load(path: &Path) -> Result<Loaded<Truth>, Vec<Diagnostic>> {
    let t = parse_file::<Truth>(path).map_err(|d| vec![d])?;
    let diags = validate(&t);
    if diags.is_empty() { Ok(t) } else { Err(diags) }
}

/// Every problem in a parsed truth file.
pub fn validate(t: &Loaded<Truth>) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let d = |span, msg: String| Diagnostic::at(&t.path, &t.source, Some(span), msg);
    let v = &t.value;
    let layer_ok = |l: &Option<Spanned<String>>, diags: &mut Vec<Diagnostic>| {
        if let Some(l) = l
            && !v.meta.layers.contains_key(l.get_ref())
        {
            diags.push(d(
                l.span(),
                format!("layer `{}` is not declared in [meta] layers", l.get_ref()),
            ));
        }
    };

    let mut ids = BTreeSet::new();
    for n in &v.nodes {
        let id = n.id.get_ref();
        // A family with segments takes a path of slugs: `heron/elbow`.
        let segments = n.kind.family().allows_segments();
        let ok = if segments {
            id.split('/')
                .all(|p| !p.is_empty() && rosetta_ir::slugify(p) == p)
        } else {
            rosetta_ir::slugify(id) == *id
        };
        if !ok {
            diags.push(d(
                n.id.span(),
                format!("node id `{id}` must be a slug (lowercase letters, digits and `-`)"),
            ));
        } else if !ids.insert(id.as_str()) {
            diags.push(d(n.id.span(), format!("node `{id}` is defined twice")));
        }
        if n.conf == Conf::Check {
            diags.push(d(
                n.id.span(),
                format!("node `{id}` is still marked conf = \"check\""),
            ));
        }
        for value in n.platforms.iter().chain(n.runtime_role.iter()) {
            if value.is_empty() || value.trim() != value || value.contains(',') {
                diags.push(d(
                    n.id.span(),
                    format!("node `{id}` has an invalid platform or runtime role"),
                ));
            }
        }
        if n.platforms.iter().collect::<BTreeSet<_>>().len() != n.platforms.len() {
            diags.push(d(n.id.span(), format!("node `{id}` repeats a platform")));
        }
        if n.stub && v.meta.workspace.is_none() {
            diags.push(d(
                n.id.span(),
                format!("node `{id}` is a stub, but [meta] has no workspace"),
            ));
        }
        layer_ok(&n.layer, &mut diags);
    }
    let mut keys = BTreeSet::new();
    for e in &v.edges {
        for end in [&e.from, &e.to] {
            if !ids.contains(end.get_ref().as_str()) {
                diags.push(d(
                    end.span(),
                    format!("edge endpoint `{}` is not a node", end.get_ref()),
                ));
            }
        }
        if !keys.insert((e.from.get_ref(), e.kind, e.to.get_ref())) {
            diags.push(d(
                e.from.span(),
                format!(
                    "edge {} -{}-> {} is listed twice",
                    e.from.get_ref(),
                    e.kind,
                    e.to.get_ref()
                ),
            ));
        }
        if e.conf == Conf::Check {
            diags.push(d(
                e.from.span(),
                format!(
                    "edge {} -{}-> {} is still marked conf = \"check\"",
                    e.from.get_ref(),
                    e.kind,
                    e.to.get_ref()
                ),
            ));
        }
        layer_ok(&e.layer, &mut diags);
    }
    diags
}

/// The truth as IR, with every claim marked `curated` by `truth`.
pub fn to_graph(t: &Truth, repo: Option<&str>) -> Graph {
    let prov = || {
        vec![Provenance {
            source: Source::Curated,
            by: Some("truth".into()),
            evidence: vec![],
            confidence: None,
        }]
    };
    let mut g = Graph::default();
    let mut by_slug = BTreeMap::new();
    for n in &t.nodes {
        let Some(id) = n.global_id() else { continue };
        by_slug.insert(n.id.get_ref().clone(), id.clone());
        let mut node = Node::new(id, n.kind, n.id.get_ref().clone());
        node.description = n.note.clone();
        node.path = n.path.clone();
        node.layer = n.layer.as_ref().map(|l| l.get_ref().clone());
        node.members = n.members.clone();
        node.stub = n.stub;
        node.repo = if n.stub {
            None
        } else {
            repo.map(str::to_string)
        };
        node.provenance = prov();
        if let Some(h) = &n.host {
            node.attrs.insert("host".into(), h.clone());
        }
        if !n.platforms.is_empty() {
            node.attrs.insert("platforms".into(), n.platforms.join(","));
        }
        if let Some(role) = &n.runtime_role {
            node.attrs.insert("runtime_role".into(), role.clone());
        }
        g.nodes.push(node);
    }
    for e in &t.edges {
        let (Some(from), Some(to)) = (by_slug.get(e.from.get_ref()), by_slug.get(e.to.get_ref()))
        else {
            continue;
        };
        let mut edge = Edge::new(from.clone(), e.kind, to.clone());
        edge.label = e.note.clone();
        edge.layer = e.layer.as_ref().map(|l| l.get_ref().clone());
        edge.provenance = prov();
        g.edges.push(edge);
    }
    g.canonicalize();
    g
}
