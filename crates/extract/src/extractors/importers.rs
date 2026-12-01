//! Importers: Backstage catalog and ADRs (E2.11).
//!
//! Stub: returns an empty fragment until E2.11 lands.

use crate::{Context, ExtractError, Extractor, Fragment};

pub struct Importers;

impl Extractor for Importers {
    fn name(&self) -> &'static str {
        "importers"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        Ok(cx.fragment(self.name()))
    }
}
