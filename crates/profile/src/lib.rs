//! Profiles: everything subject-specific, in one place.
//!
//! A profile declares the kinds of part and connection a subject has, the
//! ID families they use, and how each kind is drawn. The vocabulary is
//! data: one TOML file per profile under `data/`, compiled into the binary.
//! Extractors, linker rules and check rules are code in their own crates,
//! registered under the profile's name.
//!
//! The core model ([`rosetta_ir`](../rosetta_ir/index.html)) treats kinds,
//! connection kinds and families as names checked against this registry.
//! See `docs/schema-v3.md`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// A skin-neutral shape class. Skins decide how each one looks.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Archetype {
    /// Frontends.
    Interface,
    /// Services and workers.
    Compute,
    /// Functions and jobs.
    Function,
    /// Queues, topics and streams.
    Stream,
    /// Databases and caches.
    Store,
    /// Object storage.
    Blob,
    /// Packages.
    Library,
    /// Third-party services (docks).
    External,
    /// Actors and entry points (gates).
    Gate,
}

impl Archetype {
    pub const ALL: [Archetype; 9] = [
        Archetype::Interface,
        Archetype::Compute,
        Archetype::Function,
        Archetype::Stream,
        Archetype::Store,
        Archetype::Blob,
        Archetype::Library,
        Archetype::External,
        Archetype::Gate,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Archetype::Interface => "interface",
            Archetype::Compute => "compute",
            Archetype::Function => "function",
            Archetype::Stream => "stream",
            Archetype::Store => "store",
            Archetype::Blob => "blob",
            Archetype::Library => "library",
            Archetype::External => "external",
            Archetype::Gate => "gate",
        }
    }
}

/// An ID family: the prefix of a global ID.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FamilyDef {
    pub id: String,
    /// Whether the slug may contain `/`-separated segments.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub segments: bool,
}

/// An axis along which a product has variants: alternative states of the
/// same thing, such as hosting stages, release channels or poses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AxisDef {
    pub id: String,
    /// The ID family this axis's variants use.
    pub family: String,
    /// What one variant is called, such as "Environment".
    pub label: String,
    /// The names of the variant a reader starts on (for stages: `prod`,
    /// `production`, `live`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub default: Vec<String>,
}

/// A kind of part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KindDef {
    pub id: String,
    /// Other spellings accepted when reading.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// The ID family parts of this kind belong to.
    pub family: String,
    /// The shape the viewer draws it as.
    pub archetype: Archetype,
    /// What a reader calls it.
    pub label: String,
    /// Building height in the 3D view, in storeys.
    pub height: f64,
}

/// A kind of connection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConnectionDef {
    pub id: String,
    /// Carries requests or data: counts for reach, data flow and boundaries.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flow: bool,
    /// Points at a variant on this axis: the part is a member of that
    /// variant. Only such a kind may point at a variant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_axis: Option<String>,
}

/// What each archetype is called in a profile's legend.
pub type Legend = std::collections::BTreeMap<Archetype, String>;

/// One subject's vocabulary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub id: String,
    pub name: String,
    #[serde(rename = "family")]
    pub families: Vec<FamilyDef>,
    #[serde(rename = "kind")]
    pub kinds: Vec<KindDef>,
    #[serde(rename = "connection")]
    pub connections: Vec<ConnectionDef>,
    #[serde(rename = "axis", default, skip_serializing_if = "Vec::is_empty")]
    pub axes: Vec<AxisDef>,
    #[serde(default)]
    pub legend: Legend,
}

/// The built-in profiles' sources, in registry order.
const SOURCES: &[(&str, &str)] = &[
    ("software", include_str!("../data/software.toml")),
    ("robot", include_str!("../data/robot.toml")),
];

/// The profile every repo has unless its `atlas.toml` says otherwise.
pub const DEFAULT: &str = "software";

/// Parse and cross-check the built-in profiles.
fn load() -> Result<Vec<Profile>, String> {
    let mut out: Vec<Profile> = Vec::new();
    for (name, src) in SOURCES {
        let p: Profile = toml::from_str(src).map_err(|e| format!("profile {name}: {e}"))?;
        if p.id != *name {
            return Err(format!("profile {name}: its id is `{}`", p.id));
        }
        for k in &p.kinds {
            if !p.families.iter().any(|f| f.id == k.family) {
                return Err(format!("profile {name}: kind {} names no family", k.id));
            }
        }
        for a in &p.axes {
            if !p.families.iter().any(|f| f.id == a.family) {
                return Err(format!("profile {name}: axis {} names no family", a.id));
            }
            if p.kinds.iter().any(|k| k.family == a.family) {
                return Err(format!(
                    "profile {name}: family {} holds both parts and variants",
                    a.family
                ));
            }
        }
        for c in &p.connections {
            if let Some(a) = &c.to_axis
                && !p.axes.iter().any(|x| &x.id == a)
            {
                return Err(format!("profile {name}: connection {} names no axis", c.id));
            }
        }
        out.push(p);
    }
    // A name means one thing across every profile.
    let mut seen = std::collections::BTreeSet::new();
    for p in &out {
        let names = p
            .families
            .iter()
            .map(|f| ("family", &f.id))
            .chain(p.kinds.iter().map(|k| ("kind", &k.id)))
            .chain(p.connections.iter().map(|c| ("connection", &c.id)))
            .chain(p.axes.iter().map(|a| ("axis", &a.id)));
        for (what, id) in names {
            if !seen.insert((what, id.clone())) {
                return Err(format!("{what} `{id}` is declared twice"));
            }
        }
    }
    Ok(out)
}

/// Every built-in profile.
pub fn all() -> &'static [Profile] {
    static ALL: OnceLock<Vec<Profile>> = OnceLock::new();
    ALL.get_or_init(|| load().expect("built-in profiles are valid (see the profile crate's tests)"))
}

/// A profile by ID.
pub fn get(id: &str) -> Option<&'static Profile> {
    all().iter().find(|p| p.id == id)
}

/// A kind by ID or alias, with its position across every profile.
pub fn kind(id: &str) -> Option<(usize, &'static KindDef)> {
    all()
        .iter()
        .flat_map(|p| &p.kinds)
        .enumerate()
        .find(|(_, k)| k.id == id || k.aliases.iter().any(|a| a == id))
}

/// A connection kind by ID, with its position across every profile.
pub fn connection(id: &str) -> Option<(usize, &'static ConnectionDef)> {
    all()
        .iter()
        .flat_map(|p| &p.connections)
        .enumerate()
        .find(|(_, c)| c.id == id)
}

/// A family by prefix, with its position across every profile.
pub fn family(id: &str) -> Option<(usize, &'static FamilyDef)> {
    all()
        .iter()
        .flat_map(|p| &p.families)
        .enumerate()
        .find(|(_, f)| f.id == id)
}

/// An axis by ID.
pub fn axis(id: &str) -> Option<&'static AxisDef> {
    all().iter().flat_map(|p| &p.axes).find(|a| a.id == id)
}

/// The axis whose variants use a family.
pub fn axis_of_family(family: &str) -> Option<&'static AxisDef> {
    all()
        .iter()
        .flat_map(|p| &p.axes)
        .find(|a| a.family == family)
}

/// The profile that declares a kind.
pub fn profile_of_kind(id: &str) -> Option<&'static Profile> {
    all().iter().find(|p| p.kinds.iter().any(|k| k.id == id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_profiles_load() {
        let all = load().unwrap();
        assert_eq!(all[0].id, DEFAULT);
        for p in &all {
            assert!(!p.kinds.is_empty(), "{}", p.id);
            for k in &p.kinds {
                assert!(k.height > 0.0, "{}", k.id);
            }
        }
    }

    #[test]
    fn software_vocabulary() {
        let p = get("software").unwrap();
        assert_eq!(p.kinds.len(), 12);
        assert_eq!(p.connections.len(), 9);
        assert_eq!(kind("module").unwrap().1.id, "package");
        assert_eq!(kind("service").unwrap().1.archetype, Archetype::Compute);
        assert!(family("pkg").unwrap().1.segments);
        assert_eq!(
            connection("runs_on").unwrap().1.to_axis.as_deref(),
            Some("stage")
        );
        assert_eq!(axis_of_family("channel").unwrap().id, "channel");
        assert_eq!(axis("stage").unwrap().default[0], "prod");
        assert_eq!(p.legend.len(), Archetype::ALL.len());
    }
}
