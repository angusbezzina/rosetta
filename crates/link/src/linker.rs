//! The linker: one part per real thing, and the edges code implies.
//!
//! [`link`] runs on a merged graph and its records: once per repo (in
//! `rosetta_extract::run`) and again after a product merge, where parts
//! from different repos can meet. It is idempotent.
//!
//! **Identity (E3.1).** Different sources describe the same part under
//! different IDs. Each join keeps one ID (catalog name, then deploy config,
//! then manifest name; content hashes last), lists the others as `aliases`,
//! moves edges and records over, marks the joined claims with the join's
//! confidence and writes a `link` record. Rules, in order:
//!
//! | Rule | Joins | Confidence |
//! |---|---|---|
//! | `native-host` | a Tauri UI and its nested native host, preserving the UI root | 95 |
//! | `same-source-dir` | parts in one repo with the same code `path` | 95 |
//! | `image-build` | a workload's `image` and the directory a build record builds it from | 90 |
//! | `deploy-build` | a part a CI job deploys and the code in the one directory that job builds | 85 |
//! | `catalog-name` / `catalog-only` | a Backstage entry and the one same-kind part in its repo, by name or because it is the only one | 85 / 65 |
//! | `deploy-name` | a pathless deployed runtime and the code unit with its name | 70 |
//! | `local-stand-in` | a local-only compose store and the one deployed store of its kind and technology | 75 |
//!
//! Code units that a repo with deploy config never deploys (a load
//! generator, a deprecated service) are dropped with a triage question.
//!
//! **Edges (E3.2).** Every edge it adds is `inferred`, `by = "linker"`, with
//! a confidence; nothing it infers is ever `declared`.
//! - Code-derived edges and access records move to the deepest part whose
//!   `path` holds their evidence (a Supabase function inside a Next.js app).
//! - Access records become `reads`/`writes`/`publishes`/`consumes`/`calls`
//!   edges. The target is the one compatible part, chosen by: the env var
//!   the code names among the part's `addresses` (95); the parts its
//!   config wires it to (Terraform `wired`, compose `depends_on`; 90); the
//!   name the code uses (80); the only one in the repo (65) or product (60).
//!   Anything still ambiguous becomes a triage question, never a guess.
//! - A webhook check (`receives`) draws the vendor calling the part, and
//!   drops a `calls` edge whose only code evidence is that check.
//! - An entry (CDN, load balancer) wired to a part routes to it.
//! - With no actor in the graph, `actor:user` calls each public entry.
//! - Local stand-ins left with nothing connected are dropped.
//!
//! **Answers.** [`link_with`] follows `.rosetta/triage.toml` (see
//! [`crate::triage`]): `ignore` on a `link:A:B` question stops that join,
//! `accept` confirms it (confidence 100); `accept ID` picks a candidate for
//! an ambiguous join or edge, drawn as `curated`; an accepted unknown SDK
//! becomes an external service the part calls.
//!
//! **Runtime identity.** When a stub meets a definition, the definition
//! wins conflicting fields and keeps complementary attributes and evidence.
//! The linker keeps distinct `runtime_role` values separate even if the
//! parts share a binary. For a URL variable identifying that binary, the
//! exact service name takes precedence over alternate roles of the same
//! executable. Unrelated prefix matches still need review.
//!
//! **Local calls.** A loopback HTTP or gRPC call needs one matching handler
//! in the repo. Both sides supply provenance, and `condition` records the
//! assumption that the local service is available. Tauri bindings within
//! a single part mark the part with `adapter` and avoid a self-call.

use rosetta_ir::{
    Edge, EdgeKind, Evidence, Family, Graph, Id, Kind, Node, Provenance, Record, RecordKind, Source,
};
use rosetta_overlay::Decisions;
use rosetta_overlay::schema::Answer;
use std::collections::{BTreeMap, BTreeSet};

/// What a link pass did, beyond the records it appends.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkReport {
    /// Parts removed, with why.
    pub dropped: Vec<(Id, String)>,
}

const BY: &str = "linker";

/// Extractors whose claims come from code rather than deploy config.
const CODE_SOURCES: &[&str] = &[
    "dockerfile",
    "manifests",
    "env",
    "access",
    "code",
    "contracts",
    "builds",
];
/// Extractors whose claims say a part is deployed.
const DEPLOY_SOURCES: &[&str] = &["kubernetes", "terraform", "platform", "ci", "importers"];

/// `ghcr.io/acme/api:1.2@sha256:...` -> `acme/api`.
pub fn image_name(image: &str) -> String {
    let no_digest = image.split('@').next().unwrap_or(image);
    let mut parts: Vec<&str> = no_digest.split('/').collect();
    if parts.len() > 1 {
        let first = parts[0];
        if first.contains('.') || first.contains(':') || first == "localhost" {
            parts.remove(0);
        }
    }
    let last = parts.pop().unwrap_or_default();
    let last = last.split(':').next().unwrap_or(last);
    parts.push(last);
    parts.join("/").to_ascii_lowercase()
}

/// Link a merged graph in place; appends `link` and `triage` records.
pub fn link(g: &mut Graph, records: &mut Vec<Record>) -> LinkReport {
    link_with(g, records, &Decisions::new())
}

/// A hosted container passes through a registry on its way to where it
/// runs; that is delivery, not a release. Keep the container-registry
/// channel only for parts nothing hosts, and drop it when no part is left.
fn drop_registry_hops(g: &mut Graph) {
    let channels: Vec<rosetta_ir::Id> = g
        .variants
        .iter()
        .filter(|e| e.is_channel())
        .map(|e| e.id.clone())
        .collect();
    let Some(registry) = channels
        .iter()
        .find(|c| c.as_str() == "channel:container-registry")
    else {
        return;
    };
    let hosted: Vec<rosetta_ir::Id> = g
        .edges
        .iter()
        .filter(|e| e.kind == EdgeKind::RunsOn && !channels.contains(&e.to))
        .map(|e| e.from.clone())
        .collect();
    g.edges.retain(|e| {
        !(e.kind == EdgeKind::ShipsTo && &e.to == registry && hosted.contains(&e.from))
    });
    if !g.edges.iter().any(|e| &e.to == registry) {
        let registry = registry.clone();
        g.variants.retain(|e| e.id != registry);
    }
}

/// [`link`], following earlier triage answers: an `ignore` on a join stops
/// it, an `accept` confirms it (confidence 100) or picks a candidate.
pub fn link_with(g: &mut Graph, records: &mut Vec<Record>, dec: &Decisions) -> LinkReport {
    records.retain(|r| !(r.kind == RecordKind::Triage && r.by == BY));
    let mut report = LinkReport::default();
    clear_false_local(g);
    // A webview and its nested Tauri host form one installable product.
    let hosts: Vec<_> = g
        .nodes
        .iter()
        .filter_map(|ui| {
            let native = Id::parse(ui.attrs.get("native_host")?.as_str()).ok()?;
            let host = node(g, &native)?;
            let dir = ui.path.as_deref()?;
            let expected = if dir.is_empty() {
                "src-tauri".into()
            } else {
                format!("{dir}/src-tauri")
            };
            (same_repo(ui, host) && host.path.as_ref() == Some(&expected))
                .then_some((ui.id.clone(), native))
        })
        .collect();
    for (ui, host) in hosts {
        join(g, records, &ui, &host, "native-host", 95, true, dec);
    }
    join_same_path(g, records, dec);
    join_image_builds(g, records, dec);
    join_deploy_builds(g, records, dec);
    join_catalog(g, records, dec);
    join_deploy_names(g, records, dec);
    join_local_stand_ins(g, records, dec);
    classify_scope(g, records, dec);
    drop_undeployed(g, records, &mut report, dec);
    reattribute(g, records);
    accept_externals(g, records, dec);
    infer_transports(g, records, dec);
    infer_access(g, records, dec);
    reverse_webhook_calls(g, records);
    route_entries(g);
    add_actor(g);
    drop_idle_stand_ins(g, &mut report);
    drop_registry_hops(g);
    g.canonicalize();
    records.sort();
    records.dedup();
    report
}

// ── node facts ──────────────────────────────────────────────────────────────

fn bys(n: &Node) -> BTreeSet<&str> {
    n.provenance
        .iter()
        .filter_map(|p| p.by.as_deref())
        .collect()
}

fn is_local(n: &Node) -> bool {
    n.attrs.get("scope").map(|v| v.as_str()) == Some("local") && !n.attrs.contains_key("ships_as")
}

fn is_catalog(n: &Node) -> bool {
    n.attrs.contains_key("backstage_type")
}

/// Claimed only by code: a code unit no deploy config has joined yet.
fn is_unit(n: &Node) -> bool {
    !n.provenance.is_empty() && n.path.is_some() && bys(n).iter().all(|b| CODE_SOURCES.contains(b))
}

fn is_deployed(n: &Node) -> bool {
    !is_local(n) && bys(n).iter().any(|b| DEPLOY_SOURCES.contains(b))
}

/// Lower wins: which ID a join keeps.
fn rank(n: &Node) -> u8 {
    if n.id.is_content_hash() {
        9
    } else if is_local(n) {
        5
    } else if is_catalog(n) {
        0
    } else if is_deployed(n) || bys(n).contains("compose") {
        1
    } else {
        2
    }
}

fn runtime(k: Kind) -> bool {
    matches!(
        k,
        Kind::Service | Kind::Worker | Kind::Function | Kind::Frontend | Kind::Entry
    )
}

fn node<'g>(g: &'g Graph, id: &Id) -> Option<&'g Node> {
    g.nodes.iter().find(|n| &n.id == id)
}

/// A node by ID or alias, or by bare slug (compose `depends_on` names).
fn resolve(g: &Graph, s: &str) -> Option<Id> {
    if let Ok(id) = Id::parse(s) {
        return g
            .nodes
            .iter()
            .find(|n| n.id == id || n.aliases.contains(&id))
            .map(|n| n.id.clone());
    }
    g.nodes
        .iter()
        .find(|n| n.id.slug() == s || n.aliases.iter().any(|a| a.slug() == s))
        .map(|n| n.id.clone())
}

fn first_evidence(n: &Node) -> Evidence {
    n.provenance
        .iter()
        .flat_map(|p| p.evidence.iter())
        .next()
        .cloned()
        .unwrap_or_else(|| empty_evidence(n.repo.clone()))
}

fn empty_evidence(repo: Option<String>) -> Evidence {
    Evidence {
        file: String::new(),
        repo,
        line: None,
        end_line: None,
        excerpt: None,
        anchor: None,
    }
}

fn record(
    kind: RecordKind,
    part: &Id,
    name: &str,
    detail: String,
    targets: Vec<Id>,
    ev: Evidence,
) -> Record {
    Record {
        kind,
        part: Some(part.clone()),
        name: name.to_string(),
        detail: Some(detail),
        targets,
        via: None,
        source: Source::Inferred,
        by: BY.into(),
        evidence: ev,
    }
}

/// What a person said about a question.
enum Told {
    Open,
    Ignore,
    Accept(Option<String>),
}

fn told(dec: &Decisions, key: &str) -> Told {
    match dec.get(key) {
        None => Told::Open,
        Some((Answer::Ignore, _)) => Told::Ignore,
        Some((_, v)) => Told::Accept(v.clone()),
    }
}

/// The triage key for joining two parts, the same whichever way round.
pub fn link_key(a: &Id, b: &Id) -> String {
    let (x, y) = if a <= b { (a, b) } else { (b, a) };
    format!("link:{x}:{y}")
}

/// Ask unless already answered; return the answer. A chosen candidate
/// must be one of `cands`.
fn ask(
    records: &mut Vec<Record>,
    dec: &Decisions,
    key: String,
    part: &Id,
    text: String,
    cands: Vec<Id>,
    ev: Evidence,
) -> Told {
    match told(dec, &key) {
        Told::Open => {
            triage(records, key, part, text, cands, ev);
            Told::Open
        }
        Told::Accept(Some(v)) if !cands.is_empty() => {
            match Id::parse(&v).ok().filter(|v| cands.contains(v)) {
                Some(_) => Told::Accept(Some(v)),
                None => {
                    triage(records, key, part, text, cands, ev);
                    Told::Open
                }
            }
        }
        t => t,
    }
}

fn triage(
    records: &mut Vec<Record>,
    key: String,
    part: &Id,
    text: String,
    cands: Vec<Id>,
    ev: Evidence,
) {
    let mut cands = cands;
    cands.sort();
    cands.dedup();
    records.push(record(RecordKind::Triage, part, &key, text, cands, ev));
}

/// Words in a name, for loose matching: `NEXT_PUBLIC_API_URL` -> `api`.
fn tokens(s: &str) -> BTreeSet<String> {
    const NOISE: &[&str] = &[
        "url", "uri", "name", "id", "arn", "env", "next", "public", "vite", "react", "app",
        "endpoint", "host", "addr", "address", "base", "the", "svc", "service", "prod", "staging",
        "dev", "local", "aws", "gcp", "bucket", "queue", "topic", "table", "db", "store", "tf",
    ];
    s.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| t.len() > 1 && !NOISE.contains(t))
        .map(str::to_string)
        .collect()
}

fn name_tokens(n: &Node) -> BTreeSet<String> {
    let mut t = tokens(n.id.slug());
    t.extend(tokens(&n.name));
    for a in &n.aliases {
        t.extend(tokens(a.slug()));
    }
    for m in &n.members {
        t.extend(tokens(m.rsplit('.').next().unwrap_or(m)));
    }
    t
}

/// Whether two slugs name the same thing: equal, or one is the other with
/// a `prefix-` or `-suffix` (`inkwell-api` / `api`).
fn names_match(a: &str, b: &str) -> bool {
    a == b
        || a.ends_with(&format!("-{b}"))
        || b.ends_with(&format!("-{a}"))
        || a.starts_with(&format!("{b}-"))
        || b.starts_with(&format!("{a}-"))
}

// ── joins ───────────────────────────────────────────────────────────────────

/// A local-only compose part that other sources also declare is real.
fn clear_false_local(g: &mut Graph) {
    for n in &mut g.nodes {
        if is_local(n)
            && bys(n)
                .iter()
                .any(|b| *b != "compose" && !CODE_SOURCES.contains(b))
        {
            n.attrs.remove("scope");
        }
    }
}

/// Join `b` into `a` (or `a` into `b` if `b` ranks better, unless `keep_a`).
#[allow(clippy::too_many_arguments)]
fn join(
    g: &mut Graph,
    records: &mut Vec<Record>,
    a: &Id,
    b: &Id,
    rule: &str,
    conf: u8,
    keep_a: bool,
    dec: &Decisions,
) -> Option<Id> {
    if a == b {
        return None;
    }
    let conf = match told(dec, &link_key(a, b)) {
        Told::Ignore => return None,
        Told::Accept(_) => 100,
        Told::Open => conf,
    };
    let (na, nb) = (node(g, a)?, node(g, b)?);
    if na.attrs.get("runtime_role") != nb.attrs.get("runtime_role")
        && na.attrs.contains_key("runtime_role")
        && nb.attrs.contains_key("runtime_role")
        && conf < 100
    {
        return None;
    }
    let (keep, drop) = if keep_a || (rank(na), &na.id) <= (rank(nb), &nb.id) {
        (a.clone(), b.clone())
    } else {
        (b.clone(), a.clone())
    };
    let di = g.nodes.iter().position(|n| n.id == drop)?;
    let d = g.nodes.remove(di);
    let ev = first_evidence(&d);
    let drop_local = is_local(&d);
    let k = g.nodes.iter_mut().find(|n| n.id == keep)?;
    let keep_local = is_local(k);
    let code_path = |n: &Node| {
        bys(n)
            .iter()
            .any(|b| matches!(*b, "dockerfile" | "manifests" | "compose" | "builds"))
            .then(|| n.path.clone())
            .flatten()
    };
    let path = (rule == "native-host")
        .then(|| k.path.clone())
        .flatten()
        .or_else(|| code_path(k))
        .or(code_path(&d))
        .or(k.path.clone())
        .or(d.path.clone());
    k.path = path;
    k.aliases.push(d.id.clone());
    k.aliases.extend(d.aliases.iter().cloned());
    k.aliases.retain(|x| *x != keep);
    k.stub = k.stub && d.stub;
    k.repo = k.repo.take().or(d.repo.clone());
    k.description = k.description.take().or(d.description.clone());
    k.layer = k.layer.take().or(d.layer.clone());
    k.domain = k.domain.take().or(d.domain.clone());
    k.fingerprint = k.fingerprint.take().or(d.fingerprint.clone());
    for m in &d.members {
        if !k.members.contains(m) {
            k.members.push(m.clone());
        }
    }
    for (key, v) in &d.attrs {
        if key != "scope" {
            k.attrs.entry(key.clone()).or_insert_with(|| v.clone());
        }
    }
    if !keep_local {
        k.attrs.remove("scope");
    }
    for mut p in d.provenance {
        p.confidence = Some(p.confidence.map_or(conf, |c| c.min(conf)));
        k.provenance.push(p);
    }
    // Edges.
    let mut kept: Vec<Edge> = Vec::new();
    for mut e in std::mem::take(&mut g.edges) {
        let from_drop = e.from == drop;
        if from_drop && drop_local && !keep_local && e.kind == EdgeKind::RunsOn {
            continue;
        }
        if from_drop {
            e.from = keep.clone();
        }
        if e.to == drop {
            e.to = keep.clone();
        }
        if e.from == e.to {
            continue;
        }
        push_edge(&mut kept, e);
    }
    g.edges = kept;
    for r in records.iter_mut() {
        if r.part.as_ref() == Some(&drop) {
            r.part = Some(keep.clone());
        }
        for t in &mut r.targets {
            if *t == drop {
                *t = keep.clone();
            }
        }
    }
    records.push(record(
        RecordKind::Link,
        &keep,
        rule,
        format!("{conf}%"),
        vec![drop],
        ev,
    ));
    Some(keep)
}

fn push_edge(edges: &mut Vec<Edge>, e: Edge) {
    match edges.iter_mut().find(|k| k.key() == e.key()) {
        Some(k) => {
            k.provenance.extend(e.provenance);
            if k.label.is_none() {
                k.label = e.label;
            }
            // The first value found for an attribute stands.
            for (key, v) in e.attrs {
                k.attrs.entry(key).or_insert(v);
            }
        }
        None => edges.push(e),
    }
}

fn same_repo(a: &Node, b: &Node) -> bool {
    a.repo == b.repo
}

/// Parts in one repo whose code is the same directory are one part.
fn join_same_path(g: &mut Graph, records: &mut Vec<Record>, dec: &Decisions) {
    loop {
        let mut pair = None;
        'outer: for (i, a) in g.nodes.iter().enumerate() {
            if a.stub || a.id.family() != Family::Svc || a.path.is_none() {
                continue;
            }
            for b in &g.nodes[i + 1..] {
                if !b.stub
                    && b.id.family() == Family::Svc
                    && b.path == a.path
                    && (a.attrs.get("runtime_role") == b.attrs.get("runtime_role")
                        || !a.attrs.contains_key("runtime_role")
                        || !b.attrs.contains_key("runtime_role"))
                    && same_repo(a, b)
                    && a.layer == b.layer
                    && !matches!(told(dec, &link_key(&a.id, &b.id)), Told::Ignore)
                {
                    pair = Some((a.id.clone(), b.id.clone()));
                    break 'outer;
                }
            }
        }
        let Some((a, b)) = pair else { break };
        if join(g, records, &a, &b, "same-source-dir", 95, false, dec).is_none() {
            break;
        }
    }
}

/// A CI job builds a directory and deploys a part: the code there is it.
fn join_deploy_builds(g: &mut Graph, records: &mut Vec<Record>, dec: &Decisions) {
    let pairs: Vec<(Id, String, Option<String>)> = records
        .iter()
        .filter(|r| r.kind == RecordKind::Build)
        .filter_map(|r| Some((r.part.clone()?, r.detail.clone()?, r.evidence.repo.clone())))
        .collect();
    for (deployed, dir, repo) in pairs {
        let Some(d) = g
            .nodes
            .iter()
            .find(|n| n.id == deployed || n.aliases.contains(&deployed))
        else {
            continue;
        };
        let deployed = d.id.clone();
        if d.path.as_deref() == Some(dir.as_str()) {
            continue;
        }
        let target = g
            .nodes
            .iter()
            .find(|n| {
                n.id != deployed
                    && !n.stub
                    && n.id.family() == Family::Svc
                    && n.path.as_deref() == Some(dir.as_str())
                    && (repo.is_none() || n.repo == repo)
            })
            .map(|n| n.id.clone());
        if let Some(t) = target {
            join(g, records, &deployed, &t, "deploy-build", 85, false, dec);
        }
    }
}

/// A workload's image is built from a directory: the part there is it.
fn join_image_builds(g: &mut Graph, records: &mut Vec<Record>, dec: &Decisions) {
    let builds: Vec<(String, String, Option<String>)> = records
        .iter()
        // Builds tied to a deployed part are `deploy-build`'s.
        .filter(|r| r.kind == RecordKind::Build && r.part.is_none())
        .map(|r| {
            (
                r.name.clone(),
                r.detail.clone().unwrap_or_default(),
                r.evidence.repo.clone(),
            )
        })
        .collect();
    if builds.is_empty() {
        return;
    }
    let with_image: Vec<(Id, String, Option<String>)> = g
        .nodes
        .iter()
        .filter(|n| !n.stub && n.id.family() == Family::Svc)
        .filter_map(|n| {
            n.attrs
                .get("image")
                .map(|i| (n.id.clone(), image_name(i), n.repo.clone()))
        })
        .collect();
    for (id, image, repo) in with_image {
        let last = image.rsplit('/').next().unwrap_or(&image).to_string();
        let hits: BTreeSet<&String> = builds
            .iter()
            .filter(|(_, _, r)| r.is_none() || repo.is_none() || *r == repo)
            .filter(|(b, _, _)| *b == image || (!b.contains('/') && *b == last))
            .map(|(_, ctx, _)| ctx)
            .collect();
        let [ctx] = hits.into_iter().collect::<Vec<_>>()[..] else {
            continue;
        };
        let target = g
            .nodes
            .iter()
            .find(|n| {
                n.id != id
                    && !n.stub
                    && n.id.family() == Family::Svc
                    && n.path.as_deref() == Some(ctx.as_str())
                    && (repo.is_none() || n.repo == repo)
            })
            .map(|n| n.id.clone());
        match target {
            Some(t) => {
                join(g, records, &id, &t, "image-build", 90, false, dec);
            }
            None => {
                if let Some(n) = g.nodes.iter_mut().find(|n| n.id == id)
                    && n.path.is_none()
                {
                    n.path = Some(ctx.clone());
                }
            }
        }
    }
}

fn kind_compatible(a: Kind, b: Kind) -> bool {
    a == b || (runtime(a) && runtime(b) && a != Kind::Entry && b != Kind::Entry)
}

/// A Backstage entry describes a part some other source defines.
fn join_catalog(g: &mut Graph, records: &mut Vec<Record>, dec: &Decisions) {
    let catalog: Vec<Id> = g
        .nodes
        .iter()
        .filter(|n| is_catalog(n) && !n.stub && bys(n).iter().all(|b| *b == "importers"))
        .map(|n| n.id.clone())
        .collect();
    for c in catalog {
        let Some(cn) = node(g, &c) else { continue };
        let cands: Vec<&Node> = g
            .nodes
            .iter()
            .filter(|n| {
                n.id != c
                    && !n.stub
                    && !is_catalog(n)
                    && !is_local(n)
                    && n.layer.is_none()
                    && same_repo(n, cn)
                    && n.id.family() == cn.id.family()
                    && kind_compatible(n.kind, cn.kind)
            })
            .collect();
        let named: Vec<&&Node> = cands
            .iter()
            .filter(|n| {
                names_match(n.id.slug(), cn.id.slug())
                    || n.path
                        .as_deref()
                        .and_then(|p| p.rsplit('/').next())
                        .is_some_and(|d| !d.is_empty() && d == cn.id.slug())
            })
            .collect();
        let (target, rule, conf) = match (named.as_slice(), cands.as_slice()) {
            ([one], _) => (one.id.clone(), "catalog-name", 85),
            ([], [one]) => (one.id.clone(), "catalog-only", 65),
            ([], []) => continue,
            _ => {
                let ev = first_evidence(cn);
                let ids: Vec<Id> = cands.iter().map(|n| n.id.clone()).collect();
                match ask(
                    records,
                    dec,
                    format!("catalog:{c}"),
                    &c,
                    format!("Which part is the catalog entry `{c}`?"),
                    ids,
                    ev,
                ) {
                    Told::Accept(Some(v)) => (Id::parse(&v).expect("checked"), "triage", 100),
                    _ => continue,
                }
            }
        };
        join(g, records, &c, &target, rule, conf, true, dec);
    }
}

/// A deployed runtime with no code path and a code unit with its name.
fn join_deploy_names(g: &mut Graph, records: &mut Vec<Record>, dec: &Decisions) {
    let deployed: Vec<Id> = g
        .nodes
        .iter()
        .filter(|n| !n.stub && n.path.is_none() && runtime(n.kind) && is_deployed(n))
        .map(|n| n.id.clone())
        .collect();
    for d in deployed {
        let Some(dn) = node(g, &d) else { continue };
        let units: Vec<Id> = g
            .nodes
            .iter()
            .filter(|n| is_unit(n) && runtime(n.kind) && same_repo(n, dn))
            .filter(|n| {
                let dir = n
                    .path
                    .as_deref()
                    .and_then(|p| p.rsplit('/').next())
                    .unwrap_or("");
                (!dir.is_empty() && names_match(dir, dn.id.slug()))
                    || names_match(n.id.slug(), dn.id.slug())
            })
            .map(|n| n.id.clone())
            .collect();
        match units.as_slice() {
            [one] => {
                join(g, records, &d, one, "deploy-name", 70, true, dec);
            }
            [] => {}
            _ => {
                let ev = first_evidence(dn);
                if let Told::Accept(Some(v)) = ask(
                    records,
                    dec,
                    format!("code:{d}"),
                    &d,
                    format!("Which code does `{d}` run?"),
                    units,
                    ev,
                ) {
                    let t = Id::parse(&v).expect("checked");
                    join(g, records, &d, &t, "triage", 100, true, dec);
                }
            }
        }
    }
}

/// The technology a store is, when known: `postgres`, `redis`, `sqs`...
fn technology(n: &Node) -> Option<String> {
    if let Some(t) = n.attrs.get("technology") {
        return Some(t.to_ascii_lowercase());
    }
    if let Some(i) = n.attrs.get("image") {
        let base = image_name(i);
        let base = base.rsplit('/').next().unwrap_or(&base).to_string();
        return Some(base);
    }
    const BY_MEMBER: &[(&str, &str)] = &[
        ("aws_db_instance", "postgres"),
        ("aws_rds_cluster", "postgres"),
        ("google_sql_database_instance", "postgres"),
        ("aws_elasticache", "redis"),
        ("google_redis_instance", "redis"),
        ("aws_s3_bucket", "s3"),
        ("google_storage_bucket", "gcs"),
        ("aws_sqs_queue", "sqs"),
        ("aws_sns_topic", "sns"),
        ("google_pubsub_topic", "pubsub"),
        ("aws_msk_cluster", "kafka"),
        ("aws_dynamodb_table", "dynamodb"),
    ];
    for m in &n.members {
        if let Some((_, t)) = BY_MEMBER.iter().find(|(p, _)| m.starts_with(p)) {
            return Some(t.to_string());
        }
    }
    None
}

/// Whether code using `tech` can be talking to `n`.
fn tech_compatible(tech: &str, n: &Node) -> bool {
    let Some(t) = technology(n) else {
        return true;
    };
    let ok: &[&str] = match tech {
        "sql" => &[
            "postgres",
            "postgresql",
            "postgis",
            "timescaledb",
            "mysql",
            "mariadb",
            "cockroach",
            "cockroachdb",
            "sqlite",
            "mssql",
            "neon",
            "supabase-postgres",
            "supabase",
        ],
        "supabase-db" => &["postgres", "supabase", "supabase-postgres"],
        "redis" => &["redis", "valkey", "keydb", "dragonfly"],
        "s3" => &["s3", "minio"],
        "gcs" => &["gcs"],
        "supabase-storage" => &["supabase"],
        "cloud-tasks" => &["cloud-tasks"],
        "sqs" => &["sqs", "elasticmq"],
        "nats" => &["nats"],
        "kafka" => &["kafka", "redpanda", "cp-kafka"],
        "pubsub" => &["pubsub"],
        "rabbitmq" => &["rabbitmq"],
        _ => return true,
    };
    ok.contains(&t.as_str())
}

/// Which store kinds a technology addresses.
fn store_kinds(tech: &str) -> &'static [Kind] {
    match tech {
        "sql" | "supabase-db" => &[Kind::Datastore],
        "redis" => &[Kind::Cache, Kind::Datastore],
        "s3" | "gcs" | "supabase-storage" => &[Kind::ObjectStorage],
        "cloud-tasks" | "sqs" | "nats" | "kafka" | "pubsub" | "rabbitmq" => &[Kind::Queue],
        _ => &[],
    }
}

/// A local compose store is a stand-in for the deployed store like it.
fn join_local_stand_ins(g: &mut Graph, records: &mut Vec<Record>, dec: &Decisions) {
    let locals: Vec<Id> = g
        .nodes
        .iter()
        .filter(|n| is_local(n) && n.id.family() == Family::Store)
        .map(|n| n.id.clone())
        .collect();
    for l in locals {
        let Some(ln) = node(g, &l) else { continue };
        let tech = technology(ln);
        let cands: Vec<&Node> = g
            .nodes
            .iter()
            .filter(|n| {
                n.id != l
                    && !n.stub
                    && !is_local(n)
                    && n.kind == ln.kind
                    && n.layer.is_none()
                    && match (&tech, technology(n)) {
                        (Some(a), Some(b)) => a == &b || tech_compatible(&sql_of(a), n),
                        _ => true,
                    }
            })
            .collect();
        let named: Vec<&&Node> = cands
            .iter()
            .filter(|n| names_match(n.id.slug(), ln.id.slug()))
            .collect();
        let target = match (named.as_slice(), cands.as_slice()) {
            ([one], _) => one.id.clone(),
            ([], [one]) => one.id.clone(),
            ([], []) => continue,
            _ => {
                let ev = first_evidence(ln);
                let ids = cands.iter().map(|n| n.id.clone()).collect();
                match ask(
                    records,
                    dec,
                    format!("stand-in:{l}"),
                    &l,
                    format!("Which deployed store does the local `{l}` stand in for?"),
                    ids,
                    ev,
                ) {
                    Told::Accept(Some(v)) => Id::parse(&v).expect("checked"),
                    _ => continue,
                }
            }
        };
        join(g, records, &target, &l, "local-stand-in", 75, true, dec);
    }
}

/// The access technology a store technology serves (`postgres` -> `sql`).
fn sql_of(t: &str) -> String {
    match t {
        "postgres" | "postgresql" | "mysql" | "mariadb" | "postgis" => "sql".into(),
        other => other.to_string(),
    }
}

/// Classify the evidence for a product's inclusion. Configuration can
/// establish intent, but does not certify that a deployment succeeded.
fn classify_scope(g: &mut Graph, records: &mut Vec<Record>, dec: &Decisions) {
    for n in &mut g.nodes {
        if !runtime(n.kind) || n.stub {
            continue;
        }
        let path = n.path.as_deref();
        let components = path.unwrap_or_default().split('/').collect::<Vec<_>>();
        let ships = n.attrs.get("ships_as").map(|s| s.as_str());
        let installed = ships.is_some_and(|s| {
            s.split(',')
                .any(|x| matches!(x, "cli" | "desktop" | "extension" | "mobile"))
        });
        let release = g.edges.iter().any(|e| {
            e.from == n.id
                && e.kind == EdgeKind::ShipsTo
                && e.to.as_str() != "channel:container-registry"
        });
        let hosted = g.edges.iter().any(|e| {
            (e.from == n.id && e.kind == EdgeKind::RunsOn)
                || (e.to == n.id && e.kind == EdgeKind::DeploysTo)
        });
        let build = records.iter().find(|r| {
            r.kind == RecordKind::Build
                && path.is_some()
                && r.detail.as_deref() == path
                && r.evidence.repo == n.repo
        });
        let scope = if components.iter().any(|x| {
            matches!(
                *x,
                "lab" | "labs" | "benches" | "benchmarks" | "experiments" | "prototypes"
            )
        }) {
            "lab"
        } else if components
            .iter()
            .any(|x| matches!(*x, "test" | "tests" | "__tests__" | "e2e" | "mocks"))
        {
            "test"
        } else if release {
            "release"
        } else if let Some(b) = build
            && !hosted
            && !installed
        {
            n.provenance
                .push(prov(std::slice::from_ref(&b.evidence), 75));
            "build-only"
        } else if installed && !hosted {
            "local"
        } else if ships.is_some() && !hosted {
            "unknown"
        } else {
            continue;
        };
        let key = format!("scope:{}", n.id);
        let scope = if matches!(scope, "lab" | "test" | "build-only") {
            match ask(
                records,
                dec,
                key,
                &n.id,
                format!(
                    "Is `{}` part of the product? Its evidence suggests {scope}. Accept to include as a product.",
                    n.id
                ),
                vec![],
                first_evidence(n),
            ) {
                Told::Accept(_) => "product",
                _ => scope,
            }
        } else {
            scope
        };
        n.attrs.insert("scope".into(), scope);
    }
}

/// In a repo that deploys some code units, a unit nothing deploys is not a
/// product part (a load generator, a retired service).
fn drop_undeployed(
    g: &mut Graph,
    records: &mut Vec<Record>,
    report: &mut LinkReport,
    dec: &Decisions,
) {
    let repos_deploying: BTreeSet<Option<String>> = g
        .nodes
        .iter()
        .filter(|n| runtime(n.kind) && is_deployed(n) && n.path.is_some())
        .map(|n| n.repo.clone())
        .collect();
    let gone: Vec<Id> = g
        .nodes
        .iter()
        .filter(|n| !n.stub && runtime(n.kind) && is_unit(n) && repos_deploying.contains(&n.repo))
        .filter(|n| {
            !g.edges
                .iter()
                .any(|e| e.to == n.id && e.kind == EdgeKind::DeploysTo)
        })
        .map(|n| n.id.clone())
        .collect();
    for id in gone {
        let key = format!("undeployed:{id}");
        // Accepted: a person says it is part of the product after all.
        if matches!(told(dec, &key), Told::Accept(_)) {
            continue;
        }
        let Some(i) = g.nodes.iter().position(|n| n.id == id) else {
            continue;
        };
        let n = g.nodes.remove(i);
        g.edges.retain(|e| e.from != id && e.to != id);
        let why = format!(
            "`{}` ({}) is built but nothing deploys it",
            id,
            n.path.as_deref().unwrap_or("")
        );
        ask(
            records,
            dec,
            key,
            &id,
            format!(
                "{why}: confirm it is not part of the product (ignore = not a part; accept = keep it)"
            ),
            Vec::new(),
            first_evidence(&n),
        );
        records.retain(|r| r.kind != RecordKind::Access || r.part.as_ref() != Some(&id));
        report.dropped.push((id, why));
    }
}

// ── edges ───────────────────────────────────────────────────────────────────

fn under(file: &str, dir: &str) -> bool {
    dir.is_empty() || file == dir || file.starts_with(&format!("{dir}/"))
}

/// The deepest runtime whose code path holds `file` in `repo`.
fn owner_of(g: &Graph, file: &str, repo: Option<&str>) -> Option<Id> {
    g.nodes
        .iter()
        .filter(|n| !n.stub && runtime(n.kind) && n.kind != Kind::Entry)
        .filter(|n| repo.is_none() || n.repo.as_deref() == repo || n.repo.is_none())
        .filter_map(|n| {
            n.path
                .as_deref()
                .filter(|p| under(file, p))
                .map(|p| (p.len(), n))
        })
        .max_by_key(|(l, n)| (*l, std::cmp::Reverse(n.id.clone())))
        .map(|(_, n)| n.id.clone())
}

fn code_only(e: &Edge) -> bool {
    !e.provenance.is_empty()
        && e.provenance.iter().all(|p| {
            p.source == Source::Inferred
                && p.by.as_deref().is_some_and(|b| CODE_SOURCES.contains(&b))
        })
}

/// Code-derived edges and access records belong to the part whose code
/// holds their evidence.
fn reattribute(g: &mut Graph, records: &mut [Record]) {
    let mut out: Vec<Edge> = Vec::new();
    for e in std::mem::take(&mut g.edges) {
        let from_runtime = node(g, &e.from).is_some_and(|n| runtime(n.kind));
        if !from_runtime || !code_only(&e) {
            push_edge(&mut out, e);
            continue;
        }
        // Split the evidence by owner.
        let mut by_owner: BTreeMap<Id, Vec<Provenance>> = BTreeMap::new();
        for p in &e.provenance {
            for ev in &p.evidence {
                let owner = owner_of(g, &ev.file, ev.repo.as_deref()).unwrap_or(e.from.clone());
                let mut q = p.clone();
                q.evidence = vec![ev.clone()];
                by_owner.entry(owner).or_default().push(q);
            }
        }
        for (owner, prov) in by_owner {
            if owner == e.to {
                continue;
            }
            let mut x = e.clone();
            x.from = owner;
            x.provenance = prov;
            push_edge(&mut out, x);
        }
    }
    g.edges = out;
    for r in records.iter_mut() {
        // A POST contract was paired across two explicit code units.
        // A missing unit (for example an unshipped testing tool) cannot
        // establish a request from its enclosing app or root container.
        if !matches!(r.kind, RecordKind::Access) || r.detail.as_deref() == Some("http-post") {
            continue;
        }
        if let Some(o) = owner_of(g, &r.evidence.file, r.evidence.repo.as_deref()) {
            r.part = Some(o);
        }
    }
}

fn edge_kind(verb: &str) -> Option<EdgeKind> {
    Some(match verb {
        "reads" => EdgeKind::Reads,
        "writes" => EdgeKind::Writes,
        "publishes" => EdgeKind::Publishes,
        "consumes" => EdgeKind::Consumes,
        "calls" => EdgeKind::Calls,
        _ => return None,
    })
}

/// IDs a part's config wires it to: Terraform `wired`, Kubernetes
/// `addresses`, compose `depends_on`, and parts whose `wired` names it.
fn wiring(g: &Graph, u: &Node) -> (BTreeSet<Id>, BTreeMap<String, Id>) {
    let mut wired = BTreeSet::new();
    let mut addresses = BTreeMap::new();
    if let Some(w) = u.attrs.get("wired") {
        wired.extend(w.split(',').filter_map(|s| resolve(g, s.trim())));
    }
    if let Some(d) = u.attrs.get("depends_on") {
        wired.extend(d.split(',').filter_map(|s| resolve(g, s.trim())));
    }
    if let Some(a) = u.attrs.get("addresses") {
        for pair in a.split(',') {
            if let Some((var, id)) = pair.split_once('=')
                && let Some(t) = resolve(g, id.trim())
            {
                wired.insert(t.clone());
                addresses.insert(var.trim().to_string(), t);
            }
        }
    }
    let me: Vec<String> = std::iter::once(u.id.to_string())
        .chain(u.aliases.iter().map(Id::to_string))
        .collect();
    for n in &g.nodes {
        if let Some(w) = n.attrs.get("wired")
            && w.split(',').any(|s| me.iter().any(|m| m == s.trim()))
        {
            wired.insert(n.id.clone());
        }
    }
    (wired, addresses)
}

/// `NEXT_PUBLIC_API_URL` -> `api`.
fn url_stem(var: &str) -> String {
    let mut v = var.to_ascii_uppercase();
    for p in [
        "NEXT_PUBLIC_",
        "VITE_",
        "REACT_APP_",
        "EXPO_PUBLIC_",
        "PUBLIC_",
        "NUXT_PUBLIC_",
    ] {
        if let Some(r) = v.strip_prefix(p) {
            v = r.to_string();
        }
    }
    for s in [
        "_BASE_URL",
        "_URL",
        "_URI",
        "_ENDPOINT",
        "_HOST",
        "_ADDR",
        "_ADDRESS",
        "_SERVICE",
    ] {
        if let Some(r) = v.strip_suffix(s) {
            v = r.to_string();
            break;
        }
    }
    v.to_ascii_lowercase().replace('_', "-")
}

/// Unknown SDKs a person accepted as external services (`external:*`
/// questions): the part calls them. The answer's value names the service;
/// without one, the package name does.
fn accept_externals(g: &mut Graph, records: &[Record], dec: &Decisions) {
    for r in records
        .iter()
        .filter(|r| r.kind == RecordKind::Triage && r.name.starts_with("external:"))
    {
        let (Told::Accept(value), Some(part)) = (told(dec, &r.name), &r.part) else {
            continue;
        };
        if node(g, part).is_none() {
            continue;
        }
        let pkg = r.name.rsplit(':').next().unwrap_or_default();
        let name = value.unwrap_or_else(|| {
            pkg.trim_start_matches('@')
                .replace('/', "-")
                .trim_end_matches("-sdk")
                .trim_end_matches("-client")
                .to_string()
        });
        let Some(ext) = Id::from_name(Family::Ext, &name) else {
            continue;
        };
        let curated = Provenance {
            source: Source::Curated,
            by: Some("triage".into()),
            evidence: vec![r.evidence.clone()],
            confidence: None,
        };
        if node(g, &ext).is_none() {
            let mut n = Node::new(ext.clone(), Kind::External, &name);
            n.provenance.push(curated.clone());
            g.nodes.push(n);
        }
        let mut e = Edge::new(part.clone(), EdgeKind::Calls, ext);
        e.provenance.push(curated);
        push_edge(&mut g.edges, e);
    }
}

/// `(from, kind, to, confidence, label, evidence)` for an edge to add.
type NewEdge = (Id, EdgeKind, Id, u8, Option<String>, Vec<Evidence>);

/// One access fact, grouped across files.
struct Want {
    verb: String,
    tech: String,
    via: Option<String>,
    evidence: Vec<Evidence>,
}

/// A local request has to agree with a handler in the same repository.
/// Native bindings are two sites in one product, never a network self-loop.
fn infer_transports(g: &mut Graph, records: &mut Vec<Record>, dec: &Decisions) {
    let calls = records
        .iter()
        .filter(|r| {
            r.kind == RecordKind::Access
                && matches!(
                    r.detail.as_deref(),
                    Some("grpc" | "loopback-http" | "tauri" | "http-post")
                )
        })
        .cloned()
        .collect::<Vec<_>>();
    for r in calls {
        let (Some(from), Some(proto), Some(via)) =
            (r.part.as_ref(), r.detail.as_deref(), r.via.as_deref())
        else {
            continue;
        };
        let Some(caller) = node(g, from) else {
            continue;
        };
        if proto == "http-post" && (caller.stub || !runtime(caller.kind)) {
            continue;
        }
        let name = format!("{proto} {via}");
        let mut handlers: BTreeMap<Id, Vec<Evidence>> = BTreeMap::new();
        for handler in records.iter().filter(|h| {
            h.kind == RecordKind::EntryPoint && h.name == name && h.evidence.repo == r.evidence.repo
        }) {
            let Some(id) = handler.part.as_ref().and_then(|id| resolve(g, id.as_str())) else {
                continue;
            };
            if (proto == "tauri") != (id == *from)
                || !node(g, &id).is_some_and(|n| !n.stub && runtime(n.kind))
            {
                continue;
            }
            handlers
                .entry(id)
                .or_default()
                .push(handler.evidence.clone());
        }
        let ids = handlers.keys().cloned().collect::<Vec<_>>();
        let (to, conf) = match ids.as_slice() {
            [one] if proto == "http-post" => (one.clone(), 75),
            _ if proto == "http-post" => continue,
            [one] => (one.clone(), 85),
            _ => {
                let msg = if ids.is_empty() {
                    format!("No matching {proto} handler for {from}")
                } else {
                    format!("Which {proto} handler receives calls from {from}?")
                };
                let Told::Accept(Some(s)) = ask(
                    records,
                    dec,
                    format!("calls:{from}:{proto}:{via}"),
                    from,
                    msg,
                    ids,
                    r.evidence.clone(),
                ) else {
                    continue;
                };
                let Some(id) = Id::parse(&s).ok().filter(|id| handlers.contains_key(id)) else {
                    continue;
                };
                (id, 100)
            }
        };
        let mut evidence = handlers.remove(&to).unwrap_or_default();
        evidence.push(r.evidence);
        if proto == "tauri" {
            if caller.attrs.contains_key("native_host")
                && let Some(n) = g.nodes.iter_mut().find(|n| n.id == to)
            {
                n.attrs.insert("adapter".into(), "Tauri in-process");
                n.provenance.push(prov(&evidence, conf));
            }
            continue;
        }
        let mut e = Edge::new(from.clone(), EdgeKind::Calls, to);
        if proto == "http-post" {
            e.attrs.insert("protocol".into(), "HTTP POST");
            e.attrs.insert("basis".into(), "request");
            e.attrs
                .insert("condition".into(), "client points to this handler");
        } else {
            e.attrs.insert("protocol".into(), proto);
            e.attrs
                .insert("condition".into(), "local service available");
        }
        e.provenance.push(prov(&evidence, conf));
        push_edge(&mut g.edges, e);
    }
}

fn infer_access(g: &mut Graph, records: &mut Vec<Record>, dec: &Decisions) {
    let mut wants: BTreeMap<(Id, String, String, Option<String>), Vec<Evidence>> = BTreeMap::new();
    for r in records.iter().filter(|r| r.kind == RecordKind::Access) {
        let (Some(part), Some(tech)) = (&r.part, &r.detail) else {
            continue;
        };
        if node(g, part).is_none() {
            continue;
        }
        wants
            .entry((part.clone(), r.name.clone(), tech.clone(), r.via.clone()))
            .or_default()
            .push(r.evidence.clone());
    }
    let mut new_edges: Vec<NewEdge> = Vec::new();
    let mut new_nodes: Vec<Node> = Vec::new();
    for ((part, verb, tech, via), evidence) in wants {
        let w = Want {
            verb,
            tech,
            via,
            evidence,
        };
        let Some(u) = node(g, &part) else { continue };
        if w.verb == "receives" {
            let ext = Id::from_name(Family::Ext, &w.tech).expect("vendor id");
            if node(g, &ext).is_none() && !new_nodes.iter().any(|n| n.id == ext) {
                let mut n = Node::new(ext.clone(), Kind::External, &w.tech);
                n.provenance.push(prov(&w.evidence, 85));
                new_nodes.push(n);
            }
            new_edges.push((
                ext,
                EdgeKind::Calls,
                part.clone(),
                85,
                Some("webhook".into()),
                w.evidence,
            ));
            continue;
        }
        let Some(kind) = edge_kind(&w.verb) else {
            continue;
        };
        match w.tech.as_str() {
            "sqlite" | "sqlite-index" => {
                let index = w.tech == "sqlite-index";
                let Some(id) = Id::from_name(Family::Store, &format!("{}-{}", part.slug(), w.tech))
                else {
                    continue;
                };
                if node(g, &id).is_none() && !new_nodes.iter().any(|n| n.id == id) {
                    let mut n = Node::new(
                        id.clone(),
                        Kind::Datastore,
                        format!(
                            "{} {}",
                            u.name,
                            if index { "search index" } else { "SQLite" }
                        ),
                    );
                    n.repo = u.repo.clone();
                    n.provenance.push(prov(&w.evidence, 85));
                    n.attrs.insert("technology".into(), "sqlite");
                    n.attrs.insert(
                        "storage".into(),
                        if index {
                            "derived index"
                        } else {
                            "device records"
                        },
                    );
                    n.attrs.insert("owner".into(), part.to_string());
                    n.attrs.insert("persistence".into(), "device");
                    new_nodes.push(n);
                }
                new_edges.push((part.clone(), kind, id, 85, w.via, w.evidence));
            }
            "function" => {
                let Some(name) = &w.via else { continue };
                let hit: Vec<&Node> = g
                    .nodes
                    .iter()
                    .filter(|n| {
                        n.id != part
                            && runtime(n.kind)
                            && (n.id.slug() == name || n.aliases.iter().any(|a| a.slug() == name))
                    })
                    .collect();
                if let [t] = hit.as_slice() {
                    new_edges.push((part.clone(), kind, t.id.clone(), 85, None, w.evidence));
                }
            }
            "grpc" | "loopback-http" | "tauri" | "http-post" => continue,
            "http" | "websocket" => {
                let Some(var) = &w.via else { continue };
                let stem = url_stem(var);
                if stem.is_empty() {
                    continue;
                }
                let mut hit: Vec<&Node> = g
                    .nodes
                    .iter()
                    .filter(|n| {
                        n.id != part
                            && !n.stub
                            && runtime(n.kind)
                            && n.kind != Kind::Entry
                            && (names_match(n.id.slug(), &stem)
                                || n.aliases.iter().any(|a| names_match(a.slug(), &stem)))
                    })
                    .collect();
                // `MAIL_URL` names the default service, `MAIL_SYNC_URL` the
                // explicit role. Leave unrelated prefix matches for triage.
                if let Some(exe) = hit
                    .iter()
                    .find(|n| n.attrs.contains_key("executable") && n.id.slug() == stem)
                    .and_then(|n| n.attrs.text("executable"))
                {
                    hit.retain(|n| n.id.slug() == stem || n.attrs.text("executable") != Some(exe));
                }
                match hit.as_slice() {
                    [t] => new_edges.push((
                        part.clone(),
                        kind,
                        t.id.clone(),
                        75,
                        Some(format!("{} via {var}", w.tech)),
                        w.evidence,
                    )),
                    [] => {}
                    many => {
                        let ids = many.iter().map(|n| n.id.clone()).collect();
                        let ev = w.evidence[0].clone();
                        if let Told::Accept(Some(v)) = ask(
                            records,
                            dec,
                            format!("calls:{part}:{var}"),
                            &part,
                            format!("Which part does `{part}` call through `{var}`?"),
                            ids,
                            ev,
                        ) {
                            let t = Id::parse(&v).expect("checked");
                            new_edges.push((part.clone(), kind, t, 100, None, w.evidence));
                        }
                    }
                }
            }
            tech if store_kinds(tech).is_empty() => {
                // A vendor or managed service by ID (`supabase-auth`).
                if let Some(t) = g
                    .nodes
                    .iter()
                    .find(|n| n.id.family() == Family::Ext && n.id.slug() == tech)
                {
                    new_edges.push((part.clone(), kind, t.id.clone(), 80, None, w.evidence));
                }
            }
            tech => {
                let kinds = store_kinds(tech);
                let cands: Vec<&Node> = g
                    .nodes
                    .iter()
                    .filter(|n| {
                        kinds.contains(&n.kind)
                            && n.layer.is_none()
                            && n.attrs.text("persistence") != Some("device")
                            && !g
                                .nodes
                                .iter()
                                .any(|child| child.attrs.text("backing") == Some(n.id.as_str()))
                            && tech_compatible(tech, n)
                            && n.id != part
                    })
                    .collect();
                let live: Vec<&Node> = cands.iter().copied().filter(|n| !is_local(n)).collect();
                let cands = if live.is_empty() { cands } else { live };
                let (wired, addresses) = wiring(g, u);
                let pick = choose(u, &w, &cands, &wired, &addresses);
                match pick {
                    Pick::One(t, conf) => new_edges.push((
                        part.clone(),
                        kind,
                        t,
                        conf,
                        w.via.filter(|v| matches!(v.as_str(), "outbox" | "pending")),
                        w.evidence,
                    )),
                    Pick::None => {}
                    Pick::Many(ids) => {
                        let ev = w.evidence[0].clone();
                        if let Told::Accept(Some(v)) = ask(
                            records,
                            dec,
                            format!(
                                "{}:{part}:{tech}:{}",
                                w.verb,
                                w.via.clone().unwrap_or_default()
                            ),
                            &part,
                            format!(
                                "Which store does `{part}` {} ({tech}{})?",
                                w.verb.trim_end_matches('s'),
                                w.via
                                    .as_deref()
                                    .map(|v| format!(", {v}"))
                                    .unwrap_or_default()
                            ),
                            ids,
                            ev,
                        ) {
                            let t = Id::parse(&v).expect("checked");
                            new_edges.push((part.clone(), kind, t, 100, None, w.evidence));
                        }
                    }
                }
            }
        }
    }
    g.nodes.extend(new_nodes);
    for (from, kind, to, conf, label, evidence) in new_edges {
        let mut e = Edge::new(from, kind, to);
        if let Some(protocol) = label
            .as_deref()
            .and_then(|s| s.split_once(" via ").map(|(p, _)| p))
        {
            e.attrs.insert("protocol".into(), protocol);
            e.attrs.insert("condition".into(), "endpoint configured");
        }
        if (e.from.family() == Family::Ext || e.to.family() == Family::Ext)
            && e.kind == EdgeKind::Calls
        {
            let vendor = if e.from.family() == Family::Ext {
                &e.from
            } else {
                &e.to
            };
            if let Some(category) = node(g, vendor).and_then(|n| n.attrs.get("category")) {
                e.attrs.insert("purpose".into(), category.clone());
            }
            let basis = if label.as_deref() == Some("webhook") {
                "webhook"
            } else {
                "request"
            };
            e.attrs.insert("basis".into(), basis);
            if let Some(existing) = g.edges.iter_mut().find(|a| a.key() == e.key()) {
                existing.attrs.insert("basis".into(), basis);
                if existing.label.as_deref() == Some("declared dependency; no import found") {
                    existing.label = None;
                }
            }
        }
        e.label = label;
        e.provenance.push(prov(&evidence, conf));
        push_edge(&mut g.edges, e);
    }
}

/// The linker's claim; at confidence 100 it is a person's triage answer.
fn prov(evidence: &[Evidence], conf: u8) -> Provenance {
    let mut ev = evidence.to_vec();
    ev.sort();
    ev.dedup();
    if conf >= 100 {
        return Provenance {
            source: Source::Curated,
            by: Some("triage".into()),
            evidence: ev,
            confidence: None,
        };
    }
    Provenance {
        source: Source::Inferred,
        by: Some(BY.into()),
        evidence: ev,
        confidence: Some(conf),
    }
}

enum Pick {
    One(Id, u8),
    Many(Vec<Id>),
    None,
}

fn choose(
    u: &Node,
    w: &Want,
    cands: &[&Node],
    wired: &BTreeSet<Id>,
    addresses: &BTreeMap<String, Id>,
) -> Pick {
    if cands.is_empty() {
        return Pick::None;
    }
    let ids = |v: &[&Node]| v.iter().map(|n| n.id.clone()).collect::<Vec<_>>();
    // The env var the code names, among the part's addresses.
    if let Some(v) = &w.via
        && let Some(t) = addresses.get(v)
        && cands.iter().any(|n| &n.id == t)
    {
        return Pick::One(t.clone(), 95);
    }
    let by_name = |pool: &[&Node]| -> Vec<Id> {
        let Some(v) = &w.via else { return Vec::new() };
        let want = tokens(v);
        if want.is_empty() {
            return Vec::new();
        }
        let scored: Vec<(usize, &Node)> = pool
            .iter()
            .map(|n| (name_tokens(n).intersection(&want).count(), *n))
            .filter(|(s, _)| *s > 0)
            .collect();
        let best = scored.iter().map(|(s, _)| *s).max().unwrap_or(0);
        scored
            .into_iter()
            .filter(|(s, _)| *s == best)
            .map(|(_, n)| n.id.clone())
            .collect()
    };
    let wired_c: Vec<&Node> = cands
        .iter()
        .copied()
        .filter(|n| wired.contains(&n.id))
        .collect();
    match wired_c.as_slice() {
        [one] => return Pick::One(one.id.clone(), 90),
        [] => {}
        many => {
            return match by_name(many).as_slice() {
                [one] => Pick::One(one.clone(), 90),
                _ => Pick::Many(ids(many)),
            };
        }
    }
    if let [one] = by_name(cands).as_slice() {
        return Pick::One(one.clone(), 80);
    }
    let same_repo: Vec<&Node> = cands.iter().copied().filter(|n| n.repo == u.repo).collect();
    match (same_repo.as_slice(), cands) {
        ([one], _) => Pick::One(one.id.clone(), 65),
        (_, [one]) => Pick::One(one.id.clone(), 60),
        _ => Pick::Many(ids(cands)),
    }
}

const MANIFESTS: &[&str] = &[
    "package.json",
    "pyproject.toml",
    "go.mod",
    "Cargo.toml",
    "requirements.txt",
];

/// A part that only checks a vendor's webhook signatures is called by the
/// vendor; it does not call it.
fn reverse_webhook_calls(g: &mut Graph, records: &[Record]) {
    let mut hooks: BTreeMap<(Id, Id), BTreeSet<String>> = BTreeMap::new();
    for r in records
        .iter()
        .filter(|r| r.kind == RecordKind::Access && r.name == "receives")
    {
        let (Some(p), Some(v)) = (&r.part, &r.detail) else {
            continue;
        };
        let Some(ext) = Id::from_name(Family::Ext, v) else {
            continue;
        };
        hooks
            .entry((p.clone(), ext))
            .or_default()
            .insert(r.evidence.file.clone());
    }
    g.edges.retain(|e| {
        if e.kind != EdgeKind::Calls || e.attrs.text("basis") == Some("request") {
            return true;
        }
        let Some(files) = hooks.get(&(e.from.clone(), e.to.clone())) else {
            return true;
        };
        let code: Vec<&str> = e
            .provenance
            .iter()
            .flat_map(|p| p.evidence.iter())
            .map(|ev| ev.file.as_str())
            .filter(|f| {
                let name = f.rsplit('/').next().unwrap_or(f);
                !MANIFESTS.contains(&name) && !name.starts_with("requirements")
            })
            .collect();
        code.is_empty() || !code.iter().all(|f| files.contains(*f))
    });
}

/// An entry (CDN, load balancer, gateway) its config wires to a part sends
/// traffic there: it calls services and reads storage.
fn route_entries(g: &mut Graph) {
    let mut add = Vec::new();
    for n in g.nodes.iter().filter(|n| n.kind == Kind::Entry) {
        let (wired, _) = wiring(g, n);
        for t in wired {
            let Some(tn) = node(g, &t) else { continue };
            let kind = match tn.kind {
                k if runtime(k) && k != Kind::Entry => EdgeKind::Calls,
                Kind::ObjectStorage => EdgeKind::Reads,
                _ => continue,
            };
            let mut e = Edge::new(n.id.clone(), kind, t.clone());
            let ev = vec![first_evidence(n)];
            e.provenance.push(prov(&ev, 80));
            e.label = Some("routes".into());
            add.push(e);
        }
    }
    for e in add {
        push_edge(&mut g.edges, e);
    }
}

/// With no actor in the graph, someone uses each public entry: frontends
/// no entry fronts, and entries that are not schedules.
fn add_actor(g: &mut Graph) {
    if g.nodes.iter().any(|n| n.kind == Kind::Actor) {
        return;
    }
    let schedule = |n: &Node| {
        n.attrs.contains_key("schedule")
            || n.id.slug().contains("cron")
            || n.attrs.get("k8s_kind").is_some_and(|k| k == "CronJob")
    };
    let fronted: BTreeSet<&Id> = g
        .edges
        .iter()
        .filter(|e| e.kind == EdgeKind::Calls)
        .filter(|e| node(g, &e.from).is_some_and(|n| n.kind == Kind::Entry && !schedule(n)))
        .map(|e| &e.to)
        .collect();
    let targets: Vec<(Id, Evidence)> = g
        .nodes
        .iter()
        .filter(|n| !n.stub && !is_local(n) && n.layer.is_none())
        .filter(|n| {
            !n.attrs
                .get("scope")
                .is_some_and(|s| matches!(s.as_str(), "lab" | "test" | "build-only"))
        })
        .filter(|n| {
            (n.kind == Kind::Frontend && !fronted.contains(&n.id))
                || (n.kind == Kind::Entry && !schedule(n))
        })
        .map(|n| (n.id.clone(), first_evidence(n)))
        .collect();
    if targets.is_empty() {
        return;
    }
    let user = Id::from_name(Family::Actor, "user").expect("ok");
    let mut n = Node::new(user.clone(), Kind::Actor, "User");
    n.provenance.push(prov(
        &targets.iter().map(|(_, e)| e.clone()).collect::<Vec<_>>(),
        60,
    ));
    g.nodes.push(n);
    for (t, ev) in targets {
        let mut e = Edge::new(user.clone(), EdgeKind::Calls, t);
        e.provenance.push(prov(&[ev], 60));
        push_edge(&mut g.edges, e);
    }
}

/// A local-only part nothing uses is development tooling (LocalStack).
fn drop_idle_stand_ins(g: &mut Graph, report: &mut LinkReport) {
    let idle: Vec<Id> = g
        .nodes
        .iter()
        .filter(|n| is_local(n))
        .filter(|n| {
            !g.edges
                .iter()
                .any(|e| (e.from == n.id || e.to == n.id) && e.kind.to_axis().is_none())
        })
        .map(|n| n.id.clone())
        .collect();
    for id in idle {
        g.nodes.retain(|n| n.id != id);
        g.edges.retain(|e| e.from != id && e.to != id);
        report.dropped.push((
            id.clone(),
            format!("`{id}` is a local stand-in nothing uses"),
        ));
    }
    // A compose environment nothing runs on any more.
    let used: BTreeSet<Id> = g.edges.iter().map(|e| e.to.clone()).collect();
    g.variants
        .retain(|e| used.contains(&e.id) || e.provider() != Some("compose"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(s: &str) -> Id {
        Id::parse(s).unwrap()
    }

    fn ev(file: &str) -> Evidence {
        Evidence {
            file: file.into(),
            repo: None,
            line: Some(1),
            end_line: None,
            excerpt: None,
            anchor: None,
        }
    }

    fn part(i: &str, kind: Kind, by: &str, path: Option<&str>) -> Node {
        let mut n = Node::new(id(i), kind, id(i).slug());
        n.path = path.map(str::to_string);
        n.provenance.push(Provenance {
            source: Source::Declared,
            by: Some(by.into()),
            evidence: vec![ev("x")],
            confidence: None,
        });
        n
    }

    fn access(p: &str, verb: &str, tech: &str, via: Option<&str>, file: &str) -> Record {
        Record {
            kind: RecordKind::Access,
            part: Some(id(p)),
            name: verb.into(),
            detail: Some(tech.into()),
            targets: vec![],
            via: via.map(str::to_string),
            source: Source::Inferred,
            by: "access".into(),
            evidence: ev(file),
        }
    }

    fn edges(g: &Graph) -> Vec<String> {
        g.edges
            .iter()
            .filter(|e| e.kind.to_axis().is_none())
            .map(|e| format!("{} {} {}", e.from, e.kind, e.to))
            .collect()
    }

    #[test]
    fn joins_keep_the_best_name_and_list_the_rest() {
        let mut g = Graph::default();
        // Same code dir: a Dockerfile unit and a compose service.
        g.nodes.push(part(
            "svc:shop-api",
            Kind::Service,
            "dockerfile",
            Some("api"),
        ));
        let mut c = part("svc:api", Kind::Service, "compose", Some("api"));
        c.attrs.insert("depends_on".into(), "pg");
        g.nodes.push(c);
        // A Kubernetes workload whose image skaffold builds from `worker`.
        g.nodes.push(part(
            "svc:h-0123456789ab",
            Kind::Service,
            "dockerfile",
            Some("worker"),
        ));
        let mut k = part("svc:jobs", Kind::Worker, "kubernetes", None);
        k.attrs.insert("image".into(), "ghcr.io/acme/jobs:1");
        g.nodes.push(k);
        // A local compose Postgres and the deployed one.
        let mut pg = part("store:pg", Kind::Datastore, "compose", None);
        pg.attrs.insert("scope".into(), "local");
        pg.attrs.insert("image".into(), "postgres:16");
        g.nodes.push(pg);
        let mut rds = part(
            "store:main-db",
            Kind::Datastore,
            "terraform",
            Some("infra/rds"),
        );
        rds.members.push("aws_db_instance.this".into());
        g.nodes.push(rds);
        let mut records = vec![
            Record {
                kind: RecordKind::Build,
                part: None,
                name: "acme/jobs".into(),
                detail: Some("worker".into()),
                targets: vec![],
                via: None,
                source: Source::Declared,
                by: "builds".into(),
                evidence: ev("skaffold.yaml"),
            },
            access("svc:shop-api", "writes", "sql", None, "api/db.py"),
        ];
        link(&mut g, &mut records);
        let ids: Vec<&str> = g.nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["store:main-db", "svc:api", "svc:jobs"]);
        let api = g.node(&id("svc:api")).unwrap();
        assert_eq!(api.aliases, [id("svc:shop-api")]);
        assert_eq!(api.path.as_deref(), Some("api"));
        let jobs = g.node(&id("svc:jobs")).unwrap();
        assert_eq!(jobs.kind, Kind::Worker);
        assert_eq!(jobs.path.as_deref(), Some("worker"));
        let db = g.node(&id("store:main-db")).unwrap();
        assert_eq!(db.aliases, [id("store:pg")]);
        assert!(!db.attrs.contains_key("scope"));
        assert_eq!(edges(&g), ["svc:api writes store:main-db"]);
        let rules: BTreeSet<&str> = records
            .iter()
            .filter(|r| r.kind == RecordKind::Link)
            .map(|r| r.name.as_str())
            .collect();
        assert_eq!(
            rules,
            ["image-build", "local-stand-in", "same-source-dir"].into()
        );
        // Joined claims carry the join's confidence.
        assert!(
            api.provenance
                .iter()
                .any(|p| p.by.as_deref() == Some("dockerfile") && p.confidence == Some(95))
        );
    }

    #[test]
    fn catalog_entries_join_by_name_or_as_the_only_candidate() {
        let mut g = Graph::default();
        let mut c = part("svc:api", Kind::Service, "importers", None);
        c.attrs.insert("backstage_type".into(), "service");
        g.nodes.push(c);
        g.nodes
            .push(part("svc:inkwell-api", Kind::Service, "platform", Some("")));
        let mut q = part("store:send-queue", Kind::Queue, "importers", None);
        q.attrs.insert("backstage_type".into(), "queue");
        g.nodes.push(q);
        g.nodes.push(part(
            "store:inkwell-send",
            Kind::Queue,
            "terraform",
            Some("infra"),
        ));
        let mut records = Vec::new();
        link(&mut g, &mut records);
        let links: Vec<(String, String, String)> = records
            .iter()
            .filter(|r| r.kind == RecordKind::Link)
            .map(|r| {
                (
                    r.part.as_ref().unwrap().to_string(),
                    r.name.clone(),
                    r.detail.clone().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            links,
            [
                (
                    "store:send-queue".into(),
                    "catalog-only".into(),
                    "65%".into()
                ),
                ("svc:api".into(), "catalog-name".into(), "85%".into()),
            ]
        );
    }

    #[test]
    fn ambiguity_goes_to_triage_never_to_a_guess() {
        let mut g = Graph::default();
        g.nodes
            .push(part("svc:api", Kind::Service, "platform", Some("")));
        g.nodes.push(part(
            "store:labels",
            Kind::ObjectStorage,
            "terraform",
            Some("a"),
        ));
        g.nodes.push(part(
            "store:assets",
            Kind::ObjectStorage,
            "terraform",
            Some("b"),
        ));
        let mut records = vec![
            access("svc:api", "writes", "s3", None, "app/upload.py"),
            access(
                "svc:api",
                "reads",
                "s3",
                Some("ASSETS_BUCKET"),
                "app/read.py",
            ),
        ];
        link(&mut g, &mut records);
        assert_eq!(edges(&g), ["svc:api reads store:assets"]);
        let t: Vec<&Record> = records
            .iter()
            .filter(|r| r.kind == RecordKind::Triage)
            .collect();
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].targets, [id("store:assets"), id("store:labels")]);
    }

    #[test]
    fn webhooks_turn_vendor_calls_around_and_code_moves_to_its_part() {
        let mut g = Graph::default();
        g.nodes
            .push(part("svc:web", Kind::Frontend, "platform", Some("")));
        g.nodes.push(part(
            "svc:digest",
            Kind::Function,
            "platform",
            Some("supabase/functions/digest"),
        ));
        g.nodes
            .push(part("ext:twilio", Kind::External, "manifests", None));
        g.nodes
            .push(part("ext:resend", Kind::External, "manifests", None));
        let code = |from: &str, to: &str, file: &str| {
            let mut e = Edge::new(id(from), EdgeKind::Calls, id(to));
            e.provenance.push(Provenance {
                source: Source::Inferred,
                by: Some("manifests".into()),
                evidence: vec![ev(file), ev("package.json")],
                confidence: None,
            });
            e
        };
        g.edges
            .push(code("svc:web", "ext:twilio", "app/hooks/twilio.ts"));
        g.edges.push(code(
            "svc:web",
            "ext:resend",
            "supabase/functions/digest/index.ts",
        ));
        let mut records = vec![access(
            "svc:web",
            "receives",
            "twilio",
            None,
            "app/hooks/twilio.ts",
        )];
        link(&mut g, &mut records);
        assert_eq!(
            edges(&g),
            [
                "actor:user calls svc:web",
                "ext:twilio calls svc:web",
                "svc:digest calls ext:resend",
                "svc:web calls ext:resend",
            ]
        );
    }
}
