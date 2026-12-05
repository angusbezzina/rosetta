//! The semantic map diff (E4.3): what a change does to the map.
//!
//! [`diff`] compares two built atlases (each a [`Shape`] plus the curated
//! [`Notes`] from its overlay) and reports, in a stable order:
//!
//! | Section | Reports |
//! |---|---|
//! | Parts | added, removed, renamed (the old ID is now an alias; or one part of the same kind and name, or of the same kind and mostly the same connections, replaced it), changed kind, name, domain or layer |
//! | Hosting | a part that moved to other variants, or started or stopped running on one |
//! | Edges | added, removed; an inferred edge whose confidence changed, or that became declared (or the reverse) |
//! | Environments | added, removed, changed provider, account, region or stage |
//! | Notes | whys, decisions, hosting reasons and glossary terms added, removed, changed or accepted |
//!
//! Renames are followed before anything else is compared, so renaming a
//! part shows as one rename, not a removal, an addition and a dozen edges.

use crate::shape::{EdgeKey, EdgeShape, PartShape, Shape};
use rosetta_overlay::Overlay;
use rosetta_overlay::schema::Status;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// A curated statement from the overlay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Note {
    /// `why`, `decision`, `hosting` or `term`.
    pub kind: &'static str,
    /// The part (or for terms, the term) it is about.
    pub about: String,
    pub text: String,
    pub proposed: bool,
}

/// Curated statements, keyed so the same statement matches across versions.
pub type Notes = BTreeMap<String, Note>;

/// The notes of an overlay. Whys are keyed by target and text (a part may
/// have several); decisions by domain and id; hosting reasons by target and
/// host; terms by spelling.
pub fn notes(o: &Overlay) -> Notes {
    let mut out = Notes::new();
    let proposed = |s: Status| s == Status::Proposed;
    for d in &o.domains {
        let dom = d.value.id.get_ref();
        for w in &d.value.whys {
            let t = w.target.get_ref();
            out.insert(
                format!("why {t} {}", w.text.trim()),
                Note {
                    kind: "why",
                    about: t.clone(),
                    text: w.text.trim().to_string(),
                    proposed: proposed(w.status),
                },
            );
        }
        for dec in &d.value.decisions {
            let targets: Vec<&str> = dec.targets.iter().map(|t| t.get_ref().as_str()).collect();
            out.insert(
                format!("decision {dom}/{}", dec.id.get_ref()),
                Note {
                    kind: "decision",
                    about: if targets.is_empty() {
                        dom.clone()
                    } else {
                        targets.join(", ")
                    },
                    text: format!(
                        "{}{}",
                        dec.title.trim(),
                        if dec.state == rosetta_overlay::schema::DecisionState::Superseded {
                            " (superseded)"
                        } else {
                            ""
                        }
                    ),
                    proposed: proposed(dec.status),
                },
            );
        }
        for h in &d.value.hosting {
            let t = h.target.get_ref();
            out.insert(
                format!("hosting {t} {}", h.host),
                Note {
                    kind: "hosting",
                    about: t.clone(),
                    text: format!("on {}: {}", h.host, h.reason.trim()),
                    proposed: proposed(h.status),
                },
            );
        }
    }
    if let Some(g) = &o.glossary {
        for t in &g.value.terms {
            let term = t.term.get_ref();
            out.insert(
                format!("term {}", term.to_lowercase()),
                Note {
                    kind: "term",
                    about: term.clone(),
                    text: t.definition.trim().to_string(),
                    proposed: proposed(t.status),
                },
            );
        }
    }
    out
}

/// A built atlas: the shape and the notes about it.
#[derive(Debug, Clone, Default)]
pub struct Atlas {
    pub shape: Shape,
    pub notes: Notes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Added,
    Removed,
    Renamed,
    Moved,
    Changed,
    Accepted,
}

impl Op {
    fn sigil(self) -> &'static str {
        match self {
            Op::Added => "+",
            Op::Removed => "-",
            Op::Renamed => ">",
            Op::Moved => "~",
            Op::Changed => "~",
            Op::Accepted => "✓",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Change {
    pub op: Op,
    /// The part, edge (`from kind to`), environment or note subject.
    pub id: String,
    /// What changed, for people.
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MapDiff {
    pub parts: Vec<Change>,
    pub hosting: Vec<Change>,
    pub edges: Vec<Change>,
    pub variants: Vec<Change>,
    pub notes: Vec<Change>,
}

impl MapDiff {
    pub fn is_empty(&self) -> bool {
        self.sections().iter().all(|(_, c)| c.is_empty())
    }

    /// Whether the shape (not just notes) changed.
    pub fn shape_changed(&self) -> bool {
        !(self.parts.is_empty()
            && self.hosting.is_empty()
            && self.edges.is_empty()
            && self.variants.is_empty())
    }

    pub fn sections(&self) -> [(&'static str, &[Change]); 5] {
        [
            ("Parts", &self.parts),
            ("Hosting", &self.hosting),
            ("Edges", &self.edges),
            ("Environments", &self.variants),
            ("Whys and decisions", &self.notes),
        ]
    }

    /// One line: what changed, counted.
    pub fn summary(&self) -> String {
        if self.is_empty() {
            return "No change to the map.".into();
        }
        let mut bits = Vec::new();
        let count = |cs: &[Change], op: Op| cs.iter().filter(|c| c.op == op).count();
        let plural =
            |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        for (op, word) in [
            (Op::Added, "added"),
            (Op::Removed, "removed"),
            (Op::Renamed, "renamed"),
            (Op::Changed, "changed"),
        ] {
            let n = count(&self.parts, op);
            if n > 0 {
                bits.push(format!("{} {word}", plural(n, "part", "parts")));
            }
        }
        if !self.hosting.is_empty() {
            bits.push(plural(
                self.hosting.len(),
                "hosting change",
                "hosting changes",
            ));
        }
        for (op, word) in [
            (Op::Added, "added"),
            (Op::Removed, "removed"),
            (Op::Changed, "changed"),
        ] {
            let n = count(&self.edges, op);
            if n > 0 {
                bits.push(format!("{} {word}", plural(n, "edge", "edges")));
            }
        }
        if !self.variants.is_empty() {
            bits.push(plural(
                self.variants.len(),
                "environment change",
                "environment changes",
            ));
        }
        if !self.notes.is_empty() {
            bits.push(plural(self.notes.len(), "note change", "note changes"));
        }
        bits.join(", ") + "."
    }

    /// GitHub-flavoured Markdown, for the PR comment.
    pub fn to_markdown(&self) -> String {
        let mut out = format!("**{}**\n", self.summary());
        for (title, changes) in self.sections() {
            if changes.is_empty() {
                continue;
            }
            out.push_str(&format!("\n#### {title}\n\n"));
            for c in changes {
                out.push_str(&format!(
                    "- {} `{}` {}\n",
                    match c.op {
                        Op::Added => "🟢 added",
                        Op::Removed => "🔴 removed",
                        Op::Renamed => "🔵 renamed",
                        Op::Moved => "🟠 moved",
                        Op::Changed => "🟡 changed",
                        Op::Accepted => "✅ accepted",
                    },
                    c.id,
                    md_escape(&c.text)
                ));
            }
        }
        out
    }
}

fn md_escape(s: &str) -> String {
    s.replace('<', "&lt;").replace('>', "&gt;")
}

impl fmt::Display for MapDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (title, changes) in self.sections() {
            if changes.is_empty() {
                continue;
            }
            writeln!(f, "{title}")?;
            for c in changes {
                if c.text.is_empty() {
                    writeln!(f, "  {} {}", c.op.sigil(), c.id)?;
                } else {
                    writeln!(f, "  {} {}: {}", c.op.sigil(), c.id, c.text)?;
                }
            }
        }
        writeln!(f, "{}", self.summary())
    }
}

fn describe_part(p: &PartShape) -> String {
    let mut s = format!("{} \"{}\"", p.kind, p.name);
    if let Some(d) = &p.domain {
        s.push_str(&format!(", domain {d}"));
    }
    if let Some(l) = &p.layer {
        s.push_str(&format!(", {l} layer"));
    }
    if let Some(i) = &p.inside {
        s.push_str(&format!(", inside {i}"));
    }
    s
}

fn describe_edge(e: &EdgeShape) -> String {
    match e.confidence {
        Some(c) => format!("inferred ~{c}%"),
        None => "declared".into(),
    }
}

/// Base IDs renamed in head: base ID -> head ID.
fn renames(base: &Shape, head: &Shape) -> BTreeMap<String, String> {
    let removed: Vec<&String> = base
        .parts
        .keys()
        .filter(|k| !head.parts.contains_key(*k))
        .collect();
    let added: Vec<&String> = head
        .parts
        .keys()
        .filter(|k| !base.parts.contains_key(*k))
        .collect();
    let mut out = BTreeMap::new();
    let mut taken = BTreeSet::new();
    // 1. The old ID is now an alias of a new part.
    for b in &removed {
        if let Some(h) = added
            .iter()
            .find(|h| head.parts[**h].aliases.iter().any(|a| a == *b))
        {
            out.insert((*b).clone(), (*h).clone());
            taken.insert((*h).clone());
        }
    }
    // 2. Exactly one part of the same kind and name went and came.
    let sig = |p: &PartShape| (p.kind.clone(), p.name.clone());
    let unmatched: Vec<&String> = removed
        .iter()
        .filter(|b| !out.contains_key(**b))
        .copied()
        .collect();
    for b in &unmatched {
        let s = sig(&base.parts[*b]);
        let gone: Vec<_> = removed
            .iter()
            .filter(|x| !out.contains_key(**x) && sig(&base.parts[**x]) == s)
            .collect();
        let came: Vec<_> = added
            .iter()
            .filter(|h| !taken.contains(**h) && sig(&head.parts[**h]) == s)
            .collect();
        if let ([_], [h]) = (gone.as_slice(), came.as_slice()) {
            out.insert((*b).clone(), (**h).clone());
            taken.insert((**h).clone());
        }
    }
    // 3. One part of the same kind with mostly the same connections (a
    //    rename that also changed the display name).
    let links = |s: &Shape, id: &str| -> BTreeSet<(bool, String, String)> {
        s.edges
            .keys()
            .filter_map(|k| {
                if k.from == id {
                    Some((true, k.kind.clone(), k.to.clone()))
                } else if k.to == id {
                    Some((false, k.kind.clone(), k.from.clone()))
                } else {
                    None
                }
            })
            .collect()
    };
    let similar = |b: &str, h: &str| {
        let (x, y) = (links(base, b), links(head, h));
        let both = x.intersection(&y).count();
        let either = x.union(&y).count();
        either > 0 && both * 2 >= either
    };
    let left: Vec<&String> = removed
        .iter()
        .filter(|b| !out.contains_key(**b))
        .copied()
        .collect();
    for b in &left {
        let kind = &base.parts[*b].kind;
        let fits: Vec<&&String> = added
            .iter()
            .filter(|h| !taken.contains(**h) && &head.parts[**h].kind == kind && similar(b, h))
            .collect();
        let rivals = left
            .iter()
            .filter(|x| &base.parts[**x].kind == kind)
            .filter(|x| fits.iter().any(|h| similar(x, h)))
            .count();
        if let ([h], 1) = (fits.as_slice(), rivals) {
            out.insert((*b).clone(), (**h).clone());
            taken.insert((**h).clone());
        }
    }
    out
}

/// What changed from `base` to `head`.
pub fn diff(base: &Atlas, head: &Atlas) -> MapDiff {
    let mut d = MapDiff::default();
    let (b, h) = (&base.shape, &head.shape);
    let renamed = renames(b, h);
    let to_head = |id: &str| renamed.get(id).cloned().unwrap_or_else(|| id.to_string());

    // Parts.
    for (id, p) in &h.parts {
        let was = renamed
            .iter()
            .find(|(_, to)| *to == id)
            .map(|(from, _)| from.as_str())
            .unwrap_or(id);
        let Some(old) = b.parts.get(was) else {
            let hosts = h.hosting().get(id.as_str()).map(|v| v.join(", "));
            d.parts.push(Change {
                op: Op::Added,
                id: id.clone(),
                text: describe_part(p)
                    + &hosts.map(|h| format!(", runs on {h}")).unwrap_or_default(),
            });
            continue;
        };
        if was != id {
            d.parts.push(Change {
                op: Op::Renamed,
                id: was.to_string(),
                text: format!("now {id}"),
            });
        }
        let mut what = Vec::new();
        let field = |name: &str, a: Option<&str>, z: Option<&str>, what: &mut Vec<String>| {
            if a != z {
                what.push(format!(
                    "{name} {} -> {}",
                    a.unwrap_or("(none)"),
                    z.unwrap_or("(none)")
                ));
            }
        };
        field("kind", Some(&old.kind), Some(&p.kind), &mut what);
        field("name", Some(&old.name), Some(&p.name), &mut what);
        field(
            "domain",
            old.domain.as_deref(),
            p.domain.as_deref(),
            &mut what,
        );
        field("layer", old.layer.as_deref(), p.layer.as_deref(), &mut what);
        field(
            "inside",
            old.inside.as_deref(),
            p.inside.as_deref(),
            &mut what,
        );
        if !what.is_empty() {
            d.parts.push(Change {
                op: Op::Changed,
                id: id.clone(),
                text: what.join("; "),
            });
        }
    }
    for (id, p) in &b.parts {
        if !h.parts.contains_key(id) && !renamed.contains_key(id) {
            d.parts.push(Change {
                op: Op::Removed,
                id: id.clone(),
                text: describe_part(p),
            });
        }
    }

    // Hosting, for parts in both.
    let (bh, hh) = (b.hosting(), h.hosting());
    let mut hosted: BTreeSet<String> = bh.keys().map(|k| to_head(k)).collect();
    hosted.extend(hh.keys().map(|k| k.to_string()));
    for id in hosted {
        let was = renamed
            .iter()
            .find(|(_, to)| **to == id)
            .map(|(from, _)| from.as_str())
            .unwrap_or(&id);
        if !(b.parts.contains_key(was) && h.parts.contains_key(&id)) {
            continue;
        }
        let before: Vec<&str> = bh.get(was).cloned().unwrap_or_default();
        let after: Vec<&str> = hh.get(id.as_str()).cloned().unwrap_or_default();
        if before == after {
            continue;
        }
        let gained: Vec<&str> = after
            .iter()
            .filter(|e| !before.contains(e))
            .copied()
            .collect();
        let lost: Vec<&str> = before
            .iter()
            .filter(|e| !after.contains(e))
            .copied()
            .collect();
        let (op, text) = match (lost.is_empty(), gained.is_empty()) {
            (true, _) => (
                Op::Added,
                format!(
                    "now {}runs on {}",
                    if before.is_empty() { "" } else { "also " },
                    gained.join(", ")
                ),
            ),
            (_, true) => (
                Op::Removed,
                format!("no longer runs on {}", lost.join(", ")),
            ),
            _ => (
                Op::Moved,
                format!("{} -> {}", before.join(", "), after.join(", ")),
            ),
        };
        d.hosting.push(Change { op, id, text });
    }

    // Edges, with base endpoints mapped through renames.
    let base_edges: BTreeMap<EdgeKey, &EdgeShape> = b
        .edges
        .iter()
        .filter(|(k, _)| !k.is_hosting())
        .map(|(k, v)| {
            (
                EdgeKey {
                    from: to_head(&k.from),
                    kind: k.kind.clone(),
                    to: to_head(&k.to),
                },
                v,
            )
        })
        .collect();
    for (k, e) in h.edges.iter().filter(|(k, _)| !k.is_hosting()) {
        match base_edges.get(k) {
            None => d.edges.push(Change {
                op: Op::Added,
                id: k.to_string(),
                text: describe_edge(e),
            }),
            Some(old) => {
                let mut what = Vec::new();
                if old.confidence != e.confidence {
                    what.push(format!("{} -> {}", describe_edge(old), describe_edge(e)));
                }
                if old.layer != e.layer {
                    what.push(format!(
                        "layer {} -> {}",
                        old.layer.as_deref().unwrap_or("(default)"),
                        e.layer.as_deref().unwrap_or("(default)")
                    ));
                }
                if !what.is_empty() {
                    d.edges.push(Change {
                        op: Op::Changed,
                        id: k.to_string(),
                        text: what.join("; "),
                    });
                }
            }
        }
    }
    for (k, e) in &base_edges {
        if !h.edges.contains_key(k) {
            d.edges.push(Change {
                op: Op::Removed,
                id: k.to_string(),
                text: describe_edge(e),
            });
        }
    }

    // Environments.
    for (id, e) in &h.variants {
        match b.variants.get(id) {
            None => d.variants.push(Change {
                op: Op::Added,
                id: id.clone(),
                text: env_text(e),
            }),
            Some(old) if old != e => d.variants.push(Change {
                op: Op::Changed,
                id: id.clone(),
                text: format!("{} -> {}", env_text(old), env_text(e)),
            }),
            Some(_) => {}
        }
    }
    for (id, e) in &b.variants {
        if !h.variants.contains_key(id) {
            d.variants.push(Change {
                op: Op::Removed,
                id: id.clone(),
                text: env_text(e),
            });
        }
    }

    d.notes = diff_notes(&base.notes, &head.notes, &to_head);

    for v in [
        &mut d.parts,
        &mut d.hosting,
        &mut d.edges,
        &mut d.variants,
        &mut d.notes,
    ] {
        v.sort_by(|a, b| (&a.id, a.op).cmp(&(&b.id, b.op)));
    }
    d
}

fn env_text(e: &crate::shape::EnvShape) -> String {
    let parts: Vec<&str> = [&e.provider, &e.account, &e.region, &e.stage]
        .into_iter()
        .filter_map(|x| x.as_deref())
        .collect();
    if parts.is_empty() {
        "(no details)".into()
    } else {
        parts.join(" / ")
    }
}

fn note_text(n: &Note) -> String {
    let p = if n.proposed { " (proposed)" } else { "" };
    format!("{} on {}: \"{}\"{p}", n.kind, n.about, n.text)
}

fn diff_notes(base: &Notes, head: &Notes, to_head: &dyn Fn(&str) -> String) -> Vec<Change> {
    // Re-key base notes through renames so a renamed part keeps its whys.
    let rekey = |k: &str, n: &Note| -> (String, Note) {
        if matches!(n.kind, "why" | "hosting") {
            let about = to_head(&n.about);
            let k = k.replacen(&n.about, &about, 1);
            (k, Note { about, ..n.clone() })
        } else {
            (k.to_string(), n.clone())
        }
    };
    let base: Notes = base.iter().map(|(k, n)| rekey(k, n)).collect();
    let mut out = Vec::new();
    let mut gone: Vec<(&String, &Note)> = base
        .iter()
        .filter(|(k, _)| !head.contains_key(*k))
        .collect();
    for (k, n) in head {
        match base.get(k) {
            Some(old) if old.proposed && !n.proposed && old.text == n.text => out.push(Change {
                op: Op::Accepted,
                id: n.about.clone(),
                text: note_text(n),
            }),
            Some(old) if old.text != n.text => out.push(Change {
                op: Op::Changed,
                id: n.about.clone(),
                text: format!("{}: \"{}\" -> \"{}\"", n.kind, old.text, n.text),
            }),
            Some(_) => {}
            None => {
                // A why whose text changed is keyed anew: pair it with the
                // one removed why on the same part.
                let pair = gone
                    .iter()
                    .position(|(_, o)| o.kind == n.kind && o.about == n.about && n.kind == "why");
                let single = gone
                    .iter()
                    .filter(|(_, o)| o.kind == n.kind && o.about == n.about)
                    .count()
                    == 1;
                match pair.filter(|_| single) {
                    Some(i) => {
                        let (_, o) = gone.remove(i);
                        out.push(Change {
                            op: Op::Changed,
                            id: n.about.clone(),
                            text: format!("why: \"{}\" -> \"{}\"", o.text, n.text),
                        });
                    }
                    None => out.push(Change {
                        op: Op::Added,
                        id: n.about.clone(),
                        text: note_text(n),
                    }),
                }
            }
        }
    }
    for (_, n) in gone {
        out.push(Change {
            op: Op::Removed,
            id: n.about.clone(),
            text: note_text(n),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::EnvShape;

    fn part(kind: &str, name: &str, domain: &str) -> PartShape {
        PartShape {
            kind: kind.into(),
            name: name.into(),
            domain: Some(domain.into()),
            ..Default::default()
        }
    }

    fn edge(s: &str) -> EdgeKey {
        EdgeKey::parse(s).unwrap()
    }

    fn base() -> Atlas {
        let mut s = Shape::default();
        s.parts
            .insert("svc:web".into(), part("frontend", "web", "shop"));
        s.parts
            .insert("svc:api".into(), part("service", "api", "shop"));
        s.parts
            .insert("store:db".into(), part("datastore", "db", "shop"));
        s.edges
            .insert(edge("svc:web calls svc:api"), EdgeShape::default());
        s.edges.insert(
            edge("svc:api reads store:db"),
            EdgeShape {
                confidence: Some(65),
                layer: None,
            },
        );
        s.edges
            .insert(edge("svc:api runs_on env:heroku"), EdgeShape::default());
        s.variants.insert("env:heroku".into(), EnvShape::default());
        let mut notes = Notes::new();
        notes.insert(
            "why svc:web Customers shop here.".into(),
            Note {
                kind: "why",
                about: "svc:web".into(),
                text: "Customers shop here.".into(),
                proposed: true,
            },
        );
        Atlas { shape: s, notes }
    }

    #[test]
    fn no_change_is_empty() {
        let d = diff(&base(), &base());
        assert!(d.is_empty());
        assert_eq!(d.summary(), "No change to the map.");
    }

    #[test]
    fn renames_moves_and_confidence_read_as_such() {
        let mut head = base();
        let s = &mut head.shape;
        // Rename svc:web -> svc:storefront (joined: old ID is an alias).
        let mut web = s.parts.remove("svc:web").unwrap();
        web.aliases.push("svc:web".into());
        s.parts.insert("svc:storefront".into(), web);
        s.edges.remove(&edge("svc:web calls svc:api"));
        s.edges
            .insert(edge("svc:storefront calls svc:api"), EdgeShape::default());
        // Move the API to Fly.
        s.edges.remove(&edge("svc:api runs_on env:heroku"));
        s.edges
            .insert(edge("svc:api runs_on env:fly"), EdgeShape::default());
        s.variants.insert("env:fly".into(), EnvShape::default());
        // The read is now declared; a new external appears.
        s.edges
            .insert(edge("svc:api reads store:db"), EdgeShape::default());
        s.parts
            .insert("ext:stripe".into(), part("external", "Stripe", "shop"));
        s.edges.insert(
            edge("svc:api calls ext:stripe"),
            EdgeShape {
                confidence: Some(80),
                layer: None,
            },
        );
        // The why is accepted.
        let n = head.notes.values_mut().next().unwrap();
        n.proposed = false;
        let mut notes = Notes::new();
        let n = head.notes.values().next().unwrap().clone();
        notes.insert(
            "why svc:storefront Customers shop here.".into(),
            Note {
                about: "svc:storefront".into(),
                ..n
            },
        );
        head.notes = notes;

        let d = diff(&base(), &head);
        let text = d.to_string();
        assert_eq!(
            text,
            "\
Parts
  + ext:stripe: external \"Stripe\", domain shop
  > svc:web: now svc:storefront
Hosting
  ~ svc:api: env:heroku -> env:fly
Edges
  + svc:api calls ext:stripe: inferred ~80%
  ~ svc:api reads store:db: inferred ~65% -> declared
Environments
  + env:fly: (no details)
Whys and decisions
  ✓ svc:storefront: why on svc:storefront: \"Customers shop here.\"
1 part added, 1 part renamed, 1 hosting change, 1 edge added, 1 edge changed, 1 environment change, 1 note change.
"
        );
        assert!(
            d.to_markdown()
                .contains("- 🟠 moved `svc:api` env:heroku -&gt; env:fly")
        );
    }

    #[test]
    fn removals_and_field_changes() {
        let mut head = base();
        head.shape.parts.remove("store:db");
        head.shape.edges.remove(&edge("svc:api reads store:db"));
        head.shape.parts.get_mut("svc:api").unwrap().domain = Some("billing".into());
        head.notes.clear();
        let d = diff(&base(), &head);
        let ids: Vec<(Op, &str)> = d
            .parts
            .iter()
            .chain(&d.edges)
            .chain(&d.notes)
            .map(|c| (c.op, c.id.as_str()))
            .collect();
        assert_eq!(
            ids,
            [
                (Op::Removed, "store:db"),
                (Op::Changed, "svc:api"),
                (Op::Removed, "svc:api reads store:db"),
                (Op::Removed, "svc:web"),
            ]
        );
        assert_eq!(d.parts[1].text, "domain shop -> billing");
    }
}
