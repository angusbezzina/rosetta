//! Dir-based part identity shared by the platform, env and CI extractors.
//!
//! A directory is a unit of code when it holds a Dockerfile or a manifest
//! (`package.json`, `pyproject.toml`, `go.mod`, `Cargo.toml`). Its ID is
//! minted exactly like `extractors::dockerfile`: the name a sibling manifest
//! declares, else a content hash (of the Dockerfile when there is one,
//! otherwise of the manifest). The ID never depends on the path.

use crate::Context;
use crate::extractors::dockerfile::is_dockerfile;
use crate::files::parent;
use crate::identity::declared_name;
use rosetta_ir::{Family, Fingerprint, Id, Kind, mint};

/// Manifests that name a unit, in the order `dockerfile.rs` consults them.
pub const SIBLING_MANIFESTS: &[&str] = &["package.json", "pyproject.toml", "go.mod", "Cargo.toml"];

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

/// A unit of code found by directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    pub id: Id,
    pub kind: Kind,
    /// Display name: the directory name, else the declared name.
    pub name: String,
    /// Repo-relative directory (`""` for the root).
    pub dir: String,
    pub declared: Option<String>,
    /// The file that defines the unit (Dockerfile or manifest).
    pub file: String,
}

/// `dir/name`, or `name` at the root.
pub fn in_dir(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// The unit defined in exactly this directory, if any.
pub fn unit_at(cx: &Context, dir: &str) -> Option<Unit> {
    let dockerfile = cx
        .files
        .all()
        .iter()
        .filter(|p| parent(p) == dir && is_dockerfile(p))
        .min_by_key(|p| (p.rsplit('/').next() != Some("Dockerfile"), p.as_str()))
        .cloned();
    let manifest = SIBLING_MANIFESTS
        .iter()
        .map(|m| (*m, in_dir(dir, m)))
        .find(|(_, p)| cx.files.contains(p));
    let declared = SIBLING_MANIFESTS.iter().find_map(|m| {
        let p = in_dir(dir, m);
        cx.files
            .contains(&p)
            .then(|| cx.files.read(&p).ok())
            .flatten()
            .and_then(|s| declared_name(m, &s))
    });
    let (file, content) = match (&dockerfile, &manifest) {
        (Some(d), _) => (d.clone(), cx.files.read(d).ok()?),
        (None, Some((_, p))) => (p.clone(), cx.files.read(p).ok()?),
        (None, None) => return None,
    };
    let id = mint(Family::Svc, declared.as_deref(), &Fingerprint::of(&content));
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
    })
}

/// The unit owning a directory: the nearest enclosing unit.
pub fn owner_of(cx: &Context, dir: &str) -> Option<Unit> {
    let mut d = dir.trim_matches('/').to_string();
    loop {
        if let Some(u) = unit_at(cx, &d) {
            return Some(u);
        }
        if d.is_empty() {
            return None;
        }
        d = parent(&d).to_string();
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
    fn units_match_dockerfile_identity() {
        let (_t, cx) = cx(&[
            ("svc/api/Dockerfile", "FROM node:22\n"),
            ("svc/api/package.json", r#"{"name": "@acme/orders-api"}"#),
            ("svc/api/src/x.ts", ""),
            ("tools/Dockerfile", "FROM alpine\n"),
            ("web/package.json", r#"{"name":"web","dependencies":{"next":"14"}}"#),
        ]);
        let api = owner_of(&cx, "svc/api/src").unwrap();
        assert_eq!(api.id.as_str(), "svc:acme-orders-api");
        assert_eq!(api.dir, "svc/api");
        assert_eq!(api.kind, Kind::Service);
        let tools = unit_at(&cx, "tools").unwrap();
        assert!(tools.id.is_content_hash());
        let web = unit_at(&cx, "web").unwrap();
        assert_eq!(web.kind, Kind::Frontend);
        assert!(owner_of(&cx, "docs").is_none());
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
