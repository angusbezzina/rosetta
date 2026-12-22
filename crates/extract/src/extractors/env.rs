//! Env and config variable names, never values (E2.8).
//!
//! Each name becomes a `config` record on the part that reads it, with the
//! registry service its prefix reveals (`STRIPE_` -> `stripe`) as detail:
//! - env templates (`.env.example`, `.env.sample`, `.env.template`...):
//!   `NAME=` lines, attached to the unit the file sits in. Commented-out
//!   names are skipped: they are not read. `.env` itself is refused by
//!   [`crate::RepoFiles`] and never opened.
//! - docker-compose `environment:` keys, attached to the compose service.
//! - Code that reads the environment: `process.env.NAME`,
//!   `import.meta.env.NAME`, `os.environ["NAME"]`, `os.getenv("NAME")`,
//!   `os.Getenv("NAME")`, `env::var("NAME")`, `Deno.env.get("NAME")`, attached to the unit the file
//!   belongs to. Test and mock files are skipped.
//!
//! Code that reads a vendor's variables (`POSTMARK_SERVER_TOKEN`) also gets
//! an inferred `calls` edge to that vendor, unless the file is dead code
//! (see the manifest scanner): HTTP clients need no SDK to show up.
//!
//! Kubernetes `env:` names are recorded by the Kubernetes extractor, which
//! knows the workload. Records never hold a value; the regexes capture
//! names only.
//!
//! The inferred vendor edge has `basis = configuration` and the registry
//! category as `purpose`. An optional setting can exist with no request.

use crate::extractors::compose::{is_compose_file, kind_for_image};
use crate::extractors::manifests::UnitSources;
use crate::files::{is_secret_path, parent};
use crate::registry::{Registry, Role, Service};
use crate::unit::{Unit, owner_of, unit_of, units};
use crate::{At, Context, ExtractError, Extractor, Fragment, RecordKind, WarningCode, line_at};
use regex::Regex;
use rosetta_ir::{EdgeKind, Id, Kind, Source};
use serde_yaml_ng::Value;
use std::collections::BTreeMap;
use std::sync::LazyLock;

pub struct Env;

/// `.env.example` and friends: env files that hold names, not secrets.
pub fn is_env_template(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel).to_ascii_lowercase();
    (name.starts_with(".env") || name.ends_with(".env.example") || name == "env.example")
        && !is_secret_path(rel)
}

static NAME_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*(?:export\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*=").expect("valid regex")
});

pub(crate) static CODE_READ: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"(?:process\.env|import\.meta\.env)(?:\.([A-Z][A-Z0-9_]*)|\[\s*['"]([A-Z][A-Z0-9_]*)['"]\s*\])"#,
        r#"|os\.environ(?:\.get)?\s*[\[(]\s*['"]([A-Z][A-Z0-9_]*)['"]"#,
        r#"|os\.getenv\(\s*['"]([A-Z][A-Z0-9_]*)['"]"#,
        r#"|os\.(?:Getenv|LookupEnv)\(\s*"([A-Z][A-Z0-9_]*)""#,
        r#"|env::var(?:_os)?\(\s*"([A-Z][A-Z0-9_]*)""#,
        r#"|Deno\.env\.get\(\s*['"]([A-Z][A-Z0-9_]*)['"]"#,
    ))
    .expect("valid regex")
});

const CODE_EXTS: &[&str] = &["ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "go", "rs"];
const SKIP_SEGMENTS: &[&str] = &[
    "test",
    "tests",
    "__tests__",
    "spec",
    "e2e",
    "mocks",
    "__mocks__",
    "fixtures",
];

fn hint(reg: &Registry, name: &str) -> Option<String> {
    reg.for_env(name).map(|s| s.id.clone())
}

impl Extractor for Env {
    fn name(&self) -> &'static str {
        "env"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        let mut f = cx.fragment(self.name());
        let reg = Registry::get();
        let all_units = units(cx);
        let unit_dirs: Vec<String> = all_units.iter().map(|u| u.dir.clone()).collect();
        let mut live: BTreeMap<String, UnitSources> = BTreeMap::new();
        let record = |f: &mut Fragment, part: Option<&Id>, name: &str, at: &At| {
            f.record(
                RecordKind::Config,
                part,
                name,
                hint(reg, name),
                Vec::new(),
                Source::Declared,
                at,
            );
        };

        for rel in cx.files.all() {
            // Env templates.
            if is_env_template(rel) {
                let src = match cx.files.read(rel) {
                    Ok(s) => s,
                    Err(e) => {
                        f.warn(WarningCode::Refused, &At::new(rel, None), e.to_string());
                        continue;
                    }
                };
                let part = owner_of(cx, parent(rel)).map(|u: Unit| u.id);
                for c in NAME_LINE.captures_iter(&src) {
                    let m = c.get(1).expect("group 1");
                    record(
                        &mut f,
                        part.as_ref(),
                        m.as_str(),
                        &At::new(rel, Some(line_at(&src, m.start()))),
                    );
                }
                continue;
            }

            // docker-compose environment keys.
            if is_compose_file(rel) {
                let Ok(src) = cx.files.read(rel) else {
                    continue;
                };
                let Ok(doc) = serde_yaml_ng::from_str::<Value>(&src) else {
                    continue;
                };
                let Some(services) = doc.get("services").and_then(Value::as_mapping) else {
                    continue;
                };
                for (key, svc) in services {
                    let Some(name) = key.as_str() else { continue };
                    let kind = match (svc.get("build"), svc.get("image").and_then(Value::as_str)) {
                        (None, Some(img)) => kind_for_image(img),
                        _ => Kind::Service,
                    };
                    let Some(id) = Id::from_name(kind.family(), name) else {
                        continue;
                    };
                    let names: Vec<String> = match svc.get("environment") {
                        Some(Value::Mapping(m)) => m
                            .keys()
                            .filter_map(|k| k.as_str().map(str::to_string))
                            .collect(),
                        Some(Value::Sequence(s)) => s
                            .iter()
                            .filter_map(Value::as_str)
                            .map(|e| e.split('=').next().unwrap_or(e).to_string())
                            .collect(),
                        _ => Vec::new(),
                    };
                    for n in names {
                        let line = crate::line_of(&src, &format!("{n}:"))
                            .or(crate::line_of(&src, &format!("{n}=")))
                            .or(crate::line_of(&src, &format!("- {n}")));
                        record(&mut f, Some(&id), &n, &At::new(rel, line));
                    }
                }
                continue;
            }

            // Env reads in code.
            let ext = rel.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
            if !CODE_EXTS.contains(&ext) || rel.split('/').any(|s| SKIP_SEGMENTS.contains(&s)) {
                continue;
            }
            let Ok(src) = cx.files.read(rel) else {
                continue;
            };
            if !(src.contains("env") || src.contains("Getenv") || src.contains("environ")) {
                continue;
            }
            let unit = unit_of(&all_units, rel);
            let part = unit.map(|u| u.id.clone());
            let mut vendors: Vec<(&Service, At)> = Vec::new();
            for c in CODE_READ.captures_iter(&src) {
                let Some(m) = c.iter().skip(1).flatten().next() else {
                    continue;
                };
                let at = At::new(rel, Some(line_at(&src, m.start())));
                record(&mut f, part.as_ref(), m.as_str(), &at);
                if let Some(s) = reg.for_env(m.as_str()).filter(|s| s.role == Role::Vendor)
                    && !vendors.iter().any(|(v, _)| v.id == s.id)
                {
                    vendors.push((s, at));
                }
            }
            // Code that reads a vendor's env vars talks to that vendor,
            // unless the code is dead.
            let Some(unit) = unit else { continue };
            if vendors.is_empty() {
                continue;
            }
            let sources = live
                .entry(unit.dir.clone())
                .or_insert_with(|| UnitSources::load(cx, unit, &unit_dirs));
            if sources.is_dead(unit, rel) {
                continue;
            }
            unit.stub_in(&mut f);
            for (s, at) in vendors {
                let kind = s.kind.unwrap_or(Kind::External);
                let Some(ext) = Id::from_name(kind.family(), &s.id) else {
                    continue;
                };
                f.node(ext.clone(), kind, &s.name, Source::Inferred, &at)
                    .attrs
                    .insert("category".into(), s.category.clone());
                let e = f.edge(&unit.id, EdgeKind::Calls, &ext, Source::Inferred, &at);
                e.attrs.insert("basis".into(), "configuration");
                e.attrs.insert("purpose".into(), s.category.clone());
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
    fn names_from_templates_compose_and_code_never_values() {
        let (_t, cx) = cx(&[
            ("package.json", r#"{"name":"shop"}"#),
            (
                ".env.example",
                "# Stripe\nSTRIPE_SECRET_KEY=canary-value-1\n# SENDGRID_API_KEY=x\nexport APP_URL=\"canary-value-2\"\n",
            ),
            (".env", "LEAKED=canary-value-3\n"),
            (
                "compose.yaml",
                "services:\n  api:\n    build: .\n    environment:\n      DATABASE_URL: canary-value-4\n  db:\n    image: postgres\n    environment:\n      - POSTGRES_PASSWORD=canary-value-5\n",
            ),
            (
                "src/pay.ts",
                "const k = process.env.STRIPE_SECRET_KEY;\nconst u = process.env['NEXT_PUBLIC_URL'];\n",
            ),
            ("worker/pyproject.toml", "[project]\nname = \"jobs\"\n"),
            (
                "worker/run.py",
                "import os\nos.environ[\"QUEUE_URL\"]\nos.getenv('SENTRY_DSN')\n",
            ),
            ("src/__tests__/x.ts", "process.env.TEST_ONLY\n"),
        ]);
        let f = Env.extract(&cx).unwrap();
        let got: Vec<(Option<&str>, &str, Option<&str>)> = f
            .records
            .iter()
            .map(|r| {
                (
                    r.part.as_ref().map(Id::as_str),
                    r.name.as_str(),
                    r.detail.as_deref(),
                )
            })
            .collect();
        for want in [
            (Some("svc:shop"), "STRIPE_SECRET_KEY", Some("stripe")),
            (Some("svc:shop"), "APP_URL", None),
            (Some("svc:api"), "DATABASE_URL", Some("postgres")),
            (Some("store:db"), "POSTGRES_PASSWORD", Some("postgres")),
            (Some("svc:shop"), "NEXT_PUBLIC_URL", None),
            (Some("svc:jobs"), "QUEUE_URL", None),
            (Some("svc:jobs"), "SENTRY_DSN", Some("sentry")),
        ] {
            assert!(got.contains(&want), "{want:?} not in {got:?}");
        }
        assert!(
            !got.iter()
                .any(|(_, n, _)| *n == "SENDGRID_API_KEY" || *n == "LEAKED" || *n == "TEST_ONLY")
        );
        assert!(!format!("{f:?}").contains("canary-value"));
    }

    #[test]
    fn vendor_env_reads_in_live_code_only() {
        let (_t, cx) = cx(&[
            ("jobs/pyproject.toml", "[project]\nname = \"jobs\"\n"),
            (
                "jobs/worker/email.py",
                "import os\nTOKEN = os.environ.get(\"POSTMARK_SERVER_TOKEN\")\n",
            ),
            (
                "jobs/legacy/smtp.py",
                "import os\nos.getenv(\"SENDGRID_API_KEY\")\n",
            ),
        ]);
        let f = Env.extract(&cx).unwrap();
        let edges: Vec<String> = f
            .graph
            .edges
            .iter()
            .map(|e| format!("{} {} {}", e.from, e.kind, e.to))
            .collect();
        assert_eq!(edges, ["svc:jobs calls ext:postmark"]);
    }
}
