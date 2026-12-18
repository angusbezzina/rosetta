//! Redaction for shared exports (E4.10): `rosetta atlas export --redact`
//! hides hostnames, account IDs and regions, so a map can be shown outside
//! the team without giving away where things run.
//!
//! - Environments keep their provider and stage; accounts become
//!   `account-1`, regions `region-1`, and IDs and names are rebuilt from
//!   what is left.
//! - Parts keep only descriptive attributes (category, framework,
//!   runtime…); images, hosts, namespaces and the like are dropped.
//! - Evidence keeps its file and line but loses its excerpt.
//! - Free text (names, descriptions, reasons, glossary, tours) has URLs,
//!   hostnames, IP addresses, ARNs, 12-digit account numbers, cloud region
//!   names and every redacted account or region value replaced.
//! - A part whose ID contains such a value is renamed `<family>:redacted-N`
//!   everywhere.
//!
//! Redact the graph before laying it out, then the bundle built from it.

use crate::Bundle;
use regex::Regex;
use rosetta_ir::{Graph, Id};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Attributes safe to show: they describe a part, not where it lives.
const KEEP_ATTRS: &[&str] = &[
    "category",
    "framework",
    "runtime",
    "technology",
    "backstage_type",
    "lifecycle",
    "schedule",
    "replicas",
    "processes",
    "scope",
    "ships_as",
    "platforms",
    "runtime_role",
];

/// What graph redaction found, for redacting the rest of the bundle.
#[derive(Debug, Clone, Default)]
pub struct Redactions {
    /// Sensitive values and what replaces them, longest first.
    tokens: Vec<(String, String)>,
    /// Renamed part and environment IDs.
    ids: BTreeMap<String, String>,
}

fn patterns() -> &'static [(Regex, &'static str)] {
    static P: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    P.get_or_init(|| {
        [
            (r"(?i)\b[a-z][a-z0-9+.-]*://[^\s\x22'<>)\]]+", "[url]"),
            (r"(?i)\barn:[a-z0-9-]+:[^\s\x22'<>]+", "[arn]"),
            (r"\b\d{1,3}(?:\.\d{1,3}){3}\b", "[ip]"),
            (r"\b\d{12}\b", "[account]"),
            (
                r"(?i)\b(?:[a-z0-9](?:[a-z0-9-]*[a-z0-9])?\.)+(?:com|net|org|io|dev|app|cloud|internal|local|localhost|co|ai|sh|run|xyz|tech|us|uk|eu|de|fr|nl|au|ca|jp|in|corp|lan|svc|cluster|amazonaws)\b",
                "[host]",
            ),
            (
                r"(?i)\b(?:us|eu|ap|sa|ca|me|af|il|cn|mx)-(?:gov-)?(?:north|south|east|west|central|northeast|southeast|northwest|southwest)-\d\b",
                "[region]",
            ),
            (
                r"(?i)\b(?:us|europe|asia|australia|northamerica|southamerica|me|africa)-(?:north|south|east|west|central|northeast|southeast|northwest|southwest)\d\b",
                "[region]",
            ),
        ]
        .into_iter()
        .map(|(p, r)| (Regex::new(p).expect("valid pattern"), r))
        .collect()
    })
}

impl Redactions {
    /// Scrub free text.
    pub fn text(&self, s: &str) -> String {
        let mut out = s.to_string();
        for (re, with) in patterns() {
            out = re.replace_all(&out, *with).into_owned();
        }
        for (from, to) in &self.tokens {
            out = replace_word(&out, from, to);
        }
        out
    }

    fn id(&self, s: &str) -> String {
        self.ids.get(s).cloned().unwrap_or_else(|| s.to_string())
    }

    /// Whether an ID gives something away.
    fn leaks(&self, id: &str) -> bool {
        let slug = id.split_once(':').map_or(id, |(_, s)| s);
        let spaced = slug.replace(['-', '_', '/'], " ");
        self.text(&spaced) != spaced || self.text(slug) != slug
    }
}

/// Replace `from` where it stands as a whole word (bounded by anything but
/// a letter or digit).
fn replace_word(s: &str, from: &str, to: &str) -> String {
    if from.is_empty() {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(from) {
        let before = rest[..i].chars().next_back();
        let after = rest[i + from.len()..].chars().next();
        let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
        out.push_str(&rest[..i]);
        if word(before) || word(after) {
            out.push_str(from);
        } else {
            out.push_str(to);
        }
        rest = &rest[i + from.len()..];
    }
    out.push_str(rest);
    out
}

/// Redact a graph in place, before it is laid out.
pub fn graph(g: &mut Graph) -> Redactions {
    let mut r = Redactions::default();
    // Accounts and regions get stable aliases, in environment ID order.
    let mut envs: Vec<usize> = (0..g.variants.len()).collect();
    envs.sort_by(|a, b| g.variants[*a].id.cmp(&g.variants[*b].id));
    let alias = |value: &str, kind: &str, r: &mut Redactions| -> String {
        if let Some((_, to)) = r.tokens.iter().find(|(f, _)| f == value) {
            return to.clone();
        }
        let n = r.tokens.iter().filter(|(_, t)| t.starts_with(kind)).count() + 1;
        let to = format!("{kind}-{n}");
        r.tokens.push((value.to_string(), to.clone()));
        to
    };
    for &i in &envs {
        let e = &mut g.variants[i];
        if let Some(a) = e.attrs.remove("account") {
            e.attrs
                .insert("account".into(), alias(&a, "account", &mut r));
        }
        if let Some(reg) = e.attrs.remove("region") {
            e.attrs
                .insert("region".into(), alias(&reg, "region", &mut r));
        }
    }
    // Longest first, so a value never shadows a longer one containing it.
    r.tokens
        .sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(&b.0)));

    // Variant IDs and names, rebuilt from provider and stage.
    let mut used: BTreeMap<String, usize> = BTreeMap::new();
    for &i in &envs {
        let e = &mut g.variants[i];
        let base = [e.provider(), e.stage()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("-");
        let base = if base.is_empty() {
            "env".to_string()
        } else {
            base
        };
        let n = used.entry(base.clone()).or_default();
        *n += 1;
        let slug = rosetta_ir::slugify(&if *n == 1 {
            base.clone()
        } else {
            format!("{base}-{n}")
        });
        let new = format!("env:{slug}");
        if new != e.id.as_str()
            && let Ok(id) = Id::parse(&new)
        {
            r.ids.insert(e.id.to_string(), new);
            e.id = id;
        }
        e.name = [e.provider(), e.stage()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        e.provenance.iter_mut().for_each(|p| {
            p.evidence.iter_mut().for_each(|ev| ev.excerpt = None);
        });
    }

    // Parts whose IDs give something away.
    let mut n = 0;
    let mut nodes: Vec<usize> = (0..g.nodes.len()).collect();
    nodes.sort_by(|a, b| g.nodes[*a].id.cmp(&g.nodes[*b].id));
    for &i in &nodes {
        let id = g.nodes[i].id.to_string();
        if r.leaks(&id) {
            n += 1;
            let fam = g.nodes[i].id.family();
            if let Ok(new) = Id::parse(&format!("{fam}:redacted-{n}")) {
                r.ids.insert(id, new.to_string());
                g.nodes[i].id = new;
            }
        }
    }
    for node in &mut g.nodes {
        if let Some(new) = node
            .parent
            .as_ref()
            .and_then(|p| r.ids.get(p.as_str()))
            .and_then(|new| Id::parse(new).ok())
        {
            node.parent = Some(new);
        }
        // A mesh is named by a path, which may name things.
        if let Some(rosetta_ir::Shape {
            form: rosetta_ir::Form::Mesh { file, .. },
            ..
        }) = &mut node.shape
        {
            *file = r.text(file);
        }
        node.name = r.text(&node.name);
        node.description = node.description.as_deref().map(|d| r.text(d));
        node.attrs.retain(|k, _| KEEP_ATTRS.contains(&k.as_str()));
        // Only text can hold a name; numbers and booleans pass through.
        for v in node.attrs.values_mut() {
            if v.ty() == rosetta_ir::ValueType::Text {
                *v = r.text(v).into();
            }
        }
        node.aliases.retain(|a| !r.leaks(a.as_str()));
        node.members = node.members.iter().map(|m| r.text(m)).collect();
        node.path = node.path.as_deref().map(|p| r.text(p));
        node.provenance.iter_mut().for_each(|p| {
            p.evidence.iter_mut().for_each(|ev| {
                ev.excerpt = None;
                // An anchor quotes names from the source.
                ev.anchor = None;
                ev.file = r.text(&ev.file);
            });
        });
    }
    for e in &mut g.edges {
        for id in [&mut e.from, &mut e.to] {
            if let Some(new) = r.ids.get(id.as_str())
                && let Ok(x) = Id::parse(new)
            {
                *id = x;
            }
        }
        e.label = e.label.as_deref().map(|l| r.text(l));
        // Measurements stay; text could name something private.
        e.attrs
            .retain(|_, v| v.ty() != rosetta_ir::ValueType::Text || v.quantity().is_some());
        e.provenance.iter_mut().for_each(|p| {
            p.evidence.iter_mut().for_each(|ev| {
                ev.excerpt = None;
                // An anchor quotes names from the source.
                ev.anchor = None;
                ev.file = r.text(&ev.file);
            });
        });
    }
    r
}

/// Redact what the bundle adds to the graph: reasons, glossary, tours.
pub fn bundle(b: &mut Bundle, r: &Redactions) {
    b.source = None;
    b.redacted = true;
    b.product.description = b.product.description.as_deref().map(|d| r.text(d));
    for d in &mut b.domains {
        d.description = d.description.as_deref().map(|x| r.text(x));
    }
    for n in &mut b.notes {
        n.targets = n.targets.iter().map(|t| r.id(t)).collect();
        n.text = r.text(&n.text);
        n.title = n.title.as_deref().map(|t| r.text(t));
        n.host = n.host.as_deref().map(|h| r.text(h));
    }
    for t in &mut b.terms {
        t.definition = r.text(&t.definition);
        t.refs = t.refs.iter().map(|x| r.id(x)).collect();
    }
    b.tours.retain(|t| !t.suggested);
    for t in &mut b.tours {
        t.title = r.text(&t.title);
        t.description = t.description.as_deref().map(|d| r.text(d));
        for s in &mut t.steps {
            s.evidence = None;
            if let Some(v) = &mut s.via {
                v.from = r.id(&v.from);
            }
            s.condition = s.condition.as_deref().map(|d| r.text(d));
            s.outcome = s.outcome.as_deref().map(|d| r.text(d));
            s.gap = s.gap.as_deref().map(|d| r.text(d));
            s.target = r.id(&s.target);
            s.text = r.text(&s.text);
            s.title = s.title.as_deref().map(|x| r.text(x));
        }
    }
    b.view.hidden = b.view.hidden.iter().map(|h| r.id(h)).collect();
    for f in &mut b.findings {
        f.message = r.text(&f.message);
        f.parts = f.parts.iter().map(|p| r.id(p)).collect();
    }
    for x in &mut b.boundaries {
        x.text = r.text(&x.text);
        x.from = r.id(&x.from);
        x.to = r.id(&x.to);
        x.except = x.except.iter().map(|e| r.id(e)).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosetta_ir::{Edge, EdgeKind, Kind, Node, Variant};

    #[test]
    fn hides_hosts_accounts_and_regions() {
        let mut g = Graph::default();
        let mut api = Node::new(Id::parse("svc:api").unwrap(), Kind::Service, "API");
        api.description = Some("Serves https://api.acme.com and db.internal from 10.0.0.4".into());
        api.attrs.insert("image".into(), "gcr.io/acme/api:1");
        api.attrs.insert("framework".into(), "express");
        g.nodes.push(api);
        g.nodes.push(Node::new(
            Id::parse("svc:worker-us-east-1").unwrap(),
            Kind::Worker,
            "worker us-east-1",
        ));
        g.variants.push(
            Variant::new(Id::parse("env:aws-iad").unwrap(), "AWS iad")
                .with("provider", Some("aws"))
                .with("account", Some("123456789012"))
                .with("region", Some("iad")),
        );
        g.edges.push(Edge::new(
            Id::parse("svc:worker-us-east-1").unwrap(),
            EdgeKind::RunsOn,
            Id::parse("env:aws-iad").unwrap(),
        ));
        let r = graph(&mut g);
        let json = serde_json::to_string(&g).unwrap();
        for secret in [
            "acme.com",
            "db.internal",
            "10.0.0.4",
            "gcr.io",
            "123456789012",
            "iad",
            "us-east-1",
        ] {
            assert!(!json.contains(secret), "{secret} leaked: {json}");
        }
        assert!(json.contains("express"));
        assert_eq!(g.variants[0].id.as_str(), "env:aws");
        assert_eq!(g.edges[0].to.as_str(), "env:aws");
        assert_eq!(g.edges[0].from.as_str(), "svc:redacted-1");
        assert_eq!(r.text("runs in iad"), "runs in region-1");
        assert_eq!(r.text("raid"), "raid");
    }
}
