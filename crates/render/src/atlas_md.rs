//! `ATLAS.md` v2 (E11.1, E11.2): the map as a document, generated from the
//! same bundle the viewer draws, so people and agents read the same map.
//!
//! - **Context**: who uses the product and which external services it
//!   relies on, with why; a Mermaid context diagram.
//! - **Containers and hosting**: each domain's parts, where they run and
//!   why; a Mermaid container diagram.
//! - **Tours**: numbered steps and a sequence diagram each.
//! - **Decisions**, and the **glossary**'s published terms.
//!
//! Only accepted content appears: proposed reasons and terms wait for
//! review (D7). Parts on hidden layers (such as `delivery`) and hidden
//! parts are left out. The document is deterministic, so `rosetta check`
//! compares it like any other generated output (`[outputs] atlas`).

use crate::tours;
use rosetta_ir::{Edge, Graph, Kind, Node};
use rosetta_serve::Bundle;
use rosetta_serve::bundle::{NoteKind, Status};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Text safe inside a quoted Mermaid label.
fn label(s: &str) -> String {
    one_line(s)
        .replace('"', "#quot;")
        .replace('<', "#lt;")
        .replace('>', "#gt;")
}

/// A Mermaid node ID from a part ID.
fn mid(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

/// Escape a Markdown table cell.
fn cell(s: &str) -> String {
    one_line(s).replace('|', "\\|")
}

fn shape(n: &Node, text: &str) -> String {
    let t = label(text);
    match n.kind {
        Kind::Datastore | Kind::Cache => format!("[(\"{t}\")]"),
        Kind::Queue => format!("[/\"{t}\"/]"),
        Kind::ObjectStorage => format!("[(\"{t}\")]"),
        Kind::Function => format!("{{{{\"{t}\"}}}}"),
        Kind::Actor => format!("([\"{t}\"])"),
        Kind::External => format!("[\"{t}\"]"),
        _ => format!("[\"{t}\"]"),
    }
}

/// Parts with each one's children straight after it, and how deep each
/// is nested among the parts given. A part whose parent is not among them
/// is a root.
fn tree_order<'a>(parts: &[&'a Node]) -> Vec<(&'a Node, usize)> {
    fn walk<'a>(n: &'a Node, depth: usize, parts: &[&'a Node], out: &mut Vec<(&'a Node, usize)>) {
        out.push((n, depth));
        if depth > 32 {
            return;
        }
        for k in parts.iter().filter(|k| k.parent.as_ref() == Some(&n.id)) {
            walk(k, depth + 1, parts, out);
        }
    }
    let mut out = Vec::new();
    for n in parts {
        let root = n
            .parent
            .as_ref()
            .is_none_or(|p| !parts.iter().any(|x| &x.id == p));
        if root {
            walk(n, 0, parts, &mut out);
        }
    }
    out
}

/// A part's attributes as one phrase: `mass 2.3 kg; type revolute`.
fn facts(n: &Node) -> String {
    n.attrs
        .iter()
        .filter(|(k, _)| k.as_str() != "domain_from")
        .map(|(k, v)| format!("{} {v}", k.replace('_', " ")))
        .collect::<Vec<_>>()
        .join("; ")
}

struct Doc<'a> {
    b: &'a Bundle,
    shown: BTreeMap<&'a str, &'a Node>,
}

impl<'a> Doc<'a> {
    fn new(b: &'a Bundle) -> Doc<'a> {
        let on = |layer: &str| b.view.layers.get(layer).copied().unwrap_or(false);
        let shown = b
            .graph
            .nodes
            .iter()
            .filter(|n| !b.view.hidden.iter().any(|h| h == n.id.as_str()))
            .filter(|n| n.layer.as_deref().is_none_or(on))
            .map(|n| (n.id.as_str(), n))
            .collect();
        Doc { b, shown }
    }

    fn flows(&self) -> impl Iterator<Item = &'a Edge> + '_ {
        self.b
            .graph
            .edges
            .iter()
            .filter(|e| e.kind.is_flow())
            .filter(|e| {
                self.shown.contains_key(e.from.as_str()) && self.shown.contains_key(e.to.as_str())
            })
    }

    /// Accepted reasons of a kind about a part.
    fn notes(&self, id: &str, kind: NoteKind) -> Vec<&'a rosetta_serve::bundle::Note> {
        self.b
            .notes
            .iter()
            .filter(|n| {
                n.kind == kind && n.status == Status::Accepted && n.targets.iter().any(|t| t == id)
            })
            .collect()
    }

    fn why(&self, id: &str) -> String {
        self.notes(id, NoteKind::Why)
            .iter()
            .map(|n| one_line(&n.text))
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn hosts(&self, id: &str) -> Vec<String> {
        let envs: BTreeMap<&str, &rosetta_ir::Variant> = self
            .b
            .graph
            .variants
            .iter()
            .map(|e| (e.id.as_str(), e))
            .collect();
        // Where it runs first, then where it is released.
        let mut on: Vec<&&rosetta_ir::Variant> = self
            .b
            .graph
            .edges
            .iter()
            .filter(|e| e.kind.to_axis().is_some() && e.from.as_str() == id)
            .filter_map(|e| envs.get(e.to.as_str()))
            .collect();
        on.sort_by_key(|e| (e.is_channel(), e.name.as_str(), e.region()));
        let mut out: Vec<String> = on
            .into_iter()
            .map(|e| {
                [Some(e.name.as_str()), e.region()]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .collect();
        out.dedup();
        out
    }

    fn internal(n: &Node) -> bool {
        !matches!(n.kind, Kind::Actor | Kind::External)
    }

    /// Who uses the product and what it relies on.
    fn context(&self) -> String {
        let product = &self.b.product.name;
        let mut s = String::from("flowchart LR\n");
        let _ = writeln!(
            s,
            "  SYS[\"{}\"]",
            label(&format!("{product} (this product)"))
        );
        let mut links: BTreeMap<(String, String), BTreeSet<&str>> = BTreeMap::new();
        for e in self.flows() {
            let (a, b) = (self.shown[e.from.as_str()], self.shown[e.to.as_str()]);
            let side = |n: &Node| {
                if Self::internal(n) {
                    "SYS".to_string()
                } else {
                    mid(n.id.as_str())
                }
            };
            let (x, y) = (side(a), side(b));
            if x != y {
                links.entry((x, y)).or_default().insert(e.kind.as_str());
            }
        }
        let used: BTreeSet<&String> = links.keys().flat_map(|(a, b)| [a, b]).collect();
        let outside: Vec<&&Node> = self.shown.values().filter(|n| !Self::internal(n)).collect();
        for n in outside.iter().filter(|n| n.kind == Kind::Actor) {
            let _ = writeln!(s, "  {}{}", mid(n.id.as_str()), shape(n, &n.name));
        }
        let ext: Vec<&&&Node> = outside
            .iter()
            .filter(|n| n.kind == Kind::External && used.contains(&mid(n.id.as_str())))
            .collect();
        if !ext.is_empty() {
            s.push_str("  subgraph externals[\"External services\"]\n");
            for n in ext {
                let cat = n
                    .attrs
                    .get("category")
                    .map(|c| format!(" ({c})"))
                    .unwrap_or_default();
                let _ = writeln!(
                    s,
                    "    {}{}",
                    mid(n.id.as_str()),
                    shape(n, &format!("{}{cat}", n.name))
                );
            }
            s.push_str("  end\n");
        }
        for ((a, b), kinds) in links {
            let _ = writeln!(
                s,
                "  {a} -->|\"{}\"| {b}",
                kinds.into_iter().collect::<Vec<_>>().join(", ")
            );
        }
        s
    }

    /// One part of the containers diagram. A part with parts inside it is
    /// a box around them.
    fn container(&self, s: &mut String, n: &Node, all: &[&Node], indent: usize) {
        let hosts = self.hosts(n.id.as_str());
        let sub = [n.kind.as_str().replace('_', " ")]
            .into_iter()
            .chain(hosts.first().cloned())
            .collect::<Vec<_>>()
            .join(" · ");
        let pad = "  ".repeat(indent);
        let text = format!("{} [{sub}]", n.name);
        let kids: Vec<&Node> = all
            .iter()
            .copied()
            .filter(|k| k.parent.as_ref() == Some(&n.id))
            .collect();
        if kids.is_empty() || indent > 12 {
            let _ = writeln!(s, "{pad}{}{}", mid(n.id.as_str()), shape(n, &text));
            return;
        }
        let _ = writeln!(
            s,
            "{pad}subgraph {}[\"{}\"]",
            mid(n.id.as_str()),
            label(&text)
        );
        for k in kids {
            self.container(s, k, all, indent + 1);
        }
        let _ = writeln!(s, "{pad}end");
    }

    /// Domains and their parts, and how they connect.
    fn containers(&self) -> String {
        let mut s = String::from("flowchart LR\n");
        let mut by: BTreeMap<String, Vec<&Node>> = BTreeMap::new();
        for n in self.shown.values().filter(|n| Self::internal(n)) {
            by.entry(n.domain.clone().unwrap_or_else(|| "~".into()))
                .or_default()
                .push(n);
        }
        let name_of = |d: &str| {
            self.b
                .domains
                .iter()
                .find(|x| x.id == d)
                .map(|x| x.name.clone())
                .unwrap_or_else(|| {
                    if d == "~" {
                        "Unassigned".into()
                    } else {
                        d.to_string()
                    }
                })
        };
        for (d, parts) in &by {
            let _ = writeln!(s, "  subgraph D_{}[\"{}\"]", mid(d), label(&name_of(d)));
            for (n, depth) in tree_order(parts) {
                // A part is drawn where its parent opens, not beside it.
                if depth == 0 {
                    self.container(&mut s, n, parts, 2);
                }
            }
            s.push_str("  end\n");
        }
        for n in self.shown.values().filter(|n| !Self::internal(n)) {
            if self.flows().any(|e| e.from == n.id || e.to == n.id) {
                let _ = writeln!(s, "  {}{}", mid(n.id.as_str()), shape(n, &n.name));
            }
        }
        let mut seen: BTreeMap<(&str, &str), (BTreeSet<&str>, bool)> = BTreeMap::new();
        for e in self.flows() {
            let x = seen
                .entry((e.from.as_str(), e.to.as_str()))
                .or_insert((BTreeSet::new(), true));
            x.0.insert(e.kind.as_str());
            x.1 &= e.is_inferred();
        }
        for ((a, b), (kinds, inferred)) in seen {
            let arrow = if inferred { "-.->" } else { "-->" };
            let _ = writeln!(
                s,
                "  {} {arrow}|\"{}\"| {}",
                mid(a),
                kinds.into_iter().collect::<Vec<_>>().join(", "),
                mid(b)
            );
        }
        s
    }
}

pub fn markdown(b: &Bundle) -> String {
    let d = Doc::new(b);
    let product = &b.product.name;
    let mut s = String::from(
        "<!-- Generated by `rosetta atlas build`. Do not edit: change the code or .rosetta/ and rebuild. -->\n",
    );
    let _ = write!(s, "# {product}\n\n");
    if let Some(desc) = &b.product.description {
        let _ = write!(s, "{}\n\n", one_line(desc));
    }
    // Software has people, third parties and hosting; other subjects are
    // described by what they are made of.
    let software = b.profiles.iter().any(|p| p.id == rosetta_profile::DEFAULT);
    if software {
        s.push_str("This is how the product works, generated from its code, infrastructure and `.rosetta/`. Reasons and terms appear once a person has accepted them.\n\n");
    } else {
        s.push_str("This is how the product is put together, generated from its source files and `.rosetta/`. Reasons and terms appear once a person has accepted them.\n\n");
    }

    // Context.
    let context = software
        || d.shown
            .values()
            .any(|n| matches!(n.kind, Kind::Actor | Kind::External));
    if context {
        s.push_str("## Context\n\nWho uses it, and the external services it relies on.\n\n");
        let _ = write!(s, "```mermaid\n{}```\n\n", d.context());
        let people: Vec<&&Node> = d.shown.values().filter(|n| n.kind == Kind::Actor).collect();
        if !people.is_empty() {
            s.push_str("### People\n\n");
            for n in people {
                let w = d.why(n.id.as_str());
                let _ = writeln!(
                    s,
                    "- **{}** (`{}`){}",
                    n.name,
                    n.id,
                    if w.is_empty() {
                        String::new()
                    } else {
                        format!(": {w}")
                    }
                );
            }
            s.push('\n');
        }
        let ext: Vec<&&Node> = d
            .shown
            .values()
            .filter(|n| n.kind == Kind::External)
            .collect();
        if !ext.is_empty() {
            s.push_str("### External services\n\n| Service | Category | Why |\n|---|---|---|\n");
            for n in ext {
                let _ = writeln!(
                    s,
                    "| {} (`{}`) | {} | {} |",
                    cell(&n.name),
                    n.id,
                    n.attrs.get("category").map(|v| v.as_str()).unwrap_or("–"),
                    cell(&d.why(n.id.as_str()))
                );
            }
            s.push('\n');
        }
    }

    // Containers and hosting.
    if software {
        s.push_str("## Containers and hosting\n\nWhat runs, where, and why, by domain.\n\n");
    } else {
        s.push_str("## Parts\n\nWhat it is made of, and why, by domain.\n\n");
    }
    let _ = write!(s, "```mermaid\n{}```\n\n", d.containers());
    let mut by: BTreeMap<String, Vec<&Node>> = BTreeMap::new();
    for n in d.shown.values().filter(|n| Doc::internal(n)) {
        by.entry(n.domain.clone().unwrap_or_else(|| "~".into()))
            .or_default()
            .push(n);
    }
    for (dom, parts) in &by {
        let info = b.domains.iter().find(|x| &x.id == dom);
        let title = info.map(|x| x.name.clone()).unwrap_or_else(|| {
            if dom == "~" {
                "Unassigned".into()
            } else {
                dom.clone()
            }
        });
        let _ = write!(s, "### {title}\n\n");
        if let Some(desc) = info.and_then(|x| x.description.as_deref()) {
            let _ = write!(s, "{}\n\n", one_line(desc));
        }
        if let Some(o) = info.filter(|x| !x.owners.is_empty()) {
            let _ = write!(s, "Owners: {}.\n\n", o.owners.join(", "));
        }
        if software {
            s.push_str("| Part | Kind | Runs on | Why |\n|---|---|---|---|\n");
        } else {
            s.push_str("| Part | Kind | Facts | Why |\n|---|---|---|---|\n");
        }
        for (n, depth) in tree_order(parts) {
            let _ = writeln!(
                s,
                "| {}{} (`{}`) | {} | {} | {} |",
                "↳ ".repeat(depth),
                cell(&n.name),
                n.id,
                n.kind.as_str().replace('_', " "),
                if software {
                    cell(&d.hosts(n.id.as_str()).join("; "))
                } else {
                    cell(&facts(n))
                },
                cell(&d.why(n.id.as_str()))
            );
        }
        s.push('\n');
        let hosting: Vec<String> = parts
            .iter()
            .flat_map(|n| {
                d.notes(n.id.as_str(), NoteKind::Hosting)
                    .into_iter()
                    .map(move |h| {
                        format!(
                            "- **{}** on {}: {}",
                            n.name,
                            h.host.as_deref().unwrap_or("?"),
                            one_line(&h.text)
                        )
                    })
            })
            .collect();
        if !hosting.is_empty() {
            let _ = write!(
                s,
                "Why it runs where it runs:\n\n{}\n\n",
                hosting.join("\n")
            );
        }
    }

    // Tours.
    if !b.tours.is_empty() {
        s.push_str("## Tours\n\n");
        let g: &Graph = &b.graph;
        for t in &b.tours {
            let _ = write!(s, "### {}\n\n", one_line(&t.title));
            if let Some(desc) = &t.description {
                let _ = write!(s, "{}\n\n", one_line(desc));
            }
            let steps: Vec<tours::Step> = t
                .steps
                .iter()
                .map(|st| tours::Step {
                    target: &st.target,
                    title: st.title.as_deref(),
                    text: &st.text,
                })
                .collect();
            s.push_str(&tours::steps_markdown(&steps, g));
            let _ = write!(s, "\n```mermaid\n{}```\n\n", tours::sequence(&steps, g));
        }
    }

    // Decisions.
    let decisions: Vec<&rosetta_serve::bundle::Note> = b
        .notes
        .iter()
        .filter(|n| n.kind == NoteKind::Decision && n.status == Status::Accepted)
        .collect();
    if !decisions.is_empty() {
        s.push_str("## Decisions\n\n");
        for n in decisions {
            let superseded = n.state == Some(rosetta_serve::bundle::DecisionState::Superseded);
            let _ = writeln!(
                s,
                "- **{}**{} ({}, {}): {} About: {}.",
                one_line(n.title.as_deref().unwrap_or("Decision")),
                if superseded { " *(superseded)*" } else { "" },
                n.by,
                n.date,
                one_line(&n.text),
                n.targets
                    .iter()
                    .map(|t| format!("`{t}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        s.push('\n');
    }

    // Glossary: published terms only.
    let terms: Vec<&rosetta_serve::bundle::TermInfo> = b
        .terms
        .iter()
        .filter(|t| t.status == Status::Accepted && !t.definition.trim().is_empty())
        .filter(|t| {
            t.refs.iter().any(|r| {
                d.shown.contains_key(r.as_str()) || b.graph.nodes.iter().any(|n| n.id.as_str() == r)
            })
        })
        .collect();
    if !terms.is_empty() {
        s.push_str("## Glossary\n\n");
        for t in terms {
            let _ = writeln!(
                s,
                "- **{}**: {} ({})",
                t.term,
                one_line(&t.definition),
                t.refs
                    .iter()
                    .map(|r| format!("`{r}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        s.push('\n');
    }
    s
}
