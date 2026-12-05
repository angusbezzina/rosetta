//! Parts inside parts (schema v3, section 4).
//!
//! Code modules are records by default. When a view asks for a second
//! level (`[view] depth = 2`), each module becomes a `mod:` part nested in
//! its code unit, so the map opens a service into what it is made of.

use rosetta_ir::{Family, Graph, Id, Kind, Node, Provenance, Record, RecordKind, Source, slugify};
use std::collections::BTreeSet;

/// Turn module records into parts nested in their unit. Returns how many
/// were added. A module whose unit is not on the map, or is only
/// referenced here, stays a record.
pub fn nest_modules(g: &mut Graph, records: &[Record]) -> usize {
    let mut have: BTreeSet<Id> = g.nodes.iter().map(|n| n.id.clone()).collect();
    let mut added = Vec::new();
    for r in records.iter().filter(|r| r.kind == RecordKind::Module) {
        let Some(parent) = r
            .part
            .as_ref()
            .and_then(|p| g.nodes.iter().find(|n| &n.id == p && !n.stub))
        else {
            continue;
        };
        let slug: Vec<String> = r.name.split('/').map(slugify).collect();
        if slug.iter().any(String::is_empty) {
            continue;
        }
        let Ok(id) = Id::parse(&format!(
            "{}:{}/{}",
            Family::Mod.prefix(),
            parent.id.slug(),
            slug.join("/")
        )) else {
            continue;
        };
        if !have.insert(id.clone()) {
            continue;
        }
        // `src/billing` reads as `billing` inside its unit; the ID keeps
        // the whole path.
        let name = r.name.strip_prefix("src/").unwrap_or(&r.name);
        let mut n = Node::new(id, Kind::Package, name);
        n.parent = Some(parent.id.clone());
        n.description = r.detail.clone();
        n.repo = parent.repo.clone();
        n.layer = parent.layer.clone();
        n.provenance = vec![Provenance {
            source: if r.source == Source::Declared {
                Source::Declared
            } else {
                Source::Inferred
            },
            by: Some(r.by.clone()),
            evidence: vec![r.evidence.clone()],
            confidence: None,
        }];
        added.push(n);
    }
    let count = added.len();
    g.nodes.extend(added);
    count
}

/// A nested part belongs to its root's domain.
pub fn inherit_domains(g: &mut Graph) {
    let roots: Vec<(usize, Option<String>)> = g
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.parent.is_some())
        .map(|(i, n)| {
            let root = g.root_of(&n.id);
            (i, g.node(root).and_then(|r| r.domain.clone()))
        })
        .collect();
    for (i, domain) in roots {
        g.nodes[i].domain = domain;
        g.nodes[i].attrs.insert("domain_from".into(), "parent");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosetta_ir::{Evidence, SCHEMA_VERSION};

    fn id(s: &str) -> Id {
        Id::parse(s).unwrap()
    }

    #[test]
    fn modules_become_parts_inside_their_unit() {
        let mut api = Node::new(id("svc:shop-api"), Kind::Service, "Shop API");
        api.domain = Some("shop".into());
        let mut far = Node::new(id("svc:elsewhere"), Kind::Service, "Elsewhere");
        far.stub = true;
        let mut g = Graph {
            schema: SCHEMA_VERSION,
            nodes: vec![api, far],
            edges: vec![],
            variants: vec![],
        };
        let module = |part: &str, name: &str| Record {
            kind: RecordKind::Module,
            part: Some(id(part)),
            name: name.into(),
            detail: Some("3 source files".into()),
            targets: vec![],
            via: None,
            source: Source::Inferred,
            by: "code".into(),
            evidence: Evidence {
                file: format!("api/src/{name}/index.ts"),
                repo: None,
                line: None,
                end_line: None,
                excerpt: None,
                anchor: None,
            },
        };
        let records = vec![
            module("svc:shop-api", "orders"),
            module("svc:shop-api", "Billing Core"),
            module("svc:shop-api", "orders"),
            module("svc:elsewhere", "x"),
            module("svc:gone", "y"),
        ];
        assert_eq!(nest_modules(&mut g, &records), 2);
        inherit_domains(&mut g);
        g.validate().unwrap();
        let orders = g.node(&id("mod:shop-api/orders")).unwrap();
        assert_eq!(orders.parent, Some(id("svc:shop-api")));
        assert_eq!(orders.domain.as_deref(), Some("shop"));
        assert_eq!(orders.description.as_deref(), Some("3 source files"));
        assert!(g.node(&id("mod:shop-api/billing-core")).is_some());
        assert_eq!(g.nodes.len(), 4);
    }
}
