//! The atlas lock (E4.1): the product's shape, committed beside the overlay.
//!
//! `.rosetta/atlas.lock` lists every part, edge and environment of the
//! built atlas, one per line, with nothing that changes when code merely
//! moves (no evidence, no line numbers, no fingerprints). It is what "the
//! map" means for change control:
//!
//! - `rosetta atlas build` writes it; nobody edits it by hand.
//! - It is reviewed like code. A PR that changes the map changes this file,
//!   and `.rosetta/` is owned through CODEOWNERS (D2).
//! - `rosetta check` regenerates it and compares (see `rules`).
//!
//! The same inputs always give the same bytes: parts, edges and
//! variants are sorted by ID, and the `digest` line is the SHA-256 of
//! everything below it, so CI can compare hashes.
//!
//! ```toml
//! schema = 1
//! digest = "sha256:5f1c…"
//!
//! [parts]
//! "svc:api" = { kind = "service", name = "API", domain = "billing" }
//!
//! [edges]
//! "svc:api reads store:db" = {}
//! "svc:api calls ext:stripe" = { confidence = 80 }
//! "svc:api runs_on env:fly-iad" = {}
//!
//! [variants]
//! "env:fly-iad" = { provider = "fly", region = "iad" }
//! ```
//!
//! An edge with a `confidence` was inferred; one without was declared.

use rosetta_ir::{Diagnostic, EdgeKind, Graph, Id};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

pub const LOCK_FILE: &str = "atlas.lock";
pub const SCHEMA: u32 = 1;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartShape {
    pub kind: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    /// The part this one is inside.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inside: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stub: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeShape {
    /// Present when the edge was inferred.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvShape {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
}

/// An edge key: `from kind to`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EdgeKey {
    pub from: String,
    pub kind: String,
    pub to: String,
}

impl EdgeKey {
    pub fn parse(s: &str) -> Option<EdgeKey> {
        let mut it = s.split(' ');
        let (from, kind, to) = (it.next()?, it.next()?, it.next()?);
        if it.next().is_some() || EdgeKind::parse(kind).is_none() {
            return None;
        }
        Some(EdgeKey {
            from: from.into(),
            kind: kind.into(),
            to: to.into(),
        })
    }

    pub fn is_hosting(&self) -> bool {
        self.kind == EdgeKind::RunsOn.as_str()
    }
}

impl std::fmt::Display for EdgeKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {} {}", self.from, self.kind, self.to)
    }
}

/// The shape of a built atlas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shape {
    pub parts: BTreeMap<String, PartShape>,
    pub edges: BTreeMap<EdgeKey, EdgeShape>,
    pub variants: BTreeMap<String, EnvShape>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LockFile {
    schema: u32,
    digest: String,
    #[serde(default)]
    parts: BTreeMap<String, PartShape>,
    #[serde(default)]
    edges: BTreeMap<String, EdgeShape>,
    #[serde(default)]
    variants: BTreeMap<String, EnvShape>,
    /// What `variants` was called before schema v3 of the graph. Still
    /// read, so the first PR after an upgrade can be judged against its
    /// base.
    #[serde(default)]
    environments: Option<BTreeMap<String, EnvShape>>,
}

const HEADER: &str = "\
# The shape of this product's atlas: every part, edge and environment.
# Written by `rosetta atlas build`; do not edit. A change here is a change
# to the map, and is reviewed like one.
";

impl Shape {
    /// The shape of a built graph.
    pub fn of(g: &Graph) -> Shape {
        let parts = g
            .nodes
            .iter()
            .map(|n| {
                (
                    n.id.to_string(),
                    PartShape {
                        kind: n.kind.as_str().to_string(),
                        name: n.name.clone(),
                        domain: n.domain.clone(),
                        layer: n.layer.clone(),
                        repo: n.repo.clone(),
                        inside: n.parent.as_ref().map(Id::to_string),
                        aliases: n.aliases.iter().map(Id::to_string).collect(),
                        stub: n.stub,
                    },
                )
            })
            .collect();
        let edges = g
            .edges
            .iter()
            .map(|e| {
                (
                    EdgeKey {
                        from: e.from.to_string(),
                        kind: e.kind.as_str().to_string(),
                        to: e.to.to_string(),
                    },
                    EdgeShape {
                        confidence: e.confidence(),
                        layer: e.layer.clone(),
                    },
                )
            })
            .collect();
        let variants = g
            .variants
            .iter()
            .map(|e| {
                (
                    e.id.to_string(),
                    EnvShape {
                        provider: e.provider().map(str::to_string),
                        account: e.account().map(str::to_string),
                        region: e.region().map(str::to_string),
                        stage: e.stage().map(str::to_string),
                    },
                )
            })
            .collect();
        Shape {
            parts,
            edges,
            variants,
        }
    }

    /// Everything below the `digest` line.
    fn body(&self) -> String {
        let mut out = String::new();
        let mut section = |name: &str, rows: Vec<(String, String)>| {
            let _ = writeln!(out, "\n[{name}]");
            for (k, v) in rows {
                let _ = writeln!(out, "{} = {v}", quote(&k));
            }
        };
        section(
            "parts",
            self.parts
                .iter()
                .map(|(k, v)| (k.clone(), inline(v)))
                .collect(),
        );
        section(
            "edges",
            self.edges
                .iter()
                .map(|(k, v)| (k.to_string(), inline(v)))
                .collect(),
        );
        section(
            "variants",
            self.variants
                .iter()
                .map(|(k, v)| (k.clone(), inline(v)))
                .collect(),
        );
        out
    }

    /// `sha256:<hex>` of the canonical body.
    pub fn digest(&self) -> String {
        let mut sha = Sha256::new();
        sha.update(self.body().as_bytes());
        let hex: String = sha.finalize().iter().map(|b| format!("{b:02x}")).collect();
        format!("sha256:{hex}")
    }

    /// The lock file's text.
    pub fn to_lock(&self) -> String {
        format!(
            "{HEADER}schema = {SCHEMA}\ndigest = \"{}\"\n{}",
            self.digest(),
            self.body()
        )
    }

    /// Parse a lock file. A lock whose digest does not match its content
    /// was edited by hand, and is reported as such.
    pub fn from_lock(path: &Path, text: &str) -> Result<Shape, Diagnostic> {
        let f: LockFile =
            toml::from_str(text).map_err(|e| Diagnostic::at(path, text, e.span(), e.message()))?;
        if f.schema != SCHEMA {
            return Err(Diagnostic::file(
                path,
                format!("unsupported lock schema {} (expected {SCHEMA})", f.schema),
            ));
        }
        let mut edges = BTreeMap::new();
        for (k, v) in f.edges {
            let key = EdgeKey::parse(&k).ok_or_else(|| {
                Diagnostic::file(path, format!("`{k}` is not an edge (`from kind to`)"))
            })?;
            edges.insert(key, v);
        }
        // The digest of a lock from before the rename covers the old
        // heading, so it cannot be recomputed here.
        let legacy = f.environments.is_some();
        let s = Shape {
            parts: f.parts,
            edges,
            variants: f.environments.unwrap_or(f.variants),
        };
        if !legacy && s.digest() != f.digest {
            return Err(Diagnostic::file(
                path,
                "digest does not match the content (edited by hand?); run `rosetta atlas build`",
            ));
        }
        Ok(s)
    }

    /// The variants each part runs on.
    pub fn hosting(&self) -> BTreeMap<&str, Vec<&str>> {
        let mut out: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for k in self.edges.keys().filter(|k| k.is_hosting()) {
            out.entry(k.from.as_str()).or_default().push(k.to.as_str());
        }
        out
    }

    /// The part `id` names, directly or as an alias.
    pub fn resolve<'a>(&'a self, id: &str) -> Option<&'a str> {
        if let Some((k, _)) = self.parts.get_key_value(id) {
            return Some(k);
        }
        self.parts
            .iter()
            .find(|(_, p)| p.aliases.iter().any(|a| a == id))
            .map(|(k, _)| k.as_str())
    }
}

fn quote(s: &str) -> String {
    toml::Value::String(s.to_string()).to_string()
}

/// A struct as a one-line inline table, keys in declaration order.
fn inline<T: Serialize>(v: &T) -> String {
    let value = toml::Value::try_from(v).expect("shape serialises");
    let Some(t) = value.as_table() else {
        return "{}".into();
    };
    if t.is_empty() {
        return "{}".into();
    }
    // toml::Table is ordered by key; keep a fixed, readable order instead.
    let order = [
        "kind",
        "name",
        "domain",
        "layer",
        "inside",
        "repo",
        "aliases",
        "stub",
        "confidence",
        "provider",
        "account",
        "region",
        "stage",
    ];
    let fields: Vec<String> = order
        .iter()
        .filter_map(|k| t.get(*k).map(|v| format!("{k} = {v}")))
        .collect();
    format!("{{ {} }}", fields.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosetta_ir::{Edge, Kind, Node, Provenance, Source};

    fn id(s: &str) -> Id {
        Id::parse(s).unwrap()
    }

    fn sample() -> Graph {
        let mut g = Graph::default();
        let mut api = Node::new(id("svc:api"), Kind::Service, "API \"v2\"");
        api.domain = Some("billing".into());
        api.aliases.push(id("svc:old-api"));
        g.nodes.push(api);
        g.nodes
            .push(Node::new(id("ext:stripe"), Kind::External, "Stripe"));
        let mut e = Edge::new(id("svc:api"), EdgeKind::Calls, id("ext:stripe"));
        e.provenance.push(Provenance {
            source: Source::Inferred,
            by: Some("access".into()),
            evidence: vec![],
            confidence: Some(80),
        });
        g.edges.push(e);
        g.canonicalize();
        g
    }

    #[test]
    fn round_trips_and_is_stable() {
        let s = Shape::of(&sample());
        let text = s.to_lock();
        assert!(text.contains(
            "\"svc:api\" = { kind = \"service\", name = 'API \"v2\"', domain = \"billing\", aliases = [\"svc:old-api\"] }"
        ));
        assert!(text.contains("\"svc:api calls ext:stripe\" = { confidence = 80 }"));
        let back = Shape::from_lock(Path::new("atlas.lock"), &text).unwrap();
        assert_eq!(back, s);
        assert_eq!(back.to_lock(), text);
        assert_eq!(back.resolve("svc:old-api"), Some("svc:api"));
    }

    #[test]
    fn reads_a_lock_from_before_variants() {
        let s = Shape::of(&sample());
        let old = s.to_lock().replace("[variants]", "[environments]");
        assert!(old.contains("[environments]"), "the sample has variants");
        let back = Shape::from_lock(Path::new("atlas.lock"), &old).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn a_hand_edit_is_caught() {
        let text = Shape::of(&sample())
            .to_lock()
            .replace("confidence = 80", "confidence = 99");
        let e = Shape::from_lock(Path::new("atlas.lock"), &text).unwrap_err();
        assert!(e.message.contains("edited by hand"), "{e}");
    }
}
