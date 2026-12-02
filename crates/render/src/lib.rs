//! Renderers: Mermaid, map images (SVG and PNG, E6.5 and E4.4) and the
//! single-file HTML export of the 2D Map, and tours as documents.

pub mod atlas_md;
pub mod glossary;
pub mod html;
mod mermaid;
pub mod svg;
pub mod tours;

pub use mermaid::mermaid;
