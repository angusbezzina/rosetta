//! `rosetta`: the command-line tool.

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use rosetta_ir::{Diagnostic, Family, Graph};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "rosetta",
    version,
    about = "A living, system-first map of how a product works"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print a JSON Schema.
    Schema {
        #[arg(value_enum)]
        which: SchemaKind,
    },
    /// Validate the curated overlay in `.rosetta/`.
    Overlay {
        /// Overlay directory.
        #[arg(default_value = ".rosetta")]
        dir: PathBuf,
        /// Also check that every ID the overlay mentions exists in this graph (IR JSON).
        #[arg(long)]
        graph: Option<PathBuf>,
    },
    /// Work with ground-truth files.
    Truth {
        #[command(subcommand)]
        command: TruthCommand,
    },
    /// Validate `rosetta.workspace.toml` and list its repos.
    Workspace {
        #[arg(default_value = rosetta_link::workspace::FILE_NAME)]
        file: PathBuf,
    },
    /// Merge graphs (IR JSON) by global ID. Each file's stem names its repo.
    Merge {
        #[arg(required = true)]
        graphs: Vec<PathBuf>,
    },
    /// Extract a repo's graph with every built-in extractor.
    Extract {
        /// Repo root.
        #[arg(default_value = ".")]
        root: PathBuf,
        /// Repo name recorded on parts and evidence.
        #[arg(long)]
        name: Option<String>,
        /// Path prefixes never to read. Repeatable.
        #[arg(long)]
        ignore: Vec<String>,
        /// Print only the graph (IR JSON), without records and warnings.
        #[arg(long)]
        graph_only: bool,
    },
    /// Score a graph against a ground truth.
    Eval {
        #[arg(long)]
        truth: PathBuf,
        /// IR JSON to score.
        #[arg(long, conflicts_with = "repo")]
        graph: Option<PathBuf>,
        /// Extract this repo and score the result (honours the truth's `meta.ignore`).
        /// With neither --graph nor --repo, an empty graph is scored (the baseline).
        #[arg(long)]
        repo: Option<PathBuf>,
        /// Off-by-default layers to include, such as `delivery`. Repeatable.
        #[arg(long = "layer")]
        layers: Vec<String>,
        /// Score every layer.
        #[arg(long, conflicts_with = "layers")]
        all_layers: bool,
        #[arg(long)]
        json: bool,
    },
    /// Print the stable ID a manifest gives its unit.
    Id {
        manifest: PathBuf,
        #[arg(long, value_enum, default_value = "svc")]
        family: FamilyArg,
    },
    /// Render a graph (IR JSON) as Mermaid.
    Mermaid { graph: PathBuf },
}

#[derive(Subcommand)]
enum TruthCommand {
    /// Validate a truth file.
    Check { file: PathBuf },
    /// Print a truth file as IR JSON.
    Graph { file: PathBuf },
}

#[derive(Clone, Copy, ValueEnum)]
enum SchemaKind {
    Ir,
    Truth,
    Atlas,
    Domain,
    Tour,
    Glossary,
}

#[derive(Clone, Copy, ValueEnum)]
enum FamilyArg {
    Actor,
    Svc,
    Store,
    Ext,
    Env,
    Pkg,
    Mod,
}

impl From<FamilyArg> for Family {
    fn from(f: FamilyArg) -> Family {
        match f {
            FamilyArg::Actor => Family::Actor,
            FamilyArg::Svc => Family::Svc,
            FamilyArg::Store => Family::Store,
            FamilyArg::Ext => Family::Ext,
            FamilyArg::Env => Family::Env,
            FamilyArg::Pkg => Family::Pkg,
            FamilyArg::Mod => Family::Mod,
        }
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}

/// Print diagnostics; exit 1 if there were any.
fn report(diags: &[Diagnostic]) -> ExitCode {
    for d in diags {
        eprintln!("{d}");
    }
    if diags.is_empty() {
        ExitCode::SUCCESS
    } else {
        eprintln!(
            "{} problem{}",
            diags.len(),
            if diags.len() == 1 { "" } else { "s" }
        );
        ExitCode::from(1)
    }
}

fn read_graph(path: &Path) -> Result<Graph> {
    let s = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let g = Graph::from_json(&s).with_context(|| format!("parsing {}", path.display()))?;
    if let Err(errs) = g.validate() {
        let list: Vec<String> = errs.iter().map(ToString::to_string).collect();
        bail!(
            "{} is not a valid graph:\n  {}",
            path.display(),
            list.join("\n  ")
        );
    }
    Ok(g)
}

fn run(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        Command::Schema { which } => {
            let schemas = rosetta_overlay::json_schemas();
            let out = match which {
                SchemaKind::Ir => rosetta_ir::json_schema(),
                SchemaKind::Truth => rosetta_check::truth_json_schema(),
                SchemaKind::Atlas => schemas[0].1.clone(),
                SchemaKind::Domain => schemas[1].1.clone(),
                SchemaKind::Tour => schemas[2].1.clone(),
                SchemaKind::Glossary => schemas[3].1.clone(),
            };
            print!("{out}");
            Ok(ExitCode::SUCCESS)
        }
        Command::Overlay { dir, graph } => {
            let overlay = match rosetta_overlay::load(&dir) {
                Ok(o) => o,
                Err(diags) => return Ok(report(&diags)),
            };
            let diags = match graph {
                Some(g) => overlay.check_against(&read_graph(&g)?),
                None => Vec::new(),
            };
            if diags.is_empty() {
                eprintln!(
                    "ok: {} domain(s), {} tour(s), {} term(s)",
                    overlay.domains.len(),
                    overlay.tours.len(),
                    overlay.glossary.as_ref().map_or(0, |g| g.value.terms.len())
                );
            }
            Ok(report(&diags))
        }
        Command::Truth { command } => match command {
            TruthCommand::Check { file } => match rosetta_check::truth::load(&file) {
                Ok(t) => {
                    let v = &t.value;
                    eprintln!(
                        "ok: {} parts, {} edges, {} traps",
                        v.nodes.len(),
                        v.edges.len(),
                        v.traps.len()
                    );
                    Ok(ExitCode::SUCCESS)
                }
                Err(diags) => Ok(report(&diags)),
            },
            TruthCommand::Graph { file } => match rosetta_check::truth::load(&file) {
                Ok(t) => {
                    print!(
                        "{}",
                        rosetta_check::truth::to_graph(&t.value, Some(&t.value.meta.repo))
                            .to_json()
                    );
                    Ok(ExitCode::SUCCESS)
                }
                Err(diags) => Ok(report(&diags)),
            },
        },
        Command::Workspace { file } => match rosetta_link::workspace::load(&file) {
            Ok((ws, repos)) => {
                println!("{}", ws.value.product.name);
                for r in repos {
                    println!("  {}\t{}", r.name, r.root.display());
                }
                Ok(ExitCode::SUCCESS)
            }
            Err(diags) => Ok(report(&diags)),
        },
        Command::Merge { graphs } => {
            let mut inputs = Vec::new();
            for p in &graphs {
                let repo = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                inputs.push((repo, read_graph(p)?));
            }
            let m = rosetta_link::merge(&inputs);
            for c in &m.conflicts {
                eprintln!("conflict: {c}");
            }
            for s in &m.unresolved_stubs {
                eprintln!("unresolved stub: {s} (no repo in the merge defines it)");
            }
            print!("{}", m.graph.to_json());
            Ok(if m.conflicts.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
        Command::Extract {
            root,
            name,
            ignore,
            graph_only,
        } => {
            let x = rosetta_extract::extract_repo(&root, name, &ignore)?;
            for w in &x.warnings {
                eprintln!(
                    "{}:{}: {:?}: {}",
                    w.file,
                    w.line.unwrap_or(0),
                    w.code,
                    w.message
                );
            }
            if graph_only {
                print!("{}", x.graph.to_json());
            } else {
                print!("{}", x.to_json());
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Eval {
            truth,
            graph,
            repo,
            layers,
            all_layers,
            json,
        } => {
            let t = match rosetta_check::truth::load(&truth) {
                Ok(t) => t,
                Err(diags) => return Ok(report(&diags)),
            };
            let g = match (graph, repo) {
                (Some(p), _) => read_graph(&p)?,
                (None, Some(root)) => {
                    rosetta_extract::extract_repo(&root, None, &t.value.meta.ignore)?.graph
                }
                (None, None) => Graph::default(),
            };
            let layers: BTreeSet<String> = layers.into_iter().collect();
            let scope = (!all_layers).then_some(&layers);
            let s = rosetta_check::eval::score(&g, &t.value, scope);
            if json {
                println!("{}", serde_json::to_string_pretty(&s)?);
            } else {
                print!("{s}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Id { manifest, family } => {
            let i = rosetta_extract::identity::identify(family.into(), &manifest)
                .with_context(|| format!("reading {}", manifest.display()))?;
            println!("{}", i.id);
            Ok(ExitCode::SUCCESS)
        }
        Command::Mermaid { graph } => {
            print!("{}", rosetta_render::mermaid(&read_graph(&graph)?));
            Ok(ExitCode::SUCCESS)
        }
    }
}
