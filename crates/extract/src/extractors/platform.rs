//! Platform configs (E2.5): where parts are hosted when a PaaS runs them.
//!
//! Each platform file yields the parts it deploys and a `runs_on` edge to
//! `env:<provider>` (or `env:<provider>-<stage>` when the file names a
//! stage), with `provider` set on the environment:
//!
//! - `vercel.json`: the app in its directory (a frontend), `crons` as an
//!   `svc:vercel-cron` entry part that calls the app, plus entry-point
//!   records on the app. A Next.js app with only `next.config.*` and no
//!   other hosting config is inferred to run on Vercel.
//! - `fly.toml` / `fly.<stage>.toml`: the `app`, its `primary_region` and
//!   `[processes]`; an app with processes but no HTTP service is a worker.
//! - `netlify.toml`: the site and the functions in its functions directory.
//! - `wrangler.toml` / `wrangler.json(c)`: the Worker, its KV, R2, D1,
//!   Queues and Durable Object bindings as stores with reads/writes (or
//!   publishes/consumes) edges, service bindings as calls.
//! - `render.yaml`: services and databases, with `fromDatabase` /
//!   `fromService` env references as edges.
//! - `serverless.yml`: functions, with `sqs`/`sns`/`s3` events as edges and
//!   `http`/`schedule` events as entry-point records.
//! - `firebase.json`: hosting sites, functions codebases, Firestore,
//!   Storage and the Realtime Database.
//! - `supabase/config.toml`: the project's Postgres, Storage (buckets as
//!   members), Auth (an external part; its SMTP host is a `calls` edge to
//!   the mail vendor when the registry knows it) and every function under
//!   `supabase/functions/`. Local CLI ports are ignored.
//! - `Procfile`: process types on the app; Heroku hosting is inferred.
//!
//! Parts in a directory with a manifest or Dockerfile take that unit's ID
//! (see [`crate::unit`]); others take the name the platform file declares.
//! Env values are never read.
//!
//! Platform `runs_on` edges distinguish `status = configured` for a declared
//! target from `status = proposed` for inferred hosting such as a standalone
//! Next.js config. Named Wrangler environments add separate stage targets.
//! Neither status confirms a live deployment.

use crate::files::{join, parent};
use crate::line_of;
use crate::registry::{Registry, Role};
use crate::unit::{Unit, in_dir, literal_part, owner_of, unit_at};
use crate::{At, Context, ExtractError, Extractor, Fragment, RecordKind, WarningCode, env_id};
use rosetta_ir::{EdgeKind, Family, Fingerprint, Id, Kind, Source, mint};
use serde_json::Value as Json;
use serde_yaml_ng::Value as Yaml;

pub struct Platform;

/// Human name for a provider's environment.
pub fn provider_name(provider: &str) -> &str {
    match provider {
        "vercel" => "Vercel",
        "fly" => "Fly.io",
        "netlify" => "Netlify",
        "cloudflare" => "Cloudflare",
        "render" => "Render",
        "aws" => "AWS",
        "gcp" => "Google Cloud",
        "azure" => "Azure",
        "firebase" => "Firebase",
        "supabase" => "Supabase",
        "heroku" => "Heroku",
        "k8s" => "Kubernetes",
        "expo" => "Expo",
        "github" => "GitHub",
        other => other,
    }
}

/// Add (or extend) `env:<provider>[-<stage>]` with its provider, stage and region.
pub fn host_env(
    f: &mut Fragment,
    provider: &str,
    stage: Option<&str>,
    region: Option<&str>,
    source: Source,
    at: &At,
) -> Id {
    let id = env_id(provider, stage);
    let name = match stage {
        Some(s) => format!("{} {s}", provider_name(provider)),
        None => provider_name(provider).to_string(),
    };
    let e = f.environment(id.clone(), &name, source, at);
    e.put("provider", Some(provider.to_string()));
    if e.stage().is_none() {
        e.put("stage", stage.map(str::to_string));
    }
    if e.region().is_none() {
        e.put("region", region.map(str::to_string));
    }
    id
}

fn host(
    f: &mut Fragment,
    part: &Id,
    provider: &str,
    stage: Option<&str>,
    region: Option<&str>,
    source: Source,
    at: &At,
) {
    let env = host_env(f, provider, stage, region, source, at);
    let e = f.edge(part, EdgeKind::RunsOn, &env, source, at);
    e.attrs.insert(
        "status".into(),
        if source == Source::Inferred {
            "proposed"
        } else {
            "configured"
        },
    );
}

/// Platform config files this extractor reads.
pub fn is_platform_file(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    matches!(
        name,
        "vercel.json"
            | "netlify.toml"
            | "wrangler.toml"
            | "wrangler.json"
            | "wrangler.jsonc"
            | "render.yaml"
            | "render.yml"
            | "serverless.yml"
            | "serverless.yaml"
            | "firebase.json"
            | "Procfile"
    ) || is_fly_file(rel)
        || rel == "supabase/config.toml"
        || rel.ends_with("/supabase/config.toml")
}

fn is_fly_file(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name == "fly.toml" || name.starts_with("fly.") && name.ends_with(".toml")
}

fn is_next_config(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    [
        "next.config.js",
        "next.config.mjs",
        "next.config.cjs",
        "next.config.ts",
    ]
    .contains(&name)
}

/// Strip `//` and `/* */` comments and trailing commas from JSONC.
pub fn strip_jsonc(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let b: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut in_str = false;
    while i < b.len() {
        let c = b[i];
        if in_str {
            out.push(c);
            if c == '\\' && i + 1 < b.len() {
                out.push(b[i + 1]);
                i += 2;
                continue;
            }
            if c == '"' {
                in_str = false;
            }
            i += 1;
        } else if c == '"' {
            in_str = true;
            out.push(c);
            i += 1;
        } else if c == '/' && b.get(i + 1) == Some(&'/') {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && b.get(i + 1) == Some(&'*') {
            i += 2;
            while i < b.len() && !(b[i] == '*' && b.get(i + 1) == Some(&'/')) {
                if b[i] == '\n' {
                    out.push('\n');
                }
                i += 1;
            }
            i += 2;
        } else {
            out.push(c);
            i += 1;
        }
    }
    drop_trailing_commas(&out)
}

/// Remove commas that directly precede `}` or `]` (outside strings).
fn drop_trailing_commas(src: &str) -> String {
    let b: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut in_str = false;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if in_str {
            out.push(c);
            if c == '\\' && i + 1 < b.len() {
                out.push(b[i + 1]);
                i += 2;
                continue;
            }
            in_str = c != '"';
        } else if c == '"' {
            in_str = true;
            out.push(c);
        } else if c == ',' {
            let next = b[i + 1..].iter().find(|c| !c.is_whitespace());
            if !matches!(next, Some('}') | Some(']')) {
                out.push(c);
            }
        } else {
            out.push(c);
        }
        i += 1;
    }
    out
}

/// The part a platform file describes: the unit in `dir` when there is
/// one, else an ID from the declared name, else a hash of the file.
fn part_for(
    cx: &Context,
    dir: &str,
    declared: Option<&str>,
    src: &str,
) -> (Id, String, Option<Unit>) {
    if let Some(u) = unit_at(cx, dir) {
        return (u.id.clone(), u.name.clone(), Some(u));
    }
    let id = mint(Family::Svc, declared, &Fingerprint::of(src));
    let name = declared
        .map(str::to_string)
        .or_else(|| dir.rsplit('/').next().map(str::to_string))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "app".into());
    (id, name, None)
}

fn store_id(name: &str) -> Option<Id> {
    Id::from_name(Family::Store, name)
}

fn svc_id(name: &str) -> Option<Id> {
    Id::from_name(Family::Svc, name)
}

/// A literal (no `${…}`) string, or `None`.
fn literal(s: &str) -> Option<&str> {
    (!s.contains("${") && !s.trim().is_empty()).then_some(s.trim())
}

impl Extractor for Platform {
    fn name(&self) -> &'static str {
        "platform"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        let mut f = cx.fragment(self.name());
        let files: Vec<&str> = cx
            .files
            .all()
            .iter()
            .map(String::as_str)
            .filter(|p| is_platform_file(p) || is_next_config(p))
            .collect();
        for rel in files {
            let src = match cx.files.read(rel) {
                Ok(s) => s,
                Err(e) => {
                    f.warn(WarningCode::Refused, &At::new(rel, None), e.to_string());
                    continue;
                }
            };
            let name = rel.rsplit('/').next().unwrap_or(rel);
            let r = match name {
                "vercel.json" => vercel(&mut f, cx, rel, &src),
                "netlify.toml" => netlify(&mut f, cx, rel, &src),
                "wrangler.toml" | "wrangler.json" | "wrangler.jsonc" => {
                    wrangler(&mut f, cx, rel, &src)
                }
                "render.yaml" | "render.yml" => render(&mut f, rel, &src),
                "serverless.yml" | "serverless.yaml" => serverless(&mut f, rel, &src),
                "firebase.json" => firebase(&mut f, cx, rel, &src),
                "Procfile" => {
                    procfile(&mut f, cx, rel, &src);
                    Ok(())
                }
                "config.toml" => supabase(&mut f, cx, rel, &src),
                _ if is_fly_file(rel) => fly(&mut f, cx, rel, &src),
                _ if is_next_config(rel) => {
                    next_on_vercel(&mut f, cx, rel, &src);
                    Ok(())
                }
                _ => Ok(()),
            };
            if let Err(msg) = r {
                f.warn(WarningCode::Unparsed, &At::new(rel, None), msg);
            }
        }
        Ok(f)
    }
}

fn parse_json(src: &str) -> Result<Json, String> {
    serde_json::from_str(src).map_err(|e| format!("not valid JSON: {e}"))
}

fn parse_toml(src: &str) -> Result<toml::Table, String> {
    src.parse::<toml::Table>()
        .map_err(|e| format!("not valid TOML: {}", e.message()))
}

fn parse_yaml(src: &str) -> Result<Yaml, String> {
    serde_yaml_ng::from_str(src).map_err(|e| format!("not valid YAML: {e}"))
}

// ── Vercel ──────────────────────────────────────────────────────────────────

fn vercel(f: &mut Fragment, cx: &Context, rel: &str, src: &str) -> Result<(), String> {
    let v = parse_json(src)?;
    let dir = parent(rel);
    let declared = v.get("name").and_then(Json::as_str);
    let (id, name, unit) = part_for(cx, dir, declared, src);
    let framework = v.get("framework").and_then(Json::as_str);
    let has_next = ["js", "mjs", "cjs", "ts"]
        .iter()
        .any(|e| cx.files.contains(&in_dir(dir, &format!("next.config.{e}"))));
    let kind = if framework.is_some()
        || has_next
        || unit.as_ref().is_some_and(|u| u.kind == Kind::Frontend)
    {
        Kind::Frontend
    } else {
        Kind::Function
    };
    let at = At::new(
        rel,
        line_of(src, "\"framework\"")
            .or(line_of(src, "\"name\""))
            .or(Some(1)),
    );
    let node = f.node(id.clone(), kind, &name, Source::Declared, &at);
    node.path = Some(dir.to_string());
    if let Some(fw) = framework {
        node.attrs.insert("framework".into(), fw.to_string());
    }
    let regions: Vec<&str> = v
        .get("regions")
        .and_then(Json::as_array)
        .map(|a| a.iter().filter_map(Json::as_str).collect())
        .unwrap_or_default();
    if !regions.is_empty() {
        node.attrs.insert("regions".into(), regions.join(","));
    }
    host(
        f,
        &id,
        "vercel",
        None,
        (regions.len() == 1).then(|| regions[0]),
        Source::Declared,
        &at,
    );

    let crons = v.get("crons").and_then(Json::as_array);
    for c in crons.into_iter().flatten() {
        let Some(path) = c.get("path").and_then(Json::as_str) else {
            continue;
        };
        let schedule = c.get("schedule").and_then(Json::as_str);
        let cat = At::new(rel, line_of(src, &format!("\"{path}\"")));
        let cron = svc_id("vercel-cron").expect("valid");
        f.node(
            cron.clone(),
            Kind::Entry,
            "Vercel Cron",
            Source::Declared,
            &cat,
        );
        host(f, &cron, "vercel", None, None, Source::Declared, &cat);
        f.edge(&cron, EdgeKind::Calls, &id, Source::Declared, &cat)
            .label = Some("cron".into());
        f.record(
            RecordKind::EntryPoint,
            Some(&id),
            format!("GET {path}"),
            schedule.map(|s| format!("cron {s}")),
            vec![cron.clone()],
            Source::Declared,
            &cat,
        );
    }
    Ok(())
}

/// A Next.js app with no hosting config of its own is assumed to be on Vercel.
fn next_on_vercel(f: &mut Fragment, cx: &Context, rel: &str, _src: &str) {
    let dir = parent(rel);
    let others = [
        "vercel.json",
        "fly.toml",
        "netlify.toml",
        "render.yaml",
        "render.yml",
        "firebase.json",
        "Procfile",
        "wrangler.toml",
        "wrangler.json",
        "wrangler.jsonc",
        "serverless.yml",
        "serverless.yaml",
        "app.yaml",
        "Dockerfile",
    ];
    if others.iter().any(|o| cx.files.contains(&in_dir(dir, o))) {
        return;
    }
    let Some(unit) = unit_at(cx, dir) else { return };
    let at = At::new(rel, Some(1));
    let node = f.node(
        unit.id.clone(),
        Kind::Frontend,
        &unit.name,
        Source::Inferred,
        &at,
    );
    node.path = Some(dir.to_string());
    node.attrs.insert("framework".into(), "nextjs");
    host(f, &unit.id, "vercel", None, None, Source::Inferred, &at);
}

// ── Fly.io ──────────────────────────────────────────────────────────────────

fn fly(f: &mut Fragment, cx: &Context, rel: &str, src: &str) -> Result<(), String> {
    let t = parse_toml(src)?;
    let dir = parent(rel);
    let file = rel.rsplit('/').next().unwrap_or(rel);
    let stage = file
        .strip_prefix("fly.")
        .and_then(|s| s.strip_suffix(".toml"))
        .filter(|s| !s.is_empty());
    let app = t.get("app").and_then(toml::Value::as_str).and_then(literal);
    let (id, name) = match app.and_then(svc_id) {
        Some(id) => (id, app.unwrap_or_default().to_string()),
        None => {
            let (id, name, _) = part_for(cx, dir, None, src);
            (id, name)
        }
    };
    let processes: Vec<String> = t
        .get("processes")
        .and_then(toml::Value::as_table)
        .map(|p| p.keys().cloned().collect())
        .unwrap_or_default();
    let serves = t.contains_key("http_service") || t.contains_key("services");
    let kind = if !serves
        && !processes.is_empty()
        && !processes.iter().any(|p| p == "app" || p == "web")
    {
        Kind::Worker
    } else {
        Kind::Service
    };
    let region = t
        .get("primary_region")
        .and_then(toml::Value::as_str)
        .and_then(literal);
    let at = At::new(rel, line_of(src, "app").or(Some(1)));
    let node = f.node(id.clone(), kind, &name, Source::Declared, &at);
    node.path = Some(dir.to_string());
    if let Some(r) = region {
        node.attrs.insert("region".into(), r.to_string());
    }
    if !processes.is_empty() {
        node.attrs.insert("processes".into(), processes.join(","));
    }
    host(f, &id, "fly", stage, region, Source::Declared, &at);
    Ok(())
}

// ── Netlify ─────────────────────────────────────────────────────────────────

fn netlify(f: &mut Fragment, cx: &Context, rel: &str, src: &str) -> Result<(), String> {
    let t = parse_toml(src)?;
    let dir = parent(rel);
    let build = t.get("build").and_then(toml::Value::as_table);
    let base = build
        .and_then(|b| b.get("base"))
        .and_then(toml::Value::as_str)
        .and_then(|b| join(dir, b))
        .unwrap_or_else(|| dir.to_string());
    let (id, name, _) = match owner_of(cx, &base) {
        Some(u) => (u.id.clone(), u.name.clone(), Some(u)),
        None => part_for(cx, &base, None, src),
    };
    let at = At::new(rel, line_of(src, "[build]").or(Some(1)));
    let node = f.node(id.clone(), Kind::Frontend, &name, Source::Declared, &at);
    node.path = Some(base.clone());
    host(f, &id, "netlify", None, None, Source::Declared, &at);

    let fn_dir = build
        .and_then(|b| b.get("functions"))
        .or_else(|| t.get("functions").and_then(|x| x.get("directory")))
        .and_then(toml::Value::as_str)
        .and_then(|d| join(&base, d))
        .unwrap_or_else(|| in_dir(&base, "netlify/functions"));
    let mut seen: Vec<String> = Vec::new();
    for p in cx.files.under(&fn_dir) {
        let rest = &p[fn_dir.len() + 1..];
        let first = rest.split('/').next().unwrap_or(rest);
        let fname = if rest.contains('/') {
            first.to_string()
        } else {
            first.split('.').next().unwrap_or(first).to_string()
        };
        if fname.is_empty() || fname.starts_with(['_', '.']) || seen.contains(&fname) {
            continue;
        }
        seen.push(fname.clone());
        let Some(fid) = svc_id(&fname) else { continue };
        let fat = At::new(p, None);
        let n = f.node(fid.clone(), Kind::Function, &fname, Source::Declared, &fat);
        n.path = Some(if rest.contains('/') {
            in_dir(&fn_dir, first)
        } else {
            fn_dir.clone()
        });
        host(f, &fid, "netlify", None, None, Source::Declared, &fat);
    }
    Ok(())
}

// ── Cloudflare Workers ──────────────────────────────────────────────────────

fn wrangler(f: &mut Fragment, cx: &Context, rel: &str, src: &str) -> Result<(), String> {
    let v: Json = if rel.ends_with(".toml") {
        let t = parse_toml(src)?;
        serde_json::to_value(t).map_err(|e| e.to_string())?
    } else {
        parse_json(&strip_jsonc(src))?
    };
    let dir = parent(rel);
    let declared = v.get("name").and_then(Json::as_str).and_then(literal);
    let (id, name) = match declared.and_then(svc_id) {
        Some(id) => (id, declared.unwrap_or_default().to_string()),
        None => {
            let (id, name, _) = part_for(cx, dir, None, src);
            (id, name)
        }
    };
    let at = At::new(rel, line_of(src, "name").or(Some(1)));
    let node = f.node(id.clone(), Kind::Service, &name, Source::Declared, &at);
    node.path = Some(dir.to_string());
    if let Some(m) = v.get("main").and_then(Json::as_str) {
        node.attrs.insert("main".into(), m.to_string());
    }
    if let Some(envs) = v
        .get("env")
        .and_then(Json::as_object)
        .filter(|envs| !envs.is_empty())
    {
        for stage in envs.keys().filter(|s| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        }) {
            let at = At::find(rel, src, stage).path(format!("env.{stage}"));
            host(
                f,
                &id,
                "cloudflare",
                Some(stage),
                None,
                Source::Declared,
                &at,
            );
        }
    } else {
        host(f, &id, "cloudflare", None, None, Source::Declared, &at);
    }

    let arr =
        |v: Option<&Json>| -> Vec<Json> { v.and_then(Json::as_array).cloned().unwrap_or_default() };
    let s = |v: &Json, k: &str| v.get(k).and_then(Json::as_str).map(str::to_string);
    // (key, field holding the resource name, kind, label)
    let tables: [(&str, &[&str], Kind, &str); 3] = [
        ("kv_namespaces", &["binding"], Kind::Datastore, "kv"),
        (
            "r2_buckets",
            &["bucket_name", "binding"],
            Kind::ObjectStorage,
            "r2",
        ),
        (
            "d1_databases",
            &["database_name", "binding"],
            Kind::Datastore,
            "d1",
        ),
    ];
    for (key, fields, kind, label) in tables {
        for b in arr(v.get(key)) {
            let Some(rname) = fields.iter().find_map(|k| s(&b, k)) else {
                continue;
            };
            let bat = At::new(rel, line_of(src, &rname).or(line_of(src, key)));
            stateful(
                f,
                &id,
                &rname,
                kind,
                label,
                &bat,
                &[EdgeKind::Reads, EdgeKind::Writes],
            );
        }
    }
    let dos = v.get("durable_objects").and_then(|d| d.get("bindings"));
    for b in arr(dos) {
        let Some(class) = s(&b, "class_name") else {
            continue;
        };
        let bat = At::new(rel, line_of(src, &class));
        stateful(
            f,
            &id,
            &class,
            Kind::Datastore,
            "durable_object",
            &bat,
            &[EdgeKind::Reads, EdgeKind::Writes],
        );
    }
    let queues = v.get("queues");
    for (key, edge) in [
        ("producers", EdgeKind::Publishes),
        ("consumers", EdgeKind::Consumes),
    ] {
        for q in arr(queues.and_then(|q| q.get(key))) {
            let Some(qname) = s(&q, "queue") else {
                continue;
            };
            let qat = At::new(rel, line_of(src, &qname));
            stateful(f, &id, &qname, Kind::Queue, "queue", &qat, &[edge]);
        }
    }
    for svc in arr(v.get("services")) {
        let Some(target) = s(&svc, "service") else {
            continue;
        };
        let Some(tid) = svc_id(&target) else { continue };
        if tid == id {
            continue;
        }
        let sat = At::new(rel, line_of(src, &target));
        f.node(tid.clone(), Kind::Service, &target, Source::Declared, &sat)
            .stub = true;
        f.edge(&id, EdgeKind::Calls, &tid, Source::Declared, &sat);
    }
    let crons = v
        .get("triggers")
        .and_then(|t| t.get("crons"))
        .and_then(Json::as_array);
    for c in crons.into_iter().flatten().filter_map(Json::as_str) {
        let cat = At::new(rel, line_of(src, c));
        f.record(
            RecordKind::EntryPoint,
            Some(&id),
            "scheduled",
            Some(format!("cron {c}")),
            Vec::new(),
            Source::Declared,
            &cat,
        );
    }
    Ok(())
}

/// A Cloudflare-hosted store bound to a Worker.
fn stateful(
    f: &mut Fragment,
    worker: &Id,
    name: &str,
    kind: Kind,
    label: &str,
    at: &At,
    edges: &[EdgeKind],
) {
    let Some(sid) = store_id(name) else { return };
    f.node(sid.clone(), kind, name, Source::Declared, at)
        .attrs
        .insert("cloudflare".into(), label);
    host(f, &sid, "cloudflare", None, None, Source::Declared, at);
    for e in edges {
        f.edge(worker, *e, &sid, Source::Declared, at);
    }
}

// ── Render ──────────────────────────────────────────────────────────────────

fn render(f: &mut Fragment, rel: &str, src: &str) -> Result<(), String> {
    let doc = parse_yaml(src)?;
    let ys = |v: &Yaml, k: &str| v.get(k).and_then(Yaml::as_str).map(str::to_string);
    let mut declared: Vec<(String, Id)> = Vec::new();
    let dbs = doc.get("databases").and_then(Yaml::as_sequence);
    for db in dbs.into_iter().flatten() {
        let Some(name) = ys(db, "name") else { continue };
        let Some(id) = store_id(&name) else { continue };
        let at = At::new(rel, line_of(src, &format!("name: {name}")));
        f.node(id.clone(), Kind::Datastore, &name, Source::Declared, &at);
        let region = ys(db, "region");
        host(
            f,
            &id,
            "render",
            None,
            region.as_deref(),
            Source::Declared,
            &at,
        );
        declared.push((name, id));
    }
    let services = doc.get("services").and_then(Yaml::as_sequence);
    let mut wired: Vec<(Id, Yaml, At)> = Vec::new();
    for s in services.into_iter().flatten() {
        let Some(name) = ys(s, "name") else { continue };
        let ty = ys(s, "type").unwrap_or_else(|| "web".into());
        let runtime = ys(s, "runtime")
            .or_else(|| ys(s, "env"))
            .unwrap_or_default();
        let kind = match ty.as_str() {
            "web" if runtime == "static" => Kind::Frontend,
            "static" => Kind::Frontend,
            "worker" => Kind::Worker,
            "cron" => Kind::Function,
            "redis" | "keyvalue" => Kind::Cache,
            _ => Kind::Service,
        };
        let Some(id) = Id::from_name(kind.family(), &name) else {
            continue;
        };
        let at = At::new(rel, line_of(src, &format!("name: {name}")));
        let node = f.node(id.clone(), kind, &name, Source::Declared, &at);
        if let Some(root) = ys(s, "rootDir") {
            node.path = join("", &root).or(Some(root));
        }
        let region = ys(s, "region");
        host(
            f,
            &id,
            "render",
            None,
            region.as_deref(),
            Source::Declared,
            &at,
        );
        if let Some(sched) = ys(s, "schedule") {
            f.record(
                RecordKind::EntryPoint,
                Some(&id),
                "scheduled",
                Some(format!("cron {sched}")),
                Vec::new(),
                Source::Declared,
                &at,
            );
        }
        declared.push((name, id.clone()));
        wired.push((id, s.clone(), at));
    }
    for (id, s, at) in wired {
        let vars = s.get("envVars").and_then(Yaml::as_sequence);
        for var in vars.into_iter().flatten() {
            let (target, is_db) = match (var.get("fromDatabase"), var.get("fromService")) {
                (Some(db), _) => (ys(db, "name"), true),
                (None, Some(svc)) => (ys(svc, "name"), false),
                _ => continue,
            };
            let Some(target) = target else { continue };
            let Some((_, tid)) = declared.iter().find(|(n, _)| *n == target) else {
                continue;
            };
            if *tid == id {
                continue;
            }
            let vat = At::new(rel, line_of(src, &format!("name: {target}")).or(at.line));
            if is_db || tid.family() == Family::Store {
                f.edge(&id, EdgeKind::Reads, tid, Source::Declared, &vat);
                f.edge(&id, EdgeKind::Writes, tid, Source::Declared, &vat);
            } else {
                f.edge(&id, EdgeKind::Calls, tid, Source::Declared, &vat);
            }
        }
    }
    Ok(())
}

// ── Serverless Framework ────────────────────────────────────────────────────

/// The functions a `serverless.yml` declares, as `(key, id)`.
pub fn serverless_functions(src: &str) -> Vec<(String, Id)> {
    let Ok(doc) = parse_yaml(src) else {
        return Vec::new();
    };
    doc.get("functions")
        .and_then(Yaml::as_mapping)
        .map(|m| {
            m.keys()
                .filter_map(Yaml::as_str)
                .filter_map(|k| svc_id(k).map(|id| (k.to_string(), id)))
                .collect()
        })
        .unwrap_or_default()
}

/// A CloudFormation reference (`Fn::GetAtt`, `!GetAtt`, `Ref`, an ARN or a
/// name) reduced to a logical ID or resource name.
fn cfn_target(v: &Yaml) -> Option<String> {
    match v {
        Yaml::String(s) if s.starts_with("arn:") => {
            Some(literal_part(s.rsplit(':').next().unwrap_or(s)))
        }
        Yaml::String(s) => Some(literal_part(s)),
        Yaml::Tagged(t) => match &t.value {
            Yaml::String(s) => Some(s.split('.').next().unwrap_or(s).to_string()),
            Yaml::Sequence(seq) => seq.first().and_then(Yaml::as_str).map(str::to_string),
            _ => None,
        },
        Yaml::Mapping(m) => {
            for key in ["Fn::GetAtt", "Ref", "arn", "topicName", "bucket", "queue"] {
                if let Some(x) = m.get(key) {
                    return match x {
                        Yaml::Sequence(seq) => {
                            seq.first().and_then(Yaml::as_str).map(str::to_string)
                        }
                        other => cfn_target(other),
                    };
                }
            }
            None
        }
        _ => None,
    }
    .filter(|s| !s.is_empty())
}

fn serverless(f: &mut Fragment, rel: &str, src: &str) -> Result<(), String> {
    let doc = parse_yaml(src)?;
    let dir = parent(rel);
    let ys = |v: &Yaml, k: &str| v.get(k).and_then(Yaml::as_str).map(str::to_string);
    let provider = doc.get("provider");
    let pname = provider
        .and_then(|p| ys(p, "name"))
        .unwrap_or_else(|| "aws".into());
    let stage = provider
        .and_then(|p| ys(p, "stage"))
        .filter(|s| literal(s).is_some());
    let region = provider
        .and_then(|p| ys(p, "region"))
        .filter(|s| literal(s).is_some());
    let service = ys(&doc, "service");

    // CloudFormation resources: logical ID -> store part.
    let mut logical: Vec<(String, Id)> = Vec::new();
    let resources = doc
        .get("resources")
        .and_then(|r| r.get("Resources"))
        .and_then(Yaml::as_mapping);
    for (k, r) in resources.into_iter().flatten() {
        let Some(lid) = k.as_str() else { continue };
        let ty = ys(r, "Type").unwrap_or_default();
        let (kind, name_key) = match ty.as_str() {
            "AWS::SQS::Queue" => (Kind::Queue, "QueueName"),
            "AWS::SNS::Topic" => (Kind::Queue, "TopicName"),
            "AWS::DynamoDB::Table" => (Kind::Datastore, "TableName"),
            "AWS::S3::Bucket" => (Kind::ObjectStorage, "BucketName"),
            _ => continue,
        };
        let name = r
            .get("Properties")
            .and_then(|p| ys(p, name_key))
            .map(|n| literal_part(&n))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| lid.to_string());
        let Some(id) = store_id(&name) else { continue };
        let at = At::new(rel, line_of(src, &format!("{lid}:")));
        f.node(id.clone(), kind, &name, Source::Declared, &at);
        host(
            f,
            &id,
            &pname,
            stage.as_deref(),
            region.as_deref(),
            Source::Declared,
            &at,
        );
        logical.push((lid.to_string(), id));
    }

    let functions = doc.get("functions").and_then(Yaml::as_mapping);
    for (k, func) in functions.into_iter().flatten() {
        let Some(key) = k.as_str() else { continue };
        let Some(id) = svc_id(key) else { continue };
        let at = At::new(
            rel,
            line_of(src, &format!("  {key}:")).or(line_of(src, key)),
        );
        let node = f.node(id.clone(), Kind::Function, key, Source::Declared, &at);
        if let Some(h) = ys(func, "handler") {
            let file = h.rsplit_once('.').map(|(p, _)| p).unwrap_or(&h);
            node.path = join(dir, parent(file));
        }
        if let Some(s) = &service {
            node.attrs.insert("service".into(), s.clone());
        }
        host(
            f,
            &id,
            &pname,
            stage.as_deref(),
            region.as_deref(),
            Source::Declared,
            &at,
        );
        let events = func.get("events").and_then(Yaml::as_sequence);
        for ev in events.into_iter().flatten() {
            let Some(m) = ev.as_mapping() else { continue };
            for (ek, body) in m {
                let Some(ek) = ek.as_str() else { continue };
                let eat = At::new(rel, line_of(src, &format!("{ek}:")).or(at.line));
                match ek {
                    "http" | "httpApi" => {
                        let (method, path) = match body {
                            Yaml::String(s) => {
                                let mut w = s.split_whitespace();
                                (
                                    w.next().unwrap_or("ANY").to_uppercase(),
                                    w.next().unwrap_or("/").to_string(),
                                )
                            }
                            b => (
                                ys(b, "method")
                                    .unwrap_or_else(|| "ANY".into())
                                    .to_uppercase(),
                                ys(b, "path").unwrap_or_else(|| "/".into()),
                            ),
                        };
                        f.record(
                            RecordKind::EntryPoint,
                            Some(&id),
                            format!("{method} {path}"),
                            Some(ek.to_string()),
                            Vec::new(),
                            Source::Declared,
                            &eat,
                        );
                    }
                    "schedule" => {
                        let rate = match body {
                            Yaml::String(s) => Some(s.clone()),
                            b => ys(b, "rate"),
                        };
                        f.record(
                            RecordKind::EntryPoint,
                            Some(&id),
                            "scheduled",
                            rate,
                            Vec::new(),
                            Source::Declared,
                            &eat,
                        );
                    }
                    "sqs" | "sns" | "s3" | "stream" => {
                        let Some(t) = cfn_target(body) else { continue };
                        let (kind, edge) = match ek {
                            "s3" => (Kind::ObjectStorage, EdgeKind::Reads),
                            "stream" => (Kind::Datastore, EdgeKind::Reads),
                            _ => (Kind::Queue, EdgeKind::Consumes),
                        };
                        let sid = match logical.iter().find(|(l, _)| *l == t) {
                            Some((_, sid)) => sid.clone(),
                            None => {
                                let Some(sid) = store_id(&t) else { continue };
                                f.node(sid.clone(), kind, &t, Source::Declared, &eat);
                                sid
                            }
                        };
                        f.edge(&id, edge, &sid, Source::Declared, &eat);
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

// ── Firebase ────────────────────────────────────────────────────────────────

fn firebase(f: &mut Fragment, cx: &Context, rel: &str, src: &str) -> Result<(), String> {
    let v = parse_json(src)?;
    let dir = parent(rel);
    let many = |x: Option<&Json>| -> Vec<Json> {
        match x {
            Some(Json::Array(a)) => a.clone(),
            Some(o @ Json::Object(_)) => vec![o.clone()],
            _ => Vec::new(),
        }
    };
    for h in many(v.get("hosting")) {
        let site = h
            .get("site")
            .or_else(|| h.get("target"))
            .and_then(Json::as_str);
        let (id, name) = match site.and_then(svc_id) {
            Some(id) => (id, site.unwrap_or_default().to_string()),
            None => match owner_of(cx, dir) {
                Some(u) => (u.id, u.name),
                None => {
                    let (id, name, _) = part_for(cx, dir, None, src);
                    (id, name)
                }
            },
        };
        let at = At::new(rel, line_of(src, "\"hosting\""));
        let node = f.node(id.clone(), Kind::Frontend, &name, Source::Declared, &at);
        if node.path.is_none() {
            node.path = Some(dir.to_string());
        }
        host(f, &id, "firebase", None, None, Source::Declared, &at);
    }
    for func in many(v.get("functions")) {
        let source = func
            .get("source")
            .and_then(Json::as_str)
            .unwrap_or("functions");
        let Some(fdir) = join(dir, source) else {
            continue;
        };
        let at = At::new(rel, line_of(src, "\"functions\""));
        let (id, name) = match unit_at(cx, &fdir) {
            Some(u) => (u.id, u.name),
            None => {
                let n = func
                    .get("codebase")
                    .and_then(Json::as_str)
                    .unwrap_or(source);
                match svc_id(n) {
                    Some(id) => (id, n.to_string()),
                    None => continue,
                }
            }
        };
        let node = f.node(id.clone(), Kind::Function, &name, Source::Declared, &at);
        node.path = Some(fdir);
        host(f, &id, "firebase", None, None, Source::Declared, &at);
    }
    for (key, id, kind, name) in [
        ("firestore", "firestore", Kind::Datastore, "Firestore"),
        (
            "storage",
            "firebase-storage",
            Kind::ObjectStorage,
            "Cloud Storage for Firebase",
        ),
        (
            "database",
            "firebase-rtdb",
            Kind::Datastore,
            "Realtime Database",
        ),
    ] {
        if v.get(key).is_some() {
            let sid = store_id(id).expect("valid");
            let at = At::new(rel, line_of(src, &format!("\"{key}\"")));
            f.node(sid.clone(), kind, name, Source::Declared, &at);
            host(f, &sid, "firebase", None, None, Source::Declared, &at);
        }
    }
    Ok(())
}

// ── Supabase ────────────────────────────────────────────────────────────────

/// The functions under `<base>/supabase/functions/`, as `(name, dir)`.
pub fn supabase_functions(cx: &Context, base: &str) -> Vec<(String, String)> {
    let fdir = in_dir(base, "supabase/functions");
    let mut out: Vec<(String, String)> = Vec::new();
    for p in cx.files.under(&fdir) {
        let rest = &p[fdir.len() + 1..];
        let Some((name, _)) = rest.split_once('/') else {
            continue;
        };
        if name.starts_with(['_', '.']) || out.iter().any(|(n, _)| n == name) {
            continue;
        }
        out.push((name.to_string(), in_dir(&fdir, name)));
    }
    out
}

/// `store:supabase-db`, the project's Postgres.
pub fn supabase_db_id() -> Id {
    store_id("supabase-db").expect("valid")
}

fn supabase(f: &mut Fragment, cx: &Context, rel: &str, src: &str) -> Result<(), String> {
    if !(rel == "supabase/config.toml" || rel.ends_with("/supabase/config.toml")) {
        return Ok(());
    }
    let t = parse_toml(src)?;
    let sdir = parent(rel);
    let base = parent(sdir);
    let enabled = |k: &str| {
        t.get(k).map(|s| {
            s.get("enabled")
                .and_then(toml::Value::as_bool)
                .unwrap_or(true)
        })
    };
    let top = At::new(rel, line_of(src, "project_id").or(Some(1)));

    // Postgres: every project has one. The [db] port is the local stack.
    let db = supabase_db_id();
    let dat = At::new(rel, line_of(src, "[db]").or(top.line));
    let node = f.node(
        db.clone(),
        Kind::Datastore,
        "Supabase Postgres",
        Source::Declared,
        &dat,
    );
    let migrations = in_dir(sdir, "migrations");
    if cx.files.under(&migrations).next().is_some() {
        node.path = Some(migrations);
    }
    node.attrs.insert("technology".into(), "postgres");
    host(f, &db, "supabase", None, None, Source::Declared, &dat);

    // Storage: one part, buckets as members.
    if enabled("storage") != Some(false) {
        let buckets: Vec<String> = t
            .get("storage")
            .and_then(|s| s.get("buckets"))
            .and_then(toml::Value::as_table)
            .map(|b| b.keys().cloned().collect())
            .unwrap_or_default();
        if !buckets.is_empty() || enabled("storage") == Some(true) {
            let sid = store_id("supabase-storage").expect("valid");
            let sat = At::new(rel, line_of(src, "[storage]"));
            let n = f.node(
                sid.clone(),
                Kind::ObjectStorage,
                "Supabase Storage",
                Source::Declared,
                &sat,
            );
            for b in buckets {
                if !n.members.contains(&b) {
                    n.members.push(b);
                }
            }
            host(f, &sid, "supabase", None, None, Source::Declared, &sat);
        }
    }

    // Auth: Supabase's hosted GoTrue, an external part.
    if enabled("auth") == Some(true) {
        let aid = Id::from_name(Family::Ext, "supabase-auth").expect("valid");
        let aat = At::new(rel, line_of(src, "[auth]"));
        f.node(
            aid.clone(),
            Kind::External,
            "Supabase Auth",
            Source::Declared,
            &aat,
        )
        .attrs
        .insert("category".into(), "auth");
        let smtp = t
            .get("auth")
            .and_then(|a| a.get("email"))
            .and_then(|e| e.get("smtp"));
        let smtp_on = smtp
            .and_then(|s| s.get("enabled"))
            .and_then(toml::Value::as_bool)
            .unwrap_or(true);
        if smtp_on
            && let Some(h) = smtp
                .and_then(|s| s.get("host"))
                .and_then(toml::Value::as_str)
            && let Some(svc) = Registry::get().for_host(h)
            && svc.role == Role::Vendor
            && let Some(vid) = Id::from_name(Family::Ext, &svc.id)
        {
            let hat = At::new(rel, line_of(src, h));
            f.node(
                vid.clone(),
                Kind::External,
                &svc.name,
                Source::Declared,
                &hat,
            )
            .attrs
            .insert("category".into(), svc.category.clone());
            f.edge(&aid, EdgeKind::Calls, &vid, Source::Declared, &hat)
                .label = Some("smtp".into());
        }
    }

    // Edge functions: directories under supabase/functions, plus any
    // [functions.<name>] section.
    let mut fns = supabase_functions(cx, base);
    if let Some(cfg) = t.get("functions").and_then(toml::Value::as_table) {
        for name in cfg.keys() {
            if !fns.iter().any(|(n, _)| n == name) {
                fns.push((name.clone(), in_dir(sdir, &format!("functions/{name}"))));
            }
        }
    }
    for (name, path) in fns {
        let Some(id) = svc_id(&name) else { continue };
        let at = match line_of(src, &format!("[functions.{name}]")) {
            Some(l) => At::new(rel, Some(l)),
            None => At::new(
                cx.files
                    .under(&path)
                    .next()
                    .map(str::to_string)
                    .unwrap_or_else(|| rel.to_string()),
                None,
            ),
        };
        let n = f.node(id.clone(), Kind::Function, &name, Source::Declared, &at);
        n.path = Some(path);
        n.attrs.insert("runtime".into(), "deno");
        host(f, &id, "supabase", None, None, Source::Declared, &at);
    }
    Ok(())
}

// ── Procfile ────────────────────────────────────────────────────────────────

fn procfile(f: &mut Fragment, cx: &Context, rel: &str, src: &str) {
    let dir = parent(rel);
    let types: Vec<&str> = src
        .lines()
        .filter_map(|l| l.split_once(':').map(|(k, _)| k.trim()))
        .filter(|k| !k.is_empty() && !k.starts_with('#') && !k.contains(' '))
        .filter(|k| *k != "release")
        .collect();
    if types.is_empty() {
        return;
    }
    let (id, name, _) = part_for(cx, dir, None, src);
    let kind = if types.contains(&"web") {
        Kind::Service
    } else {
        Kind::Worker
    };
    let at = At::new(rel, Some(1));
    let node = f.node(id.clone(), kind, &name, Source::Declared, &at);
    node.path = Some(dir.to_string());
    node.attrs.insert("processes".into(), types.join(","));
    let others = [
        "fly.toml",
        "render.yaml",
        "render.yml",
        "vercel.json",
        "netlify.toml",
        "app.yaml",
    ];
    if !others.iter().any(|o| cx.files.contains(&in_dir(dir, o))) {
        host(f, &id, "heroku", None, None, Source::Inferred, &at);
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
        f.graph.nodes.iter().map(|n| n.id.as_str()).collect()
    }

    fn has_edge(f: &Fragment, from: &str, kind: EdgeKind, to: &str) -> bool {
        f.graph
            .edges
            .iter()
            .any(|e| e.from.as_str() == from && e.kind == kind && e.to.as_str() == to)
    }

    #[test]
    fn vercel_app_and_crons() {
        let (_t, cx) = cx(&[
            (
                "vercel.json",
                r#"{"framework":"nextjs","regions":["iad1"],"crons":[{"path":"/api/cron/x","schedule":"0 7 * * 1"}]}"#,
            ),
            (
                "package.json",
                r#"{"name":"mealplot","dependencies":{"next":"14"}}"#,
            ),
            ("next.config.js", "module.exports = {}\n"),
        ]);
        let f = Platform.extract(&cx).unwrap();
        assert_eq!(ids(&f), ["svc:mealplot", "svc:vercel-cron"]);
        assert_eq!(f.graph.nodes[0].kind, Kind::Frontend);
        assert!(has_edge(&f, "svc:mealplot", EdgeKind::RunsOn, "env:vercel"));
        assert!(has_edge(
            &f,
            "svc:vercel-cron",
            EdgeKind::Calls,
            "svc:mealplot"
        ));
        assert_eq!(f.graph.variants[0].provider(), Some("vercel"));
        assert_eq!(f.graph.variants[0].region(), Some("iad1"));
        assert_eq!(f.records[0].name, "GET /api/cron/x");
    }

    #[test]
    fn next_config_alone_infers_vercel() {
        let (_t, cx) = cx(&[
            (
                "apps/web/package.json",
                r#"{"name":"web","dependencies":{"next":"14"}}"#,
            ),
            ("apps/web/next.config.mjs", "export default {}\n"),
            ("apps/api/package.json", r#"{"name":"api"}"#),
            ("apps/api/Dockerfile", "FROM node\n"),
            ("apps/api/next.config.mjs", "export default {}\n"),
        ]);
        let f = Platform.extract(&cx).unwrap();
        assert_eq!(ids(&f), ["svc:web"]);
        assert_eq!(f.graph.edges[0].provenance[0].source, Source::Inferred);
    }

    #[test]
    fn fly_apps_regions_and_workers() {
        let (_t, cx) = cx(&[
            (
                "api/fly.toml",
                "app = \"inkwell-api\"\nprimary_region = \"iad\"\n[env]\n  SECRET_THING = \"x\"\n[http_service]\n  internal_port = 8000\n",
            ),
            (
                "jobs/fly.staging.toml",
                "app = \"inkwell-jobs\"\n[processes]\n  worker = \"python -m worker\"\n",
            ),
        ]);
        let f = Platform.extract(&cx).unwrap();
        assert_eq!(ids(&f), ["svc:inkwell-api", "svc:inkwell-jobs"]);
        assert_eq!(f.graph.nodes[0].kind, Kind::Service);
        assert_eq!(f.graph.nodes[0].attrs["region"], "iad");
        assert_eq!(f.graph.nodes[1].kind, Kind::Worker);
        assert!(has_edge(
            &f,
            "svc:inkwell-jobs",
            EdgeKind::RunsOn,
            "env:fly-staging"
        ));
        assert_eq!(f.graph.variants[1].stage(), Some("staging"));
        assert!(!format!("{f:?}").contains("SECRET_THING"));
    }

    #[test]
    fn wrangler_bindings() {
        let (_t, cx) = cx(&[(
            "edge/wrangler.jsonc",
            r#"{
  // the worker
  "name": "edge-api",
  "main": "src/index.ts",
  "kv_namespaces": [{ "binding": "SESSIONS", "id": "abc" }],
  "r2_buckets": [{ "binding": "FILES", "bucket_name": "uploads" }],
  "d1_databases": [{ "binding": "DB", "database_name": "app-db", "database_id": "x" }],
  "queues": { "producers": [{ "binding": "Q", "queue": "jobs" }], "consumers": [{ "queue": "jobs" }] },
  "durable_objects": { "bindings": [{ "name": "ROOMS", "class_name": "ChatRoom" }] },
  "services": [{ "binding": "AUTH", "service": "auth-worker" }],
  "triggers": { "crons": ["0 * * * *"] }, /* trailing */
}"#,
        )]);
        let f = Platform.extract(&cx).unwrap();
        assert!(f.warnings.is_empty(), "{:?}", f.warnings);
        assert!(has_edge(
            &f,
            "svc:edge-api",
            EdgeKind::RunsOn,
            "env:cloudflare"
        ));
        assert!(has_edge(
            &f,
            "svc:edge-api",
            EdgeKind::Writes,
            "store:sessions"
        ));
        assert!(has_edge(
            &f,
            "svc:edge-api",
            EdgeKind::Reads,
            "store:uploads"
        ));
        assert!(has_edge(
            &f,
            "svc:edge-api",
            EdgeKind::Writes,
            "store:app-db"
        ));
        assert!(has_edge(
            &f,
            "svc:edge-api",
            EdgeKind::Publishes,
            "store:jobs"
        ));
        assert!(has_edge(
            &f,
            "svc:edge-api",
            EdgeKind::Consumes,
            "store:jobs"
        ));
        assert!(has_edge(
            &f,
            "svc:edge-api",
            EdgeKind::Reads,
            "store:chatroom"
        ));
        assert!(has_edge(
            &f,
            "svc:edge-api",
            EdgeKind::Calls,
            "svc:auth-worker"
        ));
        assert_eq!(f.records.len(), 1);
    }

    #[test]
    fn wrangler_toml() {
        let (_t, cx) = cx(&[(
            "wrangler.toml",
            "name = \"w\"\n[[r2_buckets]]\nbinding = \"B\"\nbucket_name = \"assets\"\n",
        )]);
        let f = Platform.extract(&cx).unwrap();
        assert!(has_edge(&f, "svc:w", EdgeKind::Writes, "store:assets"));
    }

    #[test]
    fn render_services_and_databases() {
        let (_t, cx) = cx(&[(
            "render.yaml",
            "services:\n  - type: web\n    name: api\n    runtime: node\n    rootDir: api\n    region: oregon\n    envVars:\n      - key: DATABASE_URL\n        fromDatabase:\n          name: main-db\n          property: connectionString\n      - key: CACHE\n        fromService:\n          type: redis\n          name: cache\n          property: connectionString\n  - type: worker\n    name: mailer\n  - type: redis\n    name: cache\n  - type: cron\n    name: nightly\n    schedule: \"0 3 * * *\"\ndatabases:\n  - name: main-db\n",
        )]);
        let f = Platform.extract(&cx).unwrap();
        assert!(has_edge(&f, "svc:api", EdgeKind::Reads, "store:main-db"));
        assert!(has_edge(&f, "svc:api", EdgeKind::Writes, "store:cache"));
        assert!(has_edge(&f, "svc:mailer", EdgeKind::RunsOn, "env:render"));
        let api = f
            .graph
            .nodes
            .iter()
            .find(|n| n.id.as_str() == "svc:api")
            .unwrap();
        assert_eq!(api.path.as_deref(), Some("api"));
        let k = |id: &str| {
            f.graph
                .nodes
                .iter()
                .find(|n| n.id.as_str() == id)
                .unwrap()
                .kind
        };
        assert_eq!(k("svc:mailer"), Kind::Worker);
        assert_eq!(k("store:cache"), Kind::Cache);
        assert_eq!(k("svc:nightly"), Kind::Function);
    }

    #[test]
    fn serverless_functions_and_events() {
        let (_t, cx) = cx(&[(
            "svc/serverless.yml",
            "service: orders\nprovider:\n  name: aws\n  stage: prod\n  region: us-east-1\nfunctions:\n  create:\n    handler: src/handlers/create.handler\n    events:\n      - http:\n          path: /orders\n          method: post\n      - sqs:\n          arn:\n            Fn::GetAtt: [OrdersQueue, Arn]\n  nightly:\n    handler: src/cron.run\n    events:\n      - schedule: rate(1 day)\n      - s3: uploads\nresources:\n  Resources:\n    OrdersQueue:\n      Type: AWS::SQS::Queue\n      Properties:\n        QueueName: orders-${sls:stage}\n",
        )]);
        let f = Platform.extract(&cx).unwrap();
        assert!(f.warnings.is_empty(), "{:?}", f.warnings);
        assert!(has_edge(
            &f,
            "svc:create",
            EdgeKind::Consumes,
            "store:orders"
        ));
        assert!(has_edge(&f, "svc:create", EdgeKind::RunsOn, "env:aws-prod"));
        assert!(has_edge(
            &f,
            "svc:nightly",
            EdgeKind::Reads,
            "store:uploads"
        ));
        let create = f
            .graph
            .nodes
            .iter()
            .find(|n| n.id.as_str() == "svc:create")
            .unwrap();
        assert_eq!(create.path.as_deref(), Some("svc/src/handlers"));
        assert!(f.records.iter().any(|r| r.name == "POST /orders"));
        assert_eq!(
            serverless_functions(&cx.files.read("svc/serverless.yml").unwrap()).len(),
            2
        );
    }

    #[test]
    fn firebase_parts() {
        let (_t, cx) = cx(&[
            (
                "firebase.json",
                r#"{"hosting":{"public":"dist"},"functions":{"source":"functions"},"firestore":{"rules":"firestore.rules"},"storage":{"rules":"storage.rules"}}"#,
            ),
            (
                "package.json",
                r#"{"name":"site","dependencies":{"react-dom":"18"}}"#,
            ),
            ("functions/package.json", r#"{"name":"api-fns"}"#),
        ]);
        let f = Platform.extract(&cx).unwrap();
        assert!(has_edge(&f, "svc:site", EdgeKind::RunsOn, "env:firebase"));
        assert!(has_edge(
            &f,
            "svc:api-fns",
            EdgeKind::RunsOn,
            "env:firebase"
        ));
        assert!(f.has(&Id::parse("store:firestore").unwrap()));
        assert!(f.has(&Id::parse("store:firebase-storage").unwrap()));
    }

    #[test]
    fn supabase_project() {
        let (_t, cx) = cx(&[
            (
                "supabase/config.toml",
                "project_id = \"x\"\n[api]\nport = 54321\n[db]\nport = 54322\n[storage]\nenabled = true\n[storage.buckets.avatars]\npublic = true\n[auth]\nenabled = true\n[auth.email.smtp]\nhost = \"smtp.example.com\"\npass = \"env(X)\"\n[functions.digest]\nverify_jwt = true\n",
            ),
            ("supabase/functions/digest/index.ts", ""),
            ("supabase/functions/other/index.ts", ""),
            ("supabase/functions/_shared/cors.ts", ""),
            ("supabase/migrations/001.sql", ""),
        ]);
        let f = Platform.extract(&cx).unwrap();
        assert_eq!(
            ids(&f),
            [
                "store:supabase-db",
                "store:supabase-storage",
                "ext:supabase-auth",
                "svc:digest",
                "svc:other"
            ]
        );
        assert_eq!(
            f.graph.nodes[0].path.as_deref(),
            Some("supabase/migrations")
        );
        assert_eq!(f.graph.nodes[1].members, ["avatars"]);
        assert!(has_edge(&f, "svc:digest", EdgeKind::RunsOn, "env:supabase"));
        assert_eq!(
            f.graph.nodes[3].path.as_deref(),
            Some("supabase/functions/digest")
        );
    }

    #[test]
    fn procfile_processes() {
        let (_t, cx) = cx(&[
            (
                "Procfile",
                "web: gunicorn app:app\nworker: celery -A app worker\nrelease: migrate\n",
            ),
            ("pyproject.toml", "[project]\nname = \"shop\"\n"),
        ]);
        let f = Platform.extract(&cx).unwrap();
        assert_eq!(ids(&f), ["svc:shop"]);
        assert_eq!(f.graph.nodes[0].attrs["processes"], "web,worker");
        assert!(has_edge(&f, "svc:shop", EdgeKind::RunsOn, "env:heroku"));
    }

    #[test]
    fn netlify_site_and_functions() {
        let (_t, cx) = cx(&[
            (
                "netlify.toml",
                "[build]\n  publish = \"dist\"\n  functions = \"netlify/functions\"\n",
            ),
            ("package.json", r#"{"name":"blog"}"#),
            ("netlify/functions/hello.ts", ""),
            ("netlify/functions/big/index.ts", ""),
        ]);
        let f = Platform.extract(&cx).unwrap();
        assert_eq!(ids(&f), ["svc:blog", "svc:big", "svc:hello"]);
        assert!(has_edge(&f, "svc:hello", EdgeKind::RunsOn, "env:netlify"));
    }

    #[test]
    fn jsonc() {
        let s = strip_jsonc("{\"a\": \"http://x\", // c\n \"b\": [1,2,],/* d */}");
        let v: Json = serde_json::from_str(&s).unwrap();
        assert_eq!(v["a"], "http://x");
    }

    #[test]
    fn unparsed_is_a_warning() {
        let (_t, cx) = cx(&[("fly.toml", "app = \n")]);
        let f = Platform.extract(&cx).unwrap();
        assert_eq!(f.warnings[0].code, WarningCode::Unparsed);
    }
}
