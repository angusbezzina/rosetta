//! Detect alternate invocations of a containerized Rust executable. A Docker
//! default and an argument accepted by the binary must both be present.
//! Deployment inputs are candidates, never observations of running services.

use super::{has, read};
use crate::unit::{Unit, in_dir};
use crate::{At, Context, Fragment, RecordKind, line_at};
use regex::Regex;
use rosetta_ir::{Family, Id, Kind, Source};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

fn re(s: &str) -> Regex {
    Regex::new(s).expect("static pattern")
}

static DISPATCH: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?m)^\s*([A-Za-z_]\w*)::([A-Z][A-Za-z0-9]+)\s*=>"));
static ARG: LazyLock<Regex> =
    LazyLock::new(|| re(r#"(?m)^\s*args:\s*\[\s*(?:"([a-z][a-z0-9-]*)"|([A-Za-z_]\w*))\s*\]"#));
static UNION: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"(?m)^\s*(?:export\s+)?type\s+(\w+)\s*=\s*((?:"[a-z][a-z0-9-]*"\s*\|\s*)+"[a-z][a-z0-9-]*")\s*;"#,
    )
});

/// A literal deployment argument or a variable typed as a finite string union.
/// Match a whole union together to avoid picking a binary by a generic verb.
fn deployment_args(cx: &Context) -> Vec<(Vec<String>, At)> {
    let mut result = Vec::new();
    let dirs = cx
        .files
        .named("Pulumi.yaml")
        .map(crate::files::parent)
        .collect::<Vec<_>>();
    for file in cx.files.ending(".ts").filter(|file| {
        !file.contains(".test.")
            && !file.contains(".spec.")
            && !file
                .split('/')
                .any(|p| matches!(p, "test" | "tests" | "mocks"))
            && dirs
                .iter()
                .any(|dir| dir.is_empty() || crate::files::under(file, dir))
    }) {
        let Ok(src) = cx.files.read(file) else {
            continue;
        };
        if !src.contains("args:") || !src.contains("image:") {
            continue;
        }
        for arg in ARG.captures_iter(&src) {
            let at = At::new(file, Some(line_at(&src, arg.get(0).unwrap().end())));
            if let Some(role) = arg.get(1) {
                result.push((vec![role.as_str().to_string()], at));
                continue;
            }
            let var = &arg[2];
            let Some(start) = src[..arg.get(0).unwrap().start()].rfind("function ") else {
                continue;
            };
            let Some((params, _)) = src[start..].split_once(')') else {
                continue;
            };
            for union in UNION.captures_iter(&src) {
                if params
                    .split(['(', ','])
                    .any(|s| s.trim() == format!("{var}: {}", &union[1]))
                {
                    result.push((
                        union[2]
                            .split('|')
                            .map(|s| s.trim().trim_matches('"').to_string())
                            .collect(),
                        at.clone(),
                    ));
                }
            }
        }
    }
    result
}

struct Binary<'a> {
    unit: &'a Unit,
    default: String,
    at: At,
    commands: BTreeMap<String, At>,
}

fn binary<'a>(cx: &Context, unit: &'a Unit) -> Option<Binary<'a>> {
    if !has(cx, &unit.dir, "Cargo.toml")
        || !crate::extractors::dockerfile::is_dockerfile(&unit.file)
    {
        return None;
    }
    let docker = cx.files.read(&unit.file).ok()?;
    let instruction = |name: &str| {
        let (line, cmd) = docker
            .lines()
            .enumerate()
            .filter_map(|(i, l)| Some((i, l.trim().strip_prefix(name)?)))
            .last()?;
        let argv = serde_json::from_str::<Vec<String>>(cmd.trim()).ok()?;
        Some((
            argv.first()?.clone(),
            At::new(&unit.file, Some(line as u32 + 1)),
        ))
    };
    let (bin, _) = instruction("ENTRYPOINT ")?;
    if bin.rsplit('/').next() != unit.declared.as_deref() {
        return None;
    }
    let (default, at) = instruction("CMD ")?;
    let main = read(cx, &unit.dir, "src/main.rs")?;
    if !main.contains("Subcommand") {
        return None;
    }
    let matches = DISPATCH
        .captures_iter(&main)
        .filter(|c| c[2].eq_ignore_ascii_case(&default))
        .map(|c| c[1].to_string())
        .collect::<BTreeSet<_>>();
    if matches.len() != 1 {
        return None;
    }
    let mut commands = BTreeMap::new();
    for cap in DISPATCH
        .captures_iter(&main)
        .filter(|c| matches.contains(&c[1]))
    {
        commands
            .entry(cap[2].to_ascii_lowercase())
            .or_insert_with(|| {
                At::new(
                    in_dir(&unit.dir, "src/main.rs"),
                    Some(line_at(&main, cap.get(2).unwrap().start())),
                )
            });
    }
    Some(Binary {
        unit,
        default,
        at,
        commands,
    })
}

pub(super) fn discover(cx: &Context, units: &[Unit], f: &mut Fragment) {
    let binaries = units
        .iter()
        .filter_map(|u| binary(cx, u))
        .collect::<Vec<_>>();
    if binaries.is_empty() {
        return;
    }
    for (roles, at) in deployment_args(cx) {
        let candidates = binaries
            .iter()
            .filter(|b| roles.iter().all(|r| b.commands.contains_key(r)))
            .collect::<Vec<_>>();
        let [bin] = candidates.as_slice() else {
            let partial: Vec<_> = binaries
                .iter()
                .filter(|b| roles.iter().any(|r| b.commands.contains_key(r)))
                .map(|b| b.unit.id.clone())
                .collect();
            if !partial.is_empty() {
                f.record(
                    RecordKind::Triage,
                    None,
                    format!("launch:{}:{}", at.file, at.line.unwrap_or(1)),
                    Some("Which executable accepts these deployment arguments?".into()),
                    partial,
                    Source::Inferred,
                    &at,
                );
            }
            continue;
        };
        let u = bin.unit;
        let base = f.node(u.id.clone(), u.kind, &u.name, Source::Declared, &bin.at);
        base.attrs
            .insert("runtime_role".into(), bin.default.clone());
        base.attrs.insert("executable".into(), u.id.to_string());
        base.attrs.insert("ships_as".into(), "binary");
        for role in roles {
            if role == bin.default {
                continue;
            }
            let name = format!("{}-{role}", u.id.slug());
            let Some(id) = Id::from_name(Family::Svc, &name) else {
                continue;
            };
            if units.iter().any(|unit| unit.id == id) {
                f.record(
                    RecordKind::Triage,
                    Some(&u.id),
                    format!("launch:{id}"),
                    Some("A launch role conflicts with a separate executable".into()),
                    vec![id],
                    Source::Inferred,
                    &at,
                );
                continue;
            }
            let shown = format!("{} {role}", u.name);
            f.node(
                id.clone(),
                Kind::Worker,
                &shown,
                Source::Inferred,
                &bin.commands[&role],
            );
            let n = f.node(id, Kind::Worker, &shown, Source::Inferred, &at);
            let module = in_dir(&u.dir, &format!("src/{role}"));
            if cx.files.contains(&in_dir(&module, "mod.rs")) {
                n.path = Some(module);
            }
            n.attrs.insert("runtime_role".into(), role);
            n.attrs.insert("executable".into(), u.id.to_string());
            n.attrs.insert("scope".into(), "proposed");
        }
    }
}
