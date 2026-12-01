//! Platform configs: Vercel, Fly, Netlify, Cloudflare, Render, Serverless, Firebase, Supabase, Procfile (E2.5).
//!
//! Stub: returns an empty fragment until E2.5 lands.

use crate::{Context, ExtractError, Extractor, Fragment};

pub struct Platform;

impl Extractor for Platform {
    fn name(&self) -> &'static str {
        "platform"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        Ok(cx.fragment(self.name()))
    }
}
