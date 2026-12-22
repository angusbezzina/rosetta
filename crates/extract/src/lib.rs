//! Extractors turn a repository into graph IR.
//!
//! - [`files::RepoFiles`] lists the repo once, in a fixed order, and is the
//!   only way extractors read files; it refuses files that hold secrets.
//! - Each [`Extractor`] returns a [`Fragment`]: parts, edges and
//!   variants, every one with provenance and `file:line` evidence, plus
//!   [`Record`]s (entry points, decisions, owners) and [`Warning`]s.
//! - [`run`] executes extractors in parallel and merges their fragments by
//!   ID in a fixed order, so two runs on the same input give byte-identical
//!   output ([`Extraction::to_json`]).
//!
//! Identity resolution across sources (a compose service and the package
//! in its build context) and edge inference are the linker's job
//! ([`rosetta_link::link`]), which [`run`] calls after merging.

pub mod extractors;
pub mod files;
pub mod fragment;
pub mod identity;
pub mod incremental;
pub mod record;
pub mod registry;
pub mod unit;
pub mod vocab;

pub use files::RepoFiles;
pub use fragment::{At, Fragment, Warning, WarningCode, env_id, line_at, line_of};
pub use record::{Record, RecordKind};

use rosetta_ir::Graph;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// What an extractor gets to look at.
#[derive(Debug, Clone)]
pub struct Context {
    /// Repo root.
    pub root: PathBuf,
    /// Repo name, recorded on nodes and evidence in multi-repo products.
    pub repo: Option<String>,
    /// The repo's files. Read them only through [`RepoFiles::read`].
    pub files: RepoFiles,
}

impl Context {
    /// List `root`'s files, excluding paths under any `ignore` prefix.
    pub fn scan(
        root: impl Into<PathBuf>,
        repo: Option<String>,
        ignore: &[String],
    ) -> std::io::Result<Context> {
        let root = root.into();
        let files = RepoFiles::scan(&root, ignore)?;
        Ok(Context { root, repo, files })
    }

    /// Whether `rel` (relative to the root) is excluded.
    pub fn is_ignored(&self, rel: &Path) -> bool {
        !self.files.contains(&rel.to_string_lossy())
    }

    /// A fresh fragment for an extractor, carrying this repo's name.
    pub fn fragment(&self, by: &'static str) -> Fragment {
        Fragment::new(by, self.repo.clone())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ExtractError {
    #[error("{extractor}: {message}")]
    Failed { extractor: String, message: String },
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// One source of facts: compose files, Terraform, Kubernetes, and so on.
///
/// Rules every extractor follows:
/// - Read files only through `cx.files`; never read a refused file another way.
/// - Never put a secret value in a node, edge, attr, record or warning.
///   Env var *names* are fine; values are not.
/// - Iterate files in `cx.files` order and emit in a fixed order; no
///   hash-map iteration order in output.
/// - A file that fails to parse is a [`WarningCode::Unparsed`] warning,
///   not an error.
pub trait Extractor: Send + Sync {
    /// Short stable name, recorded in provenance as `by`.
    fn name(&self) -> &'static str;
    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError>;
}

/// The merged output of all extractors.
#[derive(Debug, Clone, Serialize)]
pub struct Extraction {
    pub graph: Graph,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<Record>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<Warning>,
    /// Kind disagreements between extractors about the same ID.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<String>,
}

impl Extraction {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("extraction serialises") + "\n"
    }
}

/// Run extractors in parallel; merge in the order given.
pub fn run(cx: &Context, extractors: &[&dyn Extractor]) -> Result<Extraction, ExtractError> {
    let jobs: Vec<(&dyn Extractor, &Context)> = extractors.iter().map(|e| (*e, cx)).collect();
    let fragments = run_parallel(&jobs, &|_| {})?;
    let named = extractors
        .iter()
        .map(|e| e.name().to_string())
        .zip(fragments)
        .collect();
    finish(cx, named)
}

/// Run each extractor on its context, in parallel; results in order.
pub(crate) fn run_parallel(
    jobs: &[(&dyn Extractor, &Context)],
    completed: &(impl Fn(&'static str) + Sync),
) -> Result<Vec<Fragment>, ExtractError> {
    let results: Vec<Result<Fragment, ExtractError>> = std::thread::scope(|s| {
        let handles: Vec<_> = jobs
            .iter()
            .map(|(e, cx)| {
                s.spawn(move || {
                    let result = e.extract(cx);
                    completed(e.name());
                    result
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join().unwrap_or_else(|_| {
                    Err(ExtractError::Failed {
                        extractor: "?".into(),
                        message: "panicked".into(),
                    })
                })
            })
            .collect()
    });
    results.into_iter().collect()
}

/// Merge fragments (in order), link, apply the overlay and assign domains.
pub(crate) fn finish(
    cx: &Context,
    fragments: Vec<(String, Fragment)>,
) -> Result<Extraction, ExtractError> {
    let mut named = Vec::new();
    let mut records = Vec::new();
    let mut warnings = Vec::new();
    for (name, f) in fragments {
        named.push((name, f.graph));
        records.extend(f.records);
        warnings.extend(f.warnings);
    }
    let mut merged = rosetta_link::merge_fragments(&named);
    // CI steps that deploy a whole platform target its environment; now
    // that every extractor has said what runs where, point them at parts.
    extractors::ci::expand_env_deploys(&mut merged.graph);
    resolve_unit_stubs(&mut merged.graph, &mut records);
    // The overlay, when the repo has a valid one: triage answers steer the
    // linker, and its domains win.
    let overlay_dir = cx.root.join(".rosetta");
    let overlay = if overlay_dir.join("atlas.toml").is_file() {
        match rosetta_overlay::load(&overlay_dir) {
            Ok(o) => Some(o),
            Err(diags) => {
                for d in diags {
                    warnings.push(Warning {
                        code: WarningCode::Unparsed,
                        file: ".rosetta".into(),
                        line: None,
                        message: format!("overlay ignored: {d}"),
                    });
                }
                None
            }
        }
    } else {
        None
    };
    let linked = rosetta_link::link_with(
        &mut merged.graph,
        &mut records,
        &overlay.as_ref().map(|o| o.decisions()).unwrap_or_default(),
    );
    for (id, why) in linked.dropped {
        let file = records
            .iter()
            .find(|r| r.kind == RecordKind::Triage && r.part.as_ref() == Some(&id))
            .map(|r| r.evidence.file.clone())
            .unwrap_or_default();
        warnings.push(Warning {
            code: WarningCode::Inactive,
            file,
            line: None,
            message: format!("{why}: not drawn"),
        });
    }
    let product = overlay
        .as_ref()
        .map(|o| o.atlas.value.product.name.clone())
        .or(cx.repo.clone())
        .or_else(|| {
            cx.root
                .canonicalize()
                .ok()
                .and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_string()))
        })
        .unwrap_or_else(|| "product".into());
    if overlay
        .as_ref()
        .is_some_and(|o| o.atlas.value.view.depth() >= 2)
    {
        rosetta_link::nest_modules(&mut merged.graph, &records);
    }
    rosetta_link::assign_domains(&mut merged.graph, &records, overlay.as_ref(), &product);
    records.sort();
    records.dedup();
    warnings.sort();
    warnings.dedup();
    Ok(Extraction {
        graph: merged.graph,
        records,
        warnings,
        conflicts: merged.conflicts.iter().map(ToString::to_string).collect(),
    })
}

/// Settle the stubs extractors leave for code units ([`unit::Unit::stub_in`]):
/// - a stub whose `path` is exactly one part's path is that part: its edges
///   move to it (a Lambda's `requirements.txt` and the Terraform function
///   deployed from that directory);
/// - a stub nothing hosts but which has an entry point (a `ships_as` attr,
///   see [`extractors::products`]) is a part in its own right: a CLI, an
///   app, a published library. A library takes a `pkg:` ID;
/// - any other stub with a path is a library, not a part: each edge from it
///   becomes a [`RecordKind::Uses`] record, and the stub and its edges go.
///   When that would leave the repo with no part at all, the libraries are
///   its product and are kept as packages instead.
///
/// Stubs without a path (a CI deploy target no extractor defined) stay.
pub fn resolve_unit_stubs(g: &mut Graph, records: &mut Vec<Record>) {
    use std::collections::BTreeMap;
    let mut rename: BTreeMap<rosetta_ir::Id, rosetta_ir::Id> = BTreeMap::new();
    let mut library: Vec<rosetta_ir::Id> = Vec::new();
    let mut promote: Vec<rosetta_ir::Id> = Vec::new();
    for s in g.nodes.iter().filter(|n| n.stub) {
        let Some(path) = &s.path else { continue };
        let mut at_path = g
            .nodes
            .iter()
            .filter(|n| !n.stub && n.path.as_ref() == Some(path) && n.repo == s.repo);
        match (at_path.next(), at_path.next()) {
            (Some(n), None) => {
                rename.insert(s.id.clone(), n.id.clone());
            }
            _ if s.attrs.contains_key(extractors::products::SHIPS_AS) => {
                promote.push(s.id.clone());
            }
            _ => library.push(s.id.clone()),
        }
    }
    let has_part = |g: &Graph| {
        g.nodes.iter().any(|n| {
            !n.stub
                && matches!(
                    n.id.family(),
                    rosetta_ir::Family::Svc | rosetta_ir::Family::Pkg
                )
        })
    };
    if promote.is_empty() && !has_part(g) {
        promote.append(&mut library);
    }
    // Promote, moving libraries to the `pkg:` family their kind belongs to.
    let mut reid: BTreeMap<rosetta_ir::Id, rosetta_ir::Id> = BTreeMap::new();
    for n in g.nodes.iter_mut().filter(|n| promote.contains(&n.id)) {
        let ships = n
            .attrs
            .entry(extractors::products::SHIPS_AS.into())
            .or_insert_with(|| "library".into())
            .clone();
        n.stub = false;
        n.kind = extractors::products::kind_for(&ships, n.kind);
        if n.kind.family() != n.id.family() {
            let slug = n.id.as_str().split_once(':').map_or("", |(_, s)| s);
            if let Ok(id) = rosetta_ir::Id::parse(&format!("{}:{slug}", n.kind.family().prefix())) {
                reid.insert(n.id.clone(), id.clone());
                n.id = id;
            }
        }
    }
    if !reid.is_empty() {
        for e in &mut g.edges {
            if let Some(to) = reid.get(&e.from) {
                e.from = to.clone();
            }
            if let Some(to) = reid.get(&e.to) {
                e.to = to.clone();
            }
        }
        for r in records.iter_mut() {
            if let Some(to) = r.part.as_ref().and_then(|p| reid.get(p)) {
                r.part = Some(to.clone());
            }
            for t in &mut r.targets {
                if let Some(to) = reid.get(t) {
                    *t = to.clone();
                }
            }
        }
    }
    if rename.is_empty() && library.is_empty() {
        if !promote.is_empty() {
            g.canonicalize();
        }
        return;
    }
    let mut kept = Vec::new();
    for mut e in std::mem::take(&mut g.edges) {
        if library.contains(&e.from) || library.contains(&e.to) {
            if library.contains(&e.from) {
                let p = e.provenance.first();
                let ev = p.and_then(|p| p.evidence.first());
                records.push(Record {
                    kind: RecordKind::Uses,
                    part: Some(e.from.clone()),
                    name: format!("{} {}", e.kind, e.to),
                    detail: e.label.clone(),
                    targets: vec![e.to.clone()],
                    via: None,
                    source: p.map(|p| p.source).unwrap_or(rosetta_ir::Source::Inferred),
                    by: p.and_then(|p| p.by.clone()).unwrap_or_default(),
                    evidence: ev.cloned().unwrap_or_else(|| rosetta_ir::Evidence {
                        file: String::new(),
                        repo: None,
                        line: None,
                        end_line: None,
                        excerpt: None,
                        anchor: None,
                    }),
                });
            }
            continue;
        }
        if let Some(to) = rename.get(&e.from) {
            e.from = to.clone();
        }
        if let Some(to) = rename.get(&e.to) {
            e.to = to.clone();
        }
        match kept
            .iter_mut()
            .find(|k: &&mut rosetta_ir::Edge| k.key() == e.key())
        {
            Some(k) => k.provenance.extend(e.provenance),
            None => kept.push(e),
        }
    }
    g.edges = kept;
    // The unit's fingerprint identifies the part it joined.
    let prints: Vec<(rosetta_ir::Id, rosetta_ir::Fingerprint)> = g
        .nodes
        .iter()
        .filter_map(|n| Some((rename.get(&n.id)?.clone(), n.fingerprint.clone()?)))
        .collect();
    for (to, fp) in prints {
        if let Some(n) = g
            .nodes
            .iter_mut()
            .find(|n| n.id == to && n.fingerprint.is_none())
        {
            n.fingerprint = Some(fp);
        }
    }
    g.nodes
        .retain(|n| !rename.contains_key(&n.id) && !library.contains(&n.id));
    g.canonicalize();
    records.sort();
    records.dedup();
}

/// Run every built-in extractor over a repo.
pub fn extract_repo(
    root: &Path,
    repo: Option<String>,
    ignore: &[String],
) -> Result<Extraction, ExtractError> {
    let cx = Context::scan(root, repo, ignore)?;
    let all = extractors::for_profiles(&extractors::profiles_of(root));
    let refs: Vec<&dyn Extractor> = all.iter().map(|b| b.as_ref()).collect();
    run(&cx, &refs)
}
