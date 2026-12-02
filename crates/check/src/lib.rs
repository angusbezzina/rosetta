//! Checks and evaluation.
//!
//! - [`truth`]: ground-truth files, their validation and conversion to IR.
//! - [`eval`]: scoring an extracted graph against a ground truth.
//! - [`shape`]: the atlas lock, the committed shape of the map.
//! - [`diff`]: the semantic diff between two atlases.
//! - [`rules`]: `rosetta check`, the gate that fails when the atlas lies.

pub mod diff;
pub mod eval;
pub mod rules;
pub mod shape;
pub mod truth;

/// JSON Schema for `truth.toml`.
pub fn truth_json_schema() -> String {
    serde_json::to_string_pretty(&schemars::schema_for!(truth::Truth)).expect("schema serialises")
        + "\n"
}
