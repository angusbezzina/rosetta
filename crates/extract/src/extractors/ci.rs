//! CI deploy workflows (E2.10): GitHub Actions.
//!
//! Each workflow job that deploys gives `ext:github-actions` (delivery layer)
//! a `deploys_to` edge per target. Jobs and steps with a literal false
//! condition are skipped. Recognised dry runs, previews and commands printed
//! with `echo` or `printf` supply no deployment target. A workflow can show
//! deployment intent even if it has never run.
//!
//! Targets come from the step, in this order:
//! - A named part: `aws ecs update-service --service S`, `aws lambda
//!   update-function-code --function-name F`, `gcloud run deploy S`,
//!   `gcloud functions deploy F`, `supabase functions deploy F`, `fly deploy
//!   -a A`, and the same inputs on the matching marketplace actions. Names
//!   lose `${VAR}` placeholders (`${NAME}-api` is `api`), as platform names do.
//! - A platform's datastore: `supabase db push` is `store:supabase-db`.
//! - A whole environment: `skaffold run`, `kubectl apply`, `helm upgrade`,
//!   `kustomize` (Kubernetes), `fly deploy` without `-a`, `vercel deploy`,
//!   `wrangler deploy`, `netlify deploy`. The edge targets the environment
//!   (`env:kubernetes`), and [`expand_env_deploys`] turns it into one edge per
//!   part that runs there once all extractors are merged.
//! - `terraform apply` / `tofu apply`: a `calls` edge to `ext:terraform`,
//!   which deploys the parts itself (see the Terraform extractor).
//!
//! A job's `environment:` becomes an environment, `env:<provider>-<name>`
//! (provider from the job's deploy steps, else `github`).

use crate::unit::literal_part;
use crate::{At, Context, ExtractError, Extractor, Fragment, WarningCode, env_id, line_of};
use rosetta_ir::{EdgeKind, Family, Graph, Id, Kind, Source};
use serde_yaml_ng::Value;

pub struct Ci;

const DELIVERY: &str = "delivery";

/// What one deploy step targets.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    Part(Id),
    Env { provider: &'static str },
    Terraform,
}

fn svc(name: &str) -> Option<Target> {
    let lit = literal_part(name.trim_matches(['"', '\'']));
    Id::from_name(Family::Svc, &lit).map(Target::Part)
}

/// The value after `--flag` or `--flag=`.
fn flag<'a>(words: &[&'a str], names: &[&str]) -> Option<&'a str> {
    for (i, w) in words.iter().enumerate() {
        for n in names {
            if *w == *n {
                return words.get(i + 1).copied();
            }
            if let Some(v) = w.strip_prefix(&format!("{n}=")) {
                return Some(v);
            }
        }
    }
    None
}

/// The first positional word after `skip` words, ignoring flags.
fn positional<'a>(words: &[&'a str], skip: usize) -> Option<&'a str> {
    words
        .iter()
        .skip(skip)
        .find(|w| !w.starts_with('-'))
        .copied()
}

/// The build context of a `docker build` / `docker buildx build` line, as
/// a repo-relative directory (`.` and variables are not directories).
fn build_context(line: &str) -> Option<String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let start = words
        .windows(2)
        .position(|w| w == ["docker", "build"])
        .map(|i| i + 2)
        .or_else(|| {
            words
                .windows(3)
                .position(|w| w == ["docker", "buildx", "build"])
                .map(|i| i + 3)
        })?;
    // Flags that take a value.
    const VALUED: &[&str] = &[
        "-t",
        "--tag",
        "-f",
        "--file",
        "--build-arg",
        "--platform",
        "--target",
        "--label",
        "--cache-from",
        "--cache-to",
        "--secret",
        "--network",
        "--progress",
        "-o",
        "--output",
    ];
    let mut i = start;
    let mut ctx = None;
    while i < words.len() {
        let w = words[i];
        if VALUED.contains(&w) {
            i += 2;
            continue;
        }
        if w.starts_with('-') {
            i += 1;
            continue;
        }
        ctx = Some(w);
        break;
    }
    let ctx = ctx?.trim_matches(|c| c == '"' || c == '\'');
    let ctx = ctx.trim_start_matches("./").trim_end_matches('/');
    (!ctx.is_empty() && ctx != "." && !ctx.contains('$') && !ctx.contains(".."))
        .then(|| ctx.to_string())
}

/// Deploy targets in one shell command line.
fn command_targets(line: &str) -> Vec<(Target, &'static str)> {
    let words: Vec<&str> = line.split_whitespace().collect();
    if words.iter().any(|w| {
        matches!(
            *w,
            "--dry-run" | "--dry-run=true" | "--no-deploy" | "--preview"
        )
    }) || matches!(words.first(), Some(&"echo" | &"printf"))
    {
        return Vec::new();
    }
    let mut out = Vec::new();
    let w = |i: usize| words.get(i).copied().unwrap_or("");
    for i in 0..words.len() {
        let rest = &words[i..];
        let r = |j: usize| rest.get(j).copied().unwrap_or("");
        match (w(i), r(1), r(2)) {
            ("aws", "ecs", "update-service") => {
                if let Some(t) = flag(rest, &["--service"]).and_then(svc) {
                    out.push((t, "aws"));
                }
            }
            ("aws", "lambda", "update-function-code" | "update-function-configuration") => {
                if let Some(t) = flag(rest, &["--function-name"]).and_then(svc) {
                    out.push((t, "aws"));
                }
            }
            ("gcloud", "run", "deploy") | ("gcloud", "functions", "deploy") => {
                if let Some(t) = positional(rest, 3).and_then(svc) {
                    out.push((t, "gcp"));
                }
            }
            ("supabase", "functions", "deploy") => {
                if let Some(t) = positional(rest, 3).and_then(svc) {
                    out.push((t, "supabase"));
                }
            }
            ("supabase", "db", "push") => {
                if let Some(id) = Id::from_name(Family::Store, "supabase-db") {
                    out.push((Target::Part(id), "supabase"));
                }
            }
            ("flyctl" | "fly", "deploy", _) => match flag(rest, &["-a", "--app"]).and_then(svc) {
                Some(t) => out.push((t, "fly")),
                None => out.push((Target::Env { provider: "fly" }, "fly")),
            },
            ("skaffold", "run" | "deploy", _)
            | ("kubectl", "apply", _)
            | ("helm", "upgrade" | "install", _)
            | ("kustomize", "build", _) => out.push((
                Target::Env {
                    provider: "kubernetes",
                },
                "kubernetes",
            )),
            ("vercel", "deploy", _) | ("vercel", "--prod", _) => {
                out.push((Target::Env { provider: "vercel" }, "vercel"))
            }
            ("wrangler", "deploy" | "publish", _) => out.push((
                Target::Env {
                    provider: "cloudflare",
                },
                "cloudflare",
            )),
            ("netlify", "deploy", _) => out.push((
                Target::Env {
                    provider: "netlify",
                },
                "netlify",
            )),
            ("terraform" | "tofu", "apply", _) => out.push((Target::Terraform, "terraform")),
            ("terraform" | "tofu", a, _) if a.starts_with("-chdir") && r(2) == "apply" => {
                out.push((Target::Terraform, "terraform"))
            }
            _ => {}
        }
    }
    out.dedup();
    out
}

/// Deploy targets of a marketplace action step.
fn action_targets(uses: &str, with: Option<&Value>) -> Vec<(Target, &'static str)> {
    let input = |k: &str| with.and_then(|w| w.get(k)).and_then(Value::as_str);
    let action = uses.split('@').next().unwrap_or(uses);
    let mut out = Vec::new();
    match action {
        "aws-actions/amazon-ecs-deploy-task-definition" => {
            if let Some(t) = input("service").and_then(svc) {
                out.push((t, "aws"));
            }
        }
        "google-github-actions/deploy-cloudrun" => {
            if let Some(t) = input("service").or(input("job")).and_then(svc) {
                out.push((t, "gcp"));
            }
        }
        "google-github-actions/deploy-cloud-functions" => {
            if let Some(t) = input("name").and_then(svc) {
                out.push((t, "gcp"));
            }
        }
        "azure/webapps-deploy" | "azure/functions-action" => {
            if let Some(t) = input("app-name").and_then(svc) {
                out.push((t, "azure"));
            }
        }
        "cloudflare/wrangler-action" => out.push((
            Target::Env {
                provider: "cloudflare",
            },
            "cloudflare",
        )),
        "amondnet/vercel-action" => out.push((Target::Env { provider: "vercel" }, "vercel")),
        "superfly/flyctl-actions" => {
            if input("args").is_some_and(|a| a.contains("deploy")) {
                out.push((Target::Env { provider: "fly" }, "fly"));
            }
        }
        "hashicorp/terraform-github-actions" => out.push((Target::Terraform, "terraform")),
        _ => {}
    }
    out
}

fn is_off(job: &Value) -> bool {
    match job.get("if") {
        Some(Value::Bool(false)) => true,
        Some(Value::String(s)) => {
            let s = s
                .trim()
                .trim_start_matches("${{")
                .trim_end_matches("}}")
                .trim();
            s == "false"
        }
        _ => false,
    }
}

impl Extractor for Ci {
    fn name(&self) -> &'static str {
        "ci"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        let mut f = cx.fragment(self.name());
        let gha = Id::from_name(Family::Ext, "github-actions").expect("valid");
        let tf = Id::from_name(Family::Ext, "terraform").expect("valid");
        let workflows: Vec<&str> = cx
            .files
            .under(".github/workflows")
            .filter(|p| p.ends_with(".yml") || p.ends_with(".yaml"))
            .collect();
        for rel in workflows {
            let src = match cx.files.read(rel) {
                Ok(s) => s,
                Err(e) => {
                    f.warn(WarningCode::Refused, &At::new(rel, None), e.to_string());
                    continue;
                }
            };
            let doc: Value = match serde_yaml_ng::from_str(&src) {
                Ok(v) => v,
                Err(e) => {
                    let line = e.location().map(|l| l.line() as u32);
                    f.warn(
                        WarningCode::Unparsed,
                        &At::new(rel, line),
                        format!("not valid YAML: {e}"),
                    );
                    continue;
                }
            };
            let Some(jobs) = doc.get("jobs").and_then(Value::as_mapping) else {
                continue;
            };
            for (jname, job) in jobs {
                let jname = jname.as_str().unwrap_or("job");
                let job_at = At::new(rel, line_of(&src, &format!("\n  {jname}:")).map(|l| l + 1));
                let mut found: Vec<(Target, &'static str, At)> = Vec::new();
                // Directories the job builds images from (`docker build DIR`).
                let mut built: Vec<(String, At)> = Vec::new();
                for step in job
                    .get("steps")
                    .and_then(Value::as_sequence)
                    .into_iter()
                    .flatten()
                {
                    if is_off(step) {
                        continue;
                    }
                    if let Some(run) = step.get("run").and_then(Value::as_str) {
                        for line in run.lines() {
                            let l = line.trim();
                            if l.starts_with('#') {
                                continue;
                            }
                            for (t, p) in command_targets(l) {
                                let at = At::new(rel, line_of(&src, l).or(job_at.line));
                                found.push((t, p, at));
                            }
                            if let Some(dir) = build_context(l) {
                                built.push((dir, At::new(rel, line_of(&src, l).or(job_at.line))));
                            }
                        }
                    }
                    if let Some(uses) = step.get("uses").and_then(Value::as_str) {
                        for (t, p) in action_targets(uses, step.get("with")) {
                            let at = At::new(rel, line_of(&src, uses).or(job_at.line));
                            found.push((t, p, at));
                        }
                    }
                }
                if found.is_empty() {
                    continue;
                }
                if is_off(job) {
                    f.warn(
                        WarningCode::Inactive,
                        &job_at,
                        format!("deploy job `{jname}` has `if: false`: not drawn"),
                    );
                    continue;
                }
                let first = &found[0].2;
                f.node(
                    gha.clone(),
                    Kind::External,
                    "GitHub Actions",
                    Source::Declared,
                    first,
                )
                .layer = Some(DELIVERY.into());

                if let Some(env_name) = match job.get("environment") {
                    Some(Value::String(s)) => Some(s.clone()),
                    Some(e) => e.get("name").and_then(Value::as_str).map(str::to_string),
                    None => None,
                } {
                    let provider = found
                        .iter()
                        .map(|(_, p, _)| *p)
                        .find(|p| *p != "terraform")
                        .unwrap_or("github");
                    let stage = literal_part(&env_name);
                    if !stage.is_empty() {
                        let e = f.environment(
                            env_id(provider, Some(&stage)),
                            &format!("{provider} {stage}"),
                            Source::Declared,
                            &job_at,
                        );
                        e.put("provider", Some(provider));
                        e.put("stage", Some(stage));
                    }
                }

                // A job that builds one directory and deploys one named part
                // ships that directory's code as the part: the linker joins
                // them (`deploy-build`).
                let named: Vec<&Id> = found
                    .iter()
                    .filter_map(|(t, _, _)| match t {
                        Target::Part(id) if id.family() == Family::Svc => Some(id),
                        _ => None,
                    })
                    .collect();
                if let ([(dir, at)], [id]) = (built.as_slice(), named.as_slice()) {
                    f.record(
                        crate::record::RecordKind::Build,
                        Some(id),
                        dir.rsplit('/').next().unwrap_or(dir).to_string(),
                        Some(dir.clone()),
                        vec![],
                        Source::Inferred,
                        at,
                    );
                }
                for (t, _, at) in found {
                    let (kind, to) = match t {
                        Target::Part(id) => {
                            if !f.has(&id) {
                                // A stub: the extractor that owns the part fills it in.
                                let kind = if id.family() == Family::Store {
                                    Kind::Datastore
                                } else {
                                    Kind::Service
                                };
                                let name = id.slug().to_string();
                                f.node(id.clone(), kind, &name, Source::Inferred, &at).stub = true;
                            }
                            (EdgeKind::DeploysTo, id)
                        }
                        Target::Env { provider } => (EdgeKind::DeploysTo, env_id(provider, None)),
                        Target::Terraform => {
                            f.node(
                                tf.clone(),
                                Kind::External,
                                "Terraform",
                                Source::Inferred,
                                &at,
                            )
                            .layer = Some(DELIVERY.into());
                            (EdgeKind::Calls, tf.clone())
                        }
                    };
                    f.edge(&gha, kind, &to, Source::Declared, &at).layer = Some(DELIVERY.into());
                }
            }
        }
        Ok(f)
    }
}

/// Replace each `deploys_to env:<provider>` edge with one `deploys_to` edge
/// per part that runs on an environment of that provider (`env:fly`,
/// `env:kubernetes-larder`). Edges with no such part are dropped.
pub fn expand_env_deploys(g: &mut Graph) {
    let env_edges: Vec<usize> = g
        .edges
        .iter()
        .enumerate()
        .filter(|(_, e)| e.kind == EdgeKind::DeploysTo && e.to.family() == Family::Env)
        .map(|(i, _)| i)
        .collect();
    if env_edges.is_empty() {
        return;
    }
    let mut added = Vec::new();
    for &i in &env_edges {
        let e = &g.edges[i];
        let prefix = format!("{}-", e.to.as_str());
        let mut targets: Vec<&Id> = g
            .edges
            .iter()
            .filter(|r| {
                r.kind == EdgeKind::RunsOn && (r.to == e.to || r.to.as_str().starts_with(&prefix))
            })
            .map(|r| &r.from)
            .collect();
        targets.sort();
        targets.dedup();
        for t in targets {
            if g.edges
                .iter()
                .any(|x| x.from == e.from && x.kind == EdgeKind::DeploysTo && &x.to == t)
            {
                continue;
            }
            let mut n = e.clone();
            n.to = t.clone();
            added.push(n);
        }
    }
    let mut i = 0;
    g.edges.retain(|_| {
        let keep = !env_edges.contains(&i);
        i += 1;
        keep
    });
    g.edges.extend(added);
    g.edges
        .sort_by(|a, b| (&a.from, a.kind, &a.to).cmp(&(&b.from, b.kind, &b.to)));
    g.edges.dedup_by(|a, b| a.key() == b.key());
}

#[cfg(test)]
mod tests {
    #[test]
    fn docker_build_contexts() {
        assert_eq!(
            build_context("docker build -t \"$IMAGE\" services/api").as_deref(),
            Some("services/api")
        );
        assert_eq!(
            build_context("docker buildx build --platform linux/amd64 -f api/Dockerfile ./api/")
                .as_deref(),
            Some("api")
        );
        assert_eq!(build_context("docker build -t x ."), None);
        assert_eq!(build_context("docker build -t x $CTX"), None);
        assert_eq!(build_context("docker push x"), None);
    }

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
    fn deploy_steps_become_edges() {
        let (_t, cx) = cx(&[(
            ".github/workflows/deploy.yml",
            r#"
jobs:
  test:
    steps:
      - run: npm test
  api:
    environment: production
    steps:
      - run: |
          docker build -t x services/api
          aws ecs update-service --cluster c --service ${NAME}-api --force-new-deployment
      - run: aws lambda update-function-code --function-name "${NAME}-notifier" --zip-file fileb://x.zip
      - run: supabase functions deploy weekly-digest --project-ref "$REF"
      - run: supabase db push
      - uses: google-github-actions/deploy-cloudrun@v2
        with:
          service: checkout
  cluster:
    steps:
      - run: skaffold run --default-repo=r
  infra:
    steps:
      - run: terraform apply -input=false tfplan
  prod:
    if: false
    steps:
      - run: flyctl deploy -a web
"#,
        )]);
        let f = Ci.extract(&cx).unwrap();
        let edges: Vec<String> = f
            .graph
            .edges
            .iter()
            .map(|e| format!("{} {} {}", e.from, e.kind, e.to))
            .collect();
        for want in [
            "ext:github-actions deploys_to svc:api",
            "ext:github-actions deploys_to svc:notifier",
            "ext:github-actions deploys_to svc:weekly-digest",
            "ext:github-actions deploys_to store:supabase-db",
            "ext:github-actions deploys_to svc:checkout",
            "ext:github-actions deploys_to env:kubernetes",
            "ext:github-actions calls ext:terraform",
        ] {
            assert!(edges.iter().any(|e| e == want), "{want} not in {edges:?}");
        }
        assert!(!edges.iter().any(|e| e.contains("svc:web")));
        assert_eq!(f.graph.variants[0].id.as_str(), "env:aws-production");
        assert_eq!(f.warnings[0].code, WarningCode::Inactive);
        assert!(
            f.graph
                .edges
                .iter()
                .all(|e| e.layer.as_deref() == Some(DELIVERY))
        );
    }

    #[test]
    fn env_deploys_expand_to_parts() {
        let mut g = Graph::default();
        let id = |s: &str| Id::parse(s).unwrap();
        let gha = id("ext:github-actions");
        for p in ["svc:a", "svc:b"] {
            g.edges.push(rosetta_ir::Edge::new(
                id(p),
                EdgeKind::RunsOn,
                id("env:kubernetes-shop"),
            ));
        }
        g.edges.push(rosetta_ir::Edge::new(
            id("svc:c"),
            EdgeKind::RunsOn,
            id("env:fly"),
        ));
        g.edges.push(rosetta_ir::Edge::new(
            gha.clone(),
            EdgeKind::DeploysTo,
            id("env:kubernetes"),
        ));
        expand_env_deploys(&mut g);
        let deploys: Vec<&str> = g
            .edges
            .iter()
            .filter(|e| e.kind == EdgeKind::DeploysTo)
            .map(|e| e.to.as_str())
            .collect();
        assert_eq!(deploys, ["svc:a", "svc:b"]);
    }
}
