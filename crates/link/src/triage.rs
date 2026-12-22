//! The triage queue (E3.5): what Rosetta could not decide, for a person.
//!
//! [`questions`] gathers every open question; [`apply`] records an answer
//! in the overlay. Each question has a stable key; once answered (in
//! `.rosetta/triage.toml`) it never comes back, and the answer feeds the
//! next run.
//!
//! | Topic | Key | Asked when | `accept` | `alias VALUE` | `ignore` |
//! |---|---|---|---|---|---|
//! | `link` | `link:A:B` | the linker joined two parts with confidence under 80% | keep the join (confidence 100) | | undo it on later runs |
//! | `link` | `catalog:`, `code:`, `stand-in:` + ID | a join had several candidates | `accept ID`: join that one | | leave them apart |
//! | `edge` | `reads:...`, `calls:...` | code uses a store or service and several fit | `accept ID`: draw the edge to it | | draw nothing |
//! | `part` | `undeployed:ID` | a built unit nothing deploys was dropped | keep it | | confirm it is not a part |
//! | `part` | `scope:ID` | the part appears to be a lab, test or build input | set `scope = product` | | keep its inferred scope |
//! | `external` | `external:ECO:PKG` | a dependency looks like a vendor SDK the registry lacks | draw `calls` to it (`accept NAME` to name it) | | not a service |
//! | `domain` | `domain:ID` | a part's domain was guessed | add it to the suggested domain | `alias DOMAIN`: add it there instead | keep guessing |
//! | `glossary` | `term:WORD` | a word looks project-specific | `accept "DEFINITION"`: add the term | `alias TERM`: add as another spelling | not a term |
//! | `orphan` | `orphan:ID` | the overlay names a part the graph lacks | `accept ID`: rename it everywhere | | stop asking |
//!
//! Every answer is also written to `triage.toml` with who gave it and when.

use crate::glossary::{self, TermCandidate};
use crate::linker::link_key;
use rosetta_ir::{Evidence, Family, Graph, Id, Record, RecordKind, slugify};
use rosetta_overlay::Overlay;
use rosetta_overlay::edit::{EditError, OverlayEdit};
use rosetta_overlay::relink::Orphan;
use rosetta_overlay::schema::Answer;
use serde::Serialize;
use std::collections::BTreeSet;

/// Joins below this confidence are put to a person.
pub const CONFIRM_BELOW: u8 = 80;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Question {
    pub key: String,
    pub topic: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<Id>,
    pub text: String,
    /// What an `accept` may choose between, when there is a choice.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<String>,
    /// What `accept` without a value means: the suggested domain or term.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<Evidence>,
    /// Parts a glossary term refers to.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<Id>,
}

fn topic_of(key: &str) -> &'static str {
    match key.split(':').next().unwrap_or("") {
        "catalog" | "code" | "stand-in" | "link" => "link",
        "undeployed" | "scope" | "launch" => "part",
        "external" => "external",
        "domain" => "domain",
        "term" => "glossary",
        "orphan" => "orphan",
        _ => "edge",
    }
}

/// Every open question. `general` holds general-vocabulary words for the
/// glossary (registry names); `orphans` come from a dry-run relink.
pub fn questions(
    g: &Graph,
    records: &[Record],
    overlay: Option<&Overlay>,
    orphans: &[Orphan],
    general: &BTreeSet<String>,
) -> Vec<Question> {
    let vocab = glossary::Vocab {
        general: general.clone(),
        ..Default::default()
    };
    questions_with(g, records, overlay, orphans, &vocab)
}

/// [`questions`], with the product's text for glossary candidates (E10).
pub fn questions_with(
    g: &Graph,
    records: &[Record],
    overlay: Option<&Overlay>,
    orphans: &[Orphan],
    vocab: &glossary::Vocab,
) -> Vec<Question> {
    let decided = overlay.map(|o| o.decisions()).unwrap_or_default();
    let mut out: Vec<Question> = Vec::new();

    // From the linker and extractors.
    for r in records.iter().filter(|r| r.kind == RecordKind::Triage) {
        out.push(Question {
            key: r.name.clone(),
            topic: topic_of(&r.name),
            part: r.part.clone(),
            text: r.detail.clone().unwrap_or_default(),
            candidates: r.targets.iter().map(Id::to_string).collect(),
            suggestion: None,
            evidence: Some(r.evidence.clone()),
            refs: Vec::new(),
        });
    }

    // Joins worth a second look.
    for r in records.iter().filter(|r| r.kind == RecordKind::Link) {
        let conf: u8 = r
            .detail
            .as_deref()
            .and_then(|d| d.trim_end_matches('%').parse().ok())
            .unwrap_or(100);
        let (Some(keep), [joined]) = (&r.part, r.targets.as_slice()) else {
            continue;
        };
        if conf >= CONFIRM_BELOW || g.node(keep).is_none() {
            continue;
        }
        out.push(Question {
            key: link_key(keep, joined),
            topic: "link",
            part: Some(keep.clone()),
            text: format!(
                "`{joined}` was joined into `{keep}` ({}, {conf}%): are they the same part?",
                r.name
            ),
            candidates: Vec::new(),
            suggestion: None,
            evidence: Some(r.evidence.clone()),
            refs: Vec::new(),
        });
    }

    // Guessed domains; with one domain there is nothing to choose.
    let domains: BTreeSet<&str> = g.nodes.iter().filter_map(|n| n.domain.as_deref()).collect();
    for n in g.nodes.iter().filter(|_| domains.len() > 1) {
        let from = n.attrs.get("domain_from").map(|v| v.as_str());
        if !matches!(n.id.family(), Family::Svc | Family::Store)
            || n.layer.is_some()
            || !matches!(from, Some("neighbours" | "folder" | "product"))
        {
            continue;
        }
        let Some(d) = &n.domain else { continue };
        out.push(Question {
            key: format!("domain:{}", n.id),
            topic: "domain",
            part: Some(n.id.clone()),
            text: format!(
                "Put `{}` in domain `{d}`? (guessed from its {})",
                n.id,
                match from {
                    Some("neighbours") => "connections",
                    Some("folder") => "folder",
                    _ => "product",
                }
            ),
            candidates: Vec::new(),
            suggestion: Some(d.clone()),
            evidence: None,
            refs: Vec::new(),
        });
    }

    // Glossary candidates.
    let known: BTreeSet<String> = overlay
        .and_then(|o| o.glossary.as_ref())
        .map(|gl| {
            gl.value
                .terms
                .iter()
                .flat_map(|t| std::iter::once(t.term.get_ref()).chain(t.aliases.iter()))
                .map(|s| s.to_lowercase())
                .collect()
        })
        .unwrap_or_default();
    for TermCandidate {
        term,
        refs,
        seen_in,
        evidence,
        ..
    } in glossary::rank(g, records, vocab, &known)
        .into_iter()
        .take(glossary::MAX_CANDIDATES)
    {
        out.push(Question {
            key: format!("term:{}", slugify(&term)),
            topic: "glossary",
            part: None,
            text: format!(
                "Is \"{term}\" a term people here must learn? (seen in: {})",
                seen_in.join(", ")
            ),
            candidates: Vec::new(),
            suggestion: Some(term),
            evidence,
            refs,
        });
    }

    for o in orphans {
        out.push(Question {
            key: format!("orphan:{}", o.id),
            topic: "orphan",
            part: None,
            text: format!("{}", o.at),
            candidates: o.candidates.iter().map(Id::to_string).collect(),
            suggestion: None,
            evidence: None,
            refs: Vec::new(),
        });
    }

    out.retain(|q| !decided.contains_key(&q.key));
    out.sort_by(|a, b| (a.topic, &a.key).cmp(&(b.topic, &b.key)));
    out.dedup_by(|a, b| a.key == b.key);
    out
}

/// Record `answer` to `q` in the overlay being edited. Fails, writing
/// nothing, if the answer does not fit the question.
pub fn apply(
    edit: &mut OverlayEdit,
    q: &Question,
    answer: Answer,
    value: Option<&str>,
    by: &str,
    date: &str,
) -> Result<(), EditError> {
    let bad = |m: String| Err(EditError::Invalid(m));
    if answer == Answer::Alias && value.is_none() {
        return bad(format!(
            "`alias` needs a value: what `{}` is another name for",
            q.key
        ));
    }
    if answer == Answer::Accept
        && !q.candidates.is_empty()
        && !value.is_some_and(|v| q.candidates.iter().any(|c| c == v))
    {
        return bad(format!(
            "`accept` needs one of: {}",
            q.candidates.join(", ")
        ));
    }
    if answer == Answer::Alias && !matches!(q.topic, "domain" | "glossary") {
        return bad(format!("`alias` does not apply to {} questions", q.topic));
    }
    match (q.topic, answer) {
        ("domain", Answer::Accept | Answer::Alias) => {
            let domain = match answer {
                Answer::Alias => slugify(value.unwrap_or_default()),
                _ => q.suggestion.clone().unwrap_or_default(),
            };
            let part = q.part.as_ref().map(Id::to_string).unwrap_or_default();
            edit.add_member(&domain, &part)?;
        }
        ("glossary", Answer::Accept) => {
            let Some(def) = value.filter(|v| !v.trim().is_empty()) else {
                return bad("accepting a term needs its definition as the value".into());
            };
            let term = q.suggestion.clone().unwrap_or_default();
            let refs: Vec<String> = q.refs.iter().map(Id::to_string).collect();
            edit.add_term(&term, def, &refs, false)?;
        }
        ("glossary", Answer::Alias) => {
            let term = q.suggestion.clone().unwrap_or_default();
            edit.add_term_alias(value.unwrap_or_default(), &term)?;
        }
        ("orphan", Answer::Accept) => {
            let from = q.key.trim_start_matches("orphan:");
            if let Some(to) = value {
                edit.rename_id(from, to)?;
            }
        }
        _ => {}
    }
    // Choices (`accept ID`) and names (`accept NAME` for externals) are
    // kept with the answer; a glossary definition already lives in the
    // glossary.
    let keep_value = match (q.topic, answer) {
        ("glossary", Answer::Accept) => None,
        _ => value,
    };
    edit.answer(&q.key, answer, keep_value, by, date)
}
