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
use rosetta_ir::{EdgeKind, Graph, Id, Kind};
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
        Kind::Actor | Kind::Package => Group::Other,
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
    /// Graph edges between matched parts that the truth does not have.
    pub extra_edges: Vec<String>,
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

    // Graph ID -> truth id.
    let mut matched: BTreeMap<&Id, &str> = BTreeMap::new();
    for g in &graph.nodes {
        for t in &nodes {
            let fam = t.kind.family();
            let same_path = t.path.is_some() && g.path.is_some() && t.path == g.path;
            let slug_hit = g.id.family() == fam
                && (g.id.slug() == t.id.get_ref()
                    || t.aliases.iter().any(|a| a == g.id.slug())
                    || same_path);
            if slug_hit {
                matched.insert(&g.id, t.id.get_ref());
                break;
            }
        }
    }
    let found: BTreeSet<&str> = matched.values().copied().collect();

    let mut s = Score::default();
    for t in &nodes {
        let r = s.node_recall.entry(group(t.kind)).or_default();
        r.total += 1;
        if found.contains(t.id.get_ref().as_str()) {
            r.hit += 1;
        } else {
            s.missing_nodes.push(t.id.get_ref().clone());
        }
    }

    let scored = |k: EdgeKind| !matches!(k, EdgeKind::RunsOn | EdgeKind::OwnedBy);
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
    let graph_in_scope = |l: &Option<String>| match (layers, l) {
        (None, _) | (Some(_), None) => true,
        (Some(set), Some(l)) => set.contains(l),
    };
    for e in graph
        .edges
        .iter()
        .filter(|e| scored(e.kind) && graph_in_scope(&e.layer))
    {
        let mapped = matched.get(&e.from).zip(matched.get(&e.to));
        s.edge_precision.total += 1;
        match mapped {
            Some((f, t)) if truth_edges.contains(&(*f, e.kind, *t)) => {
                s.edge_precision.hit += 1;
                hits.insert((*f, e.kind, *t));
            }
            Some((f, t)) => s.extra_edges.push(format!("{f} -{}-> {t}", e.kind)),
            None => s
                .extra_edges
                .push(format!("{} -{}-> {}", e.from, e.kind, e.to)),
        }
    }
    s.edge_recall = Ratio {
        hit: hits.len(),
        total: truth_edges.len(),
    };
    s.missing_edges = truth_edges
        .difference(&hits)
        .map(|(f, k, t)| format!("{f} -{k}-> {t}"))
        .collect();
    s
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
        if !self.missing_nodes.is_empty() {
            writeln!(f, "missing nodes: {}", self.missing_nodes.join(", "))?;
        }
        Ok(())
    }
}
