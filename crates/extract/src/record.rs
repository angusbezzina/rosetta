//! Records: facts that are not parts or edges but belong to them.
//!
//! - Entry points (routes, handlers, consumers, crons) are a part's doors.
//! - Modules list a part's packages.
//! - Owners, domains and decisions come from importers (Backstage, ADRs) and
//!   seed the overlay.

use rosetta_ir::{Evidence, Id, Source};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordKind {
    /// A route, RPC method, handler, consumer or scheduled job.
    EntryPoint,
    /// A package or module inside a part.
    Module,
    /// A team or person that owns a part.
    Owner,
    /// A group of parts (a Backstage system, a namespace).
    Domain,
    /// An architecture decision record.
    Decision,
    /// A config or env var name (never its value) with no owning part.
    Config,
    /// A code unit that is not a part (a library) uses another part, such
    /// as a vendor SDK. `part` is the unit, `targets` what it uses. The
    /// linker (E3.1) attributes it to the parts that ship the unit.
    Uses,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Record {
    pub kind: RecordKind,
    /// The part the record belongs to, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<Id>,
    /// Short name: `GET /users/:id`, `orders.placed`, `ADR-0007`, `team-payments`.
    pub name: String,
    /// One-line detail: a title, a schedule, a protocol.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Other parts the record concerns (decision targets, domain members).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<Id>,
    pub source: Source,
    pub by: String,
    pub evidence: Evidence,
}
