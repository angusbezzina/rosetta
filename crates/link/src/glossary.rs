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
//! E10 adds the product's text ([`TextName`], mined by
//! `rosetta_extract::vocab`): declarations in code, doc headings, bold terms
//! and definitions ("A *ledger* is…"), commit subjects, issue titles and
//! overlay names. And it scores specificity ([`rank`]):
//!
//! - **Excluded outright** (single words): general software and business
//!   vocabulary, the words of frameworks the product declares (`data/packs.toml`:
//!   a Next.js app's "page" and "middleware" are Next's words, not its own),
//!   and the registry's vendor names. A two-word term goes only when both
//!   words do, or it is a framework phrase ("server action").
//! - **Log-odds** of the term's share of the product's text against its
//!   share of an embedded background vocabulary (`data/background.txt`,
//!   common English and general software words by rank): a word used far
//!   more here than in general use scores high; a coined word scores
//!   highest. Only terms used more here than in general are offered.
//! - **Spread** (how many files) and **kinds of source** raise the rank; a
//!   term that names a part, or is defined in the docs, more so. They rank;
//!   they never gate.
//!
//! Terms already in the glossary (or its aliases) are never suggested.

use rosetta_ir::{Evidence, Family, Graph, Id, Record, RecordKind};
use std::collections::{BTreeMap, BTreeSet};

/// The most candidates offered at once.
pub const MAX_CANDIDATES: usize = 20;

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct TermCandidate {
    /// As it would be written in the glossary: `meal plan`.
    pub term: String,
    /// Parts it names or lives in.
    pub refs: Vec<Id>,
    /// Kinds of source it was seen in (`part`, `route`, `heading`...).
    pub seen_in: Vec<&'static str>,
    pub occurrences: usize,
    /// Distinct files it appears in.
    pub files: usize,
    /// Specificity: log-odds against the background, plus spread.
    pub score: f64,
    pub evidence: Option<Evidence>,
    /// Up to five places it appears, one per file.
    pub sources: Vec<Evidence>,
    /// A sentence from the docs that defines it, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub definition: Option<String>,
}

/// A name or phrase from the product's text, with where it was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextName {
    pub text: String,
    /// `identifier`, `heading`, `emphasis`, `definition`, `commit`, `issue` or `overlay`.
    pub kind: &'static str,
    pub evidence: Evidence,
    /// For `definition`: the defining sentence.
    pub definition: Option<String>,
}

/// Everything beyond the graph that glossary mining uses.
#[derive(Debug, Clone, Default)]
pub struct Vocab {
    pub names: Vec<TextName>,
    /// Declared dependency names (for framework packs).
    pub deps: BTreeSet<String>,
    /// Extra general words: the registry's vendor names.
    pub general: BTreeSet<String>,
}

/// The background vocabulary: word -> rank (0 = most common).
fn background() -> &'static BTreeMap<String, usize> {
    static B: std::sync::OnceLock<BTreeMap<String, usize>> = std::sync::OnceLock::new();
    B.get_or_init(|| {
        let mut m = BTreeMap::new();
        for line in include_str!("../data/background.txt").lines() {
            if line.starts_with('#') {
                continue;
            }
            for w in line.split_whitespace() {
                let n = m.len();
                m.entry(w.to_string()).or_insert(n);
            }
        }
        m
    })
}

/// Where the software-and-business part of the background starts.
fn software_from() -> usize {
    background().get("data").copied().unwrap_or(usize::MAX)
}

#[derive(serde::Deserialize)]
struct Pack {
    deps: Vec<String>,
    words: Vec<String>,
}

/// Words of the frameworks among `deps`.
pub fn pack_words(deps: &BTreeSet<String>) -> BTreeSet<String> {
    static P: std::sync::OnceLock<BTreeMap<String, Pack>> = std::sync::OnceLock::new();
    let packs = P.get_or_init(|| {
        toml::from_str(include_str!("../data/packs.toml")).expect("packs.toml parses")
    });
    packs
        .values()
        .filter(|p| p.deps.iter().any(|d| deps.contains(d)))
        .flat_map(|p| p.words.iter().cloned())
        .collect()
}

/// Probability of a word in general use: Zipf by background rank, and
/// rarer than anything listed for a word the background does not know.
fn p_background(w: &str) -> f64 {
    let b = background();
    let n = b.len() as f64;
    let h = (n + 20.0).ln();
    match bg_rank(w) {
        Some(r) => 1.0 / ((r as f64 + 20.0) * h),
        None => 0.2 / ((n + 20.0) * h),
    }
}

/// A word's background rank, trying simple stems (`placed` -> `place`).
fn bg_rank(w: &str) -> Option<usize> {
    let b = background();
    let mut forms = vec![w.to_string()];
    for suf in ["ing", "ed", "es", "s", "d", "er", "ers"] {
        if let Some(stem) = w.strip_suffix(suf).filter(|s| s.len() >= 3) {
            forms.push(stem.to_string());
            forms.push(format!("{stem}e"));
        }
    }
    forms.iter().filter_map(|f| b.get(f).copied()).min()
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
    files: BTreeMap<String, Evidence>,
    definition: Option<String>,
}

/// Rank the glossary candidates in a graph and its records, capped for
/// the triage queue. `general` holds extra words to treat as general
/// vocabulary (registry names); `known` the terms and aliases the glossary
/// already has, lowercased.
pub fn candidates(
    g: &Graph,
    records: &[Record],
    general: &BTreeSet<String>,
    known: &BTreeSet<String>,
) -> Vec<TermCandidate> {
    let v = Vocab {
        general: general.clone(),
        ..Default::default()
    };
    let mut out = rank(g, records, &v, known);
    out.truncate(MAX_CANDIDATES);
    out
}

/// Every glossary candidate, best first (E10.1, E10.2).
pub fn rank(
    g: &Graph,
    records: &[Record],
    vocab: &Vocab,
    known: &BTreeSet<String>,
) -> Vec<TermCandidate> {
    let general = &vocab.general;
    let packs = pack_words(&vocab.deps);
    let software = software_from();
    let bg = background();
    let mut stop: BTreeSet<&str> = GENERAL.iter().copied().collect();
    stop.extend(
        packs
            .iter()
            .filter(|w| !w.contains(' '))
            .map(String::as_str),
    );
    stop.extend(
        bg.iter()
            .filter(|(_, r)| **r >= software)
            .map(|(w, _)| w.as_str()),
    );
    let keep = |w: &str| {
        bg_rank(w).is_none_or(|r| r < software)
            && w.len() >= 3
            && !w.chars().all(|c| c.is_ascii_digit())
            && !(w.starts_with('v') && w[1..].chars().all(|c| c.is_ascii_digit()))
            && !w.starts_with("h-")
            && !stop.contains(w)
            && !general.contains(w)
    };
    let mut seen: BTreeMap<String, Seen> = BTreeMap::new();
    let mut note = |name: &str,
                    kind: &'static str,
                    part: Option<&Id>,
                    ev: Option<&Evidence>,
                    def: Option<&str>| {
        // Singular, unless the plural is itself a known word (`postgres`).
        let ws: Vec<String> = words(name)
            .iter()
            .map(|w| {
                // Vendor names keep their spelling (`postgres`).
                if general.contains(w) {
                    w.clone()
                } else {
                    singular(w)
                }
            })
            .collect();
        // From prose (headings, commit subjects, titles) a known English
        // word is not a term on its own; a word the background does not
        // know may be. Names (parts, data, routes, code) carry any word.
        let prose = matches!(
            kind,
            "heading" | "commit" | "issue" | "decision" | "overlay" | "emphasis"
        );
        let kept: Vec<&String> = ws
            .iter()
            .filter(|w| keep(w) && (!prose || bg_rank(w).is_none()))
            .collect();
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
        // A definition defines the whole phrase it names.
        if kind == "definition" && ws.len() <= 3 {
            let phrase: Vec<String> = ws.iter().map(|w| singular(w)).collect();
            let p = phrase.join(" ");
            if !terms.contains(&p) && phrase.iter().any(|w| keep(w)) {
                terms.push(p);
            }
        }
        for t in terms {
            let s = seen.entry(t).or_default();
            s.kinds.insert(kind);
            s.count += 1;
            if let Some(p) = part {
                s.refs.insert(p.clone());
            }
            if let Some(e) = ev {
                if s.evidence.is_none() {
                    s.evidence = Some(e.clone());
                }
                s.files.entry(e.file.clone()).or_insert_with(|| e.clone());
            }
            if s.definition.is_none()
                && let Some(d) = def
            {
                s.definition = Some(d.to_string());
            }
        }
    };
    for n in &g.nodes {
        if !matches!(n.id.family(), Family::Svc | Family::Store) || n.layer.is_some() {
            continue;
        }
        let ev = n.provenance.iter().flat_map(|p| p.evidence.iter()).next();
        if !n.id.is_content_hash() {
            note(n.id.slug(), "part", Some(&n.id), ev, None);
        }
        if n.name != n.id.slug() {
            note(&n.name, "part", Some(&n.id), ev, None);
        }
        for a in n.aliases.iter().filter(|a| !a.is_content_hash()) {
            note(a.slug(), "part", Some(&n.id), ev, None);
        }
        // Tables, buckets and the like; `type.name` resource addresses are
        // plumbing, not the product's data.
        for m in n.members.iter().filter(|m| !m.contains('.')) {
            note(m, "data", Some(&n.id), ev, None);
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
                note(&cleaned, kind, part, Some(&r.evidence), None);
            }
            RecordKind::Access => {
                if let Some(v) = &r.via
                    && v.contains('.')
                {
                    note(v, "event", part, Some(&r.evidence), None);
                }
            }
            RecordKind::Domain => note(&r.name, "system", part, Some(&r.evidence), None),
            RecordKind::Decision => {
                if let Some(t) = &r.detail {
                    note(t, "decision", part, Some(&r.evidence), None);
                }
            }
            _ => {}
        }
    }
    for n in &vocab.names {
        note(
            &n.text,
            n.kind,
            None,
            Some(&n.evidence),
            n.definition.as_deref(),
        );
    }
    // Log-odds of each term's share here against its share in general use.
    let total: f64 = seen.values().map(|s| s.count as f64).sum::<f64>().max(1.0);
    let distinct = seen.len().max(1) as f64;
    // Kinds that say a word is the product's own even when seen once. A
    // lone heading or bold word is not enough: docs bold all sorts.
    let strong = |k: &BTreeSet<&str>| {
        ["part", "system", "definition", "decision"]
            .iter()
            .any(|x| k.contains(x))
    };
    let mut out: Vec<TermCandidate> = seen
        .into_iter()
        .filter(|(t, _)| !known.contains(t))
        .filter(|(t, _)| !packs.contains(t))
        .filter_map(|(term, s)| {
            let ws: Vec<&str> = term.split(' ').collect();
            let p_bg = ws.iter().map(|w| p_background(w).ln()).sum::<f64>() / ws.len() as f64;
            let p_here = ((s.count as f64 + 0.5) / (total + 0.5 * distinct)).ln();
            let odds = p_here - p_bg;
            // Used more here than in general, and seen enough to be more
            // than a stray identifier.
            if odds <= 0.0 || !(strong(&s.kinds) || s.count >= 2) {
                return None;
            }
            let named = s.kinds.contains("part") || s.kinds.contains("system");
            let score = odds
                + 0.6 * (1.0 + s.files.len() as f64).ln()
                + 0.4 * (s.kinds.len() as f64 - 1.0)
                + if named { 1.5 } else { 0.0 }
                + if s.kinds.contains("definition") {
                    1.0
                } else {
                    0.0
                };
            Some(TermCandidate {
                term,
                refs: s.refs.into_iter().collect(),
                seen_in: s.kinds.into_iter().collect(),
                occurrences: s.count,
                files: s.files.len(),
                score: (score * 1000.0).round() / 1000.0,
                evidence: s.evidence,
                sources: s.files.into_values().take(5).collect(),
                definition: s.definition,
            })
        })
        .collect();
    // Drop a two-word term whose only project word is a candidate already
    // ("larder frontend" adds nothing to "larder").
    let singles: BTreeSet<String> = out
        .iter()
        .filter(|c| !c.term.contains(' '))
        .map(|c| c.term.clone())
        .collect();
    // Names the product coined: unknown words it names parts or systems with.
    let named: BTreeSet<String> = out
        .iter()
        .filter(|c| {
            !c.term.contains(' ') && (c.seen_in.contains(&"part") || c.seen_in.contains(&"system"))
        })
        .map(|c| c.term.clone())
        .collect();
    // Platform words say where something runs, not what it is.
    const PLATFORM: &[&str] = &[
        "web", "api", "app", "frontend", "backend", "server", "service", "client", "worker", "db",
        "ui", "admin", "portal", "site", "cli", "sdk", "lib", "core", "svc", "gateway", "proxy",
        "job", "cron", "function", "lambda", "bucket", "queue", "table", "topic", "store", "cache",
        "database", "mobile", "desktop", "ios", "android", "edge", "infra",
    ];
    out.retain(|c| {
        let Some((a, b)) = c.term.split_once(' ') else {
            return true;
        };
        let own: Vec<&str> = [a, b].into_iter().filter(|w| keep(w)).collect();
        let other = if own.first() == Some(&a) { b } else { a };
        // A coined name plus a generic word ("inkwell send") says no more
        // than the name; a known word sharpened by another ("meal plan") does.
        let coined = own.len() == 1 && named.contains(own[0]) && bg_rank(own[0]).is_none();
        !(own.len() == 1
            && singles.contains(own[0])
            && (PLATFORM.contains(&other)
                || (coined && stop.contains(other) || coined && bg_rank(other).is_some())))
    });
    // Then drop single words that only appear inside a kept two-word term.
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
    out.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.term.cmp(&b.term)));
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
            anchor: None,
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
                r#"parcelbeam ["part"]"#,
                r#"shipment ["data", "route"]"#,
                r#"meal plan ["data", "route"]"#,
            ]
        );
        let known: BTreeSet<String> = ["shipment".to_string()].into();
        let got = candidates(&g, &records, &general, &known);
        assert!(!got.iter().any(|c| c.term == "shipment"));
    }
}
