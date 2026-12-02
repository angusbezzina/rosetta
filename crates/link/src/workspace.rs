//! `rosetta.workspace.toml`: the repos that make up one product.
//!
//! ```toml
//! [product]
//! name = "inkwell"
//!
//! [[repo]]
//! name = "web"
//! path = "../inkwell-web"   # relative to this file
//! ```

use rosetta_ir::{Diagnostic, slugify};
use rosetta_overlay::{Loaded, parse_file};
use serde::Deserialize;
use serde_spanned::Spanned;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "rosetta.workspace.toml";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceFile {
    pub product: Product,
    #[serde(rename = "repo")]
    pub repos: Vec<Repo>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Product {
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Repo {
    /// Short slug recorded on every part the repo defines.
    pub name: Spanned<String>,
    /// Local path, relative to the workspace file.
    pub path: Spanned<String>,
}

/// A repo with its path resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedRepo {
    pub name: String,
    pub root: PathBuf,
}

/// Load a workspace file and resolve its repo paths. Every repo path must exist.
pub fn load(path: &Path) -> Result<(Loaded<WorkspaceFile>, Vec<ResolvedRepo>), Vec<Diagnostic>> {
    let ws = parse_file::<WorkspaceFile>(path).map_err(|d| vec![d])?;
    let base = path.parent().unwrap_or(Path::new("."));
    let mut diags = Vec::new();
    let mut names = BTreeSet::new();
    let mut out = Vec::new();
    for r in &ws.value.repos {
        let at =
            |s: &Spanned<String>, m: String| Diagnostic::at(path, &ws.source, Some(s.span()), m);
        let name = r.name.get_ref();
        if slugify(name) != *name {
            diags.push(at(&r.name, format!("repo name `{name}` must be a slug")));
        }
        if !names.insert(name.clone()) {
            diags.push(at(&r.name, format!("repo `{name}` is listed twice")));
        }
        let root = base.join(r.path.get_ref());
        if !root.is_dir() {
            diags.push(at(
                &r.path,
                format!("repo path `{}` is not a directory", r.path.get_ref()),
            ));
        }
        out.push(ResolvedRepo {
            name: name.clone(),
            root,
        });
    }
    if ws.value.repos.is_empty() {
        diags.push(Diagnostic::file(
            path,
            "a workspace needs at least one [[repo]]",
        ));
    }
    if diags.is_empty() {
        Ok((ws, out))
    } else {
        Err(diags)
    }
}
