//! Code, lightly: modules and entry points (E2.12).
//!
//! Each source file belongs to the nearest code unit at or above it (see
//! [`crate::unit`]): a directory with a manifest or a Dockerfile. This
//! extractor emits records only, never parts; the linker (E3.1) joins the
//! records to the part the unit's ID names.
//!
//! - **Modules**: a unit's top-level source directories (`app`, `worker`,
//!   `src/lib`). Test, mock and fixture directories are skipped.
//! - **Entry points**, found with line-level regexes, no symbol graph:
//!   - Next.js app router (`app/**/page.tsx` → `GET /path`,
//!     `app/**/route.ts` → one record per exported method), with route
//!     groups, parallel slots, private folders and dynamic segments handled;
//!     pages router API routes (`pages/api/**` → `ANY /api/...`).
//!   - Express, Koa, Fastify and Hono (`app.get('/x'`, `router.post(`), in
//!     files that import one of them.
//!   - FastAPI and Flask decorators (`@app.get("/x")`, `@router.post`,
//!     `@bp.route(..., methods=[...])`), with `APIRouter(prefix=)`,
//!     `Blueprint(url_prefix=)` and `include_router(mod.router, prefix=)`.
//!   - Go `net/http` (`HandleFunc("/x"`, Go 1.22 `"GET /x"` patterns), chi,
//!     gin, echo and fiber.
//!   - gRPC service registrations (Go, Python, Node).
//!   - Electron `create*Window` functions in a file constructing a
//!     `BrowserWindow`. These are entry points of one app.
//!   - Queue consumers: NATS subscriptions, SQS receive loops, Celery tasks.
//!   - Code-level schedulers: NestJS `@Cron`, `node-cron`, robfig `cron`,
//!     Python `schedule.every`, APScheduler. (Platform crons such as
//!     `vercel.json` are E2.5's.)
//!
//! Records are `inferred`: they are read from code, not from config.

use crate::unit::{Unit, unit_of, units};
use crate::{At, Context, ExtractError, Extractor, Fragment, RecordKind, WarningCode, line_at};
use regex::Regex;
use rosetta_ir::Source;
use std::collections::BTreeMap;
use std::sync::LazyLock;

pub struct Code;

/// Keep byte offsets and newlines so a call can be cited without retaining
/// its arguments, adjacent comments or literal values.
pub fn mask_literals(src: &str) -> String {
    static TEST: LazyLock<Regex> =
        LazyLock::new(|| re(r"(?m)^\s*#\[cfg\(test\)\]\s*mod\s+\w+\s*\{"));
    let text = TEST.find(src).map_or(src, |m| &src[..m.start()]);
    static LITERALS: LazyLock<Regex> = LazyLock::new(|| {
        re(
            r#"(?s)/\*.*?(?:\*/|$)|//[^\n]*|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\\n])*'|(?:\x60)(?:\\.|[^\x60\\])*\x60"#,
        )
    });
    let mut bytes = text.as_bytes().to_owned();
    for m in LITERALS.find_iter(text) {
        for b in &mut bytes[m.range()] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
    }
    String::from_utf8(bytes).expect("complete UTF-8 matches replaced with spaces")
}

/// Body of the next balanced brace pair in masked source. Restrict an
/// operation to its own function even with nested objects or branches.
pub fn block_range(src: &str) -> Option<std::ops::Range<usize>> {
    let mut depth = 0;
    let open = src.find('{')?;
    for (offset, byte) in src.as_bytes()[open..].iter().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + 1..open + offset);
                }
            }
            _ => (),
        }
    }
    None
}

const SOURCE_EXTS: &[&str] = &[
    "py", "ts", "tsx", "js", "jsx", "mjs", "cjs", "go", "rs", "rb", "java", "kt",
];

/// Directories whose code is never a door or a module of the part.
const SKIP_SEGMENTS: &[&str] = &[
    "test",
    "tests",
    "__tests__",
    "spec",
    "e2e",
    "mocks",
    "__mocks__",
    "fixtures",
    "examples",
];

fn ext(rel: &str) -> &str {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.rsplit_once('.').map(|(_, e)| e).unwrap_or("")
}

fn is_source(rel: &str) -> bool {
    SOURCE_EXTS.contains(&ext(rel))
}

fn is_test_or_mock(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    rel.split('/')
        .any(|s| SKIP_SEGMENTS.contains(&s) || s.starts_with('.'))
        || name.contains(".test.")
        || name.contains(".spec.")
        || name.starts_with("test_")
        || name.ends_with("_test.go")
        || name.ends_with("_test.py")
        || name == "conftest.py"
}

/// One door found in a file.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    name: String,
    detail: &'static str,
    line: u32,
}

fn re(s: &str) -> Regex {
    Regex::new(s).expect("static regex")
}

// ── Next.js ────────────────────────────────────────────────────────────────

/// Convert route directories to a URL path; `None` for files that are not
/// routes (private folders, intercepting routes).
fn next_path(segs: &[&str]) -> Option<String> {
    let mut out = Vec::new();
    for s in segs {
        if s.starts_with('_') || s.starts_with("(.") {
            return None;
        }
        if (s.starts_with('(') && s.ends_with(')')) || s.starts_with('@') {
            continue;
        }
        let dynamic = s
            .strip_prefix("[[...")
            .and_then(|x| x.strip_suffix("]]"))
            .or_else(|| s.strip_prefix("[...").and_then(|x| x.strip_suffix(']')))
            .map(|x| format!(":{x}*"))
            .or_else(|| {
                s.strip_prefix('[')
                    .and_then(|x| x.strip_suffix(']'))
                    .map(|x| format!(":{x}"))
            });
        out.push(dynamic.unwrap_or_else(|| s.to_string()));
    }
    Some(format!("/{}", out.join("/")))
}

static NEXT_METHODS: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"export\s+(?:async\s+)?(?:function\s+|const\s+|let\s+)(GET|POST|PUT|PATCH|DELETE|HEAD|OPTIONS)\b",
    )
});
static NEXT_REEXPORT: LazyLock<Regex> =
    LazyLock::new(|| re(r"\bas\s+(GET|POST|PUT|PATCH|DELETE|HEAD|OPTIONS)\b"));

fn next_entries(rel_in_unit: &str, src: &str) -> Vec<Entry> {
    let segs: Vec<&str> = rel_in_unit.split('/').collect();
    let segs = match segs.first() {
        Some(&"src") => &segs[1..],
        _ => &segs[..],
    };
    let (Some((file, dirs)), true) = (segs.split_last(), segs.len() >= 2) else {
        return Vec::new();
    };
    let (stem, e) = file.rsplit_once('.').unwrap_or((file, ""));
    if !matches!(e, "ts" | "tsx" | "js" | "jsx") {
        return Vec::new();
    }
    let mut out = Vec::new();
    match (dirs[0], stem) {
        ("app", "page") => {
            if let Some(p) = next_path(&dirs[1..]) {
                out.push(Entry {
                    name: format!("GET {p}"),
                    detail: "next.js page",
                    line: 1,
                });
            }
        }
        ("app", "route") => {
            let Some(p) = next_path(&dirs[1..]) else {
                return out;
            };
            for c in NEXT_METHODS
                .captures_iter(src)
                .chain(NEXT_REEXPORT.captures_iter(src))
            {
                let m = c.get(1).expect("group");
                out.push(Entry {
                    name: format!("{} {p}", m.as_str()),
                    detail: "next.js route handler",
                    line: line_at(src, m.start()),
                });
            }
        }
        ("pages", _) if dirs.get(1) == Some(&"api") => {
            let mut parts: Vec<&str> = dirs[1..].to_vec();
            if stem != "index" {
                parts.push(stem);
            }
            if let Some(p) = next_path(&parts) {
                out.push(Entry {
                    name: format!("ANY {p}"),
                    detail: "next.js api route",
                    line: 1,
                });
            }
        }
        _ => {}
    }
    out
}

// ── JavaScript / TypeScript servers ────────────────────────────────────────

static JS_FRAMEWORK: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"(?:from\s+|require\(\s*)['"](express|koa|@koa/router|koa-router|fastify|hono)['"]"#)
});
static JS_ROUTE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"\b([A-Za-z_$][\w$]*)\.(get|post|put|patch|delete|all|head|options)\(\s*['"`](/[^'"`]*)['"`]"#,
    )
});
/// Receivers that are HTTP clients, not servers.
const JS_CLIENTS: &[&str] = &[
    "axios",
    "client",
    "http",
    "https",
    "ky",
    "got",
    "superagent",
    "request",
    "fetcher",
    "api",
];
static JS_GRPC: LazyLock<Regex> =
    LazyLock::new(|| re(r"\.addService\(\s*(?:[\w$]+\.)*([\w$]+)\.service\b"));
static JS_NATS: LazyLock<Regex> = LazyLock::new(|| re(r#"\.subscribe\(\s*['"`]([^'"`]+)['"`]"#));
static JS_SQS: LazyLock<Regex> = LazyLock::new(|| {
    re(r"ReceiveMessageCommand\(\s*\{[^}]*?QueueUrl\s*:\s*([\w$.]+)|ReceiveMessageCommand\(")
});
static JS_NEST_CRON: LazyLock<Regex> =
    LazyLock::new(|| re(r#"@Cron\(\s*(?:['"`]([^'"`]+)['"`]|(CronExpression\.\w+))"#));
static JS_NODE_CRON: LazyLock<Regex> =
    LazyLock::new(|| re(r#"\bcron\.schedule\(\s*['"`]([^'"`]+)['"`]"#));

fn js_entries(src: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    if let Some(fw) = JS_FRAMEWORK.captures(src) {
        let detail = match &fw[1] {
            "express" => "express",
            "koa" | "@koa/router" | "koa-router" => "koa",
            "fastify" => "fastify",
            _ => "hono",
        };
        for c in JS_ROUTE.captures_iter(src) {
            if JS_CLIENTS.contains(&&c[1]) {
                continue;
            }
            let method = match &c[2] {
                "all" => "ANY".to_string(),
                m => m.to_ascii_uppercase(),
            };
            out.push(Entry {
                name: format!("{method} {}", &c[3]),
                detail,
                line: line_at(src, c.get(0).expect("match").start()),
            });
        }
    }
    for c in JS_GRPC.captures_iter(src) {
        out.push(Entry {
            name: format!("grpc {}", &c[1]),
            detail: "grpc",
            line: line_at(src, c.get(0).expect("match").start()),
        });
    }
    if src.contains("nats") {
        for c in JS_NATS.captures_iter(src) {
            out.push(Entry {
                name: c[1].to_string(),
                detail: "nats",
                line: line_at(src, c.get(0).expect("match").start()),
            });
        }
    }
    for c in JS_SQS.captures_iter(src) {
        let q = c.get(1).map(|m| m.as_str()).unwrap_or("queue");
        out.push(Entry {
            name: format!("sqs {q}"),
            detail: "sqs",
            line: line_at(src, c.get(0).expect("match").start()),
        });
    }
    for c in JS_NEST_CRON.captures_iter(src) {
        let expr = c.get(1).or(c.get(2)).expect("one group").as_str();
        out.push(Entry {
            name: format!("cron {expr}"),
            detail: "nestjs",
            line: line_at(src, c.get(0).expect("match").start()),
        });
    }
    for c in JS_NODE_CRON.captures_iter(src) {
        out.push(Entry {
            name: format!("cron {}", &c[1]),
            detail: "node-cron",
            line: line_at(src, c.get(0).expect("match").start()),
        });
    }
    out
}

// ── Python ─────────────────────────────────────────────────────────────────

static PY_ROUTE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"(?m)^[ \t]*@([A-Za-z_][\w.]*)\.(get|post|put|patch|delete|head|options|route|api_route|websocket)\(\s*[rf]?["']([^"']*)["']([^\n]*)"#,
    )
});
static PY_METHODS: LazyLock<Regex> = LazyLock::new(|| re(r"methods\s*=\s*[\[(]([^\])]*)[\])]"));
static PY_LOCAL_PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"(?:APIRouter|Blueprint)\([^)]*?(?:url_)?prefix\s*=\s*["']([^"']*)["']"#)
});
static PY_INCLUDE: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"include_router\(\s*([A-Za-z_]\w*)\.router\s*,[^)]*?prefix\s*=\s*["']([^"']*)["']"#)
});
static PY_CELERY: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?m)^[ \t]*@(?:shared_task|[A-Za-z_][\w.]*\.task)\b[^\n]*\n(?:[ \t]*@[^\n]*\n)*[ \t]*(?:async\s+)?def\s+(\w+)",
    )
});
static PY_APS_DECORATOR: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"(?m)^[ \t]*@[\w.]+\.scheduled_job\(\s*["'](\w+)["'][^\n]*\n(?:[ \t]*@[^\n]*\n)*[ \t]*(?:async\s+)?def\s+(\w+)"#,
    )
});
static PY_APS_ADD: LazyLock<Regex> =
    LazyLock::new(|| re(r#"\.add_job\(\s*([\w.]+)\s*,\s*["'](\w+)["']"#));
static PY_SCHEDULE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\bschedule\.every\(([^)]*)\)\.([a-z_]+)(?:\.at\([^)]*\))?\.do\(\s*([\w.]+)")
});
static PY_NATS: LazyLock<Regex> =
    LazyLock::new(|| re(r#"\b(?:pull_)?subscribe\(\s*["']([^"']+)["']"#));
static PY_SQS: LazyLock<Regex> =
    LazyLock::new(|| re(r"\breceive_message\(\s*(?:QueueUrl\s*=\s*([\w.]+))?"));
static PY_GRPC: LazyLock<Regex> = LazyLock::new(|| re(r"\badd_(\w+?)Servicer_to_server\("));

fn join_path(prefix: &str, path: &str) -> String {
    let p = format!(
        "{}/{}",
        prefix.trim_end_matches('/'),
        path.trim_start_matches('/')
    );
    let p = p.trim_end_matches('/');
    if p.is_empty() {
        "/".into()
    } else if p.starts_with('/') {
        p.to_string()
    } else {
        format!("/{p}")
    }
}

/// `include_router(module.router, prefix=...)` mounts, by module name.
fn py_includes(src: &str, into: &mut BTreeMap<String, String>) {
    for c in PY_INCLUDE.captures_iter(src) {
        into.entry(c[1].to_string())
            .or_insert_with(|| c[2].to_string());
    }
}

fn py_entries(src: &str, mount: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    let detail = if src.contains("fastapi") {
        "fastapi"
    } else if src.contains("flask") {
        "flask"
    } else {
        "python"
    };
    let local = PY_LOCAL_PREFIX
        .captures(src)
        .map(|c| c[1].to_string())
        .unwrap_or_default();
    let prefix = join_path(mount, &local);
    let prefix = if prefix == "/" { "" } else { prefix.as_str() };
    for c in PY_ROUTE.captures_iter(src) {
        let line = line_at(src, c.get(0).expect("match").start());
        let path = join_path(prefix, &c[3]);
        let methods: Vec<String> = match &c[2] {
            "route" | "api_route" => PY_METHODS
                .captures(&c[4])
                .map(|m| {
                    m[1].split(',')
                        .map(|s| s.trim().trim_matches(['"', '\'']).to_ascii_uppercase())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_else(|| vec!["GET".into()]),
            "websocket" => vec!["WS".into()],
            m => vec![m.to_ascii_uppercase()],
        };
        for m in methods {
            out.push(Entry {
                name: format!("{m} {path}"),
                detail,
                line,
            });
        }
    }
    if src.contains("celery") {
        for c in PY_CELERY.captures_iter(src) {
            out.push(Entry {
                name: format!("task {}", &c[1]),
                detail: "celery",
                line: line_at(src, c.get(0).expect("match").start()),
            });
        }
    }
    for c in PY_APS_DECORATOR.captures_iter(src) {
        out.push(Entry {
            name: format!("{} {}", &c[1], &c[2]),
            detail: "apscheduler",
            line: line_at(src, c.get(0).expect("match").start()),
        });
    }
    if src.contains("apscheduler") {
        for c in PY_APS_ADD.captures_iter(src) {
            out.push(Entry {
                name: format!("{} {}", &c[2], &c[1]),
                detail: "apscheduler",
                line: line_at(src, c.get(0).expect("match").start()),
            });
        }
    }
    for c in PY_SCHEDULE.captures_iter(src) {
        let n = c[1].trim();
        let every = if n.is_empty() {
            format!("every {}", &c[2])
        } else {
            format!("every {n} {}", &c[2])
        };
        out.push(Entry {
            name: format!("{every}: {}", &c[3]),
            detail: "schedule",
            line: line_at(src, c.get(0).expect("match").start()),
        });
    }
    if src.contains("nats") {
        for c in PY_NATS.captures_iter(src) {
            out.push(Entry {
                name: c[1].to_string(),
                detail: "nats",
                line: line_at(src, c.get(0).expect("match").start()),
            });
        }
    }
    for c in PY_SQS.captures_iter(src) {
        let q = c.get(1).map(|m| m.as_str()).unwrap_or("queue");
        out.push(Entry {
            name: format!("sqs {q}"),
            detail: "sqs",
            line: line_at(src, c.get(0).expect("match").start()),
        });
    }
    for c in PY_GRPC.captures_iter(src) {
        out.push(Entry {
            name: format!("grpc {}", &c[1]),
            detail: "grpc",
            line: line_at(src, c.get(0).expect("match").start()),
        });
    }
    out
}

// ── Go ─────────────────────────────────────────────────────────────────────

static GO_HANDLE: LazyLock<Regex> =
    LazyLock::new(|| re(r#"\b(?:HandleFunc|Handle)\(\s*"([^"]+)""#));
static GO_CHI: LazyLock<Regex> =
    LazyLock::new(|| re(r#"\.(Get|Post|Put|Patch|Delete|Head|Options)\(\s*"(/[^"]*)""#));
static GO_UPPER: LazyLock<Regex> =
    LazyLock::new(|| re(r#"\.(GET|POST|PUT|PATCH|DELETE|HEAD|OPTIONS|Any|All)\(\s*"(/[^"]*)""#));
static GO_GRPC: LazyLock<Regex> = LazyLock::new(|| re(r"\bRegister(\w+?)Server\("));
static GO_NATS: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"\.(?:Subscribe|QueueSubscribe|PullSubscribe|ChanSubscribe|QueueSubscribeSync|SubscribeSync)\(\s*"([^"]+)""#,
    )
});
static GO_CRON: LazyLock<Regex> = LazyLock::new(|| re(r#"\.AddFunc\(\s*"([^"]+)""#));

fn go_entries(src: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    let at = |c: &regex::Captures| line_at(src, c.get(0).expect("match").start());
    for c in GO_HANDLE.captures_iter(src) {
        let pat = &c[1];
        let name = match pat.split_once(' ') {
            Some((m, p)) if m.chars().all(|ch| ch.is_ascii_uppercase()) => format!("{m} {p}"),
            _ if pat.starts_with('/') => format!("ANY {pat}"),
            _ => continue,
        };
        out.push(Entry {
            name,
            detail: "net/http",
            line: at(&c),
        });
    }
    if src.contains("go-chi/chi") {
        for c in GO_CHI.captures_iter(src) {
            out.push(Entry {
                name: format!("{} {}", c[1].to_ascii_uppercase(), &c[2]),
                detail: "chi",
                line: at(&c),
            });
        }
    }
    let upper = if src.contains("gin-gonic/gin") {
        Some("gin")
    } else if src.contains("labstack/echo") {
        Some("echo")
    } else if src.contains("gofiber/fiber") {
        Some("fiber")
    } else {
        None
    };
    if let Some(detail) = upper {
        for c in GO_UPPER.captures_iter(src) {
            let m = match &c[1] {
                "Any" | "All" => "ANY".to_string(),
                m => m.to_string(),
            };
            out.push(Entry {
                name: format!("{m} {}", &c[2]),
                detail,
                line: at(&c),
            });
        }
    }
    for c in GO_GRPC.captures_iter(src) {
        out.push(Entry {
            name: format!("grpc {}", &c[1]),
            detail: "grpc",
            line: at(&c),
        });
    }
    if src.contains("nats") {
        for c in GO_NATS.captures_iter(src) {
            out.push(Entry {
                name: c[1].to_string(),
                detail: "nats",
                line: at(&c),
            });
        }
    }
    if src.contains("robfig/cron") {
        for c in GO_CRON.captures_iter(src) {
            out.push(Entry {
                name: format!("cron {}", &c[1]),
                detail: "cron",
                line: at(&c),
            });
        }
    }
    out
}

// ── the extractor ──────────────────────────────────────────────────────────

fn rel_in<'a>(unit: Option<&Unit>, rel: &'a str) -> &'a str {
    match unit {
        Some(u) if !u.dir.is_empty() => rel
            .strip_prefix(u.dir.as_str())
            .map(|r| r.trim_start_matches('/'))
            .unwrap_or(rel),
        _ => rel,
    }
}

fn stem(rel: &str) -> &str {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.split('.').next().unwrap_or(name)
}

/// A unit-relative module directory for a unit-relative source file.
fn module_of(rel_in_unit: &str) -> Option<String> {
    let segs: Vec<&str> = rel_in_unit.split('/').collect();
    match segs.as_slice() {
        ["src", _] => Some("src".into()),
        ["src", m, _, ..] => Some(format!("src/{m}")),
        [m, _, ..] => Some(m.to_string()),
        _ => None,
    }
}

impl Extractor for Code {
    fn name(&self) -> &'static str {
        "code"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        let mut f = cx.fragment(self.name());
        let units = units(cx);
        let files: Vec<&str> = cx
            .files
            .all()
            .iter()
            .map(String::as_str)
            .filter(|p| is_source(p) && !is_test_or_mock(p))
            .collect();

        // Read once; collect FastAPI router mounts per unit.
        let mut sources: Vec<(&str, Option<&Unit>, String)> = Vec::new();
        let mut mounts: BTreeMap<&str, BTreeMap<String, String>> = BTreeMap::new();
        for rel in files {
            let src = match cx.files.read(rel) {
                Ok(s) => s,
                Err(e) => {
                    f.warn(WarningCode::Refused, &At::new(rel, None), e.to_string());
                    continue;
                }
            };
            let unit = unit_of(&units, rel);
            if ext(rel) == "py" {
                let key = unit.map(|u| u.dir.as_str()).unwrap_or("");
                py_includes(&src, mounts.entry(key).or_default());
            }
            sources.push((rel, unit, src));
        }

        // Modules: (unit dir, module) -> (first file, file count).
        let mut modules: BTreeMap<(&str, String), (&str, usize)> = BTreeMap::new();
        for (rel, unit, src) in &sources {
            let in_unit = rel_in(*unit, rel);
            if let Some(u) = unit
                && let Some(m) = module_of(in_unit)
            {
                modules.entry((u.dir.as_str(), m)).or_insert((rel, 0)).1 += 1;
            }
            let entries = match ext(rel) {
                "py" => {
                    let key = unit.map(|u| u.dir.as_str()).unwrap_or("");
                    let mount = mounts
                        .get(key)
                        .and_then(|m| m.get(stem(rel)))
                        .map(String::as_str)
                        .unwrap_or("");
                    py_entries(src, mount)
                }
                "go" => go_entries(src),
                "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" => {
                    let mut e = next_entries(in_unit, src);
                    e.extend(js_entries(src));
                    if src.contains("new BrowserWindow(") && src.contains("electron") {
                        static WINDOW: LazyLock<Regex> = LazyLock::new(|| {
                            re(
                                r"(?m)^\s*(?:export\s+)?(?:async\s+)?function\s+(create\w*Window)\s*\(",
                            )
                        });
                        for c in WINDOW.captures_iter(src) {
                            let m = c.get(1).unwrap();
                            e.push(Entry {
                                name: m.as_str().into(),
                                detail: "Electron window",
                                line: line_at(src, m.start()),
                            });
                        }
                    }
                    e
                }
                _ => Vec::new(),
            };
            let mut seen = Vec::new();
            for e in entries {
                if seen.contains(&e) {
                    continue;
                }
                f.record(
                    RecordKind::EntryPoint,
                    unit.map(|u| &u.id),
                    e.name.clone(),
                    Some(e.detail.to_string()),
                    Vec::new(),
                    Source::Inferred,
                    &At::new(*rel, Some(e.line)),
                );
                seen.push(e);
            }
        }
        for ((dir, module), (first, count)) in modules {
            let Some(u) = units.iter().find(|u| u.dir == dir) else {
                continue;
            };
            f.record(
                RecordKind::Module,
                Some(&u.id),
                module,
                Some(format!(
                    "{count} source file{}",
                    if count == 1 { "" } else { "s" }
                )),
                Vec::new(),
                Source::Inferred,
                &At::new(first, None),
            );
        }
        Ok(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Record;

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

    fn entries(recs: &[Record]) -> Vec<String> {
        let mut v: Vec<String> = recs
            .iter()
            .filter(|r| r.kind == RecordKind::EntryPoint)
            .map(|r| r.name.clone())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn next_app_router_paths() {
        let (_t, cx) = cx(&[
            ("package.json", r#"{"name":"site"}"#),
            ("app/page.tsx", "export default function P() {}\n"),
            ("app/(marketing)/about/page.tsx", ""),
            ("app/blog/[slug]/page.tsx", ""),
            ("app/docs/[...path]/page.tsx", ""),
            ("app/@modal/(.)photo/page.tsx", ""),
            ("app/_lib/page.tsx", ""),
            (
                "app/api/users/[id]/route.ts",
                "import x from 'y';\nexport async function GET() {}\nexport const DELETE = h;\n",
            ),
            ("src/pages/api/hello.ts", "export default function h() {}\n"),
            ("src/pages/api/items/index.ts", ""),
        ]);
        let f = Code.extract(&cx).unwrap();
        assert_eq!(
            entries(&f.records),
            [
                "ANY /api/hello",
                "ANY /api/items",
                "DELETE /api/users/:id",
                "GET /",
                "GET /about",
                "GET /api/users/:id",
                "GET /blog/:slug",
                "GET /docs/:path*",
            ]
        );
        let get = f.records.iter().find(|r| r.name == "GET /api/users/:id");
        assert_eq!(get.unwrap().evidence.line, Some(2));
        assert_eq!(get.unwrap().part.as_ref().unwrap().as_str(), "svc:site");
    }

    #[test]
    fn servers_queues_and_schedulers() {
        let (_t, cx) = cx(&[
            ("svc/Dockerfile", "FROM python:3.12\n"),
            ("svc/pyproject.toml", "[project]\nname = \"orders\"\n"),
            (
                "svc/app/main.py",
                "from fastapi import FastAPI\nfrom app import users\napp = FastAPI()\napp.include_router(users.router, prefix=\"/v1\")\n\n@app.get(\"/healthz\")\ndef h(): ...\n",
            ),
            (
                "svc/app/users.py",
                "from fastapi import APIRouter\nrouter = APIRouter(prefix=\"/users\")\n@router.post(\"/{id}\")\ndef p(): ...\n",
            ),
            (
                "svc/app/tasks.py",
                "from celery import shared_task\nimport schedule\n@shared_task(bind=True)\ndef sync(self): ...\nschedule.every(10).minutes.do(sync)\n",
            ),
            (
                "flaskapp/app.py",
                "from flask import Flask\n@bp.route('/login', methods=['GET', 'POST'])\ndef l(): ...\n",
            ),
            (
                "web/server.js",
                "const express = require('express');\napp.get('/x', h);\naxios.get('/not-a-route');\nrouter.all('/y', h);\n",
            ),
            (
                "web/tests/server.test.js",
                "const express = require('express');\napp.get('/test-only', h);\n",
            ),
            (
                "go/main.go",
                "import \"github.com/go-chi/chi/v5\"\nimport \"github.com/nats-io/nats.go\"\nhttp.HandleFunc(\"GET /items/{id}\", h)\nr.Post(\"/orders\", h)\npb.RegisterCartServiceServer(g, s)\nnc.QueueSubscribe(\"orders.placed\", \"q\", h)\n",
            ),
            (
                "jobs/worker.py",
                "import nats\nawait js.pull_subscribe(\"orders.placed\", durable=\"x\")\nsqs.receive_message(QueueUrl=QUEUE_URL)\n",
            ),
            ("nest/x.ts", "@Cron('0 * * * *')\nhandle() {}\n"),
        ]);
        let f = Code.extract(&cx).unwrap();
        assert_eq!(
            entries(&f.records),
            [
                "ANY /y",
                "GET /healthz",
                "GET /items/{id}",
                "GET /login",
                "GET /x",
                "POST /login",
                "POST /orders",
                "POST /v1/users/{id}",
                "cron 0 * * * *",
                "every 10 minutes: sync",
                "grpc CartService",
                "orders.placed",
                "orders.placed",
                "sqs QUEUE_URL",
                "task sync",
            ]
        );
        let users = f.records.iter().find(|r| r.name == "POST /v1/users/{id}");
        assert_eq!(users.unwrap().detail.as_deref(), Some("fastapi"));
        assert_eq!(users.unwrap().evidence.line, Some(3));
        assert_eq!(
            users.unwrap().part.as_ref().map(|p| p.as_str()),
            Some("svc:orders")
        );
        let modules: Vec<&str> = f
            .records
            .iter()
            .filter(|r| r.kind == RecordKind::Module)
            .map(|r| r.name.as_str())
            .collect();
        assert_eq!(modules, ["app"]);
        assert!(f.graph.nodes.is_empty());
    }

    fn fixture(rel: &str) -> Vec<Record> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures")
            .join(rel);
        let cx = Context::scan(root, None, &[]).unwrap();
        Code.extract(&cx).unwrap().records
    }

    fn has(recs: &[Record], part: &str, name: &str, detail: &str, at: &str) {
        let found = recs.iter().any(|r| {
            r.kind == RecordKind::EntryPoint
                && r.part.as_ref().map(|p| p.as_str()) == Some(part)
                && r.name == name
                && r.detail.as_deref() == Some(detail)
                && format!("{}:{}", r.evidence.file, r.evidence.line.unwrap_or(0)) == at
        });
        assert!(
            found,
            "{part} {name} ({detail}) at {at} not in {:#?}",
            entries(recs)
        );
    }

    #[test]
    fn fixture_entry_points() {
        // Next.js (app router).
        let sp = fixture("small-product/repo");
        assert_eq!(entries(&sp).len(), 6, "{:?}", entries(&sp));
        has(
            &sp,
            "svc:mealplot",
            "POST /api/stripe/webhook",
            "next.js route handler",
            "app/api/stripe/webhook/route.ts:8",
        );
        has(
            &sp,
            "svc:mealplot",
            "GET /api/cron/weekly-digest",
            "next.js route handler",
            "app/api/cron/weekly-digest/route.ts:6",
        );
        has(
            &sp,
            "svc:mealplot",
            "GET /dashboard",
            "next.js page",
            "app/dashboard/page.tsx:1",
        );

        // Express (microservices frontend), plus gRPC and NATS doors.
        let ms = fixture("microservices/repo");
        has(
            &ms,
            "svc:larder-frontend",
            "POST /api/checkout",
            "express",
            "src/frontend/src/server.ts:36",
        );
        has(
            &ms,
            "svc:larder-frontend",
            "GET /api/products",
            "express",
            "src/frontend/src/server.ts:15",
        );
        has(
            &ms,
            "svc:larder-payment",
            "POST /webhooks/stripe",
            "express",
            "src/payment/src/webhook.ts:8",
        );
        has(
            &ms,
            "svc:catalog",
            "grpc CatalogService",
            "grpc",
            "src/catalog/main.go:45",
        );
        assert!(
            ms.iter()
                .any(|r| r.name == "orders.placed" && r.detail.as_deref() == Some("nats"))
        );

        // FastAPI.
        let tf = fixture("terraform-heavy/repo");
        has(
            &tf,
            "svc:parcelbeam-api",
            "POST /v1/shipments/{tracking_id}/status",
            "fastapi",
            "services/api/app/main.py:40",
        );
        has(
            &tf,
            "svc:parcelbeam-api",
            "POST /webhooks/twilio/status",
            "fastapi",
            "services/api/app/webhooks.py:13",
        );
        let api = fixture("three-repo/repos/api");
        assert_eq!(entries(&api).len(), 5, "{:?}", entries(&api));
        has(
            &api,
            "svc:inkwell-api",
            "GET /v1/issues",
            "fastapi",
            "app/routes/issues.py:17",
        );
        has(
            &api,
            "svc:inkwell-api",
            "POST /v1/issues/{issue_id}/send",
            "fastapi",
            "app/routes/issues.py:37",
        );
        has(
            &api,
            "svc:inkwell-api",
            "GET /healthz",
            "fastapi",
            "app/main.py:20",
        );

        // SQS long-poll worker.
        let jobs = fixture("three-repo/repos/jobs");
        has(
            &jobs,
            "svc:inkwell-jobs",
            "sqs QUEUE_URL",
            "sqs",
            "worker/main.py:24",
        );
        assert!(
            jobs.iter()
                .any(|r| r.kind == RecordKind::Module && r.name == "worker")
        );
    }
}
