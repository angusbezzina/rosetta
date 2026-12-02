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
}

fn one() -> u32 {
    1
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Product {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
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
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ViewMode {
    #[default]
    Map,
    City,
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
