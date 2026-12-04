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

use crate::Extractor;

/// Every built-in extractor, in merge order. Earlier extractors' names and
/// paths win when two describe the same part.
pub fn all() -> Vec<Box<dyn Extractor>> {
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
