//! docker-compose files (E2.2).
//!
//! Every compose service becomes a part that runs on `env:compose`:
//! - A service with `build:` is code in this repo. Its `path` is the build
//!   context, which links the container to the code inside it.
//! - A service with only `image:` becomes a part whose kind comes from the
//!   image, so `postgres:16` is a datastore and `redis:7` a cache.
//! - `depends_on`, `ports` and `image` are kept as attrs, and a top-level
//!   `name:` as `compose_project` (it names the domain, E3.6). Turning
//!   `depends_on` into calls/reads/writes is edge inference (E3.2).
//!
//! A compose file whose leading comments say it is local-only, or whose name
//! marks it as an override or dev file, still yields its parts, but each
//! part gets `scope = local` and the file gets an `inactive` warning.
//! Environment values are never read; env names are E2.8's job.

use crate::files::{join, parent};
use crate::{At, Context, ExtractError, Extractor, Fragment, WarningCode, env_id, line_of};
use rosetta_ir::{EdgeKind, Id, Kind, Source};
use serde_yaml_ng::Value;

pub struct Compose;

pub fn is_compose_file(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let stem = name.trim_end_matches(".yml").trim_end_matches(".yaml");
    (name.ends_with(".yml") || name.ends_with(".yaml"))
        && (stem == "compose"
            || stem == "docker-compose"
            || stem.starts_with("docker-compose.")
            || stem.starts_with("compose."))
}

/// The kind a well-known image implies.
pub fn kind_for_image(image: &str) -> Kind {
    let repo = image.split([':', '@']).next().unwrap_or(image);
    let base = repo.rsplit('/').next().unwrap_or(repo);
    match base {
        "postgres" | "postgis" | "mysql" | "mariadb" | "mongo" | "mongodb" | "cockroach"
        | "clickhouse-server" | "cassandra" | "neo4j" | "couchdb" | "timescaledb"
        | "supabase-postgres" => Kind::Datastore,
        "redis" | "valkey" | "memcached" | "keydb" | "dragonfly" => Kind::Cache,
        "rabbitmq" | "nats" | "kafka" | "cp-kafka" | "redpanda" | "zookeeper" | "elasticmq" => {
            Kind::Queue
        }
        "minio" | "azurite" | "fake-gcs-server" => Kind::ObjectStorage,
        "elasticsearch" | "opensearch" | "meilisearch" | "typesense" | "qdrant" => Kind::Datastore,
        _ => Kind::Service,
    }
}

fn local_only(rel: &str, src: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel).to_ascii_lowercase();
    if [".override.", ".dev.", ".local.", ".test."]
        .iter()
        .any(|m| name.contains(m))
    {
        return true;
    }
    src.lines()
        .take_while(|l| l.trim().is_empty() || l.trim_start().starts_with('#'))
        .any(|l| {
            let l = l.to_ascii_lowercase();
            l.contains("local") || l.contains("development only") || l.contains("not deployed")
        })
}

impl Extractor for Compose {
    fn name(&self) -> &'static str {
        "compose"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        let mut f = cx.fragment(self.name());
        let files: Vec<&str> = cx
            .files
            .all()
            .iter()
            .map(String::as_str)
            .filter(|p| is_compose_file(p))
            .collect();
        for rel in files {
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
            let Some(services) = doc.get("services").and_then(Value::as_mapping) else {
                continue;
            };
            let local = local_only(rel, &src);
            let project = doc.get("name").and_then(Value::as_str).map(str::to_string);
            if local {
                f.warn(
                    WarningCode::Inactive,
                    &At::new(rel, Some(1)),
                    "compose file is local-only: its parts are local stand-ins",
                );
            }
            let env = env_id("compose", None);
            f.environment(
                env.clone(),
                "docker compose",
                Source::Declared,
                &At::new(rel, None),
            )
            .provider = Some("compose".into());
            let dir = parent(rel);

            for (key, svc) in services {
                let Some(name) = key.as_str() else { continue };
                let at = At::new(
                    rel,
                    line_of(&src, &format!("\n  {name}:"))
                        .map(|l| l + 1)
                        .or(line_of(&src, name)),
                );
                let image = svc.get("image").and_then(Value::as_str);
                let build_ctx = match svc.get("build") {
                    Some(Value::String(s)) => Some(s.clone()),
                    Some(b) => b.get("context").and_then(Value::as_str).map(str::to_string),
                    None => None,
                };
                let kind = match (&build_ctx, image) {
                    (None, Some(img)) => kind_for_image(img),
                    _ => Kind::Service,
                };
                let Some(id) = Id::from_name(kind.family(), name) else {
                    continue;
                };
                let node = f.node(id.clone(), kind, name, Source::Declared, &at);
                if let Some(ctx) = &build_ctx {
                    node.path = join(dir, ctx);
                }
                if let Some(img) = image {
                    node.attrs.insert("image".into(), img.to_string());
                }
                if local {
                    node.attrs.insert("scope".into(), "local".into());
                }
                if let Some(p) = &project {
                    node.attrs.insert("compose_project".into(), p.clone());
                }
                let ports: Vec<String> = svc
                    .get("ports")
                    .and_then(Value::as_sequence)
                    .map(|s| {
                        s.iter()
                            .filter_map(|p| match p {
                                Value::String(s) => {
                                    Some(s.rsplit(':').next().unwrap_or(s).to_string())
                                }
                                Value::Number(n) => Some(n.to_string()),
                                other => other.get("target").map(|t| match t {
                                    Value::Number(n) => n.to_string(),
                                    Value::String(s) => s.clone(),
                                    _ => String::new(),
                                }),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if !ports.is_empty() {
                    node.attrs.insert("ports".into(), ports.join(","));
                }
                let deps: Vec<String> = match svc.get("depends_on") {
                    Some(Value::Sequence(s)) => s
                        .iter()
                        .filter_map(|d| d.as_str().map(str::to_string))
                        .collect(),
                    Some(Value::Mapping(m)) => m
                        .keys()
                        .filter_map(|d| d.as_str().map(str::to_string))
                        .collect(),
                    _ => Vec::new(),
                };
                if !deps.is_empty() {
                    node.attrs.insert("depends_on".into(), deps.join(","));
                }
                f.edge(&id, EdgeKind::RunsOn, &env, Source::Declared, &at);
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
    fn services_with_code_roots_and_image_kinds() {
        let (_t, cx) = cx(&[(
            "deploy/compose.yaml",
            "services:\n  api:\n    build:\n      context: ../services/api\n    ports: [\"8080:80\"]\n    depends_on: [db, cache]\n    environment:\n      SECRET: canary-value\n  db:\n    image: postgres:16\n  cache:\n    image: redis:7-alpine\n",
        )]);
        let f = Compose.extract(&cx).unwrap();
        let ids: Vec<&str> = f.graph.nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["svc:api", "store:db", "store:cache"]);
        let api = &f.graph.nodes[0];
        assert_eq!(api.path.as_deref(), Some("services/api"));
        assert_eq!(api.attrs["ports"], "80");
        assert_eq!(api.attrs["depends_on"], "db,cache");
        assert_eq!(api.provenance[0].evidence[0].line, Some(2));
        assert_eq!(f.graph.nodes[2].kind, Kind::Cache);
        assert!(!format!("{f:?}").contains("canary-value"));
        assert!(f.warnings.is_empty());
    }

    #[test]
    fn local_only_files_are_marked() {
        let (_t, cx) = cx(&[(
            "docker-compose.yml",
            "# Local development only.\nservices:\n  db:\n    image: postgres\n",
        )]);
        let f = Compose.extract(&cx).unwrap();
        assert_eq!(f.graph.nodes[0].attrs["scope"], "local");
        assert_eq!(f.warnings[0].code, WarningCode::Inactive);
    }

    #[test]
    fn compose_file_names() {
        for p in [
            "compose.yml",
            "a/docker-compose.yaml",
            "docker-compose.prod.yml",
            "compose.override.yaml",
        ] {
            assert!(is_compose_file(p), "{p}");
        }
        for p in ["composer.json", "docker-compose.json", "x/compose.ts"] {
            assert!(!is_compose_file(p), "{p}");
        }
    }
}
