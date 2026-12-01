//! Code units: the directories that hold one part's code.
//!
//! A unit is a directory with a manifest (`package.json`, `pyproject.toml`,
//! `go.mod`, `Cargo.toml`) or a Dockerfile. Its ID is minted exactly as the
//! Dockerfile extractor mints it (the sibling manifest's declared name, else
//! a hash of the Dockerfile), or, for a manifest-only directory, exactly as
//! [`crate::identity::identify`] does. A file belongs to the nearest unit at
//! or above its directory.

use crate::Context;
use crate::extractors::dockerfile::is_dockerfile;
use crate::files::{parent, under};
use crate::identity::declared_name;
use rosetta_ir::{Family, Fingerprint, Id, mint};

/// Manifests that name a unit, in the order the Dockerfile extractor tries them.
pub const UNIT_MANIFESTS: &[&str] = &["package.json", "pyproject.toml", "go.mod", "Cargo.toml"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    /// Repo-relative directory (`""` for the root).
    pub dir: String,
    pub id: Id,
    /// The name the manifest declares, if any.
    pub declared: Option<String>,
}

/// Every unit in the repo, sorted by directory. Units whose files cannot be
/// read are left out.
pub fn units(cx: &Context) -> Vec<Unit> {
    let mut dirs: Vec<&str> = cx
        .files
        .all()
        .iter()
        .map(String::as_str)
        .filter(|p| {
            let name = p.rsplit('/').next().unwrap_or(p);
            UNIT_MANIFESTS.contains(&name) || is_dockerfile(p)
        })
        .map(parent)
        .collect();
    dirs.sort();
    dirs.dedup();
    dirs.into_iter().filter_map(|d| unit_at(cx, d)).collect()
}

fn in_dir(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

fn unit_at(cx: &Context, dir: &str) -> Option<Unit> {
    let declared = UNIT_MANIFESTS.iter().find_map(|m| {
        let p = in_dir(dir, m);
        cx.files
            .contains(&p)
            .then(|| cx.files.read(&p).ok())
            .flatten()
            .and_then(|s| declared_name(m, &s))
    });
    let dockerfile = cx
        .files
        .all()
        .iter()
        .find(|p| parent(p) == dir && is_dockerfile(p));
    let fp = match dockerfile {
        Some(df) => Fingerprint::of(&cx.files.read(df).ok()?),
        None => {
            // Manifest-only: identity::identify hashes the first manifest.
            let m = UNIT_MANIFESTS
                .iter()
                .map(|m| in_dir(dir, m))
                .find(|p| cx.files.contains(p))?;
            let src = cx.files.read(&m).ok()?;
            let name = m.rsplit('/').next().unwrap_or(&m);
            return Some(Unit {
                dir: dir.to_string(),
                id: mint(
                    Family::Svc,
                    declared_name(name, &src).as_deref(),
                    &Fingerprint::of(&src),
                ),
                declared: declared_name(name, &src),
            });
        }
    };
    Some(Unit {
        dir: dir.to_string(),
        id: mint(Family::Svc, declared.as_deref(), &fp),
        declared,
    })
}

/// The nearest unit at or above `rel`'s directory.
pub fn unit_of<'a>(units: &'a [Unit], rel: &str) -> Option<&'a Unit> {
    units
        .iter()
        .filter(|u| u.dir.is_empty() || under(rel, &u.dir))
        .max_by_key(|u| u.dir.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::identify;

    #[test]
    fn ids_match_dockerfile_and_identify() {
        let tmp = tempfile::tempdir().unwrap();
        let w = |p: &str, s: &str| {
            let f = tmp.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        w("svc/api/Dockerfile", "FROM node:22\n");
        w("svc/api/package.json", r#"{"name": "@acme/orders-api"}"#);
        w("tools/Dockerfile", "FROM alpine\n");
        w("lib/py/pyproject.toml", "[project]\nname = \"shared\"\n");
        w("lib/py/shared/x.py", "");
        let cx = Context::scan(tmp.path(), None, &[]).unwrap();
        let us = units(&cx);
        let ids: Vec<&str> = us.iter().map(|u| u.id.as_str()).collect();
        assert_eq!(ids[0], "svc:shared");
        assert_eq!(ids[1], "svc:acme-orders-api");
        assert!(us[2].id.is_content_hash());
        let via_identify = identify(Family::Svc, &tmp.path().join("lib/py/pyproject.toml"))
            .unwrap()
            .id;
        assert_eq!(us[0].id, via_identify);
        assert_eq!(
            unit_of(&us, "lib/py/shared/x.py").map(|u| u.dir.as_str()),
            Some("lib/py")
        );
        assert!(unit_of(&us, "README.md").is_none());
    }
}
