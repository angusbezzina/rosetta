//! Extractors turn a repository into graph IR.
//!
//! - [`files::RepoFiles`] lists the repo once, in a fixed order, and is the
//!   only way extractors read files; it refuses files that hold secrets.
//! - Each [`Extractor`] returns a [`Fragment`]: parts, edges and
//!   environments, every one with provenance and `file:line` evidence, plus
//!   [`Record`]s (entry points, decisions, owners) and [`Warning`]s.
//! - [`run`] executes extractors in parallel and merges their fragments by
//!   ID in a fixed order, so two runs on the same input give byte-identical
//!   output ([`Extraction::to_json`]).
//!
//! Identity resolution across sources (a compose service and the package
//! in its build context) is the linker's job (E3.1), not the extractors'.

pub mod extractors;
pub mod files;
pub mod fragment;
pub mod identity;
pub mod locate;
pub mod parts;
pub mod record;
pub mod registry;
pub mod unit;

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
    let results: Vec<Result<Fragment, ExtractError>> = std::thread::scope(|s| {
        let handles: Vec<_> = extractors
            .iter()
            .map(|e| s.spawn(move || e.extract(cx)))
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
    let mut named = Vec::new();
    let mut records = Vec::new();
    let mut warnings = Vec::new();
    for (e, r) in extractors.iter().zip(results) {
        let f = r?;
        named.push((e.name().to_string(), f.graph));
        records.extend(f.records);
        warnings.extend(f.warnings);
    }
    let merged = rosetta_link::merge_fragments(&named);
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

/// Run every built-in extractor over a repo.
pub fn extract_repo(
    root: &Path,
    repo: Option<String>,
    ignore: &[String],
) -> Result<Extraction, ExtractError> {
    let cx = Context::scan(root, repo, ignore)?;
    let all = extractors::all();
    let refs: Vec<&dyn Extractor> = all.iter().map(|b| b.as_ref()).collect();
    run(&cx, &refs)
}
