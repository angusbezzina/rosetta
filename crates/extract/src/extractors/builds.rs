//! Builds: which directory each image is built from (E3.1's input).
//!
//! Every place that names both an image and its build context becomes a
//! `build` record (`name` is the image, `detail` the context directory):
//! - skaffold: `build.artifacts[]` (`image`, `context`, default `.`).
//!   Artifacts that only a profile adds are not built by default and are
//!   left out.
//! - GitHub Actions: `docker build -t IMAGE CONTEXT` and
//!   `docker buildx build` in `run:` steps, and `docker/build-push-action`
//!   (`context:`, `tags:`).
//! - docker-compose services with both `build:` and `image:`.
//!
//! The image is normalised by [`image_name`]: no registry, tag or digest.
//! `${{ ... }}` and `$VAR` parts are dropped; a build whose image is all
//! variables is not recorded. The linker matches these against the
//! `image` attrs of Kubernetes workloads and the like.

use crate::extractors::compose::is_compose_file;
use crate::files::{join, parent};
use crate::unit::literal_part;
use crate::{At, Context, ExtractError, Extractor, Fragment, RecordKind, line_of};
use rosetta_ir::Source;
use serde_yaml_ng::Value;

pub struct Builds;

pub use rosetta_link::image_name;

fn is_skaffold(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.starts_with("skaffold") && (name.ends_with(".yaml") || name.ends_with(".yml"))
}

/// An image reference with its variables removed, or `None` if nothing
/// literal is left.
fn literal_image(raw: &str) -> Option<String> {
    let raw = raw.trim().trim_matches(['"', '\'']);
    let name = image_name(raw);
    // Keep the path shape: drop variable segments, keep literal ones.
    let parts: Vec<String> = name
        .split('/')
        .map(|p| {
            if p.contains('$') {
                literal_part(p)
            } else {
                p.to_string()
            }
        })
        .filter(|p| !p.is_empty())
        .collect();
    let out = parts.join("/");
    (!out.is_empty()).then_some(out)
}

/// `docker build`/`docker buildx build` arguments: `(tags, context)`.
fn docker_build(line: &str) -> Option<(Vec<String>, String)> {
    let toks: Vec<&str> = line.split_whitespace().collect();
    let i = toks.iter().position(|t| *t == "docker")?;
    let rest = &toks[i + 1..];
    let rest = match rest {
        ["build", r @ ..] => r,
        ["buildx", "build", r @ ..] => r,
        ["image", "build", r @ ..] => r,
        _ => return None,
    };
    let mut tags = Vec::new();
    let mut context = None;
    let mut it = rest.iter();
    while let Some(t) = it.next() {
        match *t {
            "-t" | "--tag" => {
                if let Some(v) = it.next() {
                    tags.push(v.trim_matches(['"', '\'']).to_string());
                }
            }
            "-f" | "--file" | "--build-arg" | "--platform" | "--target" | "--cache-from"
            | "--cache-to" | "--label" | "--secret" | "--output" | "-o" => {
                it.next();
            }
            t if t.starts_with("--tag=") => tags.push(t["--tag=".len()..].to_string()),
            t if t.starts_with('-') => {}
            "&&" | ";" | "|" => break,
            t => context = Some(t.trim_matches(['"', '\'']).to_string()),
        }
    }
    Some((tags, context?))
}

impl Builds {
    fn record(f: &mut Fragment, image: &str, context: &str, at: &At) {
        let Some(name) = literal_image(image) else {
            return;
        };
        let ctx = context.trim_start_matches("./").trim_end_matches('/');
        let ctx = if ctx == "." { "" } else { ctx };
        f.record(
            RecordKind::Build,
            None,
            name,
            Some(ctx.to_string()),
            Vec::new(),
            Source::Declared,
            at,
        );
    }
}

impl Extractor for Builds {
    fn name(&self) -> &'static str {
        "builds"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        let mut f = cx.fragment(self.name());
        for rel in cx.files.all() {
            let workflow = rel.starts_with(".github/workflows/")
                && (rel.ends_with(".yml") || rel.ends_with(".yaml"));
            if !(is_skaffold(rel) || workflow || is_compose_file(rel)) {
                continue;
            }
            let Ok(src) = cx.files.read(rel) else {
                continue;
            };
            let dir = parent(rel);
            if is_skaffold(rel) {
                for doc in serde_yaml_ng::Deserializer::from_str(&src) {
                    let Ok(v) = Value::deserialize(doc) else {
                        continue;
                    };
                    let arts = v
                        .get("build")
                        .and_then(|b| b.get("artifacts"))
                        .and_then(Value::as_sequence);
                    for a in arts.into_iter().flatten() {
                        let Some(image) = a.get("image").and_then(Value::as_str) else {
                            continue;
                        };
                        let ctx = a.get("context").and_then(Value::as_str).unwrap_or(".");
                        let at = At::new(rel, line_of(&src, &format!("image: {image}")));
                        Builds::record(&mut f, image, &join(dir, ctx).unwrap_or_default(), &at);
                    }
                }
            } else if workflow {
                // Workflows run from the repo root.
                for (i, line) in src.lines().enumerate() {
                    if let Some((tags, ctx)) = docker_build(line) {
                        let at = At::new(rel, Some(i as u32 + 1));
                        for t in tags {
                            Builds::record(&mut f, &t, &ctx, &at);
                        }
                    }
                }
                if src.contains("docker/build-push-action") {
                    let Ok(v) = serde_yaml_ng::from_str::<Value>(&src) else {
                        continue;
                    };
                    let jobs = v.get("jobs").and_then(Value::as_mapping);
                    for (_, job) in jobs.into_iter().flatten() {
                        let steps = job.get("steps").and_then(Value::as_sequence);
                        for s in steps.into_iter().flatten() {
                            let uses = s.get("uses").and_then(Value::as_str).unwrap_or("");
                            if !uses.starts_with("docker/build-push-action") {
                                continue;
                            }
                            let with = s.get("with");
                            let ctx = with
                                .and_then(|w| w.get("context"))
                                .and_then(Value::as_str)
                                .unwrap_or(".");
                            let tags = with
                                .and_then(|w| w.get("tags"))
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            let at = At::new(rel, line_of(&src, "docker/build-push-action"));
                            for t in tags.split([',', '\n']).filter(|t| !t.trim().is_empty()) {
                                Builds::record(&mut f, t, ctx, &at);
                            }
                        }
                    }
                }
            } else {
                let Ok(v) = serde_yaml_ng::from_str::<Value>(&src) else {
                    continue;
                };
                let services = v.get("services").and_then(Value::as_mapping);
                for (key, svc) in services.into_iter().flatten() {
                    let (Some(image), Some(build)) =
                        (svc.get("image").and_then(Value::as_str), svc.get("build"))
                    else {
                        continue;
                    };
                    let ctx = build
                        .as_str()
                        .or_else(|| build.get("context").and_then(Value::as_str))
                        .unwrap_or(".");
                    let name = key.as_str().unwrap_or_default();
                    let at = At::new(rel, line_of(&src, &format!("{name}:")));
                    Builds::record(&mut f, image, &join(dir, ctx).unwrap_or_default(), &at);
                }
            }
        }
        Ok(f)
    }
}

use serde::Deserialize;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_names() {
        assert_eq!(image_name("ghcr.io/acme/api:1.2@sha256:ab"), "acme/api");
        assert_eq!(image_name("larder/cart"), "larder/cart");
        assert_eq!(image_name("localhost:5000/web:dev"), "web");
        assert_eq!(image_name("redis:7"), "redis");
        assert_eq!(
            literal_image("${{ env.REGISTRY }}/${NAME}-api:latest").as_deref(),
            Some("api")
        );
        assert_eq!(literal_image("$IMAGE"), None);
    }

    #[test]
    fn docker_build_lines() {
        assert_eq!(
            docker_build(r#"  docker build -t "$IMAGE" services/api"#),
            Some((vec!["$IMAGE".into()], "services/api".into()))
        );
        assert_eq!(
            docker_build("docker buildx build --push -f x/Dockerfile --tag=acme/web:1 ."),
            Some((vec!["acme/web:1".into()], ".".into()))
        );
        assert_eq!(docker_build("docker push acme/web"), None);
    }

    #[test]
    fn skaffold_artifacts_outside_profiles() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("skaffold.yaml"),
            "build:\n  artifacts:\n    - image: larder/cart\n      context: src/cart\nprofiles:\n  - name: t\n    build:\n      artifacts:\n        - image: larder/load\n          context: src/load\n",
        )
        .unwrap();
        let cx = Context::scan(tmp.path(), None, &[]).unwrap();
        let f = Builds.extract(&cx).unwrap();
        let got: Vec<(String, Option<String>)> = f
            .records
            .iter()
            .map(|r| (r.name.clone(), r.detail.clone()))
            .collect();
        assert_eq!(
            got,
            [("larder/cart".to_string(), Some("src/cart".to_string()))]
        );
    }
}
