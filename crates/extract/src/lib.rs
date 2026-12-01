//! Extractors turn a repository into graph IR.
//!
//! E1 defines the contract ([`Extractor`], [`run`]) and the identity rules
//! every extractor uses to mint IDs ([`identity`]). The extractors themselves
//! arrive with E2.

pub mod identity;

use rosetta_ir::Graph;
use std::path::{Path, PathBuf};

/// What an extractor gets to look at.
#[derive(Debug, Clone)]
pub struct Context {
    /// Repo root.
    pub root: PathBuf,
    /// Repo name, recorded on nodes and evidence in multi-repo products.
    pub repo: Option<String>,
    /// Paths (relative to the root) that must never be read.
    pub ignore: Vec<String>,
}

impl Context {
    pub fn new(root: impl Into<PathBuf>) -> Context {
        Context {
            root: root.into(),
            repo: None,
            ignore: Vec::new(),
        }
    }

    /// Whether `rel` (relative to the root) is excluded.
    pub fn is_ignored(&self, rel: &Path) -> bool {
        self.ignore.iter().any(|i| rel.starts_with(i))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ExtractError {
    #[error("{extractor}: {message}")]
    Failed { extractor: String, message: String },
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// One source of facts: npm manifests, Terraform, Kubernetes, and so on.
pub trait Extractor {
    /// Short stable name, recorded in provenance as `by`.
    fn name(&self) -> &'static str;
    /// Add this extractor's parts and edges to a fragment.
    fn extract(&self, cx: &Context) -> Result<Graph, ExtractError>;
}

/// Run extractors and concatenate their fragments. Linking and merging the
/// fragments into one graph is `rosetta-link`'s job.
pub fn run(cx: &Context, extractors: &[&dyn Extractor]) -> Result<Vec<Graph>, ExtractError> {
    extractors.iter().map(|e| e.extract(cx)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignore_matches_path_prefixes() {
        let mut cx = Context::new("/repo");
        cx.ignore = vec![".legacy/atlas.json".into(), "crates/old-atlas".into()];
        assert!(cx.is_ignored(Path::new("crates/old-atlas/src/lib.rs")));
        assert!(cx.is_ignored(Path::new(".legacy/atlas.json")));
        assert!(!cx.is_ignored(Path::new("crates/old-atlas-two/x")));
    }
}
