//! Rosetta graph IR v3.
//!
//! The contract every other crate builds on: twelve part [`Kind`]s, typed
//! [`EdgeKind`]s, [`Provenance`] with evidence on every claim, and stable
//! global [`Id`]s. The JSON Schema from [`json_schema`] generates the
//! viewer's TypeScript types.

pub mod diag;
pub mod graph;
pub mod id;
pub mod kind;
pub mod record;
pub mod value;

pub use diag::Diagnostic;
pub use graph::{
    Anchor, Edge, Evidence, Form, Graph, GraphError, Node, Provenance, SCHEMA_VERSION, Shape,
    Source, Variant,
};
pub use id::{Fingerprint, Id, IdError, Rename, RenameReason, mint, reconcile, slugify};
pub use kind::{EdgeKind, Family, Kind};
pub use record::{Record, RecordKind};
pub use value::{Attrs, Dimension, Quantity, Value, ValueType};

/// JSON Schema for [`Graph`], pretty-printed.
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(Graph);
    serde_json::to_string_pretty(&schema).expect("schema serialises") + "\n"
}
