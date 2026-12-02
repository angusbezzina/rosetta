//! Records: facts that are not parts or edges but belong to them.
//!
//! Extractors write them next to the graph; the linker (`rosetta_link`)
//! reads them, after each repo's merge and again after the product merge,
//! so they travel with the graph in `rosetta extract` output.
//!
//! - Entry points (routes, handlers, consumers, crons) are a part's doors.
//! - Modules list a part's packages.
//! - Owners, domains and decisions come from importers (Backstage, ADRs) and
//!   seed the overlay.
//! - Access and build records are what code and build config say about
//!   wiring; the linker turns them into edges and identity joins.
//! - Link and triage records are the linker's output: what it joined, and
//!   what it could not decide.

use crate::graph::{Evidence, Source};
use crate::id::Id;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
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
    /// linker attributes it to the parts that ship the unit.
    Uses,
    /// Code touches a backing service. `name` is the verb (`reads`,
    /// `writes`, `publishes`, `consumes`, `calls`, or `receives` for an
    /// inbound webhook), `detail` the technology (`postgres`, `redis`,
    /// `s3`, `sqs`, `nats`, `supabase-db`, `http`, or a vendor ID) and
    /// `via` the env var or literal name that picks the target.
    Access,
    /// A build turns a directory into an image: `name` is the image (no
    /// registry, no tag), `detail` the build context directory.
    Build,
    /// The linker joined parts: `part` is the kept ID, `targets` the IDs
    /// joined into it, `name` the rule, `detail` the confidence.
    Link,
    /// A question for a person (E3.5): `name` is the question's stable key,
    /// `part` what it is about, `targets` the candidates, `detail` the text.
    Triage,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Record {
    pub kind: RecordKind,
    /// The part the record belongs to, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<Id>,
    /// Short name: `GET /users/:id`, `orders.placed`, `ADR-0007`, `team-payments`.
    pub name: String,
    /// One-line detail: a title, a schedule, a protocol.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Other parts the record concerns (decision targets, domain members).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<Id>,
    /// For access records: the env var or literal that names the target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    pub source: Source,
    pub by: String,
    pub evidence: Evidence,
}
