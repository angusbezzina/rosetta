//! Local server for the viewer.
//!
//! Skeleton for E1: the payload the viewer will fetch. The HTTP server
//! arrives with the viewer epics.

use rosetta_ir::Graph;

/// The JSON document served at `/api/graph`.
pub fn graph_payload(graph: &Graph) -> String {
    serde_json::to_string(graph).expect("graph serialises")
}

#[cfg(test)]
mod tests {
    #[test]
    fn payload_round_trips() {
        let g = rosetta_ir::Graph::default();
        let back = rosetta_ir::Graph::from_json(&super::graph_payload(&g)).unwrap();
        assert_eq!(back, g);
    }
}
