//! The viewer's data and, with E8, the local server.
//!
//! [`bundle`] builds the one JSON document the viewer draws: graph, both
//! layouts, domains, reasons, glossary and tours.

pub mod bundle;
pub mod redact;

pub use bundle::{Bundle, Inputs};
