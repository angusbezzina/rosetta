//! Checks and evaluation.
//!
//! - [`truth`]: ground-truth files, their validation and conversion to IR.
//! - [`eval`]: scoring an extracted graph against a ground truth.
//!
//! `rosetta check` (the CI gate that fails when the atlas lies) arrives with E4.

pub mod eval;
pub mod truth;

/// JSON Schema for `truth.toml`.
pub fn truth_json_schema() -> String {
    serde_json::to_string_pretty(&schemars::schema_for!(truth::Truth)).expect("schema serialises")
        + "\n"
}
