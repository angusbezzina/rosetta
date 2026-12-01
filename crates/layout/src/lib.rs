//! Stable layout shared by the 2D Map and the 3D City (D4): both views draw
//! the same coordinates, so switching views never loses your place.
//!
//! Skeleton for E1. The layout engine arrives with E5.

use rosetta_ir::{Graph, Id};

/// A part's position on the shared plane, in layout units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// Where each part sits.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    pub positions: Vec<(Id, Point)>,
}

/// Place parts on a grid in ID order. A deterministic placeholder until the
/// real engine lands; it already has the property that matters: the same
/// graph always gives the same layout.
pub fn grid(graph: &Graph) -> Layout {
    let mut ids: Vec<&Id> = graph.nodes.iter().map(|n| &n.id).collect();
    ids.sort();
    let cols = (ids.len() as f64).sqrt().ceil().max(1.0) as usize;
    Layout {
        positions: ids
            .into_iter()
            .enumerate()
            .map(|(i, id)| {
                let p = Point {
                    x: (i % cols) as f64,
                    y: (i / cols) as f64,
                };
                (id.clone(), p)
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosetta_ir::{Kind, Node};

    #[test]
    fn grid_is_deterministic() {
        let mut g = Graph::default();
        for name in ["b", "a", "c"] {
            g.nodes.push(Node::new(
                Id::parse(&format!("svc:{name}")).unwrap(),
                Kind::Service,
                name,
            ));
        }
        let l = grid(&g);
        assert_eq!(l, grid(&g));
        assert_eq!(l.positions[0].0.as_str(), "svc:a");
    }
}
