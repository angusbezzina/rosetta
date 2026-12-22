//! Replay a reviewed IR snapshot and overlay without extracting or running a product.
use anyhow::{Result, anyhow, bail};
use rosetta_ir::Graph;
use rosetta_serve::assemble::{Options, assemble};
use std::path::PathBuf;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let root = PathBuf::from(
        args.next()
            .ok_or_else(|| anyhow!("expected a fixture directory"))?,
    );
    let format = args.next().unwrap_or_else(|| "json".to_string());
    let graph: Graph = serde_json::from_slice(&std::fs::read(root.join("graph.json"))?)?;
    graph.validate().map_err(|errors| anyhow!("{errors:?}"))?;
    let b = assemble(
        &root,
        graph,
        &Options {
            source: None,
            redact: false,
            today: "2026-12-18",
        },
    )
    .map_err(|errors| anyhow!("{errors:?}"))?;
    match format.as_str() {
        "json" => println!("{}", b.to_json()),
        "html" => print!(
            "{}",
            rosetta_render::html::export(&b.to_json(), &b.product.name)
        ),
        "markdown" => print!("{}", rosetta_render::atlas_md::markdown(&b)),
        _ => bail!("expected json, html or markdown"),
    }
    Ok(())
}
