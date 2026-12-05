//! `rosetta atlas …`, `rosetta check` and `rosetta init`: change control (E4).

use anyhow::{Context, Result, bail};
use rosetta_check::diff::{Atlas, MapDiff, diff, notes};
use rosetta_check::rules::{self, Generated, Input};
use rosetta_check::shape::{LOCK_FILE, Shape};
use rosetta_ir::{Diagnostic, Family, Graph};
use rosetta_overlay::Overlay;
use rosetta_overlay::edit::OverlayEdit;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

/// Environment variables that mark a coding agent at the keyboard. Agents
/// may propose, never accept (D7).
const AGENT_VARS: &[&str] = &[
    "ROSETTA_AGENT",
    "CLAUDECODE",
    "CODEX_SANDBOX",
    "GEMINI_CLI",
    "CURSOR_AGENT",
];

pub fn is_agent() -> bool {
    AGENT_VARS
        .iter()
        .any(|v| std::env::var(v).is_ok_and(|x| !x.is_empty() && x != "0"))
}

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Format {
    Text,
    Json,
    Markdown,
}

fn overlay_dir(root: &Path) -> PathBuf {
    root.join(".rosetta")
}

fn load_overlay(root: &Path) -> Option<Result<Overlay, Vec<Diagnostic>>> {
    let dir = overlay_dir(root);
    dir.join("atlas.toml")
        .is_file()
        .then(|| rosetta_overlay::load(&dir))
}

fn extract(root: &Path) -> Result<Graph> {
    Ok(rosetta_extract::extract_repo(root, None, &[])?.graph)
}

pub use rosetta_serve::assemble::{LAYOUT_LOCK, layout_options, read_layout_lock};

/// Generated outputs besides the lock, with their expected content.
fn outputs(root: &Path, overlay: Option<&Overlay>, g: &Graph) -> Vec<Generated> {
    let mut out = Vec::new();
    if overlay.is_some() {
        let o = layout_options(overlay);
        let l = rosetta_layout::logical(g, &o, read_layout_lock(root).as_ref());
        out.push(Generated {
            path: overlay_dir(root).join(LAYOUT_LOCK),
            expected: rosetta_layout::LayoutLock::of(&l).to_toml(),
        });
    }
    if let Some(o) = overlay
        && let Some(dir) = o.atlas.value.outputs.tours.as_deref()
    {
        for t in &o.tours {
            let steps: Vec<rosetta_render::tours::Step> = t
                .value
                .steps
                .iter()
                .map(|s| rosetta_render::tours::Step {
                    target: s.target.get_ref(),
                    title: s.title.as_deref(),
                    text: &s.text,
                })
                .collect();
            out.push(Generated {
                path: root.join(dir).join(format!("{}.md", t.value.id.get_ref())),
                expected: rosetta_render::tours::markdown(
                    &t.value.title,
                    t.value.description.as_deref(),
                    &steps,
                    g,
                ),
            });
        }
    }
    if let Some(o) = overlay
        && let Some(path) = o.atlas.value.outputs.atlas.as_deref()
    {
        out.push(Generated {
            path: root.join(path),
            expected: atlas_doc(root, g),
        });
    }
    if let Some(o) = overlay
        && let Some(path) = o.atlas.value.outputs.glossary.as_deref()
    {
        let terms: Vec<rosetta_render::glossary::Term> = o
            .glossary
            .iter()
            .flat_map(|g| g.value.terms.iter())
            .map(|t| rosetta_render::glossary::Term {
                term: t.term.get_ref(),
                definition: &t.definition,
                aliases: &t.aliases,
                avoid: &t.avoid,
                refs: t.refs.iter().map(|r| r.get_ref().as_str()).collect(),
                accepted: t.status == rosetta_overlay::schema::Status::Accepted,
            })
            .collect();
        out.push(Generated {
            path: root.join(path),
            expected: rosetta_render::glossary::markdown(&o.atlas.value.product.name, &terms, g),
        });
    }
    if let Some(p) = overlay.and_then(|o| o.atlas.value.outputs.mermaid.as_deref()) {
        out.push(Generated {
            path: root.join(p),
            expected: rosetta_render::mermaid(g),
        });
    }
    out
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stderr(Stdio::piped())
        .output()
        .context("running git")?;
    if !o.status.success() {
        bail!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim_end().to_string())
}

/// The git top level and `root`'s path inside it (`""` or `dir/`).
fn git_place(root: &Path) -> Result<(PathBuf, String)> {
    let top = git(root, &["rev-parse", "--show-toplevel"])?;
    let prefix = git(root, &["rev-parse", "--show-prefix"])?;
    Ok((PathBuf::from(top), prefix))
}

/// A checkout of `root` at `rev`, in a temporary directory named like
/// `root` (so a product named after its directory keeps its name).
fn snapshot(root: &Path, rev: &str) -> Result<(tempfile::TempDir, PathBuf)> {
    let (top, prefix) = git_place(root)?;
    let tree = if prefix.is_empty() {
        rev.to_string()
    } else {
        format!("{rev}:{}", prefix.trim_end_matches('/'))
    };
    let tmp = tempfile::tempdir()?;
    let name = root
        .canonicalize()?
        .file_name()
        .map(|f| f.to_os_string())
        .unwrap_or_else(|| "repo".into());
    let dest = tmp.path().join(name);
    std::fs::create_dir_all(&dest)?;
    let mut archive = Command::new("git")
        .arg("-C")
        .arg(&top)
        .args(["archive", "--format=tar", &tree])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("running git archive")?;
    let tar = Command::new("tar")
        .arg("-x")
        .arg("-C")
        .arg(&dest)
        .stdin(archive.stdout.take().expect("piped"))
        .status()
        .context("running tar")?;
    let out = archive.wait_with_output()?;
    if !out.status.success() || !tar.success() {
        bail!(
            "cannot read `{rev}`: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok((tmp, dest))
}

/// The atlas of `root`, as it is (`None`) or at a git revision.
fn atlas_at(root: &Path, rev: Option<&str>) -> Result<Atlas> {
    let (_tmp, at) = match rev {
        Some(r) => {
            let (t, p) = snapshot(root, r)?;
            (Some(t), p)
        }
        None => (None, root.to_path_buf()),
    };
    let g = extract(&at)?;
    let notes = match load_overlay(&at) {
        Some(Ok(o)) => notes(&o),
        _ => Default::default(),
    };
    Ok(Atlas {
        shape: Shape::of(&g),
        notes,
    })
}

// ── rosetta atlas build ─────────────────────────────────────────────────────

pub fn build(root: &Path, check_only: bool) -> Result<ExitCode> {
    let dir = overlay_dir(root);
    let overlay = match load_overlay(root) {
        None => bail!("no atlas in {}; run `rosetta init`", root.display()),
        Some(Err(diags)) => return Ok(crate::report(&diags)),
        Some(Ok(o)) => o,
    };
    let mut g = extract(root)?;
    let r = rosetta_overlay::relink::relink(&dir, &overlay, &g, !check_only)?;
    for x in &r.relinked {
        eprintln!("relinked {} -> {} ({})", x.from, x.to, x.how);
    }
    for o in &r.orphans {
        eprintln!("{}", o.at);
    }
    // Renames rewrote the overlay, which steers domains: build again.
    let overlay = if !r.relinked.is_empty() && !check_only {
        g = extract(root)?;
        rosetta_overlay::load(&dir).map_err(|d| {
            anyhow::anyhow!(
                "{}",
                d.iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("\n")
            )
        })?
    } else {
        overlay
    };
    let shape = Shape::of(&g);
    for w in &rosetta_layout::logical(
        &g,
        &layout_options(Some(&overlay)),
        read_layout_lock(root).as_ref(),
    )
    .warnings
    {
        eprintln!("layout: {w}");
    }
    let mut files = vec![Generated {
        path: dir.join(LOCK_FILE),
        expected: shape.to_lock(),
    }];
    files.extend(outputs(root, Some(&overlay), &g));
    let mut stale = 0;
    for f in &files {
        let same = std::fs::read_to_string(&f.path).is_ok_and(|t| t == f.expected);
        if same {
            continue;
        }
        if check_only {
            eprintln!("{}: differs from a fresh build", f.path.display());
            stale += 1;
        } else {
            if let Some(d) = f.path.parent() {
                std::fs::create_dir_all(d)?;
            }
            std::fs::write(&f.path, &f.expected)?;
            eprintln!("wrote {}", f.path.display());
        }
    }
    println!("{}", shape.digest());
    Ok(if stale > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

// ── rosetta atlas diff ──────────────────────────────────────────────────────

/// `BASE..HEAD`, `BASE..` or `BASE` (both against the working tree).
pub fn diff_cmd(
    root: &Path,
    range: &str,
    format: Format,
    images: Option<&Path>,
) -> Result<ExitCode> {
    let (base, head) = match range.split_once("..") {
        Some((b, h)) => (b, (!h.is_empty()).then_some(h)),
        None => (range, None),
    };
    let base_atlas = atlas_at(root, Some(if base.is_empty() { "HEAD" } else { base }))?;
    let head_atlas = atlas_at(root, head)?;
    let d = diff(&base_atlas, &head_atlas);
    print_diff(&d, format)?;
    // Images only when the shape changed: notes alone change no picture.
    if let Some(dir) = images.filter(|_| d.shape_changed()) {
        let base = if base.is_empty() { "HEAD" } else { base };
        diff_images(root, base, head, &d, dir)?;
    }
    Ok(ExitCode::SUCCESS)
}

fn print_diff(d: &MapDiff, format: Format) -> Result<()> {
    match format {
        Format::Text => print!("{d}"),
        Format::Json => println!("{}", serde_json::to_string_pretty(d)?),
        Format::Markdown => print!("{}", d.to_markdown()),
    }
    Ok(())
}

// ── rosetta check ───────────────────────────────────────────────────────────

pub fn check_cmd(
    root: &Path,
    base: Option<&str>,
    format: Format,
    strict: bool,
) -> Result<ExitCode> {
    let dir = overlay_dir(root);
    let g = extract(root)?;
    let loaded = load_overlay(root);
    let overlay = loaded
        .as_ref()
        .map(|r| r.as_ref().map_err(|d| d.as_slice()));
    let lock = std::fs::read_to_string(dir.join(LOCK_FILE)).ok();
    let reference = match base {
        Some(rev) => {
            let (_, prefix) = git_place(root)?;
            let spec = format!("{rev}:{prefix}.rosetta/{LOCK_FILE}");
            match git(root, &["show", &spec]) {
                Ok(text) => Some(
                    Shape::from_lock(Path::new(&spec), &(text + "\n"))
                        .map_err(|d| anyhow::anyhow!("{d}"))?,
                ),
                // No lock at the base: this PR adopts the atlas.
                Err(_) => None,
            }
        }
        None => None,
    };
    let mut outs = outputs(root, loaded.as_ref().and_then(|r| r.as_ref().ok()), &g);
    // While the shape itself is out of date the shape rules already say
    // "rebuild"; the layout lock follows the shape, so say it once.
    if lock.as_deref() != Some(Shape::of(&g).to_lock().as_str()) {
        outs.retain(|o| !o.path.ends_with(LAYOUT_LOCK));
    }
    let reviewed = rosetta_overlay::relink::read_reviewed(&dir);
    let today = crate::today();
    let findings = rules::check(&Input {
        dir: &dir,
        graph: &g,
        overlay,
        lock: lock.as_deref(),
        reference,
        outputs: &outs,
        reviewed: &reviewed,
        today: &today,
    });
    let shown = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let rel_root = if root.is_absolute() {
        shown.as_path()
    } else {
        root
    };
    match format {
        Format::Text => {
            eprint!("{}", rules::to_text(&findings, rel_root));
            let errors = findings
                .iter()
                .filter(|f| f.severity == rosetta_overlay::schema::Severity::Error)
                .count();
            eprintln!(
                "{}: {errors} error(s), {} warning(s)",
                if rules::failed(&findings) {
                    "check failed"
                } else {
                    "check passed"
                },
                findings.len() - errors
            );
        }
        Format::Json => print!("{}", rules::to_json(&findings, rel_root)),
        Format::Markdown => print!("{}", rules::to_markdown(&findings, rel_root)),
    }
    let failed = rules::failed(&findings) || (strict && !findings.is_empty());
    Ok(if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

// ── whys, acceptance, review ────────────────────────────────────────────────

pub fn why_cmd(
    root: &Path,
    target: &str,
    text: &str,
    domain: Option<String>,
    by: Option<String>,
) -> Result<ExitCode> {
    let dir = overlay_dir(root);
    if !dir.join("atlas.toml").is_file() {
        bail!("no atlas in {}; run `rosetta init`", root.display());
    }
    let mut edit = OverlayEdit::open(&dir);
    let domain = match domain {
        Some(d) => d,
        None => match edit.domain_of(target)? {
            Some(d) => d,
            None => {
                let g = extract(root)?;
                let id = rosetta_ir::Id::parse(target)?;
                g.node(&id)
                    .and_then(|n| n.domain.clone())
                    .with_context(|| format!("`{target}` is not a part of this product"))?
            }
        },
    };
    let agent = is_agent();
    edit.add_why(
        &domain,
        target,
        text,
        &by.unwrap_or_else(|| if agent { "agent".into() } else { crate::who() }),
        &crate::today(),
        agent,
    )?;
    for p in edit.save_checked()? {
        eprintln!("wrote {}", p.display());
    }
    if agent {
        eprintln!("written as proposed: a person accepts it in review (`rosetta atlas accept`)");
    }
    Ok(ExitCode::SUCCESS)
}

pub fn accept_cmd(root: &Path, targets: &[String], all: bool) -> Result<ExitCode> {
    if is_agent() {
        bail!(
            "agents cannot accept atlas content; a person runs `rosetta atlas accept` while reviewing the PR"
        );
    }
    if targets.is_empty() && !all {
        bail!("name the parts whose proposed content to accept, or pass --all");
    }
    let mut edit = OverlayEdit::open(overlay_dir(root));
    let n = edit.accept(targets, &crate::who())?;
    for p in edit.save_checked()? {
        eprintln!("wrote {}", p.display());
    }
    eprintln!("accepted {n} item{}", if n == 1 { "" } else { "s" });
    Ok(ExitCode::SUCCESS)
}

pub fn reviewed_cmd(root: &Path, targets: &[String]) -> Result<ExitCode> {
    let mut edit = OverlayEdit::open(overlay_dir(root));
    let today = crate::today();
    let mut n = 0;
    for t in targets {
        n += edit.mark_reviewed(t, &today)?;
    }
    for p in edit.save_checked()? {
        eprintln!("wrote {}", p.display());
    }
    eprintln!(
        "marked {n} reason{} reviewed; run `rosetta atlas build` to record what they describe",
        if n == 1 { "" } else { "s" }
    );
    Ok(ExitCode::SUCCESS)
}

// ── rosetta atlas propose ───────────────────────────────────────────────────

pub fn propose_cmd(root: &Path, title: Option<String>, dry_run: bool) -> Result<ExitCode> {
    let (top, prefix) = git_place(root)?;
    let path = format!("{prefix}.rosetta");
    let status = git(&top, &["status", "--porcelain", "--", &path])?;
    if status.trim().is_empty() {
        bail!("nothing to propose: no changes under {path}");
    }
    let base = git(&top, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    let stamp = crate::today().replace('-', "");
    let short = git(&top, &["rev-parse", "--short", "HEAD"])?;
    let branch = format!("rosetta/proposal-{stamp}-{short}");
    let agent = is_agent();
    let title = title.unwrap_or_else(|| "Atlas: proposed changes".into());
    let d = diff(&atlas_at(root, Some("HEAD"))?, &atlas_at(root, None)?);
    let body = format!(
        "{}\n\n{}\n\n{}",
        if agent {
            "Proposed by an agent. Agent-written content stays `proposed` until a person reviews it, runs `rosetta atlas accept`, and approves this PR."
        } else {
            "Atlas changes for review."
        },
        d.to_markdown(),
        "Only a merged, human-approved PR changes the map (D2, D7)."
    );
    if dry_run {
        println!("branch: {branch} (from {base})\ntitle: {title}\n\n{body}");
        println!("changes:\n{status}");
        return Ok(ExitCode::SUCCESS);
    }
    git(&top, &["switch", "-c", &branch])?;
    git(&top, &["add", "--", &path])?;
    git(&top, &["commit", "-m", &title, "--", &path])?;
    git(&top, &["push", "-u", "origin", &branch])?;
    let pr = Command::new("gh")
        .current_dir(&top)
        .args([
            "pr", "create", "--base", &base, "--title", &title, "--body", &body,
        ])
        .status()
        .context("running gh (install the GitHub CLI, or open the PR by hand)")?;
    if !pr.success() {
        bail!("gh pr create failed; branch {branch} is pushed, open the PR by hand");
    }
    Ok(ExitCode::SUCCESS)
}

// ── rosetta init ────────────────────────────────────────────────────────────

const PR_WORKFLOW: &str = include_str!("../templates/rosetta.yml");
const DRIFT_WORKFLOW: &str = include_str!("../templates/rosetta-drift.yml");
const GOVERNANCE: &str = include_str!("../templates/GOVERNANCE.md");
const BEGIN: &str =
    "# rosetta:begin (managed by `rosetta init`; edit owners freely, keep the markers)";
const END: &str = "# rosetta:end";

/// `@owner` from the `origin` remote, for GitHub.
fn owner_from_remote(root: &Path) -> Option<String> {
    let url = git(root, &["remote", "get-url", "origin"]).ok()?;
    let rest = url
        .strip_prefix("git@github.com:")
        .or_else(|| url.split_once("github.com/").map(|(_, r)| r))?;
    let owner = rest.split('/').next()?;
    (!owner.is_empty()).then(|| format!("@{owner}"))
}

fn codeowners_block(prefix: &str, owner: &str, domains: &[String]) -> String {
    let mut b = format!("{BEGIN}\n/{prefix}.rosetta/ {owner}\n");
    for d in domains {
        b.push_str(&format!("/{prefix}.rosetta/domains/{d}.toml {owner}\n"));
    }
    b.push_str(END);
    b.push('\n');
    b
}

/// Replace the managed block in `existing`, keeping owners already set
/// for domain files.
fn merge_codeowners(existing: &str, block: &str) -> String {
    let (before, after) = match (existing.find(BEGIN), existing.find(END)) {
        (Some(b), Some(e)) if e > b => {
            let old = &existing[b..e];
            // Keep owners people edited in the old block.
            let kept: std::collections::BTreeMap<&str, &str> = old
                .lines()
                .filter(|l| !l.starts_with('#'))
                .filter_map(|l| l.split_once(' '))
                .collect();
            let block: String = block
                .lines()
                .map(|l| match l.split_once(' ') {
                    Some((path, _)) if !l.starts_with('#') && kept.contains_key(path) => {
                        format!("{path} {}\n", kept[path])
                    }
                    _ => format!("{l}\n"),
                })
                .collect();
            let rest = &existing[e + END.len()..];
            return format!(
                "{}{}{}",
                &existing[..b],
                block,
                rest.strip_prefix('\n').unwrap_or(rest)
            );
        }
        _ => (existing, ""),
    };
    let sep = if before.is_empty() || before.ends_with("\n\n") {
        ""
    } else if before.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    format!("{before}{sep}{block}{after}")
}

pub fn init_cmd(
    root: &Path,
    owner: Option<String>,
    product: Option<String>,
    no_github: bool,
) -> Result<ExitCode> {
    let dir = overlay_dir(root);
    let product = product.unwrap_or_else(|| {
        root.canonicalize()
            .ok()
            .and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_string()))
            .unwrap_or_else(|| "product".into())
    });
    let mut edit = OverlayEdit::open(&dir);
    let fresh = edit.ensure_atlas(&product)?;
    edit.save_checked()?;

    // A repo with robot descriptions is a robot; it is software too when
    // the software profile finds a product in it.
    let has_urdf = rosetta_extract::RepoFiles::scan(root, &[])
        .is_ok_and(|f| f.ending(".urdf").next().is_some());
    if fresh && has_urdf {
        let software = rosetta_check::rules::empty_map(&extract(root)?).is_none();
        let mut edit = OverlayEdit::open(&dir);
        edit.ensure_profiles(if software {
            &["software", "robot"]
        } else {
            &["robot"]
        })?;
        edit.save_checked()?;
    }

    // Seed a domain file per domain, so each can have its own owner.
    let g = extract(root)?;
    let mut edit = OverlayEdit::open(&dir);
    for n in &g.nodes {
        let fam = n.id.family();
        // Software lists what runs and what it relies on; any other
        // profile lists its roots (what is inside them follows).
        let listed = if n.kind.profile() == "software" {
            matches!(fam, Family::Svc | Family::Store | Family::Ext)
        } else {
            n.parent.is_none()
        };
        if !listed || n.stub || n.layer.is_some() {
            continue;
        }
        let Some(d) = &n.domain else { continue };
        if edit.domain_of(n.id.as_str())?.is_none() {
            edit.add_member(d, n.id.as_str())?;
        }
    }
    for p in edit.save_checked()? {
        eprintln!("wrote {}", p.display());
    }
    let mut domains: Vec<String> = std::fs::read_dir(dir.join("domains"))
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    e.path()
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                })
                .collect()
        })
        .unwrap_or_default();
    domains.sort();

    let guide = dir.join("GOVERNANCE.md");
    if !guide.exists() {
        std::fs::write(&guide, GOVERNANCE)?;
        eprintln!("wrote {}", guide.display());
    }

    if !no_github {
        let (top, prefix) = git_place(root).unwrap_or_else(|_| (root.to_path_buf(), String::new()));
        let owner = owner
            .or_else(|| owner_from_remote(root))
            .unwrap_or_else(|| {
                eprintln!(
                    "warning: no --owner and no GitHub remote; CODEOWNERS uses @OWNER, replace it"
                );
                "@OWNER".into()
            });
        let co = top.join(".github/CODEOWNERS");
        let existing = std::fs::read_to_string(&co).unwrap_or_default();
        let merged = merge_codeowners(&existing, &codeowners_block(&prefix, &owner, &domains));
        if merged != existing {
            std::fs::create_dir_all(co.parent().expect("has parent"))?;
            std::fs::write(&co, merged)?;
            eprintln!("wrote {}", co.display());
        }
        let root_input = if prefix.is_empty() {
            ".".to_string()
        } else {
            prefix.trim_end_matches('/').to_string()
        };
        for (name, text) in [
            ("rosetta.yml", PR_WORKFLOW),
            ("rosetta-drift.yml", DRIFT_WORKFLOW),
        ] {
            let p = top.join(".github/workflows").join(name);
            if !p.exists() {
                std::fs::create_dir_all(p.parent().expect("has parent"))?;
                std::fs::write(&p, text.replace("{{root}}", &root_input))?;
                eprintln!("wrote {}", p.display());
            }
        }
    }

    let code = build(root, false)?;
    if let Some(why) = rules::empty_map(&g) {
        eprintln!("warning: {why}.");
    }
    eprintln!(
        "atlas ready. Commit .rosetta/ (and .github/), then follow {} to make `rosetta check` required.",
        guide.display()
    );
    Ok(code)
}

// ── rosetta atlas layout ────────────────────────────────────────────────────

/// Print the map's coordinates as JSON: both projections, or one.
pub fn layout_cmd(
    root: &Path,
    projection: Option<rosetta_layout::Projection>,
    fresh: bool,
) -> Result<ExitCode> {
    let overlay = match load_overlay(root) {
        Some(Err(diags)) => return Ok(crate::report(&diags)),
        Some(Ok(o)) => Some(o),
        None => None,
    };
    let g = extract(root)?;
    let o = layout_options(overlay.as_ref());
    let lock = if fresh { None } else { read_layout_lock(root) };
    let logical = || rosetta_layout::logical(&g, &o, lock.as_ref());
    let json = match projection {
        None => serde_json::to_string(&rosetta_layout::Layouts {
            logical: logical(),
            deployment: rosetta_layout::deployment(&g, &o),
            body: rosetta_layout::body(&g, &o),
            poses: rosetta_layout::poses(&g, &o),
        })?,
        Some(rosetta_layout::Projection::Logical) => logical().to_json(),
        Some(rosetta_layout::Projection::Deployment) => {
            rosetta_layout::deployment(&g, &o).to_json()
        }
        Some(rosetta_layout::Projection::Body) => match rosetta_layout::body(&g, &o) {
            Some(l) => l.to_json(),
            None => {
                bail!("this product has no body projection: no selected profile gives positions")
            }
        },
    };
    println!("{json}");
    Ok(ExitCode::SUCCESS)
}

// ── the viewer's bundle ─────────────────────────────────────────────────────

/// Everything the viewer draws, built from `root` as it is now. With
/// `source`, it carries the repo's absolute path for open-in-editor links
/// (a local server only; exports never do).
pub fn make_bundle(root: &Path, source: bool, redact: bool) -> Result<rosetta_serve::Bundle> {
    let g = extract(root)?;
    let today = crate::today();
    let editor = editor();
    rosetta_serve::assemble::assemble(
        root,
        g,
        &rosetta_serve::assemble::Options {
            source: source.then_some(editor.as_str()),
            redact,
            today: &today,
        },
    )
    .map_err(|d| {
        anyhow::anyhow!(
            "{}",
            d.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        )
    })
}

/// The open-in-editor link template.
fn editor() -> String {
    std::env::var("ROSETTA_EDITOR").unwrap_or_else(|_| "vscode://file/{path}:{line}".to_string())
}

/// `rosetta atlas bundle`: print the viewer's bundle as JSON.
pub fn bundle_cmd(root: &Path) -> Result<ExitCode> {
    println!("{}", make_bundle(root, false, false)?.to_json());
    Ok(ExitCode::SUCCESS)
}

/// ATLAS.md for `root`'s graph. Built with a fixed date: the document
/// shows no staleness, so it never changes with the calendar.
fn atlas_doc(root: &Path, g: &Graph) -> String {
    match rosetta_serve::assemble::assemble(
        root,
        g.clone(),
        &rosetta_serve::assemble::Options {
            source: None,
            redact: false,
            today: "2000-01-01",
        },
    ) {
        Ok(b) => rosetta_render::atlas_md::markdown(&b),
        Err(d) => d
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

/// `rosetta atlas doc`: print ATLAS.md.
pub fn doc_cmd(root: &Path) -> Result<ExitCode> {
    let g = extract(root)?;
    print!("{}", atlas_doc(root, &g));
    Ok(ExitCode::SUCCESS)
}

// ── rosetta atlas export ────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum ExportFormat {
    /// One HTML file with the 2D Map and the Outline; opens offline.
    Html,
    Svg,
    Png,
}

pub struct ExportArgs {
    pub format: ExportFormat,
    pub out: Option<PathBuf>,
    pub projection: rosetta_layout::Projection,
    pub pose: Option<String>,
    pub dark: bool,
    pub edges: bool,
    pub redact: bool,
}

/// `rosetta atlas export`: the map as one HTML file, an SVG or a PNG.
pub fn export_cmd(root: &Path, a: &ExportArgs) -> Result<ExitCode> {
    let b = make_bundle(root, false, a.redact)?;
    let ext = match a.format {
        ExportFormat::Html => "html",
        ExportFormat::Svg => "svg",
        ExportFormat::Png => "png",
    };
    let out = a
        .out
        .clone()
        .unwrap_or_else(|| PathBuf::from(format!("atlas.{ext}")));
    let bytes = match a.format {
        ExportFormat::Html => {
            let mut b = b;
            b.view.projection = a.projection;
            rosetta_render::html::export(&b.to_json(), &b.product.name).into_bytes()
        }
        ExportFormat::Svg | ExportFormat::Png => {
            let layout = match a.projection {
                rosetta_layout::Projection::Logical => &b.layouts.logical,
                rosetta_layout::Projection::Deployment => &b.layouts.deployment,
                rosetta_layout::Projection::Body => match (&b.layouts.body, &a.pose) {
                    (None, _) => bail!(
                        "this product has no body projection: no selected profile gives positions"
                    ),
                    (Some(l), None) => l,
                    // A pose by its name or its ID.
                    (Some(_), Some(want)) => {
                        let found = b.graph.variants.iter().find(|v| {
                            v.axis == "pose" && (v.name == *want || v.id.as_str() == want)
                        });
                        match found.and_then(|v| b.layouts.poses.get(v.id.as_str())) {
                            Some(l) => l,
                            None => {
                                let known: Vec<&str> = b
                                    .graph
                                    .variants
                                    .iter()
                                    .filter(|v| v.axis == "pose")
                                    .map(|v| v.name.as_str())
                                    .collect();
                                bail!("no pose `{want}`; this product has: {}", known.join(", "))
                            }
                        }
                    }
                },
            };
            let svg = rosetta_render::svg::map_svg(
                layout,
                &b.graph,
                &rosetta_render::svg::Options {
                    theme: if a.dark {
                        rosetta_render::svg::Theme::Dark
                    } else {
                        rosetta_render::svg::Theme::Light
                    },
                    title: Some(b.product.name.clone()),
                    edges: a.edges,
                    ..Default::default()
                },
            );
            if a.format == ExportFormat::Svg {
                svg.into_bytes()
            } else {
                rosetta_render::svg::to_png(&svg).map_err(|e| anyhow::anyhow!("{e}"))?
            }
        }
    };
    if out.as_os_str() == "-" {
        use std::io::Write;
        std::io::stdout().write_all(&bytes)?;
    } else {
        if let Some(d) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(&out, bytes)?;
        eprintln!("wrote {}", out.display());
    }
    Ok(ExitCode::SUCCESS)
}

/// Graph and logical layout of `root` as it is, or at a revision.
fn map_at(root: &Path, rev: Option<&str>) -> Result<(Graph, rosetta_layout::Layout)> {
    let (_tmp, at) = match rev {
        Some(r) => {
            let (t, p) = snapshot(root, r)?;
            (Some(t), p)
        }
        None => (None, root.to_path_buf()),
    };
    let g = extract(&at)?;
    let overlay = match load_overlay(&at) {
        Some(Ok(o)) => Some(o),
        _ => None,
    };
    let l = rosetta_layout::logical(
        &g,
        &layout_options(overlay.as_ref()),
        read_layout_lock(&at).as_ref(),
    );
    Ok((g, l))
}

/// Before and after images of a change (E4.4): `before.{svg,png}` with
/// removed and changed parts marked, `after.{svg,png}` with added and
/// changed parts marked.
fn diff_images(root: &Path, base: &str, head: Option<&str>, d: &MapDiff, dir: &Path) -> Result<()> {
    use rosetta_check::diff::Op;
    use rosetta_render::svg::{Mark, Options, map_svg, to_png};
    let mut before = std::collections::BTreeMap::new();
    let mut after = std::collections::BTreeMap::new();
    for c in &d.parts {
        match c.op {
            Op::Added => {
                after.insert(c.id.clone(), Mark::Added);
            }
            Op::Removed => {
                before.insert(c.id.clone(), Mark::Removed);
            }
            Op::Renamed => {
                before.insert(c.id.clone(), Mark::Changed);
                if let Some(now) = c.text.strip_prefix("now ") {
                    after.insert(now.to_string(), Mark::Changed);
                }
            }
            _ => {
                before.insert(c.id.clone(), Mark::Changed);
                after.insert(c.id.clone(), Mark::Changed);
            }
        }
    }
    for c in &d.hosting {
        before.entry(c.id.clone()).or_insert(Mark::Changed);
        after.entry(c.id.clone()).or_insert(Mark::Changed);
    }
    for c in &d.edges {
        let mut ends = c.id.split(' ');
        let (Some(from), _, Some(to)) = (ends.next(), ends.next(), ends.next()) else {
            continue;
        };
        for id in [from, to] {
            if c.op != Op::Added {
                before.entry(id.to_string()).or_insert(Mark::Changed);
            }
            if c.op != Op::Removed {
                after.entry(id.to_string()).or_insert(Mark::Changed);
            }
        }
    }
    std::fs::create_dir_all(dir)?;
    for (name, rev, marks) in [("before", Some(base), before), ("after", head, after)] {
        let (g, l) = map_at(root, rev)?;
        let svg = map_svg(
            &l,
            &g,
            &Options {
                marks,
                title: Some(format!(
                    "{} ({})",
                    if name == "before" { "Before" } else { "After" },
                    rev.unwrap_or("working tree")
                )),
                ..Default::default()
            },
        );
        std::fs::write(dir.join(format!("{name}.svg")), &svg)?;
        let png = to_png(&svg).map_err(|e| anyhow::anyhow!("{e}"))?;
        std::fs::write(dir.join(format!("{name}.png")), png)?;
    }
    eprintln!("wrote before and after images to {}", dir.display());
    Ok(())
}

// ── rosetta atlas serve ─────────────────────────────────────────────────────

/// `rosetta atlas serve`: the viewer on localhost, live as files change.
pub fn serve_cmd(root: &Path, host: std::net::IpAddr, port: u16, open: bool) -> Result<ExitCode> {
    serve_with(root, host, port, open, None, None)
}

/// Serve, optionally running a study plan whose answers go to `results`.
pub fn serve_with(
    root: &Path,
    host: std::net::IpAddr,
    port: u16,
    open: bool,
    study: Option<String>,
    results: Option<PathBuf>,
) -> Result<ExitCode> {
    if !host.is_loopback() {
        eprintln!(
            "warning: serving on {host}: anyone who can reach this machine can see the map and write to .rosetta/"
        );
    }
    let server = rosetta_serve::server::Server::new(rosetta_serve::server::Config {
        root: root.to_path_buf(),
        addr: std::net::SocketAddr::new(host, port),
        by: crate::who(),
        today: crate::today(),
        editor: editor(),
        study,
        results,
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    rt.block_on(rosetta_serve::server::run(server, |addr| {
        let url = format!(
            "http://{}/",
            if addr.ip().is_loopback() {
                format!("localhost:{}", addr.port())
            } else {
                addr.to_string()
            }
        );
        eprintln!(
            "Rosetta atlas of {} at {url}  (Ctrl-C to stop)",
            root.display()
        );
        if open {
            let _ = open_browser(&url);
        }
    }))
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(ExitCode::SUCCESS)
}

fn open_browser(url: &str) -> std::io::Result<()> {
    let (cmd, args): (&str, Vec<&str>) = if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else if cfg!(windows) {
        ("cmd", vec!["/C", "start", url])
    } else {
        ("xdg-open", vec![url])
    };
    Command::new(cmd).args(args).spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codeowners_block_is_replaced_and_keeps_edited_owners() {
        let block = codeowners_block("", "@acme", &["billing".into(), "shop".into()]);
        let first = merge_codeowners("* @everyone\n", &block);
        assert_eq!(
            first,
            format!(
                "* @everyone\n\n{BEGIN}\n/.rosetta/ @acme\n/.rosetta/domains/billing.toml @acme\n/.rosetta/domains/shop.toml @acme\n{END}\n"
            )
        );
        let edited = first.replace("billing.toml @acme", "billing.toml @acme/payments");
        let block = codeowners_block("", "@acme", &["billing".into(), "shop".into(), "x".into()]);
        let second = merge_codeowners(&edited, &block);
        assert!(second.contains("/.rosetta/domains/billing.toml @acme/payments\n"));
        assert!(second.contains("/.rosetta/domains/x.toml @acme\n"));
        assert_eq!(second.matches(BEGIN).count(), 1);
        assert_eq!(merge_codeowners(&second, &block), second);
    }
}
