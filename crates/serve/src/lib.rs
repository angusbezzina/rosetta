//! The viewer's data and the local server.
//!
//! - [`bundle`]: the one JSON document the viewer draws.
//! - [`assemble`]: building it from a repo (overlay, layout, CODEOWNERS).
//! - [`redact`]: hiding hostnames, accounts and regions for sharing.
//! - [`patch`]: what changed between two bundles (E8.3).
//! - [`edits`]: write-back from the viewer and the review queue (E8.4, E8.5).
//! - [`server`]: `rosetta atlas serve` (E8.1, E8.2).

pub mod assemble;
pub mod bundle;
pub mod edits;
pub mod patch;
pub mod redact;
pub mod server;

pub use bundle::{Bundle, Inputs};
