//! Which part a source file belongs to.
//!
//! A code file belongs to the nearest ancestor directory that holds a
//! Dockerfile or a manifest (`package.json`, `pyproject.toml`, `go.mod`,
//! `Cargo.toml`). The part's ID follows the same rules as the Dockerfile
//! extractor, so the two agree without a linker:
//! - the name a manifest in that directory declares, else
//! - a content hash of the directory's Dockerfile, else
//! - a content hash of the manifest.

use crate::files::parent;
use crate::identity::declared_name;
use crate::{At, Context, Fragment};
use rosetta_ir::{Family, Fingerprint, Id, Kind, Source, mint};

/// Manifests that may declare a part's name, in the order the Dockerfile
/// extractor consults them.
pub const SIBLING_MANIFESTS: &[&str] = &["package.json", "pyproject.toml", "go.mod", "Cargo.toml"];

/// A code root: a directory that defines a part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodePart {
    pub id: Id,
    /// Display name: the directory name, else the declared name.
    pub name: String,
    /// Directory, relative to the repo root (`""` for the root).
    pub dir: String,
    pub fingerprint: Fingerprint,
    /// The file that defines it (the Dockerfile, else the manifest).
    pub defined_in: String,
    /// The line evidence points at in `defined_in`.
    pub line: Option<u32>,
}

impl CodePart {
    /// Add this part to a fragment as a service, with evidence at the file
    /// that defines it.
    pub fn add_to(&self, f: &mut Fragment) {
        let node = f.node(
            self.id.clone(),
            Kind::Service,
            &self.name,
            Source::Declared,
            &At::new(&self.defined_in, self.line),
        );
        node.path = Some(self.dir.clone());
        node.fingerprint = Some(self.fingerprint.clone());
    }
}

fn in_dir(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// The Dockerfile that defines a directory, if any: `Dockerfile` first,
/// else the first other Dockerfile-like file in sorted order.
fn dockerfile_in(cx: &Context, dir: &str) -> Option<String> {
    let plain = in_dir(dir, "Dockerfile");
    if cx.files.contains(&plain) {
        return Some(plain);
    }
    cx.files
        .all()
        .iter()
        .find(|p| parent(p) == dir && crate::extractors::dockerfile::is_dockerfile(p))
        .cloned()
}

/// The part defined by exactly this directory, if it defines one.
pub fn part_at(cx: &Context, dir: &str) -> Option<CodePart> {
    let dockerfile = dockerfile_in(cx, dir);
    let manifests: Vec<String> = SIBLING_MANIFESTS
        .iter()
        .map(|m| in_dir(dir, m))
        .filter(|p| cx.files.contains(p))
        .collect();
    if dockerfile.is_none() && manifests.is_empty() {
        return None;
    }
    let declared = SIBLING_MANIFESTS.iter().find_map(|m| {
        let p = in_dir(dir, m);
        cx.files
            .contains(&p)
            .then(|| cx.files.read(&p).ok())
            .flatten()
            .and_then(|s| declared_name(m, &s))
    });
    let (defined_in, src) = match &dockerfile {
        Some(d) => (d.clone(), cx.files.read(d).ok()?),
        None => {
            let m = manifests.first()?.clone();
            let s = cx.files.read(&m).ok()?;
            (m, s)
        }
    };
    let fingerprint = Fingerprint::of(&src);
    let id = mint(Family::Svc, declared.as_deref(), &fingerprint);
    let name = dir
        .rsplit('/')
        .next()
        .filter(|d| !d.is_empty())
        .map(str::to_string)
        .or(declared)
        .unwrap_or_else(|| "container".into());
    let line = if dockerfile.is_some() {
        crate::line_of(&src, "FROM").or(Some(1))
    } else {
        Some(1)
    };
    Some(CodePart {
        id,
        name,
        dir: dir.to_string(),
        fingerprint,
        defined_in,
        line,
    })
}

/// The part a file belongs to: the nearest ancestor directory (the file's
/// own directory first) that defines one.
pub fn part_of(cx: &Context, rel: &str) -> Option<CodePart> {
    let mut dir = parent(rel);
    loop {
        if let Some(p) = part_at(cx, dir) {
            return Some(p);
        }
        if dir.is_empty() {
            return None;
        }
        dir = parent(dir);
    }
}

/// Caches [`part_of`] lookups by directory.
#[derive(Default)]
pub struct PartIndex {
    by_dir: std::collections::BTreeMap<String, Option<CodePart>>,
}

impl PartIndex {
    pub fn part_of(&mut self, cx: &Context, rel: &str) -> Option<CodePart> {
        let dir = parent(rel).to_string();
        if let Some(p) = self.by_dir.get(&dir) {
            return p.clone();
        }
        let p = part_of(cx, rel);
        self.by_dir.insert(dir, p.clone());
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Extractor;
    use crate::extractors::dockerfile::Dockerfile;

    #[test]
    fn agrees_with_the_dockerfile_extractor() {
        let tmp = tempfile::tempdir().unwrap();
        let w = |p: &str, s: &str| {
            let f = tmp.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        w("svc/api/Dockerfile", "FROM node:22\n");
        w("svc/api/package.json", r#"{"name": "@acme/api"}"#);
        w("svc/api/src/main.ts", "x");
        w("svc/jobs/Dockerfile", "FROM python:3.12\nCOPY . .\n");
        w("svc/jobs/worker/run.py", "x");
        w("lib/go.mod", "module example.com/acme/lib\n");
        w("lib/x.go", "x");
        w("scripts/x.sh", "x");
        let cx = Context::scan(tmp.path(), None, &[]).unwrap();
        let f = Dockerfile.extract(&cx).unwrap();

        let api = part_of(&cx, "svc/api/src/main.ts").unwrap();
        assert_eq!(api.id.as_str(), "svc:acme-api");
        assert_eq!(api.dir, "svc/api");
        let jobs = part_of(&cx, "svc/jobs/worker/run.py").unwrap();
        assert!(jobs.id.is_content_hash());
        for p in [&api, &jobs] {
            let n = f.graph.nodes.iter().find(|n| n.id == p.id).unwrap();
            assert_eq!(n.name, p.name);
            assert_eq!(n.path.as_deref(), Some(p.dir.as_str()));
        }
        assert_eq!(part_of(&cx, "lib/x.go").unwrap().id.as_str(), "svc:lib");
        assert_eq!(part_of(&cx, "scripts/x.sh"), None);
        let mut idx = PartIndex::default();
        assert_eq!(idx.part_of(&cx, "svc/api/src/main.ts"), Some(api));
    }
}
