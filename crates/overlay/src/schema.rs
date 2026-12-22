//! Overlay schema v1: the curated files under `.rosetta/`.
//!
//! | File | Holds |
//! |---|---|
//! | `atlas.toml` | the product and the default view |
//! | `domains/<id>.toml` | one domain: its members, whys, decisions and hosting reasons |
//! | `tours/<id>.toml` | a guided walk through the map |
//! | `glossary.toml` | project-specific terms |
//! | `triage.toml` | answers to `rosetta triage` questions, so they never come back |
//!
//! One file per domain lets CODEOWNERS give each domain its own owner.
//! Dates are TOML dates (`date = 2026-12-01`, unquoted).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_spanned::Spanned;
use toml::value::Datetime;

/// A string with its location in the file, for line-numbered errors.
pub type S<T> = Spanned<T>;

// ── atlas.toml ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AtlasFile {
    /// Overlay schema version. Always 1.
    #[serde(default = "one")]
    pub schema: u32,
    pub product: Product,
    #[serde(default)]
    pub view: View,
    /// What `rosetta check` enforces (D2).
    #[serde(default)]
    pub check: CheckPolicy,
    /// Connections that must not exist.
    #[serde(default, rename = "boundary")]
    pub boundaries: Vec<Boundary>,
    /// Bounds on a measured attribute of parts or connections.
    #[serde(default, rename = "limit")]
    pub limits: Vec<Limit>,
    /// Files `rosetta atlas build` writes besides `atlas.lock`.
    #[serde(default)]
    pub outputs: Outputs,
    /// Where things go on the map (see `docs/layout.md`).
    #[serde(default)]
    pub layout: LayoutPrefs,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LayoutPrefs {
    /// District order when the map is laid out afresh, by domain id.
    /// Unlisted domains follow by id. A committed `layout.lock` wins.
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub order: Vec<S<String>>,
    /// Parts pinned to a lot in their district.
    #[serde(default, rename = "pin")]
    pub pins: Vec<LayoutPin>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LayoutPin {
    /// The part's ID.
    #[schemars(with = "String")]
    pub part: S<String>,
    /// `[column, row]` from the district's north-west corner, in lots.
    pub at: [u32; 2],
}

fn one() -> u32 {
    1
}

/// The rules `rosetta check` runs, by name (see `docs/check.md`).
pub const CHECK_RULES: &[&str] = &[
    "schema",
    "dangling",
    "generated",
    "unmapped",
    "new-external",
    "hosting-moved",
    "shape",
    "boundary",
    "limit",
    "missing-why",
    "stale",
    "proposed",
    "agent-approved",
    "glossary",
    "unanchored",
    "empty",
];

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Fails the check.
    Error,
    /// Reported; does not fail.
    Warn,
    /// Not run.
    Off,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckPolicy {
    /// Part families (`svc`, `store`, `ext`...) where every part needs a why.
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub why_required: Vec<S<String>>,
    /// A why, decision or hosting reason not reviewed for this many days is stale.
    #[serde(default = "default_stale_days")]
    pub stale_after_days: u32,
    /// Severity per rule, overriding the default.
    #[serde(default)]
    pub severity: std::collections::BTreeMap<String, Severity>,
}

fn default_stale_days() -> u32 {
    365
}

impl Default for CheckPolicy {
    fn default() -> Self {
        CheckPolicy {
            why_required: Vec::new(),
            stale_after_days: default_stale_days(),
            severity: Default::default(),
        }
    }
}

/// A connection that must not exist: no edge from `from` to `to`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Boundary {
    /// A slug, unique in the file.
    #[schemars(with = "String")]
    pub id: S<String>,
    /// Why the boundary exists.
    pub text: String,
    /// `*` (anything outside `to`), a domain id or a part ID.
    #[schemars(with = "String")]
    pub from: S<String>,
    /// A domain id or a part ID.
    #[schemars(with = "String")]
    pub to: S<String>,
    /// Parts allowed to cross anyway.
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub except: Vec<S<String>>,
    /// Edge kinds the boundary covers; default: calls, publishes, consumes, reads, writes.
    #[serde(default)]
    pub kinds: Vec<rosetta_ir::EdgeKind>,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Outputs {
    /// Write the map as Mermaid to this path (relative to the repo root).
    #[serde(default)]
    pub mermaid: Option<String>,
    /// Write each tour as `<id>.md` (numbered steps and a Mermaid sequence
    /// diagram) into this directory.
    #[serde(default)]
    pub tours: Option<String>,
    /// Write the published glossary here (`GLOSSARY.md`).
    #[serde(default)]
    pub glossary: Option<String>,
    /// Write the map as a document here (`ATLAS.md`).
    #[serde(default)]
    pub atlas: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Product {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    /// The profiles this product is mapped with: the vocabularies and
    /// extractors that apply. Defaults to `["software"]`.
    #[serde(default = "default_profiles")]
    #[schemars(with = "Vec<String>")]
    pub profiles: Vec<S<String>>,
}

fn default_profiles() -> Vec<S<String>> {
    vec![S::new(0..0, rosetta_profile::DEFAULT.to_string())]
}

impl Product {
    /// The selected profiles' IDs.
    pub fn profile_ids(&self) -> Vec<String> {
        self.profiles.iter().map(|p| p.get_ref().clone()).collect()
    }
}

/// A bound on a measured attribute: every selected part or connection
/// that has `attr` must keep it within `min` and `max`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Limit {
    /// A slug, unique in the file.
    #[schemars(with = "String")]
    pub id: S<String>,
    /// Why the limit exists.
    pub text: String,
    /// What it applies to. Empty selects every part.
    #[serde(default)]
    pub select: Select,
    /// The attribute to compare, such as `memory` or `effort`.
    pub attr: String,
    /// The most it may be: a number, or a quantity such as `"28 N·m"`.
    #[serde(default)]
    pub max: Option<rosetta_ir::Value>,
    /// The least it may be.
    #[serde(default)]
    pub min: Option<rosetta_ir::Value>,
}

/// Which parts or connections a limit applies to. Every condition given
/// must hold.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Select {
    /// Parts of this kind.
    #[serde(default)]
    pub kind: Option<rosetta_ir::Kind>,
    /// Parts in this domain.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub domain: Option<S<String>>,
    /// These parts only.
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub ids: Vec<S<String>>,
    /// Connections of this kind, instead of parts.
    #[serde(default)]
    pub connection: Option<rosetta_ir::EdgeKind>,
    /// Only those whose attributes have exactly these values, such as
    /// `{ type = "prismatic" }`.
    #[serde(default)]
    pub with: std::collections::BTreeMap<String, rosetta_ir::Value>,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct View {
    /// The view new readers open on (D5: the 2D Map).
    #[serde(default)]
    pub default: ViewMode,
    /// Which layers are shown by default, by name. Unlisted layers are off.
    #[serde(default)]
    pub layers: std::collections::BTreeMap<String, bool>,
    /// The grouping the map opens with (D6).
    #[serde(default)]
    pub projection: Projection,
    /// Parts hidden from every view, by ID.
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub hidden: Vec<S<String>>,
    /// How many levels of parts the map shows. 1 (the default) shows
    /// parts; 2 opens software parts into their code modules.
    #[serde(default)]
    #[schemars(with = "Option<u32>")]
    pub depth: Option<S<u32>>,
}

impl View {
    /// Levels of parts shown; 1 when the file does not say.
    pub fn depth(&self) -> u32 {
        self.depth.as_ref().map_or(1, |d| *d.get_ref())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ViewMode {
    #[default]
    Map,
    // The 3D view. It was called the City; `city` still loads.
    #[serde(alias = "city")]
    World,
    Outline,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Projection {
    /// Grouped by domain.
    #[default]
    Logical,
    /// Grouped by provider, account and region.
    Deployment,
}

// ── domains/<id>.toml ───────────────────────────────────────────────────────

/// Review status of curated content (D7). Agents may only write `proposed`;
/// a human-approved PR makes it `accepted`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Proposed,
    #[default]
    Accepted,
}

/// Who wrote a piece of curated content.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Author {
    #[default]
    Human,
    Agent,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DomainFile {
    /// Must match the file name without `.toml`.
    #[schemars(with = "String")]
    pub id: S<String>,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    /// Part IDs in this domain. A part belongs to at most one domain.
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub members: Vec<S<String>>,
    /// Why a member exists or was chosen.
    #[serde(default, rename = "why")]
    pub whys: Vec<Why>,
    /// Decisions that shaped the domain.
    #[serde(default, rename = "decision")]
    pub decisions: Vec<Decision>,
    /// Why a member runs where it runs.
    #[serde(default)]
    pub hosting: Vec<Hosting>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Why {
    /// A member of this domain.
    #[schemars(with = "String")]
    pub target: S<String>,
    pub text: String,
    /// Who gave the reason: a handle, a team or `owner`.
    pub by: String,
    #[schemars(with = "String")]
    pub date: Datetime,
    /// When a person last confirmed this still holds; defaults to `date`.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub reviewed: Option<Datetime>,
    /// The human who accepted agent-written content.
    #[serde(default)]
    pub approved_by: Option<String>,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub author: Author,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    /// Unique within the domain, a slug.
    #[schemars(with = "String")]
    pub id: S<String>,
    pub title: String,
    pub text: String,
    #[serde(default)]
    pub state: DecisionState,
    #[schemars(with = "String")]
    pub date: Datetime,
    pub by: String,
    /// Members the decision concerns.
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub targets: Vec<S<String>>,
    /// ID of a decision in this domain that this one replaces.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub supersedes: Option<S<String>>,
    /// When a person last confirmed this still holds; defaults to `date`.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub reviewed: Option<Datetime>,
    /// The human who accepted agent-written content.
    #[serde(default)]
    pub approved_by: Option<String>,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub author: Author,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DecisionState {
    #[default]
    Active,
    Superseded,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Hosting {
    /// A member of this domain.
    #[schemars(with = "String")]
    pub target: S<String>,
    /// Where it runs, such as `gcp:cloud-run`.
    pub host: String,
    pub reason: String,
    pub by: String,
    #[schemars(with = "String")]
    pub date: Datetime,
    /// When a person last confirmed this still holds; defaults to `date`.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub reviewed: Option<Datetime>,
    /// The human who accepted agent-written content.
    #[serde(default)]
    pub approved_by: Option<String>,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub author: Author,
}

// ── tours/<id>.toml ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TourFile {
    /// Must match the file name without `.toml`.
    #[schemars(with = "String")]
    pub id: S<String>,
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(rename = "step")]
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// The part or edge endpoint to focus.
    #[schemars(with = "String")]
    pub target: S<String>,
    #[serde(default)]
    pub title: Option<String>,
    pub text: String,
    /// An explicit flow from a previous stop. Omit for narrative order.
    #[serde(default)]
    pub via: Option<Via>,
    /// When this branch applies.
    #[serde(default)]
    pub condition: Option<String>,
    /// State reached on this branch.
    #[serde(default)]
    pub outcome: Option<String>,
    /// Where the evidence stops.
    #[serde(default)]
    pub gap: Option<String>,
}

/// The target of the step supplies the third part of the IR edge key.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Via {
    pub from: String,
    pub kind: rosetta_ir::EdgeKind,
}

impl Via {
    /// Never substitute a reverse edge, a dependency or a plausible shortcut.
    pub fn edge<'a>(
        &self,
        graph: &'a rosetta_ir::Graph,
        target: &str,
    ) -> Option<&'a rosetta_ir::Edge> {
        if !self.kind.is_flow() {
            return None;
        }
        let mut candidates = graph.edges.iter().filter(|e| {
            e.kind == self.kind && e.from.as_str() == self.from && e.to.as_str() == target
        });
        let edge = candidates.next()?;
        if candidates.next().is_some()
            || edge.layer.as_deref() == Some("delivery")
            || matches!(
                edge.attrs.text("basis"),
                Some("dependency" | "import" | "configuration")
            )
            || edge
                .label
                .as_deref()
                .is_some_and(|s| s == "served by" || s.contains("declared dependency"))
            || [&edge.from, &edge.to].iter().any(|id| {
                graph
                    .node(id)
                    .is_none_or(|n| n.kind == rosetta_ir::Kind::Package)
            })
        {
            return None;
        }
        edge.provenance
            .iter()
            .any(|p| {
                p.source != rosetta_ir::Source::Agent
                    && !matches!(p.by.as_deref(), Some("manifests" | "env"))
                    && p.evidence.iter().any(|ev| !ev.file.trim().is_empty())
            })
            .then_some(edge)
    }
}

// ── glossary.toml ───────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GlossaryFile {
    #[serde(default, rename = "term")]
    pub terms: Vec<Term>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Term {
    /// The term as people write it.
    #[schemars(with = "String")]
    pub term: S<String>,
    pub definition: String,
    /// Other spellings that mean the same thing.
    #[serde(default)]
    pub aliases: Vec<String>,
    /// Words not to use for this concept.
    #[serde(default)]
    pub avoid: Vec<String>,
    /// Parts the term names or lives in, by ID.
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub refs: Vec<S<String>>,
    /// The human who accepted agent-written content.
    #[serde(default)]
    pub approved_by: Option<String>,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub author: Author,
}

// ── triage.toml ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TriageFile {
    #[serde(default, rename = "decision")]
    pub decisions: Vec<TriageDecision>,
}

/// One answered triage question.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TriageDecision {
    /// The question's stable key, as `rosetta triage` prints it.
    #[schemars(with = "String")]
    pub key: S<String>,
    pub answer: Answer,
    /// For `accept`, the chosen candidate when there were several (a part
    /// ID), or a definition for a glossary term; for `alias`, what this is
    /// another name for.
    #[serde(default)]
    pub value: Option<String>,
    pub by: String,
    #[schemars(with = "String")]
    pub date: Datetime,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// Yes: keep the link, use the candidate, add the term.
    Accept,
    /// It is another name for `value`.
    Alias,
    /// No, and never ask again.
    Ignore,
}

impl Answer {
    pub fn as_str(self) -> &'static str {
        match self {
            Answer::Accept => "accept",
            Answer::Alias => "alias",
            Answer::Ignore => "ignore",
        }
    }
}
