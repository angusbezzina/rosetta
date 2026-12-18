//! Pulumi (E2.14): infrastructure declared as a program.
//!
//! A **project** is a directory with `Pulumi.yaml`. Its program is the
//! TypeScript or JavaScript (`runtime: nodejs`), Python (`runtime: python`)
//! or YAML (`resources:` in `Pulumi.yaml`) beside it, or under `main`.
//!
//! - **Resources** come from constructor calls (`new gcp.cloudrunv2.Service("api", {...})`,
//!   `aws.s3.BucketV2("uploads", ...)`) and YAML `type` tokens
//!   (`gcp:cloudrunv2:Service`). Each type is mapped onto the Terraform
//!   resource type the registry knows (`google_cloud_run_v2_service`), by
//!   rule (`gcp` is `google`; module and class in snake case) or by an
//!   alias table for the irregular ones (`aws.rds.Instance` is
//!   `aws_db_instance`). The registry decides the kind, exactly as for
//!   Terraform; unknown types are `first_seen` warnings.
//! - A part is named by the cloud name its `name` argument declares (a
//!   string literal), else by its logical name. Plumbing (IAM, service
//!   accounts, secrets…) is not a part: it folds into `members` of the part
//!   its arguments reference.
//! - **Code**: a runtime that uses an image built in the program
//!   (`new docker.Image("api", { build: { context: "../api" } })`) runs the
//!   code in that directory; the build is also recorded for the linker.
//! - **Wiring**: a part whose arguments reference another part's variable
//!   (`db.connectionName`) lists it in `attrs.wired`, which the linker uses
//!   to resolve code access.
//! - **Stacks**: each `Pulumi.<stack>.yaml` is an environment,
//!   `env:<provider>-<stack>`, with the stack as its stage and the region
//!   and project from its config (`gcp:region`, `aws:region`,
//!   `gcp:project`). No other config value is ever read: stack config holds
//!   secrets. Every part runs on every stack.
//!
//! Delivery layer: `ext:pulumi`, which deploys every part.
//!
//! Names come from the program text, so a resource whose name the program
//! computes at run time (inside a helper, from config) is named after its
//! file when that file is its own (`src/compute/portal.ts`), and otherwise
//! left out rather than guessed.
//!
//! **Resolved resources.** When the project holds the output of `pulumi
//! preview --json` (`*.preview.json`) or `pulumi stack export`
//! (`*.stack.json`, `stack-export*.json`), its resource URNs name every
//! resource the program really makes, computed names included
//! (`urn:pulumi:prod::shop::gcp:cloudrunv2/service:Service::relay`), and
//! they are read too: one part per URN the program text did not name. Only
//! URNs and types are parsed; inputs, outputs and state, which hold
//! secrets, are discarded as the file is read.
//!
//! Cloud SQL instances and logical databases have separate store IDs. A
//! unique instance variable referenced by a database supplies `backing`
//! and an inferred `backing_basis`. When names are computed, file-derived
//! IDs can distinguish the instance and database in a dedicated module.
//! With several logical stores, an instance alone cannot identify which
//! one a runtime reads. Computed Google forwarding rules with no literal
//! name remain unresolved config so they cannot claim a co-located app.
//!
//! A `runs_on` edge from a preview has `status = proposed`. Other Pulumi
//! declarations use `configured`. Project-wide stack membership is a static
//! approximation and does not evaluate conditional code.

use crate::files::{join, parent};
use crate::registry::Registry;
use crate::{At, Context, ExtractError, Extractor, Fragment, WarningCode, env_id, line_of};
use regex::Regex;
use rosetta_ir::{EdgeKind, Family, Id, Kind, Source};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

pub struct Pulumi;

const DELIVERY: &str = "delivery";

/// Pulumi classes whose Terraform type the naming rule does not give.
const ALIASES: &[(&str, &str)] = &[
    ("aws.rds.Instance", "aws_db_instance"),
    ("aws.s3.BucketV2", "aws_s3_bucket"),
    ("aws.ec2.Instance", "aws_instance"),
    ("aws.lb.LoadBalancer", "aws_lb"),
    ("aws.alb.LoadBalancer", "aws_lb"),
    ("aws.ecs.Service", "aws_ecs_service"),
    ("awsx.ecs.FargateService", "aws_ecs_service"),
    ("awsx.ecs.Ec2Service", "aws_ecs_service"),
    ("awsx.lb.ApplicationLoadBalancer", "aws_lb"),
    ("awsx.ec2.Vpc", "aws_vpc"),
    ("aws.cloudwatch.EventRule", "aws_cloudwatch_event_rule"),
    ("gcp.cloudrun.Service", "google_cloud_run_service"),
    ("gcp.cloudrunv2.Service", "google_cloud_run_v2_service"),
    ("gcp.cloudrunv2.Job", "google_cloud_run_v2_job"),
    (
        "gcp.cloudfunctions.Function",
        "google_cloudfunctions_function",
    ),
    (
        "gcp.cloudfunctionsv2.Function",
        "google_cloudfunctions2_function",
    ),
    ("gcp.cloudscheduler.Job", "google_cloud_scheduler_job"),
    ("gcp.cloudtasks.Queue", "google_cloud_tasks_queue"),
    ("gcp.secretmanager.Secret", "google_secret_manager_secret"),
    (
        "gcp.secretmanager.SecretVersion",
        "google_secret_manager_secret_version",
    ),
    (
        "gcp.artifactregistry.Repository",
        "google_artifact_registry_repository",
    ),
    ("gcp.serviceaccount.Account", "google_service_account"),
    (
        "gcp.serviceaccount.IAMMember",
        "google_service_account_iam_member",
    ),
    ("gcp.projects.IAMMember", "google_project_iam_member"),
    ("gcp.projects.IAMBinding", "google_project_iam_binding"),
    ("gcp.projects.Service", "google_project_service"),
    ("gcp.sql.DatabaseInstance", "google_sql_database_instance"),
    ("gcp.sql.Database", "google_sql_database"),
    ("gcp.sql.User", "google_sql_user"),
    ("gcp.redis.Instance", "google_redis_instance"),
    ("gcp.storage.Bucket", "google_storage_bucket"),
    ("gcp.pubsub.Topic", "google_pubsub_topic"),
    ("gcp.pubsub.Subscription", "google_pubsub_subscription"),
    ("gcp.firestore.Database", "google_firestore_database"),
    ("gcp.compute.Instance", "google_compute_instance"),
    ("azure-native.web.WebApp", "azurerm_linux_web_app"),
    (
        "azure-native.storage.StorageAccount",
        "azurerm_storage_account",
    ),
    (
        "azure-native.dbforpostgresql.Server",
        "azurerm_postgresql_flexible_server",
    ),
    ("cloudflare.WorkerScript", "cloudflare_workers_script"),
];

/// Pulumi package -> Terraform provider prefix.
fn provider_of(pkg: &str) -> &str {
    match pkg {
        "gcp" | "google-native" => "google",
        "azure-native" | "azure" => "azurerm",
        "aws" | "awsx" | "aws-native" => "aws",
        other => other,
    }
}

/// `IAMMember` -> `iam_member`, `DatabaseInstance` -> `database_instance`.
fn snake(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            let prev = chars[i - 1];
            let next = chars.get(i + 1).copied();
            if prev.is_ascii_lowercase()
                || prev.is_ascii_digit()
                || (prev.is_ascii_uppercase() && next.is_some_and(|n| n.is_ascii_lowercase()))
            {
                out.push('_');
            }
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// The Terraform type for a Pulumi class (`pkg`, module path, class).
fn tf_type(pkg: &str, module: &[&str], class: &str) -> Vec<String> {
    let dotted = format!("{pkg}.{}.{class}", module.join("."));
    let mut out: Vec<String> = ALIASES
        .iter()
        .filter(|(p, _)| *p == dotted || (module.is_empty() && *p == format!("{pkg}.{class}")))
        .map(|(_, t)| t.to_string())
        .collect();
    let prov = provider_of(pkg);
    let m = module
        .iter()
        .map(|x| snake(x))
        .collect::<Vec<_>>()
        .join("_");
    let c = snake(class);
    if !m.is_empty() {
        out.push(format!("{prov}_{m}_{c}"));
    }
    out.push(format!("{prov}_{c}"));
    out
}

/// One resource the program declares.
#[derive(Debug, Clone)]
struct Decl {
    var: Option<String>,
    pkg: String,
    module: Vec<String>,
    class: String,
    logical: String,
    /// The constructor's argument text.
    args: String,
    file: String,
    line: Option<u32>,
}

fn res() -> &'static (Regex, Regex, Regex, Regex, Regex, Regex) {
    static R: OnceLock<(Regex, Regex, Regex, Regex, Regex, Regex)> = OnceLock::new();
    R.get_or_init(|| {
        (
            // TS/JS: [const x =] new pkg.mod.Class(<first argument>
            Regex::new(r#"(?m)(?:(?:const|let|var)\s+([A-Za-z_$][\w$]*)\s*(?::\s*[\w.<>]+\s*)?=\s*)?new\s+([A-Za-z_$][\w$]*(?:\.[A-Za-z_$][\w$]*)+)\s*\(\s*(["'`][^"'`]*["'`]|[^,)]*)"#).expect("valid"),
            // Python: [x =] pkg.mod.Class(<first argument>
            Regex::new(r#"(?m)^[ \t]*(?:([A-Za-z_]\w*)\s*=\s*)?([A-Za-z_]\w*(?:\.[A-Za-z_]\w*)*\.[A-Z]\w*)\(\s*(?:resource_name\s*=\s*)?(f?["'][^"']*["']|[^,)]*)"#).expect("valid"),
            // TS imports: import * as gcp from "@pulumi/gcp"
            Regex::new(r#"import\s+\*\s+as\s+(\w+)\s+from\s+["']@pulumi/([\w-]+)["']"#).expect("valid"),
            // Python imports: import pulumi_gcp as gcp
            Regex::new(r#"(?m)^\s*import\s+pulumi_(\w+)(?:\s+as\s+(\w+))?"#).expect("valid"),
            // A literal `name:` / `name=` argument
            Regex::new(r#"(?:^|[\s{,(])name\s*[:=]\s*["']([A-Za-z0-9][A-Za-z0-9._-]*)["']"#).expect("valid"),
            // A docker build context
            Regex::new(r#"context\s*[:=]\s*(?:\{\s*location\s*[:=]\s*)?["']([^"']+)["']"#).expect("valid"),
        )
    })
}

/// The text of a call's arguments, from just after `(` to its matching `)`.
fn args_from(src: &str, open: usize) -> String {
    let mut depth = 0i32;
    let mut end = src.len();
    let mut in_str: Option<char> = None;
    let bytes: Vec<char> = src[open..].chars().collect();
    let mut idx = open;
    for c in bytes {
        match in_str {
            Some(q) => {
                if c == q {
                    in_str = None;
                }
            }
            None => match c {
                '"' | '\'' | '`' => in_str = Some(c),
                '(' | '{' | '[' => depth += 1,
                ')' | '}' | ']' => {
                    depth -= 1;
                    if depth == 0 {
                        end = idx + c.len_utf8();
                        break;
                    }
                }
                _ => {}
            },
        }
        idx += c.len_utf8();
    }
    src[open..end.min(src.len())].to_string()
}

fn line_at(src: &str, byte: usize) -> u32 {
    (src[..byte.min(src.len())]
        .bytes()
        .filter(|b| *b == b'\n')
        .count()
        + 1) as u32
}

/// The `name` argument at the top level of a constructor's arguments
/// (`new X("id", { name: "api", env: [{ name: "PGHOST" }] })` is `api`).
fn top_level_name(re: &Regex, args: &str) -> Option<String> {
    for c in re.captures_iter(args) {
        let at = c.get(0)?.start();
        let mut depth = 0i32;
        let mut quote: Option<char> = None;
        for ch in args[..at].chars() {
            match quote {
                Some(q) if ch == q => quote = None,
                Some(_) => {}
                None => match ch {
                    '"' | '\'' | '`' => quote = Some(ch),
                    '(' | '{' | '[' => depth += 1,
                    ')' | '}' | ']' => depth -= 1,
                    _ => {}
                },
            }
        }
        // Inside `(` and the options object: depth 2; Python keyword: 1.
        if depth <= 2 {
            return Some(c[1].to_string());
        }
    }
    None
}

/// Variable names that say nothing about what a resource is.
const GENERIC_VARS: &[&str] = &[
    "instance",
    "bucket",
    "queue",
    "db",
    "database",
    "service",
    "svc",
    "job",
    "topic",
    "function",
    "fn",
    "cluster",
    "resource",
    "res",
    "r",
    "server",
    "app",
    "store",
    "cache",
    "repo",
    "repository",
    "sa",
];

/// File names that hold shared helpers, not one service each.
const GENERIC_FILES: &[&str] = &[
    "index",
    "main",
    "__main__",
    "util",
    "utils",
    "helpers",
    "helper",
    "lib",
    "common",
    "shared",
    "config",
    "model",
    "plan",
    "types",
    "network",
    "engine",
    "cloudrun",
    "cloudsql",
    "resources",
    "infra",
    "stack",
];

/// A resource's logical name from its first argument: a string literal, a
/// template literal without its placeholders (`${env}-api` is `api`), else
/// the variable it is assigned to, else the file it is declared in when
/// that file is one service's own (`src/compute/portal.ts`).
fn logical_name(arg: &str, var: Option<&str>, rel: &str) -> Option<String> {
    let a = arg.trim().trim_start_matches('f');
    if let Some(q) = a.chars().next().filter(|c| matches!(c, '"' | '\'' | '`')) {
        let inner = a.trim_matches(q);
        let mut out = String::new();
        let mut depth = 0;
        let mut chars = inner.chars().peekable();
        while let Some(c) = chars.next() {
            if (c == '$' && chars.peek() == Some(&'{'))
                || (c == '{' && q != '`' && a.starts_with("f"))
            {
                depth += 1;
                if c == '$' {
                    chars.next();
                }
            } else if c == '}' && depth > 0 {
                depth -= 1;
            } else if depth == 0 {
                out.push(c);
            }
        }
        let t = out
            .trim_matches(|c: char| c == '-' || c == '_' || c == '.' || c.is_whitespace())
            .to_string();
        if !t.is_empty() {
            return Some(t);
        }
    }
    // A file that is one service's own names it better than a variable.
    let stem = rel.rsplit('/').next()?.split('.').next()?;
    if !GENERIC_FILES.contains(&stem) {
        return Some(stem.to_string());
    }
    var.filter(|v| !GENERIC_VARS.contains(&v.to_ascii_lowercase().as_str()))
        .map(str::to_string)
}

/// Comments can contain quotes, brackets and examples of resource creation.
/// Preserve newlines and byte offsets for evidence. Quoted strings stay intact.
fn without_comments(src: &str, python: bool) -> String {
    static JS: OnceLock<Regex> = OnceLock::new();
    static PY: OnceLock<Regex> = OnceLock::new();
    let strings = r#"(?s)"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`(?:\\.|[^`\\])*`"#;
    let regex = if python {
        PY.get_or_init(|| Regex::new(&format!(r"{strings}|#[^\n]*")).unwrap())
    } else {
        JS.get_or_init(|| Regex::new(&format!(r"{strings}|//[^\n]*|/\*.*?\*/")).unwrap())
    };
    let mut masked = src.as_bytes().to_vec();
    for m in regex
        .find_iter(src)
        .filter(|m| m.as_str().starts_with(['#', '/']))
    {
        for byte in &mut masked[m.range()] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    }
    String::from_utf8(masked).expect("complete comments replaced with ASCII")
}

/// Constructor calls in a TS/JS or Python program file.
fn program_decls(rel: &str, src: &str, python: bool) -> Vec<Decl> {
    if !src.contains("pulumi") {
        return Vec::new();
    }
    let masked = without_comments(src, python);
    let src = masked.as_str();
    let (ts, py, ts_imp, py_imp, _, _) = res();
    let mut alias: BTreeMap<String, String> = BTreeMap::new();
    if python {
        for c in py_imp.captures_iter(src) {
            let pkg = c[1].replace('_', "-");
            let a = c
                .get(2)
                .map_or_else(|| format!("pulumi_{}", &c[1]), |m| m.as_str().to_string());
            alias.insert(a, pkg);
        }
    } else {
        for c in ts_imp.captures_iter(src) {
            alias.insert(c[1].to_string(), c[2].to_string());
        }
    }
    let re = if python { py } else { ts };
    let mut out = Vec::new();
    for c in re.captures_iter(src) {
        let path: Vec<&str> = c[2].split('.').collect();
        let Some((class, rest)) = path.split_last() else {
            continue;
        };
        let Some((head, module)) = rest.split_first() else {
            continue;
        };
        let Some(pkg) = alias.get(*head) else {
            continue;
        };
        let open = c.get(0).expect("match").start() + c[0].find('(').unwrap_or(0);
        let var = c.get(1).map(|m| m.as_str().to_string());
        let arg = c[3].trim();
        let computed = !arg.starts_with(['"', '\'', '`']) || arg.contains("${");
        let stem = rel
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .split('.')
            .next()
            .unwrap_or_default();
        let logical = logical_name(arg, var.as_deref(), rel);
        let logical =
            if computed && pkg == "gcp" && module == ["sql"] && !matches!(stem, "index" | "main") {
                match *class {
                    "DatabaseInstance" => Some(format!("{stem}-instance")),
                    "Database"
                        if logical
                            .as_deref()
                            .is_none_or(|name| name == stem || name == "db") =>
                    {
                        Some(format!("{stem}-db"))
                    }
                    _ => logical,
                }
            } else if computed
                && *class == "Job"
                && let Some((name, _)) = arg.split_once('(')
                && let Some(base) = name
                    .strip_suffix("JobName")
                    .filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric()))
            {
                Some(snake(base).replace('_', "-"))
            } else {
                logical
            };
        let Some(logical) = logical else {
            continue;
        };
        out.push(Decl {
            var,
            pkg: pkg.clone(),
            module: module.iter().map(|s| s.to_string()).collect(),
            class: class.to_string(),
            logical,
            args: args_from(src, open),
            file: rel.to_string(),
            line: Some(line_at(src, c.get(0).expect("match").start())),
        });
    }
    out
}

/// Resources of a YAML program (`resources:` in Pulumi.yaml).
fn yaml_decls(rel: &str, src: &str, doc: &serde_yaml_ng::Value) -> Vec<Decl> {
    let mut out = Vec::new();
    let Some(resources) = doc.get("resources").and_then(|r| r.as_mapping()) else {
        return out;
    };
    for (k, v) in resources {
        let (Some(logical), Some(ty)) = (k.as_str(), v.get("type").and_then(|t| t.as_str())) else {
            continue;
        };
        // `gcp:cloudrunv2:Service` or `aws:s3/bucket:Bucket`
        let parts: Vec<&str> = ty.split(':').collect();
        let [pkg, module, class] = parts[..] else {
            continue;
        };
        let module: Vec<String> = module
            .split('/')
            .next()
            .filter(|m| !m.is_empty() && *m != "index")
            .map(|m| vec![m.to_string()])
            .unwrap_or_default();
        let mut props = v
            .get("properties")
            .map(|p| serde_yaml_ng::to_string(p).unwrap_or_default())
            .unwrap_or_default();
        // YAML leaves the name unquoted; say it the way code does.
        if let Some(n) = v
            .get("properties")
            .and_then(|p| p.get("name"))
            .and_then(|n| n.as_str())
        {
            props = format!("name: \"{n}\"\n{props}");
        }
        out.push(Decl {
            var: Some(logical.to_string()),
            pkg: pkg.to_string(),
            module,
            class: class.to_string(),
            logical: logical.to_string(),
            args: props,
            file: rel.to_string(),
            line: line_of(src, &format!("{logical}:")),
        });
    }
    out
}

#[derive(serde::Deserialize)]
struct PreviewFile {
    #[serde(default)]
    steps: Vec<PreviewStep>,
    #[serde(default)]
    deployment: Option<ExportDeployment>,
}

#[derive(serde::Deserialize)]
struct PreviewStep {
    #[serde(default)]
    urn: Option<String>,
    #[serde(default, rename = "newState")]
    new_state: Option<UrnOnly>,
}

#[derive(serde::Deserialize)]
struct UrnOnly {
    #[serde(default)]
    urn: Option<String>,
}

#[derive(serde::Deserialize)]
struct ExportDeployment {
    #[serde(default)]
    resources: Vec<UrnOnly>,
}

/// `urn:pulumi:STACK::PROJECT::[PARENT$]TYPE::NAME` -> (stack, pkg, module, class, name).
fn parse_urn(urn: &str) -> Option<(String, String, Vec<String>, String, String)> {
    let rest = urn.strip_prefix("urn:pulumi:")?;
    let mut parts = rest.splitn(4, "::");
    let stack = parts.next()?.to_string();
    let _project = parts.next()?;
    let ty = parts.next()?;
    let name = parts.next()?.to_string();
    // Nested components: the resource's own type is the last `$` segment.
    let ty = ty.rsplit('$').next()?;
    let toks: Vec<&str> = ty.split(':').collect();
    let [pkg, module, class] = toks[..] else {
        return None;
    };
    if pkg == "pulumi" {
        return None;
    }
    let module: Vec<String> = module
        .split('/')
        .next()
        .filter(|m| !m.is_empty() && *m != "index")
        .map(|m| vec![m.to_string()])
        .unwrap_or_default();
    Some((stack, pkg.to_string(), module, class.to_string(), name))
}

/// Resources a preview or stack export in the project lists, by stack.
fn resolved(cx: &Context, dir: &str) -> Vec<(String, Decl)> {
    let mut out = Vec::new();
    for p in cx.files.all().iter().filter(|p| parent(p) == dir) {
        let n = p.rsplit('/').next().unwrap_or(p);
        if !(n.ends_with(".preview.json")
            || n.ends_with(".stack.json")
            || n.starts_with("stack-export"))
        {
            continue;
        }
        let Ok(src) = cx.files.read(p) else { continue };
        let Ok(file) = serde_json::from_str::<PreviewFile>(&src) else {
            continue;
        };
        let urns = file
            .steps
            .into_iter()
            .filter_map(|s| s.urn.or(s.new_state.and_then(|n| n.urn)))
            .chain(
                file.deployment
                    .into_iter()
                    .flat_map(|d| d.resources)
                    .filter_map(|r| r.urn),
            );
        for urn in urns {
            let Some((stack, pkg, module, class, name)) = parse_urn(&urn) else {
                continue;
            };
            out.push((
                stack,
                Decl {
                    var: None,
                    pkg,
                    module,
                    class,
                    logical: name,
                    args: String::new(),
                    file: p.clone(),
                    line: None,
                },
            ));
        }
    }
    out
}

/// Whether `args` references variable `var` (`var.x`, `var,`, `var)`…).
fn refers(args: &str, var: &str) -> bool {
    let mut from = 0;
    while let Some(i) = args[from..].find(var) {
        let at = from + i;
        let before = args[..at].chars().next_back();
        let after = args[at + var.len()..].chars().next();
        let ident =
            |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$');
        // `${var}` in YAML and `var.` / `var,` / `var)` in code.
        if !ident(before) && !ident(after) && !args[at + var.len()..].trim_start().starts_with(':')
        {
            return true;
        }
        from = at + var.len();
    }
    false
}

impl Extractor for Pulumi {
    fn name(&self) -> &'static str {
        "pulumi"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        let mut f = cx.fragment(self.name());
        let registry = Registry::get();
        static BINDING: OnceLock<Regex> = OnceLock::new();
        let binding = BINDING.get_or_init(|| {
            Regex::new(r"\binstance\s*[:=]\s*(?:\w+\.)*(\w+)\.(?:name|id)\b").unwrap()
        });

        let (_, _, _, _, name_re, ctx_re) = res();
        let projects: Vec<String> = cx
            .files
            .all()
            .iter()
            .filter(|p| matches!(p.rsplit('/').next(), Some("Pulumi.yaml" | "Pulumi.yml")))
            .cloned()
            .collect();
        for proj in projects {
            let Ok(src) = cx.files.read(&proj) else {
                continue;
            };
            let Ok(doc) = serde_yaml_ng::from_str::<serde_yaml_ng::Value>(&src) else {
                f.warn(
                    WarningCode::Unparsed,
                    &At::new(&proj, None),
                    "Pulumi.yaml does not parse",
                );
                continue;
            };
            let dir = parent(&proj).to_string();
            let runtime = match doc.get("runtime") {
                Some(serde_yaml_ng::Value::String(s)) => s.clone(),
                Some(v) => v
                    .get("name")
                    .and_then(|n| n.as_str())
                    .unwrap_or_default()
                    .to_string(),
                None => String::new(),
            };
            let main = doc
                .get("main")
                .and_then(|m| m.as_str())
                .and_then(|m| join(&dir, m.trim_end_matches('/')))
                // `main: index.ts` names the entry file: its directory is the program.
                .map(|m| {
                    if [".ts", ".js", ".mjs", ".py"].iter().any(|e| m.ends_with(e)) {
                        parent(&m).to_string()
                    } else {
                        m
                    }
                })
                .unwrap_or_else(|| dir.clone());
            let under =
                |p: &str| main.is_empty() || p == main || p.starts_with(&format!("{main}/"));
            let mut decls: Vec<Decl> = Vec::new();
            match runtime.as_str() {
                "nodejs" | "python" => {
                    let python = runtime == "python";

                    for p in cx.files.all().iter().filter(|p| under(p)).filter(|p| {
                        let code = if python {
                            p.ends_with(".py")
                                && !p.rsplit('/').next().unwrap_or("").starts_with("test_")
                        } else {
                            (p.ends_with(".ts") || p.ends_with(".js")) && !p.ends_with(".d.ts")
                        };
                        code && !p.contains(".test.") && !p.contains(".spec.")
                    }) {
                        if let Ok(s) = cx.files.read(p) {
                            decls.extend(program_decls(p, &s, python));
                        }
                    }
                }
                "yaml" => decls.extend(yaml_decls(&proj, &src, &doc)),
                other => f.warn(
                    WarningCode::FirstSeen,
                    &At::new(&proj, None),
                    format!("Pulumi runtime `{other}` is not read yet"),
                ),
            }
            // Resolved resources replace guesses: a part the program text
            // could not name is named here.
            let known: BTreeSet<String> = decls.iter().map(|d| d.logical.clone()).collect();
            for (_, d) in resolved(cx, &dir) {
                if !known.contains(&d.logical) {
                    decls.push(d);
                }
            }
            decls.sort_by(|a, b| (&a.file, a.line, &a.logical).cmp(&(&b.file, b.line, &b.logical)));
            decls.dedup_by(|a, b| a.logical == b.logical && a.class == b.class && a.pkg == b.pkg);
            if decls.is_empty() {
                continue;
            }

            // Types, kinds and names.
            struct Res {
                d: Decl,
                tf: Option<String>,
                kind: Option<Kind>,
                name: String,
            }
            let mut all: Vec<Res> = Vec::new();
            let mut providers: BTreeSet<String> = BTreeSet::new();
            for d in decls {
                let module: Vec<&str> = d.module.iter().map(String::as_str).collect();
                let tf = tf_type(&d.pkg, &module, &d.class)
                    .into_iter()
                    .find(|t| registry.resource(t).is_some());
                let mut kind = tf
                    .as_deref()
                    .and_then(|t| registry.resource(t))
                    .and_then(|r| r.part_kind());
                if tf.is_none()
                    && !matches!(
                        d.pkg.as_str(),
                        "docker" | "docker-build" | "random" | "pulumi" | "command" | "tls"
                    )
                {
                    f.warn(
                        WarningCode::FirstSeen,
                        &At::new(&d.file, d.line),
                        format!(
                            "Pulumi type {}.{}.{} is new to the registry",
                            d.pkg,
                            d.module.join("."),
                            d.class
                        ),
                    );
                }
                if tf.is_some() {
                    providers.insert(provider_of(&d.pkg).to_string());
                }
                let explicit = top_level_name(name_re, &d.args);
                if matches!(
                    tf.as_deref(),
                    Some(
                        "google_compute_global_forwarding_rule" | "google_compute_forwarding_rule"
                    )
                ) && !d.args.is_empty()
                    && explicit.is_none()
                    && !d
                        .args
                        .trim_start_matches('(')
                        .trim_start()
                        .starts_with(['"', '\'', '`'])
                {
                    // A computed proxy rule can share its file with application code
                    // or a migration job. A filename cannot identify that endpoint.
                    kind = None;
                    f.record(
                        crate::RecordKind::Config,
                        None,
                        "forwarding rule",
                        Some("Load balancer target unresolved".into()),
                        Vec::new(),
                        Source::Declared,
                        &At::new(&d.file, d.line),
                    );
                }
                let name = explicit.unwrap_or_else(|| d.logical.clone());
                all.push(Res { d, tf, kind, name });
            }
            let provider = providers
                .iter()
                .next()
                .cloned()
                .unwrap_or_else(|| "pulumi".into());

            // Images built in the program: variable -> build context.
            let mut images: BTreeMap<String, String> = BTreeMap::new();
            for r in all.iter().filter(|r| {
                matches!(r.d.pkg.as_str(), "docker" | "docker-build") && r.d.class == "Image"
            }) {
                if let Some(c) = ctx_re.captures(&r.d.args)
                    && let Some(ctx) = join(parent(&r.d.file), c[1].trim_end_matches('/'))
                {
                    let at = At::new(&r.d.file, r.d.line);
                    f.record(
                        crate::record::RecordKind::Build,
                        None,
                        r.name.clone(),
                        Some(ctx.clone()),
                        vec![],
                        Source::Declared,
                        &at,
                    );
                    if let Some(v) = &r.d.var {
                        images.insert(v.clone(), ctx);
                    }
                }
            }

            // Stacks: variants.
            let stack_files: Vec<String> = cx
                .files
                .all()
                .iter()
                .filter(|p| parent(p) == dir)
                .filter(|p| {
                    let n = p.rsplit('/').next().unwrap_or(p);
                    n.starts_with("Pulumi.")
                        && (n.ends_with(".yaml") || n.ends_with(".yml"))
                        && n != "Pulumi.yaml"
                        && n != "Pulumi.yml"
                })
                .cloned()
                .collect();
            let mut envs: Vec<Id> = Vec::new();
            for sf in &stack_files {
                let n = sf.rsplit('/').next().unwrap_or(sf);
                let stack = n
                    .trim_start_matches("Pulumi.")
                    .trim_end_matches(".yaml")
                    .trim_end_matches(".yml");
                let Ok(ssrc) = cx.files.read(sf) else {
                    continue;
                };
                let cfg: serde_yaml_ng::Value = serde_yaml_ng::from_str(&ssrc).unwrap_or_default();
                // Only placement keys; everything else may be a secret.
                let get = |k: &str| {
                    cfg.get("config")
                        .and_then(|c| c.get(k))
                        .and_then(|v| v.as_str())
                        .filter(|v| !v.is_empty())
                        .map(str::to_string)
                };
                let region = get(&format!(
                    "{}:region",
                    if provider == "google" {
                        "gcp"
                    } else {
                        &provider
                    }
                ))
                .or_else(|| get("gcp:region"))
                .or_else(|| get("aws:region"))
                .or_else(|| get("azure-native:location"));
                let account = get("gcp:project");
                let id = env_id(&provider, Some(stack));
                let e = f.environment(
                    id.clone(),
                    &format!("{provider} {stack}"),
                    Source::Declared,
                    &At::new(sf, Some(1)),
                );
                e.put("provider", Some(provider.clone()));
                e.put("stage", Some(stack.to_string()));
                e.put("region", region);
                e.put("account", account);
                envs.push(id);
            }
            if envs.is_empty() {
                let id = env_id(&provider, None);
                let e = f.environment(
                    id.clone(),
                    &provider,
                    Source::Declared,
                    &At::new(&proj, Some(1)),
                );
                e.put("provider", Some(provider.clone()));
                envs.push(id);
            }

            // Parts, with plumbing folded into what it references.
            let part_vars: Vec<_> = all
                .iter()
                .filter_map(|r| {
                    let k = r.kind?;
                    Some((
                        &r.d.file,
                        r.d.var.clone()?,
                        Id::from_name(k.family(), &r.name)?,
                    ))
                })
                .collect();
            let tool = Id::from_name(Family::Ext, "pulumi").expect("non-empty");
            for r in all.iter().filter(|r| r.kind.is_some()) {
                let kind = r.kind.expect("filtered");
                let Some(id) = Id::from_name(kind.family(), &r.name) else {
                    continue;
                };
                let at = At::new(&r.d.file, r.d.line);
                let code_dir = images
                    .iter()
                    .find(|(v, _)| refers(&r.d.args, v))
                    .map(|(_, c)| c.clone());
                let wired: BTreeSet<String> = part_vars
                    .iter()
                    .filter(|(file, v, pid)| {
                        *file == &r.d.file && *pid != id && refers(&r.d.args, v)
                    })
                    .map(|(_, _, pid)| pid.to_string())
                    .collect();
                let members: Vec<String> = all
                    .iter()
                    .filter(|o| o.d.file == r.d.file && o.kind.is_none() && o.tf.is_some())
                    .filter(|o| r.d.var.as_ref().is_some_and(|v| refers(&o.d.args, v)))
                    .map(|o| format!("{}.{}", o.tf.as_deref().unwrap_or("?"), o.d.logical))
                    .collect();
                let n = f.node(id.clone(), kind, &r.name, Source::Declared, &at);
                n.path = code_dir
                    .or_else(|| (!matches!(kind.family(), Family::Svc)).then(|| dir.clone()));
                n.attrs.insert(
                    "pulumi_type".into(),
                    format!("{}:{}:{}", r.d.pkg, r.d.module.join("/"), r.d.class),
                );
                match r.tf.as_deref() {
                    Some("google_sql_database_instance") => {
                        n.attrs.insert("storage".into(), "Cloud SQL instance");
                        if r.d.args.contains("POSTGRES_") {
                            n.attrs.insert("technology".into(), "postgres");
                        }
                    }
                    Some("google_sql_database") => {
                        n.attrs.insert("storage".into(), "logical database");
                        let var = binding
                            .captures(&r.d.args)
                            .and_then(|c| c.get(1))
                            .map(|m| m.as_str());
                        let backing = all
                            .iter()
                            .filter(|o| {
                                o.tf.as_deref() == Some("google_sql_database_instance")
                                    && var.is_some()
                                    && o.d.var.as_deref() == var
                            })
                            .collect::<Vec<_>>();
                        if let [db] = backing.as_slice()
                            && let Some(instance) = Id::from_name(Family::Store, &db.name)
                        {
                            n.attrs.insert("backing".into(), instance.to_string());
                            n.attrs
                                .insert("backing_basis".into(), "inferred instance reference");
                            if db.d.args.contains("POSTGRES_") {
                                n.attrs.insert("technology".into(), "postgres");
                            }
                        }
                    }
                    Some("google_cloud_tasks_queue") => {
                        n.attrs.insert("technology".into(), "cloud-tasks");
                    }
                    _ => (),
                }
                if !wired.is_empty() {
                    n.attrs.insert(
                        "wired".into(),
                        wired.into_iter().collect::<Vec<_>>().join(","),
                    );
                }
                for m in members {
                    if !n.members.contains(&m) {
                        n.members.push(m);
                    }
                }
                n.members.sort();
                for e in &envs {
                    let route = f.edge(&id, EdgeKind::RunsOn, e, Source::Declared, &at);
                    route.attrs.insert(
                        "status".into(),
                        if r.d.file.ends_with(".preview.json") {
                            "proposed"
                        } else {
                            "configured"
                        },
                    );
                }
                let first = At::new(&proj, Some(1));
                let t = f.node(
                    tool.clone(),
                    Kind::External,
                    "Pulumi",
                    Source::Declared,
                    &first,
                );
                t.layer = Some(DELIVERY.into());
                t.attrs.insert("category".into(), "iac");
                f.edge(&tool, EdgeKind::DeploysTo, &id, Source::Declared, &at)
                    .layer = Some(DELIVERY.into());
            }
        }
        Ok(f)
    }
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
    fn snake_case_and_types() {
        assert_eq!(snake("IAMMember"), "iam_member");
        assert_eq!(snake("DatabaseInstance"), "database_instance");
        assert_eq!(snake("BucketV2"), "bucket_v2");
        assert!(
            tf_type("gcp", &["sql"], "DatabaseInstance")
                .contains(&"google_sql_database_instance".to_string())
        );
        assert_eq!(tf_type("aws", &["rds"], "Instance")[0], "aws_db_instance");
    }

    #[test]
    fn a_typescript_program_with_two_stacks() {
        let canary = "canary-pulumi-secret-7c1d";
        let (_t, cx) = cx(&[
            ("infra/Pulumi.yaml", "name: shop\nruntime: nodejs\n"),
            (
                "infra/Pulumi.prod.yaml",
                &format!(
                    "config:\n  gcp:project: shop-prod\n  gcp:region: europe-west1\n  shop:dbPassword:\n    secure: {canary}\n  shop:apiKey: {canary}\n"
                ),
            ),
            (
                "infra/Pulumi.staging.yaml",
                "config:\n  gcp:project: shop-staging\n  gcp:region: europe-west1\n",
            ),
            (
                "infra/index.ts",
                r#"import * as gcp from "@pulumi/gcp";
import * as docker from "@pulumi/docker";

const db = new gcp.sql.DatabaseInstance("db", { databaseVersion: "POSTGRES_16" });
const events = new gcp.pubsub.Topic("events", { name: "order-events" });
const uploads = new gcp.storage.Bucket("uploads", { location: "EU" });
const image = new docker.Image("api-image", { imageName: "eu.gcr.io/shop/api", build: { context: "../api" } });
const sa = new gcp.serviceaccount.Account("api-sa", { accountId: "api" });
const api = new gcp.cloudrunv2.Service("api", {
  name: "shop-api",
  template: { serviceAccount: sa.email, containers: [{ image: image.imageName, envs: [{ name: "DB", value: db.connectionName }] }] },
});
new gcp.projects.IAMMember("api-sql", { member: api.uri, role: "roles/cloudsql.client" });
new gcp.pubsub.Subscription("events-sub", { topic: events.name });
"#,
            ),
            ("api/package.json", r#"{"name":"shop-api"}"#),
        ]);
        let f = Pulumi.extract(&cx).unwrap();
        let ids: BTreeSet<&str> = f.graph.nodes.iter().map(|n| n.id.as_str()).collect();
        for want in [
            "svc:shop-api",
            "store:db",
            "store:order-events",
            "store:uploads",
            "ext:pulumi",
        ] {
            assert!(ids.contains(want), "{want}: {ids:?}");
        }
        assert!(
            !ids.iter()
                .any(|i| i.contains("api-sa") || i.contains("api-sql")),
            "plumbing folds: {ids:?}"
        );
        let api = f
            .graph
            .nodes
            .iter()
            .find(|n| n.id.as_str() == "svc:shop-api")
            .unwrap();
        assert_eq!(api.kind, Kind::Service);
        assert_eq!(
            api.path.as_deref(),
            Some("api"),
            "runs the code its image is built from"
        );
        assert_eq!(api.attrs["wired"], "store:db");
        assert!(
            api.members
                .iter()
                .any(|m| m.starts_with("google_project_iam_member")),
            "{:?}",
            api.members
        );
        let envs: Vec<(&str, Option<&str>, Option<&str>)> = f
            .graph
            .variants
            .iter()
            .map(|e| (e.id.as_str(), e.stage(), e.account()))
            .collect();
        assert!(
            envs.contains(&("env:google-prod", Some("prod"), Some("shop-prod"))),
            "{envs:?}"
        );
        assert!(envs.contains(&("env:google-staging", Some("staging"), Some("shop-staging"))));
        let runs = f
            .graph
            .edges
            .iter()
            .filter(|e| e.from.as_str() == "svc:shop-api" && e.kind == EdgeKind::RunsOn)
            .count();
        assert_eq!(runs, 2, "every part runs on every stack");
        assert!(
            f.records
                .iter()
                .any(|r| r.kind == crate::record::RecordKind::Build
                    && r.detail.as_deref() == Some("api"))
        );
        assert!(!format!("{f:?}").contains(canary), "stack config leaked");
    }

    #[test]
    fn computed_resources_in_one_file_do_not_share_a_runtime_identity() {
        let (_tmp, cx) = cx(&[
            ("infra/Pulumi.yaml", "name: shop\nruntime: nodejs\n"),
            (
                "infra/database.ts",
                r#"
import * as gcp from "@pulumi/gcp";
const instance = new gcp.sql.DatabaseInstance(plan.name, {databaseVersion: "POSTGRES_16"});
const db = new gcp.sql.Database(config.name, {instance:instance.name});
"#,
            ),
            (
                "infra/checkout.ts",
                r#"
import * as gcp from "@pulumi/gcp";
const database = new gcp.sql.Database(`${serviceName(config)}-db`, {
    instance: args.instance.name,
    // This database's lifecycle isn't the job's lifecycle.
});
/* new gcp.sql.Database("obsolete", {}); */
const job = new gcp.cloudrunv2.Job(checkoutMigrateJobName(config), {
    template: { env: [{ name: "PGHOST", value: "secret-canary" }] },
});
new gcp.compute.GlobalForwardingRule(names.proxy, { target: proxy.id });
new gcp.compute.GlobalForwardingRule("public-ip", { target: proxy.id });
"#,
            ),
        ]);
        let f = Pulumi.extract(&cx).unwrap();
        let get = |name: &str| f.graph.nodes.iter().find(|n| n.id.as_str() == name);
        for id in ["store:database-db", "store:checkout-db"] {
            assert_eq!(get(id).unwrap().attrs["backing"], "store:database-instance");
        }
        assert_eq!(
            get("svc:checkout-migrate").unwrap().attrs["pulumi_type"],
            "gcp:cloudrunv2:Job"
        );
        assert_eq!(get("svc:public-ip").unwrap().kind, Kind::Entry);
        assert!(f.records.iter().any(|r| r.name == "forwarding rule"));
        for absent in ["store:pghost", "store:obsolete", "svc:checkout"] {
            assert!(get(absent).is_none());
        }
        assert!(!format!("{f:?}").contains("secret-canary"));
    }

    #[test]
    fn a_preview_names_what_the_program_computes() {
        let canary = "canary-preview-secret-31b";
        let preview = format!(
            r#"{{"steps":[
              {{"op":"create","urn":"urn:pulumi:prod::shop::gcp:cloudrunv2/service:Service::relay","newState":{{"inputs":{{"env":"{canary}"}}}}}},
              {{"op":"create","urn":"urn:pulumi:prod::shop::shop:index:Api$gcp:sql/databaseInstance:DatabaseInstance::orders-db","newState":{{"outputs":{{"password":"{canary}"}}}}}},
              {{"op":"same","urn":"urn:pulumi:prod::shop::pulumi:pulumi:Stack::shop-prod"}}
            ]}}"#
        );
        let (_t, cx) = cx(&[
            ("infra/Pulumi.yaml", "name: shop\nruntime: nodejs\n"),
            (
                "infra/Pulumi.prod.yaml",
                "config:\n  gcp:region: europe-west1\n",
            ),
            (
                "infra/index.ts",
                "import * as gcp from \"@pulumi/gcp\";\nexport function service(name: string) {\n  return new gcp.cloudrunv2.Service(name, {});\n}\n",
            ),
            ("infra/prod.preview.json", &preview),
        ]);
        let f = Pulumi.extract(&cx).unwrap();
        let ids: BTreeSet<&str> = f.graph.nodes.iter().map(|n| n.id.as_str()).collect();
        assert!(ids.contains("svc:relay"), "{ids:?}");
        assert!(
            ids.contains("store:orders-db"),
            "nested component types resolve: {ids:?}"
        );
        assert!(
            !ids.iter().any(|i| i.contains("shop-prod")),
            "the stack itself is no part"
        );
        assert!(!format!("{f:?}").contains(canary), "preview values leaked");
    }

    #[test]
    fn python_and_yaml_programs() {
        let (_t, cx) = cx(&[
            ("py/Pulumi.yaml", "name: jobs\nruntime:\n  name: python\n"),
            (
                "py/__main__.py",
                "import pulumi\nimport pulumi_aws as aws\n\nqueue = aws.sqs.Queue(\"jobs\")\nfn = aws.lambda_.Function(\"worker\", role=\"r\", environment={\"QUEUE\": queue.url})\n",
            ),
            (
                "yml/Pulumi.yaml",
                "name: site\nruntime: yaml\nresources:\n  site:\n    type: gcp:storage:Bucket\n    properties:\n      name: site-assets\n  cache:\n    type: gcp:redis:Instance\n",
            ),
        ]);
        let f = Pulumi.extract(&cx).unwrap();
        let ids: BTreeSet<&str> = f.graph.nodes.iter().map(|n| n.id.as_str()).collect();
        assert!(ids.contains("store:jobs"), "{ids:?}");
        assert!(
            ids.contains("store:site-assets") && ids.contains("store:cache"),
            "{ids:?}"
        );
    }
}
