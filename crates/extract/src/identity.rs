//! Identity rules shared by all extractors.
//!
//! A part's ID comes from the name its manifest declares (`package.json`
//! `name`, `Cargo.toml` `[package] name`, `pyproject.toml` `[project] name`,
//! the last segment of a `go.mod` module, a Helm `Chart.yaml` `name`). When
//! nothing declares a name (a bare `Dockerfile`), the ID falls back to a hash
//! of the file's content. Paths are never used, so moving a directory keeps
//! every ID.

use rosetta_ir::{Family, Fingerprint, Id, mint};
use std::path::Path;

/// Manifest file names that identify a unit of code.
pub const MANIFESTS: &[&str] = &[
    "package.json",
    "Cargo.toml",
    "pyproject.toml",
    "go.mod",
    "Chart.yaml",
    "Dockerfile",
];

/// A unit's identity, minted from its manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub id: Id,
    pub declared_name: Option<String>,
    pub fingerprint: Fingerprint,
}

/// The name a manifest declares, if any.
pub fn declared_name(file_name: &str, content: &str) -> Option<String> {
    let name = match file_name {
        "package.json" => serde_json::from_str::<serde_json::Value>(content)
            .ok()?
            .get("name")?
            .as_str()?
            .to_string(),
        "Cargo.toml" => toml_str(content, &["package", "name"])?,
        "pyproject.toml" => toml_str(content, &["project", "name"])
            .or_else(|| toml_str(content, &["tool", "poetry", "name"]))?,
        "go.mod" => content
            .lines()
            .find_map(|l| l.trim().strip_prefix("module "))?
            .trim()
            .rsplit('/')
            .next()?
            .to_string(),
        "Chart.yaml" => content.lines().find_map(|l| {
            l.strip_prefix("name:")
                .map(|v| v.trim().trim_matches(['"', '\'']).to_string())
        })?,
        _ => return None,
    };
    (!name.trim().is_empty()).then_some(name)
}

fn toml_str(content: &str, path: &[&str]) -> Option<String> {
    let mut v: &toml::Value = &content.parse::<toml::Table>().ok()?.into();
    for key in path {
        v = v.get(key)?;
    }
    v.as_str().map(str::to_string)
}

/// Identify the unit a manifest defines, in the given family.
pub fn identify(family: Family, manifest: &Path) -> std::io::Result<Identity> {
    let content = std::fs::read_to_string(manifest)?;
    let file_name = manifest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let declared = declared_name(file_name, &content);
    let fingerprint = Fingerprint::of(&content);
    Ok(Identity {
        id: mint(family, declared.as_deref(), &fingerprint),
        declared_name: declared,
        fingerprint,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_declared_names() {
        assert_eq!(
            declared_name("package.json", r#"{"name":"@acme/web"}"#).as_deref(),
            Some("@acme/web")
        );
        assert_eq!(
            declared_name("Cargo.toml", "[package]\nname = \"door\"\n").as_deref(),
            Some("door")
        );
        assert_eq!(
            declared_name("pyproject.toml", "[project]\nname = \"jobs\"\n").as_deref(),
            Some("jobs")
        );
        assert_eq!(
            declared_name("go.mod", "module github.com/acme/checkout\n\ngo 1.22\n").as_deref(),
            Some("checkout")
        );
        assert_eq!(
            declared_name("Chart.yaml", "apiVersion: v2\nname: \"cart\"\n").as_deref(),
            Some("cart")
        );
        assert_eq!(declared_name("Dockerfile", "FROM scratch\n"), None);
        assert_eq!(declared_name("package.json", r#"{"private":true}"#), None);
    }
}
