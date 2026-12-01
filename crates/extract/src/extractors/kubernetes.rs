//! Kubernetes manifests, Helm charts and Kustomize (E2.3).
//!
//! Stub: returns an empty fragment until E2.3 lands.

use crate::{Context, ExtractError, Extractor, Fragment};

pub struct Kubernetes;

impl Extractor for Kubernetes {
    fn name(&self) -> &'static str {
        "kubernetes"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        Ok(cx.fragment(self.name()))
    }
}
