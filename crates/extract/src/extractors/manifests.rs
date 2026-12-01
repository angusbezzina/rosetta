//! Package manifests matched against the known-services registry (E2.7).
//!
//! Stub: returns an empty fragment until E2.7 lands.

use crate::{Context, ExtractError, Extractor, Fragment};

pub struct Manifests;

impl Extractor for Manifests {
    fn name(&self) -> &'static str {
        "manifests"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        Ok(cx.fragment(self.name()))
    }
}
