//! Orphans and relinking (E3.4): keeping curated notes on the right part.
//!
//! The overlay names parts by ID. When a part is renamed, its ID changes
//! and every why, decision, tour step and glossary ref on it would be
//! stranded. [`relink`] finds each ID the overlay mentions that the graph
//! no longer has, and:
//!
//! 1. **Alias.** If the linker joined it into another part (it is in that
//!    part's `aliases`), the overlay is rewritten to the kept ID.
//! 2. **Fingerprint.** `.rosetta/parts.lock.toml` keeps the fingerprint of
//!    every part the overlay mentions. A vanished ID whose fingerprint
//!    matches exactly one new part of the same family (identical content,
//!    else the single nearest SimHash within
//!    [`rosetta_ir::id::RENAME_MAX_DISTANCE`] bits) is renamed to it.
//! 3. Anything else is an **orphan**: reported with the line that names
//!    it, and, when several parts fit equally well, the candidates, so
//!    `rosetta triage` can ask.
//!
//! Rewrites go through [`crate::edit::OverlayEdit`], so each one changes
//! only the strings that held the old ID. The lock file is refreshed on
//! every run; nobody edits it by hand.

use crate::Overlay;
use crate::edit::{EditError, OverlayEdit};
use rosetta_ir::id::RENAME_MAX_DISTANCE;
use rosetta_ir::{Diagnostic, Fingerprint, Graph, Id};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, InlineTable, Item, Table};

pub const LOCK_FILE: &str = "parts.lock.toml";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relinked {
    pub from: String,
    pub to: String,
    /// `alias`, `same-content` or `similar-content`.
    pub how: &'static str,
}

#[derive(Debug, Clone)]
pub struct Orphan {
    pub id: String,
    /// Where the overlay names it (first mention).
    pub at: Diagnostic,
    /// Parts that fit equally well, when there are several.
    pub candidates: Vec<Id>,
}

#[derive(Debug, Clone, Default)]
pub struct RelinkReport {
    pub relinked: Vec<Relinked>,
    pub orphans: Vec<Orphan>,
    /// Files written (empty on a dry run).
    pub written: Vec<PathBuf>,
}

/// Read the fingerprint lock: ID -> fingerprint.
pub fn read_lock(dir: &Path) -> BTreeMap<String, Fingerprint> {
    let Ok(s) = std::fs::read_to_string(dir.join(LOCK_FILE)) else {
        return BTreeMap::new();
    };
    let Ok(v) = s.parse::<toml::Table>() else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    if let Some(parts) = v.get("parts").and_then(|p| p.as_table()) {
        for (id, fp) in parts {
            let digest = fp.get("digest").and_then(|d| d.as_str());
            let simhash = fp.get("simhash").and_then(|d| d.as_str());
            if let (Some(d), Some(s)) = (digest, simhash) {
                out.insert(
                    id.clone(),
                    Fingerprint {
                        digest: d.into(),
                        simhash: s.into(),
                    },
                );
            }
        }
    }
    out
}

fn lock_doc(parts: &BTreeMap<String, Fingerprint>) -> DocumentMut {
    let mut doc = DocumentMut::new();
    doc.decor_mut().set_prefix(
        "# Fingerprints of the parts this overlay names, so renames can be\n\
         # followed (rosetta overlay relink). Written by rosetta; do not edit.\n",
    );
    let mut t = Table::new();
    for (id, fp) in parts {
        let mut it = InlineTable::new();
        it.insert("digest", fp.digest.as_str().into());
        it.insert("simhash", fp.simhash.as_str().into());
        t.insert(id, Item::Value(it.into()));
    }
    doc.insert("parts", Item::Table(t));
    doc
}

/// Relink `overlay` (loaded from `dir`) to `graph`. With `write`, rewrite
/// the overlay and the lock file; otherwise only report.
pub fn relink(
    dir: &Path,
    overlay: &Overlay,
    graph: &Graph,
    write: bool,
) -> Result<RelinkReport, EditError> {
    let known: BTreeSet<&str> = graph
        .nodes
        .iter()
        .map(|n| n.id.as_str())
        .chain(graph.environments.iter().map(|e| e.id.as_str()))
        .collect();
    let refs = overlay.references();
    let referenced: BTreeSet<String> = refs.iter().map(|(_, id)| id.clone()).collect();
    let lock = read_lock(dir);
    let mut report = RelinkReport::default();

    // Parts a vanished ID may have become: present now, not already named
    // by the overlay, not fingerprinted under another live ID.
    let fresh: Vec<(&Id, &Fingerprint)> = graph
        .nodes
        .iter()
        .filter(|n| !referenced.contains(n.id.as_str()))
        .filter_map(|n| n.fingerprint.as_ref().map(|f| (&n.id, f)))
        .collect();
    let mut taken: BTreeSet<Id> = BTreeSet::new();
    let mut seen = BTreeSet::new();
    for (at, id) in &refs {
        if known.contains(id.as_str()) || !seen.insert(id.clone()) {
            continue;
        }
        // 1. A join kept another ID.
        if let Some(n) = graph
            .nodes
            .iter()
            .find(|n| n.aliases.iter().any(|a| a.as_str() == id))
        {
            report.relinked.push(Relinked {
                from: id.clone(),
                to: n.id.to_string(),
                how: "alias",
            });
            continue;
        }
        // 2. Same or similar content.
        let mut candidates = Vec::new();
        if let (Some(old), Ok(old_id)) = (lock.get(id), Id::parse(id)) {
            let same: Vec<&Id> = fresh
                .iter()
                .filter(|(n, f)| n.family() == old_id.family() && f.digest == old.digest)
                .filter(|(n, _)| !taken.contains(*n))
                .map(|(n, _)| *n)
                .collect();
            let near: Vec<(u32, &Id)> = fresh
                .iter()
                .filter(|(n, _)| n.family() == old_id.family() && !taken.contains(*n))
                .map(|(n, f)| (old.distance(f), *n))
                .filter(|(d, _)| *d <= RENAME_MAX_DISTANCE)
                .collect();
            let best = near.iter().map(|(d, _)| *d).min();
            let nearest: Vec<&Id> = near
                .iter()
                .filter(|(d, _)| Some(*d) == best)
                .map(|(_, n)| *n)
                .collect();
            let hit = match (same.as_slice(), nearest.as_slice()) {
                ([one], _) => Some(((*one).clone(), "same-content")),
                ([], [one]) => Some(((*one).clone(), "similar-content")),
                ([], many) => {
                    candidates = many.iter().map(|n| (*n).clone()).collect();
                    None
                }
                (many, _) => {
                    candidates = many.iter().map(|n| (*n).clone()).collect();
                    None
                }
            };
            if let Some((to, how)) = hit {
                taken.insert(to.clone());
                report.relinked.push(Relinked {
                    from: id.clone(),
                    to: to.to_string(),
                    how,
                });
                continue;
            }
        }
        let mut at = at.clone();
        at.message = format!("`{id}` is not a part of the current graph (renamed or removed?)");
        candidates.sort();
        report.orphans.push(Orphan {
            id: id.clone(),
            at,
            candidates,
        });
    }

    let mut edit = OverlayEdit::open(dir);
    for r in &report.relinked {
        edit.rename_id(&r.from, &r.to)?;
    }
    // Refresh the lock: every live part the overlay names, plus the old
    // fingerprints of orphans, so a later run can still follow them.
    let renamed: BTreeMap<&str, &str> = report
        .relinked
        .iter()
        .map(|r| (r.from.as_str(), r.to.as_str()))
        .collect();
    let mut parts = BTreeMap::new();
    for id in &referenced {
        let now = renamed.get(id.as_str()).copied().unwrap_or(id);
        match graph
            .nodes
            .iter()
            .find(|n| n.id.as_str() == now)
            .and_then(|n| n.fingerprint.clone())
        {
            Some(fp) => {
                parts.insert(now.to_string(), fp);
            }
            None => {
                if let Some(fp) = lock.get(id) {
                    parts.insert(id.clone(), fp.clone());
                }
            }
        }
    }
    if !parts.is_empty() || dir.join(LOCK_FILE).exists() {
        edit.set_raw(LOCK_FILE, lock_doc(&parts))?;
    }
    if write {
        report.written = edit.save()?;
    }
    Ok(report)
}
