//! Write-back from the viewer (E8.4): edits become changes to the overlay
//! files, made with `toml_edit` so they show as clean git diffs. Reasons
//! (whys, decisions) are written as `proposed` until a reviewed pull
//! request accepts them; structure (domains, boundaries) is plain overlay
//! that the PR review covers (D2).
//!
//! The review queue (E8.5) lists overlay references to parts that no
//! longer exist and identity joins too uncertain to trust, and resolves
//! them through the same answers `rosetta triage` records.

use rosetta_extract::Record;
use rosetta_ir::Graph;
use rosetta_link::triage::{self, Question};
use rosetta_overlay::edit::{EditError, OverlayEdit};
use rosetta_overlay::schema::Answer;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Edit {
    /// Why a part exists or was chosen.
    Why { part: String, text: String },
    /// A decision about one or more parts.
    Decision {
        parts: Vec<String>,
        title: String,
        text: String,
    },
    /// Move a part to a domain (created if new).
    Domain { part: String, domain: String },
    /// Rename a domain: its label on the map.
    DomainName { domain: String, name: String },
    /// A connection that must not exist.
    Boundary {
        id: String,
        text: String,
        from: String,
        to: String,
        #[serde(default)]
        except: Vec<String>,
    },
    /// A tour recorded in the viewer.
    Tour {
        id: String,
        title: String,
        #[serde(default)]
        description: Option<String>,
        steps: Vec<TourStep>,
    },
    /// Answer a review-queue question.
    Resolve {
        key: String,
        answer: QueueAnswer,
        #[serde(default)]
        value: Option<String>,
    },
}

#[derive(Debug, Clone, Deserialize)]
pub struct TourStep {
    pub target: String,
    #[serde(default)]
    pub title: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueAnswer {
    /// Confirm a link, or point an orphaned reference at `value`.
    Accept,
    /// No: drop the link, or leave the reference; never ask again.
    Ignore,
}

/// What the edit wrote.
#[derive(Debug, Clone, Serialize)]
pub struct Written {
    pub files: Vec<String>,
}

/// The domain a part belongs to now, from the graph.
fn domain_of(graph: &Graph, part: &str) -> Option<String> {
    graph
        .nodes
        .iter()
        .find(|n| n.id.as_str() == part || n.aliases.iter().any(|a| a.as_str() == part))
        .and_then(|n| n.domain.clone())
}

fn invalid(m: impl Into<String>) -> EditError {
    EditError::Invalid(m.into())
}

/// Apply one edit to the overlay of `root`. Fails, writing nothing, when the
/// edit does not fit or would leave an invalid overlay.
pub fn apply(
    root: &Path,
    graph: &Graph,
    records: &[Record],
    edit: &Edit,
    by: &str,
    date: &str,
) -> Result<Written, EditError> {
    let dir = root.join(".rosetta");
    if !dir.join("atlas.toml").is_file() {
        return Err(invalid("this repo has no atlas; run `rosetta init` first"));
    }
    let known = |id: &str| graph.nodes.iter().any(|n| n.id.as_str() == id);
    let mut e = OverlayEdit::open(&dir);
    match edit {
        Edit::Why { part, text } => {
            if !known(part) {
                return Err(invalid(format!("no part `{part}`")));
            }
            let domain =
                domain_of(graph, part).ok_or_else(|| invalid(format!("`{part}` has no domain")))?;
            e.propose_why(&domain, part, text, by, date)?;
        }
        Edit::Decision { parts, title, text } => {
            let Some(first) = parts.first() else {
                return Err(invalid("a decision is about at least one part"));
            };
            if let Some(p) = parts.iter().find(|p| !known(p)) {
                return Err(invalid(format!("no part `{p}`")));
            }
            let domain = domain_of(graph, first)
                .ok_or_else(|| invalid(format!("`{first}` has no domain")))?;
            e.propose_decision(&domain, parts, title, text, by, date)?;
        }
        Edit::Domain { part, domain } => {
            if !known(part) {
                return Err(invalid(format!("no part `{part}`")));
            }
            let slug = rosetta_ir::slugify(domain);
            if slug.is_empty() {
                return Err(invalid("a domain needs a name"));
            }
            e.move_to_domain(part, &slug)?;
        }
        Edit::DomainName { domain, name } => e.set_domain_name(domain, name)?,
        Edit::Boundary {
            id,
            text,
            from,
            to,
            except,
        } => e.add_boundary(&rosetta_ir::slugify(id), text, from, to, except)?,
        Edit::Tour {
            id,
            title,
            description,
            steps,
        } => {
            if let Some(s) = steps.iter().find(|s| !known(&s.target)) {
                return Err(invalid(format!("no part `{}`", s.target)));
            }
            let steps: Vec<(String, Option<String>, String)> = steps
                .iter()
                .map(|s| (s.target.clone(), s.title.clone(), s.text.clone()))
                .collect();
            e.write_tour(
                &rosetta_ir::slugify(id),
                title,
                description.as_deref(),
                &steps,
            )?;
        }
        Edit::Resolve { key, answer, value } => {
            let qs = queue(root, graph, records);
            let q = qs
                .iter()
                .find(|q| &q.key == key)
                .ok_or_else(|| invalid(format!("`{key}` is not in the review queue")))?;
            let a = match answer {
                QueueAnswer::Accept => Answer::Accept,
                QueueAnswer::Ignore => Answer::Ignore,
            };
            triage::apply(&mut e, q, a, value.as_deref(), by, date)?;
        }
    }
    let written = e.save_checked()?;
    Ok(Written {
        files: written.iter().map(|p| rel(root, p)).collect(),
    })
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/")
}

/// The review queue: orphaned references and uncertain links.
pub fn queue(root: &Path, graph: &Graph, records: &[Record]) -> Vec<Question> {
    let dir = root.join(".rosetta");
    let overlay = match rosetta_overlay::load(&dir) {
        Ok(o) if dir.join("atlas.toml").is_file() => Some(o),
        _ => None,
    };
    let orphans = match &overlay {
        Some(o) => rosetta_overlay::relink::relink(&dir, o, graph, false)
            .map(|r| r.orphans)
            .unwrap_or_default(),
        None => Vec::new(),
    };
    let general: BTreeSet<String> = BTreeSet::new();
    triage::questions(graph, records, overlay.as_ref(), &orphans, &general)
        .into_iter()
        .filter(|q| matches!(q.topic, "orphan" | "link"))
        .map(|mut q| {
            // An orphan with no candidate can still be pointed at any part
            // of its family.
            if q.topic == "orphan" && q.candidates.is_empty() {
                let id = q.key.trim_start_matches("orphan:");
                let family = id.split(':').next().unwrap_or_default();
                q.candidates = graph
                    .nodes
                    .iter()
                    .filter(|n| n.id.family().prefix() == family)
                    .map(|n| n.id.to_string())
                    .collect();
            }
            q
        })
        .collect()
}
