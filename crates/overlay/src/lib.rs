//! The curated overlay under `.rosetta/`: loading and validation.
//!
//! [`load`] reads every overlay file and returns either the parsed
//! [`Overlay`] or every problem found, each as a `file:line:column` message.
//! [`Overlay::check_against`] then checks that every ID the overlay mentions
//! exists in a graph.

pub mod edit;
pub mod relink;
pub mod schema;

use rosetta_ir::{Diagnostic, Graph, Id};
use schema::*;
use serde::de::DeserializeOwned;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};

pub const SCHEMA_VERSION: u32 = 1;

/// A parsed file together with its source, so later checks can still point
/// at lines.
#[derive(Debug, Clone)]
pub struct Loaded<T> {
    pub path: PathBuf,
    pub source: String,
    pub value: T,
}

impl<T> Loaded<T> {
    fn diag(&self, span: Option<Range<usize>>, msg: impl Into<String>) -> Diagnostic {
        Diagnostic::at(&self.path, &self.source, span, msg)
    }
}

#[derive(Debug, Clone)]
pub struct Overlay {
    pub atlas: Loaded<AtlasFile>,
    pub domains: Vec<Loaded<DomainFile>>,
    pub tours: Vec<Loaded<TourFile>>,
    pub glossary: Option<Loaded<GlossaryFile>>,
    pub triage: Option<Loaded<TriageFile>>,
}

/// Triage answers by question key: what `rosetta triage` was told.
pub type Decisions = BTreeMap<String, (Answer, Option<String>)>;

/// Parse one TOML file, turning serde errors into a located diagnostic.
pub fn parse_file<T: DeserializeOwned>(path: &Path) -> Result<Loaded<T>, Diagnostic> {
    let source = std::fs::read_to_string(path)
        .map_err(|e| Diagnostic::file(path, format!("cannot read: {e}")))?;
    parse_str(path, source)
}

/// Parse TOML text attributed to `path`.
pub fn parse_str<T: DeserializeOwned>(
    path: &Path,
    source: String,
) -> Result<Loaded<T>, Diagnostic> {
    match toml::from_str::<T>(&source) {
        Ok(value) => Ok(Loaded {
            path: path.to_path_buf(),
            source,
            value,
        }),
        Err(e) => {
            let msg = e.message().trim().to_string();
            Err(Diagnostic::at(path, &source, e.span(), msg))
        }
    }
}

/// Load and validate the overlay in `dir` (usually `<repo>/.rosetta`).
pub fn load(dir: &Path) -> Result<Overlay, Vec<Diagnostic>> {
    let mut diags = Vec::new();

    let atlas_path = dir.join("atlas.toml");
    let atlas = if atlas_path.exists() {
        parse_file::<AtlasFile>(&atlas_path)
            .map_err(|d| diags.push(d))
            .ok()
    } else {
        diags.push(Diagnostic::file(
            &atlas_path,
            "missing: every overlay needs atlas.toml with a [product] table",
        ));
        None
    };

    let domains: Vec<Loaded<DomainFile>> = toml_files(&dir.join("domains"), &mut diags)
        .into_iter()
        .filter_map(|p| parse_file(&p).map_err(|d| diags.push(d)).ok())
        .collect();
    let tours: Vec<Loaded<TourFile>> = toml_files(&dir.join("tours"), &mut diags)
        .into_iter()
        .filter_map(|p| parse_file(&p).map_err(|d| diags.push(d)).ok())
        .collect();
    let glossary_path = dir.join("glossary.toml");
    let glossary = glossary_path
        .exists()
        .then(|| {
            parse_file::<GlossaryFile>(&glossary_path)
                .map_err(|d| diags.push(d))
                .ok()
        })
        .flatten();

    let triage_path = dir.join("triage.toml");
    let triage = triage_path
        .exists()
        .then(|| {
            parse_file::<TriageFile>(&triage_path)
                .map_err(|d| diags.push(d))
                .ok()
        })
        .flatten();

    if let Some(a) = &atlas {
        validate_atlas(a, &mut diags);
    }
    if let Some(t) = &triage {
        validate_triage(t, &mut diags);
    }
    validate_domains(&domains, &mut diags);
    for t in &tours {
        validate_tour(t, &mut diags);
    }
    if let Some(g) = &glossary {
        validate_glossary(g, &mut diags);
    }

    match atlas {
        Some(atlas) if diags.is_empty() => Ok(Overlay {
            atlas,
            domains,
            tours,
            glossary,
            triage,
        }),
        _ => {
            diags.sort();
            Err(diags)
        }
    }
}

fn toml_files(dir: &Path, diags: &mut Vec<Diagnostic>) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    files.sort();
    files
        .into_iter()
        .filter(|p| {
            let toml = p.extension().is_some_and(|e| e == "toml");
            if !toml && p.is_file() {
                diags.push(Diagnostic::file(
                    p,
                    "not a .toml file; overlay directories hold only .toml files",
                ));
            }
            toml && p.is_file()
        })
        .collect()
}

fn check_id<T>(f: &Loaded<T>, s: &S<String>, diags: &mut Vec<Diagnostic>) -> Option<Id> {
    match Id::parse(s.get_ref()) {
        Ok(id) => Some(id),
        Err(e) => {
            diags.push(f.diag(Some(s.span()), e.to_string()));
            None
        }
    }
}

fn check_slug<T>(f: &Loaded<T>, s: &S<String>, what: &str, diags: &mut Vec<Diagnostic>) {
    let v = s.get_ref();
    if rosetta_ir::slugify(v) != *v {
        diags.push(f.diag(
            Some(s.span()),
            format!("{what} `{v}` must be a slug (lowercase letters, digits and `-`)"),
        ));
    }
}

fn check_stem<T>(f: &Loaded<T>, id: &S<String>, diags: &mut Vec<Diagnostic>) {
    let stem = f
        .path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if stem != id.get_ref() {
        diags.push(f.diag(
            Some(id.span()),
            format!(
                "id `{}` must match the file name `{stem}.toml`",
                id.get_ref()
            ),
        ));
    }
}

fn validate_atlas(a: &Loaded<AtlasFile>, diags: &mut Vec<Diagnostic>) {
    if a.value.schema != SCHEMA_VERSION {
        let span = find_key(&a.source, "schema");
        diags.push(a.diag(
            span,
            format!(
                "unsupported overlay schema {} (expected {SCHEMA_VERSION})",
                a.value.schema
            ),
        ));
    }
    if a.value.product.name.trim().is_empty() {
        diags.push(a.diag(
            find_key(&a.source, "name"),
            "product.name must not be empty",
        ));
    }
    for h in &a.value.view.hidden {
        check_id(a, h, diags);
    }
    if let Some(d) = &a.value.view.depth
        && !(1..=2).contains(d.get_ref())
    {
        diags.push(a.diag(
            Some(d.span()),
            "view.depth must be 1 (parts) or 2 (parts opened into their modules)",
        ));
    }
    let profiles = &a.value.product.profiles;
    if profiles.is_empty() {
        diags.push(
            a.diag(
                find_key(&a.source, "profiles"),
                "`profiles` is empty: name at least one, or leave it out for `[\"software\"]`"
                    .to_string(),
            ),
        );
    }
    for p in profiles {
        if rosetta_profile::get(p.get_ref()).is_none() {
            let known: Vec<&str> = rosetta_profile::all()
                .iter()
                .map(|p| p.id.as_str())
                .collect();
            diags.push(a.diag(
                Some(p.span()),
                format!("`{}` is not a profile ({})", p.get_ref(), known.join(", ")),
            ));
        }
    }
    let c = &a.value.check;
    for f in &c.why_required {
        if !rosetta_ir::Family::all().any(|x| x.prefix() == f.get_ref()) {
            diags.push(a.diag(
                Some(f.span()),
                format!(
                    "`{}` is not a part family (actor, svc, store, ext, env, pkg, mod)",
                    f.get_ref()
                ),
            ));
        }
    }
    for rule in c.severity.keys() {
        if !CHECK_RULES.contains(&rule.as_str()) {
            diags.push(a.diag(
                find_key(&a.source, rule),
                format!("`{rule}` is not a check rule ({})", CHECK_RULES.join(", ")),
            ));
        }
    }
    let l = &a.value.layout;
    for o in &l.order {
        if rosetta_ir::slugify(o.get_ref()) != *o.get_ref() {
            diags.push(a.diag(
                Some(o.span()),
                format!("`{}` is not a domain id", o.get_ref()),
            ));
        }
    }
    let mut pinned = BTreeSet::new();
    for p in &l.pins {
        check_id(a, &p.part, diags);
        if !pinned.insert(p.part.get_ref().as_str()) {
            diags.push(a.diag(
                Some(p.part.span()),
                format!("`{}` is pinned twice", p.part.get_ref()),
            ));
        }
    }
    let mut limit_ids = BTreeSet::new();
    for l in &a.value.limits {
        check_slug(a, &l.id, "limit id", diags);
        if !limit_ids.insert(l.id.get_ref().as_str()) {
            diags.push(a.diag(
                Some(l.id.span()),
                format!("limit `{}` is defined twice", l.id.get_ref()),
            ));
        }
        for id in &l.select.ids {
            check_id(a, id, diags);
        }
        let mut say = |msg: String| diags.push(a.diag(Some(l.id.span()), msg));
        let name = l.id.get_ref();
        let min = l.min.as_ref().map(|v| (v, v.quantity()));
        let max = l.max.as_ref().map(|v| (v, v.quantity()));
        if min.is_none() && max.is_none() {
            say(format!("limit `{name}` needs a `min` or a `max`"));
        }
        for (which, b) in [("min", &min), ("max", &max)] {
            if let Some((v, None)) = b {
                say(format!(
                    "limit `{name}`: {which} `{v}` is not a number or a quantity with a known unit (docs/limits.md)"
                ));
            }
        }
        if let (Some((_, Some(lo))), Some((_, Some(hi)))) = (&min, &max) {
            match lo.compare(hi) {
                None => say(format!(
                    "limit `{name}`: `min` and `max` measure different things"
                )),
                Some(std::cmp::Ordering::Greater) => {
                    say(format!("limit `{name}`: `min` is more than `max`"));
                }
                _ => {}
            }
        }
        if l.select.connection.is_some() && (l.select.kind.is_some() || !l.select.ids.is_empty()) {
            say(format!(
                "limit `{name}` selects connections, so it cannot also select parts by `kind` or `ids`"
            ));
        }
    }
    let mut ids = BTreeSet::new();
    for b in &a.value.boundaries {
        check_slug(a, &b.id, "boundary id", diags);
        if !ids.insert(b.id.get_ref().as_str()) {
            diags.push(a.diag(
                Some(b.id.span()),
                format!("boundary `{}` is defined twice", b.id.get_ref()),
            ));
        }
        if b.to.get_ref() == "*" {
            diags.push(a.diag(
                Some(b.to.span()),
                "`to` must name a domain or a part, not `*`",
            ));
        }
        for s in std::iter::once(&b.from)
            .chain(std::iter::once(&b.to))
            .chain(&b.except)
        {
            let v = s.get_ref();
            if v != "*" && v.contains(':') {
                check_id(a, s, diags);
            } else if v != "*" && rosetta_ir::slugify(v) != *v {
                diags.push(a.diag(
                    Some(s.span()),
                    format!("`{v}` is neither a part ID nor a domain id"),
                ));
            }
        }
    }
}

fn validate_domains(domains: &[Loaded<DomainFile>], diags: &mut Vec<Diagnostic>) {
    // Member ID -> the domain that claimed it first.
    let mut owner: BTreeMap<String, String> = BTreeMap::new();
    for d in domains {
        let v = &d.value;
        check_slug(d, &v.id, "domain id", diags);
        check_stem(d, &v.id, diags);

        let mut members = BTreeSet::new();
        for m in &v.members {
            check_id(d, m, diags);
            if !members.insert(m.get_ref().as_str()) {
                diags.push(d.diag(Some(m.span()), format!("`{}` is listed twice", m.get_ref())));
            } else if let Some(other) = owner.get(m.get_ref()) {
                diags.push(d.diag(
                    Some(m.span()),
                    format!(
                        "`{}` already belongs to domain `{other}`; a part belongs to one domain",
                        m.get_ref()
                    ),
                ));
            } else {
                owner.insert(m.get_ref().clone(), v.id.get_ref().clone());
            }
        }
        let member_of = |t: &S<String>, what: &str, diags: &mut Vec<Diagnostic>| {
            if check_id(d, t, diags).is_some() && !members.contains(t.get_ref().as_str()) {
                diags.push(d.diag(
                    Some(t.span()),
                    format!(
                        "{what} target `{}` is not a member of domain `{}`",
                        t.get_ref(),
                        v.id.get_ref()
                    ),
                ));
            }
        };
        for w in &v.whys {
            member_of(&w.target, "why", diags);
            if w.text.trim().is_empty() {
                diags.push(d.diag(Some(w.target.span()), "why text must not be empty"));
            }
        }
        for h in &v.hosting {
            member_of(&h.target, "hosting", diags);
        }
        let mut decision_ids = BTreeSet::new();
        for dec in &v.decisions {
            check_slug(d, &dec.id, "decision id", diags);
            if !decision_ids.insert(dec.id.get_ref().as_str()) {
                diags.push(d.diag(
                    Some(dec.id.span()),
                    format!("decision `{}` is defined twice", dec.id.get_ref()),
                ));
            }
            for t in &dec.targets {
                member_of(t, "decision", diags);
            }
        }
        for dec in &v.decisions {
            if let Some(s) = &dec.supersedes
                && !decision_ids.contains(s.get_ref().as_str())
            {
                diags.push(d.diag(
                    Some(s.span()),
                    format!(
                        "supersedes `{}`, which is not a decision in this domain",
                        s.get_ref()
                    ),
                ));
            }
        }
    }
}

fn validate_tour(t: &Loaded<TourFile>, diags: &mut Vec<Diagnostic>) {
    check_slug(t, &t.value.id, "tour id", diags);
    check_stem(t, &t.value.id, diags);
    if t.value.steps.is_empty() {
        diags.push(t.diag(
            Some(t.value.id.span()),
            "a tour needs at least one [[step]]",
        ));
    }
    let mut seen = BTreeSet::new();
    for s in &t.value.steps {
        check_id(t, &s.target, diags);
        if let Some(v) = &s.via {
            if !seen.contains(v.from.as_str()) {
                diags.push(t.diag(
                    Some(s.target.span()),
                    format!("via.from `{}` must identify an earlier stop", v.from),
                ));
            }
            if !v.kind.is_flow() {
                diags.push(t.diag(Some(s.target.span()), "via.kind must be a flow connection"));
            }
        }
        for field in [&s.gap, &s.condition, &s.outcome].into_iter().flatten() {
            if field.trim().is_empty() {
                diags.push(t.diag(
                    Some(s.target.span()),
                    "a gap, condition or outcome cannot be empty",
                ));
            }
        }
        seen.insert(s.target.get_ref().as_str());
    }
}

fn validate_glossary(g: &Loaded<GlossaryFile>, diags: &mut Vec<Diagnostic>) {
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for term in &g.value.terms {
        let name = term.term.get_ref();
        if name.trim().is_empty() {
            diags.push(g.diag(Some(term.term.span()), "term must not be empty"));
            continue;
        }
        if term.definition.trim().is_empty() {
            diags.push(g.diag(
                Some(term.term.span()),
                format!("term `{name}` has an empty definition"),
            ));
        }
        for spelling in std::iter::once(name).chain(&term.aliases) {
            let key = spelling.trim().to_lowercase();
            if let Some(other) = seen.get(&key) {
                diags.push(g.diag(
                    Some(term.term.span()),
                    format!("`{spelling}` is already defined by term `{other}`"),
                ));
            } else {
                seen.insert(key, name.clone());
            }
        }
        if term.avoid.iter().any(|a| a.eq_ignore_ascii_case(name)) {
            diags.push(g.diag(
                Some(term.term.span()),
                format!("term `{name}` lists itself under avoid"),
            ));
        }
        for r in &term.refs {
            check_id(g, r, diags);
        }
    }
}

fn validate_triage(t: &Loaded<TriageFile>, diags: &mut Vec<Diagnostic>) {
    let mut seen = BTreeSet::new();
    for d in &t.value.decisions {
        let key = d.key.get_ref();
        if key.trim().is_empty() {
            diags.push(t.diag(Some(d.key.span()), "key must not be empty"));
        } else if !seen.insert(key.as_str()) {
            diags.push(t.diag(
                Some(d.key.span()),
                format!("`{key}` is answered twice; keep one answer"),
            ));
        }
        if d.answer == Answer::Alias && d.value.as_deref().is_none_or(|v| v.trim().is_empty()) {
            diags.push(t.diag(
                Some(d.key.span()),
                "an `alias` answer needs a `value`: what this is another name for",
            ));
        }
    }
}

/// Byte span of the first `key =` in a file, for errors about values that
/// were not deserialised with spans.
fn find_key(source: &str, key: &str) -> Option<Range<usize>> {
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix(key)
            && rest.trim_start().starts_with('=')
        {
            let start = offset + (line.len() - t.len());
            return Some(start..start + key.len());
        }
        offset += line.len();
    }
    None
}

impl Overlay {
    /// Every ID the overlay mentions, with where it is mentioned.
    pub fn references(&self) -> Vec<(Diagnostic, String)> {
        let mut out = Vec::new();
        let mut push = |path: &Path, source: &str, s: &S<String>| {
            out.push((
                Diagnostic::at(path, source, Some(s.span()), ""),
                s.get_ref().clone(),
            ));
        };
        let a = &self.atlas;
        for h in &a.value.view.hidden {
            push(&a.path, &a.source, h);
        }
        for p in &a.value.layout.pins {
            push(&a.path, &a.source, &p.part);
        }
        for b in &a.value.boundaries {
            for s in std::iter::once(&b.from)
                .chain(std::iter::once(&b.to))
                .chain(&b.except)
                .filter(|s| s.get_ref().contains(':'))
            {
                push(&a.path, &a.source, s);
            }
        }
        for d in &self.domains {
            for m in &d.value.members {
                push(&d.path, &d.source, m);
            }
        }
        for t in &self.tours {
            for s in &t.value.steps {
                push(&t.path, &t.source, &s.target);
            }
        }
        if let Some(g) = &self.glossary {
            for term in &g.value.terms {
                for r in &term.refs {
                    push(&g.path, &g.source, r);
                }
            }
        }
        out
    }

    /// Check that every ID the overlay mentions exists in `graph`.
    /// (Why, hosting and decision targets are members, so checking members covers them.)
    pub fn check_against(&self, graph: &Graph) -> Vec<Diagnostic> {
        let known: BTreeSet<&str> = graph
            .nodes
            .iter()
            .map(|n| n.id.as_str())
            .chain(graph.variants.iter().map(|e| e.id.as_str()))
            .collect();
        let mut diags: Vec<_> = self
            .references()
            .into_iter()
            .filter(|(_, id)| !known.contains(id.as_str()))
            .map(|(mut d, id)| {
                d.message =
                    format!("`{id}` is not a part of the current graph (renamed or removed?)");
                d
            })
            .collect();
        for t in &self.tours {
            for step in &t.value.steps {
                if let Some(via) = &step.via
                    && via.edge(graph, step.target.get_ref()).is_none()
                {
                    diags.push(t.diag(
                        Some(step.target.span()),
                        format!(
                            "expected one sourced connection `{} {} {}` for this tour step",
                            via.from,
                            via.kind,
                            step.target.get_ref()
                        ),
                    ));
                }
            }
        }
        diags
    }

    /// Triage answers by question key.
    pub fn decisions(&self) -> Decisions {
        self.triage
            .iter()
            .flat_map(|t| t.value.decisions.iter())
            .map(|d| (d.key.get_ref().clone(), (d.answer, d.value.clone())))
            .collect()
    }

    /// The domain each part belongs to.
    pub fn domain_of(&self) -> BTreeMap<&str, &str> {
        self.domains
            .iter()
            .flat_map(|d| {
                d.value
                    .members
                    .iter()
                    .map(move |m| (m.get_ref().as_str(), d.value.id.get_ref().as_str()))
            })
            .collect()
    }
}

/// JSON Schemas for each overlay file, keyed by file pattern.
pub fn json_schemas() -> Vec<(&'static str, String)> {
    let pretty =
        |s: schemars::Schema| serde_json::to_string_pretty(&s).expect("schema serialises") + "\n";
    vec![
        ("atlas.toml", pretty(schemars::schema_for!(AtlasFile))),
        (
            "domains/<id>.toml",
            pretty(schemars::schema_for!(DomainFile)),
        ),
        ("tours/<id>.toml", pretty(schemars::schema_for!(TourFile))),
        ("glossary.toml", pretty(schemars::schema_for!(GlossaryFile))),
        ("triage.toml", pretty(schemars::schema_for!(TriageFile))),
    ]
}
