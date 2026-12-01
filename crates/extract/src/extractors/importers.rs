//! Importers: Backstage catalogs and ADRs (E2.11).
//!
//! Everything imported is `declared`: someone wrote it down on purpose.
//!
//! **Backstage** (`catalog-info.yaml`, multi-document):
//! - `Component` and `Resource` entities become parts, with `metadata.name`
//!   as the declared name. Component `spec.type` picks the kind (`service`,
//!   `website` → frontend, `library` → package, `worker`, `function`, ...);
//!   Resource types that are stores (`database`, `cache`, `queue`, `bucket`)
//!   become store parts; other resource types are skipped with a warning.
//! - `spec.owner` becomes an `owner` record on the part. No `owned_by` edge
//!   and no actor part is drawn: teams are overlay data, not system parts.
//! - `System` and `Domain` entities become `domain` records whose targets
//!   are the parts that name the system (directly, or through a system that
//!   belongs to the domain).
//! - `dependsOn` from a component: `component:x` → `calls`, a datastore,
//!   cache or bucket → `reads`. A queue gives no edge, since the direction
//!   (publish or consume) is not stated. A target not defined in this repo's
//!   catalogs becomes a stub part, its kind guessed from its name (a
//!   resource whose name gives no kind is skipped).
//! - `Group`, `User`, `API` and `Location` entities are not parts.
//! - `consumesApis` → `calls` from the consumer to each component in this
//!   repo that lists the API in `providesApis`.
//!
//! **ADRs** (`docs/adr`, `doc/adr`, `docs/decisions`, `adr`,
//! `architecture/decisions`, ...): MADR (front-matter `status`/`date`,
//! `# Title`, `## Decision Outcome`) and Nygard (`# 1. Title`, `## Status`,
//! `## Decision`) files become `decision` records named `ADR-0007`, detailed
//! as `Title (status, date)`. Targets are parts named in the text: catalog
//! entities and code units, matched by declared name in backticks, or as a
//! whole word when the name has a hyphen.

use crate::files::parent;
use crate::unit::units;
use crate::{At, Context, ExtractError, Extractor, Fragment, RecordKind, WarningCode, line_of};
use rosetta_ir::{EdgeKind, Id, Kind, Source};
use serde_yaml_ng::Value;
use std::collections::BTreeMap;

pub struct Importers;

pub fn is_catalog_file(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.starts_with("catalog-info") && (name.ends_with(".yaml") || name.ends_with(".yml"))
}

/// Directories that hold ADRs.
const ADR_DIRS: &[&str] = &[
    "docs/adr",
    "docs/adrs",
    "doc/adr",
    "docs/decisions",
    "docs/architecture/decisions",
    "adr",
    "adrs",
    "architecture/decisions",
];

pub fn is_adr_file(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel).to_ascii_lowercase();
    if !name.ends_with(".md")
        || matches!(name.as_str(), "readme.md" | "index.md")
        || name.contains("template")
    {
        return false;
    }
    let dir = format!("/{}", parent(rel));
    ADR_DIRS.iter().any(|d| dir.ends_with(&format!("/{d}")))
}

// ── Backstage ──────────────────────────────────────────────────────────────

struct Entity {
    kind: String,
    name: String,
    title: Option<String>,
    description: Option<String>,
    spec: Value,
    file: String,
    /// Document text and its first line in the file.
    doc: String,
    first_line: u32,
}

impl Entity {
    fn spec_str(&self, key: &str) -> Option<&str> {
        self.spec.get(key).and_then(Value::as_str)
    }

    fn spec_list(&self, key: &str) -> Vec<&str> {
        self.spec
            .get(key)
            .and_then(Value::as_sequence)
            .map(|s| s.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default()
    }

    /// Where `needle` appears in this entity's document, else its name line.
    fn at(&self, needle: &str) -> At {
        let line = line_of(&self.doc, needle)
            .or_else(|| line_of(&self.doc, &format!("name: {}", self.name)))
            .map(|l| l + self.first_line - 1);
        At::new(self.file.clone(), line)
    }
}

/// Split a YAML stream into documents with their first line numbers.
fn documents(src: &str) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut start = 1;
    for (i, line) in src.lines().enumerate() {
        let t = line.trim_end();
        if t == "---" || t.starts_with("--- ") || t == "..." {
            out.push((std::mem::take(&mut cur), start));
            start = i as u32 + 2;
            continue;
        }
        cur.push_str(line);
        cur.push('\n');
    }
    out.push((cur, start));
    out.retain(|(d, _)| !d.trim().is_empty());
    out
}

/// `group:default/team-a` → (`group`, `team-a`).
fn parse_ref<'a>(r: &'a str, default_kind: &'a str) -> (String, &'a str) {
    let (kind, rest) = match r.split_once(':') {
        Some((k, rest)) => (k.to_ascii_lowercase(), rest),
        None => (default_kind.to_string(), r),
    };
    (kind, rest.rsplit('/').next().unwrap_or(rest))
}

fn owner_name(r: &str) -> String {
    let (kind, name) = parse_ref(r, "group");
    if kind == "group" {
        name.to_string()
    } else {
        format!("{kind}:{name}")
    }
}

fn component_kind(t: Option<&str>) -> Kind {
    match t.map(str::to_ascii_lowercase).as_deref() {
        Some("website" | "frontend" | "web" | "webapp" | "mobile" | "app") => Kind::Frontend,
        Some("library" | "package" | "sdk") => Kind::Package,
        Some("worker" | "consumer" | "background") => Kind::Worker,
        Some("function" | "lambda" | "job" | "cron" | "serverless") => Kind::Function,
        Some("cli" | "gateway" | "api-gateway" | "mcp") => Kind::Entry,
        _ => Kind::Service,
    }
}

fn resource_kind(t: &str) -> Option<Kind> {
    let t = t.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if has(&[
        "queue", "topic", "stream", "sqs", "sns", "kafka", "pubsub", "nats",
    ]) {
        Some(Kind::Queue)
    } else if has(&["cache", "redis", "memcache", "valkey"]) {
        Some(Kind::Cache)
    } else if has(&["bucket", "storage", "s3", "blob", "gcs"]) {
        Some(Kind::ObjectStorage)
    } else if has(&[
        "database", "db", "postgres", "mysql", "rds", "sql", "mongo", "dynamo", "table",
    ]) {
        Some(Kind::Datastore)
    } else {
        None
    }
}

fn entity_id(kind: Kind, name: &str) -> Option<Id> {
    Id::from_name(kind.family(), name)
}

fn load_entities(cx: &Context, f: &mut Fragment) -> Vec<Entity> {
    let mut out = Vec::new();
    let files: Vec<&str> = cx
        .files
        .all()
        .iter()
        .map(String::as_str)
        .filter(|p| is_catalog_file(p))
        .collect();
    for rel in files {
        let src = match cx.files.read(rel) {
            Ok(s) => s,
            Err(e) => {
                f.warn(WarningCode::Refused, &At::new(rel, None), e.to_string());
                continue;
            }
        };
        for (doc, first_line) in documents(&src) {
            let v: Value = match serde_yaml_ng::from_str(&doc) {
                Ok(v) => v,
                Err(e) => {
                    let line = e.location().map(|l| l.line() as u32 + first_line - 1);
                    f.warn(
                        WarningCode::Unparsed,
                        &At::new(rel, line),
                        format!("not valid YAML: {e}"),
                    );
                    continue;
                }
            };
            let (Some(kind), Some(name)) = (
                v.get("kind").and_then(Value::as_str),
                v.get("metadata")
                    .and_then(|m| m.get("name"))
                    .and_then(Value::as_str),
            ) else {
                continue;
            };
            let meta = |k: &str| {
                v.get("metadata")
                    .and_then(|m| m.get(k))
                    .and_then(Value::as_str)
                    .map(str::to_string)
            };
            out.push(Entity {
                kind: kind.to_ascii_lowercase(),
                name: name.to_string(),
                title: meta("title"),
                description: meta("description"),
                spec: v.get("spec").cloned().unwrap_or(Value::Null),
                file: rel.to_string(),
                doc,
                first_line,
            });
        }
    }
    out
}

/// The part an entity defines, if it is a part.
fn part_of(e: &Entity) -> Option<(Id, Kind)> {
    let kind = match e.kind.as_str() {
        "component" => component_kind(e.spec_str("type")),
        "resource" => resource_kind(e.spec_str("type").unwrap_or(""))?,
        _ => return None,
    };
    Some((entity_id(kind, &e.name)?, kind))
}

fn backstage(cx: &Context, f: &mut Fragment) -> Vec<(String, Id)> {
    let entities = load_entities(cx, f);
    let mut parts: BTreeMap<(String, String), (Id, Kind)> = BTreeMap::new();
    let mut named = Vec::new();

    // Parts first, so references resolve to local definitions.
    for e in &entities {
        match part_of(e) {
            Some((id, kind)) => {
                let at = e.at(&format!("name: {}", e.name));
                let node = f.node(
                    id.clone(),
                    kind,
                    e.title.as_deref().unwrap_or(&e.name),
                    Source::Declared,
                    &at,
                );
                node.description = e.description.clone();
                if let Some(t) = e.spec_str("type") {
                    node.attrs.insert("backstage_type".into(), t.to_string());
                }
                if let Some(l) = e.spec_str("lifecycle") {
                    node.attrs.insert("lifecycle".into(), l.to_string());
                }
                parts.insert((e.kind.clone(), e.name.clone()), (id.clone(), kind));
                named.push((e.name.clone(), id));
            }
            None if e.kind == "resource" => f.warn(
                WarningCode::FirstSeen,
                &e.at("type:"),
                format!(
                    "backstage resource {} has type {:?}, which is not a part kind",
                    e.name,
                    e.spec_str("type").unwrap_or("")
                ),
            ),
            None => {}
        }
    }

    // Owners, dependencies and API calls.
    for e in &entities {
        let Some((id, kind)) = parts.get(&(e.kind.clone(), e.name.clone())).cloned() else {
            continue;
        };
        if let Some(owner) = e.spec_str("owner") {
            f.record(
                RecordKind::Owner,
                Some(&id),
                owner_name(owner),
                Some("backstage spec.owner".into()),
                Vec::new(),
                Source::Declared,
                &e.at("owner:"),
            );
        }
        if e.kind != "component" || kind == Kind::Package {
            continue;
        }
        for dep in e.spec_list("dependsOn") {
            let (dkind, dname) = parse_ref(dep, "component");
            let at = e.at(dep);
            let target = match parts.get(&(dkind.clone(), dname.to_string())) {
                Some(t) => Some(t.clone()),
                None => {
                    let guessed = match dkind.as_str() {
                        "component" => Some(Kind::Service),
                        "resource" => resource_kind(dname),
                        _ => None,
                    };
                    guessed
                        .filter(|k| *k != Kind::Queue)
                        .and_then(|k| Some((entity_id(k, dname)?, k)))
                        .map(|(tid, k)| {
                            if !f.has(&tid) {
                                f.node(tid.clone(), k, dname, Source::Declared, &at).stub = true;
                            }
                            (tid, k)
                        })
                }
            };
            let Some((tid, tkind)) = target else { continue };
            let edge = match tkind {
                Kind::Queue | Kind::Package => continue,
                Kind::Datastore | Kind::Cache | Kind::ObjectStorage => EdgeKind::Reads,
                _ => EdgeKind::Calls,
            };
            if tid != id {
                f.edge(&id, edge, &tid, Source::Declared, &at);
            }
        }
        for api in e.spec_list("consumesApis") {
            let (_, aname) = parse_ref(api, "api");
            let at = e.at(api);
            for p in &entities {
                if p.kind != "component"
                    || !p
                        .spec_list("providesApis")
                        .iter()
                        .any(|x| parse_ref(x, "api").1 == aname)
                {
                    continue;
                }
                if let Some((pid, _)) = parts.get(&(p.kind.clone(), p.name.clone()))
                    && pid != &id
                {
                    f.edge(&id, EdgeKind::Calls, pid, Source::Declared, &at)
                        .label = Some(aname.to_string());
                }
            }
        }
    }

    // Systems and domains.
    let mut systems: BTreeMap<String, Vec<Id>> = BTreeMap::new();
    for e in &entities {
        if let (Some(sys), Some((id, _))) = (
            e.spec_str("system"),
            parts.get(&(e.kind.clone(), e.name.clone())),
        ) {
            let members = systems
                .entry(parse_ref(sys, "system").1.to_string())
                .or_default();
            if !members.contains(id) {
                members.push(id.clone());
                members.sort();
            }
        }
    }
    for e in &entities {
        let (detail, targets) = match e.kind.as_str() {
            "system" => (
                "backstage system",
                systems.get(&e.name).cloned().unwrap_or_default(),
            ),
            "domain" => {
                let mut t: Vec<Id> = entities
                    .iter()
                    .filter(|s| {
                        s.kind == "system"
                            && s.spec_str("domain").map(|d| parse_ref(d, "domain").1)
                                == Some(e.name.as_str())
                    })
                    .flat_map(|s| systems.get(&s.name).cloned().unwrap_or_default())
                    .collect();
                t.sort();
                t.dedup();
                ("backstage domain", t)
            }
            _ => continue,
        };
        let detail = match &e.description {
            Some(d) => format!("{detail}: {}", d.trim()),
            None => detail.to_string(),
        };
        f.record(
            RecordKind::Domain,
            None,
            e.name.clone(),
            Some(detail),
            targets,
            Source::Declared,
            &e.at(&format!("name: {}", e.name)),
        );
    }
    // Systems referenced but not defined here still group their members.
    for (sys, members) in &systems {
        if entities
            .iter()
            .any(|e| e.kind == "system" && &e.name == sys)
        {
            continue;
        }
        let Some(first) = entities
            .iter()
            .find(|e| e.spec_str("system").map(|s| parse_ref(s, "system").1) == Some(sys.as_str()))
        else {
            continue;
        };
        f.record(
            RecordKind::Domain,
            None,
            sys.clone(),
            Some("backstage system".into()),
            members.clone(),
            Source::Declared,
            &first.at("system:"),
        );
    }
    named
}

// ── ADRs ───────────────────────────────────────────────────────────────────

#[derive(Debug, Default, PartialEq, Eq)]
struct Adr {
    number: Option<u32>,
    title: Option<String>,
    title_line: Option<u32>,
    status: Option<String>,
    date: Option<String>,
}

fn leading_number(s: &str) -> Option<u32> {
    let digits: String = s.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// First word of a status line, lowercased: "Superseded by ADR-3" → "superseded".
fn status_word(s: &str) -> Option<String> {
    let w = s
        .trim()
        .trim_start_matches(['*', '-', '_', ' '])
        .split(|c: char| !c.is_ascii_alphabetic())
        .find(|w| !w.is_empty())?
        .to_ascii_lowercase();
    Some(w)
}

fn parse_adr(src: &str) -> Adr {
    let mut adr = Adr::default();
    let mut lines = src.lines().enumerate().peekable();
    // MADR front matter.
    if src.starts_with("---") {
        lines.next();
        for (_, l) in lines.by_ref() {
            if l.trim_end() == "---" {
                break;
            }
            if let Some((k, v)) = l.split_once(':') {
                let v = v.trim().trim_matches(['"', '\'']);
                match k.trim() {
                    "status" => adr.status = status_word(v),
                    "date" if !v.is_empty() => adr.date = Some(v.to_string()),
                    _ => {}
                }
            }
        }
    }
    let mut section = String::new();
    for (i, l) in lines {
        let t = l.trim();
        if let Some(h) = t.strip_prefix("# ")
            && adr.title.is_none()
        {
            let h = h.trim();
            let h = h
                .strip_prefix("ADR")
                .map(|r| r.trim_start_matches(['-', ' ']))
                .unwrap_or(h);
            let n = leading_number(h);
            let title = match n {
                Some(_) => h
                    .trim_start_matches(|c: char| c.is_ascii_digit())
                    .trim_start_matches(['.', ':', ' ', '-']),
                None => h,
            };
            adr.number = adr.number.or(n);
            adr.title = Some(title.trim().to_string());
            adr.title_line = Some(i as u32 + 1);
            continue;
        }
        if let Some(h) = t.strip_prefix("## ") {
            section = h.trim().to_ascii_lowercase();
            continue;
        }
        if t.is_empty() {
            continue;
        }
        if adr.status.is_none() {
            if section == "status" {
                adr.status = status_word(t);
            } else if let Some(v) = t
                .trim_start_matches(['*', '-', ' '])
                .strip_prefix("Status:")
                .or_else(|| {
                    t.trim_start_matches(['*', '-', ' '])
                        .strip_prefix("status:")
                })
            {
                adr.status = status_word(v);
            }
        }
        if adr.date.is_none()
            && let Some(v) = t
                .trim_start_matches(['*', '-', ' '])
                .strip_prefix("Date:")
                .or_else(|| t.trim_start_matches(['*', '-', ' ']).strip_prefix("date:"))
        {
            adr.date = Some(v.trim().to_string());
        }
    }
    adr
}

fn mentions(src: &str, name: &str) -> bool {
    if src.contains(&format!("`{name}`")) {
        return true;
    }
    if !name.contains('-') {
        return false;
    }
    let word = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    src.match_indices(name).any(|(i, _)| {
        let before = src[..i].chars().next_back();
        let after = src[i + name.len()..].chars().next();
        !before.is_some_and(word) && !after.is_some_and(word)
    })
}

fn adrs(cx: &Context, f: &mut Fragment, named: &[(String, Id)]) {
    let files: Vec<&str> = cx
        .files
        .all()
        .iter()
        .map(String::as_str)
        .filter(|p| is_adr_file(p))
        .collect();
    for rel in files {
        let src = match cx.files.read(rel) {
            Ok(s) => s,
            Err(e) => {
                f.warn(WarningCode::Refused, &At::new(rel, None), e.to_string());
                continue;
            }
        };
        let adr = parse_adr(&src);
        let Some(title) = adr.title.clone() else {
            f.warn(
                WarningCode::Unparsed,
                &At::new(rel, Some(1)),
                "ADR without a `# Title` heading",
            );
            continue;
        };
        let stem = rel
            .rsplit('/')
            .next()
            .unwrap_or(rel)
            .trim_end_matches(".md");
        let name = match leading_number(stem).or(adr.number) {
            Some(n) => format!("ADR-{n:04}"),
            None => stem.to_string(),
        };
        let detail = match (&adr.status, &adr.date) {
            (Some(s), Some(d)) => format!("{title} ({s}, {d})"),
            (Some(s), None) => format!("{title} ({s})"),
            (None, Some(d)) => format!("{title} ({d})"),
            (None, None) => title,
        };
        let mut targets: Vec<Id> = named
            .iter()
            .filter(|(n, _)| mentions(&src, n))
            .map(|(_, id)| id.clone())
            .collect();
        targets.sort();
        targets.dedup();
        f.record(
            RecordKind::Decision,
            None,
            name,
            Some(detail),
            targets,
            Source::Declared,
            &At::new(rel, adr.title_line),
        );
    }
}

impl Extractor for Importers {
    fn name(&self) -> &'static str {
        "importers"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        let mut f = cx.fragment(self.name());
        let mut named = backstage(cx, &mut f);
        // Code units by declared name, so ADRs can point at them too.
        for u in units(cx) {
            if let Some(d) = u.declared {
                named.push((d, u.id));
            }
        }
        adrs(cx, &mut f, &named);
        Ok(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cx(files: &[(&str, &str)]) -> (tempfile::TempDir, Context) {
        let tmp = tempfile::tempdir().unwrap();
        for (p, s) in files {
            let f = tmp.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        }
        let cx = Context::scan(tmp.path(), None, &[]).unwrap();
        (tmp, cx)
    }

    const CATALOG: &str = "\
apiVersion: backstage.io/v1alpha1
kind: System
metadata:
  name: shop
spec:
  owner: group:default/team-a
  domain: commerce
---
apiVersion: backstage.io/v1alpha1
kind: Domain
metadata:
  name: commerce
spec:
  owner: team-a
---
apiVersion: backstage.io/v1alpha1
kind: Component
metadata:
  name: storefront
  title: Storefront
spec:
  type: website
  owner: group:team-a
  system: shop
  consumesApis: [orders-api]
  dependsOn:
    - component:payments
---
apiVersion: backstage.io/v1alpha1
kind: Component
metadata:
  name: orders
spec:
  type: service
  owner: user:jane
  system: shop
  providesApis: [orders-api]
  dependsOn:
    - resource:orders-db
    - resource:events
---
kind: Resource
metadata:
  name: orders-db
spec:
  type: database
  system: shop
---
kind: Resource
metadata:
  name: vpc
spec:
  type: aws-vpc
";

    #[test]
    fn backstage_catalog() {
        let (_t, cx) = cx(&[("catalog-info.yaml", CATALOG)]);
        let f = Importers.extract(&cx).unwrap();
        let nodes: Vec<(&str, Kind, bool)> = f
            .graph
            .nodes
            .iter()
            .map(|n| (n.id.as_str(), n.kind, n.stub))
            .collect();
        assert_eq!(
            nodes,
            [
                ("svc:storefront", Kind::Frontend, false),
                ("svc:orders", Kind::Service, false),
                ("store:orders-db", Kind::Datastore, false),
                ("svc:payments", Kind::Service, true),
            ]
        );
        assert_eq!(f.graph.nodes[0].name, "Storefront");
        assert_eq!(f.graph.nodes[0].provenance[0].source, Source::Declared);
        assert_eq!(
            f.graph.nodes[0].provenance[0].evidence[0].line,
            Some(19),
            "storefront's metadata.name line"
        );
        let edges: Vec<String> = f
            .graph
            .edges
            .iter()
            .map(|e| format!("{} {} {}", e.from, e.kind, e.to))
            .collect();
        assert_eq!(
            edges,
            [
                "svc:storefront calls svc:payments",
                "svc:storefront calls svc:orders",
                "svc:orders reads store:orders-db",
            ]
        );
        let owners: Vec<(String, &str)> = f
            .records
            .iter()
            .filter(|r| r.kind == RecordKind::Owner)
            .map(|r| (r.part.as_ref().unwrap().to_string(), r.name.as_str()))
            .collect();
        assert_eq!(
            owners,
            [
                ("svc:storefront".into(), "team-a"),
                ("svc:orders".into(), "user:jane"),
            ]
        );
        let domains: Vec<(&str, usize)> = f
            .records
            .iter()
            .filter(|r| r.kind == RecordKind::Domain)
            .map(|r| (r.name.as_str(), r.targets.len()))
            .collect();
        assert_eq!(domains, [("shop", 3), ("commerce", 3)]);
        assert!(f.records.iter().all(|r| r.source == Source::Declared));
        assert_eq!(f.warnings.len(), 1, "{:?}", f.warnings);
        assert_eq!(f.warnings[0].code, WarningCode::FirstSeen);
    }

    #[test]
    fn madr_and_nygard() {
        let madr = "---\nstatus: accepted\ndate: 2026-03-02\n---\n\n# Use `orders-db` for carts\n\n## Decision Outcome\n\nChosen option: Postgres.\n";
        let nygard = "# 2. Poll the payments API\n\nDate: 2025-01-10\n\n## Status\n\nSuperseded by [3. Webhooks](0003-webhooks.md)\n\n## Context\n\nThe storefront and orders-db.\n\n## Decision\n\nPoll.\n";
        let legacy = "# Pick a queue\n\n* Status: proposed\n\n## Decision Outcome\n\nSQS.\n";
        assert_eq!(
            parse_adr(madr),
            Adr {
                number: None,
                title: Some("Use `orders-db` for carts".into()),
                title_line: Some(6),
                status: Some("accepted".into()),
                date: Some("2026-03-02".into()),
            }
        );
        assert_eq!(parse_adr(nygard).status.as_deref(), Some("superseded"));
        assert_eq!(parse_adr(nygard).number, Some(2));
        assert_eq!(parse_adr(legacy).status.as_deref(), Some("proposed"));

        let (_t, cx) = cx(&[
            ("catalog-info.yaml", CATALOG),
            ("docs/adr/0007-orders-db.md", madr),
            ("doc/adr/poll.md", nygard),
            ("docs/adr/README.md", "# ADRs\n"),
            ("docs/adr/template.md", "# Title\n"),
            ("notes/adr.md", "# Not an ADR\n"),
        ]);
        let f = Importers.extract(&cx).unwrap();
        let decisions: Vec<(&str, &str, Vec<&str>)> = f
            .records
            .iter()
            .filter(|r| r.kind == RecordKind::Decision)
            .map(|r| {
                (
                    r.name.as_str(),
                    r.detail.as_deref().unwrap(),
                    r.targets.iter().map(Id::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            decisions,
            [
                (
                    "ADR-0002",
                    "Poll the payments API (superseded, 2025-01-10)",
                    vec!["store:orders-db"]
                ),
                (
                    "ADR-0007",
                    "Use `orders-db` for carts (accepted, 2026-03-02)",
                    vec!["store:orders-db"]
                ),
            ]
        );
        assert!(is_adr_file("architecture/decisions/0001-x.md"));
        assert!(is_adr_file("svc/docs/decisions/0001-x.md"));
        assert!(!is_adr_file("docs/adr/0001-x.txt"));
        assert!(!is_adr_file("myadr/0001-x.md"));
    }

    #[test]
    fn three_repo_fixture_imports() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/three-repo/repos");
        let api = Importers
            .extract(&Context::scan(root.join("api"), Some("api".into()), &[]).unwrap())
            .unwrap();
        let ids: Vec<&str> = api.graph.nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["svc:api", "store:postgres", "store:send-queue"]);
        assert!(
            api.graph
                .nodes
                .iter()
                .all(|n| n.provenance.iter().all(|p| p.source == Source::Declared))
        );
        let decisions: Vec<String> = api
            .records
            .iter()
            .filter(|r| r.kind == RecordKind::Decision)
            .map(|r| format!("{} {}", r.name, r.detail.as_deref().unwrap()))
            .collect();
        assert_eq!(
            decisions,
            [
                "ADR-0001 Keep subscribers and issues in Postgres on Neon (accepted, 2025-09-14)",
                "ADR-0002 Send emails from the API process (superseded, 2025-09-20)",
                "ADR-0003 Fan out sends over SQS (accepted, 2026-02-03)",
            ]
        );
        assert!(api.records.iter().all(|r| r.source == Source::Declared));

        let jobs = Importers
            .extract(&Context::scan(root.join("jobs"), Some("jobs".into()), &[]).unwrap())
            .unwrap();
        let worker = &jobs.graph.nodes[0];
        assert_eq!(
            (worker.id.as_str(), worker.kind),
            ("svc:send-worker", Kind::Worker)
        );
        assert!(
            jobs.graph.nodes[1].stub,
            "postgres is defined in the api repo"
        );
        let edges: Vec<String> = jobs
            .graph
            .edges
            .iter()
            .map(|e| format!("{} {} {}", e.from, e.kind, e.to))
            .collect();
        assert_eq!(edges, ["svc:send-worker reads store:postgres"]);
    }
}
