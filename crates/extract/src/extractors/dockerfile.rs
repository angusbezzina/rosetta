//! Dockerfiles (E2.2).
//!
//! A Dockerfile marks a directory as a container's code root. The part's ID
//! comes from the name declared by a manifest beside it (`package.json`,
//! `pyproject.toml`, `go.mod`, `Cargo.toml`), falling back to a content hash
//! (see `docs/ir.md`). Its display name is the directory name. Base image
//! and exposed ports become attrs. `ARG` and `ENV` values are never read.

use crate::files::parent;
use crate::identity::declared_name;
use crate::{At, Context, ExtractError, Extractor, Fragment, WarningCode};
use rosetta_ir::{Family, Fingerprint, Kind, Source, mint};

pub struct Dockerfile;

pub fn is_dockerfile(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name == "Dockerfile"
        || name.starts_with("Dockerfile.")
        || name.ends_with(".Dockerfile")
        || name == "Containerfile"
}

/// The final stage's base image and the exposed ports.
fn summarize(src: &str) -> (Option<String>, Vec<String>) {
    let mut base = None;
    let mut ports = Vec::new();
    for line in src.lines() {
        let l = line.trim();
        let mut words = l.split_whitespace();
        match words.next().map(str::to_ascii_uppercase).as_deref() {
            Some("FROM") => {
                base = words.find(|w| !w.starts_with("--")).map(str::to_string);
            }
            Some("EXPOSE") => {
                ports.extend(words.map(|p| p.split('/').next().unwrap_or(p).to_string()));
            }
            _ => {}
        }
    }
    (base, ports)
}

const SIBLING_MANIFESTS: &[&str] = &["package.json", "pyproject.toml", "go.mod", "Cargo.toml"];

impl Extractor for Dockerfile {
    fn name(&self) -> &'static str {
        "dockerfile"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        let mut f = cx.fragment(self.name());
        let files: Vec<&str> = cx
            .files
            .all()
            .iter()
            .map(String::as_str)
            .filter(|p| is_dockerfile(p))
            .collect();
        for rel in files {
            let src = match cx.files.read(rel) {
                Ok(s) => s,
                Err(e) => {
                    f.warn(WarningCode::Refused, &At::new(rel, None), e.to_string());
                    continue;
                }
            };
            let dir = parent(rel);
            let declared = SIBLING_MANIFESTS.iter().find_map(|m| {
                let p = if dir.is_empty() {
                    m.to_string()
                } else {
                    format!("{dir}/{m}")
                };
                cx.files
                    .contains(&p)
                    .then(|| cx.files.read(&p).ok())
                    .flatten()
                    .and_then(|s| declared_name(m, &s))
            });
            let fp = Fingerprint::of(&src);
            let id = mint(Family::Svc, declared.as_deref(), &fp);
            let display = dir
                .rsplit('/')
                .next()
                .filter(|d| !d.is_empty())
                .map(str::to_string)
                .or(declared.clone())
                .unwrap_or_else(|| "container".into());
            let (base, ports) = summarize(&src);
            let from_line = crate::line_of(&src, "FROM").or(Some(1));
            let node = f.node(
                id,
                Kind::Service,
                &display,
                Source::Declared,
                &At::new(rel, from_line),
            );
            node.path = Some(dir.to_string());
            node.fingerprint = Some(fp);
            if let Some(b) = base {
                node.attrs.insert("base_image".into(), b);
            }
            if !ports.is_empty() {
                node.attrs.insert("ports".into(), ports.join(","));
            }
        }
        Ok(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_sibling_manifest_else_hash() {
        let tmp = tempfile::tempdir().unwrap();
        let w = |p: &str, s: &str| {
            let f = tmp.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        w(
            "svc/api/Dockerfile",
            "FROM node:22 AS build\nRUN npm ci\nFROM gcr.io/distroless/nodejs22\nEXPOSE 8080/tcp\nENV TOKEN=canary-value\n",
        );
        w("svc/api/package.json", r#"{"name": "@acme/orders-api"}"#);
        w("tools/Dockerfile", "FROM alpine\n");
        let cx = Context::scan(tmp.path(), None, &[]).unwrap();
        let f = Dockerfile.extract(&cx).unwrap();
        let api = &f.graph.nodes[0];
        assert_eq!(api.id.as_str(), "svc:acme-orders-api");
        assert_eq!(api.name, "api");
        assert_eq!(api.path.as_deref(), Some("svc/api"));
        assert_eq!(api.attrs["base_image"], "gcr.io/distroless/nodejs22");
        assert_eq!(api.attrs["ports"], "8080");
        assert!(f.graph.nodes[1].id.is_content_hash());
        assert!(!format!("{f:?}").contains("canary-value"));
    }
}
