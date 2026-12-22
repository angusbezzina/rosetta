//! Code units: the directories that hold one part's code. Every extractor
//! that attaches facts to "the part this file belongs to" goes through here,
//! so they all mint the same ID for the same directory.
//!
//! A unit is a directory with a Dockerfile or a manifest (`package.json`,
//! `pyproject.toml`, `go.mod`, `Cargo.toml`). Its ID is:
//! - the name the first manifest that declares one declares, else
//! - a content hash of the directory's Dockerfile (`Dockerfile` first, else
//!   the first Dockerfile-like file in sorted order), else
//! - a content hash of the first manifest.
//!
//! The ID never depends on the path. A file belongs to the nearest unit at or
//! above its directory.

use crate::extractors::dockerfile::is_dockerfile;
use crate::files::{parent, under};
use crate::identity::declared_name;
use crate::{At, Context, Fragment};
use rosetta_ir::{Family, Fingerprint, Id, Kind, Source, mint};
use std::collections::BTreeMap;

/// Manifests that may name a unit, in the order they are consulted.
pub const UNIT_MANIFESTS: &[&str] = &["package.json", "pyproject.toml", "go.mod", "Cargo.toml"];

/// npm packages that make a package a user interface.
const FRONTEND_DEPS: &[&str] = &[
    "next",
    "nuxt",
    "react-scripts",
    "react-dom",
    "@remix-run/react",
    "astro",
    "gatsby",
    "@sveltejs/kit",
    "svelte",
    "vue",
    "solid-js",
    "@angular/core",
    "expo",
    "react-native",
    "electron",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    pub id: Id,
    /// `frontend` when its `package.json` depends on a UI framework, else `service`.
    pub kind: Kind,
    /// Display name: the directory name, else the declared name.
    pub name: String,
    /// Repo-relative directory (`""` for the root).
    pub dir: String,
    /// The name a manifest declares, if any.
    pub declared: Option<String>,
    /// The file that defines the unit: its Dockerfile, else its manifest.
    pub file: String,
    /// The line evidence points at in `file`.
    pub line: Option<u32>,
    pub fingerprint: Fingerprint,
}

impl Unit {
    /// Add this unit to a fragment as a declared part, with evidence at the
    /// file that defines it. Returns the node for further attrs.
    pub fn add_to<'f>(&self, f: &'f mut Fragment) -> &'f mut rosetta_ir::Node {
        let node = f.node(
            self.id.clone(),
            self.kind,
            &self.name,
            Source::Declared,
            &At::new(&self.file, self.line),
        );
        node.path = Some(self.dir.clone());
        node.fingerprint = Some(self.fingerprint.clone());
        node
    }
}

impl Unit {
    /// Reference this unit from a fragment without claiming it is a part:
    /// a stub with its path. After merging, [`crate::resolve_unit_stubs`]
    /// joins it to the part at that path, or turns its edges into records.
    pub fn stub_in<'f>(&self, f: &'f mut Fragment) -> &'f mut rosetta_ir::Node {
        let node = self.add_to(f);
        node.stub = true;
        node
    }
}

/// `dir/name`, or `name` at the root.
pub fn in_dir(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// Paths are sorted. Restrict repeated per-unit searches to the contiguous
/// range below this directory, excluding similarly named neighbours.
pub(crate) fn files_in<'a>(cx: &'a Context, dir: &str) -> &'a [String] {
    let paths = cx.files.all();
    if dir.is_empty() {
        return paths;
    }
    let prefix = format!("{dir}/");
    let start = paths.partition_point(|p| p < &prefix);
    let tail = &paths[start..];
    &tail[..tail.partition_point(|p| p.starts_with(&prefix))]
}

/// The Dockerfile that defines a directory, if any.
pub fn dockerfile_in(cx: &Context, dir: &str) -> Option<String> {
    files_in(cx, dir)
        .iter()
        .filter(|p| parent(p) == dir && is_dockerfile(p))
        .min_by_key(|p| (p.rsplit('/').next() != Some("Dockerfile"), p.as_str()))
        .cloned()
}

/// The unit defined by exactly this directory, if it defines one.
pub fn unit_at(cx: &Context, dir: &str) -> Option<Unit> {
    let dockerfile = dockerfile_in(cx, dir);
    let manifest = UNIT_MANIFESTS
        .iter()
        .map(|m| in_dir(dir, m))
        .find(|p| cx.files.contains(p));
    let declared = UNIT_MANIFESTS.iter().find_map(|m| {
        let p = in_dir(dir, m);
        cx.files
            .contains(&p)
            .then(|| cx.files.read(&p).ok())
            .flatten()
            .and_then(|s| declared_name(m, &s))
    });
    let (file, content, line) = match (dockerfile, manifest) {
        (Some(d), _) => {
            let s = cx.files.read(&d).ok()?;
            let line = crate::line_of(&s, "FROM").or(Some(1));
            (d, s, line)
        }
        (None, Some(m)) => {
            let s = cx.files.read(&m).ok()?;
            (m, s, Some(1))
        }
        (None, None) => return None,
    };
    let fingerprint = Fingerprint::of(&content);
    let id = mint(Family::Svc, declared.as_deref(), &fingerprint);
    let kind = if is_frontend_dir(cx, dir) {
        Kind::Frontend
    } else {
        Kind::Service
    };
    let name = dir
        .rsplit('/')
        .next()
        .filter(|d| !d.is_empty())
        .map(str::to_string)
        .or(declared.clone())
        .unwrap_or_else(|| "app".into());
    Some(Unit {
        id,
        kind,
        name,
        dir: dir.to_string(),
        declared,
        file,
        line,
        fingerprint,
    })
}

/// The unit owning a directory: the nearest unit at or above it.
pub fn owner_of(cx: &Context, dir: &str) -> Option<Unit> {
    let mut d = dir.trim_matches('/');
    loop {
        if let Some(u) = unit_at(cx, d) {
            return Some(u);
        }
        if d.is_empty() {
            return None;
        }
        d = parent(d);
    }
}

/// The unit a file belongs to.
pub fn part_of(cx: &Context, rel: &str) -> Option<Unit> {
    owner_of(cx, parent(rel))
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

/// The nearest unit at or above `rel`'s directory, from a [`units`] list.
pub fn unit_of<'a>(units: &'a [Unit], rel: &str) -> Option<&'a Unit> {
    units
        .iter()
        .filter(|u| u.dir.is_empty() || under(rel, &u.dir))
        .max_by_key(|u| u.dir.len())
}

/// Caches [`part_of`] lookups by directory.
#[derive(Default)]
pub struct UnitIndex {
    by_dir: BTreeMap<String, Option<Unit>>,
}

impl UnitIndex {
    pub fn part_of(&mut self, cx: &Context, rel: &str) -> Option<Unit> {
        let dir = parent(rel).to_string();
        if let Some(p) = self.by_dir.get(&dir) {
            return p.clone();
        }
        let p = part_of(cx, rel);
        self.by_dir.insert(dir, p.clone());
        p
    }
}

/// Whether the directory's `package.json` depends on a UI framework.
pub fn is_frontend_dir(cx: &Context, dir: &str) -> bool {
    let p = in_dir(dir, "package.json");
    if !cx.files.contains(&p) {
        return false;
    }
    let Ok(src) = cx.files.read(&p) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&src) else {
        return false;
    };
    ["dependencies", "devDependencies"].iter().any(|k| {
        v.get(k)
            .and_then(|d| d.as_object())
            .is_some_and(|d| FRONTEND_DEPS.iter().any(|f| d.contains_key(*f)))
    })
}

/// A name with `${VAR}`-style and `$VAR` placeholders removed, along with
/// the separator that joined them: `${NAME}-notifier` becomes `notifier`.
pub fn literal_part(name: &str) -> String {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r"\$\{\{[^}]*\}\}|\$\{[^}]*\}|\$[A-Za-z_][A-Za-z0-9_]*")
            .expect("valid regex")
    });
    let out = re.replace_all(name, " ");
    out.split(' ')
        .map(|s| s.trim_matches(['-', '_', '.', '/']))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Extractor;
    use crate::extractors::dockerfile::Dockerfile;
    use crate::identity::identify;

    fn cx(files: &[(&str, &str)]) -> (tempfile::TempDir, Context) {
        let tmp = tempfile::tempdir().unwrap();
        for (p, s) in files {
            let f = tmp.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        }
        let cx = Context::scan(tmp.path(), None, &[]).unwrap();
        (tmp, cx)
    }

    #[test]
    fn ids_agree_with_the_dockerfile_extractor_and_identify() {
        let (tmp, cx) = cx(&[
            ("svc/api/Dockerfile", "FROM node:22\n"),
            ("svc/api/package.json", r#"{"name": "@acme/orders-api"}"#),
            ("svc/api/src/main.ts", "x"),
            ("svc/jobs/Dockerfile", "FROM python:3.12\nCOPY . .\n"),
            ("svc/jobs/worker/run.py", "x"),
            ("lib/py/pyproject.toml", "[project]\nname = \"shared\"\n"),
            ("lib/py/shared/x.py", ""),
            ("scripts/x.sh", "x"),
            (
                "web/package.json",
                r#"{"name":"web","dependencies":{"next":"14"}}"#,
            ),
        ]);
        let f = Dockerfile.extract(&cx).unwrap();
        let api = part_of(&cx, "svc/api/src/main.ts").unwrap();
        assert_eq!(api.id.as_str(), "svc:acme-orders-api");
        assert_eq!(api.dir, "svc/api");
        assert_eq!(api.kind, Kind::Service);
        let jobs = part_of(&cx, "svc/jobs/worker/run.py").unwrap();
        assert!(jobs.id.is_content_hash());
        for p in [&api, &jobs] {
            let n = f.graph.nodes.iter().find(|n| n.id == p.id).unwrap();
            assert_eq!(n.name, p.name);
            assert_eq!(n.path.as_deref(), Some(p.dir.as_str()));
        }
        let shared = identify(Family::Svc, &tmp.path().join("lib/py/pyproject.toml")).unwrap();
        assert_eq!(part_of(&cx, "lib/py/shared/x.py").unwrap().id, shared.id);
        assert_eq!(part_of(&cx, "scripts/x.sh"), None);
        assert_eq!(unit_at(&cx, "web").unwrap().kind, Kind::Frontend);

        let all = units(&cx);
        let dirs: Vec<&str> = all.iter().map(|u| u.dir.as_str()).collect();
        assert_eq!(dirs, ["lib/py", "svc/api", "svc/jobs", "web"]);
        assert_eq!(
            unit_of(&all, "svc/api/src/main.ts").map(|u| &u.id),
            Some(&api.id)
        );
        let mut idx = UnitIndex::default();
        assert_eq!(idx.part_of(&cx, "svc/api/src/main.ts"), Some(api));
    }

    #[test]
    fn literal_parts() {
        assert_eq!(literal_part("${NAME}-notifier"), "notifier");
        assert_eq!(literal_part("${{ env.APP }}-api"), "api");
        assert_eq!(literal_part("$PREFIX-web"), "web");
        assert_eq!(literal_part("checkout"), "checkout");
        assert_eq!(literal_part("${NAME}"), "");
    }
}
