//! Assembling a bundle from a repo: the overlay, the layout options and
//! lock, CODEOWNERS and the graph. Shared by `rosetta atlas bundle`,
//! `export` and `serve`.

use crate::Bundle;
use crate::bundle::{Inputs, SourceInfo, build};
use rosetta_ir::{Diagnostic, Graph, Id};
use rosetta_layout::{LayoutLock, Layouts};
use rosetta_overlay::Overlay;
use std::path::{Path, PathBuf};

/// Committed map positions, next to `atlas.lock`.
pub const LAYOUT_LOCK: &str = "layout.lock";

pub fn overlay_dir(root: &Path) -> PathBuf {
    root.join(".rosetta")
}

/// The overlay, if the repo has an `atlas.toml`.
pub fn load_overlay(root: &Path) -> Option<Result<Overlay, Vec<Diagnostic>>> {
    let dir = overlay_dir(root);
    dir.join("atlas.toml")
        .is_file()
        .then(|| rosetta_overlay::load(&dir))
}

/// What the overlay says about layout: district order, pins, hidden parts.
pub fn layout_options(overlay: Option<&Overlay>) -> rosetta_layout::Options {
    let Some(o) = overlay else {
        return Default::default();
    };
    let a = &o.atlas.value;
    rosetta_layout::Options {
        order: a.layout.order.iter().map(|s| s.get_ref().clone()).collect(),
        pins: a
            .layout
            .pins
            .iter()
            .filter_map(|p| {
                Some(rosetta_layout::Pin {
                    part: Id::parse(p.part.get_ref()).ok()?,
                    at: (i32::try_from(p.at[0]).ok()?, i32::try_from(p.at[1]).ok()?),
                })
            })
            .collect(),
        hidden: a
            .view
            .hidden
            .iter()
            .filter_map(|h| Id::parse(h.get_ref()).ok())
            .collect(),
        pose: Default::default(),
    }
}

/// The committed layout lock, if there is a readable one.
pub fn read_layout_lock(root: &Path) -> Option<LayoutLock> {
    let path = overlay_dir(root).join(LAYOUT_LOCK);
    let src = std::fs::read_to_string(&path).ok()?;
    match LayoutLock::parse(&src) {
        Ok(l) => Some(l),
        Err(e) => {
            eprintln!("{}: {e}; laying the map out afresh", path.display());
            None
        }
    }
}

/// `.github/CODEOWNERS` in `root` or the nearest enclosing git repo.
pub fn codeowners(root: &Path) -> Option<String> {
    let start = root.canonicalize().ok()?;
    for dir in start.ancestors() {
        if let Ok(s) = std::fs::read_to_string(dir.join(".github/CODEOWNERS")) {
            return Some(s);
        }
        if dir.join(".git").exists() {
            break;
        }
    }
    None
}

pub struct Options<'a> {
    /// Carry the repo's absolute path, for open-in-editor links (a local
    /// server only).
    pub source: Option<&'a str>,
    /// Hide hostnames, accounts and regions.
    pub redact: bool,
    /// `YYYY-MM-DD`.
    pub today: &'a str,
}

/// Build the bundle for `root` from its extracted graph.
pub fn assemble(root: &Path, mut graph: Graph, opts: &Options) -> Result<Bundle, Vec<Diagnostic>> {
    let overlay = match load_overlay(root) {
        Some(Err(d)) => return Err(d),
        Some(Ok(o)) => Some(o),
        None => None,
    };
    let redactions = opts.redact.then(|| crate::redact::graph(&mut graph));
    let lo = layout_options(overlay.as_ref());
    let layouts = Layouts {
        logical: rosetta_layout::logical(&graph, &lo, read_layout_lock(root).as_ref()),
        deployment: rosetta_layout::deployment(&graph, &lo),
        body: rosetta_layout::body(&graph, &lo),
        poses: rosetta_layout::poses(&graph, &lo),
    };
    let reviewed = rosetta_overlay::relink::read_reviewed(&overlay_dir(root));
    let findings = overlay
        .as_ref()
        .map(|o| findings(root, &graph, o, &reviewed, opts.today))
        .unwrap_or_default();
    let owners = codeowners(root);
    let mut b = build(
        graph,
        layouts,
        &Inputs {
            root,
            overlay: overlay.as_ref(),
            reviewed: &reviewed,
            today: opts.today,
            codeowners: owners.as_deref(),
        },
    );
    b.findings = findings;
    if overlay.is_none()
        && let Ok(abs) = root.canonicalize()
        && let Some(n) = abs.file_name()
    {
        b.product.name = n.to_string_lossy().to_string();
    }
    if let Some(r) = &redactions {
        crate::redact::bundle(&mut b, r);
    } else if opts.source.is_some() || crate::discovery::eligible(&b) {
        let abs = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let files = rosetta_extract::RepoFiles::scan(&abs, &[]).ok();
        if let Some(files) = &files
            && crate::discovery::eligible(&b)
        {
            b.tours.extend(crate::discovery::suggest(&b, files));
        }
        if let Some(editor) = opts.source {
            b.source = Some(SourceInfo {
                locations: crate::evidence::resolve_in(files.as_ref(), &b.graph, &b.tours),
                root: abs.to_string_lossy().to_string(),
                editor: editor.to_string(),
            });
        }
    }
    Ok(b)
}

/// What `rosetta check` finds (without base or generated-file rules), with
/// the parts each finding names.
fn findings(
    root: &Path,
    graph: &Graph,
    overlay: &Overlay,
    reviewed: &std::collections::BTreeMap<String, rosetta_overlay::relink::Reviewed>,
    today: &str,
) -> Vec<crate::bundle::FindingInfo> {
    use std::sync::OnceLock;
    static ID: OnceLock<regex::Regex> = OnceLock::new();
    let id = ID.get_or_init(|| {
        regex::Regex::new(r"\b(?:actor|svc|store|ext|env|pkg|mod):[a-z0-9][a-z0-9._/-]*[a-z0-9]")
            .expect("valid")
    });
    let dir = overlay_dir(root);
    let lock = std::fs::read_to_string(dir.join(rosetta_check::shape::LOCK_FILE)).ok();
    let found = rosetta_check::rules::check(&rosetta_check::rules::Input {
        dir: &dir,
        graph,
        overlay: Some(Ok(overlay)),
        lock: lock.as_deref(),
        reference: None,
        outputs: &[],
        reviewed,
        today,
    });
    let base = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    found
        .into_iter()
        .map(|f| {
            let mut parts: Vec<String> = id
                .find_iter(&f.at.message)
                .map(|m| m.as_str().to_string())
                .filter(|p| !p.starts_with("env:"))
                .collect();
            parts.dedup();
            let path =
                f.at.path
                    .canonicalize()
                    .unwrap_or_else(|_| f.at.path.clone());
            crate::bundle::FindingInfo {
                rule: f.rule.to_string(),
                severity: f.severity,
                message: f.at.message.clone(),
                file: path
                    .strip_prefix(&base)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/"),
                line: f.at.line,
                parts,
            }
        })
        .collect()
}
