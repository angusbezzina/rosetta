//! Questions about the map, answered as JSON (E11.3), for people at a
//! terminal and agents over MCP (E11.4). Every answer comes from the same
//! bundle the viewer draws, so people and agents read the same map.
//!
//! | Question | Answers |
//! |---|---|
//! | `part X` | what X is: kind, domain, owners, hosting, reasons, vocabulary, evidence |
//! | `hosting X` | where X runs and why: variants, hosting reasons, IaC evidence first |
//! | `callers X` / `calls X` | what calls X / what X calls, with inferred edges marked |
//! | `blast X [--down] [--hops N]` | what breaks if X fails: everything that depends on it, by hop |
//! | `owner X` | who owns X: `owned_by` edges, else the domain's code owners |
//! | `owns TEAM` | what a team owns |
//! | `flow X` | what happens at X: the tour about it, else the requests and data it sets off |
//! | `externals [--data]` | external services, and which receive data from parts that hold it |
//! | `search TEXT` | parts matching a name, ID or alias |
//!
//! Parts are named by ID, alias or name; an ambiguous name lists the
//! choices instead of guessing.

use crate::Bundle;
use rosetta_ir::{Edge, EdgeKind, Kind, Node};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// A question.
#[derive(Debug, Clone)]
pub enum Ask {
    Part(String),
    Hosting(String),
    Callers(String),
    Calls(String),
    Blast {
        part: String,
        down: bool,
        hops: usize,
    },
    Owner(String),
    Owns(String),
    Flow(String),
    Externals {
        data: bool,
    },
    Search(String),
    Tours,
}

fn is_inferred(e: &Edge) -> bool {
    e.is_inferred()
}

fn edge_json(e: &Edge, other: &Node) -> Value {
    let mut v = json!({"id": other.id, "name": other.name, "kind": other.kind, "edge": e.kind});
    if is_inferred(e) {
        v["inferred"] = json!(true);
        if let Some(c) = e.confidence() {
            v["confidence"] = json!(c);
        }
    }
    v
}

/// The bundle, indexed.
pub struct Atlas<'a> {
    pub b: &'a Bundle,
    nodes: BTreeMap<&'a str, &'a Node>,
    alias: BTreeMap<&'a str, &'a str>,
}

impl<'a> Atlas<'a> {
    pub fn new(b: &'a Bundle) -> Atlas<'a> {
        let mut nodes = BTreeMap::new();
        let mut alias = BTreeMap::new();
        for n in &b.graph.nodes {
            nodes.insert(n.id.as_str(), n);
            for a in &n.aliases {
                alias.insert(a.as_str(), n.id.as_str());
            }
        }
        Atlas { b, nodes, alias }
    }

    fn hidden(&self, id: &str) -> bool {
        self.b.view.hidden.iter().any(|h| h == id)
    }

    /// Parts matching text, best first.
    pub fn search(&self, q: &str) -> Vec<&'a Node> {
        let q = q.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let mut scored: Vec<(u8, &Node)> = Vec::new();
        for n in &self.b.graph.nodes {
            if self.hidden(n.id.as_str()) {
                continue;
            }
            let name = n.name.to_lowercase();
            let id = n.id.as_str().to_lowercase();
            let slug = n.id.slug().to_lowercase();
            let s = if name == q || id == q || slug == q {
                0
            } else if name.starts_with(&q) || slug.starts_with(&q) {
                1
            } else if name.contains(&q) || id.contains(&q) {
                2
            } else if n.aliases.iter().any(|a| a.as_str().contains(&q)) {
                3
            } else if n
                .description
                .as_deref()
                .is_some_and(|d| d.to_lowercase().contains(&q))
            {
                4
            } else {
                continue;
            };
            scored.push((s, n));
        }
        scored.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then(a.1.name.cmp(&b.1.name))
                .then(a.1.id.cmp(&b.1.id))
        });
        scored.into_iter().map(|(_, n)| n).collect()
    }

    /// A part by ID, alias or unambiguous name.
    pub fn part(&self, q: &str) -> Result<&'a Node, String> {
        if let Some(n) = self.nodes.get(q) {
            return Ok(n);
        }
        if let Some(id) = self.alias.get(q) {
            return Ok(self.nodes[id]);
        }
        let found = self.search(q);
        let exact: Vec<&&Node> = found
            .iter()
            .filter(|n| n.name.eq_ignore_ascii_case(q) || n.id.slug().eq_ignore_ascii_case(q))
            .collect();
        match (exact.len(), found.len()) {
            (1, _) => Ok(exact[0]),
            (_, 1) => Ok(found[0]),
            (_, 0) => Err(format!("no part matches `{q}`")),
            _ => Err(format!(
                "`{q}` matches several parts: {}",
                found
                    .iter()
                    .take(8)
                    .map(|n| n.id.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }

    fn out<'s>(&'s self, id: &'s str) -> impl Iterator<Item = &'a Edge> + 's {
        self.b
            .graph
            .edges
            .iter()
            .filter(move |e| e.from.as_str() == id)
    }

    fn into<'s>(&'s self, id: &'s str) -> impl Iterator<Item = &'a Edge> + 's {
        self.b
            .graph
            .edges
            .iter()
            .filter(move |e| e.to.as_str() == id)
    }

    fn hosts(&self, id: &str) -> Vec<Value> {
        let envs: BTreeMap<&str, &rosetta_ir::Variant> = self
            .b
            .graph
            .variants
            .iter()
            .map(|e| (e.id.as_str(), e))
            .collect();
        self.out(id)
            .filter(|e| e.kind.to_axis().is_some())
            .filter_map(|e| envs.get(e.to.as_str()))
            .map(|e| {
                json!({"env": e.id, "name": e.name, "provider": e.provider(), "account": e.account(), "region": e.region(), "stage": e.stage(), "axis": e.axis})
            })
            .collect()
    }

    fn notes(&self, id: &str, kind: Option<crate::bundle::NoteKind>) -> Vec<Value> {
        self.b
            .notes
            .iter()
            .filter(|n| n.targets.iter().any(|t| t == id || self.alias.get(t.as_str()) == Some(&id)))
            .filter(|n| kind.is_none_or(|k| n.kind == k))
            .map(|n| {
                let mut v = json!({"kind": n.kind, "text": n.text, "by": n.by, "date": n.date, "status": n.status, "at": format!("{}:{}", n.file, n.line)});
                if let Some(t) = &n.title {
                    v["title"] = json!(t);
                }
                if let Some(h) = &n.host {
                    v["host"] = json!(h);
                }
                if !n.stale.is_empty() {
                    v["stale"] = json!(n.stale);
                }
                v
            })
            .collect()
    }

    fn owners(&self, n: &Node) -> (Vec<String>, &'static str) {
        let via: Vec<String> = self
            .out(n.id.as_str())
            .filter(|e| e.kind == EdgeKind::OwnedBy)
            .map(|e| {
                self.nodes
                    .get(e.to.as_str())
                    .map_or(e.to.to_string(), |o| o.name.clone())
            })
            .collect();
        if !via.is_empty() {
            return (via, "owned_by");
        }
        let d = self
            .b
            .domains
            .iter()
            .find(|d| Some(&d.id) == n.domain.as_ref());
        (
            d.map(|d| d.owners.clone()).unwrap_or_default(),
            "codeowners",
        )
    }

    fn evidence(&self, n: &Node) -> Vec<String> {
        let mut ev: Vec<(u8, String)> = n
            .provenance
            .iter()
            .flat_map(|p| p.evidence.iter())
            .map(|e| {
                let f = e.file.to_lowercase();
                let rank = if f.ends_with(".tf") || f.contains("pulumi") {
                    0
                } else if f.contains("compose")
                    || f.contains("k8s")
                    || f.contains("fly.toml")
                    || f.contains("vercel")
                {
                    1
                } else {
                    2
                };
                (
                    rank,
                    format!(
                        "{}{}",
                        e.file,
                        e.line.map(|l| format!(":{l}")).unwrap_or_default()
                    ),
                )
            })
            .collect();
        ev.sort();
        ev.dedup();
        ev.into_iter().map(|(_, s)| s).take(10).collect()
    }

    fn brief(&self, id: &str) -> Value {
        match self.nodes.get(id) {
            Some(n) => json!({"id": n.id, "name": n.name, "kind": n.kind}),
            None => json!({"id": id}),
        }
    }

    /// Parts reachable over request and data edges, by hop.
    fn reach(&self, id: &str, down: bool, hops: usize) -> Vec<(String, usize, String)> {
        let mut seen: BTreeMap<String, (usize, String)> = BTreeMap::new();
        let mut q = VecDeque::from([(id.to_string(), 0usize)]);
        seen.insert(id.to_string(), (0, String::new()));
        while let Some((cur, hop)) = q.pop_front() {
            if hop >= hops {
                continue;
            }
            let edges: Vec<&Edge> = if down {
                self.out(&cur).filter(|e| e.kind.is_flow()).collect()
            } else {
                self.into(&cur).filter(|e| e.kind.is_flow()).collect()
            };
            for e in edges {
                let next = if down {
                    e.to.to_string()
                } else {
                    e.from.to_string()
                };
                if !seen.contains_key(&next) {
                    seen.insert(
                        next.clone(),
                        (hop + 1, format!("{} {} {}", e.from, e.kind, e.to)),
                    );
                    q.push_back((next, hop + 1));
                }
            }
        }
        let mut out: Vec<(String, usize, String)> = seen
            .into_iter()
            .filter(|(k, _)| k != id)
            .map(|(k, (h, via))| (k, h, via))
            .collect();
        out.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        out
    }

    pub fn answer(&self, ask: &Ask) -> Result<Value, String> {
        match ask {
            Ask::Search(q) => Ok(json!({
                "question": "search", "query": q,
                "parts": self.search(q).into_iter().take(20).map(|n| json!({"id": n.id, "name": n.name, "kind": n.kind, "domain": n.domain})).collect::<Vec<_>>()
            })),
            Ask::Part(q) => {
                let n = self.part(q)?;
                let (owners, from) = self.owners(n);
                let terms: Vec<Value> = self
                    .b
                    .terms
                    .iter()
                    .filter(|t| t.refs.iter().any(|r| r == n.id.as_str()))
                    .map(
                        |t| json!({"term": t.term, "definition": t.definition, "status": t.status}),
                    )
                    .collect();
                Ok(json!({
                    "question": "part", "id": n.id, "name": n.name, "kind": n.kind, "domain": n.domain,
                    "description": n.description, "owners": owners, "owners_from": from,
                    "runs_on": self.hosts(n.id.as_str()),
                    "reasons": self.notes(n.id.as_str(), None),
                    "calls": self.out(n.id.as_str()).filter(|e| e.kind.is_flow()).filter_map(|e| self.nodes.get(e.to.as_str()).map(|o| edge_json(e, o))).collect::<Vec<_>>(),
                    "called_by": self.into(n.id.as_str()).filter(|e| e.kind.is_flow()).filter_map(|e| self.nodes.get(e.from.as_str()).map(|o| edge_json(e, o))).collect::<Vec<_>>(),
                    "vocabulary": terms,
                    "evidence": self.evidence(n),
                }))
            }
            Ask::Hosting(q) => {
                let n = self.part(q)?;
                let hosts = self.hosts(n.id.as_str());
                let reasons = self.notes(n.id.as_str(), Some(crate::bundle::NoteKind::Hosting));
                let whys = self.notes(n.id.as_str(), Some(crate::bundle::NoteKind::Why));
                let summary = if hosts.is_empty() {
                    format!("No environment is recorded for {}.", n.name)
                } else {
                    format!(
                        "{} {} {}.",
                        n.name,
                        if hosts.iter().all(|h| h["axis"] == "channel") {
                            "is released on"
                        } else {
                            "runs on"
                        },
                        hosts
                            .iter()
                            .map(|h| h["name"].as_str().unwrap_or("?").to_string())
                            .collect::<Vec<_>>()
                            .join(" and ")
                    )
                };
                Ok(json!({
                    "question": "hosting", "part": self.brief(n.id.as_str()), "summary": summary,
                    "runs_on": hosts, "hosting_reasons": reasons, "whys": whys, "evidence": self.evidence(n),
                }))
            }
            Ask::Callers(q) | Ask::Calls(q) => {
                let n = self.part(q)?;
                let callers = matches!(ask, Ask::Callers(_));
                let list: Vec<Value> = if callers {
                    self.into(n.id.as_str())
                        .filter(|e| e.kind.is_flow())
                        .filter_map(|e| self.nodes.get(e.from.as_str()).map(|o| edge_json(e, o)))
                        .collect()
                } else {
                    self.out(n.id.as_str())
                        .filter(|e| e.kind.is_flow())
                        .filter_map(|e| self.nodes.get(e.to.as_str()).map(|o| edge_json(e, o)))
                        .collect()
                };
                Ok(
                    json!({"question": if callers { "callers" } else { "calls" }, "part": self.brief(n.id.as_str()), "parts": list}),
                )
            }
            Ask::Blast { part, down, hops } => {
                let n = self.part(part)?;
                let affected: Vec<Value> = self
                    .reach(n.id.as_str(), *down, *hops)
                    .into_iter()
                    .map(|(id, hop, via)| {
                        let mut v = self.brief(&id);
                        v["hop"] = json!(hop);
                        v["via"] = json!(via);
                        v
                    })
                    .collect();
                let summary = if *down {
                    format!(
                        "{} depends on {} part(s) within {hops} hops.",
                        n.name,
                        affected.len()
                    )
                } else {
                    format!(
                        "If {} fails, {} part(s) that depend on it may break, within {hops} hops.",
                        n.name,
                        affected.len()
                    )
                };
                Ok(
                    json!({"question": "blast", "part": self.brief(n.id.as_str()), "direction": if *down { "downstream" } else { "upstream" }, "hops": hops, "summary": summary, "affected": affected}),
                )
            }
            Ask::Owner(q) => {
                let n = self.part(q)?;
                let (owners, from) = self.owners(n);
                Ok(
                    json!({"question": "owner", "part": self.brief(n.id.as_str()), "owners": owners, "from": from, "domain": n.domain}),
                )
            }
            Ask::Owns(team) => {
                let t = team.trim().trim_start_matches('@').to_lowercase();
                let matches = |o: &str| {
                    let o = o.trim_start_matches('@').to_lowercase();
                    o == t
                        || o.ends_with(&format!("/{t}"))
                        || o.split('/').next() == Some(t.as_str())
                };
                let domains: Vec<&crate::bundle::DomainInfo> = self
                    .b
                    .domains
                    .iter()
                    .filter(|d| d.owners.iter().any(|o| matches(o)))
                    .collect();
                let mut parts: BTreeSet<&str> = self
                    .b
                    .graph
                    .nodes
                    .iter()
                    .filter(|n| {
                        n.domain
                            .as_ref()
                            .is_some_and(|d| domains.iter().any(|x| &x.id == d))
                    })
                    .map(|n| n.id.as_str())
                    .collect();
                for e in self
                    .b
                    .graph
                    .edges
                    .iter()
                    .filter(|e| e.kind == EdgeKind::OwnedBy)
                {
                    if self
                        .nodes
                        .get(e.to.as_str())
                        .is_some_and(|o| matches(&o.name) || matches(o.id.slug()))
                    {
                        parts.insert(e.from.as_str());
                    }
                }
                Ok(json!({
                    "question": "owns", "team": team,
                    "domains": domains.iter().map(|d| json!({"id": d.id, "name": d.name, "owners": d.owners})).collect::<Vec<_>>(),
                    "parts": parts.iter().map(|p| self.brief(p)).collect::<Vec<_>>(),
                }))
            }
            Ask::Flow(q) => {
                // A tour about it, by id or title, first.
                let ql = q.to_lowercase();
                if let Some(t) = self
                    .b
                    .tours
                    .iter()
                    .find(|t| t.id == ql || t.title.to_lowercase().contains(&ql))
                {
                    let steps: Vec<Value> = t
                        .steps
                        .iter()
                        .enumerate()
                        .map(|(i, s)| {
                            let mut v = self.brief(&s.target);
                            v["step"] = json!(i + 1);
                            v["title"] = json!(s.title);
                            v["text"] = json!(s.text);
                            v["condition"] = json!(s.condition);
                            v["gap"] = json!(s.gap);
                            if !self.b.redacted
                                && let Some(ev) = &s.evidence
                            {
                                v["evidence"] = json!(ev);
                            }
                            if !self.b.redacted
                                && let Some(e) = s.edge(&self.b.graph)
                            {
                                v["connection"] =
                                    json!([format!("{} {} {}", e.from, e.kind, e.to)]);
                                v["inferred"] = json!(e.is_inferred());
                                v["provenance"] = json!(e.provenance);
                                v["outcome"] = json!(s.outcome);
                            } else if s.via.is_some() {
                                v["title"] = Value::Null;
                                v["text"] = Value::Null;
                                v["unresolved"] =
                                    json!("Missing, withheld or ambiguous sourced connection");
                            } else {
                                v["order"] = json!("suggested");
                                v["outcome"] = json!(s.outcome);
                            }
                            v
                        })
                        .collect();
                    let mut flow = json!({"question": "flow", "tour": t.id, "title": t.title, "description": t.description, "steps": steps});
                    if t.suggested {
                        flow["suggested"] = json!(true);
                    }
                    return Ok(flow);
                }
                let n = self.part(q)?;
                let chain: Vec<Value> = self
                    .reach(n.id.as_str(), true, 4)
                    .into_iter()
                    .map(|(id, hop, via)| {
                        let mut v = self.brief(&id);
                        v["hop"] = json!(hop);
                        v["via"] = json!(via);
                        v
                    })
                    .collect();
                Ok(
                    json!({"question": "flow", "start": self.brief(n.id.as_str()), "summary": format!("No tour covers {}; these are the requests and data it sets off.", n.name), "steps": chain}),
                )
            }
            Ask::Externals { data } => {
                let stores: BTreeSet<&str> = self
                    .b
                    .graph
                    .nodes
                    .iter()
                    .filter(|n| {
                        matches!(
                            n.kind,
                            Kind::Datastore | Kind::Cache | Kind::ObjectStorage | Kind::Queue
                        )
                    })
                    .map(|n| n.id.as_str())
                    .collect();
                let mut out = Vec::new();
                for x in self
                    .b
                    .graph
                    .nodes
                    .iter()
                    .filter(|n| n.kind == Kind::External)
                {
                    // Parts that send to it (calls into it; or writes, publishes).
                    let senders: Vec<&Edge> = self
                        .into(x.id.as_str())
                        .filter(|e| {
                            matches!(
                                e.kind,
                                EdgeKind::Calls | EdgeKind::Writes | EdgeKind::Publishes
                            )
                        })
                        .collect();
                    let mut from = Vec::new();
                    for e in &senders {
                        // Data reaches the sender from stores it touches, or
                        // that its callers (up to two hops) touch and pass on.
                        let mut feeders: BTreeSet<String> = BTreeSet::from([e.from.to_string()]);
                        let mut frontier = vec![e.from.to_string()];
                        for _ in 0..2 {
                            let mut next = Vec::new();
                            for p in &frontier {
                                for c in self.into(p).filter(|c| {
                                    matches!(c.kind, EdgeKind::Calls | EdgeKind::Publishes)
                                }) {
                                    if feeders.insert(c.from.to_string()) {
                                        next.push(c.from.to_string());
                                    }
                                }
                            }
                            frontier = next;
                        }
                        let mut held: Vec<String> = feeders
                            .iter()
                            .flat_map(|p| {
                                self.out(p)
                                    .filter(|f| {
                                        matches!(f.kind, EdgeKind::Reads | EdgeKind::Writes)
                                            && stores.contains(f.to.as_str())
                                    })
                                    .map(|f| f.to.to_string())
                                    .collect::<Vec<_>>()
                            })
                            .collect();
                        held.sort();
                        held.dedup();
                        let mut v = self.brief(e.from.as_str());
                        v["edge"] = json!(e.kind);
                        if is_inferred(e) {
                            v["inferred"] = json!(true);
                        }
                        v["holds_data_from"] = json!(held);
                        from.push(v);
                    }
                    let receives = from.iter().any(|v| {
                        v["holds_data_from"]
                            .as_array()
                            .is_some_and(|a| !a.is_empty())
                    });
                    if *data && !receives {
                        continue;
                    }
                    out.push(json!({
                        "id": x.id, "name": x.name, "category": x.attrs.get("category"),
                        "receives_data": receives, "from": from,
                        "whys": self.notes(x.id.as_str(), Some(crate::bundle::NoteKind::Why)),
                    }));
                }
                Ok(json!({
                    "question": "externals",
                    "summary": if *data { "External services that parts holding data send to: they may receive that data." } else { "Every external service, and what sends to it." },
                    "externals": out,
                }))
            }
            Ask::Tours => Ok(json!({
                "question": "tours",
                "tours": self.b.tours.iter().map(|t| json!({"id": t.id, "title": t.title, "steps": t.steps.len()})).collect::<Vec<_>>(),
            })),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bundle::*;
    use rosetta_ir::{Graph, Id};

    fn id(s: &str) -> Id {
        Id::parse(s).unwrap()
    }

    fn bundle() -> Bundle {
        let mut g = Graph::default();
        g.nodes.push(Node::new(id("svc:app"), Kind::Service, "App"));
        g.nodes
            .push(Node::new(id("store:cache"), Kind::Cache, "Cache"));
        g.nodes
            .push(Node::new(id("store:db"), Kind::Datastore, "DB"));
        g.nodes
            .push(Node::new(id("ext:mailer"), Kind::External, "Mailer"));
        g.nodes
            .push(Node::new(id("ext:status"), Kind::External, "Status page"));
        g.nodes
            .push(Node::new(id("svc:web"), Kind::Frontend, "Web"));
        g.edges
            .push(Edge::new(id("svc:web"), EdgeKind::Calls, id("svc:app")));
        g.edges
            .push(Edge::new(id("svc:app"), EdgeKind::Reads, id("store:cache")));
        g.edges
            .push(Edge::new(id("svc:app"), EdgeKind::Writes, id("store:db")));
        g.edges
            .push(Edge::new(id("svc:app"), EdgeKind::Calls, id("ext:mailer")));
        g.edges
            .push(Edge::new(id("svc:web"), EdgeKind::Calls, id("ext:status")));
        let layouts = rosetta_layout::Layouts {
            logical: rosetta_layout::logical(&g, &Default::default(), None),
            deployment: rosetta_layout::deployment(&g, &Default::default()),
            body: None,
            poses: Default::default(),
        };
        build(
            g,
            layouts,
            &Inputs {
                root: std::path::Path::new("."),
                overlay: None,
                reviewed: &Default::default(),
                today: "2026-12-01",
                codeowners: None,
            },
        )
    }

    #[test]
    fn answers() {
        let b = bundle();
        let a = Atlas::new(&b);
        let r = a
            .answer(&Ask::Blast {
                part: "cache".into(),
                down: false,
                hops: 3,
            })
            .unwrap();
        let ids: Vec<&str> = r["affected"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            ["svc:app", "svc:web"],
            "what breaks if the cache fails"
        );
        let r = a.answer(&Ask::Externals { data: true }).unwrap();
        let ids: Vec<&str> = r["externals"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["ext:mailer"], "the status page receives no data");
        assert!(a.answer(&Ask::Hosting("nothing-like-it".into())).is_err());
        let r = a.answer(&Ask::Callers("App".into())).unwrap();
        assert_eq!(r["parts"][0]["id"], "svc:web");
    }
}
