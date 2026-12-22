//! Linking: joining per-repo graphs into one product graph.
//!
//! - [`workspace`] reads `rosetta.workspace.toml`, which lists the repos of a
//!   multi-repo product.
//! - [`merge`] joins graphs by global ID. A part defined in one repo and
//!   referenced from another (a stub) becomes one part; edges are unioned by
//!   `(from, kind, to)`; provenance accumulates.
//! - [`link`] then joins parts that different sources name differently and
//!   infers the edges code implies (see [`linker`]).

pub mod domains;
pub mod glossary;
pub mod linker;
pub mod nesting;
pub mod triage;
pub mod workspace;

pub use domains::assign_domains;
pub use linker::{LinkReport, image_name, link, link_key, link_with};
pub use nesting::{inherit_domains, nest_modules};

use rosetta_ir::{Edge, Graph, Id, Node, Variant};
use std::collections::BTreeMap;

/// Two repos disagree about a part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub id: Id,
    pub field: &'static str,
    /// `(repo, value)` for the definition that won and the one that lost.
    pub kept: (String, String),
    pub dropped: (String, String),
}

impl std::fmt::Display for Conflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}: {} is `{}` in {} but `{}` in {}; kept {}",
            self.id,
            self.field,
            self.kept.1,
            self.kept.0,
            self.dropped.1,
            self.dropped.0,
            self.kept.0
        )
    }
}

#[derive(Debug, Clone, Default)]
pub struct Merged {
    pub graph: Graph,
    pub conflicts: Vec<Conflict>,
    /// Stubs no repo defines: referenced parts whose home repo is not in the workspace.
    pub unresolved_stubs: Vec<Id>,
}

/// Merge graphs, given as `(repo name, graph)` in workspace order.
///
/// For each ID, the first non-stub definition wins; later non-stub
/// definitions that disagree on kind are reported as conflicts. Stubs fill
/// missing facts. Edges with the same `(from, kind, to)` merge.
pub fn merge(graphs: &[(String, Graph)]) -> Merged {
    merge_inner(graphs, true)
}

/// Merge fragments from several extractors over one repo, given as
/// `(extractor name, fragment)`. Same rules as [`merge`], except that the
/// name is not recorded as the parts' repo.
pub fn merge_fragments(fragments: &[(String, Graph)]) -> Merged {
    merge_inner(fragments, false)
}

fn merge_inner(graphs: &[(String, Graph)], set_repo: bool) -> Merged {
    let mut nodes: BTreeMap<Id, (String, Node)> = BTreeMap::new();
    let mut conflicts = Vec::new();
    for (repo, g) in graphs {
        for n in &g.nodes {
            let mut n = n.clone();
            if set_repo && !n.stub && n.repo.is_none() {
                n.repo = Some(repo.clone());
            }
            match nodes.get_mut(&n.id) {
                None => {
                    nodes.insert(n.id.clone(), (repo.clone(), n));
                }
                Some((have_repo, have)) => {
                    // Give the definition priority, then use the same gap-filling
                    // rule in both orders, including when both are provisional.
                    if have.stub && !n.stub {
                        std::mem::swap(have, &mut n);
                        *have_repo = repo.clone();
                    } else if !have.stub && !n.stub && have.kind != n.kind {
                        conflicts.push(Conflict {
                            id: n.id.clone(),
                            field: "kind",
                            kept: (have_repo.clone(), have.kind.to_string()),
                            dropped: (repo.clone(), n.kind.to_string()),
                        });
                    }
                    // Never transplant a path from a reference in another repo.
                    if !n.stub || !set_repo || have.repo == n.repo {
                        if have.path.is_none() {
                            have.path = n.path.clone();
                        }
                        if have.path == n.path && have.fingerprint.is_none() {
                            have.fingerprint = n.fingerprint;
                        }
                    }
                    if !n.stub {
                        have.description = have.description.take().or(n.description);
                        have.layer = have.layer.take().or(n.layer);
                        have.domain = have.domain.take().or(n.domain);
                    }
                    for (k, v) in n.attrs {
                        have.attrs.entry(k).or_insert(v);
                    }
                    have.provenance.extend(n.provenance);
                    for m in n.members {
                        if !have.members.contains(&m) {
                            have.members.push(m);
                        }
                    }
                }
            }
        }
    }

    let mut edges: BTreeMap<(Id, rosetta_ir::EdgeKind, Id), Edge> = BTreeMap::new();
    for (_, g) in graphs {
        for e in &g.edges {
            let key = (e.from.clone(), e.kind, e.to.clone());
            match edges.get_mut(&key) {
                Some(have) => {
                    have.provenance.extend(e.provenance.iter().cloned());
                    if have.label.is_none() {
                        have.label = e.label.clone();
                    }
                    for (k, v) in &e.attrs {
                        have.attrs.entry(k.clone()).or_insert_with(|| v.clone());
                    }
                }
                None => {
                    edges.insert(key, e.clone());
                }
            }
        }
    }

    let mut envs: BTreeMap<Id, Variant> = BTreeMap::new();
    for (_, g) in graphs {
        for e in &g.variants {
            envs.entry(e.id.clone())
                .and_modify(|have| have.provenance.extend(e.provenance.iter().cloned()))
                .or_insert_with(|| e.clone());
        }
    }

    let unresolved_stubs = nodes
        .values()
        .filter(|(_, n)| n.stub)
        .map(|(_, n)| n.id.clone())
        .collect();
    let mut graph = Graph {
        nodes: nodes.into_values().map(|(_, n)| n).collect(),
        edges: edges.into_values().collect(),
        variants: envs.into_values().collect(),
        ..Graph::default()
    };
    graph.canonicalize();
    Merged {
        graph,
        conflicts,
        unresolved_stubs,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn stub_attrs_fill_the_definitions_gaps() {
        use rosetta_ir::{Id, Kind, Node};
        let id = Id::parse("svc:api").unwrap();
        let mut stub = Node::new(id.clone(), Kind::Service, "api");
        stub.stub = true;
        stub.attrs.insert("technologies".into(), "express, pg");
        stub.attrs.insert("runtime".into(), "node18");
        let mut def = Node::new(id.clone(), Kind::Service, "api");
        def.attrs.insert("runtime".into(), "node22");
        let g = |n: Node| {
            let mut g = Graph::default();
            g.nodes.push(n);
            g
        };
        for order in [
            vec![
                ("code".to_string(), g(stub.clone())),
                ("compose".to_string(), g(def.clone())),
            ],
            vec![
                ("compose".to_string(), g(def.clone())),
                ("code".to_string(), g(stub.clone())),
            ],
        ] {
            let m = merge_fragments(&order);
            let n = &m.graph.nodes[0];
            assert!(!n.stub);
            assert_eq!(
                n.attrs["technologies"], "express, pg",
                "the stub's fact is kept"
            );
            assert_eq!(
                n.attrs["runtime"], "node22",
                "the definition wins where it speaks"
            );
        }
    }

    use super::*;
    use rosetta_ir::{EdgeKind, Kind};

    fn id(s: &str) -> Id {
        Id::parse(s).unwrap()
    }

    #[test]
    fn provisional_facts_fill_gaps_in_either_order() {
        let mut tech = Node::new(id("svc:tool"), Kind::Service, "tool");
        tech.stub = true;
        tech.attrs.insert("technologies".into(), "gRPC");
        tech.attrs.insert("runtime".into(), "first");
        let mut entry = Node::new(id("svc:tool"), Kind::Entry, "tool");
        entry.stub = true;
        entry.path = Some("tools".into());
        entry.attrs.insert("ships_as".into(), "cli");
        entry.attrs.insert("runtime".into(), "second");
        for (a, b) in [(&tech, &entry), (&entry, &tech)] {
            let g = |n: &Node| Graph {
                nodes: vec![n.clone()],
                ..Graph::default()
            };
            let merged = merge_fragments(&[("a".into(), g(a)), ("b".into(), g(b))]);
            let n = &merged.graph.nodes[0];
            assert!(n.stub);
            assert_eq!(n.path.as_deref(), Some("tools"));
            assert_eq!(n.attrs["runtime"], a.attrs["runtime"]);
            assert_eq!(n.attrs["technologies"], "gRPC");
            assert_eq!(n.attrs["ships_as"], "cli");
        }
    }

    #[test]
    fn stubs_resolve_and_kind_conflicts_are_reported() {
        let mut web = Graph::default();
        web.nodes
            .push(Node::new(id("svc:web"), Kind::Frontend, "web"));
        let mut api_stub = Node::new(id("svc:api"), Kind::Service, "api");
        api_stub.stub = true;
        web.nodes.push(api_stub);
        web.edges
            .push(Edge::new(id("svc:web"), EdgeKind::Calls, id("svc:api")));

        let mut api = Graph::default();
        let mut api_node = Node::new(id("svc:api"), Kind::Service, "API");
        api_node.path = Some("app".into());
        api.nodes.push(api_node);
        api.nodes
            .push(Node::new(id("svc:web"), Kind::Worker, "web?"));

        let m = merge(&[("web".into(), web), ("api".into(), api)]);
        let api = m.graph.node(&id("svc:api")).unwrap();
        assert!(!api.stub);
        assert_eq!(api.name, "API");
        assert_eq!(api.repo.as_deref(), Some("api"));
        assert!(m.unresolved_stubs.is_empty());
        assert_eq!(m.conflicts.len(), 1);
        assert_eq!(
            m.conflicts[0].to_string(),
            "svc:web: kind is `frontend` in web but `worker` in api; kept web"
        );
        m.graph.validate().unwrap();
    }
}
