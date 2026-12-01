//! Env and config variable names (never values) (E2.8).
//!
//! Stub: returns an empty fragment until E2.8 lands.

use crate::{Context, ExtractError, Extractor, Fragment};

pub struct Env;

impl Extractor for Env {
    fn name(&self) -> &'static str {
        "env"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        Ok(cx.fragment(self.name()))
    }
}
