//! Terraform and OpenTofu (E2.4).
//!
//! A **root module** is a directory of `.tf` files that no other module
//! calls. Each live root is an environment: `env:<provider>-<stage>`, where
//! the stage is the root's directory name and the region comes from the
//! provider block (resolving `var.region` from `*.tfvars` or the variable's
//! default; no other variable value is ever read).
//!
//! Parts come from resources, through the registry's resource kinds:
//! - A local module call becomes one part named after the call
//!   (`module "events_queue"` is `store:events-queue`). Its kind is the
//!   module's runtime if it has one (an ECS service with its load balancer is
//!   one `service`), else its store kind. Plumbing (IAM, security groups,
//!   certificates, log groups...) folds in and is listed in `members`.
//!   A module whose own resources are all plumbing contributes nothing
//!   itself; its nested module calls are visited the same way.
//! - A resource in a root becomes a part named by the cloud name its `name`
//!   (or `bucket`, `function_name`...) argument declares, with `${...}`
//!   placeholders removed, else by its Terraform label.
//! - A runtime's code path comes from a string argument that names a
//!   directory holding a code unit (`source_dir = "${path.root}/../fn"`).
//!
//! Not drawn, with an `inactive` warning:
//! - `count = 0` module calls and resources;
//! - roots that CI never applies (when CI applies any root), roots whose
//!   comments say they are not live, and roots with no backend and no CI.
//!
//! Delivery layer: `ext:terraform`, which deploys every part; its state
//! backend (`store:tf-state`), which it reads and writes; and vendors whose
//! provider is in the registry (`datadog`), which it calls.
//!
//! **Plan JSON (E2.15).** When a root holds `terraform show -json` output
//! (`tfplan.json`, `plan.json` or `*.tfplan.json`), it settles what the HCL
//! cannot: a module call or resource missing from the plan (its `count` or
//! `for_each` came to nothing) is not drawn, with an `inactive` warning, and
//! one with several instances becomes one part per instance
//! (`module.worker["eu"]` is `svc:worker-eu`). Only addresses are read: the
//! plan's values, which hold secrets, are discarded as it is parsed.
//!
//! Resource types the registry does not know are `first_seen` warnings.
//! Attribute values are never copied into output, apart from the region.

use crate::files::{join, parent};
use crate::registry::Registry;
use crate::unit::{literal_part, unit_at};
use crate::{At, Context, ExtractError, Extractor, Fragment, WarningCode, env_id, line_of};
use hcl::{Body, Expression, TemplateExpr};
use rosetta_ir::{EdgeKind, Id, Kind, Source};
use std::collections::{BTreeMap, BTreeSet};

pub struct Terraform;

const DELIVERY: &str = "delivery";

/// Providers that create nothing in the running system.
const UTILITY_PROVIDERS: &[&str] = &[
    "random",
    "archive",
    "null",
    "local",
    "tls",
    "time",
    "external",
    "http",
    "template",
    "terraform",
];

/// One parsed `.tf` file.
struct TfFile {
    rel: String,
    src: String,
    body: Body,
}

/// The `.tf` files of one directory.
struct Dir {
    files: Vec<TfFile>,
}

impl Dir {
    fn blocks<'a>(&'a self, ident: &'a str) -> impl Iterator<Item = (&'a TfFile, &'a hcl::Block)> {
        self.files.iter().flat_map(move |f| {
            f.body
                .blocks()
                .filter(move |b| b.identifier() == ident)
                .map(move |b| (f, b))
        })
    }
}

fn label(b: &hcl::Block, i: usize) -> Option<&str> {
    b.labels().get(i).map(|l| l.as_str())
}

fn attr<'a>(body: &'a Body, key: &str) -> Option<&'a Expression> {
    body.attributes().find(|a| a.key() == key).map(|a| a.expr())
}

/// A literal string, or the raw text of a quoted template.
fn text(e: &Expression) -> Option<&str> {
    match e {
        Expression::String(s) => Some(s),
        Expression::TemplateExpr(t) => match t.as_ref() {
            TemplateExpr::QuotedString(s) => Some(s),
            TemplateExpr::Heredoc(_) => None,
        },
        _ => None,
    }
}

/// `var.<name>` if the expression is exactly that.
fn var_ref(e: &Expression) -> Option<&str> {
    let Expression::Traversal(t) = e else {
        return None;
    };
    let Expression::Variable(v) = &t.expr else {
        return None;
    };
    match (v.as_str(), t.operators.as_slice()) {
        ("var", [hcl::TraversalOperator::GetAttr(name)]) => Some(name.as_str()),
        _ => None,
    }
}

// ── plan JSON (E2.15) ───────────────────────────────────────────────────────
//
// `terraform show -json PLAN > tfplan.json` resolves `count`, `for_each` and
// module inputs exactly. Only addresses are read: the structs below name no
// value field, so attribute values (which hold secrets) are discarded as the
// file is parsed and never reach a part, attribute, record or warning.

#[derive(serde::Deserialize)]
struct PlanFile {
    format_version: Option<String>,
    planned_values: Option<PlanValues>,
}

#[derive(serde::Deserialize)]
struct PlanValues {
    root_module: PlanModule,
}

#[derive(serde::Deserialize, Default)]
struct PlanModule {
    #[serde(default)]
    resources: Vec<PlanResource>,
    #[serde(default)]
    child_modules: Vec<PlanChild>,
}

#[derive(serde::Deserialize)]
struct PlanResource {
    address: String,
}

#[derive(serde::Deserialize)]
struct PlanChild {
    address: String,
}

/// What a plan says exists in one root.
struct Plan {
    file: String,
    /// `module.x` or `type.name` -> instance keys (`""` for a single one).
    instances: BTreeMap<String, Vec<String>>,
}

/// `module.workers["eu"]` -> (`module.workers`, `eu`); `aws_x.y[0]` -> (`aws_x.y`, `0`).
fn split_address(addr: &str) -> (String, String) {
    match addr.find('[') {
        Some(i) if addr.ends_with(']') => (
            addr[..i].to_string(),
            addr[i + 1..addr.len() - 1].trim_matches('"').to_string(),
        ),
        _ => (addr.to_string(), String::new()),
    }
}

/// The plan JSON in a root, if there is one.
fn plan(cx: &Context, root: &str) -> Option<Plan> {
    let file = cx.files.all().iter().find(|p| {
        parent(p) == root && {
            let n = p.rsplit('/').next().unwrap_or(p);
            n == "tfplan.json" || n == "plan.json" || n.ends_with(".tfplan.json")
        }
    })?;
    let src = cx.files.read(file).ok()?;
    let parsed: PlanFile = serde_json::from_str(&src).ok()?;
    parsed.format_version.as_ref()?;
    let root_module = parsed.planned_values?.root_module;
    let mut instances: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for r in &root_module.resources {
        let (base, key) = split_address(&r.address);
        instances.entry(base).or_default().push(key);
    }
    for c in &root_module.child_modules {
        // Only the call itself: `module.api` or `module.api["x"]`.
        let top = c.address.split(".module.").next().unwrap_or(&c.address);
        let (base, key) = split_address(top);
        let keys = instances.entry(base).or_default();
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    for v in instances.values_mut() {
        v.sort();
        v.dedup();
    }
    Some(Plan {
        file: file.clone(),
        instances,
    })
}

/// Drop what the plan does not create; one part per counted instance.
fn apply_plan(found: Vec<Found>, plan: &Plan, f: &mut crate::Fragment) -> Vec<Found> {
    let mut out = Vec::new();
    for p in found {
        if p.origin.is_empty() {
            out.push(p);
            continue;
        }
        match plan.instances.get(&p.origin) {
            None => f.warn(
                WarningCode::Inactive,
                &At::new(&plan.file, None),
                format!("{} is not in the plan: not drawn", p.origin),
            ),
            Some(keys) if keys.len() <= 1 => out.push(p),
            Some(keys) => {
                for k in keys {
                    let mut q = p.clone();
                    q.name = format!("{}-{}", p.name, rosetta_ir::slugify(k));
                    out.push(q);
                }
            }
        }
    }
    out
}

/// Whether `count` is the literal 0 (or `for_each` an empty literal).
fn disabled(body: &Body) -> bool {
    let zero = |e: &Expression| matches!(e, Expression::Number(n) if n.as_u64() == Some(0));
    attr(body, "count").is_some_and(zero)
        || attr(body, "for_each").is_some_and(|e| match e {
            Expression::Array(a) => a.is_empty(),
            Expression::Object(o) => o.is_empty(),
            _ => false,
        })
}

/// Arguments that hold the name a resource is created with in the cloud.
const NAME_ARGS: &[&str] = &[
    "name",
    "bucket",
    "function_name",
    "queue_name",
    "topic_name",
    "table_name",
    "identifier",
    "cluster_identifier",
    "replication_group_id",
    "domain_name",
];

/// Whether a directory name names a deployment stage.
fn is_stage(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [
        "prod",
        "production",
        "prd",
        "live",
        "staging",
        "stage",
        "stg",
        "dev",
        "development",
        "test",
        "testing",
        "qa",
        "uat",
        "preview",
        "sandbox",
        "demo",
        "preprod",
        "nonprod",
    ]
    .contains(&n.as_str())
        || n.starts_with("prod-")
        || n.starts_with("staging-")
        || n.starts_with("dev-")
}

fn is_runtime(k: Kind) -> bool {
    matches!(
        k,
        Kind::Service | Kind::Function | Kind::Worker | Kind::Frontend
    )
}

/// Runtimes first; among stores, a fixed order; entries last.
fn rank(k: Kind) -> u8 {
    match k {
        Kind::Function => 0,
        Kind::Worker => 1,
        Kind::Service => 2,
        Kind::Frontend => 3,
        Kind::Datastore => 4,
        Kind::Cache => 5,
        Kind::Queue => 6,
        Kind::ObjectStorage => 7,
        Kind::Entry => 8,
        _ => 9,
    }
}

/// A part found in Terraform.
#[derive(Debug, Clone)]
struct Found {
    name: String,
    kind: Kind,
    at: At,
    /// Directory of the module that defines it.
    module_dir: String,
    /// Code directory, for runtimes that name theirs.
    code_dir: Option<String>,
    members: BTreeSet<String>,
    /// What made it, as Terraform addresses it: `module.api` or
    /// `aws_sqs_queue.events`. Set for parts found in a root.
    origin: String,
    /// Origins of other parts its arguments reference (`module.cache.url`).
    refs: BTreeSet<String>,
    /// Origins of queues an event source mapping feeds it from.
    consumes: BTreeSet<String>,
    /// Inside a module: variables an event source mapping reads its queue
    /// from (`event_source_arn = var.queue_arn`).
    consume_vars: BTreeSet<String>,
}

/// Origins (`module.x`, `type.name`) an HCL text references.
fn refs_in(text: &str, origins: &BTreeSet<String>, own: &str) -> BTreeSet<String> {
    origins
        .iter()
        .filter(|o| o.as_str() != own && text.contains(&format!("{o}.")))
        .cloned()
        .collect()
}

struct Walk<'a> {
    cx: &'a Context,
    reg: &'a Registry,
    dirs: BTreeMap<String, Dir>,
    /// Resource type -> first place seen, for types the registry lacks.
    unknown: BTreeMap<String, At>,
    /// Providers seen in `required_providers` or `provider` blocks.
    providers: BTreeMap<String, At>,
    inactive: Vec<(At, String)>,
}

impl<'a> Walk<'a> {
    /// Parse every `.tf` file once, grouped by directory.
    fn load(cx: &'a Context, f: &mut Fragment) -> Walk<'a> {
        let mut dirs: BTreeMap<String, Dir> = BTreeMap::new();
        for rel in cx.files.ending(".tf") {
            let src = match cx.files.read(rel) {
                Ok(s) => s,
                Err(e) => {
                    f.warn(WarningCode::Refused, &At::new(rel, None), e.to_string());
                    continue;
                }
            };
            match hcl::parse(&src) {
                Ok(body) => dirs
                    .entry(parent(rel).to_string())
                    .or_insert_with(|| Dir { files: Vec::new() })
                    .files
                    .push(TfFile {
                        rel: rel.to_string(),
                        src,
                        body,
                    }),
                Err(e) => f.warn(
                    WarningCode::Unparsed,
                    &At::new(rel, None),
                    format!("not valid HCL: {e}"),
                ),
            }
        }
        Walk {
            cx,
            reg: Registry::get(),
            dirs,
            unknown: BTreeMap::new(),
            providers: BTreeMap::new(),
            inactive: Vec::new(),
        }
    }

    /// Directories some module call points at.
    fn called(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for (dir, d) in &self.dirs {
            for (_, b) in d.blocks("module") {
                if let Some(target) = attr(b.body(), "source")
                    .and_then(text)
                    .and_then(|s| local_source(dir, s))
                {
                    out.insert(target);
                }
            }
        }
        out
    }

    /// Visit a module directory; return the parts its own resources make
    /// (named `name`) plus those of its nested calls.
    fn module(&mut self, dir: &str, name: &str, call_at: &At, depth: u8) -> Vec<Found> {
        let Some(d) = self.dirs.get(dir) else {
            return Vec::new();
        };
        let mut own: Vec<(Kind, String, At)> = Vec::new();
        let mut members = BTreeSet::new();
        let mut code_dir = None;
        let mut calls: Vec<(String, String, At, Option<String>)> = Vec::new();
        // (kind, resource name) -> (address, body text), to fold DLQs and the like.
        let mut bodies: BTreeMap<(Kind, String), (String, String)> = BTreeMap::new();
        // (kind, resource name) -> the cloud name its `name` argument declares.
        let mut declared: BTreeMap<(Kind, String), String> = BTreeMap::new();
        let mut providers = Vec::new();
        // Every resource's address and text, for wiring.
        let mut texts: BTreeMap<String, String> = BTreeMap::new();
        let mut consume_vars: BTreeSet<String> = BTreeSet::new();
        let mut call_texts: BTreeMap<String, String> = BTreeMap::new();
        let mut call_bodies: BTreeMap<String, Body> = BTreeMap::new();
        for file in &d.files {
            for b in file.body.blocks() {
                match b.identifier() {
                    "resource" => {
                        let (Some(ty), Some(rname)) = (label(b, 0), label(b, 1)) else {
                            continue;
                        };
                        let at = At::new(
                            &file.rel,
                            line_of(&file.src, &format!("resource \"{ty}\" \"{rname}\"")),
                        );
                        if disabled(b.body()) {
                            self.inactive
                                .push((at, format!("{ty}.{rname} has count = 0: not drawn")));
                            continue;
                        }
                        members.insert(format!("{ty}.{rname}"));
                        texts.insert(
                            format!("{ty}.{rname}"),
                            hcl::to_string(b.body()).unwrap_or_default(),
                        );
                        if ty == "aws_lambda_event_source_mapping"
                            && let Some(v) = attr(b.body(), "event_source_arn").and_then(var_ref)
                        {
                            consume_vars.insert(v.to_string());
                        }
                        if code_dir.is_none() {
                            code_dir = code_dir_in(self.cx, dir, b.body());
                        }
                        let provider = ty.split('_').next().unwrap_or(ty);
                        match self.reg.resource(ty) {
                            Some(r) => {
                                if let Some(k) = r.part_kind() {
                                    if let Some(n) = NAME_ARGS
                                        .iter()
                                        .find_map(|a| attr(b.body(), a).and_then(text))
                                        .map(literal_part)
                                        .filter(|n| !n.is_empty())
                                    {
                                        declared.insert((k, rname.to_string()), n);
                                    }
                                    bodies.insert(
                                        (k, rname.to_string()),
                                        (
                                            format!("{ty}.{rname}"),
                                            hcl::to_string(b.body()).unwrap_or_default(),
                                        ),
                                    );
                                    own.push((k, rname.to_string(), at));
                                }
                            }
                            None if UTILITY_PROVIDERS.contains(&provider) => {}
                            None if self.reg.for_terraform_provider(provider).is_some() => {}
                            None => {
                                self.unknown.entry(ty.to_string()).or_insert(at);
                            }
                        }
                    }
                    "data" => {
                        if code_dir.is_none() {
                            code_dir = code_dir_in(self.cx, dir, b.body());
                        }
                    }
                    "module" => {
                        let Some(cname) = label(b, 0) else { continue };
                        let at = At::new(
                            &file.rel,
                            line_of(&file.src, &format!("module \"{cname}\"")),
                        );
                        let Some(src) = attr(b.body(), "source").and_then(text) else {
                            continue;
                        };
                        if disabled(b.body()) {
                            self.inactive
                                .push((at, format!("module {cname} has count = 0: not drawn")));
                            continue;
                        }
                        call_texts.insert(
                            format!("module.{cname}"),
                            hcl::to_string(b.body()).unwrap_or_default(),
                        );
                        call_bodies.insert(format!("module.{cname}"), b.body().clone());
                        match local_source(dir, src) {
                            Some(target) => {
                                let cd = code_dir_in(self.cx, dir, b.body());
                                calls.push((cname.to_string(), target, at, cd));
                            }
                            None => match registry_module_kind(src) {
                                Some(k) => own.push((k, cname.to_string(), at)),
                                None => {
                                    self.unknown.entry(format!("module {src}")).or_insert(at);
                                }
                            },
                        }
                    }
                    "terraform" => {
                        for rp in b
                            .body()
                            .blocks()
                            .filter(|x| x.identifier() == "required_providers")
                        {
                            for a in rp.body().attributes() {
                                let at = At::new(
                                    &file.rel,
                                    line_of(&file.src, &format!("{} =", a.key())),
                                );
                                providers.push((a.key().to_string(), at));
                            }
                        }
                    }
                    "provider" => {
                        if let Some(p) = label(b, 0) {
                            let at = At::new(
                                &file.rel,
                                line_of(&file.src, &format!("provider \"{p}\"")),
                            );
                            providers.push((p.to_string(), at));
                        }
                    }
                    _ => {}
                }
            }
        }
        for (p, at) in providers {
            self.providers.entry(p).or_insert(at);
        }

        let mut out = Vec::new();
        own.sort_by_key(|(k, n, _)| (rank(*k), n.clone()));
        if depth == 0 {
            // In a root, each part-making resource is its own part, except
            // one another resource of the same kind references (a queue's
            // dead-letter queue): that one folds into the referrer.
            let folds_into = |k: Kind, rname: &str| -> Option<String> {
                let (addr, _) = bodies.get(&(k, rname.to_string()))?;
                let needle = format!("{addr}.");
                bodies
                    .iter()
                    .find(|((k2, n2), (_, text))| *k2 == k && n2 != rname && text.contains(&needle))
                    .map(|((_, n2), _)| n2.clone())
            };
            let mut folded: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for (k, rname, _) in &own {
                if let Some(owner) = folds_into(*k, rname) {
                    let addr = bodies[&(*k, rname.clone())].0.clone();
                    folded.entry(owner).or_default().push(addr);
                }
            }
            let addr_of = |k: Kind, rname: &str| -> String {
                bodies
                    .get(&(k, rname.to_string()))
                    .map(|(a, _)| a.clone())
                    .unwrap_or_else(|| format!("module.{rname}"))
            };
            for (k, rname, at) in &own {
                if folds_into(*k, rname).is_some() {
                    continue;
                }
                let addr = bodies.get(&(*k, rname.clone())).map(|(a, _)| a.clone());
                let mut members: BTreeSet<String> = addr.into_iter().collect();
                members.extend(folded.get(rname).cloned().unwrap_or_default());
                out.push(Found {
                    name: declared
                        .get(&(*k, rname.clone()))
                        .cloned()
                        .unwrap_or_else(|| rname.clone()),
                    kind: *k,
                    at: at.clone(),
                    module_dir: dir.to_string(),
                    code_dir: if is_runtime(*k) {
                        code_dir.clone()
                    } else {
                        None
                    },
                    members,
                    origin: addr_of(*k, rname),
                    refs: BTreeSet::new(),
                    consumes: BTreeSet::new(),
                    consume_vars: BTreeSet::new(),
                });
            }
        } else if let Some((top, _, top_at)) = own.first().cloned() {
            // One part per store kind; runtimes absorb entries and each other.
            let mut kinds: Vec<Kind> = Vec::new();
            for (k, _, _) in &own {
                let folded =
                    (is_runtime(top) && (is_runtime(*k) || *k == Kind::Entry)) || kinds.contains(k);
                if !folded {
                    kinds.push(*k);
                }
            }
            if !kinds.contains(&top) {
                kinds.insert(0, top);
            }
            let several = kinds.len() > 1;
            for k in kinds {
                let (_, rname, at) = own.iter().find(|(x, _, _)| *x == k).cloned().unwrap_or((
                    top,
                    String::new(),
                    top_at.clone(),
                ));
                let pname = if !several || k == top {
                    name.to_string()
                } else if ["this", "main", "default", "self"].contains(&rname.as_str()) {
                    format!("{name}-{}", k.as_str())
                } else {
                    format!("{name}-{rname}")
                };
                out.push(Found {
                    name: pname,
                    kind: k,
                    at: if several { at } else { call_at.clone() },
                    module_dir: dir.to_string(),
                    code_dir: if is_runtime(k) {
                        code_dir.clone()
                    } else {
                        None
                    },
                    members: members.clone(),
                    origin: String::new(),
                    refs: BTreeSet::new(),
                    consumes: BTreeSet::new(),
                    consume_vars: if is_runtime(k) {
                        consume_vars.clone()
                    } else {
                        BTreeSet::new()
                    },
                });
            }
        }
        if depth < 8 {
            for (cname, target, at, cd) in calls {
                let mut found = self.module(&target, &cname, &at, depth + 1);
                // A code path passed into the call belongs to its runtime.
                if let Some(cd) = cd
                    && let Some(rt) = found.iter_mut().find(|p| is_runtime(p.kind))
                    && rt.code_dir.is_none()
                {
                    rt.code_dir = Some(cd);
                }
                if found.is_empty() {
                    continue;
                }
                if depth == 0 {
                    for f in &mut found {
                        f.origin = format!("module.{cname}");
                    }
                }
                // A module inside a part's module serves that part.
                match out.first_mut() {
                    Some(owner) if depth > 0 => {
                        for f in found {
                            owner.members.extend(f.members);
                        }
                    }
                    _ => out.extend(found),
                }
            }
        }
        if depth == 0 {
            // Wiring: which parts each part's arguments reference, and
            // which queues event source mappings feed runtimes from.
            let origins: BTreeSet<String> = out.iter().map(|f| f.origin.clone()).collect();
            for f in &mut out {
                let text = call_texts
                    .get(&f.origin)
                    .or_else(|| texts.get(&f.origin))
                    .cloned()
                    .unwrap_or_default();
                f.refs = refs_in(&text, &origins, &f.origin);
                if let Some(call) = call_bodies.get(&f.origin) {
                    for v in &f.consume_vars {
                        if let Some(e) = attr(call, v) {
                            let t = hcl::to_string(&hcl::Attribute::new(v.as_str(), e.clone()))
                                .unwrap_or_default();
                            f.consumes.extend(refs_in(&t, &origins, &f.origin));
                        }
                    }
                }
            }
            // Root-level mappings: `function_name` and `event_source_arn`.
            for (addr, text) in &texts {
                if !addr.starts_with("aws_lambda_event_source_mapping.") {
                    continue;
                }
                let hit = refs_in(text, &origins, addr);
                let fns: Vec<String> = hit
                    .iter()
                    .filter(|o| out.iter().any(|f| &f.origin == *o && is_runtime(f.kind)))
                    .cloned()
                    .collect();
                for f in out.iter_mut().filter(|f| fns.contains(&f.origin)) {
                    f.consumes
                        .extend(hit.iter().filter(|o| !fns.contains(o)).cloned());
                }
            }
        }
        out
    }
}

/// A module `source` that is a local path, resolved against `dir`.
fn local_source(dir: &str, src: &str) -> Option<String> {
    (src.starts_with("./") || src.starts_with("../"))
        .then(|| join(dir, src))
        .flatten()
}

/// Kinds for well-known registry modules (`terraform-aws-modules/rds/aws`).
fn registry_module_kind(src: &str) -> Option<Kind> {
    let mut segs = src.split("//").next().unwrap_or(src).split('/');
    let name = match (segs.next(), segs.next()) {
        (Some(_ns), Some(n)) => n,
        _ => return None,
    };
    Some(match name {
        "rds" | "rds-aurora" | "dynamodb-table" | "cloud-sql" | "sql-db" | "postgresql" => {
            Kind::Datastore
        }
        "elasticache" | "redis" | "memorystore" => Kind::Cache,
        "sqs" | "sns" | "pubsub" | "msk-kafka-cluster" | "eventbridge" => Kind::Queue,
        "s3-bucket" | "cloud-storage" => Kind::ObjectStorage,
        "lambda" | "cloud-function" | "cloud-functions" => Kind::Function,
        "ecs" | "ecs-service" | "cloud-run" | "app-service" => Kind::Service,
        "cloudfront" | "apigateway-v2" | "alb" | "elb" | "lb-http" => Kind::Entry,
        _ => return None,
    })
}

/// A string argument that, with `${path.*}` resolved, names a directory of
/// code (one with files and no `.tf` files of its own).
fn code_dir_in(cx: &Context, dir: &str, body: &Body) -> Option<String> {
    for a in body.attributes() {
        let Some(s) = text(a.expr()) else { continue };
        if !s.contains('/') {
            continue;
        }
        let rel = s
            .replace("${path.root}", ".")
            .replace("${path.module}", ".")
            .replace("${path.cwd}", ".");
        if rel.contains("${") {
            continue;
        }
        if let Some(d) = join(dir, &rel)
            && !d.is_empty()
            && (unit_at(cx, &d).is_some() || cx.files.under(&d).next().is_some())
            && !cx.files.ending(".tf").any(|t| parent(t) == d)
        {
            return Some(d);
        }
    }
    None
}

/// Leading comment text of a root's files, lowercased.
fn root_comments(d: &Dir) -> String {
    d.files
        .iter()
        .flat_map(|f| {
            f.src
                .lines()
                .take_while(|l| l.trim().is_empty() || l.trim_start().starts_with('#'))
        })
        .collect::<Vec<_>>()
        .join("\n")
        .to_ascii_lowercase()
}

const NOT_LIVE: &[&str] = &[
    "only on paper",
    "not referenced",
    "state was destroyed",
    "never applied",
    "not deployed",
    "does not exist yet",
    "deprecated",
    "retired",
];

/// Roots CI applies, and whether CI applies Terraform at all. A root counts
/// as applied when a workflow job that is not `if: false` mentions its path.
fn ci_roots(cx: &Context, roots: &[String]) -> (bool, BTreeSet<String>) {
    let mut any = false;
    let mut applied = BTreeSet::new();
    let workflows: Vec<&str> = cx
        .files
        .under(".github/workflows")
        .filter(|p| p.ends_with(".yml") || p.ends_with(".yaml"))
        .collect();
    for rel in workflows {
        let Ok(src) = cx.files.read(rel) else {
            continue;
        };
        let Ok(doc) = serde_yaml_ng::from_str::<serde_yaml_ng::Value>(&src) else {
            continue;
        };
        let Some(jobs) = doc.get("jobs").and_then(|j| j.as_mapping()) else {
            continue;
        };
        for job in jobs.values() {
            let text = serde_yaml_ng::to_string(job).unwrap_or_default();
            if !(text.contains("terraform") || text.contains("tofu")) {
                continue;
            }
            any = true;
            let off = match job.get("if") {
                Some(serde_yaml_ng::Value::Bool(false)) => true,
                Some(serde_yaml_ng::Value::String(s)) => s.trim() == "false",
                _ => false,
            };
            if off {
                continue;
            }
            for r in roots {
                if !r.is_empty() && text.contains(r.as_str()) {
                    applied.insert(r.clone());
                }
            }
        }
    }
    (any, applied)
}

/// The region a root's provider block sets, resolving `var.x` from tfvars
/// or the variable's default. Only the one variable is read.
fn region(cx: &Context, dir: &str, d: &Dir) -> Option<(String, String)> {
    for (_, b) in d.blocks("provider") {
        if b.body().attributes().any(|a| a.key() == "alias") {
            continue;
        }
        let provider = label(b, 0)?.to_string();
        let Some(e) = attr(b.body(), "region").or_else(|| attr(b.body(), "location")) else {
            continue;
        };
        return resolve(cx, dir, d, e).map(|r| (provider, r));
    }
    None
}

/// The account, project or subscription the root's default provider
/// targets: Google's `project`, AWS's first `allowed_account_ids`, Azure's
/// `subscription_id`. Literal values and variables with a value only.
fn account(cx: &Context, dir: &str, d: &Dir) -> Option<String> {
    for (_, b) in d.blocks("provider") {
        if b.body().attributes().any(|a| a.key() == "alias") {
            continue;
        }
        let key = match label(b, 0)? {
            "google" | "google-beta" => "project",
            "aws" => "allowed_account_ids",
            "azurerm" => "subscription_id",
            _ => continue,
        };
        let Some(e) = attr(b.body(), key) else {
            continue;
        };
        let e = match e {
            hcl::Expression::Array(items) => items.first()?,
            e => e,
        };
        return resolve(cx, dir, d, e);
    }
    None
}

/// A literal string, or a variable's value from the root's tfvars or its
/// default.
fn resolve(cx: &Context, dir: &str, d: &Dir, e: &hcl::Expression) -> Option<String> {
    if let Some(s) = text(e).filter(|s| !s.contains("${")) {
        return Some(s.to_string());
    }
    let var = var_ref(e)?;
    let tfvars: Vec<&str> = cx
        .files
        .all()
        .iter()
        .map(String::as_str)
        .filter(|p| {
            parent(p) == dir && (p.ends_with("terraform.tfvars") || p.ends_with(".auto.tfvars"))
        })
        .collect();
    for p in tfvars {
        if let Ok(src) = cx.files.read(p)
            && let Ok(body) = hcl::parse(&src)
            && let Some(v) = attr(&body, var).and_then(text)
        {
            return Some(v.to_string());
        }
    }
    for (_, vb) in d.blocks("variable") {
        if label(vb, 0) == Some(var)
            && let Some(v) = attr(vb.body(), "default").and_then(text)
        {
            return Some(v.to_string());
        }
    }
    None
}

impl Extractor for Terraform {
    fn name(&self) -> &'static str {
        "terraform"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        let mut f = cx.fragment(self.name());
        let mut w = Walk::load(cx, &mut f);
        if w.dirs.is_empty() {
            return Ok(f);
        }
        let called = w.called();
        let roots: Vec<String> = w
            .dirs
            .keys()
            .filter(|d| !called.contains(*d))
            .cloned()
            .collect();
        let (ci_any, ci_applied) = ci_roots(cx, &roots);

        let tf = Id::from_name(rosetta_ir::Family::Ext, "terraform").expect("non-empty");
        let mut live_roots = Vec::new();
        for root in &roots {
            let d = &w.dirs[root];
            let first = At::new(&d.files[0].rel, Some(1));
            let has_backend = d.blocks("terraform").any(|(_, b)| {
                b.body()
                    .blocks()
                    .any(|x| x.identifier() == "backend" || x.identifier() == "cloud")
            });
            let comments = root_comments(d);
            let why = if let Some(n) = NOT_LIVE.iter().find(|n| comments.contains(**n)) {
                Some(format!("its comments say it is not live (\"{n}\")"))
            } else if ci_any && !ci_applied.contains(root) {
                Some("CI applies Terraform but never this root".to_string())
            } else if !ci_any && !has_backend {
                Some("it has no backend and nothing applies it".to_string())
            } else {
                None
            };
            match why {
                Some(why) => f.warn(
                    WarningCode::Inactive,
                    &first,
                    format!("Terraform root `{root}` is not drawn: {why}"),
                ),
                None => live_roots.push(root.clone()),
            }
        }

        for root in &live_roots {
            let stage = root.rsplit('/').next().filter(|s| is_stage(s));
            let d = &w.dirs[root];
            let reg = region(cx, root, d);
            let provider = reg.as_ref().map(|(p, _)| p.clone());
            let env = env_id(provider.as_deref().unwrap_or("terraform"), stage);
            let first = At::new(&d.files[0].rel, None);
            {
                let e = f.environment(
                    env.clone(),
                    &[provider.as_deref(), stage]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" "),
                    Source::Declared,
                    &first,
                );
                e.put("provider", provider.clone());
                e.put("stage", stage.map(str::to_string));
                if let Some((_, r)) = &reg {
                    e.put("region", Some(r.clone()));
                }
                if let Some(a) = account(cx, root, d) {
                    e.put("account", Some(a));
                }
            }

            // State backend.
            for (file, b) in w.dirs[root].blocks("terraform") {
                for be in b.body().blocks().filter(|x| x.identifier() == "backend") {
                    let kind = label(be, 0).unwrap_or("local");
                    if kind == "local" {
                        continue;
                    }
                    let at = At::new(&file.rel, line_of(&file.src, "backend \""));
                    let id = Id::from_name(rosetta_ir::Family::Store, "tf-state").expect("ok");
                    let n = f.node(
                        id.clone(),
                        Kind::ObjectStorage,
                        "Terraform state",
                        Source::Declared,
                        &at,
                    );
                    n.layer = Some(DELIVERY.into());
                    n.attrs.insert("backend".into(), kind.into());
                    for key in ["bucket", "dynamodb_table", "storage_account_name", "prefix"] {
                        if let Some(v) = attr(be.body(), key).and_then(text)
                            && !n.members.iter().any(|m| m == v)
                        {
                            n.members.push(v.to_string());
                        }
                    }
                    for k in [EdgeKind::Reads, EdgeKind::Writes] {
                        f.edge(&tf, k, &id, Source::Declared, &at).layer = Some(DELIVERY.into());
                    }
                }
            }

            let rat = At::new(&w.dirs[root].files[0].rel, Some(1));
            let found = w.module(root, "", &rat, 0);
            // A plan, when the root has one, says exactly which modules and
            // resources exist and how many of each (E2.15).
            let found = match plan(cx, root) {
                Some(p) => apply_plan(found, &p, &mut f),
                None => found,
            };
            let mut by_origin: BTreeMap<String, Vec<(Id, Kind)>> = BTreeMap::new();
            for p in &found {
                if let Some(id) = Id::from_name(p.kind.family(), &p.name) {
                    by_origin
                        .entry(p.origin.clone())
                        .or_default()
                        .push((id, p.kind));
                }
            }
            for p in found {
                let name = p.name.clone();
                let Some(id) = Id::from_name(p.kind.family(), &name) else {
                    continue;
                };
                let n = f.node(id.clone(), p.kind, &name, Source::Declared, &p.at);
                // A runtime's path is its code; the module that deploys it
                // is not where it lives.
                if is_runtime(p.kind) {
                    n.path = p.code_dir.clone();
                    n.attrs.insert("module".into(), p.module_dir.clone());
                } else {
                    n.path = Some(p.module_dir.clone());
                }
                let wired: BTreeSet<String> = p
                    .refs
                    .iter()
                    .flat_map(|o| by_origin.get(o).into_iter().flatten())
                    .filter(|(w, _)| *w != id)
                    .map(|(w, _)| w.to_string())
                    .collect();
                if !wired.is_empty() {
                    n.attrs.insert(
                        "wired".into(),
                        wired.into_iter().collect::<Vec<_>>().join(","),
                    );
                }
                for m in &p.members {
                    if !n.members.contains(m) {
                        n.members.push(m.clone());
                    }
                }
                n.members.sort();
                f.edge(&id, EdgeKind::RunsOn, &env, Source::Declared, &p.at);
                for o in &p.consumes {
                    for (q, k) in by_origin.get(o).into_iter().flatten() {
                        if *k == Kind::Queue {
                            f.edge(&id, EdgeKind::Consumes, q, Source::Declared, &p.at)
                                .label = Some("event source mapping".into());
                        }
                    }
                }
                f.edge(&tf, EdgeKind::DeploysTo, &id, Source::Declared, &p.at)
                    .layer = Some(DELIVERY.into());
            }
        }

        if !live_roots.is_empty() {
            let common = live_roots
                .iter()
                .map(String::as_str)
                .reduce(common_dir)
                .unwrap_or("");
            let at = At::new(&w.dirs[&live_roots[0]].files[0].rel, None);
            let n = f.node(
                tf.clone(),
                Kind::External,
                "Terraform",
                Source::Declared,
                &at,
            );
            n.layer = Some(DELIVERY.into());
            // `infra/envs/staging` -> `infra`: the directory above the env roots.
            let top = if live_roots.len() == 1 {
                parent(parent(common))
            } else {
                parent(common)
            };
            n.path = Some(if top.is_empty() { common } else { top }.to_string());
            let providers = std::mem::take(&mut w.providers);
            for (p, at) in providers {
                if UTILITY_PROVIDERS.contains(&p.as_str()) {
                    continue;
                }
                let Some(svc) = w.reg.for_terraform_provider(&p) else {
                    continue;
                };
                if svc.role == crate::registry::Role::Technology {
                    continue;
                }
                let Some(id) = Id::from_name(rosetta_ir::Family::Ext, &svc.id) else {
                    continue;
                };
                f.node(
                    id.clone(),
                    svc.kind.unwrap_or(Kind::External),
                    &svc.name,
                    Source::Declared,
                    &at,
                )
                .attrs
                .insert("category".into(), svc.category.clone());
                f.edge(&tf, EdgeKind::Calls, &id, Source::Declared, &at)
                    .layer = Some(DELIVERY.into());
            }
        }

        for (at, msg) in std::mem::take(&mut w.inactive) {
            f.warn(WarningCode::Inactive, &at, msg);
        }
        for (ty, at) in std::mem::take(&mut w.unknown) {
            f.warn(
                WarningCode::FirstSeen,
                &at,
                format!("Terraform `{ty}` is not in the registry"),
            );
        }
        Ok(f)
    }
}

/// The longest directory both paths are in (or are).
fn common_dir<'a>(a: &'a str, b: &str) -> &'a str {
    let mut end = 0;
    for (x, y) in a.split('/').zip(b.split('/')) {
        if x != y {
            break;
        }
        end += x.len() + usize::from(end > 0);
    }
    &a[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cx(files: &[(&str, &str)]) -> (tempfile::TempDir, Context) {
        let tmp = tempfile::tempdir().unwrap();
        for (p, s) in files {
            let f = tmp.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        }
        let cx = Context::scan(tmp.path(), None, &[]).unwrap();
        (tmp, cx)
    }

    #[test]
    fn modules_become_parts_and_plumbing_folds_in() {
        let (_t, cx) = cx(&[
            (
                "infra/envs/staging/main.tf",
                r#"
terraform {
  backend "s3" {
    bucket = "acme-tfstate"
  }
  required_providers {
    aws = { source = "hashicorp/aws" }
  }
}
variable "region" { type = string }
variable "db_password" {
  type      = string
  sensitive = true
}
provider "aws" { region = var.region }
module "net" { source = "../../modules/net" }
module "db" {
  source   = "../../modules/rds"
  password = var.db_password
}
module "jobs_queue" { source = "../../modules/queue" }
module "search" {
  count  = 0
  source = "../../modules/search"
}
resource "aws_s3_bucket" "uploads" { bucket = "acme-uploads" }
resource "aws_frobnicator" "x" {}
"#,
            ),
            (
                "infra/envs/staging/terraform.tfvars",
                "region = \"eu-west-1\"\ndb_password = \"canary-value\"\n",
            ),
            (
                "infra/modules/net/main.tf",
                "resource \"aws_vpc\" \"this\" {}\nresource \"aws_subnet\" \"a\" {}\n",
            ),
            (
                "infra/modules/rds/main.tf",
                "resource \"aws_db_instance\" \"this\" {}\nresource \"aws_iam_role\" \"r\" {}\n",
            ),
            (
                "infra/modules/queue/main.tf",
                "resource \"aws_sqs_queue\" \"this\" {}\nresource \"aws_sqs_queue\" \"dlq\" {}\n",
            ),
            (
                "infra/modules/search/main.tf",
                "resource \"aws_opensearch_domain\" \"this\" {}\n",
            ),
        ]);
        let f = Terraform.extract(&cx).unwrap();
        let ids: BTreeSet<&str> = f.graph.nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(
            ids,
            BTreeSet::from([
                "ext:terraform",
                "store:db",
                "store:jobs-queue",
                "store:acme-uploads",
                "store:tf-state",
            ])
        );
        let db = f
            .graph
            .nodes
            .iter()
            .find(|n| n.id.as_str() == "store:db")
            .unwrap();
        assert_eq!(db.kind, Kind::Datastore);
        assert_eq!(db.path.as_deref(), Some("infra/modules/rds"));
        assert!(db.members.contains(&"aws_iam_role.r".to_string()));
        let env = &f.graph.variants[0];
        assert_eq!(env.id.as_str(), "env:aws-staging");
        assert_eq!(env.region(), Some("eu-west-1"));
        assert!(
            f.warnings
                .iter()
                .any(|w| w.code == WarningCode::FirstSeen && w.message.contains("aws_frobnicator"))
        );
        assert!(
            f.warnings
                .iter()
                .any(|w| w.code == WarningCode::Inactive && w.message.contains("search"))
        );
        assert!(!format!("{f:?}").contains("canary-value"));
    }

    #[test]
    fn a_plan_resolves_instances_and_never_leaks_values() {
        let canary = "canary-plan-secret-9f3e";
        let plan = format!(
            r#"{{"format_version":"1.2","planned_values":{{"root_module":{{
              "resources":[{{"address":"aws_s3_bucket.uploads","type":"aws_s3_bucket","name":"uploads","values":{{"bucket":"u","tags":{{"token":"{canary}"}}}}}}],
              "child_modules":[
                {{"address":"module.db","resources":[{{"address":"module.db.aws_db_instance.this","values":{{"password":"{canary}"}}}}]}},
                {{"address":"module.worker[\"eu\"]","resources":[{{"address":"module.worker[\"eu\"].aws_lambda_function.this","values":{{"environment":[{{"variables":{{"API_KEY":"{canary}"}}}}]}}}}]}},
                {{"address":"module.worker[\"us\"]","resources":[]}}
              ]}}}},
              "variables":{{"db_password":{{"value":"{canary}"}}}}}}"#
        );
        let (_t, cx) = cx(&[
            (
                "infra/prod/main.tf",
                "terraform {\n  backend \"s3\" { bucket = \"s\" }\n}\nvariable \"regions\" {}\nvariable \"search_on\" {}\nmodule \"db\" { source = \"../modules/rds\" }\nmodule \"worker\" {\n  source   = \"../modules/fn\"\n  for_each = var.regions\n}\nmodule \"search\" {\n  source = \"../modules/rds\"\n  count  = var.search_on ? 1 : 0\n}\nresource \"aws_s3_bucket\" \"uploads\" { bucket = \"u\" }\n",
            ),
            ("infra/prod/tfplan.json", &plan),
            (
                "infra/modules/rds/main.tf",
                "resource \"aws_db_instance\" \"this\" {}\n",
            ),
            (
                "infra/modules/fn/main.tf",
                "resource \"aws_lambda_function\" \"this\" {\n  function_name = \"worker\"\n}\n",
            ),
        ]);
        let f = Terraform.extract(&cx).unwrap();
        let ids: BTreeSet<&str> = f.graph.nodes.iter().map(|n| n.id.as_str()).collect();
        assert!(ids.contains("store:db"), "{ids:?}");
        assert!(
            ids.contains("svc:worker-eu") && ids.contains("svc:worker-us"),
            "one part per instance: {ids:?}"
        );
        assert!(
            !ids.iter().any(|i| i.contains("search")),
            "zero instances in the plan: {ids:?}"
        );
        assert!(
            f.warnings
                .iter()
                .any(|w| w.message.contains("module.search is not in the plan"))
        );
        assert!(!format!("{f:?}").contains(canary), "a plan value leaked");
    }

    #[test]
    fn provider_account_becomes_the_environment_account() {
        let (_t, cx) = cx(&[
            (
                "infra/prod/main.tf",
                "terraform {\n  backend \"gcs\" { bucket = \"s\" }\n}\nvariable \"project\" { default = \"acme-prod\" }\nprovider \"google\" {\n  project = var.project\n  region  = \"europe-west1\"\n}\nresource \"google_storage_bucket\" \"b\" { name = \"b\" }\n",
            ),
            (
                "infra/aws/main.tf",
                "terraform {\n  backend \"s3\" { bucket = \"s\" }\n}\nprovider \"aws\" {\n  region = \"us-east-1\"\n  allowed_account_ids = [\"123456789012\"]\n}\nresource \"aws_s3_bucket\" \"b\" { bucket = \"c\" }\n",
            ),
        ]);
        let f = Terraform.extract(&cx).unwrap();
        let acct = |p: &str| {
            f.graph
                .variants
                .iter()
                .find(|e| e.provider() == Some(p))
                .and_then(|e| e.account().map(str::to_string))
        };
        assert_eq!(acct("google").as_deref(), Some("acme-prod"));
        assert_eq!(acct("aws").as_deref(), Some("123456789012"));
    }

    #[test]
    fn roots_ci_never_applies_are_not_drawn() {
        let (_t, cx) = cx(&[
            (
                ".github/workflows/tf.yml",
                "jobs:\n  staging:\n    steps:\n      - run: terraform -chdir=infra/staging apply\n  prod:\n    if: false\n    steps:\n      - run: terraform -chdir=infra/prod apply\n",
            ),
            (
                "infra/staging/main.tf",
                "resource \"aws_sqs_queue\" \"events_dlq\" {}\nresource \"aws_sqs_queue\" \"events\" {\n  redrive_policy = jsonencode({ deadLetterTargetArn = aws_sqs_queue.events_dlq.arn })\n}\n",
            ),
            (
                "infra/prod/main.tf",
                "resource \"aws_sqs_queue\" \"events\" {}\n",
            ),
            (
                "legacy/main.tf",
                "# Retired poller.\nresource \"aws_instance\" \"poller\" {}\n",
            ),
        ]);
        let f = Terraform.extract(&cx).unwrap();
        let envs: Vec<&str> = f.graph.variants.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(envs, ["env:terraform-staging"]);
        let queues: Vec<&rosetta_ir::Node> = f
            .graph
            .nodes
            .iter()
            .filter(|n| n.kind == Kind::Queue)
            .collect();
        assert_eq!(queues.len(), 1, "the DLQ folds into its queue");
        assert_eq!(
            queues[0].members,
            ["aws_sqs_queue.events", "aws_sqs_queue.events_dlq"]
        );
        assert!(!f.graph.nodes.iter().any(|n| n.id.as_str() == "svc:poller"));
        assert_eq!(
            f.warnings
                .iter()
                .filter(|w| w.code == WarningCode::Inactive)
                .count(),
            2
        );
    }

    #[test]
    fn common_dirs() {
        assert_eq!(
            common_dir("infra/envs/staging", "infra/envs/prod"),
            "infra/envs"
        );
        assert_eq!(common_dir("infra/a", "infra/a"), "infra/a");
        assert_eq!(common_dir("a", "b"), "");
    }
}
