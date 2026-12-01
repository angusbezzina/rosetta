//! API contracts: OpenAPI, protobuf/gRPC, GraphQL, AsyncAPI (E2.9).
//!
//! Stub: returns an empty fragment until E2.9 lands.

use crate::{Context, ExtractError, Extractor, Fragment};

pub struct Contracts;

impl Extractor for Contracts {
    fn name(&self) -> &'static str {
        "contracts"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        Ok(cx.fragment(self.name()))
    }
}
