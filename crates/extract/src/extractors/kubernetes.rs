//! Kubernetes manifests, Kustomize and Helm charts (E2.3).
//!
//! Every `.yaml`/`.yml` file that holds `apiVersion` and `kind` is read as a
//! (multi-document) manifest. What is drawn:
//! - **Workloads** (Deployment, StatefulSet, DaemonSet, Job, CronJob) become
//!   parts named by `metadata.name`. A workload whose first container runs a
//!   well-known image (`postgres`, `redis`, `nats`…) is that store; a CronJob
//!   or Job is a `function`; a DaemonSet, or a Deployment/StatefulSet that no
//!   Service selects, is a `worker`; one an Ingress routes `/` to is a
//!   `frontend`; anything else is a `service`.
//! - **Namespaces** become environments `env:kubernetes-<namespace>`
//!   (`default` when none is set); every workload `runs_on` its namespace.
//! - **Services and Ingresses** fold into the workloads they select. Each
//!   Ingress path is an `entry_point` record on its target. A path like
//!   `/webhooks/stripe` naming a known vendor is that vendor calling in.
//! - **ConfigMaps** are read for service addresses only (`catalog:9090`,
//!   `nats://nats:4222`): a workload whose env points at another workload's
//!   Service gets an inferred `calls` edge (stores are left to E3, but kept
//!   as an `addresses` attr). Values are never copied into output; keys that
//!   look secret, and values holding credentials (`user:pw@`), are skipped.
//! - **Secrets** contribute key *names* only (`secret_keys` attr on the
//!   workloads that mount them). Values are never read into output.
//! - Env var names a known vendor owns (`STRIPE_SECRET_KEY`) give an
//!   inferred `calls` edge to that vendor.
//!
//! What is not drawn, with an `inactive` warning: manifests in a directory
//! governed by a `kustomization.yaml` that does not list them, and
//! workloads with `replicas: 0`. Kustomize `namespace:` (including an
//! overlay's) overrides `metadata.namespace`.
//!
//! Helm: a directory with `Chart.yaml` is rendered with `helm template` when
//! `helm` is on `PATH`. Otherwise its plain-YAML templates are read as
//! manifests and templated ones get an `unparsed` warning.

use crate::extractors::compose::{is_compose_file, kind_for_image};
use crate::files::{join, parent, under};
use crate::record::RecordKind;
use crate::registry::{Registry, Role};
use crate::{At, Context, ExtractError, Extractor, Fragment, WarningCode, env_id, line_of};
use rosetta_ir::{EdgeKind, Family, Id, Kind, Source};
use serde_yaml_ng::Value;
use std::collections::{BTreeMap, BTreeSet};

pub struct Kubernetes;

const KUSTOMIZATIONS: &[&str] = &["kustomization.yaml", "kustomization.yml", "Kustomization"];
const WORKLOADS: &[&str] = &["Deployment", "StatefulSet", "DaemonSet", "Job", "CronJob"];

fn is_yaml(rel: &str) -> bool {
    rel.ends_with(".yaml") || rel.ends_with(".yml")
}

fn file_name(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

/// One Kubernetes object, located in the file that declares it.
struct Doc {
    file: String,
    /// Lines before the document in `file`; `None` when the text was
    /// rendered (Helm) and lines do not correspond.
    start: Option<u32>,
    text: String,
    value: Value,
    /// Namespaces it is applied to.
    namespaces: Vec<String>,
}

impl Doc {
    fn kind(&self) -> &str {
        self.value.get("kind").and_then(Value::as_str).unwrap_or("")
    }

    fn name(&self) -> Option<&str> {
        self.value
            .get("metadata")
            .and_then(|m| m.get("name"))
            .and_then(Value::as_str)
    }

    /// Where the first of `needles` appears, else the document's first line.
    fn at(&self, needles: &[&str]) -> At {
        match self.start {
            Some(s) => {
                let line = needles
                    .iter()
                    .find_map(|n| line_starting(&self.text, n))
                    .unwrap_or(1);
                At::new(&self.file, Some(s + line))
            }
            None => At::new(&self.file, None),
        }
    }

    fn shares_namespace(&self, other: &Doc) -> bool {
        self.namespaces.iter().any(|n| other.namespaces.contains(n))
    }
}

/// 1-based line of the first line that, ignoring indentation and a list
/// dash, starts with `needle` followed by a non-name character (so
/// `name: cart` does not match `name: cart-db`).
fn line_starting(text: &str, needle: &str) -> Option<u32> {
    text.lines()
        .position(|l| {
            let l = l.trim_start();
            let l = l.strip_prefix("- ").unwrap_or(l).trim_start();
            l.strip_prefix(needle).is_some_and(|rest| {
                !rest
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_alphanumeric() || "-_./".contains(c))
            })
        })
        .map(|i| i as u32 + 1)
}

/// A parsed `kustomization.yaml`.
struct Kustomization {
    dir: String,
    file: String,
    namespace: Option<String>,
    /// Repo paths of `resources`, `bases` and `components`.
    resources: Vec<String>,
    /// Repo paths of patch files: neither drawn nor flagged.
    patches: Vec<String>,
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_sequence)
        .map(|s| {
            s.iter()
                .filter_map(|x| match x {
                    Value::String(s) => Some(s.clone()),
                    other => other
                        .get("path")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_kustomization(rel: &str, src: &str) -> Option<Kustomization> {
    let v: Value = serde_yaml_ng::from_str(src).ok()?;
    let dir = parent(rel).to_string();
    let resolve = |keys: &[&str]| -> Vec<String> {
        keys.iter()
            .flat_map(|k| strings(v.get(*k)))
            .filter(|r| !r.contains("://") && !r.starts_with("github.com/"))
            .filter_map(|r| join(&dir, &r))
            .collect()
    };
    Some(Kustomization {
        namespace: v
            .get("namespace")
            .and_then(Value::as_str)
            .map(str::to_string),
        resources: resolve(&["resources", "bases", "components", "crds"]),
        patches: resolve(&["patches", "patchesStrategicMerge", "patchesJson6902"]),
        dir,
        file: rel.to_string(),
    })
}

/// The namespaces a kustomization's resources end up in: an overlay that
/// lists it overrides its own `namespace`.
fn effective_namespaces(ks: &[Kustomization], i: usize, depth: u32) -> Vec<Option<String>> {
    let k = &ks[i];
    let parents: Vec<usize> = ks
        .iter()
        .enumerate()
        .filter(|(j, p)| *j != i && p.resources.iter().any(|r| *r == k.dir || *r == k.file))
        .map(|(j, _)| j)
        .collect();
    if parents.is_empty() || depth > 8 {
        return vec![k.namespace.clone()];
    }
    let mut out: Vec<Option<String>> = parents
        .into_iter()
        .flat_map(|p| effective_namespaces(ks, p, depth + 1))
        .map(|ns| ns.or(k.namespace.clone()))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Split a multi-document YAML file into `(lines before, text)` chunks.
fn split_docs(src: &str) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    let mut start = 0u32;
    let mut cur = String::new();
    for (i, line) in src.lines().enumerate() {
        let t = line.trim_end();
        if t == "---" || t.starts_with("--- ") {
            out.push((start, std::mem::take(&mut cur)));
            start = i as u32 + 1;
            continue;
        }
        cur.push_str(line);
        cur.push('\n');
    }
    out.push((start, cur));
    out
}

/// Parse a manifest file's objects. `None` lines for rendered text.
fn parse_objects(
    f: &mut Fragment,
    file: &str,
    src: &str,
    rendered: bool,
) -> Vec<(Option<u32>, String, Value)> {
    let mut out = Vec::new();
    for (start, text) in split_docs(src) {
        let v: Value = match serde_yaml_ng::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                let line = (!rendered)
                    .then(|| e.location().map(|l| start + l.line() as u32))
                    .flatten();
                f.warn(
                    WarningCode::Unparsed,
                    &At::new(file, line),
                    "not valid YAML; manifest skipped",
                );
                continue;
            }
        };
        let start = (!rendered).then_some(start);
        if v.get("kind").and_then(Value::as_str) == Some("List") {
            for item in v
                .get("items")
                .and_then(Value::as_sequence)
                .into_iter()
                .flatten()
            {
                out.push((start, text.clone(), item.clone()));
            }
        } else if v.get("apiVersion").is_some() && v.get("kind").is_some() {
            out.push((start, text, v));
        }
    }
    out
}

fn helm_on_path() -> bool {
    std::env::var_os("PATH").is_some_and(|p| {
        std::env::split_paths(&p).any(|d| d.join("helm").is_file() || d.join("helm.exe").is_file())
    })
}

/// `helm template` output, split by `# Source:` into `(template file, text)`.
fn helm_render(cx: &Context, dir: &str, release: &str) -> Result<Vec<(String, String)>, String> {
    let out = std::process::Command::new("helm")
        .args(["template", release])
        .arg(cx.root.join(dir))
        .output()
        .map_err(|e| format!("could not run helm: {}", e.kind()))?;
    if !out.status.success() {
        // stderr may quote values; report only the exit status.
        return Err(format!("helm template failed ({})", out.status));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut docs = Vec::new();
    for (_, chunk) in split_docs(&text) {
        let source = chunk
            .lines()
            .find_map(|l| l.trim().strip_prefix("# Source: "))
            .map(|s| {
                let rest = s.split_once('/').map(|(_, r)| r).unwrap_or(s);
                join(dir, rest).unwrap_or_else(|| dir.to_string())
            })
            .unwrap_or_else(|| format!("{dir}/Chart.yaml"));
        docs.push((source, chunk));
    }
    Ok(docs)
}

/// Whether a ConfigMap key or env var name looks like it holds a secret.
fn secretish(key: &str) -> bool {
    let k = key.to_ascii_uppercase();
    [
        "SECRET",
        "PASSWORD",
        "PASSWD",
        "TOKEN",
        "KEY",
        "CREDENTIAL",
        "PRIVATE",
        "DSN",
    ]
    .iter()
    .any(|s| k.contains(s))
}

/// The host in a service address (`catalog:9090`, `nats://nats:4222`,
/// `http://api.shop.svc.cluster.local/v1`), if the value is one. Values that
/// carry credentials give nothing.
fn address_host(value: &str) -> Option<String> {
    let v = value.trim();
    if v.contains('@') || v.contains(char::is_whitespace) {
        return None;
    }
    let rest = match v.split_once("://") {
        Some((scheme, rest))
            if !scheme.is_empty()
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c)) =>
        {
            rest
        }
        Some(_) => return None,
        None => v,
    };
    let hostport = rest.split(['/', '?']).next()?;
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (hostport, None),
    };
    if port.is_some_and(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    // A bare word with no port and no scheme is not an address.
    if port.is_none() && !v.contains("://") && !host.contains('.') {
        return None;
    }
    let host = host.to_ascii_lowercase();
    let ok = !host.is_empty()
        && host
            .split('.')
            .all(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
    ok.then(|| host.split('.').next().unwrap_or(&host).to_string())
}

fn string_map(v: Option<&Value>) -> BTreeMap<String, String> {
    v.and_then(Value::as_mapping)
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| {
                    let k = k.as_str()?.to_string();
                    let v = match v {
                        Value::String(s) => s.clone(),
                        Value::Number(n) => n.to_string(),
                        Value::Bool(b) => b.to_string(),
                        _ => return None,
                    };
                    Some((k, v))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn keys(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_mapping)
        .map(|m| {
            m.keys()
                .filter_map(|k| k.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// The pod spec of a workload.
fn pod_spec(doc: &Doc) -> Option<&Value> {
    let spec = doc.value.get("spec")?;
    let template = if doc.kind() == "CronJob" {
        spec.get("jobTemplate")?.get("spec")?.get("template")?
    } else {
        spec.get("template")?
    };
    template.get("spec")
}

fn pod_labels(doc: &Doc) -> BTreeMap<String, String> {
    let spec = doc.value.get("spec");
    let template = if doc.kind() == "CronJob" {
        spec.and_then(|s| s.get("jobTemplate"))
            .and_then(|j| j.get("spec"))
            .and_then(|s| s.get("template"))
    } else {
        spec.and_then(|s| s.get("template"))
    };
    let mut labels = string_map(
        template
            .and_then(|t| t.get("metadata"))
            .and_then(|m| m.get("labels")),
    );
    if labels.is_empty() {
        labels = string_map(
            spec.and_then(|s| s.get("selector"))
                .and_then(|s| s.get("matchLabels")),
        );
    }
    labels
}

fn containers(doc: &Doc) -> Vec<&Value> {
    pod_spec(doc)
        .and_then(|p| p.get("containers"))
        .and_then(Value::as_sequence)
        .map(|s| s.iter().collect())
        .unwrap_or_default()
}

/// A drawn workload.
struct Workload {
    doc: usize,
    id: Id,
}

/// An address found in a workload's env: which env var, where, and the
/// Service host it names.
struct Address {
    env: String,
    host: String,
    at: At,
}

impl Extractor for Kubernetes {
    fn name(&self) -> &'static str {
        "kubernetes"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        let mut f = cx.fragment(self.name());

        // Kustomizations and Helm charts first: they decide what is live.
        let mut ks = Vec::new();
        for rel in cx.files.all() {
            if KUSTOMIZATIONS.contains(&file_name(rel)) {
                match cx.files.read(rel) {
                    Ok(src) => match parse_kustomization(rel, &src) {
                        Some(k) => ks.push(k),
                        None => f.warn(
                            WarningCode::Unparsed,
                            &At::new(rel.as_str(), None),
                            "not a valid kustomization",
                        ),
                    },
                    Err(e) => f.warn(
                        WarningCode::Refused,
                        &At::new(rel.as_str(), None),
                        e.to_string(),
                    ),
                }
            }
        }
        let ks_ns: Vec<Vec<Option<String>>> = (0..ks.len())
            .map(|i| effective_namespaces(&ks, i, 0))
            .collect();
        let charts: Vec<String> = cx
            .files
            .named("Chart.yaml")
            .map(|p| parent(p).to_string())
            .collect();
        let top_charts: Vec<&String> = charts
            .iter()
            .filter(|c| !charts.iter().any(|o| o != *c && under(c, o)))
            .collect();

        let mut docs: Vec<Doc> = Vec::new();
        let ns_of = |v: &Value, ks_ns: Option<&Vec<Option<String>>>| -> Vec<String> {
            let own = v
                .get("metadata")
                .and_then(|m| m.get("namespace"))
                .and_then(Value::as_str)
                .map(str::to_string);
            let mut out: Vec<String> = match ks_ns {
                Some(list) => list
                    .iter()
                    .map(|n| {
                        n.clone()
                            .or(own.clone())
                            .unwrap_or_else(|| "default".into())
                    })
                    .collect(),
                None => vec![own.unwrap_or_else(|| "default".into())],
            };
            out.sort();
            out.dedup();
            out
        };

        // Plain manifests.
        for rel in cx.files.all() {
            let rel = rel.as_str();
            if !is_yaml(rel)
                || is_compose_file(rel)
                || KUSTOMIZATIONS.contains(&file_name(rel))
                || charts.iter().any(|c| under(rel, c))
            {
                continue;
            }
            let src = match cx.files.read(rel) {
                Ok(s) => s,
                Err(_) => continue,
            };
            if !(src.contains("apiVersion") && src.contains("kind")) {
                continue;
            }
            // The nearest kustomization above the file governs it.
            let mut governing = None;
            let mut dir = parent(rel);
            loop {
                if let Some(i) = ks.iter().position(|k| k.dir == dir) {
                    governing = Some(i);
                    break;
                }
                if dir.is_empty() {
                    break;
                }
                dir = parent(dir);
            }
            if let Some(i) = governing {
                let k = &ks[i];
                if k.patches.iter().any(|p| p == rel) {
                    continue;
                }
                if !k.resources.iter().any(|r| under(rel, r)) {
                    let objs = parse_objects(&mut Fragment::new("", None), rel, &src, false);
                    if !objs.is_empty() {
                        f.warn(
                            WarningCode::Inactive,
                            &At::new(rel, Some(1)),
                            format!("not listed in {}: not deployed", k.file),
                        );
                    }
                    continue;
                }
            }
            for (start, text, value) in parse_objects(&mut f, rel, &src, false) {
                let namespaces = ns_of(&value, governing.map(|i| &ks_ns[i]));
                docs.push(Doc {
                    file: rel.to_string(),
                    start,
                    text,
                    value,
                    namespaces,
                });
            }
        }

        // Helm charts.
        let helm = !top_charts.is_empty() && helm_on_path();
        for dir in top_charts {
            let chart_file = format!("{dir}/Chart.yaml");
            let release = cx
                .files
                .read(&chart_file)
                .ok()
                .and_then(|s| crate::identity::declared_name("Chart.yaml", &s))
                .unwrap_or_else(|| "release".into());
            if helm {
                match helm_render(cx, dir, &release) {
                    Ok(rendered) => {
                        for (file, chunk) in rendered {
                            for (_, text, value) in parse_objects(&mut f, &file, &chunk, true) {
                                let namespaces = ns_of(&value, None);
                                docs.push(Doc {
                                    file: file.clone(),
                                    start: None,
                                    text,
                                    value,
                                    namespaces,
                                });
                            }
                        }
                    }
                    Err(msg) => f.warn(WarningCode::Unparsed, &At::new(&chart_file, None), msg),
                }
                continue;
            }
            let templates = format!("{dir}/templates");
            for rel in cx.files.under(&templates) {
                if !is_yaml(rel) {
                    continue;
                }
                let Ok(src) = cx.files.read(rel) else {
                    continue;
                };
                if src.contains("{{") {
                    f.warn(
                        WarningCode::Unparsed,
                        &At::new(rel, line_of(&src, "{{")),
                        "Helm template: needs `helm template`, and helm is not on PATH",
                    );
                    continue;
                }
                for (start, text, value) in parse_objects(&mut f, rel, &src, false) {
                    let namespaces = ns_of(&value, None);
                    docs.push(Doc {
                        file: rel.to_string(),
                        start,
                        text,
                        value,
                        namespaces,
                    });
                }
            }
        }

        self.draw(cx, &mut f, &docs);
        Ok(f)
    }
}

impl Kubernetes {
    fn draw(&self, _cx: &Context, f: &mut Fragment, docs: &[Doc]) {
        let registry = Registry::get();
        let of_kind = |k: &'static str| docs.iter().enumerate().filter(move |(_, d)| d.kind() == k);

        // Namespaces declared outright.
        for (_, d) in of_kind("Namespace") {
            if let Some(name) = d.name() {
                let at = d.at(&[&format!("name: {name}")]);
                let env = f.environment(
                    env_id("kubernetes", Some(name)),
                    &format!("kubernetes {name}"),
                    Source::Declared,
                    &at,
                );
                env.provider = Some("kubernetes".into());
            }
        }

        // ConfigMap addresses (key -> service host) and Secret key names.
        let mut cm_addrs: BTreeMap<(String, String), Vec<(String, String)>> = BTreeMap::new();
        let mut cm_keys: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
        for (_, d) in of_kind("ConfigMap") {
            let Some(name) = d.name() else { continue };
            let data = string_map(d.value.get("data"));
            for ns in &d.namespaces {
                let key = (ns.clone(), name.to_string());
                cm_keys.insert(key.clone(), data.keys().cloned().collect());
                let addrs: Vec<(String, String)> = data
                    .iter()
                    .filter(|(k, _)| !secretish(k))
                    .filter_map(|(k, v)| address_host(v).map(|h| (k.clone(), h)))
                    .collect();
                cm_addrs.insert(key, addrs);
            }
        }
        let mut secret_keys: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
        for (_, d) in of_kind("Secret") {
            let Some(name) = d.name() else { continue };
            let mut ks = keys(d.value.get("data"));
            ks.extend(keys(d.value.get("stringData")));
            ks.sort();
            ks.dedup();
            for ns in &d.namespaces {
                secret_keys.insert((ns.clone(), name.to_string()), ks.clone());
            }
        }

        // Services: name -> selected workload docs.
        let services: Vec<(usize, &Doc, BTreeMap<String, String>)> = of_kind("Service")
            .map(|(i, d)| {
                let sel = string_map(d.value.get("spec").and_then(|s| s.get("selector")));
                (i, d, sel)
            })
            .collect();
        let selects = |svc: &Doc, sel: &BTreeMap<String, String>, w: &Doc| {
            !sel.is_empty() && svc.shares_namespace(w) && {
                let labels = pod_labels(w);
                sel.iter().all(|(k, v)| labels.get(k) == Some(v))
            }
        };

        // Ingress backends: (ingress doc, path, host, service name).
        let mut routes: Vec<(usize, String, Option<String>, String)> = Vec::new();
        for (i, d) in of_kind("Ingress") {
            let spec = d.value.get("spec");
            let backend_svc = |b: &Value| {
                b.get("service")
                    .and_then(|s| s.get("name"))
                    .or_else(|| b.get("serviceName"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
            };
            if let Some(svc) = spec
                .and_then(|s| s.get("defaultBackend").or_else(|| s.get("backend")))
                .and_then(backend_svc)
            {
                routes.push((i, "/".into(), None, svc));
            }
            for rule in spec
                .and_then(|s| s.get("rules"))
                .and_then(Value::as_sequence)
                .into_iter()
                .flatten()
            {
                let host = rule.get("host").and_then(Value::as_str).map(str::to_string);
                for p in rule
                    .get("http")
                    .and_then(|h| h.get("paths"))
                    .and_then(Value::as_sequence)
                    .into_iter()
                    .flatten()
                {
                    let path = p.get("path").and_then(Value::as_str).unwrap_or("/");
                    if let Some(svc) = p.get("backend").and_then(backend_svc) {
                        routes.push((i, path.to_string(), host.clone(), svc));
                    }
                }
            }
        }
        let services_named =
            |name: &str, near: &Doc| -> Vec<&(usize, &Doc, BTreeMap<String, String>)> {
                let all: Vec<_> = services
                    .iter()
                    .filter(|(_, d, _)| d.name() == Some(name))
                    .collect();
                let close: Vec<_> = all
                    .iter()
                    .copied()
                    .filter(|(_, d, _)| d.shares_namespace(near))
                    .collect();
                if close.is_empty() { all } else { close }
            };

        // Workloads.
        let mut workloads: Vec<Workload> = Vec::new();
        for (i, d) in docs.iter().enumerate() {
            if !WORKLOADS.contains(&d.kind()) {
                continue;
            }
            let Some(name) = d.name() else { continue };
            let at = d.at(&[&format!("name: {name}")]);
            let replicas = d
                .value
                .get("spec")
                .and_then(|s| s.get("replicas"))
                .and_then(Value::as_u64);
            if replicas == Some(0) {
                f.warn(
                    WarningCode::Inactive,
                    &at,
                    format!("{} {name} has replicas: 0: not running", d.kind()),
                );
                continue;
            }
            let cs = containers(d);
            let image = cs
                .first()
                .and_then(|c| c.get("image"))
                .and_then(Value::as_str);
            let selected = services.iter().any(|(_, s, sel)| selects(s, sel, d));
            let at_root = routes.iter().any(|(_, path, _, svc)| {
                path == "/"
                    && services_named(svc, &docs[i])
                        .iter()
                        .any(|(_, s, sel)| selects(s, sel, d))
            });
            let kind = match image.map(kind_for_image) {
                Some(k) if k != Kind::Service => k,
                _ => match d.kind() {
                    "CronJob" | "Job" => Kind::Function,
                    "DaemonSet" => Kind::Worker,
                    _ if !selected => Kind::Worker,
                    _ if at_root => Kind::Frontend,
                    _ => Kind::Service,
                },
            };
            let Some(id) = Id::from_name(kind.family(), name) else {
                continue;
            };
            let node = f.node(id.clone(), kind, name, Source::Declared, &at);
            node.attrs.insert("k8s_kind".into(), d.kind().to_string());
            if let Some(img) = image {
                node.attrs.insert("image".into(), img.to_string());
            }
            if let Some(r) = replicas {
                node.attrs.insert("replicas".into(), r.to_string());
            }
            if let Some(s) = d
                .value
                .get("spec")
                .and_then(|s| s.get("schedule"))
                .and_then(Value::as_str)
            {
                node.attrs.insert("schedule".into(), s.to_string());
            }
            let ports: Vec<String> = cs
                .iter()
                .flat_map(|c| {
                    c.get("ports")
                        .and_then(Value::as_sequence)
                        .into_iter()
                        .flatten()
                })
                .filter_map(|p| p.get("containerPort").and_then(Value::as_u64))
                .map(|p| p.to_string())
                .collect();
            if !ports.is_empty() {
                node.attrs.insert("ports".into(), ports.join(","));
            }
            node.attrs
                .insert("namespace".into(), d.namespaces.join(","));
            for ns in &d.namespaces {
                let env = env_id("kubernetes", Some(ns));
                f.environment(
                    env.clone(),
                    &format!("kubernetes {ns}"),
                    Source::Declared,
                    &at,
                )
                .provider = Some("kubernetes".into());
                f.edge(&id, EdgeKind::RunsOn, &env, Source::Declared, &at);
            }
            workloads.push(Workload { doc: i, id });
        }
        let targets_of = |svc_name: &str, near: &Doc| -> Vec<&Workload> {
            let svcs = services_named(svc_name, near);
            workloads
                .iter()
                .filter(|w| svcs.iter().any(|(_, s, sel)| selects(s, sel, &docs[w.doc])))
                .collect()
        };

        // Ingress routes: entry points, and vendor webhooks calling in.
        for (i, path, host, svc) in &routes {
            let d = &docs[*i];
            let at = d.at(&[&format!("path: {path}"), &format!("name: {svc}")]);
            let name = format!("{}{path}", host.as_deref().unwrap_or(""));
            let vendor = path
                .to_ascii_lowercase()
                .contains("webhook")
                .then(|| {
                    path.split('/')
                        .filter(|s| !s.is_empty())
                        .find_map(|seg| registry.service(&seg.to_ascii_lowercase()))
                })
                .flatten()
                .filter(|s| s.role == Role::Vendor);
            for w in targets_of(svc, d) {
                f.record(
                    RecordKind::EntryPoint,
                    Some(&w.id),
                    name.clone(),
                    Some(format!(
                        "ingress {} -> service {svc}",
                        d.name().unwrap_or("?")
                    )),
                    Vec::new(),
                    Source::Declared,
                    &at,
                );
                if let Some(v) = vendor {
                    let kind = v.kind.unwrap_or(Kind::External);
                    if let Some(ext) = Id::from_name(kind.family(), &v.id) {
                        f.node(ext.clone(), kind, &v.name, Source::Inferred, &at);
                        f.edge(&ext, EdgeKind::Calls, &w.id, Source::Inferred, &at)
                            .label = Some("webhook".into());
                    }
                }
            }
        }

        // Env: addresses of other workloads, vendor env names, secret keys.
        for w in &workloads {
            let d = &docs[w.doc];
            let mut addrs: Vec<Address> = Vec::new();
            let mut vendor_envs: Vec<(String, At)> = Vec::new();
            let mut skeys: BTreeSet<String> = BTreeSet::new();
            for c in containers(d) {
                for e in c
                    .get("env")
                    .and_then(Value::as_sequence)
                    .into_iter()
                    .flatten()
                {
                    let Some(name) = e.get("name").and_then(Value::as_str) else {
                        continue;
                    };
                    let at = d.at(&[&format!("name: {name}")]);
                    vendor_envs.push((name.to_string(), at.clone()));
                    let from = e.get("valueFrom");
                    if let Some(r) = from.and_then(|v| v.get("secretKeyRef")) {
                        if let Some(k) = r.get("key").and_then(Value::as_str) {
                            skeys.insert(k.to_string());
                        }
                        continue;
                    }
                    if secretish(name) {
                        continue;
                    }
                    let host = match (e.get("value"), from.and_then(|v| v.get("configMapKeyRef"))) {
                        (Some(Value::String(v)), _) => address_host(v),
                        (_, Some(r)) => {
                            let cm = r.get("name").and_then(Value::as_str).unwrap_or("");
                            let key = r.get("key").and_then(Value::as_str).unwrap_or("");
                            d.namespaces.iter().find_map(|ns| {
                                cm_addrs
                                    .get(&(ns.clone(), cm.to_string()))?
                                    .iter()
                                    .find(|(k, _)| k == key)
                                    .map(|(_, h)| h.clone())
                            })
                        }
                        _ => None,
                    };
                    if let Some(host) = host {
                        addrs.push(Address {
                            env: name.to_string(),
                            host,
                            at,
                        });
                    }
                }
                for e in c
                    .get("envFrom")
                    .and_then(Value::as_sequence)
                    .into_iter()
                    .flatten()
                {
                    if let Some(cm) = e
                        .get("configMapRef")
                        .and_then(|r| r.get("name"))
                        .and_then(Value::as_str)
                    {
                        let at = d.at(&["configMapRef"]);
                        for ns in &d.namespaces {
                            let key = (ns.clone(), cm.to_string());
                            for k in cm_keys.get(&key).into_iter().flatten() {
                                vendor_envs.push((k.clone(), at.clone()));
                            }
                            for (k, h) in cm_addrs.get(&key).into_iter().flatten() {
                                addrs.push(Address {
                                    env: k.clone(),
                                    host: h.clone(),
                                    at: at.clone(),
                                });
                            }
                        }
                    }
                    if let Some(sec) = e
                        .get("secretRef")
                        .and_then(|r| r.get("name"))
                        .and_then(Value::as_str)
                    {
                        let at = d.at(&["secretRef"]);
                        for ns in &d.namespaces {
                            for k in secret_keys
                                .get(&(ns.clone(), sec.to_string()))
                                .into_iter()
                                .flatten()
                            {
                                skeys.insert(k.clone());
                                vendor_envs.push((k.clone(), at.clone()));
                            }
                        }
                    }
                }
            }

            let mut store_addrs: BTreeSet<String> = BTreeSet::new();
            for a in &addrs {
                for t in targets_of(&a.host, d) {
                    if t.id == w.id {
                        continue;
                    }
                    if t.id.family() == Family::Svc {
                        f.edge(&w.id, EdgeKind::Calls, &t.id, Source::Inferred, &a.at);
                    } else {
                        store_addrs.insert(format!("{}={}", a.env, t.id));
                    }
                }
            }
            for (name, at) in &vendor_envs {
                f.record(
                    crate::RecordKind::Config,
                    Some(&w.id),
                    name.clone(),
                    registry.for_env(name).map(|s| s.id.clone()),
                    Vec::new(),
                    Source::Declared,
                    at,
                );
            }
            let mut vendors: Vec<(&str, &At)> = Vec::new();
            for (name, at) in &vendor_envs {
                if let Some(s) = registry.for_env(name).filter(|s| s.role == Role::Vendor)
                    && !vendors.iter().any(|(id, _)| *id == s.id)
                {
                    vendors.push((&s.id, at));
                }
            }
            for (vid, at) in vendors {
                let Some(s) = registry.service(vid) else {
                    continue;
                };
                let kind = s.kind.unwrap_or(Kind::External);
                let Some(ext) = Id::from_name(kind.family(), &s.id) else {
                    continue;
                };
                f.node(ext.clone(), kind, &s.name, Source::Inferred, at);
                f.edge(&w.id, EdgeKind::Calls, &ext, Source::Inferred, at);
            }
            let Some(node) = f.graph.nodes.iter_mut().find(|n| n.id == w.id) else {
                continue;
            };
            if !store_addrs.is_empty() {
                node.attrs.insert(
                    "addresses".into(),
                    store_addrs.into_iter().collect::<Vec<_>>().join(","),
                );
            }
            if !skeys.is_empty() {
                node.attrs.insert(
                    "secret_keys".into(),
                    skeys.into_iter().collect::<Vec<_>>().join(","),
                );
            }
        }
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

    fn ids(f: &Fragment) -> Vec<&str> {
        let mut v: Vec<&str> = f.graph.nodes.iter().map(|n| n.id.as_str()).collect();
        v.sort();
        v
    }

    fn edges(f: &Fragment) -> Vec<String> {
        let mut v: Vec<String> = f
            .graph
            .edges
            .iter()
            .map(|e| format!("{} -{}-> {}", e.from, e.kind, e.to))
            .collect();
        v.sort();
        v
    }

    const API: &str = "apiVersion: apps/v1
kind: Deployment
metadata:
  name: api
spec:
  replicas: 2
  selector:
    matchLabels: {app: api}
  template:
    metadata:
      labels: {app: api}
    spec:
      containers:
        - name: api
          image: acme/api
          ports:
            - containerPort: 8080
          envFrom:
            - configMapRef: {name: addrs}
          env:
            - name: STRIPE_API_KEY
              valueFrom: {secretKeyRef: {name: creds, key: STRIPE_API_KEY}}
            - name: DB_PASSWORD
              value: ROSETTA-CANARY-test
---
apiVersion: v1
kind: Service
metadata:
  name: api
spec:
  selector: {app: api}
  ports: [{port: 80}]
";

    const USERS: &str = "apiVersion: apps/v1
kind: StatefulSet
metadata:
  name: users
spec:
  selector:
    matchLabels: {app: users}
  template:
    metadata:
      labels: {app: users}
    spec:
      containers:
        - name: users
          image: example/users:1
---
apiVersion: v1
kind: Service
metadata:
  name: users
spec:
  selector: {app: users}
---
apiVersion: apps/v1
kind: StatefulSet
metadata:
  name: db
spec:
  selector:
    matchLabels: {app: db}
  template:
    metadata:
      labels: {app: db}
    spec:
      containers:
        - name: pg
          image: postgres:16
---
apiVersion: v1
kind: Service
metadata:
  name: db
spec:
  selector: {app: db}
";

    const CONFIG: &str = "apiVersion: v1
kind: ConfigMap
metadata:
  name: addrs
data:
  USERS_ADDR: \"users:9090\"
  DB_URL: \"postgres://db:5432/app\"
  ADMIN_TOKEN: \"users:1\"
  OTHER: \"plain words\"
---
apiVersion: v1
kind: Secret
metadata:
  name: creds
stringData:
  STRIPE_API_KEY: ROSETTA-CANARY-secret
---
apiVersion: batch/v1
kind: CronJob
metadata:
  name: nightly
spec:
  schedule: \"0 3 * * *\"
  jobTemplate:
    spec:
      template:
        spec:
          containers:
            - name: nightly
              image: acme/nightly
---
apiVersion: networking.k8s.io/v1
kind: Ingress
metadata:
  name: edge
spec:
  rules:
    - host: shop.example
      http:
        paths:
          - path: /
            pathType: Prefix
            backend: {service: {name: api, port: {number: 80}}}
          - path: /webhooks/stripe
            pathType: Prefix
            backend: {service: {name: api, port: {number: 80}}}
";

    #[test]
    fn workloads_services_ingress_and_env() {
        let (_t, cx) = cx(&[
            ("k8s/api.yaml", API),
            ("k8s/users.yaml", USERS),
            ("k8s/config.yaml", CONFIG),
            (
                "k8s/old.yaml",
                "apiVersion: apps/v1\nkind: Deployment\nmetadata:\n  name: old\n",
            ),
            (
                "k8s/kustomization.yaml",
                "namespace: shop\nresources: [api.yaml, users.yaml, config.yaml]\n",
            ),
        ]);
        let f = Kubernetes.extract(&cx).unwrap();
        assert_eq!(
            ids(&f),
            [
                "ext:stripe",
                "store:db",
                "svc:api",
                "svc:nightly",
                "svc:users"
            ]
        );
        let node = |id: &str| f.graph.nodes.iter().find(|n| n.id.as_str() == id).unwrap();
        assert_eq!(node("svc:api").kind, Kind::Frontend);
        assert_eq!(node("svc:users").kind, Kind::Service);
        assert_eq!(node("store:db").kind, Kind::Datastore);
        assert_eq!(node("svc:nightly").kind, Kind::Function);
        assert_eq!(node("svc:nightly").attrs["schedule"], "0 3 * * *");
        assert_eq!(node("svc:api").attrs["ports"], "8080");
        assert_eq!(node("svc:api").attrs["secret_keys"], "STRIPE_API_KEY");
        assert_eq!(node("svc:api").attrs["addresses"], "DB_URL=store:db");
        assert_eq!(node("svc:api").provenance[0].evidence[0].line, Some(4));
        assert_eq!(
            edges(&f),
            [
                "ext:stripe -calls-> svc:api",
                "store:db -runs_on-> env:kubernetes-shop",
                "svc:api -calls-> ext:stripe",
                "svc:api -calls-> svc:users",
                "svc:api -runs_on-> env:kubernetes-shop",
                "svc:nightly -runs_on-> env:kubernetes-shop",
                "svc:users -runs_on-> env:kubernetes-shop",
            ]
        );
        let calls = f
            .graph
            .edges
            .iter()
            .find(|e| e.to.as_str() == "svc:users")
            .unwrap();
        assert_eq!(calls.provenance[0].source, Source::Inferred);
        assert_eq!(calls.provenance[0].evidence[0].line, Some(19));
        let of = |k: crate::RecordKind| -> Vec<&crate::Record> {
            f.records.iter().filter(|r| r.kind == k).collect()
        };
        let entry: Vec<&str> = of(crate::RecordKind::EntryPoint)
            .iter()
            .map(|r| r.name.as_str())
            .collect();
        assert_eq!(entry, ["shop.example/", "shop.example/webhooks/stripe"]);
        assert_eq!(
            of(crate::RecordKind::EntryPoint)[0].evidence.file,
            "k8s/config.yaml"
        );
        let config: Vec<&str> = of(crate::RecordKind::Config)
            .iter()
            .map(|r| r.name.as_str())
            .collect();
        assert!(config.contains(&"STRIPE_API_KEY") && config.contains(&"DB_URL"));
        assert_eq!(f.warnings.len(), 1);
        assert_eq!(f.warnings[0].code, WarningCode::Inactive);
        assert_eq!(f.warnings[0].file, "k8s/old.yaml");
        assert!(!format!("{f:?}").contains("ROSETTA-CANARY"));
    }

    #[test]
    fn worker_scaled_to_zero_and_overlay_namespaces() {
        let (_t, cx) = cx(&[
            (
                "base/jobs.yaml",
                "apiVersion: apps/v1\nkind: Deployment\nmetadata:\n  name: jobs\nspec:\n  template:\n    spec:\n      containers:\n        - image: acme/jobs\n---\napiVersion: apps/v1\nkind: Deployment\nmetadata:\n  name: legacy\nspec:\n  replicas: 0\n",
            ),
            ("base/kustomization.yaml", "resources:\n  - jobs.yaml\n"),
            (
                "overlays/prod/kustomization.yaml",
                "namespace: prod\nresources: [../../base]\n",
            ),
            (
                "overlays/staging/kustomization.yaml",
                "namespace: staging\nresources:\n  - ../../base\npatches:\n  - path: patch.yaml\n",
            ),
            (
                "overlays/staging/patch.yaml",
                "apiVersion: apps/v1\nkind: Deployment\nmetadata:\n  name: jobs\nspec:\n  replicas: 1\n",
            ),
        ]);
        let f = Kubernetes.extract(&cx).unwrap();
        assert_eq!(ids(&f), ["svc:jobs"]);
        assert_eq!(f.graph.nodes[0].kind, Kind::Worker);
        assert_eq!(
            edges(&f),
            [
                "svc:jobs -runs_on-> env:kubernetes-prod",
                "svc:jobs -runs_on-> env:kubernetes-staging",
            ]
        );
        assert_eq!(f.warnings.len(), 1);
        assert_eq!(f.warnings[0].line, Some(14));
    }

    #[test]
    fn helm_templates_without_helm() {
        if helm_on_path() {
            return;
        }
        let (_t, cx) = cx(&[
            ("chart/Chart.yaml", "apiVersion: v2\nname: web\n"),
            ("chart/values.yaml", "token: ROSETTA-CANARY-values\n"),
            (
                "chart/templates/deploy.yaml",
                "apiVersion: apps/v1\nkind: Deployment\nmetadata:\n  name: {{ .Release.Name }}\n",
            ),
            (
                "chart/templates/cron.yaml",
                "apiVersion: batch/v1\nkind: CronJob\nmetadata:\n  name: sweep\nspec:\n  schedule: \"@daily\"\n",
            ),
        ]);
        let f = Kubernetes.extract(&cx).unwrap();
        assert_eq!(ids(&f), ["svc:sweep"]);
        assert_eq!(f.warnings[0].code, WarningCode::Unparsed);
        assert_eq!(f.warnings[0].file, "chart/templates/deploy.yaml");
        assert!(!format!("{f:?}").contains("ROSETTA-CANARY"));
    }

    #[test]
    fn addresses() {
        assert_eq!(address_host("catalog:9090").as_deref(), Some("catalog"));
        assert_eq!(address_host("nats://nats:4222").as_deref(), Some("nats"));
        assert_eq!(
            address_host("http://api.shop.svc.cluster.local/v1").as_deref(),
            Some("api")
        );
        assert_eq!(address_host("postgres://u:pw@db:5432/x"), None);
        assert_eq!(address_host("catalog"), None);
        assert_eq!(address_host("a b"), None);
        assert_eq!(address_host("x:y"), None);
    }
}
