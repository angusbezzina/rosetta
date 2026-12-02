//! Part kinds, edge kinds and ID families.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt;

/// What a part is. Twelve kinds; the kind decides the part's ID family.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A person or system outside the product that starts interactions.
    Actor,
    /// A way in that is not a UI: a CLI, an MCP server, a public API gateway.
    Entry,
    /// A user interface: web app, desktop app, mobile app, browser extension.
    Frontend,
    /// A long-running process that answers requests.
    Service,
    /// A long-running process that does background work.
    Worker,
    /// A serverless or scheduled function, or a one-off job.
    Function,
    /// A database.
    Datastore,
    /// A cache.
    Cache,
    /// A queue, topic or stream.
    Queue,
    /// Object or blob storage.
    #[serde(alias = "object-storage")]
    ObjectStorage,
    /// A third-party service the product depends on.
    External,
    /// A published package or module other parts consume.
    #[serde(alias = "module")]
    Package,
}

impl Kind {
    pub const ALL: [Kind; 12] = [
        Kind::Actor,
        Kind::Entry,
        Kind::Frontend,
        Kind::Service,
        Kind::Worker,
        Kind::Function,
        Kind::Datastore,
        Kind::Cache,
        Kind::Queue,
        Kind::ObjectStorage,
        Kind::External,
        Kind::Package,
    ];

    /// The ID family a part of this kind belongs to. Kinds within one family
    /// can change (a service becomes a worker) without changing the ID.
    pub fn family(self) -> Family {
        match self {
            Kind::Actor => Family::Actor,
            Kind::Entry | Kind::Frontend | Kind::Service | Kind::Worker | Kind::Function => {
                Family::Svc
            }
            Kind::Datastore | Kind::Cache | Kind::Queue | Kind::ObjectStorage => Family::Store,
            Kind::External => Family::Ext,
            Kind::Package => Family::Pkg,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Actor => "actor",
            Kind::Entry => "entry",
            Kind::Frontend => "frontend",
            Kind::Service => "service",
            Kind::Worker => "worker",
            Kind::Function => "function",
            Kind::Datastore => "datastore",
            Kind::Cache => "cache",
            Kind::Queue => "queue",
            Kind::ObjectStorage => "object_storage",
            Kind::External => "external",
            Kind::Package => "package",
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How two parts relate. Edges point in the direction of the action.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    /// Synchronous request: HTTP, gRPC, SDK call, webhook delivery.
    Calls,
    /// Puts messages on a queue or topic.
    Publishes,
    /// Takes messages from a queue or topic.
    Consumes,
    /// Reads from a store.
    Reads,
    /// Writes to a store.
    Writes,
    /// Runs on an environment (target is an `env:` ID).
    RunsOn,
    /// Delivery tooling ships the target.
    DeploysTo,
    /// Owned by a team or actor.
    OwnedBy,
}

impl EdgeKind {
    pub const ALL: [EdgeKind; 8] = [
        EdgeKind::Calls,
        EdgeKind::Publishes,
        EdgeKind::Consumes,
        EdgeKind::Reads,
        EdgeKind::Writes,
        EdgeKind::RunsOn,
        EdgeKind::DeploysTo,
        EdgeKind::OwnedBy,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            EdgeKind::Calls => "calls",
            EdgeKind::Publishes => "publishes",
            EdgeKind::Consumes => "consumes",
            EdgeKind::Reads => "reads",
            EdgeKind::Writes => "writes",
            EdgeKind::RunsOn => "runs_on",
            EdgeKind::DeploysTo => "deploys_to",
            EdgeKind::OwnedBy => "owned_by",
        }
    }
}

impl fmt::Display for EdgeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The prefix of a global ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Family {
    Actor,
    Svc,
    Store,
    Ext,
    Env,
    Pkg,
    Mod,
}

impl Family {
    pub const ALL: [Family; 7] = [
        Family::Actor,
        Family::Svc,
        Family::Store,
        Family::Ext,
        Family::Env,
        Family::Pkg,
        Family::Mod,
    ];

    pub fn prefix(self) -> &'static str {
        match self {
            Family::Actor => "actor",
            Family::Svc => "svc",
            Family::Store => "store",
            Family::Ext => "ext",
            Family::Env => "env",
            Family::Pkg => "pkg",
            Family::Mod => "mod",
        }
    }

    pub fn from_prefix(s: &str) -> Option<Family> {
        Family::ALL.into_iter().find(|f| f.prefix() == s)
    }

    /// Whether the slug may contain `/`-separated segments (package paths).
    pub fn allows_segments(self) -> bool {
        matches!(self, Family::Pkg | Family::Mod)
    }
}

impl fmt::Display for Family {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.prefix())
    }
}
