//! Package manifests matched against the known-services registry (E2.7).
//!
//! Reads runtime dependencies (never dev ones) from `package.json`,
//! `pyproject.toml`, `requirements*.txt`, `Cargo.toml` and `go.mod`. A
//! dependency the registry maps to a **vendor** becomes an `ext:` part with
//! its category, and an inferred `calls` edge from the code unit that
//! declares it (see [`crate::unit`]). A **technology** (Postgres, Redis) is
//! listed on the unit's `technologies` attr instead.
//!
//! A dependency is not proof of use, so the unit's source is checked for
//! imports of the package:
//! - imported by live code: drawn, with evidence at the import;
//! - imported only by dead code (a file under `legacy/`, `deprecated/` and
//!   the like, or a JS/TS file that nothing imports and that is not a
//!   framework entry): an `inactive` warning, no part;
//! - not imported at all: drawn (SDKs such as `ddtrace` work through a
//!   wrapper command), marked `evidence = manifest`.
//!
//! Unknown packages whose names look like vendor SDKs (`*-sdk`, `*-client`)
//! are `first_seen` warnings; other unknown packages are ordinary libraries.
//!
//! Vendor edges record the category in `purpose` and carry `basis = import`
//! or `basis = dependency`. Either can help locate integration code. A
//! request or callback needs separate source evidence.

use crate::files::{parent, under};
use crate::registry::{Ecosystem, Registry, Role, Service};
use crate::unit::{Unit, files_in, unit_at};
use crate::{At, Context, ExtractError, Extractor, Fragment, RecordKind, WarningCode, line_of};
use regex::Regex;
use rosetta_ir::{EdgeKind, Id, Source};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

pub struct Manifests;

/// A declared dependency.
#[derive(Debug, Clone)]
struct Dep {
    eco: Ecosystem,
    name: String,
    at: At,
}

fn manifest_eco(rel: &str) -> Option<Ecosystem> {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    match name {
        "package.json" => Some(Ecosystem::Npm),
        "pyproject.toml" | "Pipfile" => Some(Ecosystem::Pypi),
        "Cargo.toml" => Some(Ecosystem::Crates),
        "go.mod" => Some(Ecosystem::Go),
        n if n.starts_with("requirements") && n.ends_with(".txt") => {
            // requirements-dev.txt, requirements/test.txt are not runtime.
            (!["dev", "test", "lint", "docs"]
                .iter()
                .any(|d| n.contains(d) || rel.contains(&format!("/{d}"))))
            .then_some(Ecosystem::Pypi)
        }
        _ => None,
    }
}

fn deps(rel: &str, src: &str, eco: Ecosystem) -> Vec<Dep> {
    let at = |name: &str| {
        At::new(
            rel,
            line_of(src, &format!("\"{name}\"")).or(line_of(src, name)),
        )
    };
    let mk = |name: &str| Dep {
        eco,
        name: name.to_string(),
        at: at(name),
    };
    let file = rel.rsplit('/').next().unwrap_or(rel);
    match file {
        "package.json" => {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(src) else {
                return Vec::new();
            };
            ["dependencies", "optionalDependencies", "peerDependencies"]
                .iter()
                .filter_map(|k| v.get(k).and_then(|d| d.as_object()))
                .flat_map(|d| d.keys())
                .map(|k| mk(k))
                .collect()
        }
        "pyproject.toml" => {
            let Ok(t) = src.parse::<toml::Table>() else {
                return Vec::new();
            };
            let mut out = Vec::new();
            if let Some(list) = t
                .get("project")
                .and_then(|p| p.get("dependencies"))
                .and_then(|d| d.as_array())
            {
                out.extend(
                    list.iter()
                        .filter_map(|s| s.as_str())
                        .map(|s| mk(req_name(s))),
                );
            }
            if let Some(tbl) = t
                .get("tool")
                .and_then(|p| p.get("poetry"))
                .and_then(|p| p.get("dependencies"))
                .and_then(|d| d.as_table())
            {
                out.extend(tbl.keys().filter(|k| *k != "python").map(|k| mk(k)));
            }
            out
        }
        "Cargo.toml" => {
            let Ok(t) = src.parse::<toml::Table>() else {
                return Vec::new();
            };
            t.get("dependencies")
                .and_then(|d| d.as_table())
                .map(|d| d.keys().map(|k| mk(k)).collect())
                .unwrap_or_default()
        }
        "go.mod" => {
            let mut out = Vec::new();
            let mut in_block = false;
            for line in src.lines() {
                let l = line.trim();
                if l.starts_with("require (") {
                    in_block = true;
                    continue;
                }
                if in_block && l == ")" {
                    in_block = false;
                    continue;
                }
                let spec = if in_block {
                    Some(l)
                } else {
                    l.strip_prefix("require ")
                };
                if let Some(path) = spec.and_then(|s| s.split_whitespace().next())
                    && !l.contains("// indirect")
                    && !path.starts_with("//")
                {
                    out.push(mk(path));
                }
            }
            out
        }
        _ => src
            .lines()
            .map(|l| l.split('#').next().unwrap_or("").trim())
            .filter(|l| !l.is_empty() && !l.starts_with('-'))
            .map(|l| mk(req_name(l)))
            .collect(),
    }
}

/// `sentry-sdk[fastapi]>=2; python_version>"3.8"` -> `sentry-sdk`.
fn req_name(spec: &str) -> &str {
    let end = spec
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
        .unwrap_or(spec.len());
    spec[..end].trim()
}

const SOURCE_EXTS: &[&str] = &["py", "ts", "tsx", "js", "jsx", "mjs", "cjs", "go", "rs"];
const DEAD_SEGMENTS: &[&str] = &[
    "legacy",
    "deprecated",
    "old",
    "unused",
    "archive",
    "attic",
    "dead",
];
const TEST_SEGMENTS: &[&str] = &[
    "test",
    "tests",
    "__tests__",
    "spec",
    "e2e",
    "mocks",
    "__mocks__",
    "fixtures",
];

fn ext(rel: &str) -> &str {
    rel.rsplit_once('.').map(|(_, e)| e).unwrap_or("")
}

fn segments(rel: &str) -> impl Iterator<Item = &str> {
    rel.split('/').take(rel.matches('/').count())
}

/// Whether a JS/TS file is something a framework or runtime loads by name.
fn js_entry(rel_in_unit: &str) -> bool {
    let name = rel_in_unit.rsplit('/').next().unwrap_or(rel_in_unit);
    let stem = name.split('.').next().unwrap_or(name);
    [
        "app/",
        "pages/",
        "src/app/",
        "src/pages/",
        "api/",
        "functions/",
        "routes/",
    ]
    .iter()
    .any(|p| rel_in_unit.starts_with(p))
        || [
            "index",
            "main",
            "server",
            "app",
            "worker",
            "middleware",
            "instrumentation",
            "handler",
        ]
        .contains(&stem)
        || name.contains(".config.")
}

/// Compile once per package, even when a project has many source files.
fn import_pattern(eco: Ecosystem, name: &str) -> Option<Regex> {
    let pat = match eco {
        Ecosystem::Npm => format!(
            r#"(?:from\s+|require\(\s*|import\(\s*|import\s+)['"]{}(?:/[^'"]*)?['"]"#,
            regex::escape(name)
        ),
        Ecosystem::Pypi => {
            let mut mods = vec![name.to_ascii_lowercase().replace(['-', '.'], "_")];
            for strip in ["_sdk", "_python", "_client"] {
                if let Some(m) = mods[0].strip_suffix(strip) {
                    mods.push(m.to_string());
                }
            }
            if let Some(m) = mods[0].strip_prefix("python_") {
                mods.push(m.to_string());
            }
            format!(
                r"(?m)^\s*(?:import|from)\s+(?:{})\b",
                mods.iter()
                    .map(|m| regex::escape(m))
                    .collect::<Vec<_>>()
                    .join("|")
            )
        }
        Ecosystem::Go => format!(r#""{}(?:/[^"]*)?""#, regex::escape(name)),
        Ecosystem::Crates => format!(r"\b{}::", regex::escape(&name.replace('-', "_"))),
    };
    Regex::new(&pat).ok()
}

/// Where a unit imports a package: live sites, and whether any dead ones.
struct Uses {
    live: Option<At>,
    dead: Option<At>,
}

/// A unit's source files, for import and liveness checks.
pub(crate) struct UnitSources {
    files: Vec<(String, String)>,
    imported: OnceLock<BTreeSet<String>>,
}

impl UnitSources {
    /// The unit's live-or-dead source files, as `(path, text)`.
    pub(crate) fn files(&self) -> &[(String, String)] {
        &self.files
    }

    pub(crate) fn load(cx: &Context, unit: &Unit, units: &[String]) -> UnitSources {
        let files = files_in(cx, &unit.dir)
            .iter()
            .filter(|p| SOURCE_EXTS.contains(&ext(p)))
            // Files of a nested unit belong to it.
            .filter(|p| {
                !units
                    .iter()
                    .any(|u| u.len() > unit.dir.len() && (u.is_empty() || under(p, u)))
            })
            .filter(|p| {
                let r = p.strip_prefix(&format!("{}/", unit.dir)).unwrap_or(p);
                !segments(r).any(|s| TEST_SEGMENTS.contains(&s))
                    && !r.contains(".test.")
                    && !r.contains(".spec.")
                    && !r.ends_with("_test.go")
                    && !r.ends_with("_test.py")
            })
            .filter_map(|p| cx.files.read(p).ok().map(|s| (p.clone(), s)))
            .collect();
        UnitSources {
            files,
            imported: OnceLock::new(),
        }
    }

    /// JS/TS imports can include the extension (`./client.ts`) or omit it
    /// (`./client`). Index both suffixes once per unit so explicit imports
    /// do not cause the request code they reference to be marked dead.
    fn imported_paths(&self) -> BTreeSet<String> {
        let mut candidates: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (path, _) in &self.files {
            if matches!(ext(path), "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs") {
                let name = path.rsplit('/').next().unwrap_or(path);
                let stem = name.split('.').next().unwrap_or(name);
                candidates.entry(stem).or_default().push(path);
                candidates.entry(name).or_default().push(path);
            }
        }
        let mut imported = BTreeSet::new();
        let longest = candidates.keys().map(|s| s.len()).max().unwrap_or(0);
        for (source, text) in &self.files {
            for suffix in text.split('/').skip(1) {
                for (end, _) in suffix.match_indices(['\'', '"']) {
                    if end > longest {
                        break;
                    }
                    if let Some(paths) = candidates.get(&suffix[..end]) {
                        for &path in paths {
                            if path != source {
                                imported.insert(path);
                            }
                        }
                    }
                }
            }
        }
        imported.into_iter().map(str::to_owned).collect()
    }

    /// Whether a file is dead code: under `legacy/` and the like, or a JS/TS
    /// file nothing imports that no framework loads by name.
    pub(crate) fn is_dead(&self, unit: &Unit, rel: &str) -> bool {
        let r = rel.strip_prefix(&format!("{}/", unit.dir)).unwrap_or(rel);
        if segments(r).any(|s| DEAD_SEGMENTS.contains(&s)) {
            return true;
        }
        if !matches!(ext(rel), "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs") || js_entry(r) {
            return false;
        }
        !self
            .imported
            .get_or_init(|| self.imported_paths())
            .contains(rel)
    }

    fn uses(&self, unit: &Unit, dep: &Dep) -> Uses {
        let mut u = Uses {
            live: None,
            dead: None,
        };
        let Some(pattern) = import_pattern(dep.eco, &dep.name) else {
            return u;
        };
        for (p, s) in &self.files {
            let wants = match dep.eco {
                Ecosystem::Npm => matches!(ext(p), "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs"),
                Ecosystem::Pypi => ext(p) == "py",
                Ecosystem::Go => ext(p) == "go",
                Ecosystem::Crates => ext(p) == "rs",
            };
            if !wants {
                continue;
            }
            if let Some(m) = pattern.find(s) {
                let at = At::new(p, Some(crate::line_at(s, m.start())));
                if self.is_dead(unit, p) {
                    u.dead.get_or_insert(at);
                } else {
                    u.live = Some(at);
                    break;
                }
            }
        }
        u
    }
}

fn sdk_like(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.ends_with("-sdk") || n.ends_with("_sdk") || n.contains("-sdk-") || n.ends_with("-client")
}

/// The unit a manifest belongs to: its own directory's unit, else (for a
/// `requirements.txt` with no manifest beside it) one keyed on that file.
fn manifest_unit(cx: &Context, rel: &str) -> Option<Unit> {
    let dir = parent(rel);
    unit_at(cx, dir).or_else(|| {
        let src = cx.files.read(rel).ok()?;
        let fp = rosetta_ir::Fingerprint::of(&src);
        let name = dir
            .rsplit('/')
            .next()
            .filter(|d| !d.is_empty())
            .unwrap_or("app");
        Some(Unit {
            id: rosetta_ir::mint(rosetta_ir::Family::Svc, None, &fp),
            kind: rosetta_ir::Kind::Service,
            name: name.to_string(),
            dir: dir.to_string(),
            declared: None,
            file: rel.to_string(),
            line: Some(1),
            fingerprint: fp,
        })
    })
}

impl Extractor for Manifests {
    fn name(&self) -> &'static str {
        "manifests"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        let mut f = cx.fragment(self.name());
        let reg = Registry::get();
        let manifests: Vec<(&str, Ecosystem)> = cx
            .files
            .all()
            .iter()
            .filter_map(|p| manifest_eco(p).map(|e| (p.as_str(), e)))
            .collect();
        let unit_dirs: Vec<String> = manifests
            .iter()
            .map(|(p, _)| parent(p).to_string())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();

        // Unit dir -> (unit, sources, deps).
        let mut by_unit: BTreeMap<String, (Unit, Vec<Dep>)> = BTreeMap::new();
        for (rel, eco) in &manifests {
            let src = match cx.files.read(rel) {
                Ok(s) => s,
                Err(e) => {
                    f.warn(WarningCode::Refused, &At::new(*rel, None), e.to_string());
                    continue;
                }
            };
            let Some(unit) = manifest_unit(cx, rel) else {
                continue;
            };
            let entry = by_unit
                .entry(unit.dir.clone())
                .or_insert_with(|| (unit, Vec::new()));
            entry.1.extend(deps(rel, &src, *eco));
        }

        let mut unknown: BTreeMap<String, At> = BTreeMap::new();
        // Unknown SDKs become questions for the part that depends on them.
        let mut ask: Vec<(rosetta_ir::Id, String, String, At)> = Vec::new();
        for (unit, deps) in by_unit.values() {
            let sources = UnitSources::load(cx, unit, &unit_dirs);
            let mut vendors: BTreeMap<&str, (&Service, &Dep, Uses)> = BTreeMap::new();
            let mut tech: BTreeSet<&str> = BTreeSet::new();
            for dep in deps {
                let Some(svc) = reg.for_package(dep.eco, &dep.name) else {
                    if sdk_like(&dep.name) {
                        unknown.entry(dep.name.clone()).or_insert(dep.at.clone());
                        let eco = format!("{:?}", dep.eco).to_ascii_lowercase();
                        ask.push((unit.id.clone(), eco, dep.name.clone(), dep.at.clone()));
                    }
                    continue;
                };
                if svc.role == Role::Technology {
                    tech.insert(&svc.name);
                    continue;
                }
                let uses = sources.uses(unit, dep);
                match vendors.get(svc.id.as_str()) {
                    // Keep the strongest evidence among a vendor's packages.
                    Some((_, _, u))
                        if u.live.is_some() || uses.live.is_none() && u.dead.is_none() => {}
                    _ => {
                        vendors.insert(&svc.id, (svc, dep, uses));
                    }
                }
            }
            let mut drawn = Vec::new();
            for (svc, dep, uses) in vendors.values() {
                match (&uses.live, &uses.dead) {
                    (None, Some(dead)) => f.warn(
                        WarningCode::Inactive,
                        dead,
                        format!(
                            "{} is in {} but only dead code imports `{}`: not drawn",
                            svc.name, dep.at.file, dep.name
                        ),
                    ),
                    (live, _) => drawn.push((*svc, *dep, live.clone())),
                }
            }
            if drawn.is_empty() && tech.is_empty() {
                continue;
            }
            let node = unit.stub_in(&mut f);
            if !tech.is_empty() {
                node.attrs.insert(
                    "technologies".into(),
                    tech.into_iter().collect::<Vec<_>>().join(","),
                );
            }
            for (svc, dep, live) in drawn {
                let Some(id) = Id::from_name(rosetta_ir::Family::Ext, &svc.id) else {
                    continue;
                };
                let n = f.node(
                    id.clone(),
                    svc.kind.unwrap_or(rosetta_ir::Kind::External),
                    &svc.name,
                    Source::Declared,
                    &dep.at,
                );
                n.attrs.insert("category".into(), svc.category.clone());
                if let Some(d) = &svc.docs {
                    n.attrs.insert("docs".into(), d.clone());
                }
                let at = live.clone().unwrap_or(dep.at.clone());
                let e = f.edge(&unit.id, EdgeKind::Calls, &id, Source::Inferred, &at);
                e.attrs.insert("purpose".into(), svc.category.clone());
                e.attrs.insert(
                    "basis".into(),
                    if live.is_some() {
                        "import"
                    } else {
                        "dependency"
                    },
                );
                if live.is_none() {
                    e.label = Some("declared dependency; no import found".into());
                }
            }
        }
        for (part, eco, name, at) in ask {
            f.record(
                RecordKind::Triage,
                Some(&part),
                format!("external:{eco}:{name}"),
                Some(format!(
                    "`{part}` depends on `{name}`, which looks like a vendor SDK: is it an external service?"
                )),
                Vec::new(),
                Source::Inferred,
                &at,
            );
        }
        for (name, at) in unknown {
            f.warn(
                WarningCode::FirstSeen,
                &at,
                format!("package `{name}` looks like a vendor SDK but is not in the registry"),
            );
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
    fn imported_stems_keep_self_references_and_neighbouring_units_separate() {
        let (_tmp, cx) = cx(&[
            ("ui/package.json", r#"{"name":"ui"}"#),
            (
                "ui/index.ts",
                "import './a/box'; import \"./café\"; import './legacy/drop'",
            ),
            ("ui/a/box.tsx", ""),
            ("ui/b/box.extra.ts", ""),
            ("ui/café.ts", ""),
            ("ui/legacy/drop.ts", ""),
            ("ui/alone.ts", "import './alone';"),
            ("ui-next/main.ts", "import './alone';"),
            ("ui2/main.ts", "import './alone';"),
        ]);
        let unit = unit_at(&cx, "ui").unwrap();
        let sources = UnitSources::load(&cx, &unit, &[]);
        assert_eq!(sources.files().len(), 6);
        for path in [
            "ui/a/box.tsx",
            "ui/b/box.extra.ts",
            "ui/café.ts",
            "ui/index.ts",
        ] {
            assert!(!sources.is_dead(&unit, path), "{path}");
        }
        assert!(sources.is_dead(&unit, "ui/alone.ts"));
        assert!(sources.is_dead(&unit, "ui/legacy/drop.ts"));
    }

    #[test]
    fn vendors_from_live_imports_only() {
        let (_t, cx) = cx(&[
            (
                "package.json",
                r#"{"name":"shop","dependencies":{"stripe":"1","@sendgrid/mail":"7","pg":"8","acme-sdk":"1","left-pad":"1"},"devDependencies":{"@sentry/node":"8"}}"#,
            ),
            ("app/api/pay/route.ts", "import Stripe from 'stripe';\n"),
            (
                "lib/legacy/mailer.ts",
                "import sg from \"@sendgrid/mail\";\n",
            ),
            ("lib/db.ts", "import { Pool } from 'pg';\n"),
            ("app/page.tsx", "import { db } from '@/lib/db';\n"),
        ]);
        let f = Manifests.extract(&cx).unwrap();
        let ids: Vec<&str> = f.graph.nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["svc:shop", "ext:stripe"]);
        assert_eq!(f.graph.nodes[0].attrs["technologies"], "PostgreSQL");
        assert_eq!(f.graph.nodes[1].attrs["category"], "payments");
        let e = &f.graph.edges[0];
        assert_eq!((e.from.as_str(), e.to.as_str()), ("svc:shop", "ext:stripe"));
        assert_eq!(
            e.provenance[0].evidence[0].file,
            "app/api/pay/route.ts".to_string()
        );
        let codes: Vec<(WarningCode, &str)> = f
            .warnings
            .iter()
            .map(|w| (w.code, w.message.as_str()))
            .collect();
        assert!(
            codes
                .iter()
                .any(|(c, m)| *c == WarningCode::Inactive && m.contains("SendGrid"))
        );
        assert!(
            codes
                .iter()
                .any(|(c, m)| *c == WarningCode::FirstSeen && m.contains("acme-sdk"))
        );
        assert!(!codes.iter().any(|(_, m)| m.contains("left-pad")));
    }

    #[test]
    fn python_requirements_and_unimported_sdks() {
        let (_t, cx) = cx(&[
            (
                "fn/notifier/requirements.txt",
                "twilio==9.0\nddtrace>=2  # via ddtrace-run\n-r base.txt\n",
            ),
            ("fn/notifier/handler.py", "from twilio.rest import Client\n"),
            (
                "svc/api/pyproject.toml",
                "[project]\nname = \"api\"\ndependencies = [\"sentry-sdk[fastapi]>=2\"]\n",
            ),
            ("svc/api/app/main.py", "import sentry_sdk\n"),
        ]);
        let f = Manifests.extract(&cx).unwrap();
        let edges: Vec<(String, &str, Option<&str>)> = f
            .graph
            .edges
            .iter()
            .map(|e| (e.from.to_string(), e.to.as_str(), e.label.as_deref()))
            .collect();
        assert!(
            edges
                .iter()
                .any(|(_, to, l)| *to == "ext:twilio" && l.is_none())
        );
        assert!(
            edges
                .iter()
                .any(|(_, to, l)| *to == "ext:datadog" && l.is_some())
        );
        assert!(
            edges
                .iter()
                .any(|(from, to, _)| from == "svc:api" && *to == "ext:sentry")
        );
    }

    #[test]
    fn requirement_names() {
        assert_eq!(
            req_name("sentry-sdk[fastapi]>=2; python_version>'3'"),
            "sentry-sdk"
        );
        assert_eq!(req_name("Django==5"), "Django");
        assert_eq!(req_name("zope.interface"), "zope.interface");
    }
}
