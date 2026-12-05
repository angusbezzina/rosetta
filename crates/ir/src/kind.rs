//! Part kinds, connection kinds and ID families.
//!
//! None of the three is fixed here: each is a name a profile declares
//! (`rosetta_profile`). A value is the declared name, so two values are
//! equal when they name the same thing, and reading an undeclared name is
//! an error. They sort in the order their profile declares them.
//!
//! The software profile's names are also constants (`Kind::Service`,
//! `EdgeKind::Calls`, `Family::Svc`), so software code can match on them.

#![allow(non_upper_case_globals)]

use rosetta_profile::Archetype;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::fmt;

macro_rules! name_type {
    ($(#[$doc:meta])* $ty:ident, $lookup:path, $what:literal, $schema:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub struct $ty(&'static str);

        impl $ty {
            /// The declared name, or `None` when no profile declares it.
            /// Aliases resolve to the name they stand for.
            pub fn parse(s: &str) -> Option<$ty> {
                $lookup(s).map(|(_, d)| $ty(d.id.as_str()))
            }

            pub fn as_str(self) -> &'static str {
                self.0
            }

            fn rank(self) -> usize {
                $lookup(self.0).map_or(usize::MAX, |(i, _)| i)
            }
        }

        impl PartialOrd for $ty {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }

        impl Ord for $ty {
            fn cmp(&self, other: &Self) -> Ordering {
                self.rank()
                    .cmp(&other.rank())
                    .then_with(|| self.0.cmp(other.0))
            }
        }

        impl fmt::Display for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.0)
            }
        }

        impl Serialize for $ty {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(self.0)
            }
        }

        impl<'de> Deserialize<'de> for $ty {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let s = Cow::<str>::deserialize(d)?;
                $ty::parse(&s).ok_or_else(|| {
                    serde::de::Error::custom(format!(
                        "unknown {} `{s}`: no profile declares it",
                        $what
                    ))
                })
            }
        }

        impl JsonSchema for $ty {
            fn schema_name() -> Cow<'static, str> {
                stringify!($ty).into()
            }

            /// The names every built-in profile declares.
            fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
                let names: Vec<&'static str> = $ty::all().map(|x| x.as_str()).collect();
                schemars::json_schema!({
                    "type": "string",
                    "description": $schema,
                    "enum": names,
                })
            }
        }
    };
}

name_type!(
    /// What a part is: a name a profile declares. The kind decides the
    /// part's ID family and how it is drawn.
    Kind,
    rosetta_profile::kind,
    "part kind",
    "What a part is: a kind one of the product's profiles declares, such as `service` or `datastore` in the software profile."
);

name_type!(
    /// How two parts relate: a name a profile declares. Connections point
    /// in the direction of the action.
    EdgeKind,
    rosetta_profile::connection,
    "connection kind",
    "How two parts relate: a connection kind one of the product's profiles declares, such as `calls` or `reads` in the software profile."
);

name_type!(
    /// The prefix of a global ID: a name a profile declares.
    Family,
    rosetta_profile::family,
    "ID family",
    "The prefix of a global ID."
);

/// The software profile's kinds.
impl Kind {
    /// A person or system outside the product that starts interactions.
    pub const Actor: Kind = Kind("actor");
    /// A way in that is not a UI: a CLI, an MCP server, a public API gateway.
    pub const Entry: Kind = Kind("entry");
    /// A user interface: web app, desktop app, mobile app, browser extension.
    pub const Frontend: Kind = Kind("frontend");
    /// A long-running process that answers requests.
    pub const Service: Kind = Kind("service");
    /// A long-running process that does background work.
    pub const Worker: Kind = Kind("worker");
    /// A serverless or scheduled function, or a one-off job.
    pub const Function: Kind = Kind("function");
    /// A database.
    pub const Datastore: Kind = Kind("datastore");
    /// A cache.
    pub const Cache: Kind = Kind("cache");
    /// A queue, topic or stream.
    pub const Queue: Kind = Kind("queue");
    /// Object or blob storage.
    pub const ObjectStorage: Kind = Kind("object_storage");
    /// A third-party service the product depends on.
    pub const External: Kind = Kind("external");
    /// A published package or module other parts consume.
    pub const Package: Kind = Kind("package");
}

impl Kind {
    /// Every kind every built-in profile declares, in declared order.
    pub fn all() -> impl Iterator<Item = Kind> {
        rosetta_profile::all()
            .iter()
            .flat_map(|p| &p.kinds)
            .map(|k| Kind(k.id.as_str()))
    }

    fn def(self) -> &'static rosetta_profile::KindDef {
        rosetta_profile::kind(self.0)
            .expect("a Kind names a declared kind")
            .1
    }

    /// The ID family a part of this kind belongs to. Kinds within one family
    /// can change (a service becomes a worker) without changing the ID.
    pub fn family(self) -> Family {
        Family::parse(&self.def().family).expect("a kind's family is declared")
    }

    /// The shape the viewer draws this kind as.
    pub fn archetype(self) -> Archetype {
        self.def().archetype
    }

    /// What a reader calls this kind.
    pub fn label(self) -> &'static str {
        &self.def().label
    }

    /// The profile that declares this kind.
    pub fn profile(self) -> &'static str {
        rosetta_profile::profile_of_kind(self.0).map_or("", |p| p.id.as_str())
    }
}

/// The software profile's connection kinds.
impl EdgeKind {
    /// Synchronous request: HTTP, gRPC, SDK call, webhook delivery.
    pub const Calls: EdgeKind = EdgeKind("calls");
    /// Puts messages on a queue or topic.
    pub const Publishes: EdgeKind = EdgeKind("publishes");
    /// Takes messages from a queue or topic.
    pub const Consumes: EdgeKind = EdgeKind("consumes");
    /// Reads from a store.
    pub const Reads: EdgeKind = EdgeKind("reads");
    /// Writes to a store.
    pub const Writes: EdgeKind = EdgeKind("writes");
    /// Runs on an environment (target is an `env:` ID).
    pub const RunsOn: EdgeKind = EdgeKind("runs_on");
    /// Is released on a channel (target is a `channel:` ID).
    pub const ShipsTo: EdgeKind = EdgeKind("ships_to");
    /// Delivery tooling ships the target.
    pub const DeploysTo: EdgeKind = EdgeKind("deploys_to");
    /// Owned by a team or actor.
    pub const OwnedBy: EdgeKind = EdgeKind("owned_by");
}

impl EdgeKind {
    /// Every connection kind every built-in profile declares.
    pub fn all() -> impl Iterator<Item = EdgeKind> {
        rosetta_profile::all()
            .iter()
            .flat_map(|p| &p.connections)
            .map(|c| EdgeKind(c.id.as_str()))
    }

    fn def(self) -> &'static rosetta_profile::ConnectionDef {
        rosetta_profile::connection(self.0)
            .expect("an EdgeKind names a declared connection kind")
            .1
    }

    /// Carries requests or data.
    pub fn is_flow(self) -> bool {
        self.def().flow
    }

    /// The axis whose variants this kind points at, if it points at
    /// variants; only such a kind may.
    pub fn to_axis(self) -> Option<&'static str> {
        self.def().to_axis.as_deref()
    }
}

/// The software profile's families.
impl Family {
    pub const Actor: Family = Family("actor");
    pub const Svc: Family = Family("svc");
    pub const Store: Family = Family("store");
    pub const Ext: Family = Family("ext");
    pub const Env: Family = Family("env");
    pub const Channel: Family = Family("channel");
    pub const Pkg: Family = Family("pkg");
    pub const Mod: Family = Family("mod");
}

impl Family {
    /// Every family every built-in profile declares.
    pub fn all() -> impl Iterator<Item = Family> {
        rosetta_profile::all()
            .iter()
            .flat_map(|p| &p.families)
            .map(|f| Family(f.id.as_str()))
    }

    pub fn prefix(self) -> &'static str {
        self.0
    }

    pub fn from_prefix(s: &str) -> Option<Family> {
        Family::parse(s)
    }

    fn def(self) -> &'static rosetta_profile::FamilyDef {
        rosetta_profile::family(self.0)
            .expect("a Family names a declared family")
            .1
    }

    /// Whether the slug may contain `/`-separated segments (package paths).
    pub fn allows_segments(self) -> bool {
        self.def().segments
    }

    /// The axis whose variants use this family; `None` for a family of
    /// parts.
    pub fn axis(self) -> Option<&'static str> {
        rosetta_profile::axis_of_family(self.0).map(|a| a.id.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_name_declared_software_vocabulary() {
        for k in [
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
        ] {
            assert_eq!(Kind::parse(k.as_str()), Some(k));
            assert_eq!(k.profile(), "software");
        }
        for e in [
            EdgeKind::Calls,
            EdgeKind::Publishes,
            EdgeKind::Consumes,
            EdgeKind::Reads,
            EdgeKind::Writes,
            EdgeKind::RunsOn,
            EdgeKind::ShipsTo,
            EdgeKind::DeploysTo,
            EdgeKind::OwnedBy,
        ] {
            assert_eq!(EdgeKind::parse(e.as_str()), Some(e));
        }
        for f in [
            Family::Actor,
            Family::Svc,
            Family::Store,
            Family::Ext,
            Family::Env,
            Family::Channel,
            Family::Pkg,
            Family::Mod,
        ] {
            assert_eq!(Family::parse(f.prefix()), Some(f));
        }
    }

    #[test]
    fn kinds_sort_in_declared_order_and_read_aliases() {
        assert!(Kind::Actor < Kind::Entry && Kind::Entry < Kind::Package);
        assert!(EdgeKind::Calls < EdgeKind::OwnedBy);
        assert_eq!(Kind::parse("module"), Some(Kind::Package));
        assert_eq!(
            serde_json::from_str::<Kind>("\"object-storage\"").unwrap(),
            Kind::ObjectStorage
        );
        assert!(serde_json::from_str::<Kind>("\"spaceship\"").is_err());
        assert_eq!(Kind::Service.family(), Family::Svc);
        assert_eq!(EdgeKind::RunsOn.to_axis(), Some("stage"));
        assert_eq!(Family::Channel.axis(), Some("channel"));
        assert!(EdgeKind::Calls.is_flow() && EdgeKind::Calls.to_axis().is_none());
    }
}
