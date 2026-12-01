//! Terraform and OpenTofu (E2.4).
//!
//! Stub: returns an empty fragment until E2.4 lands.

use crate::{Context, ExtractError, Extractor, Fragment};

pub struct Terraform;

impl Extractor for Terraform {
    fn name(&self) -> &'static str {
        "terraform"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        Ok(cx.fragment(self.name()))
    }
}
