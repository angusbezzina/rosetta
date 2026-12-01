//! CI deploy workflows (E2.10).
//!
//! Stub: returns an empty fragment until E2.10 lands.

use crate::{Context, ExtractError, Extractor, Fragment};

pub struct Ci;

impl Extractor for Ci {
    fn name(&self) -> &'static str {
        "ci"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        Ok(cx.fragment(self.name()))
    }
}
