//! `rosetta check` (E4.2): the gate that fails when the atlas lies.
//!
//! | Rule | Default | Fails when |
//! |---|---|---|
//! | `schema` | error | an overlay file, the graph or `atlas.lock` is invalid, or there is no atlas |
//! | `dangling` | error | the overlay names a part, domain or boundary anchor that does not exist |
//! | `generated` | error | `atlas.lock` is missing, or a generated output (`[outputs]`) differs from regeneration |
//! | `unmapped` | error | IaC, compose, Kubernetes or a platform config deploys a runtime or store the atlas lacks |
//! | `new-external` | error | an external service joins the map without a why (D2) |
//! | `hosting-moved` | error | a part moved to other variants without a hosting reason naming the new one (D2) |
//! | `shape` | warn | anything else about the map changed and `atlas.lock` was not rebuilt |
//! | `boundary` | error | an edge crosses a `[[boundary]]` |
//! | `limit` | error | a measured attribute is outside a `[[limit]]` |
//! | `missing-why` | error | a part in a `check.why_required` family has no why |
//! | `stale` | warn | a reason is older than `check.stale_after_days`, or its part changed materially since review (E4.8) |
//! | `proposed` | warn | agent-written content still awaits review (D7) |
//! | `agent-approved` | error | agent-written content is `accepted` without a human `approved_by` (D7) |
//! | `glossary` | error | a part's name or curated copy (whys, decisions, hosting reasons, tours, definitions, agent output included) uses a word the glossary says to `avoid` (E10.5) |
//! | `unanchored` | warn | an accepted term names no part (`refs`), so GLOSSARY.md leaves it out (E10.3) |
//!
//! Severities are set per rule in `atlas.toml` (`[check.severity]`, each
//! `error`, `warn` or `off`). `new-external` and `hosting-moved` compare
//! against a reference shape: the base branch's lock in a PR (`--base`),
//! else the committed lock. That is D2: a code PR that adds a vendor or
//! moves hosting is blocked until it says why; other shape changes warn.
//!
//! ## Running it
//!
//! `rosetta check [ROOT] [--base REV] [--format text|json|markdown] [--strict]`
//!
//! It extracts ROOT afresh, loads `.rosetta/`, and exits 1 when an
//! error-severity finding remains (with `--strict`, any finding: the
//! nightly drift audit), 2 when it cannot run. Text findings read
//! `file:line:column: error[rule]: message`, pointing at the code or
//! overlay line to fix; Markdown is what the PR comment shows.
//!
//! ## Freshness (E4.8)
//!
//! A why, decision or hosting reason is `stale` when:
//!
//! - its `reviewed` date (else its `date`) is more than
//!   `check.stale_after_days` (default 365) days old; or
//! - its part changed materially since that review: another kind, other
//!   variants, or code whose fingerprint drifted more than
//!   `MATERIAL_BITS` (8) SimHash bits.
//!
//! `rosetta atlas build` records what each part looked like at its latest
//! review under `[reviewed]` in `parts.lock.toml`. `rosetta atlas reviewed
//! PART` sets `reviewed` to today on every reason about the part.

use crate::diff::{Atlas, Op, diff};
use crate::shape::{LOCK_FILE, Shape};
use rosetta_ir::{Diagnostic, EdgeKind, Family, Graph, Id, Node, Source};
use rosetta_overlay::Overlay;
use rosetta_overlay::relink::Reviewed;
use rosetta_overlay::schema::{Author, CHECK_RULES, Severity, Status};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

/// SimHash bits a part's content may drift before a reason about it is stale.
pub const MATERIAL_BITS: u32 = 8;

/// Extractors whose declared parts are deployments.
const DEPLOYERS: &[&str] = &["terraform", "compose", "kubernetes", "platform"];

pub fn default_severity(rule: &str) -> Severity {
    match rule {
        "shape" | "stale" | "proposed" | "unanchored" | "empty" => Severity::Warn,
        _ => Severity::Error,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub severity: Severity,
    pub rule: &'static str,
    pub at: Diagnostic,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sev = match self.severity {
            Severity::Error => "error",
            Severity::Warn => "warning",
            Severity::Off => "off",
        };
        let mut d = self.at.clone();
        d.message = format!("{sev}[{}]: {}", self.rule, d.message);
        write!(f, "{d}")
    }
}

#[derive(Serialize)]
struct FindingJson<'a> {
    rule: &'a str,
    severity: Severity,
    file: String,
    line: usize,
    column: usize,
    message: &'a str,
}

/// A file `rosetta atlas build` writes, with what it should contain.
#[derive(Debug, Clone)]
pub struct Generated {
    pub path: PathBuf,
    pub expected: String,
}

/// Everything a check looks at.
pub struct Input<'a> {
    /// The overlay directory (`<repo>/.rosetta`).
    pub dir: &'a Path,
    /// The graph built from the repo as it is now.
    pub graph: &'a Graph,
    /// The overlay, or why it failed to load. `None` when there is none.
    pub overlay: Option<Result<&'a Overlay, &'a [Diagnostic]>>,
    /// The committed `atlas.lock`, if any.
    pub lock: Option<&'a str>,
    /// The shape to judge additions against (the PR base's lock); `None`
    /// means the committed lock.
    pub reference: Option<Shape>,
    /// Generated outputs besides the lock.
    pub outputs: &'a [Generated],
    /// `[reviewed]` from `parts.lock.toml`.
    pub reviewed: &'a BTreeMap<String, Reviewed>,
    /// `YYYY-MM-DD`.
    pub today: &'a str,
}

struct Out {
    severity: BTreeMap<&'static str, Severity>,
    findings: Vec<Finding>,
}

impl Out {
    fn push(&mut self, rule: &'static str, at: Diagnostic) {
        let severity = self.severity[rule];
        if severity != Severity::Off {
            self.findings.push(Finding { severity, rule, at });
        }
    }
}

/// Why the map is empty, when no part of the product is on it. Actors and
/// third-party services alone do not make a map.
pub fn empty_map(g: &Graph) -> Option<String> {
    use rosetta_ir::Family;
    // In software, actors, third parties and bare modules are not the
    // product. Any part of another profile is.
    let own = |n: &&rosetta_ir::Node| {
        !n.stub
            && (n.kind.profile() != rosetta_profile::DEFAULT
                || matches!(n.id.family(), Family::Svc | Family::Store | Family::Pkg))
    };
    if g.nodes.iter().any(|n| own(&n)) {
        return None;
    }
    Some(
        "the map has no parts: Rosetta found nothing here that is hosted, released or has an \
         entry point (a Dockerfile, infrastructure or platform config, a binary, an app, a \
         published package). Run `rosetta extract` to see what it did find"
            .into(),
    )
}

/// Run every rule.
pub fn check(input: &Input) -> Vec<Finding> {
    let policy = match &input.overlay {
        Some(Ok(o)) => Some(&o.atlas.value.check),
        _ => None,
    };
    let mut out = Out {
        severity: CHECK_RULES
            .iter()
            .map(|r| {
                let s = policy
                    .and_then(|p| p.severity.get(*r).copied())
                    .unwrap_or_else(|| default_severity(r));
                (*r, s)
            })
            .collect(),
        findings: Vec::new(),
    };
    let g = input.graph;
    if let Err(errs) = g.validate() {
        for e in errs {
            out.push(
                "schema",
                Diagnostic::file(Path::new("(graph)"), e.to_string()),
            );
        }
    }
    let overlay = match &input.overlay {
        None => {
            out.push(
                "schema",
                Diagnostic::file(
                    &input.dir.join("atlas.toml"),
                    "no atlas here; run `rosetta init`",
                ),
            );
            return finish(out);
        }
        Some(Err(diags)) => {
            for d in diags.iter() {
                out.push("schema", d.clone());
            }
            return finish(out);
        }
        Some(Ok(o)) => *o,
    };

    for e in g.outside_profiles(&overlay.atlas.value.product.profile_ids()) {
        out.push(
            "schema",
            Diagnostic::file(&input.dir.join("atlas.toml"), e.to_string()),
        );
    }

    // empty: a map with nothing on it passes every other rule.
    if let Some(why) = empty_map(g) {
        out.push(
            "empty",
            Diagnostic::file(&input.dir.join("atlas.toml"), why),
        );
    }

    // dangling
    for d in overlay.check_against(g) {
        out.push("dangling", d);
    }
    let domains: BTreeSet<&str> = g
        .nodes
        .iter()
        .filter_map(|n| n.domain.as_deref())
        .chain(
            overlay
                .domains
                .iter()
                .map(|d| d.value.id.get_ref().as_str()),
        )
        .collect();
    let a = &overlay.atlas;
    for b in &a.value.boundaries {
        for s in std::iter::once(&b.from)
            .chain(std::iter::once(&b.to))
            .chain(&b.except)
        {
            let v = s.get_ref();
            if v != "*" && !v.contains(':') && !domains.contains(v.as_str()) {
                out.push(
                    "dangling",
                    Diagnostic::at(
                        &a.path,
                        &a.source,
                        Some(s.span()),
                        format!("boundary `{}`: no domain `{v}`", b.id.get_ref()),
                    ),
                );
            }
        }
    }

    // The lock: generated, unmapped, new-external, hosting-moved, shape.
    let head = Shape::of(g);
    let lock_path = input.dir.join(LOCK_FILE);
    let committed = match input.lock {
        None => {
            out.push(
                "generated",
                Diagnostic::file(
                    &lock_path,
                    "missing; run `rosetta atlas build` and commit it",
                ),
            );
            None
        }
        Some(text) => match Shape::from_lock(&lock_path, text) {
            Ok(s) => Some((s, text)),
            Err(d) => {
                out.push("schema", d);
                None
            }
        },
    };
    let whys: BTreeSet<&str> = overlay
        .domains
        .iter()
        .flat_map(|d| d.value.whys.iter().map(|w| w.target.get_ref().as_str()))
        .collect();
    let has_why = |n: &Node| {
        whys.contains(n.id.as_str()) || n.aliases.iter().any(|a| whys.contains(a.as_str()))
    };
    if let Some((lock, text)) = &committed {
        let now = diff(
            &Atlas {
                shape: lock.clone(),
                ..Default::default()
            },
            &Atlas {
                shape: head.clone(),
                ..Default::default()
            },
        );
        for c in now.parts.iter().filter(|c| c.op == Op::Added) {
            let Some(n) = Id::parse(&c.id).ok().and_then(|id| g.node(&id)) else {
                continue;
            };
            if !matches!(n.id.family(), Family::Svc | Family::Store) {
                continue;
            }
            if let Some(by) = deployed_by(n) {
                out.push(
                    "unmapped",
                    evidence_at(
                        input.dir,
                        n,
                        format!(
                            "`{}` is deployed ({by}) but is not in the atlas; run `rosetta atlas build` and commit .rosetta/{LOCK_FILE}",
                            n.id
                        ),
                    ),
                );
            }
        }
        if head.to_lock() != *text {
            let what = if now.shape_changed() {
                now.summary()
            } else {
                "details changed.".into()
            };
            out.push(
                "shape",
                Diagnostic::file(
                    &lock_path,
                    format!(
                        "out of date: the map changed ({}) Run `rosetta atlas build` and commit it, so reviewers see the change",
                        what.trim_end_matches('.')
                    ),
                ),
            );
        }
    }
    if let Some(reference) = input
        .reference
        .clone()
        .or_else(|| committed.as_ref().map(|(s, _)| s.clone()))
    {
        let d = diff(
            &Atlas {
                shape: reference,
                ..Default::default()
            },
            &Atlas {
                shape: head.clone(),
                ..Default::default()
            },
        );
        for c in d.parts.iter().filter(|c| c.op == Op::Added) {
            let Some(n) = Id::parse(&c.id).ok().and_then(|id| g.node(&id)) else {
                continue;
            };
            if n.id.family() == Family::Ext && n.layer.is_none() && !has_why(n) {
                let at = g
                    .edges
                    .iter()
                    .find(|e| e.to == n.id)
                    .and_then(|e| e.provenance.iter().flat_map(|p| &p.evidence).next())
                    .map(|ev| ev_diag(input.dir, ev))
                    .unwrap_or_else(|| evidence_at(input.dir, n, String::new()));
                out.push(
                    "new-external",
                    Diagnostic {
                        message: format!(
                            "new external service `{}` needs a why before it joins the map: add a [[why]] for it in the domain that uses it",
                            n.id
                        ),
                        ..at
                    },
                );
            }
        }
        let hosting: BTreeMap<&str, Vec<&str>> = overlay
            .domains
            .iter()
            .flat_map(|d| d.value.hosting.iter())
            .fold(BTreeMap::new(), |mut m, h| {
                m.entry(h.target.get_ref().as_str())
                    .or_default()
                    .push(h.host.as_str());
                m
            });
        for c in d.hosting.iter().filter(|c| c.op == Op::Moved) {
            let Some(n) = Id::parse(&c.id).ok().and_then(|id| g.node(&id)) else {
                continue;
            };
            let envs: Vec<&str> = head
                .hosting()
                .get(c.id.as_str())
                .cloned()
                .unwrap_or_default();
            let names: Vec<&str> = std::iter::once(n.id.as_str())
                .chain(n.aliases.iter().map(Id::as_str))
                .collect();
            let explained = names.iter().any(|t| {
                hosting.get(t).is_some_and(|hs| {
                    hs.iter().any(|h| {
                        envs.iter()
                            .any(|e| *e == *h || e.trim_start_matches("env:") == *h)
                    })
                })
            });
            if !explained {
                out.push(
                    "hosting-moved",
                    evidence_at(
                        input.dir,
                        n,
                        format!(
                            "`{}` moved ({}) without a reason: add a [[hosting]] with host = \"{}\"",
                            n.id,
                            c.text,
                            envs.first().map(|e| e.trim_start_matches("env:")).unwrap_or("")
                        ),
                    ),
                );
            }
        }
    }
    for o in input.outputs {
        let ok = std::fs::read_to_string(&o.path).is_ok_and(|t| t == o.expected);
        if !ok {
            out.push(
                "generated",
                Diagnostic::file(
                    &o.path,
                    "differs from what `rosetta atlas build` generates; rebuild and commit it",
                ),
            );
        }
    }

    // limit, the robot profile's own: a pose that sets a joint outside the
    // range its URDF declares.
    for v in g.variants.iter().filter(|v| v.axis == "pose") {
        for (joint, values) in &v.set {
            let (Some(n), Some(at)) = (
                g.node(joint),
                values
                    .get("position")
                    .and_then(|p| rosetta_ir::Quantity::parse(p)),
            ) else {
                continue;
            };
            for (key, wrong, word) in [
                ("upper", std::cmp::Ordering::Greater, "over"),
                ("lower", std::cmp::Ordering::Less, "under"),
            ] {
                let Some(bound) = n.attrs.get(key).and_then(|b| b.quantity()) else {
                    continue;
                };
                if at.compare(&bound) != Some(wrong) {
                    continue;
                }
                let msg = format!(
                    "pose `{}` sets {} to {at}, {word} its {key} limit of {bound}",
                    v.name, n.id
                );
                let d = v
                    .provenance
                    .iter()
                    .flat_map(|p| &p.evidence)
                    .next()
                    .map(|ev| Diagnostic {
                        message: msg.clone(),
                        ..ev_diag(input.dir, ev)
                    })
                    .unwrap_or_else(|| Diagnostic::file(&a.path, msg));
                out.push("limit", d);
            }
        }
    }

    // limit
    for l in &a.value.limits {
        let name = l.id.get_ref();
        let judge = |what: &str, value: &rosetta_ir::Value| -> Option<String> {
            let Some(q) = value.quantity() else {
                return Some(format!(
                    "{what}: `{}` is `{value}`, which is not a quantity (limit `{name}`)",
                    l.attr
                ));
            };
            for (bound, wrong, word) in [
                (&l.max, std::cmp::Ordering::Greater, "over"),
                (&l.min, std::cmp::Ordering::Less, "under"),
            ] {
                let Some(b) = bound.as_ref().and_then(|b| b.quantity()) else {
                    continue;
                };
                match q.compare(&b) {
                    None => {
                        return Some(format!(
                            "{what}: `{}` is {q}, which cannot be compared with {b} (limit `{name}`)",
                            l.attr
                        ));
                    }
                    Some(o) if o == wrong => {
                        return Some(format!(
                            "{what}: `{}` is {q}, {word} the limit of {b} (`{name}`): {}",
                            l.attr,
                            l.text.trim()
                        ));
                    }
                    _ => {}
                }
            }
            None
        };
        let place = |prov: &[rosetta_ir::Provenance], msg: String| {
            prov.iter()
                .flat_map(|p| &p.evidence)
                .next()
                .map(|ev| Diagnostic {
                    message: msg.clone(),
                    ..ev_diag(input.dir, ev)
                })
                .unwrap_or_else(|| Diagnostic::at(&a.path, &a.source, Some(l.id.span()), msg))
        };
        let s = &l.select;
        if let Some(kind) = s.connection {
            for e in g
                .edges
                .iter()
                .filter(|e| e.kind == kind && s.with.iter().all(|(k, v)| e.attrs.get(k) == Some(v)))
            {
                let Some(v) = e.attrs.get(&l.attr) else {
                    continue;
                };
                let what = format!("{} {} {}", e.from, e.kind, e.to);
                if let Some(msg) = judge(&what, v) {
                    out.push("limit", place(&e.provenance, msg));
                }
            }
            continue;
        }
        for n in &g.nodes {
            let chosen = s.kind.is_none_or(|k| n.kind == k)
                && s.with.iter().all(|(k, v)| n.attrs.get(k) == Some(v))
                && s.domain
                    .as_ref()
                    .is_none_or(|d| n.domain.as_deref() == Some(d.get_ref().as_str()))
                && (s.ids.is_empty()
                    || s.ids.iter().any(|i| {
                        n.id.as_str() == i.get_ref()
                            || n.aliases.iter().any(|a| a.as_str() == i.get_ref())
                    }));
            let Some(v) = n.attrs.get(&l.attr).filter(|_| chosen) else {
                continue;
            };
            if let Some(msg) = judge(n.id.as_str(), v) {
                out.push("limit", place(&n.provenance, msg));
            }
        }
    }

    // boundary
    for b in &a.value.boundaries {
        let resolve = |s: &str| -> BTreeSet<&Id> {
            g.nodes
                .iter()
                .filter(|n| {
                    if s.contains(':') {
                        n.id.as_str() == s || n.aliases.iter().any(|x| x.as_str() == s)
                    } else {
                        n.domain.as_deref() == Some(s)
                    }
                })
                .map(|n| &n.id)
                .collect()
        };
        let to = resolve(b.to.get_ref());
        let from = (b.from.get_ref() != "*").then(|| resolve(b.from.get_ref()));
        let except: BTreeSet<&Id> = b.except.iter().flat_map(|e| resolve(e.get_ref())).collect();
        let kinds: Vec<EdgeKind> = if b.kinds.is_empty() {
            // Every kind that carries requests, data or motion.
            EdgeKind::all().filter(|k| k.is_flow()).collect()
        } else {
            b.kinds.clone()
        };
        for e in &g.edges {
            let crosses = kinds.contains(&e.kind)
                && to.contains(&e.to)
                && !to.contains(&e.from)
                && from.as_ref().is_none_or(|f| f.contains(&e.from))
                && !except.contains(&e.from);
            if !crosses {
                continue;
            }
            let msg = format!(
                "{} {} {} crosses boundary `{}`: {}",
                e.from,
                e.kind,
                e.to,
                b.id.get_ref(),
                b.text.trim()
            );
            let at = e
                .provenance
                .iter()
                .flat_map(|p| &p.evidence)
                .next()
                .map(|ev| Diagnostic {
                    message: msg.clone(),
                    ..ev_diag(input.dir, ev)
                })
                .unwrap_or_else(|| Diagnostic::at(&a.path, &a.source, Some(b.id.span()), msg));
            out.push("boundary", at);
        }
    }

    // missing-why
    for fam in &a.value.check.why_required {
        for n in g
            .nodes
            .iter()
            .filter(|n| n.id.family().prefix() == fam.get_ref() && !n.stub && n.layer.is_none())
        {
            if !has_why(n) {
                out.push(
                    "missing-why",
                    Diagnostic::at(
                        &a.path,
                        &a.source,
                        Some(fam.span()),
                        format!(
                            "`{}` has no why (policy: every `{}` part needs one)",
                            n.id,
                            fam.get_ref()
                        ),
                    ),
                );
            }
        }
    }

    stale_and_proposed(&mut out, overlay, input);
    glossary(&mut out, overlay, g);
    finish(out)
}

/// Whether `text` uses `word` as a whole word (case-insensitive).
pub fn uses_word(text: &str, word: &str) -> bool {
    let t = text.to_lowercase();
    let w = word.to_lowercase();
    if w.is_empty() {
        return false;
    }
    let mut from = 0;
    while let Some(i) = t[from..].find(&w) {
        let at = from + i;
        let before = t[..at].chars().next_back();
        let after = t[at + w.len()..].chars().next();
        let wordy = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric());
        if !wordy(before) && !wordy(after) {
            return true;
        }
        from = at + w.len();
    }
    false
}

/// The glossary's rules (E10.5): words it says to avoid must not appear
/// in names or curated copy (agent output included); accepted terms need an
/// anchor to be published. Dangling anchors are the `dangling` rule.
fn glossary(out: &mut Out, overlay: &Overlay, g: &Graph) {
    let Some(gl) = &overlay.glossary else {
        return;
    };
    let avoid: Vec<(String, String)> = gl
        .value
        .terms
        .iter()
        .flat_map(|t| {
            t.avoid
                .iter()
                .map(|a| (a.clone(), t.term.get_ref().clone()))
        })
        .collect();
    for t in &gl.value.terms {
        if t.status == Status::Accepted && t.refs.is_empty() {
            out.push(
                "unanchored",
                Diagnostic::at(
                    &gl.path,
                    &gl.source,
                    Some(t.term.span()),
                    format!(
                        "`{}` names no part (`refs`), so GLOSSARY.md leaves it out",
                        t.term.get_ref()
                    ),
                ),
            );
        }
    }
    if avoid.is_empty() {
        return;
    }
    let say = |word: &str, term: &str, what: &str| {
        format!("{what} says `{word}`; the glossary says `{term}`")
    };
    for n in &g.nodes {
        for (word, term) in &avoid {
            if uses_word(&n.name, word) {
                out.push(
                    "glossary",
                    evidence_at(
                        out_dir(overlay),
                        n,
                        say(word, term, &format!("part `{}`'s name", n.id)),
                    ),
                );
            }
        }
    }
    for d in &overlay.domains {
        let at = |span: std::ops::Range<usize>, msg: String| {
            Diagnostic::at(&d.path, &d.source, Some(span), msg)
        };
        let mut copy: Vec<(std::ops::Range<usize>, String, bool)> = Vec::new();
        copy.push((d.value.id.span(), d.value.name.clone(), false));
        for w in &d.value.whys {
            copy.push((w.target.span(), w.text.clone(), w.author == Author::Agent));
        }
        for dec in &d.value.decisions {
            copy.push((
                dec.id.span(),
                format!("{} {}", dec.title, dec.text),
                dec.author == Author::Agent,
            ));
        }
        for h in &d.value.hosting {
            copy.push((h.target.span(), h.reason.clone(), h.author == Author::Agent));
        }
        for (span, text, agent) in copy {
            for (word, term) in &avoid {
                if uses_word(&text, word) {
                    let what = if agent { "agent-written copy" } else { "copy" };
                    out.push("glossary", at(span.clone(), say(word, term, what)));
                }
            }
        }
    }
    for t in &overlay.tours {
        for s in &t.value.steps {
            for (word, term) in &avoid {
                let text = format!("{} {}", s.title.as_deref().unwrap_or_default(), s.text);
                if uses_word(&text, word) {
                    out.push(
                        "glossary",
                        Diagnostic::at(
                            &t.path,
                            &t.source,
                            Some(s.target.span()),
                            say(word, term, "a tour step"),
                        ),
                    );
                }
            }
        }
    }
    for t in &gl.value.terms {
        for (word, term) in &avoid {
            if term != t.term.get_ref() && uses_word(&t.definition, word) {
                out.push(
                    "glossary",
                    Diagnostic::at(
                        &gl.path,
                        &gl.source,
                        Some(t.term.span()),
                        say(
                            word,
                            term,
                            &format!("the definition of `{}`", t.term.get_ref()),
                        ),
                    ),
                );
            }
        }
    }
}

fn out_dir(o: &Overlay) -> &Path {
    o.atlas.path.parent().unwrap_or(Path::new(".rosetta"))
}

fn finish(mut out: Out) -> Vec<Finding> {
    out.findings.sort();
    out.findings.dedup();
    out.findings
}

fn deployed_by(n: &Node) -> Option<&str> {
    n.provenance
        .iter()
        .filter(|p| p.source == Source::Declared)
        .filter_map(|p| p.by.as_deref())
        .find(|b| DEPLOYERS.contains(b))
}

fn ev_diag(dir: &Path, ev: &rosetta_ir::Evidence) -> Diagnostic {
    let root = dir.parent().unwrap_or(Path::new("."));
    Diagnostic {
        path: root.join(&ev.file),
        line: ev.line.unwrap_or(0) as usize,
        column: 0,
        message: String::new(),
    }
}

/// A diagnostic at a part's first declared evidence.
fn evidence_at(dir: &Path, n: &Node, message: String) -> Diagnostic {
    let ev = n
        .provenance
        .iter()
        .filter(|p| p.source == Source::Declared)
        .chain(&n.provenance)
        .flat_map(|p| &p.evidence)
        .next();
    match ev {
        Some(ev) => Diagnostic {
            message,
            ..ev_diag(dir, ev)
        },
        None => Diagnostic::file(&dir.join(LOCK_FILE), message),
    }
}

/// Days since 1970-01-01 of a `YYYY-MM-DD` date.
pub fn days(date: &str) -> Option<i64> {
    let mut it = date.get(..10)?.split('-');
    let y: i64 = it.next()?.parse().ok()?;
    let m: i64 = it.next()?.parse().ok()?;
    let d: i64 = it.next()?.parse().ok()?;
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Why `target` changed materially since `r` was recorded, if it did.
pub fn material_change(g: &Graph, target: &str, r: &Reviewed) -> Option<String> {
    let now = Reviewed::now(g, target, r.date.clone())?;
    if now.kind != r.kind {
        return Some(format!("kind {} -> {}", r.kind, now.kind));
    }
    if now.hosts != r.hosts {
        return Some(format!(
            "hosting {} -> {}",
            if r.hosts.is_empty() {
                "(none)".into()
            } else {
                r.hosts.join(", ")
            },
            if now.hosts.is_empty() {
                "(none)".into()
            } else {
                now.hosts.join(", ")
            }
        ));
    }
    if let (Some(a), Some(b)) = (&r.fingerprint, &now.fingerprint)
        && a.distance(b) > MATERIAL_BITS
    {
        return Some("its code changed substantially".into());
    }
    None
}

fn stale_and_proposed(out: &mut Out, overlay: &Overlay, input: &Input) {
    let max_age = i64::from(overlay.atlas.value.check.stale_after_days);
    let today = days(input.today);
    for d in &overlay.domains {
        let at = |span: std::ops::Range<usize>, msg: String| {
            Diagnostic::at(&d.path, &d.source, Some(span), msg)
        };
        // (span, what, targets, date, reviewed, status, author, approved_by)
        let mut items = Vec::new();
        for w in &d.value.whys {
            items.push((
                w.target.span(),
                "why",
                vec![w.target.get_ref().as_str()],
                &w.date,
                w.reviewed.as_ref(),
                w.status,
                w.author,
                w.approved_by.as_deref(),
            ));
        }
        for h in &d.value.hosting {
            items.push((
                h.target.span(),
                "hosting reason",
                vec![h.target.get_ref().as_str()],
                &h.date,
                h.reviewed.as_ref(),
                h.status,
                h.author,
                h.approved_by.as_deref(),
            ));
        }
        for dec in &d.value.decisions {
            items.push((
                dec.id.span(),
                "decision",
                dec.targets.iter().map(|t| t.get_ref().as_str()).collect(),
                &dec.date,
                dec.reviewed.as_ref(),
                dec.status,
                dec.author,
                dec.approved_by.as_deref(),
            ));
        }
        for (span, what, targets, date, reviewed, status, author, approved) in items {
            let eff = reviewed.unwrap_or(date).to_string();
            let about = targets.join(", ");
            if let (Some(t), Some(e)) = (today, days(&eff))
                && t - e > max_age
            {
                out.push(
                    "stale",
                    at(
                        span.clone(),
                        format!(
                            "{what} about {about} was last reviewed {eff}, over {max_age} days ago; confirm it and set `reviewed`"
                        ),
                    ),
                );
            }
            for t in &targets {
                if let Some(r) = input.reviewed.get(*t)
                    && let Some(why) = material_change(input.graph, t, r)
                {
                    out.push(
                        "stale",
                        at(
                            span.clone(),
                            format!(
                                "`{t}` changed since this {what} was reviewed ({why}); confirm it and set `reviewed`"
                            ),
                        ),
                    );
                }
            }
            if status == Status::Proposed {
                out.push(
                    "proposed",
                    at(
                        span.clone(),
                        format!(
                            "proposed {what} about {about} awaits review (`rosetta atlas accept`)"
                        ),
                    ),
                );
            }
            if author == Author::Agent && status == Status::Accepted && approved.is_none() {
                out.push(
                    "agent-approved",
                    at(
                        span,
                        format!(
                            "agent-written {what} is accepted without `approved_by`; only a person may accept it"
                        ),
                    ),
                );
            }
        }
    }
    if let Some(gl) = &overlay.glossary {
        for t in &gl.value.terms {
            let at = |msg: String| Diagnostic::at(&gl.path, &gl.source, Some(t.term.span()), msg);
            if t.status == Status::Proposed {
                out.push(
                    "proposed",
                    at(format!(
                        "proposed term `{}` awaits review (`rosetta atlas accept`)",
                        t.term.get_ref()
                    )),
                );
            }
            if t.author == Author::Agent && t.status == Status::Accepted && t.approved_by.is_none()
            {
                out.push(
                    "agent-approved",
                    at(format!(
                        "agent-written term `{}` is accepted without `approved_by`; only a person may accept it",
                        t.term.get_ref()
                    )),
                );
            }
        }
    }
}

/// Whether any finding fails the check.
pub fn failed(findings: &[Finding]) -> bool {
    findings.iter().any(|f| f.severity == Severity::Error)
}

fn rel(p: &Path, root: &Path) -> String {
    p.strip_prefix(root)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Findings as JSON, paths relative to `root`.
pub fn to_json(findings: &[Finding], root: &Path) -> String {
    let rows: Vec<FindingJson> = findings
        .iter()
        .map(|f| FindingJson {
            rule: f.rule,
            severity: f.severity,
            file: rel(&f.at.path, root),
            line: f.at.line,
            column: f.at.column,
            message: &f.at.message,
        })
        .collect();
    serde_json::to_string_pretty(&rows).expect("findings serialise") + "\n"
}

/// Findings as Markdown, paths relative to `root`.
pub fn to_markdown(findings: &[Finding], root: &Path) -> String {
    let errors = findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .count();
    let warnings = findings.len() - errors;
    let mut out = if findings.is_empty() {
        "**✅ `rosetta check` passed.**\n".to_string()
    } else if errors > 0 {
        format!("**❌ `rosetta check` failed: {errors} error(s), {warnings} warning(s).**\n\n")
    } else {
        format!("**⚠️ `rosetta check` passed with {warnings} warning(s).**\n\n")
    };
    if !findings.is_empty() {
        out.push_str("| | Rule | Where | What |\n|---|---|---|---|\n");
        for f in findings {
            let place = match f.at.line {
                0 => rel(&f.at.path, root),
                l => format!("{}:{l}", rel(&f.at.path, root)),
            };
            out.push_str(&format!(
                "| {} | `{}` | `{place}` | {} |\n",
                if f.severity == Severity::Error {
                    "❌"
                } else {
                    "⚠️"
                },
                f.rule,
                f.at.message.replace('|', "\\|").replace('<', "&lt;")
            ));
        }
    }
    out
}

/// Findings as text, one per line, paths relative to `root`.
pub fn to_text(findings: &[Finding], root: &Path) -> String {
    let mut out = String::new();
    for f in findings {
        let mut f = f.clone();
        f.at.path = PathBuf::from(rel(&f.at.path, root));
        out.push_str(&format!("{f}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_counts_from_the_epoch() {
        assert_eq!(days("1970-01-01"), Some(0));
        assert_eq!(days("2026-12-01"), Some(20_788));
        assert_eq!(
            days("2026-12-01").unwrap() - days("2025-12-01").unwrap(),
            365
        );
        assert_eq!(days("2024-03-01").unwrap() - days("2024-02-28").unwrap(), 2);
    }
}
