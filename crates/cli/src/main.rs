//! `rosetta`: the command-line tool.

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use rosetta_ir::{Diagnostic, Family, Graph};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

mod atlas;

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
    /// The evaluation study (E12): run a participant's session, score results.
    Study {
        #[command(subcommand)]
        command: StudyCmd,
    },
    /// Serve the map to agents over the Model Context Protocol (stdio).
    /// Read tools answer questions; write tools only create proposals.
    Mcp {
        #[arg(default_value = ".")]
        root: PathBuf,
    },
    /// Project-specific vocabulary (E10).
    Glossary {
        #[command(subcommand)]
        command: GlossaryCmd,
    },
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
    /// Merge per-repo extractions (or bare graphs) by global ID, then link
    /// the product: join parts across repos and infer edges. Each file's
    /// stem names its repo.
    Merge {
        #[arg(required = true)]
        graphs: Vec<PathBuf>,
        /// Print the records (links, triage questions...) with the graph.
        #[arg(long)]
        records: bool,
        /// Product name, for the fallback domain.
        #[arg(long, default_value = "product")]
        product: String,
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
        /// Also score an independently reviewed IR graph against the same truth and layers.
        #[arg(long, requires = "repo")]
        curated: Option<PathBuf>,
        /// Emit counts only, omitting identifiers, role names and file paths.
        #[arg(long, requires = "json")]
        aggregate: bool,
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
    /// Follow renamed parts: rewrite overlay IDs the graph no longer has
    /// (by alias or fingerprint) and report orphans.
    Relink {
        #[arg(default_value = ".")]
        root: PathBuf,
        /// Report only; write nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// The triage queue: questions Rosetta could not decide, and answers.
    Triage {
        #[command(subcommand)]
        command: TriageCmd,
    },
    /// Render a graph (IR JSON) as Mermaid.
    Mermaid { graph: PathBuf },
    /// The atlas: build its lock, diff it, curate it.
    Atlas {
        #[command(subcommand)]
        command: AtlasCmd,
    },
    /// Fail when the atlas lies: run every rule in docs/check.md.
    Check {
        #[arg(default_value = ".")]
        root: PathBuf,
        /// Judge new externals and hosting moves against this revision's
        /// lock (a PR's base), not the committed one.
        #[arg(long)]
        base: Option<String>,
        #[arg(long, value_enum, default_value = "text")]
        format: atlas::Format,
        /// Fail on warnings too (the nightly drift audit).
        #[arg(long)]
        strict: bool,
    },
    /// Set up an atlas: `.rosetta/` with a domain file per domain,
    /// CODEOWNERS entries, the PR and drift workflows, and the lock.
    Init {
        #[arg(default_value = ".")]
        root: PathBuf,
        /// Owner for `.rosetta/` and each domain file (default: the GitHub
        /// owner of `origin`).
        #[arg(long)]
        owner: Option<String>,
        /// Product name (default: the directory's name).
        #[arg(long)]
        product: Option<String>,
        /// Write only `.rosetta/`: no CODEOWNERS, no workflows.
        #[arg(long)]
        no_github: bool,
    },
}

#[derive(Subcommand)]
enum AtlasCmd {
    /// Rebuild `.rosetta/atlas.lock` (and `[outputs]`), following renames.
    /// Prints the shape's digest.
    Build {
        #[arg(default_value = ".")]
        root: PathBuf,
        /// Write nothing; exit 1 if anything would change.
        #[arg(long)]
        check: bool,
    },
    /// Open the viewer on localhost; the map follows your edits as you save,
    /// and edits made in the viewer are written to `.rosetta/` as proposals.
    Serve {
        #[arg(default_value = ".")]
        root: PathBuf,
        #[arg(long, default_value_t = 4317)]
        port: u16,
        /// Address to bind. Anything but localhost exposes the map.
        #[arg(long, default_value = "127.0.0.1")]
        host: std::net::IpAddr,
        /// Open the viewer in a browser.
        #[arg(long)]
        open: bool,
    },
    /// Ask the map a question; answers are JSON. Questions: part, hosting,
    /// callers, calls, blast, owner, owns, flow, externals, search, tours.
    Query {
        #[command(subcommand)]
        question: QueryCmd,
        #[arg(long, global = true, default_value = ".")]
        root: PathBuf,
    },
    /// Print ATLAS.md: the map as a document, with Mermaid diagrams.
    Doc {
        #[arg(default_value = ".")]
        root: PathBuf,
    },
    /// Print the viewer's bundle (graph, layouts, reasons, glossary) as JSON.
    Bundle {
        #[arg(default_value = ".")]
        root: PathBuf,
    },
    /// Print the map's coordinates (both projections) as JSON.
    Layout {
        #[arg(default_value = ".")]
        root: PathBuf,
        /// Only this projection.
        #[arg(long, value_enum)]
        projection: Option<ProjectionArg>,
        /// Ignore `.rosetta/layout.lock` and lay the map out afresh.
        #[arg(long)]
        fresh: bool,
    },
    /// What a change does to the map: `BASE..HEAD`, or `BASE` against the
    /// working tree (default `HEAD`).
    Diff {
        #[arg(default_value = "HEAD")]
        range: String,
        #[arg(long, default_value = ".")]
        root: PathBuf,
        #[arg(long, value_enum, default_value = "text")]
        format: atlas::Format,
        /// Also write before and after map images (SVG and PNG) here.
        #[arg(long)]
        images: Option<PathBuf>,
    },
    /// The map as one HTML file (opens offline), an SVG or a PNG.
    Export {
        #[arg(default_value = ".")]
        root: PathBuf,
        #[arg(long, value_enum, default_value = "html")]
        format: atlas::ExportFormat,
        /// Output file (`-` for stdout); default `atlas.<format>`.
        #[arg(short, long)]
        out: Option<PathBuf>,
        #[arg(long, value_enum, default_value = "logical")]
        projection: ProjectionArg,
        /// With `--projection body`: the named pose to draw (SVG and PNG).
        #[arg(long)]
        pose: Option<String>,
        /// Dark theme (SVG and PNG).
        #[arg(long)]
        dark: bool,
        /// Draw connections (SVG and PNG).
        #[arg(long)]
        edges: bool,
        /// Hide hostnames, account IDs and regions, for sharing outside the team.
        #[arg(long)]
        redact: bool,
    },
    /// Record why a part exists or was chosen. Agents write it as proposed.
    Why {
        target: String,
        text: String,
        /// Domain file to write to (default: the part's domain).
        #[arg(long)]
        domain: Option<String>,
        #[arg(long)]
        by: Option<String>,
        #[arg(long, default_value = ".")]
        root: PathBuf,
    },
    /// Accept proposed content about these parts (people only).
    Accept {
        targets: Vec<String>,
        /// Accept every proposed item.
        #[arg(long, conflicts_with = "targets")]
        all: bool,
        #[arg(long, default_value = ".")]
        root: PathBuf,
    },
    /// Confirm the reasons about these parts still hold (sets `reviewed`).
    Reviewed {
        #[arg(required = true)]
        targets: Vec<String>,
        #[arg(long, default_value = ".")]
        root: PathBuf,
    },
    /// Open a PR with the uncommitted changes under `.rosetta/`.
    Propose {
        #[arg(long)]
        title: Option<String>,
        /// Print the branch and PR body; change nothing.
        #[arg(long)]
        dry_run: bool,
        #[arg(long, default_value = ".")]
        root: PathBuf,
    },
}

#[derive(Subcommand)]
enum StudyCmd {
    /// Serve a fixture with a participant's plan: five questions, each in
    /// its assigned view, timed; answers are saved to --results.
    Run {
        /// The study file (docs/evaluation/study.toml).
        study: PathBuf,
        #[arg(long)]
        fixture: String,
        #[arg(long)]
        participant: u32,
        #[arg(long, default_value = "study-results")]
        results: PathBuf,
        #[arg(long, default_value_t = 4317)]
        port: u16,
        #[arg(long)]
        open: bool,
    },
    /// Print a participant's plan (tasks, order and views) as JSON.
    Plan {
        study: PathBuf,
        #[arg(long)]
        fixture: String,
        #[arg(long)]
        participant: u32,
    },
    /// Print each task's answer key: the map's own answer.
    Keys { study: PathBuf },
    /// Score saved answers: accuracy and time by task and view, and D9's verdict.
    Score {
        study: PathBuf,
        /// Answer files (JSON lines) written by `study run`.
        results: Vec<PathBuf>,
    },
}

#[derive(Subcommand)]
enum QueryCmd {
    /// What a part is: kind, domain, owners, hosting, reasons, connections.
    Part { part: String },
    /// Where a part is hosted, and why.
    Hosting { part: String },
    /// What calls a part.
    Callers { part: String },
    /// What a part calls.
    Calls { part: String },
    /// What breaks if a part fails (or, with --down, what it depends on).
    Blast {
        part: String,
        #[arg(long)]
        down: bool,
        #[arg(long, default_value_t = 3)]
        hops: usize,
    },
    /// Who owns a part.
    Owner { part: String },
    /// What a team owns.
    Owns { team: String },
    /// What happens at a step: the tour about it, else what a part sets off.
    Flow { subject: String },
    /// External services; --data: those receiving data from parts that hold it.
    Externals {
        #[arg(long)]
        data: bool,
    },
    /// Parts matching a name, ID or alias.
    Search { text: String },
    /// The guided tours.
    Tours,
}

#[derive(Subcommand)]
enum GlossaryCmd {
    /// List candidate terms, most project-specific first, with where each
    /// was found.
    Candidates {
        #[arg(default_value = ".")]
        root: PathBuf,
        /// How many to list.
        #[arg(long, default_value_t = 50)]
        limit: usize,
        /// Issue titles, one per line, to mine as well.
        #[arg(long)]
        issues: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum TriageCmd {
    /// List the open questions for a repo.
    List {
        #[arg(default_value = ".")]
        root: PathBuf,
        /// Only this topic: link, edge, part, external, domain, glossary, orphan.
        #[arg(long)]
        topic: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Answer one question; the answer is saved to the repo's `.rosetta/`.
    Answer {
        /// The question's key, as `rosetta triage list` prints it.
        key: String,
        #[arg(value_enum)]
        answer: AnswerArg,
        /// A candidate ID, a domain, a term or a definition, as the question needs.
        value: Option<String>,
        #[arg(long, default_value = ".")]
        repo: PathBuf,
        /// Who answered (default: `git config user.name`).
        #[arg(long)]
        by: Option<String>,
        /// When, as YYYY-MM-DD (default: today).
        #[arg(long)]
        date: Option<String>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum AnswerArg {
    Accept,
    Alias,
    Ignore,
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
    Layout,
    Bundle,
    Truth,
    Atlas,
    Domain,
    Tour,
    Glossary,
    Triage,
}

#[derive(Clone, Copy, ValueEnum)]
enum ProjectionArg {
    Logical,
    Deployment,
    /// The product in its real shape (profiles that give positions).
    Body,
}

impl From<ProjectionArg> for rosetta_layout::Projection {
    fn from(p: ProjectionArg) -> Self {
        match p {
            ProjectionArg::Logical => rosetta_layout::Projection::Logical,
            ProjectionArg::Deployment => rosetta_layout::Projection::Deployment,
            ProjectionArg::Body => rosetta_layout::Projection::Body,
        }
    }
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

/// `rosetta extract` output, or a bare graph.
#[derive(serde::Deserialize)]
struct Input {
    graph: Graph,
    #[serde(default)]
    records: Vec<rosetta_ir::Record>,
}

fn read_input(path: &Path) -> Result<(Graph, Vec<rosetta_ir::Record>)> {
    let s = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let v: serde_json::Value =
        serde_json::from_str(&s).with_context(|| format!("parsing {}", path.display()))?;
    let (g, records) = if v.get("graph").is_some() {
        let i: Input =
            serde_json::from_value(v).with_context(|| format!("parsing {}", path.display()))?;
        (i.graph, i.records)
    } else {
        (
            serde_json::from_value(v).with_context(|| format!("parsing {}", path.display()))?,
            Vec::new(),
        )
    };
    check_graph(path, &g)?;
    Ok((g, records))
}

fn read_graph(path: &Path) -> Result<Graph> {
    Ok(read_input(path)?.0)
}

fn check_graph(path: &Path, g: &Graph) -> Result<()> {
    if let Err(errs) = g.validate() {
        let list: Vec<String> = errs.iter().map(ToString::to_string).collect();
        bail!(
            "{} is not a valid graph:\n  {}",
            path.display(),
            list.join("\n  ")
        );
    }
    Ok(())
}

/// Today's date (UTC) as YYYY-MM-DD.
pub(crate) fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Civil from days (Howard Hinnant's algorithm).
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

pub(crate) fn who() -> String {
    std::process::Command::new("git")
        .args(["config", "user.name"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("USER").ok())
        .unwrap_or_else(|| "unknown".into())
}

/// Extract a repo and gather its open triage questions.
fn triage_questions(root: &Path) -> Result<Vec<rosetta_link::triage::Question>, Vec<Diagnostic>> {
    let x = rosetta_extract::extract_repo(root, None, &[])
        .map_err(|e| vec![Diagnostic::file(root, e.to_string())])?;
    let dir = root.join(".rosetta");
    let overlay = if dir.join("atlas.toml").is_file() {
        Some(rosetta_overlay::load(&dir)?)
    } else {
        None
    };
    let orphans = match &overlay {
        Some(o) => rosetta_overlay::relink::relink(&dir, o, &x.graph, false)
            .map(|r| r.orphans)
            .unwrap_or_default(),
        None => Vec::new(),
    };
    let cx = rosetta_extract::Context::scan(root, None, &[])
        .map_err(|e| vec![Diagnostic::file(root, e.to_string())])?;
    let vocab = rosetta_extract::vocab::scan(&cx, &[]);
    Ok(rosetta_link::triage::questions_with(
        &x.graph,
        &x.records,
        overlay.as_ref(),
        &orphans,
        &vocab,
    ))
}

/// `rosetta glossary candidates`.
fn glossary_candidates(
    root: &Path,
    limit: usize,
    issues: Option<&Path>,
    json: bool,
) -> Result<ExitCode> {
    let x = rosetta_extract::extract_repo(root, None, &[])?;
    let cx = rosetta_extract::Context::scan(root, None, &[])?;
    let titles: Vec<String> = match issues {
        Some(p) => std::fs::read_to_string(p)?
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect(),
        None => Vec::new(),
    };
    let vocab = rosetta_extract::vocab::scan(&cx, &titles);
    let dir = root.join(".rosetta");
    let known: BTreeSet<String> = rosetta_overlay::load(&dir)
        .ok()
        .and_then(|o| o.glossary)
        .map(|g| {
            g.value
                .terms
                .iter()
                .flat_map(|t| {
                    std::iter::once(t.term.get_ref().clone()).chain(t.aliases.iter().cloned())
                })
                .map(|s| s.to_lowercase())
                .collect()
        })
        .unwrap_or_default();
    let mut list = rosetta_link::glossary::rank(&x.graph, &x.records, &vocab, &known);
    list.truncate(limit);
    if json {
        println!("{}", serde_json::to_string_pretty(&list)?);
        return Ok(ExitCode::SUCCESS);
    }
    for (i, c) in list.iter().enumerate() {
        println!(
            "{:>3}. {}  (score {:.2}; {} in {} file{}; {})",
            i + 1,
            c.term,
            c.score,
            c.occurrences,
            c.files,
            if c.files == 1 { "" } else { "s" },
            c.seen_in.join(", ")
        );
        for e in c.sources.iter().take(3) {
            let at = e.line.map(|l| format!(":{l}")).unwrap_or_default();
            println!("       {}{at}", e.file);
        }
        if let Some(d) = &c.definition {
            println!("       defined: {d}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn run(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        Command::Schema { which } => {
            let schemas = rosetta_overlay::json_schemas();
            let out = match which {
                SchemaKind::Ir => rosetta_ir::json_schema(),
                SchemaKind::Layout => rosetta_layout::json_schema(),
                SchemaKind::Bundle => rosetta_serve::bundle::json_schema(),
                SchemaKind::Truth => rosetta_check::truth_json_schema(),
                SchemaKind::Atlas => schemas[0].1.clone(),
                SchemaKind::Domain => schemas[1].1.clone(),
                SchemaKind::Tour => schemas[2].1.clone(),
                SchemaKind::Glossary => schemas[3].1.clone(),
                SchemaKind::Triage => schemas[4].1.clone(),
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
        Command::Merge {
            graphs,
            records: with_records,
            product,
        } => {
            let mut inputs = Vec::new();
            let mut records = Vec::new();
            for p in &graphs {
                let repo = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                let (g, r) = read_input(p)?;
                inputs.push((repo, g));
                records.extend(r);
            }
            let mut m = rosetta_link::merge(&inputs);
            let linked = rosetta_link::link(&mut m.graph, &mut records);
            for (_, why) in &linked.dropped {
                eprintln!("dropped: {why}");
            }
            rosetta_link::assign_domains(&mut m.graph, &records, None, &product);
            for c in &m.conflicts {
                eprintln!("conflict: {c}");
            }
            for s in &m.unresolved_stubs {
                eprintln!("unresolved stub: {s} (no repo in the merge defines it)");
            }
            if with_records {
                let out = serde_json::json!({ "graph": m.graph, "records": records });
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                print!("{}", m.graph.to_json());
            }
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
            curated,
            aggregate,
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
            let reviewed = if let Some(path) = curated {
                let graph = read_graph(&path)?;
                Some(rosetta_check::eval::score(&graph, &t.value, scope))
            } else {
                None
            };
            if json {
                let format = |score: &rosetta_check::eval::Score| {
                    if aggregate {
                        score.aggregate()
                    } else {
                        serde_json::json!(score)
                    }
                };
                let output = match reviewed {
                    Some(after) => {
                        serde_json::json!({"extracted": format(&s), "curated": format(&after)})
                    }
                    None => format(&s),
                };
                println!("{}", serde_json::to_string_pretty(&output)?);
            } else if let Some(after) = reviewed {
                print!("Extracted\n{s}\nCurated\n{after}");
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
        Command::Relink { root, dry_run } => {
            let dir = root.join(".rosetta");
            let overlay = match rosetta_overlay::load(&dir) {
                Ok(o) => o,
                Err(diags) => return Ok(report(&diags)),
            };
            let g = rosetta_extract::extract_repo(&root, None, &[])?.graph;
            let r = rosetta_overlay::relink::relink(&dir, &overlay, &g, !dry_run)?;
            for x in &r.relinked {
                println!("relinked {} -> {} ({})", x.from, x.to, x.how);
            }
            for o in &r.orphans {
                eprintln!("{}", o.at);
                if !o.candidates.is_empty() {
                    let c: Vec<String> = o.candidates.iter().map(ToString::to_string).collect();
                    eprintln!("  candidates: {}", c.join(", "));
                }
            }
            for p in &r.written {
                eprintln!("wrote {}", p.display());
            }
            Ok(if r.orphans.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
        Command::Study { command } => study_cmd(command),
        Command::Mcp { root } => {
            let m = rosetta_serve::mcp::Mcp::open(&root, &today())
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            m.run()?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Glossary { command } => match command {
            GlossaryCmd::Candidates {
                root,
                limit,
                issues,
                json,
            } => glossary_candidates(&root, limit, issues.as_deref(), json),
        },
        Command::Triage { command } => match command {
            TriageCmd::List { root, topic, json } => {
                let qs = match triage_questions(&root) {
                    Ok(q) => q,
                    Err(diags) => return Ok(report(&diags)),
                };
                let qs: Vec<_> = qs
                    .into_iter()
                    .filter(|q| topic.as_deref().is_none_or(|t| t == q.topic))
                    .collect();
                if json {
                    println!("{}", serde_json::to_string_pretty(&qs)?);
                    return Ok(ExitCode::SUCCESS);
                }
                let mut last = "";
                for q in &qs {
                    if q.topic != last {
                        println!("{}", q.topic);
                        last = q.topic;
                    }
                    println!("  {}", q.key);
                    println!("      {}", q.text);
                    if !q.candidates.is_empty() {
                        println!("      candidates: {}", q.candidates.join(", "));
                    }
                    if let Some(e) = &q.evidence
                        && !e.file.is_empty()
                    {
                        match e.line {
                            Some(l) => println!("      at {}:{l}", e.file),
                            None => println!("      at {}", e.file),
                        }
                    }
                }
                eprintln!(
                    "{} open question{}; answer with `rosetta triage answer KEY accept|alias|ignore [VALUE]`",
                    qs.len(),
                    if qs.len() == 1 { "" } else { "s" }
                );
                Ok(ExitCode::SUCCESS)
            }
            TriageCmd::Answer {
                key,
                answer,
                value,
                repo,
                by,
                date,
            } => {
                let qs = match triage_questions(&repo) {
                    Ok(q) => q,
                    Err(diags) => return Ok(report(&diags)),
                };
                let Some(q) = qs.iter().find(|q| q.key == key) else {
                    bail!("no open question `{key}` (run `rosetta triage list`)");
                };
                let answer = match answer {
                    AnswerArg::Accept => rosetta_overlay::schema::Answer::Accept,
                    AnswerArg::Alias => rosetta_overlay::schema::Answer::Alias,
                    AnswerArg::Ignore => rosetta_overlay::schema::Answer::Ignore,
                };
                let dir = repo.join(".rosetta");
                let mut edit = rosetta_overlay::edit::OverlayEdit::open(&dir);
                let product = repo
                    .canonicalize()
                    .ok()
                    .and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_string()))
                    .unwrap_or_else(|| "product".into());
                edit.ensure_atlas(&product)?;
                rosetta_link::triage::apply(
                    &mut edit,
                    q,
                    answer,
                    value.as_deref(),
                    &by.unwrap_or_else(who),
                    &date.unwrap_or_else(today),
                )?;
                for p in edit.save_checked()? {
                    eprintln!("wrote {}", p.display());
                }
                Ok(ExitCode::SUCCESS)
            }
        },
        Command::Mermaid { graph } => {
            print!("{}", rosetta_render::mermaid(&read_graph(&graph)?));
            Ok(ExitCode::SUCCESS)
        }
        Command::Check {
            root,
            base,
            format,
            strict,
        } => atlas::check_cmd(&root, base.as_deref(), format, strict),
        Command::Init {
            root,
            owner,
            product,
            no_github,
        } => atlas::init_cmd(&root, owner, product, no_github),
        Command::Atlas { command } => match command {
            AtlasCmd::Build { root, check } => atlas::build(&root, check),
            AtlasCmd::Bundle { root } => atlas::bundle_cmd(&root),
            AtlasCmd::Doc { root } => atlas::doc_cmd(&root),
            AtlasCmd::Query { question, root } => {
                use rosetta_serve::query::Ask;
                let ask = match question {
                    QueryCmd::Part { part } => Ask::Part(part),
                    QueryCmd::Hosting { part } => Ask::Hosting(part),
                    QueryCmd::Callers { part } => Ask::Callers(part),
                    QueryCmd::Calls { part } => Ask::Calls(part),
                    QueryCmd::Blast { part, down, hops } => Ask::Blast { part, down, hops },
                    QueryCmd::Owner { part } => Ask::Owner(part),
                    QueryCmd::Owns { team } => Ask::Owns(team),
                    QueryCmd::Flow { subject } => Ask::Flow(subject),
                    QueryCmd::Externals { data } => Ask::Externals { data },
                    QueryCmd::Search { text } => Ask::Search(text),
                    QueryCmd::Tours => Ask::Tours,
                };
                let b = atlas::make_bundle(&root, false, false)?;
                match rosetta_serve::query::Atlas::new(&b).answer(&ask) {
                    Ok(v) => {
                        println!("{}", serde_json::to_string_pretty(&v)?);
                        Ok(ExitCode::SUCCESS)
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        Ok(ExitCode::from(1))
                    }
                }
            }
            AtlasCmd::Serve {
                root,
                port,
                host,
                open,
            } => atlas::serve_cmd(&root, host, port, open),
            AtlasCmd::Layout {
                root,
                projection,
                fresh,
            } => atlas::layout_cmd(&root, projection.map(Into::into), fresh),
            AtlasCmd::Diff {
                range,
                root,
                format,
                images,
            } => atlas::diff_cmd(&root, &range, format, images.as_deref()),
            AtlasCmd::Export {
                root,
                format,
                out,
                projection,
                pose,
                dark,
                edges,
                redact,
            } => atlas::export_cmd(
                &root,
                &atlas::ExportArgs {
                    format,
                    out,
                    projection: projection.into(),
                    pose,
                    dark,
                    edges,
                    redact,
                },
            ),
            AtlasCmd::Why {
                target,
                text,
                domain,
                by,
                root,
            } => atlas::why_cmd(&root, &target, &text, domain, by),
            AtlasCmd::Accept { targets, all, root } => atlas::accept_cmd(&root, &targets, all),
            AtlasCmd::Reviewed { targets, root } => atlas::reviewed_cmd(&root, &targets),
            AtlasCmd::Propose {
                title,
                dry_run,
                root,
            } => atlas::propose_cmd(&root, title, dry_run),
        },
    }
}

fn load_study(p: &Path) -> Result<rosetta_serve::study::StudyFile> {
    let text = std::fs::read_to_string(p)?;
    toml::from_str(&text).map_err(|e| anyhow::anyhow!("{}: {e}", p.display()))
}

fn study_cmd(c: StudyCmd) -> Result<ExitCode> {
    use rosetta_serve::study;
    match c {
        StudyCmd::Plan {
            study: f,
            fixture,
            participant,
        } => {
            let s = load_study(&f)?;
            let p = study::plan(&s, &fixture, participant).map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("{}", serde_json::to_string_pretty(&p)?);
            Ok(ExitCode::SUCCESS)
        }
        StudyCmd::Run {
            study: f,
            fixture,
            participant,
            results,
            port,
            open,
        } => {
            let s = load_study(&f)?;
            let p = study::plan(&s, &fixture, participant).map_err(|e| anyhow::anyhow!("{e}"))?;
            let fx = s
                .fixtures
                .iter()
                .find(|x| x.id == fixture)
                .expect("planned");
            let root = f.parent().unwrap_or(Path::new(".")).join(&fx.path);
            atlas::serve_with(
                &root,
                "127.0.0.1".parse().expect("ip"),
                port,
                open,
                Some(serde_json::to_string(&p)?),
                Some(results),
            )
        }
        StudyCmd::Keys { study: f } => {
            let s = load_study(&f)?;
            let mut out = serde_json::Map::new();
            for fx in &s.fixtures {
                let root = f.parent().unwrap_or(Path::new(".")).join(&fx.path);
                let b = atlas::make_bundle(&root, false, false)?;
                let a = rosetta_serve::query::Atlas::new(&b);
                let mut keys = serde_json::Map::new();
                for t in &fx.tasks {
                    let ask =
                        ask_of(&t.query).map_err(|e| anyhow::anyhow!("{}/{}: {e}", fx.id, t.id))?;
                    let v = a
                        .answer(&ask)
                        .map_err(|e| anyhow::anyhow!("{}/{}: {e}", fx.id, t.id))?;
                    keys.insert(
                        t.id.clone(),
                        serde_json::json!({"question": t.question, "expect": t.expect, "key": v}),
                    );
                }
                out.insert(fx.id.clone(), serde_json::Value::Object(keys));
            }
            println!("{}", serde_json::to_string_pretty(&out)?);
            Ok(ExitCode::SUCCESS)
        }
        StudyCmd::Score { study: f, results } => {
            let s = load_study(&f)?;
            let mut answers = Vec::new();
            for r in results {
                for line in std::fs::read_to_string(&r)?
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                {
                    answers.push(serde_json::from_str::<study::Answer>(line)?);
                }
            }
            print!("{}", study::report(&s, &answers));
            Ok(ExitCode::SUCCESS)
        }
    }
}

/// A study task's query, as `rosetta atlas query` arguments.
fn ask_of(q: &[String]) -> std::result::Result<rosetta_serve::query::Ask, String> {
    use rosetta_serve::query::Ask;
    let arg = |i: usize| {
        q.get(i)
            .cloned()
            .ok_or_else(|| format!("`{}` needs an argument", q[0]))
    };
    Ok(match q.first().map(String::as_str) {
        Some("part") => Ask::Part(arg(1)?),
        Some("hosting") => Ask::Hosting(arg(1)?),
        Some("callers") => Ask::Callers(arg(1)?),
        Some("calls") => Ask::Calls(arg(1)?),
        Some("blast") => Ask::Blast {
            part: arg(1)?,
            down: q.iter().any(|x| x == "--down"),
            hops: 3,
        },
        Some("owner") => Ask::Owner(arg(1)?),
        Some("owns") => Ask::Owns(arg(1)?),
        Some("flow") => Ask::Flow(arg(1)?),
        Some("externals") => Ask::Externals {
            data: q.iter().any(|x| x == "--data"),
        },
        Some("search") => Ask::Search(arg(1)?),
        other => return Err(format!("unknown query {other:?}")),
    })
}
