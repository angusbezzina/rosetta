//! Stable global IDs.
//!
//! An ID is `<family>:<slug>`, for example `svc:portal`, `store:cell-db`,
//! `ext:stripe` or `env:gcp-staging`. Overlays (whys, tours, glossary
//! references) attach to IDs, so an ID must survive reruns, file moves and,
//! as far as possible, renames.
//!
//! - The slug comes from the part's **declared name**: the name in its
//!   manifest, its Cloud Run service name, its compose service name. Paths
//!   are never part of an ID, so moving a directory changes nothing.
//! - When nothing declares a name, the slug is a **content hash** of the
//!   part's defining content, which is also path-independent: `svc:h-1f2e3d4c5b6a`.
//! - Every part carries a [`Fingerprint`]. When an ID disappears between two
//!   runs and a new one appears in the same family, [`reconcile`] pairs them
//!   by fingerprint, so annotations on the old ID can be moved to the new one.

use crate::kind::Family;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

/// Regex equivalent of [`Id::parse`], published in the JSON Schema.
pub const ID_PATTERN: &str = "^(actor|svc|store|ext|env):[a-z0-9][a-z0-9._-]*$|^(pkg|mod):[a-z0-9][a-z0-9._-]*(/[a-z0-9][a-z0-9._-]*)*$";

/// A global ID such as `svc:portal`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IdError {
    #[error("ID `{0}` has no `family:` prefix")]
    MissingFamily(String),
    #[error(
        "ID `{id}` has unknown family `{family}` (expected one of actor, svc, store, ext, env, pkg, mod)"
    )]
    UnknownFamily { id: String, family: String },
    #[error(
        "ID `{0}` has an invalid slug: use lowercase letters, digits, `.`, `_` and `-`, starting with a letter or digit"
    )]
    BadSlug(String),
}

impl Id {
    pub fn parse(s: &str) -> Result<Id, IdError> {
        let (family, slug) = s
            .split_once(':')
            .ok_or_else(|| IdError::MissingFamily(s.to_string()))?;
        let fam = Family::from_prefix(family).ok_or_else(|| IdError::UnknownFamily {
            id: s.to_string(),
            family: family.to_string(),
        })?;
        let segments: Vec<&str> = if fam.allows_segments() {
            slug.split('/').collect()
        } else {
            vec![slug]
        };
        if segments.iter().all(|seg| valid_segment(seg)) {
            Ok(Id(s.to_string()))
        } else {
            Err(IdError::BadSlug(s.to_string()))
        }
    }

    /// Build an ID from a family and a name, slugifying the name.
    /// Returns `None` if the name has no usable characters.
    pub fn from_name(family: Family, name: &str) -> Option<Id> {
        let slug = if family.allows_segments() {
            name.trim_start_matches('@')
                .split('/')
                .map(slugify)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("/")
        } else {
            slugify(name)
        };
        if slug.is_empty() {
            None
        } else {
            Some(Id(format!("{}:{}", family.prefix(), slug)))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn family(&self) -> Family {
        let prefix = self.0.split_once(':').map(|(f, _)| f).unwrap_or_default();
        Family::from_prefix(prefix).expect("Id is validated on construction")
    }

    pub fn slug(&self) -> &str {
        self.0.split_once(':').map(|(_, s)| s).unwrap_or_default()
    }

    /// Whether the slug is a content-hash fallback rather than a declared name.
    pub fn is_content_hash(&self) -> bool {
        let slug = self.slug();
        slug.len() == 2 + HASH_SLUG_LEN
            && slug.starts_with("h-")
            && slug[2..].bytes().all(|b| b.is_ascii_hexdigit())
    }
}

fn valid_segment(seg: &str) -> bool {
    let mut bytes = seg.bytes();
    match bytes.next() {
        Some(b) if b.is_ascii_lowercase() || b.is_ascii_digit() => {}
        _ => return false,
    }
    bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-'))
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for Id {
    type Err = IdError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Id::parse(s)
    }
}

impl Serialize for Id {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Id {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Id::parse(&s).map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for Id {
    fn schema_name() -> Cow<'static, str> {
        "Id".into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "pattern": ID_PATTERN,
            "description": "Global ID `<family>:<slug>`. Families: actor, svc, store, ext, env, pkg, mod."
        })
    }
}

/// Lowercase a name and reduce it to `[a-z0-9-]`, collapsing separators.
/// `@Acme/Web App` becomes `acme-web-app`.
pub fn slugify(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut pending_dash = false;
    for c in name.trim().trim_start_matches('@').chars() {
        if c.is_ascii_alphanumeric() {
            if pending_dash && !out.is_empty() {
                out.push('-');
            }
            pending_dash = false;
            out.push(c.to_ascii_lowercase());
        } else {
            pending_dash = true;
        }
    }
    out
}

const HASH_SLUG_LEN: usize = 12;

/// A path-independent summary of a part's defining content.
///
/// `digest` identifies identical content; `simhash` lets [`reconcile`] pair
/// parts whose content changed a little between runs.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Fingerprint {
    /// SHA-256 of the normalised content, hex.
    pub digest: String,
    /// 64-bit SimHash of the normalised content's tokens, hex.
    pub simhash: String,
}

impl Fingerprint {
    /// Fingerprint some content. Line order, indentation, blank lines and
    /// comment-only lines (`#` or `//`) do not affect the result.
    pub fn of(content: &str) -> Fingerprint {
        let lines: BTreeSet<&str> = content
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("//"))
            .collect();
        let mut sha = Sha256::new();
        for l in &lines {
            sha.update(l.as_bytes());
            sha.update(b"\n");
        }
        let digest = hex(&sha.finalize());

        let mut weights = [0i32; 64];
        for token in lines
            .iter()
            .flat_map(|l| l.split(|c: char| !c.is_alphanumeric() && c != '_'))
            .filter(|t| !t.is_empty())
        {
            let h = token_hash(token);
            for (bit, w) in weights.iter_mut().enumerate() {
                *w += if h >> bit & 1 == 1 { 1 } else { -1 };
            }
        }
        let simhash =
            weights.iter().enumerate().fold(
                0u64,
                |acc, (bit, w)| if *w > 0 { acc | 1 << bit } else { acc },
            );
        Fingerprint {
            digest,
            simhash: format!("{simhash:016x}"),
        }
    }

    /// Number of differing SimHash bits (0 = near-identical, 64 = opposite).
    pub fn distance(&self, other: &Fingerprint) -> u32 {
        let a = u64::from_str_radix(&self.simhash, 16).unwrap_or(0);
        let b = u64::from_str_radix(&other.simhash, 16).unwrap_or(0);
        (a ^ b).count_ones()
    }
}

fn token_hash(token: &str) -> u64 {
    let d = Sha256::digest(token.as_bytes());
    u64::from_le_bytes(d[..8].try_into().expect("8 bytes"))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Mint the ID for a part: from its declared name when it has one,
/// otherwise from its content hash.
pub fn mint(family: Family, declared_name: Option<&str>, fingerprint: &Fingerprint) -> Id {
    declared_name
        .and_then(|n| Id::from_name(family, n))
        .unwrap_or_else(|| {
            Id(format!(
                "{}:h-{}",
                family.prefix(),
                &fingerprint.digest[..HASH_SLUG_LEN]
            ))
        })
}

/// How a rename was recognised.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RenameReason {
    /// The content is identical; only the declared name changed.
    SameContent,
    /// The content is similar (SimHash distance within the threshold).
    SimilarContent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Rename {
    pub from: Id,
    pub to: Id,
    pub reason: RenameReason,
    /// SimHash distance between the two fingerprints.
    pub distance: u32,
}

/// The largest SimHash distance [`reconcile`] treats as the same part.
pub const RENAME_MAX_DISTANCE: u32 = 10;

/// Pair IDs that vanished between two runs with IDs that appeared, by
/// fingerprint, within the same family. Each old and new ID is used at most
/// once; exact content matches win, then the closest SimHash.
pub fn reconcile(previous: &[(Id, Fingerprint)], current: &[(Id, Fingerprint)]) -> Vec<Rename> {
    let current_ids: BTreeSet<&Id> = current.iter().map(|(id, _)| id).collect();
    let previous_ids: BTreeSet<&Id> = previous.iter().map(|(id, _)| id).collect();
    let gone: Vec<&(Id, Fingerprint)> = previous
        .iter()
        .filter(|(id, _)| !current_ids.contains(id))
        .collect();
    let new: Vec<&(Id, Fingerprint)> = current
        .iter()
        .filter(|(id, _)| !previous_ids.contains(id))
        .collect();

    let mut candidates: Vec<(u32, bool, usize, usize)> = Vec::new();
    for (i, (old_id, old_fp)) in gone.iter().map(|p| (&p.0, &p.1)).enumerate() {
        for (j, (new_id, new_fp)) in new.iter().map(|p| (&p.0, &p.1)).enumerate() {
            if old_id.family() != new_id.family() {
                continue;
            }
            let same = old_fp.digest == new_fp.digest;
            let d = old_fp.distance(new_fp);
            if same || d <= RENAME_MAX_DISTANCE {
                // Sort key: exact matches first (false < true, so negate), then distance.
                candidates.push((d, !same, i, j));
            }
        }
    }
    candidates.sort_by_key(|&(d, not_same, i, j)| (not_same, d, i, j));

    let mut used_old = BTreeSet::new();
    let mut used_new = BTreeSet::new();
    let mut out = Vec::new();
    for (d, not_same, i, j) in candidates {
        if used_old.contains(&i) || used_new.contains(&j) {
            continue;
        }
        used_old.insert(i);
        used_new.insert(j);
        out.push(Rename {
            from: gone[i].0.clone(),
            to: new[j].0.clone(),
            reason: if not_same {
                RenameReason::SimilarContent
            } else {
                RenameReason::SameContent
            },
            distance: d,
        });
    }
    out.sort_by(|a, b| a.from.cmp(&b.from));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_ids() {
        for s in [
            "svc:portal",
            "store:cell-db",
            "ext:stripe",
            "actor:member",
            "env:gcp-staging",
            "pkg:acme/web-ui",
            "mod:api/handlers.v2",
            "svc:h-1f2e3d4c5b6a",
        ] {
            assert!(Id::parse(s).is_ok(), "{s}");
        }
    }

    #[test]
    fn rejects_invalid_ids() {
        assert!(matches!(
            Id::parse("portal"),
            Err(IdError::MissingFamily(_))
        ));
        assert!(matches!(
            Id::parse("host:x"),
            Err(IdError::UnknownFamily { .. })
        ));
        for s in [
            "svc:",
            "svc:Portal",
            "svc:-x",
            "svc:a/b",
            "pkg:a//b",
            "ext:a b",
        ] {
            assert!(matches!(Id::parse(s), Err(IdError::BadSlug(_))), "{s}");
        }
    }

    #[test]
    fn slugify_normalises_names() {
        assert_eq!(slugify("@Acme/Web App"), "acme-web-app");
        assert_eq!(slugify("  cell_wake  "), "cell-wake");
        assert_eq!(slugify("---"), "");
        assert_eq!(
            Id::from_name(Family::Pkg, "@acme/ui-kit").unwrap().as_str(),
            "pkg:acme/ui-kit"
        );
    }

    #[test]
    fn content_hash_fallback_is_stable_and_order_insensitive() {
        let a = Fingerprint::of("FROM rust\n# comment\nRUN cargo build\n");
        let b = Fingerprint::of("\n  RUN cargo build\nFROM rust\n");
        assert_eq!(a, b);
        let id = mint(Family::Svc, None, &a);
        assert!(id.is_content_hash(), "{id}");
        assert_eq!(id, mint(Family::Svc, None, &b));
        assert_eq!(mint(Family::Svc, Some("Door"), &a).as_str(), "svc:door");
    }

    #[test]
    fn reconcile_pairs_renames_by_fingerprint() {
        let base = "name = api\nport = 8080\nroute /users\nroute /orders\nroute /billing\nimage = api:latest\nreplicas = 2\nenv DATABASE_URL\nenv REDIS_URL\n";
        let tweaked = base.replace("replicas = 2", "replicas = 3");
        let db = "engine = postgres\nversion = 16\nstorage = 100\n";
        let prev = vec![
            (Id::parse("svc:api").unwrap(), Fingerprint::of(base)),
            (Id::parse("store:main-db").unwrap(), Fingerprint::of(db)),
            (
                Id::parse("svc:gone").unwrap(),
                Fingerprint::of("totally different thing\n"),
            ),
        ];
        let cur = vec![
            (
                Id::parse("svc:core-api").unwrap(),
                Fingerprint::of(&tweaked),
            ),
            (Id::parse("store:primary-db").unwrap(), Fingerprint::of(db)),
            (
                Id::parse("svc:brand-new").unwrap(),
                Fingerprint::of("unrelated widget catalogue service\n"),
            ),
        ];
        let renames = reconcile(&prev, &cur);
        let pairs: Vec<(&str, &str, RenameReason)> = renames
            .iter()
            .map(|r| (r.from.as_str(), r.to.as_str(), r.reason))
            .collect();
        assert_eq!(
            pairs,
            vec![
                (
                    "store:main-db",
                    "store:primary-db",
                    RenameReason::SameContent
                ),
                ("svc:api", "svc:core-api", RenameReason::SimilarContent),
            ]
        );
    }

    #[test]
    fn reconcile_never_crosses_families() {
        let fp = Fingerprint::of("same content\n");
        let prev = vec![(Id::parse("svc:a").unwrap(), fp.clone())];
        let cur = vec![(Id::parse("store:a").unwrap(), fp)];
        assert!(reconcile(&prev, &cur).is_empty());
    }
}
