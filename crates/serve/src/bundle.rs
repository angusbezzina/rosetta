//! The bundle: everything the viewer draws, in one JSON document. `rosetta
//! atlas serve` serves it at `/api/bundle`; `rosetta atlas export --html`
//! embeds it in the page. Its schema is `schema/bundle.schema.json`, typed
//! for the viewer in `viewer/src/generated/bundle.ts`.

use rosetta_check::rules::{days, material_change};
use rosetta_ir::{Diagnostic, Graph};
use rosetta_layout::Layouts;
use rosetta_overlay::Overlay;
use rosetta_overlay::relink::Reviewed;
pub use rosetta_overlay::schema::{Author, DecisionState, Status, ViewMode};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Version of the bundle document.
pub const BUNDLE_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Bundle {
    /// Always 1.
    pub schema: u32,
    pub product: ProductInfo,
    /// The vocabulary of each profile the product selects: its kinds,
    /// connection kinds and legend. The views draw from this.
    pub profiles: Vec<rosetta_profile::Profile>,
    pub view: ViewInfo,
    pub graph: Graph,
    pub layouts: Layouts,
    /// Sorted by ID.
    pub domains: Vec<DomainInfo>,
    /// Whys, decisions and hosting reasons, in file order.
    pub notes: Vec<Note>,
    /// Glossary terms, sorted.
    pub terms: Vec<TermInfo>,
    pub tours: Vec<TourInfo>,
    /// What `rosetta check` finds right now, for the failing-checks layer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<FindingInfo>,
    /// Connections that must not exist (`[[boundary]]` in atlas.toml).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boundaries: Vec<BoundaryInfo>,
    /// Where the source lives, for open-in-editor links. Only a local
    /// server sets it; exports never carry paths from the machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceInfo>,
    /// True when an export deliberately omits evidence and deployment details.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub redacted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProductInfo {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ViewInfo {
    /// The view new readers open on.
    pub default: ViewMode,
    /// `logical` or `deployment`.
    pub projection: rosetta_layout::Projection,
    /// Layers shown by default, by name.
    pub layers: BTreeMap<String, bool>,
    /// Parts hidden from every view.
    pub hidden: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DomainInfo {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Code owners of the domain's file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owners: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NoteKind {
    Why,
    Decision,
    Hosting,
}

/// A reason a person (or an agent) gave about parts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Note {
    pub kind: NoteKind,
    /// Part IDs it is about.
    pub targets: Vec<String>,
    pub domain: String,
    /// A decision's title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub text: String,
    /// Where it runs, for a hosting reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    pub by: String,
    pub date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed: Option<String>,
    pub status: Status,
    pub author: Author,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_by: Option<String>,
    /// A decision's state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<DecisionState>,
    /// Why it may no longer hold; empty when it is fresh.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stale: Vec<String>,
    /// The overlay file, relative to the repo root.
    pub file: String,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TermInfo {
    pub term: String,
    pub definition: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub avoid: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<String>,
    pub status: Status,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TourInfo {
    pub id: String,
    pub title: String,
    /// Suggested from static source landmarks. Authored tours omit this flag.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suggested: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub steps: Vec<StepInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StepInfo {
    pub target: String,
    /// Local source landmark on the target. Does not imply a transition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<rosetta_ir::Evidence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<rosetta_overlay::schema::Via>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<String>,
}

impl From<&rosetta_overlay::schema::Step> for StepInfo {
    fn from(s: &rosetta_overlay::schema::Step) -> Self {
        Self {
            target: s.target.get_ref().clone(),
            evidence: None,
            title: s.title.clone(),
            text: s.text.clone(),
            via: s.via.clone(),
            condition: s.condition.clone(),
            outcome: s.outcome.clone(),
            gap: s.gap.clone(),
        }
    }
}

impl StepInfo {
    pub fn edge<'a>(&self, graph: &'a Graph) -> Option<&'a rosetta_ir::Edge> {
        self.via.as_ref()?.edge(graph, &self.target)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FindingInfo {
    pub rule: String,
    pub severity: rosetta_overlay::schema::Severity,
    pub message: String,
    pub file: String,
    pub line: usize,
    /// Part IDs the finding names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoundaryInfo {
    pub id: String,
    pub text: String,
    /// `*`, a domain id or a part ID.
    pub from: String,
    /// A domain id or a part ID.
    pub to: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub except: Vec<String>,
    /// Edge kinds covered; empty means calls, publishes, consumes, reads, writes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<rosetta_ir::EdgeKind>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SourceInfo {
    /// Absolute path of the repo root.
    pub root: String,
    /// Link template with `{path}` (absolute) and `{line}`, such as
    /// `vscode://file/{path}:{line}`.
    pub editor: String,
    /// Local evidence resolved in this snapshot. Never embedded in exports.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locations: Vec<crate::evidence::Location>,
}

/// What goes into a bundle besides the graph and layouts.
pub struct Inputs<'a> {
    pub root: &'a Path,
    pub overlay: Option<&'a Overlay>,
    /// `[reviewed]` from `parts.lock.toml`.
    pub reviewed: &'a BTreeMap<String, Reviewed>,
    /// `YYYY-MM-DD`, for staleness by age.
    pub today: &'a str,
    /// `.github/CODEOWNERS`, if any.
    pub codeowners: Option<&'a str>,
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Owners of the CODEOWNERS line whose pattern names `domains/<id>.toml`.
/// The last matching line wins, as in GitHub.
fn owners_of(codeowners: &str, domain: &str) -> Vec<String> {
    let file = format!("domains/{domain}.toml");
    let mut out = Vec::new();
    for line in codeowners.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let mut words = line.split_whitespace();
        if let Some(pat) = words.next()
            && pat.ends_with(&file)
        {
            out = words.map(str::to_string).collect();
        }
    }
    out
}

/// Build the bundle.
pub fn build(graph: Graph, layouts: Layouts, i: &Inputs) -> Bundle {
    let mut b = Bundle {
        schema: BUNDLE_VERSION,
        redacted: false,
        product: ProductInfo {
            name: i
                .root
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "product".into()),
            description: None,
        },
        profiles: rosetta_profile::get(rosetta_profile::DEFAULT)
            .into_iter()
            .cloned()
            .collect(),
        view: ViewInfo {
            default: ViewMode::Map,
            projection: rosetta_layout::Projection::Logical,
            layers: BTreeMap::new(),
            hidden: Vec::new(),
        },
        graph,
        layouts,
        domains: Vec::new(),
        notes: Vec::new(),
        terms: Vec::new(),
        tours: Vec::new(),
        findings: Vec::new(),
        boundaries: Vec::new(),
        source: None,
    };
    let Some(o) = i.overlay else {
        return b;
    };
    let a = &o.atlas.value;
    b.product = ProductInfo {
        name: a.product.name.clone(),
        description: a.product.description.clone(),
    };
    b.profiles = a
        .product
        .profiles
        .iter()
        .filter_map(|p| rosetta_profile::get(p.get_ref()))
        .cloned()
        .collect();
    b.view = ViewInfo {
        default: a.view.default,
        projection: match a.view.projection {
            rosetta_overlay::schema::Projection::Logical => rosetta_layout::Projection::Logical,
            rosetta_overlay::schema::Projection::Deployment => {
                rosetta_layout::Projection::Deployment
            }
        },
        layers: a.view.layers.clone(),
        hidden: a.view.hidden.iter().map(|h| h.get_ref().clone()).collect(),
    };
    b.boundaries = a
        .boundaries
        .iter()
        .map(|x| BoundaryInfo {
            id: x.id.get_ref().clone(),
            text: x.text.clone(),
            from: x.from.get_ref().clone(),
            to: x.to.get_ref().clone(),
            except: x.except.iter().map(|e| e.get_ref().clone()).collect(),
            kinds: x.kinds.clone(),
        })
        .collect();
    let max_age = i64::from(a.check.stale_after_days);
    let today = days(i.today);
    for d in &o.domains {
        let v = &d.value;
        let id = v.id.get_ref().clone();
        b.domains.push(DomainInfo {
            id: id.clone(),
            name: v.name.clone(),
            description: v.description.clone(),
            owners: i.codeowners.map(|c| owners_of(c, &id)).unwrap_or_default(),
        });
        let file = rel(i.root, &d.path);
        let line =
            |span: std::ops::Range<usize>| Diagnostic::at(&d.path, &d.source, Some(span), "").line;
        let stale =
            |targets: &[String], date: &toml_date::Date, reviewed: Option<&toml_date::Date>| {
                let eff = reviewed.unwrap_or(date).to_string();
                let mut out = Vec::new();
                if let (Some(t), Some(e)) = (today, days(&eff))
                    && t - e > max_age
                {
                    out.push(format!("last reviewed {eff}, over {max_age} days ago"));
                }
                for t in targets {
                    if let Some(r) = i.reviewed.get(t)
                        && let Some(why) = material_change(&b.graph, t, r)
                    {
                        out.push(format!("{t} changed since it was reviewed ({why})"));
                    }
                }
                out
            };
        for w in &v.whys {
            let targets = vec![w.target.get_ref().clone()];
            let s = stale(&targets, &w.date, w.reviewed.as_ref());
            b.notes.push(Note {
                kind: NoteKind::Why,
                targets,
                domain: id.clone(),
                title: None,
                text: w.text.clone(),
                host: None,
                by: w.by.clone(),
                date: w.date.to_string(),
                reviewed: w.reviewed.map(|r| r.to_string()),
                status: w.status,
                author: w.author,
                approved_by: w.approved_by.clone(),
                state: None,
                stale: s,
                file: file.clone(),
                line: line(w.target.span()),
            });
        }
        for dec in &v.decisions {
            let targets: Vec<String> = dec.targets.iter().map(|t| t.get_ref().clone()).collect();
            let s = stale(&targets, &dec.date, dec.reviewed.as_ref());
            b.notes.push(Note {
                kind: NoteKind::Decision,
                targets,
                domain: id.clone(),
                title: Some(dec.title.clone()),
                text: dec.text.clone(),
                host: None,
                by: dec.by.clone(),
                date: dec.date.to_string(),
                reviewed: dec.reviewed.map(|r| r.to_string()),
                status: dec.status,
                author: dec.author,
                approved_by: dec.approved_by.clone(),
                state: Some(dec.state),
                stale: s,
                file: file.clone(),
                line: line(dec.id.span()),
            });
        }
        for h in &v.hosting {
            let targets = vec![h.target.get_ref().clone()];
            let s = stale(&targets, &h.date, h.reviewed.as_ref());
            b.notes.push(Note {
                kind: NoteKind::Hosting,
                targets,
                domain: id.clone(),
                title: None,
                text: h.reason.clone(),
                host: Some(h.host.clone()),
                by: h.by.clone(),
                date: h.date.to_string(),
                reviewed: h.reviewed.map(|r| r.to_string()),
                status: h.status,
                author: h.author,
                approved_by: h.approved_by.clone(),
                state: None,
                stale: s,
                file: file.clone(),
                line: line(h.target.span()),
            });
        }
    }
    b.domains.sort_by(|x, y| x.id.cmp(&y.id));
    if let Some(g) = &o.glossary {
        for t in &g.value.terms {
            b.terms.push(TermInfo {
                term: t.term.get_ref().clone(),
                definition: t.definition.clone(),
                aliases: t.aliases.clone(),
                avoid: t.avoid.clone(),
                refs: t.refs.iter().map(|r| r.get_ref().clone()).collect(),
                status: t.status,
            });
        }
        b.terms
            .sort_by_key(|t| (t.term.to_lowercase(), t.term.clone()));
    }
    for t in &o.tours {
        b.tours.push(TourInfo {
            id: t.value.id.get_ref().clone(),
            title: t.value.title.clone(),
            suggested: false,
            description: t.value.description.clone(),
            steps: t.value.steps.iter().map(StepInfo::from).collect(),
        });
    }
    b.tours.sort_by(|x, y| x.id.cmp(&y.id));
    b
}

/// Private module alias so signatures read naturally.
mod toml_date {
    pub type Date = toml::value::Datetime;
}

impl Bundle {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("bundle serialises")
    }
}

/// JSON Schema of [`Bundle`].
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(Bundle);
    serde_json::to_string_pretty(&schema).expect("schema serialises") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codeowners_last_match_wins() {
        let c = "# x\n/.rosetta/ @a\n/.rosetta/domains/shop.toml @b @c\n/.rosetta/domains/shop.toml @d\n";
        assert_eq!(owners_of(c, "shop"), vec!["@d"]);
        assert!(owners_of(c, "other").is_empty());
    }
}
