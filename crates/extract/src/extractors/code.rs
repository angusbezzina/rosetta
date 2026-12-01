//! Code, lightly: packages and entry points (E2.12).
//!
//! Stub: returns an empty fragment until E2.12 lands.

use crate::{Context, ExtractError, Extractor, Fragment};

pub struct Code;

impl Extractor for Code {
    fn name(&self) -> &'static str {
        "code"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        Ok(cx.fragment(self.name()))
    }
}
