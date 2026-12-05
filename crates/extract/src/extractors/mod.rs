//! The built-in extractors, one module each.

pub mod access;
pub mod builds;
pub mod ci;
pub mod code;
pub mod compose;
pub mod contracts;
pub mod dockerfile;
pub mod env;
pub mod importers;
pub mod kubernetes;
pub mod manifests;
pub mod platform;
pub mod products;
pub mod pulumi;
pub mod terraform;
pub mod urdf;

use crate::Extractor;

/// Every built-in extractor, in merge order. Earlier extractors' names and
/// paths win when two describe the same part.
/// The extractors of the given profiles, in a fixed order.
pub fn for_profiles(profiles: &[String]) -> Vec<Box<dyn Extractor>> {
    let mut out: Vec<Box<dyn Extractor>> = Vec::new();
    if profiles.iter().any(|p| p == "software") {
        out.extend(software());
    }
    if profiles.iter().any(|p| p == "robot") {
        out.push(Box::new(urdf::Urdf));
    }
    out
}

/// The profiles a repo selects in `.rosetta/atlas.toml`; `["software"]`
/// when it has no atlas or names none.
pub fn profiles_of(root: &std::path::Path) -> Vec<String> {
    let named = std::fs::read_to_string(root.join(".rosetta/atlas.toml"))
        .ok()
        .and_then(|s| s.parse::<toml::Table>().ok())
        .and_then(|t| {
            let list = t.get("product")?.get("profiles")?.as_array()?;
            Some(
                list.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect::<Vec<_>>(),
            )
        })
        .filter(|l| !l.is_empty());
    named.unwrap_or_else(|| vec![rosetta_profile::DEFAULT.to_string()])
}

/// Every extractor of every built-in profile.
pub fn all() -> Vec<Box<dyn Extractor>> {
    let every: Vec<String> = rosetta_profile::all()
        .iter()
        .map(|p| p.id.clone())
        .collect();
    for_profiles(&every)
}

/// The software profile's extractors.
fn software() -> Vec<Box<dyn Extractor>> {
    vec![
        Box::new(terraform::Terraform),
        Box::new(pulumi::Pulumi),
        Box::new(kubernetes::Kubernetes),
        Box::new(compose::Compose),
        Box::new(platform::Platform),
        Box::new(dockerfile::Dockerfile),
        Box::new(manifests::Manifests),
        Box::new(contracts::Contracts),
        Box::new(env::Env),
        Box::new(ci::Ci),
        Box::new(importers::Importers),
        Box::new(code::Code),
        Box::new(access::Access),
        Box::new(builds::Builds),
        Box::new(products::Products),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repo_selects_its_profiles() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(profiles_of(tmp.path()), ["software"]);
        std::fs::create_dir_all(tmp.path().join(".rosetta")).unwrap();
        std::fs::write(
            tmp.path().join(".rosetta/atlas.toml"),
            "[product]\nname = \"x\"\nprofiles = []\n",
        )
        .unwrap();
        assert_eq!(profiles_of(tmp.path()), ["software"], "empty means default");
        assert!(for_profiles(&["nothing".into()]).is_empty());
        let names = |p: &str| -> Vec<&'static str> {
            for_profiles(&[p.to_string()])
                .iter()
                .map(|e| e.name())
                .collect()
        };
        assert!(names("software").contains(&"terraform"));
        assert!(
            !names("software").contains(&"urdf"),
            "a profile brings only its own"
        );
        assert_eq!(names("robot"), ["urdf"]);
        assert_eq!(all().len(), names("software").len() + names("robot").len());
    }
}
