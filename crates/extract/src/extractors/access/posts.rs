//! Pair literal POST contracts within one repository. The request, route
//! and (for a router library) executable mount must all be present. Keep
//! paths only for matching, never in edge labels, records or diagnostics.
use super::re;
use crate::{
    At, Fragment,
    extractors::code::{block_range, mask_literals},
    line_at,
    unit::Unit,
};
use regex::Regex;
use rosetta_ir::{Fingerprint, RecordKind, Source};
use std::{collections::BTreeMap, sync::LazyLock};

type Site<'a> = (&'a Unit, At);

#[derive(Default)]
pub(super) struct Posts<'a> {
    clients: Vec<(String, Site<'a>)>,
    handlers: BTreeMap<String, Vec<Site<'a>>>,
    routers: Vec<(String, String, At)>,
    mounts: BTreeMap<String, Vec<Site<'a>>>,
}

static NEXT: LazyLock<Regex> =
    LazyLock::new(|| re(r"\bexport\s+(?:async\s+)?function\s+POST\s*\("));
static HANDLER: LazyLock<Regex> = LazyLock::new(|| re(r#"\(\s*"(/api/[\w/-]+)"\s*,\s*post\s*\("#));
static MOUNT: LazyLock<Regex> = LazyLock::new(|| re(r"\.merge\(\s*(\w+::\w+::router\w*)\s*\("));
static ROUTER: LazyLock<Regex> = LazyLock::new(|| re(r"\bpub\s+fn\s+(router\w*)\s*\("));
static DIRECT: LazyLock<Regex> =
    LazyLock::new(|| re(r#"\bfetch\(\s*["'](/api/[\w/-]+)["']\s*,\s*\{\s*method:\s*["']POST["']"#));
// A wrapper forwarding a constant to fetch(`${origin}${path}`, {method: "POST"}).
static PATH: LazyLock<Regex> =
    LazyLock::new(|| re(r#"\bconst\s+(\w+_PATH)\s*=\s*["'](/api/[\w/-]+)["']"#));
static USE: LazyLock<Regex> = LazyLock::new(|| re(r"\bthis\.(\w+)\(\s*(\w+_PATH)\s*,"));
static POST: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"\basync\s+(\w+)\(\s*path:\s*string,[^{]{1,120}\{[^}]{0,128}\bfetch\w*\(\s*`\$\{[\w.]+\}\$\{path\}`\s*,\s*\{\s*method:\s*["']POST["']"#,
    )
});
// A loopback client builds a local URL from a port and a literal suffix.
static LOCAL: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\bconst\s+url\s*=\s*`http://(?:127\.0\.0\.1|localhost):\$\{port\}(/api/[\w/-]+/)\$\{path\}`",
    )
});
static CALL: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"\bthis\.call(?:<\w+>)?\(\s*port,\s*["']POST["'],\s*["']([\w-]+)["']\s*,"#)
});
static FETCH: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b\w*fetch\w*\(\s*url,\s*\{\s*method\b"));

impl<'a> Posts<'a> {
    pub(super) fn scan(&mut self, unit: &'a Unit, file: &str, raw: &str) {
        let at = |m: regex::Match<'_>| At::new(file, Some(line_at(raw, m.start())));
        if file.ends_with(".rs") {
            if raw.contains(".merge(") {
                for c in MOUNT.captures_iter(&mask_literals(raw)) {
                    self.mounts
                        .entry(c[1].to_owned())
                        .or_default()
                        .push((unit, at(c.get(0).unwrap())));
                }
            }
            if !raw.contains("/api/") || !raw.contains("axum") {
                return;
            }
            let Some(module) = file.strip_suffix(".rs").and_then(|p| p.rsplit('/').next()) else {
                return;
            };
            let Some(package) = &unit.declared else {
                return;
            };
            let code = mask_literals(raw);
            for router in ROUTER.captures_iter(&code) {
                let start = router.get(0).unwrap().start();
                let Some(range) = block_range(&code[start..]) else {
                    continue;
                };
                let body = &code[start..][range.clone()];
                if !body.contains(".route(") {
                    continue;
                }
                let name = format!("{}::{module}::{}", package.replace('-', "_"), &router[1]);
                // Either a direct route or a table the function consumes.
                let table = body
                    .contains("routes()")
                    .then(|| {
                        let index = code.find("fn routes()")?;
                        let r = block_range(&code[index..])?;
                        Some(index + r.start..index + r.end)
                    })
                    .flatten();
                for c in HANDLER.captures_iter(raw) {
                    let m = c.get(0).unwrap();
                    if code.as_bytes().get(m.start()) != Some(&b'(') {
                        continue;
                    }
                    if (start + range.start..start + range.end).contains(&m.start())
                        && code[..m.start()].ends_with(".route")
                        || table.as_ref().is_some_and(|r| r.contains(&m.start()))
                    {
                        self.routers.push((name.clone(), c[1].to_owned(), at(m)));
                    }
                }
            }
            return;
        }
        if !matches!(file.rsplit('.').next(), Some("ts" | "js" | "tsx" | "jsx"))
            || !raw.contains("POST")
        {
            return;
        }
        let rel = file
            .strip_prefix(&unit.dir)
            .unwrap_or(file)
            .trim_start_matches('/');
        if let Some(path) = rel
            .strip_prefix("src/")
            .unwrap_or(rel)
            .strip_prefix("app/")
            .and_then(|s| {
                s.strip_suffix("/route.ts")
                    .or_else(|| s.strip_suffix("/route.js"))
            })
            .filter(|s| s.starts_with("api/"))
        {
            for m in NEXT.find_iter(&mask_literals(raw)) {
                self.handlers
                    .entry(format!("/{path}"))
                    .or_default()
                    .push((unit, at(m)));
            }
        }
        if !raw.contains("/api/") {
            return;
        }
        let code = mask_literals(raw);
        for (path, start) in requests(raw, &code) {
            self.clients
                .push((path, (unit, At::new(file, Some(line_at(raw, start))))));
        }
    }

    pub(super) fn link(mut self, f: &mut Fragment) {
        let mut mounts = BTreeMap::new();
        for (name, path, at) in self.routers {
            if let Some(sites) = self.mounts.get(&name) {
                for (host, site) in sites {
                    self.handlers
                        .entry(path.clone())
                        .or_default()
                        .push((host, at.clone()));
                    mounts.insert(path.clone(), site.clone());
                }
            }
        }
        for (path, (client, request)) in self.clients {
            let Some(&[(server, ref handler)]) = self.handlers.get(&path).map(Vec::as_slice) else {
                continue;
            };
            if client.id == server.id {
                continue;
            }
            // Match after identity resolution. Otherwise the linker would
            // reassign a call to every part contributing handler evidence.
            let key = Fingerprint::of(&path).digest;
            f.access(
                Some(&client.id),
                "calls",
                "http-post",
                Some(key.clone()),
                &request,
            );
            for site in [Some(handler), mounts.get(&path)].into_iter().flatten() {
                f.record(
                    RecordKind::EntryPoint,
                    Some(&server.id),
                    format!("http-post {key}"),
                    Some("http-post".into()),
                    vec![],
                    Source::Inferred,
                    site,
                );
            }
        }
    }
}

fn requests(raw: &str, code: &str) -> Vec<(String, usize)> {
    let mut matches = Vec::new();
    let live = |m: regex::Match<'_>| {
        code.as_bytes()
            .get(m.start())
            .is_some_and(|b| !b.is_ascii_whitespace())
    };
    for c in DIRECT.captures_iter(raw) {
        let m = c.get(0).unwrap();
        if live(m) {
            matches.push((c[1].to_owned(), m.start()));
        }
    }
    for wrapper in POST.captures_iter(raw).filter(|c| live(c.get(0).unwrap())) {
        for call in USE.captures_iter(code).filter(|c| c[1] == wrapper[1]) {
            let mut paths = PATH
                .captures_iter(raw)
                .filter(|p| p[1] == call[2] && live(p.get(0).unwrap()));
            if let (Some(p), None) = (paths.next(), paths.next()) {
                matches.push((p[2].to_owned(), call.get(0).unwrap().start()));
            }
        }
    }
    let mut bases = LOCAL.captures_iter(raw).filter(|c| live(c.get(0).unwrap()));
    if let (Some(base), None) = (bases.next(), bases.next())
        && FETCH.is_match(code)
        && code.contains("this.request(port, method, path,")
    {
        for c in CALL.captures_iter(raw).filter(|c| live(c.get(0).unwrap())) {
            matches.push((format!("{}{}", &base[1], &c[1]), c.get(0).unwrap().start()));
        }
    }

    matches
}

/// Known client actions and their dispatch offsets. Literal endpoint
/// strings stay within extraction. A matching handler is checked separately.
#[derive(Clone, Copy)]
pub enum PostAction {
    Clip,
    Redeem,
    Message,
}

pub fn post_actions(raw: &str, code: &str) -> Vec<(PostAction, usize)> {
    if !raw.contains("/api/") || !raw.contains("POST") {
        return vec![];
    }
    requests(raw, code)
        .into_iter()
        .filter_map(|(path, pos)| {
            let action = match path.rsplit('/').next()? {
                "clip" | "clips" => PostAction::Clip,
                "redeem" if path.contains("/guest/") => PostAction::Redeem,
                "messages" => PostAction::Message,
                _ => return None,
            };
            Some((action, pos))
        })
        .collect()
}
