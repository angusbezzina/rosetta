//! Domain assignment (E3.6): every part lands in a domain without config.
//!
//! The first rule that names a domain wins; `attrs.domain_from` records
//! which:
//!
//! | Rule | Domain |
//! |---|---|
//! | `overlay` | the `.rosetta/domains/<id>.toml` that lists the part (or one of its aliases) |
//! | `backstage` | the Backstage `system` the part belongs to |
//! | `namespace` | its Kubernetes namespace (`default` and `kube-*` do not count) |
//! | `compose` | its compose project (`attrs.compose_project`) |
//! | `repo` | its repo, in a multi-repo product (runtimes and stores only) |
//! | `folder` | the first segment of its code path, unless that is a generic container (`src`, `apps`, `services`, `packages`...); runtimes and stores only |
//! | `neighbours` | the most common domain among the parts it is connected to (ties: alphabetical) |
//! | `product` | the fallback for anything left: the product's name |
//!
//! Folder domains only count when the repo has at least two of them;
//! otherwise every part would sit alone in a domain named after itself.
//! Delivery-layer parts take their neighbours' domain only through
//! delivery edges, and fall back to the product like everything else.

use rosetta_ir::{Family, Graph, Id, Record, RecordKind, slugify};
use rosetta_overlay::Overlay;
use std::collections::{BTreeMap, BTreeSet};

/// Path segments that hold many parts rather than naming one area.
const GENERIC: &[&str] = &[
    "src",
    "app",
    "apps",
    "services",
    "service",
    "packages",
    "pkg",
    "cmd",
    "internal",
    "lib",
    "libs",
    "functions",
    "supabase",
    "infra",
    "modules",
    "deploy",
    "deployments",
    "k8s",
    "charts",
    "terraform",
    "server",
    "servers",
    "backend",
    "frontend",
    "web",
    "workers",
    "projects",
];

/// Assign `domain` to every node. `product` names the fallback domain.
pub fn assign_domains(g: &mut Graph, records: &[Record], overlay: Option<&Overlay>, product: &str) {
    let mut assigned: BTreeMap<Id, (String, &'static str)> = BTreeMap::new();
    let alias_of: BTreeMap<String, Id> = g
        .nodes
        .iter()
        .flat_map(|n| {
            std::iter::once((n.id.to_string(), n.id.clone()))
                .chain(n.aliases.iter().map(|a| (a.to_string(), n.id.clone())))
        })
        .collect();

    if let Some(o) = overlay {
        for (member, domain) in o.domain_of() {
            if let Some(id) = alias_of.get(member) {
                assigned.insert(id.clone(), (domain.to_string(), "overlay"));
            }
        }
    }
    for r in records.iter().filter(|r| r.kind == RecordKind::Domain) {
        let d = slugify(&r.name);
        for t in r.targets.iter().chain(r.part.iter()) {
            if let Some(id) = alias_of.get(t.as_str()) {
                assigned
                    .entry(id.clone())
                    .or_insert((d.clone(), "backstage"));
            }
        }
    }
    let repos: BTreeSet<&str> = g.nodes.iter().filter_map(|n| n.repo.as_deref()).collect();
    let folder = |path: &str| -> Option<String> {
        let first = path.split('/').next().filter(|s| !s.is_empty())?;
        (!GENERIC.contains(&first) && !first.starts_with('.')).then(|| slugify(first))
    };
    let folders: BTreeSet<(Option<&str>, String)> = g
        .nodes
        .iter()
        .filter_map(|n| Some((n.repo.as_deref(), folder(n.path.as_deref()?)?)))
        .collect();
    let folder_repos: BTreeMap<Option<&str>, usize> =
        folders.iter().fold(BTreeMap::new(), |mut m, (r, _)| {
            *m.entry(*r).or_default() += 1;
            m
        });
    for n in &g.nodes {
        if assigned.contains_key(&n.id) {
            continue;
        }
        let ns = n
            .attrs
            .get("namespace")
            .filter(|ns| *ns != "default" && !ns.starts_with("kube-"));
        // Vendors, people and delivery tooling belong with what they serve.
        let own = matches!(n.id.family(), Family::Svc | Family::Store) && n.layer.is_none();
        let pick = if let Some(ns) = ns {
            Some((slugify(ns), "namespace"))
        } else if let Some(p) = n.attrs.get("compose_project") {
            Some((slugify(p), "compose"))
        } else if let (Some(r), true, true) = (&n.repo, repos.len() > 1, own) {
            Some((slugify(r), "repo"))
        } else if !own {
            None
        } else {
            n.path
                .as_deref()
                .and_then(folder)
                .filter(|_| folder_repos.get(&n.repo.as_deref()).copied().unwrap_or(0) > 1)
                .map(|f| (f, "folder"))
        };
        if let Some(p) = pick {
            assigned.insert(n.id.clone(), p);
        }
    }

    // Neighbours, until nothing changes.
    let delivery = |id: &Id| {
        g.nodes
            .iter()
            .find(|n| &n.id == id)
            .is_some_and(|n| n.layer.is_some())
    };
    loop {
        let mut changed = false;
        for n in &g.nodes {
            if assigned.contains_key(&n.id) {
                continue;
            }
            let mut votes: BTreeMap<&str, usize> = BTreeMap::new();
            for e in &g.edges {
                let other = if e.from == n.id {
                    &e.to
                } else if e.to == n.id {
                    &e.from
                } else {
                    continue;
                };
                // Delivery tooling is grouped by what it ships, but it
                // does not pull product parts into its domain.
                if e.layer.is_some() && !delivery(&n.id) {
                    continue;
                }
                if let Some((d, _)) = assigned.get(other) {
                    *votes.entry(d.as_str()).or_default() += 1;
                }
            }
            let best = votes.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)));
            if let Some((d, _)) = best {
                let d = d.to_string();
                assigned.insert(n.id.clone(), (d, "neighbours"));
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    let fallback = slugify(product);
    let fallback = if fallback.is_empty() {
        "product".to_string()
    } else {
        fallback
    };
    for n in &mut g.nodes {
        let (d, from) = assigned
            .get(&n.id)
            .cloned()
            .unwrap_or((fallback.clone(), "product"));
        n.domain = Some(d);
        n.attrs.insert("domain_from".into(), from);
    }
    crate::nesting::inherit_domains(g);
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosetta_ir::{Edge, EdgeKind, Evidence, Kind, Node, Source};

    fn id(s: &str) -> Id {
        Id::parse(s).unwrap()
    }

    fn domains(g: &Graph) -> Vec<String> {
        g.nodes
            .iter()
            .map(|n| {
                format!(
                    "{} {} {}",
                    n.id,
                    n.domain.as_deref().unwrap(),
                    n.attrs["domain_from"]
                )
            })
            .collect()
    }

    #[test]
    fn rules_apply_in_order_and_everything_lands_somewhere() {
        let mut g = Graph::default();
        let mut cart = Node::new(id("svc:cart"), Kind::Service, "cart");
        cart.attrs.insert("namespace".into(), "larder");
        g.nodes.push(cart);
        g.nodes
            .push(Node::new(id("svc:orders"), Kind::Service, "orders"));
        g.nodes
            .push(Node::new(id("store:redis"), Kind::Cache, "redis"));
        g.nodes
            .push(Node::new(id("ext:stripe"), Kind::External, "stripe"));
        g.nodes
            .push(Node::new(id("ext:lonely"), Kind::External, "lonely"));
        g.edges.push(Edge::new(
            id("svc:cart"),
            EdgeKind::Reads,
            id("store:redis"),
        ));
        g.edges.push(Edge::new(
            id("svc:orders"),
            EdgeKind::Calls,
            id("ext:stripe"),
        ));
        let records = vec![Record {
            kind: RecordKind::Domain,
            part: None,
            name: "Checkout".into(),
            detail: None,
            targets: vec![id("svc:orders")],
            via: None,
            source: Source::Declared,
            by: "importers".into(),
            evidence: Evidence {
                file: "catalog-info.yaml".into(),
                repo: None,
                line: None,
                end_line: None,
                excerpt: None,
                anchor: None,
            },
        }];
        assign_domains(&mut g, &records, None, "Larder Shop");
        assert_eq!(
            domains(&g),
            [
                "svc:cart larder namespace",
                "svc:orders checkout backstage",
                "store:redis larder neighbours",
                "ext:stripe checkout neighbours",
                "ext:lonely larder-shop product",
            ]
        );
    }

    #[test]
    fn the_overlay_wins_and_may_name_a_part_by_an_alias() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::create_dir(dir.join("domains")).unwrap();
        std::fs::write(dir.join("atlas.toml"), "[product]\nname = \"Acme\"\n").unwrap();
        std::fs::write(
            dir.join("domains/billing.toml"),
            "id = \"billing\"\nname = \"Billing\"\nmembers = [\"svc:old-name\"]\n",
        )
        .unwrap();
        let overlay = rosetta_overlay::load(dir).unwrap();
        let mut g = Graph::default();
        let mut n = Node::new(id("svc:portal"), Kind::Service, "portal");
        n.aliases.push(id("svc:old-name"));
        n.attrs.insert("namespace".into(), "web");
        g.nodes.push(n);
        assign_domains(&mut g, &[], Some(&overlay), "Acme");
        assert_eq!(domains(&g), ["svc:portal billing overlay"]);
    }
}
