//! Score an extracted graph against a ground truth (the G2 metrics).
//!
//! - **Node recall** per group: containers (entry, frontend, service, worker,
//!   function), stores (datastore, cache, queue, object storage) and externals.
//! - **Edge precision and recall** over the edge kinds a truth records
//!   (`runs_on` and `owned_by` are excluded: truths record hosting as text).
//!
//! A graph node matches a truth node when its ID equals the truth node's
//! global ID, or its slug equals the truth `id` or one of its `aliases`, or
//! its `path` equals the truth node's `path` (all within the same family).

use crate::truth::Truth;
use rosetta_ir::{EdgeKind, Graph, Id, Kind, Node};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Containers,
    Stores,
    Externals,
    Other,
}

pub fn group(kind: Kind) -> Group {
    match kind {
        Kind::Entry | Kind::Frontend | Kind::Service | Kind::Worker | Kind::Function => {
            Group::Containers
        }
        Kind::Datastore | Kind::Cache | Kind::Queue | Kind::ObjectStorage => Group::Stores,
        Kind::External => Group::Externals,
        _ => Group::Other,
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Ratio {
    pub hit: usize,
    pub total: usize,
}

impl Ratio {
    /// The ratio, or 1.0 when there is nothing to find.
    pub fn value(&self) -> f64 {
        if self.total == 0 {
            1.0
        } else {
            self.hit as f64 / self.total as f64
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Score {
    pub node_recall: BTreeMap<Group, Ratio>,
    pub edge_precision: Ratio,
    pub edge_recall: Ratio,
    /// Truth nodes no graph node matched, by truth id.
    pub missing_nodes: Vec<String>,
    /// Truth edges not found, as `from -kind-> to`.
    pub missing_edges: Vec<String>,
    /// How each extracted identity was matched, or why it was left out.
    pub identities: BTreeMap<String, String>,
    pub platform_recall: BTreeMap<String, Ratio>,
    pub role_recall: BTreeMap<String, Ratio>,
    /// Missing, conflicting or unsupported targets and ambiguous identities.
    pub disputes: BTreeSet<String>,
    pub reversed_edges: BTreeSet<String>,
    /// Missing edges for which one or both endpoints are missing.
    pub missing_endpoints: BTreeSet<String>,
    /// All unexpected graph edges, including those with unknown endpoints.
    pub extra_edges: Vec<String>,
}

impl Score {
    /// A fixed-vocabulary report for private fixtures. Never serialize
    /// dynamically named roles, aliases, platform labels or raw diagnostics.
    pub fn aggregate(&self) -> serde_json::Value {
        fn total(scores: &BTreeMap<String, Ratio>) -> Ratio {
            Ratio {
                hit: scores.values().map(|r| r.hit).sum(),
                total: scores.values().map(|r| r.total).sum(),
            }
        }
        serde_json::json!({
            "node_recall": self.node_recall,
            "edge_precision": self.edge_precision,
            "edge_recall": self.edge_recall,
            "platform_recall": total(&self.platform_recall),
            "role_recall": total(&self.role_recall),
            "unmatched": self.identities.values().filter(|how| *how == "unmatched").count(),
            "disputes": self.disputes.len(),
            "reversed_edges": self.reversed_edges.len(),
            "missing_endpoints": self.missing_endpoints.len(),
            "extra_edges": self.extra_edges.len(),
        })
    }
}

/// Which layers to score. `None` scores every layer.
pub fn score(graph: &Graph, truth: &Truth, layers: Option<&BTreeSet<String>>) -> Score {
    let in_scope = |l: &Option<serde_spanned::Spanned<String>>| match (layers, l) {
        (None, _) | (Some(_), None) => true,
        (Some(set), Some(l)) => set.contains(l.get_ref()),
    };
    let nodes: Vec<_> = truth
        .nodes
        .iter()
        .filter(|n| !n.stub && in_scope(&n.layer))
        .collect();

    // A shared source directory cannot pick a role by truth-file order.
    // Keep historical family matching, preferring exact ID over alias over
    // path. Only an explicit role may break a tie on a shared path.
    let mut s = Score::default();
    let mut matched: BTreeMap<&Id, &str> = BTreeMap::new();
    let mut by_truth: BTreeMap<&str, Vec<&Node>> = BTreeMap::new();
    for g in &graph.nodes {
        if !in_graph_scope(&g.layer, layers) {
            continue;
        }
        let mut best = 0;
        let mut candidates = Vec::new();
        for &t in &nodes {
            if g.id.family() != t.kind.family() {
                continue;
            }
            let rank = if g.id.slug() == t.id.get_ref() {
                3
            } else if t.aliases.iter().any(|a| a == g.id.slug()) {
                2
            } else if t.path.is_some() && t.path == g.path {
                1
            } else {
                continue;
            };
            if rank > best {
                best = rank;
                candidates.clear();
            }
            if rank == best {
                candidates.push(t);
            }
        }
        if candidates.len() > 1 && best == 1 {
            let roles: Vec<_> = candidates
                .iter()
                .copied()
                .filter(|t| {
                    t.runtime_role
                        .as_deref()
                        .is_some_and(|r| has_attr(g, "runtime_role", r))
                })
                .collect();
            if roles.len() == 1 {
                candidates = roles;
            }
        }
        let explanation = match candidates.as_slice() {
            [t] => {
                let id = t.id.get_ref().as_str();
                matched.insert(&g.id, id);
                by_truth.entry(id).or_default().push(g);
                let how = match best {
                    3 => "id",
                    2 => "alias",
                    _ => "path",
                };
                format!("{id} by {how}")
            }
            [] => "unmatched".to_string(),
            _ => {
                s.disputes
                    .insert(format!("{} has ambiguous identity", g.id));
                "ambiguous".to_string()
            }
        };
        s.identities.insert(g.id.to_string(), explanation);
    }
    let found: BTreeSet<&str> = matched.values().copied().collect();

    for t in &nodes {
        let id = t.id.get_ref();
        let parts = by_truth.get(id.as_str()).map_or(&[][..], Vec::as_slice);
        if parts.len() > 1 {
            s.disputes
                .insert(format!("{id} matched {} parts", parts.len()));
        }
        for (key, expected, scores) in [
            ("platforms", &t.platforms[..], &mut s.platform_recall),
            (
                "runtime_role",
                t.runtime_role.as_slice(),
                &mut s.role_recall,
            ),
        ] {
            if expected.is_empty() {
                continue;
            }
            for value in expected {
                let score = scores.entry(value.clone()).or_default();
                score.total += 1;
                if parts.len() == 1 && has_attr(parts[0], key, value) {
                    score.hit += 1;
                } else {
                    s.disputes
                        .insert(format!("{id} missing unambiguous {key}={value}"));
                }
            }
            for part in parts {
                for actual in values(part, key) {
                    if !expected.iter().any(|v| v == actual) {
                        s.disputes.insert(format!("{id} unexpected {key}={actual}"));
                    }
                }
            }
        }
        let r = s.node_recall.entry(group(t.kind)).or_default();
        r.total += 1;
        if found.contains(t.id.get_ref().as_str()) {
            r.hit += 1;
        } else {
            s.missing_nodes.push(t.id.get_ref().clone());
        }
    }

    let scored = |k: EdgeKind| k.to_axis().is_none() && k != EdgeKind::OwnedBy;
    let truth_edges: BTreeSet<(&str, EdgeKind, &str)> = truth
        .edges
        .iter()
        .filter(|e| in_scope(&e.layer) && scored(e.kind))
        .filter(|e| {
            nodes.iter().any(|n| n.id.get_ref() == e.from.get_ref())
                && nodes.iter().any(|n| n.id.get_ref() == e.to.get_ref())
        })
        .map(|e| (e.from.get_ref().as_str(), e.kind, e.to.get_ref().as_str()))
        .collect();
    let mut hits = BTreeSet::new();
    for e in graph
        .edges
        .iter()
        .filter(|e| scored(e.kind) && in_graph_scope(&e.layer, layers))
    {
        let mapped = matched.get(&e.from).zip(matched.get(&e.to));
        s.edge_precision.total += 1;
        match mapped {
            Some((f, t)) if truth_edges.contains(&(*f, e.kind, *t)) => {
                s.edge_precision.hit += 1;
                hits.insert((*f, e.kind, *t));
            }
            Some((f, t)) => {
                let edge = format!("{f} -{}-> {t}", e.kind);
                if truth_edges.contains(&(*t, e.kind, *f)) {
                    s.reversed_edges.insert(edge.clone());
                }
                s.extra_edges.push(edge);
            }
            None => s
                .extra_edges
                .push(format!("{} -{}-> {}", e.from, e.kind, e.to)),
        }
    }
    s.edge_recall = Ratio {
        hit: hits.len(),
        total: truth_edges.len(),
    };
    s.missing_endpoints = truth_edges
        .iter()
        .filter(|(f, _, t)| !found.contains(f) || !found.contains(t))
        .map(|(f, k, t)| format!("{f} -{k}-> {t}"))
        .collect();
    s.extra_edges.sort();
    s.missing_nodes.sort();
    s.missing_edges = truth_edges
        .difference(&hits)
        .map(|(f, k, t)| format!("{f} -{k}-> {t}"))
        .collect();
    s
}

fn in_graph_scope(layer: &Option<String>, layers: Option<&BTreeSet<String>>) -> bool {
    layers.is_none_or(|set| layer.as_ref().is_none_or(|l| set.contains(l)))
}

fn values<'a>(node: &'a Node, key: &str) -> impl Iterator<Item = &'a str> {
    node.attrs
        .get(key)
        .into_iter()
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn has_attr(node: &Node, key: &str, expected: &str) -> bool {
    values(node, key).any(|v| v == expected)
}

impl std::fmt::Display for Score {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let pct = |r: &Ratio| format!("{:5.1}% ({}/{})", r.value() * 100.0, r.hit, r.total);
        for (g, r) in &self.node_recall {
            writeln!(
                f,
                "node recall   {:<11} {}",
                format!("{g:?}").to_lowercase(),
                pct(r)
            )?;
        }
        writeln!(f, "edge precision            {}", pct(&self.edge_precision))?;
        writeln!(f, "edge recall               {}", pct(&self.edge_recall))?;
        for (label, scores) in [
            ("platform", &self.platform_recall),
            ("role", &self.role_recall),
        ] {
            for (name, ratio) in scores {
                writeln!(f, "{label} {name} {}", pct(ratio))?;
            }
        }
        for dispute in &self.disputes {
            writeln!(f, "review {dispute}")?;
        }
        if !self.missing_nodes.is_empty() {
            writeln!(f, "missing nodes: {}", self.missing_nodes.join(", "))?;
        }
        Ok(())
    }
}
