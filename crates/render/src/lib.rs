//! Renderers: `ATLAS.md`, Mermaid views and static exports.
//!
//! Skeleton for E1: a Mermaid flowchart of the graph, enough to eyeball a
//! fixture. Real renderers arrive with their epics.

use rosetta_ir::Graph;
use std::fmt::Write;

/// Render the graph as a Mermaid `flowchart LR`.
pub fn mermaid(graph: &Graph) -> String {
    let mut out = String::from("flowchart LR\n");
    let key = |id: &rosetta_ir::Id| id.as_str().replace([':', '/', '.', '-'], "_");
    for n in &graph.nodes {
        let _ = writeln!(out, "  {}[\"{}\"]", key(&n.id), n.name.replace('"', "'"));
    }
    for e in &graph.edges {
        let _ = writeln!(out, "  {} -->|{}| {}", key(&e.from), e.kind, key(&e.to));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosetta_ir::{Edge, EdgeKind, Id, Kind, Node};

    #[test]
    fn renders_nodes_and_edges() {
        let a = Id::parse("svc:web").unwrap();
        let b = Id::parse("store:db").unwrap();
        let mut g = Graph::default();
        g.nodes.push(Node::new(a.clone(), Kind::Frontend, "Web"));
        g.nodes.push(Node::new(b.clone(), Kind::Datastore, "DB"));
        g.edges.push(Edge::new(a, EdgeKind::Writes, b));
        let m = mermaid(&g);
        assert!(m.contains("svc_web[\"Web\"]"));
        assert!(m.contains("svc_web -->|writes| store_db"));
    }
}
