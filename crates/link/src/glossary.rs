//! Glossary candidates (E3.5): words this product uses that general
//! software and business vocabulary does not explain.
//!
//! The glossary holds only project-specific terms (`docs/overlay-schema.md`).
//! Candidates come from the names the product gives things:
//!
//! | Source | Example |
//! |---|---|
//! | `part` | part names and IDs: `mealplot`, `parcelbeam-api` |
//! | `data` | grouped members: tables, buckets, queues (`meal_plans`, `digests`) |
//! | `route` | entry-point paths, without methods, versions and parameters (`/v1/shipments/{id}/label`) |
//! | `event` | message subjects (`orders.placed`) |
//! | `system` | Backstage systems and other domain records |
//! | `decision` | ADR titles |
//!
//! Names are split into words (`camelCase`, `snake_case`, `kebab-case`,
//! paths), lowercased and made singular. A word is dropped if it is general
//! vocabulary: an embedded list of software and business words (`api`,
//! `user`, `order`, `payment`, `status`...), plus the registry's service
//! names the caller passes in (`stripe`, `postgres`). What is left is a
//! candidate when it shows up in two kinds of source or three names, or when
//! it names a part or system outright (coined names such as `mealplot` or `inkwell`
//! are the most project-specific words there are). Two-word names whose
//! words both survive (`meal_plans` -> "meal plan") are candidates too.
//!
//! Candidates are ranked by how many kinds of source use them, then how
//! often, and capped; terms already in the glossary (or its aliases) are
//! never suggested.

use rosetta_ir::{Evidence, Family, Graph, Id, Record, RecordKind};
use std::collections::{BTreeMap, BTreeSet};

/// The most candidates offered at once.
pub const MAX_CANDIDATES: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermCandidate {
    /// As it would be written in the glossary: `meal plan`.
    pub term: String,
    /// Parts it names or lives in.
    pub refs: Vec<Id>,
    /// Kinds of source it was seen in (`part`, `route`...).
    pub seen_in: Vec<&'static str>,
    pub occurrences: usize,
    pub evidence: Option<Evidence>,
}

/// Software and business words every product uses: never glossary terms.
const GENERAL: &[&str] = &[
    // software
    "api",
    "app",
    "application",
    "web",
    "site",
    "website",
    "frontend",
    "backend",
    "server",
    "service",
    "svc",
    "worker",
    "job",
    "jobs",
    "task",
    "cron",
    "function",
    "lambda",
    "handler",
    "db",
    "database",
    "store",
    "storage",
    "cache",
    "queue",
    "topic",
    "stream",
    "bucket",
    "table",
    "index",
    "schema",
    "migration",
    "auth",
    "login",
    "logout",
    "signup",
    "signin",
    "session",
    "token",
    "user",
    "admin",
    "account",
    "profile",
    "health",
    "healthz",
    "readyz",
    "livez",
    "status",
    "ping",
    "metric",
    "metrics",
    "log",
    "logs",
    "trace",
    "config",
    "setting",
    "settings",
    "env",
    "prod",
    "production",
    "staging",
    "dev",
    "local",
    "test",
    "tests",
    "mock",
    "demo",
    "main",
    "core",
    "common",
    "shared",
    "util",
    "utils",
    "lib",
    "helper",
    "client",
    "sdk",
    "webhook",
    "hook",
    "callback",
    "event",
    "events",
    "message",
    "notification",
    "notifier",
    "email",
    "mail",
    "sms",
    "push",
    "upload",
    "download",
    "file",
    "image",
    "asset",
    "static",
    "public",
    "private",
    "internal",
    "external",
    "data",
    "item",
    "list",
    "count",
    "search",
    "page",
    "home",
    "dashboard",
    "view",
    "new",
    "create",
    "read",
    "update",
    "delete",
    "edit",
    "get",
    "set",
    "add",
    "remove",
    "send",
    "receive",
    "sync",
    "batch",
    "export",
    "import",
    "id",
    "uuid",
    "key",
    "secret",
    "url",
    "uri",
    "host",
    "port",
    "proxy",
    "gateway",
    "router",
    "route",
    "routes",
    "cdn",
    "dns",
    "network",
    "vpc",
    "subnet",
    "cluster",
    "node",
    "pod",
    "container",
    "deploy",
    "deployment",
    "release",
    "build",
    "infra",
    "terraform",
    "state",
    "lock",
    "repo",
    "source",
    "src",
    "pkg",
    "module",
    "cmd",
    "bin",
    "script",
    "tool",
    "cli",
    "ui",
    "ux",
    "docs",
    "doc",
    "readme",
    "default",
    "base",
    "root",
    "version",
    "v1",
    "v2",
    "v3",
    "http",
    "https",
    "grpc",
    "rest",
    "graphql",
    "rpc",
    "json",
    "yaml",
    "html",
    "css",
    "js",
    "ts",
    "go",
    "py",
    "rs",
    "next",
    "react",
    "node",
    "deno",
    "python",
    "rust",
    "golang",
    "sql",
    "nosql",
    "kv",
    "redis",
    "postgres",
    "mysql",
    "mongo",
    "sqs",
    "sns",
    "s3",
    "gcs",
    "nats",
    "kafka",
    "pubsub",
    "local",
    "remote",
    "edge",
    "region",
    "zone",
    "time",
    "date",
    "day",
    "week",
    "weekly",
    "daily",
    "monthly",
    "hourly",
    "year",
    "name",
    "type",
    "kind",
    "value",
    "text",
    "body",
    "meta",
    "metadata",
    "info",
    "detail",
    "details",
    "summary",
    "report",
    "history",
    "audit",
    "access",
    "permission",
    "role",
    "team",
    "group",
    "member",
    "org",
    "organization",
    "tenant",
    "owner",
    "contact",
    "address",
    "phone",
    "location",
    "country",
    "language",
    "locale",
    "avatar",
    "photo",
    "comment",
    "note",
    "tag",
    "label",
    "category",
    "feed",
    "post",
    "link",
    "share",
    "like",
    "follow",
    "invite",
    "reset",
    "verify",
    "confirm",
    "token",
    "otp",
    "magic",
    "the",
    "and",
    "for",
    "with",
    "from",
    "into",
    "via",
    "per",
    "all",
    "any",
    "one",
    "two",
    "first",
    "last",
    "next",
    "prev",
    "old",
    "legacy",
    "deprecated",
    "temp",
    "tmp",
    "sample",
    "example",
    "seed",
    "fixture",
    "stub",
    "fake",
    "dummy",
    "foo",
    "bar",
    "baz",
    "agent",
    "ingress",
    "this",
    "that",
    "self",
    // business
    "order",
    "product",
    "catalog",
    "cart",
    "checkout",
    "payment",
    "pay",
    "billing",
    "invoice",
    "subscription",
    "subscriber",
    "plan",
    "price",
    "pricing",
    "customer",
    "client",
    "vendor",
    "supplier",
    "merchant",
    "seller",
    "buyer",
    "shop",
    "store",
    "inventory",
    "stock",
    "shipping",
    "delivery",
    "refund",
    "discount",
    "coupon",
    "promo",
    "tax",
    "fee",
    "charge",
    "transaction",
    "balance",
    "wallet",
    "credit",
    "debit",
    "receipt",
    "quote",
    "contract",
    "lead",
    "deal",
    "campaign",
    "newsletter",
    "analytics",
    "tracking",
    "recommendation",
    "review",
    "rating",
    "support",
    "ticket",
    "help",
    "faq",
    "onboarding",
    "trial",
    "pro",
    "free",
    "premium",
    "enterprise",
    "fulfillment",
    "fulfilment",
    "frontend",
    "issue",
    "draft",
    "schedule",
    "scheduled",
    "sent",
    "pending",
    "active",
    "inactive",
    "enabled",
    "disabled",
];

/// Words that never make half of a two-word term.
const FILLER: &[&str] = &[
    "the", "and", "for", "with", "from", "api", "app", "svc", "service", "server", "worker", "db",
    "url", "uri", "key", "env", "prod", "staging", "dev", "test", "local", "main", "lib", "sdk",
    "client", "handler", "function", "lambda", "bucket", "queue", "table", "topic",
];

/// Split a name into lowercase words: `placeOrder`, `meal_plans`,
/// `/v1/shipments/{id}` -> `place order`, `meal plans`, `v1 shipments`.
fn words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    for chunk in s.split(|c: char| !c.is_ascii_alphanumeric()) {
        let mut cur = String::new();
        let mut prev_lower = false;
        for c in chunk.chars() {
            if c.is_ascii_uppercase() && prev_lower {
                out.push(std::mem::take(&mut cur));
            }
            prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
            cur.push(c.to_ascii_lowercase());
        }
        if !cur.is_empty() {
            out.push(cur);
        }
    }
    out
}

/// `shipments` -> `shipment`, `deliveries` -> `delivery`.
fn singular(w: &str) -> String {
    if w.len() > 4 && w.ends_with("ies") {
        format!("{}y", &w[..w.len() - 3])
    } else if w.len() > 3
        && w.ends_with('s')
        && !w.ends_with("ss")
        && !w.ends_with("us")
        && !w.ends_with("is")
    {
        w[..w.len() - 1].to_string()
    } else {
        w.to_string()
    }
}

#[derive(Default)]
struct Seen {
    kinds: BTreeSet<&'static str>,
    refs: BTreeSet<Id>,
    count: usize,
    evidence: Option<Evidence>,
}

/// Rank the glossary candidates in a graph and its records. `general`
/// holds extra words to treat as general vocabulary (registry names);
/// `known` the terms and aliases the glossary already has, lowercased.
pub fn candidates(
    g: &Graph,
    records: &[Record],
    general: &BTreeSet<String>,
    known: &BTreeSet<String>,
) -> Vec<TermCandidate> {
    let stop: BTreeSet<&str> = GENERAL.iter().copied().collect();
    let keep = |w: &str| {
        w.len() >= 3
            && !w.chars().all(|c| c.is_ascii_digit())
            && !(w.starts_with('v') && w[1..].chars().all(|c| c.is_ascii_digit()))
            && !w.starts_with("h-")
            && !stop.contains(w)
            && !general.contains(w)
    };
    let mut seen: BTreeMap<String, Seen> = BTreeMap::new();
    let mut note = |name: &str, kind: &'static str, part: Option<&Id>, ev: Option<&Evidence>| {
        // Singular, unless the plural is itself a known word (`postgres`).
        let ws: Vec<String> = words(name)
            .iter()
            .map(|w| {
                if stop.contains(w.as_str()) || general.contains(w) {
                    w.clone()
                } else {
                    singular(w)
                }
            })
            .collect();
        let kept: Vec<&String> = ws.iter().filter(|w| keep(w)).collect();
        let mut terms: Vec<String> = kept.iter().map(|w| w.to_string()).collect();
        // A short name of two words, at least one of them the product's
        // own, is a term of its own ("meal plan", "weekly digest").
        for pair in ws.windows(2) {
            let word = |w: &str| {
                w.len() >= 3 && w.chars().all(|c| c.is_ascii_alphabetic()) && !FILLER.contains(&w)
            };
            if ws.len() <= 3
                && word(&pair[0])
                && word(&pair[1])
                && (keep(&pair[0]) || keep(&pair[1]))
            {
                terms.push(format!("{} {}", pair[0], pair[1]));
            }
        }
        for t in terms {
            let s = seen.entry(t).or_default();
            s.kinds.insert(kind);
            s.count += 1;
            if let Some(p) = part {
                s.refs.insert(p.clone());
            }
            if s.evidence.is_none() {
                s.evidence = ev.cloned();
            }
        }
    };
    for n in &g.nodes {
        if !matches!(n.id.family(), Family::Svc | Family::Store) || n.layer.is_some() {
            continue;
        }
        let ev = n.provenance.iter().flat_map(|p| p.evidence.iter()).next();
        if !n.id.is_content_hash() {
            note(n.id.slug(), "part", Some(&n.id), ev);
        }
        if n.name != n.id.slug() {
            note(&n.name, "part", Some(&n.id), ev);
        }
        for a in n.aliases.iter().filter(|a| !a.is_content_hash()) {
            note(a.slug(), "part", Some(&n.id), ev);
        }
        // Tables, buckets and the like; `type.name` resource addresses are
        // plumbing, not the product's data.
        for m in n.members.iter().filter(|m| !m.contains('.')) {
            note(m, "data", Some(&n.id), ev);
        }
    }
    for r in records {
        let part = r.part.as_ref();
        match r.kind {
            RecordKind::EntryPoint => {
                // `GET /v1/shipments/{id}`: the path, without parameters.
                let path = r.name.split_whitespace().last().unwrap_or(&r.name);
                let cleaned: String = path
                    .split('/')
                    .filter(|seg| {
                        !(seg.starts_with('{') || seg.starts_with(':') || seg.starts_with('['))
                    })
                    .collect::<Vec<_>>()
                    .join("/");
                let kind = if path.contains('.') && !path.contains('/') {
                    "event"
                } else {
                    "route"
                };
                note(&cleaned, kind, part, Some(&r.evidence));
            }
            RecordKind::Access => {
                if let Some(v) = &r.via
                    && v.contains('.')
                {
                    note(v, "event", part, Some(&r.evidence));
                }
            }
            RecordKind::Domain => note(&r.name, "system", part, Some(&r.evidence)),
            RecordKind::Decision => {
                if let Some(t) = &r.detail {
                    note(t, "decision", part, Some(&r.evidence));
                }
            }
            _ => {}
        }
    }
    let mut out: Vec<TermCandidate> = seen
        .into_iter()
        .filter(|(t, _)| !known.contains(t))
        .filter(|(_, s)| {
            s.kinds.len() >= 2
                || s.kinds.contains("system")
                || s.kinds.contains("part")
                || s.count >= 3
        })
        .map(|(term, s)| TermCandidate {
            term,
            refs: s.refs.into_iter().collect(),
            seen_in: s.kinds.into_iter().collect(),
            occurrences: s.count,
            evidence: s.evidence,
        })
        .collect();
    // Drop single words that only appear inside a kept two-word term.
    let pairs: Vec<(String, usize)> = out
        .iter()
        .filter(|c| c.term.contains(' '))
        .map(|c| (c.term.clone(), c.occurrences))
        .collect();
    out.retain(|c| {
        c.term.contains(' ')
            || !pairs
                .iter()
                .any(|(p, n)| p.split(' ').any(|w| w == c.term) && *n >= c.occurrences)
    });
    // Drop a two-word term whose only project word is a candidate already
    // ("larder frontend" adds nothing to "larder").
    let singles: BTreeSet<String> = out
        .iter()
        .filter(|c| !c.term.contains(' '))
        .map(|c| c.term.clone())
        .collect();
    out.retain(|c| {
        let Some((a, b)) = c.term.split_once(' ') else {
            return true;
        };
        let own: Vec<&str> = [a, b].into_iter().filter(|w| keep(w)).collect();
        !(own.len() == 1 && singles.contains(own[0]))
    });
    out.sort_by(|a, b| {
        b.seen_in
            .len()
            .cmp(&a.seen_in.len())
            .then(b.occurrences.cmp(&a.occurrences))
            .then(a.term.cmp(&b.term))
    });
    out.truncate(MAX_CANDIDATES);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosetta_ir::{Kind, Node, Source};

    fn id(s: &str) -> Id {
        Id::parse(s).unwrap()
    }

    fn ev() -> Evidence {
        Evidence {
            file: "x".into(),
            repo: None,
            line: None,
            end_line: None,
            excerpt: None,
        }
    }

    fn entry(part: &str, name: &str) -> Record {
        Record {
            kind: RecordKind::EntryPoint,
            part: Some(id(part)),
            name: name.into(),
            detail: None,
            targets: vec![],
            via: None,
            source: Source::Inferred,
            by: "code".into(),
            evidence: ev(),
        }
    }

    #[test]
    fn words_and_singulars() {
        assert_eq!(words("placeOrder"), ["place", "order"]);
        assert_eq!(words("/v1/meal_plans/{id}"), ["v1", "meal", "plans", "id"]);
        assert_eq!(singular("shipments"), "shipment");
        assert_eq!(singular("deliveries"), "delivery");
        assert_eq!(singular("status"), "status");
    }

    #[test]
    fn project_words_beat_general_vocabulary() {
        let mut g = Graph::default();
        let mut api = Node::new(id("svc:parcelbeam-api"), Kind::Service, "parcelbeam-api");
        api.provenance.push(rosetta_ir::Provenance {
            source: Source::Declared,
            by: Some("manifests".into()),
            evidence: vec![ev()],
            confidence: None,
        });
        g.nodes.push(api);
        let mut db = Node::new(id("store:db"), Kind::Datastore, "db");
        db.members = vec!["shipments".into(), "meal_plans".into(), "users".into()];
        g.nodes.push(db);
        g.nodes
            .push(Node::new(id("ext:stripe"), Kind::External, "Stripe"));
        let records = vec![
            entry("svc:parcelbeam-api", "GET /v1/shipments/{tracking_id}"),
            entry(
                "svc:parcelbeam-api",
                "PUT /v1/shipments/{tracking_id}/label",
            ),
            entry("svc:parcelbeam-api", "GET /healthz"),
            entry("svc:parcelbeam-api", "GET /v1/meal-plans"),
        ];
        let general: BTreeSet<String> = ["stripe".to_string()].into();
        let got: Vec<String> = candidates(&g, &records, &general, &BTreeSet::new())
            .into_iter()
            .map(|c| format!("{} {:?}", c.term, c.seen_in))
            .collect();
        assert_eq!(
            got,
            [
                r#"shipment ["data", "route"]"#,
                r#"meal plan ["data", "route"]"#,
                r#"parcelbeam ["part"]"#,
            ]
        );
        let known: BTreeSet<String> = ["shipment".to_string()].into();
        let got = candidates(&g, &records, &general, &known);
        assert!(!got.iter().any(|c| c.term == "shipment"));
    }
}
